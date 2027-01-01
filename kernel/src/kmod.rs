//! Driver images: parts of the kernel that are loaded when the hardware asks
//! for them (docs/design/graphics.md, "driver images").
//!
//! The graphics drivers are 12 MiB of code, of which a machine uses one
//! driver or none, so they are not in the kernel binary. An image is an ELF
//! shared object (`NAME.kmod`) made by tools/mkkmod.py from C objects: it
//! names the kernel functions it calls, and the loader binds them through
//! the kernel's table of exported symbols.
//!
//! An image runs in ring 0 with everything the kernel may do, so what is
//! loaded is held to the kernel's own standard:
//!
//! - Only a file of /lib/modules/freetnu is loaded, found by name, and only
//!   if it and that directory belong to root and nobody else can write them.
//! - Only for a caller with CAP_SYS_MODULE in the initial user namespace
//!   (root of the system, not root of a container), or for the kernel itself.
//! - The image names the kernel build it was linked for (the linker's hash
//!   of the kernel binary). Another kernel refuses it: the layout of every
//!   structure the two share is only known to be the same for that build.
//! - Every symbol must resolve and every relocation must be of a kind the
//!   loader knows, before a single page is mapped: an image is loaded whole
//!   or not at all, and none of its code runs before that is decided.
//! - No page is ever writable and executable. The loader fills the pages
//!   through the direct map and maps them with their final protection:
//!   code read-only, data not executable.
//!
//! A refused image leaves the system as it was: the reason goes to the
//! kernel log and to the caller, and the display stays on whatever drove it.
//!
//! An image whose `kmod_init` fails stays mapped and is marked failed.
//! Its code may have handed out pointers to itself (a timeout, an interrupt
//! handler); freeing the pages would turn a driver that did not attach into
//! a kernel that crashes later.
use crate::mm::{paging, phys_to_virt, pmm};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use spin::Mutex;

const DIR: &str = "/lib/modules/freetnu";
/// Where the modules and the firmware of this kernel lie when it serves another
/// system than FreeTNU's: `parts=/a/directory` on the command line, with
/// `modules` and `firmware` in it.
pub fn parts() -> Option<&'static str> { crate::cmdline_arg("parts").filter(|d| d.len() > 1 && d.starts_with('/') && !d.split('/').any(|c| c == "..")).map(|d| d.trim_end_matches('/')) }
pub fn dir() -> String { parts().map_or_else(|| String::from(DIR), |d| format!("{}/modules", d)) }
/// Largest image file. amdgpu, the biggest driver, is 9 MiB.
const MAX_FILE: usize = 64 << 20;
/// Largest object of others: NVIDIA's has 100 MiB.
const MAX_OBJECT: usize = 192 << 20;
/// Largest address range of one image.
const MAX_SPAN: u64 = 256 << 20;
const PAGE: u64 = 4096;

const ENOENT: i64 = -2;
const ENOEXEC: i64 = -8;
const ENOMEM: i64 = -12;
const EACCES: i64 = -13;
const EEXIST: i64 = -17;
const EINVAL: i64 = -22;
const EPERM: i64 = -1;
const CAP_SYS_MODULE: u32 = 16;

/// Images live in their own part of the kernel half, with an unmapped gap
/// between two of them. The other windows: the direct map from
/// 0xffff_8000, large heap blocks at 0xffff_c000, vmap at 0xffff_d000,
/// write-combining mappings at 0xffff_e000 (mm/paging.rs, mm/heap.rs).
const WINDOW: u64 = 0xffff_a000_0000_0000;
static NEXT: Mutex<u64> = Mutex::new(WINDOW);
/// Above the kernel itself (the boot loader puts it somewhere in the first
/// GiB of the last two), for code that is compiled to be there: `load_object`.
const TOP: u64 = 0xffff_ffff_d000_0000;
const TOP_END: u64 = 0xffff_ffff_ff00_0000;
static NEXT_TOP: Mutex<u64> = Mutex::new(TOP);

/// A free range for `len` bytes and the unmapped gap after them.
fn place(len: u64, top: bool) -> Option<u64> {
    let mut next = if top { NEXT_TOP.lock() } else { NEXT.lock() };
    let b = *next;
    // 2 MiB steps, and a gap that stays unmapped after every image
    let end = b + crate::mm::align_up(len, 0x20_0000) + 0x20_0000;
    if top && end > TOP_END { return None; }
    *next = end;
    Some(b)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State { Live, Failed(i32) }

pub struct Image {
    pub name: String,
    pub base: u64,
    pub pages: u64,
    pub state: State,
    /// the image's global symbols, for images loaded after it
    exports: BTreeMap<String, u64>,
}

static IMAGES: Mutex<Vec<Image>> = Mutex::new(Vec::new());

/// Symbols the Rust kernel offers to images besides the table of exported C
/// symbols: (name, address). Filled at boot (`export`).
static EXPORTS: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());

/// Offer `addr` to images as `name`.
pub fn export(name: &'static str, addr: u64) { EXPORTS.lock().insert(name, addr); }

/// A kernel symbol by name: this module's own list, the kernel's table of
/// exported symbols (ksyms.rs: the C part of the kernel and what it uses of
/// the Rust part), then the symbols of the images already loaded.
fn kernel_symbol(name: &str) -> Option<u64> {
    if let Some(a) = EXPORTS.lock().get(name) { return Some(*a); }
    if let Some(a) = crate::ksyms::lookup(name) { return Some(a); }
    IMAGES.lock().iter().filter(|i| i.state == State::Live).find_map(|i| i.exports.get(name).copied())
}

// ---------------------------------------------------------------- the kernel's identity

extern "C" {
    static __build_id_start: [u8; 0];
    static __build_id_end: [u8; 0];
}

/// The linker's hash of this kernel binary (the descriptor of its
/// NT_GNU_BUILD_ID note): 20 bytes with the linker in use.
pub fn build_id() -> &'static [u8] {
    let note = unsafe {
        let (s, e) = ((&raw const __build_id_start) as *const u8, (&raw const __build_id_end) as *const u8);
        core::slice::from_raw_parts(s, e.offset_from(s) as usize)
    };
    notes(note).find(|n| n.0 == b"GNU\0" && n.1 == 3).map(|n| n.2).unwrap_or(&[])
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}", x)).collect() }

/// The notes in a note segment: (name with its NUL, type, descriptor).
fn notes(mut d: &[u8]) -> impl Iterator<Item = (&[u8], u32, &[u8])> {
    core::iter::from_fn(move || {
        if d.len() < 12 { return None; }
        let (namesz, descsz, typ) = (le32(d, 0)? as usize, le32(d, 4)? as usize, le32(d, 8)?);
        let name_end = 12usize.checked_add(namesz)?;
        let desc_at = name_end.checked_add(3)? & !3;
        let desc_end = desc_at.checked_add(descsz)?;
        if desc_end > d.len() { return None; }
        let item = (&d[12..name_end], typ, &d[desc_at..desc_end]);
        d = &d[(desc_end.checked_add(3)? & !3).min(d.len())..];
        Some(item)
    })
}

// ---------------------------------------------------------------- reading the file

fn le16(d: &[u8], at: usize) -> Option<u16> { Some(u16::from_le_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
fn le32(d: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
fn le64(d: &[u8], at: usize) -> Option<u64> { Some(u64::from_le_bytes(d.get(at..at.checked_add(8)?)?.try_into().ok()?)) }

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_NOTE: u32 = 4;
/// lld's segment for `.openbsd.randomdata` (the stack protector's guard of
/// code compiled for OpenBSD): filled with random bytes at load time
const PT_OPENBSD_RANDOMIZE: u32 = 0x65a3_dbe6;
/// The part of the data that is only written while loading (the table of
/// bound addresses): read-only once the image is in place
const PT_GNU_RELRO: u32 = 0x6474_e552;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

#[derive(Clone, Copy)]
struct Segment { typ: u32, flags: u32, offset: u64, vaddr: u64, filesz: u64, memsz: u64 }

const DT_NULL: u64 = 0;
const DT_NEEDED: u64 = 1;
const DT_PLTRELSZ: u64 = 2;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_RELAENT: u64 = 9;
const DT_STRSZ: u64 = 10;
const DT_SYMENT: u64 = 11;
const DT_REL: u64 = 17;
const DT_PLTREL: u64 = 20;
const DT_TEXTREL: u64 = 22;
const DT_JMPREL: u64 = 23;
const DT_RELR: u64 = 36;
const DT_HASH: u64 = 4;

const R_X86_64_64: u32 = 1;
const R_X86_64_GLOB_DAT: u32 = 6;
const R_X86_64_JUMP_SLOT: u32 = 7;
const R_X86_64_RELATIVE: u32 = 8;

/// Why an image is not loaded. The text goes to the kernel log.
struct Refusal(i64, String);
fn bad(why: &str) -> Refusal { Refusal(ENOEXEC, String::from(why)) }

/// An image as the file describes it, checked, before anything is mapped.
struct Parsed<'a> {
    file: &'a [u8],
    load: Vec<Segment>,
    random: Vec<Segment>,
    relro: Vec<Segment>,
    /// lowest and highest address, page aligned
    lo: u64,
    hi: u64,
    needed: Vec<String>,
    /// (address in the image, value to store): every relocation, resolved
    /// except for the base address of this image, which `relative` adds
    fixups: Vec<(u64, u64, bool)>,
    exports: Vec<(String, u64)>,
    init: Option<u64>,
}

impl<'a> Parsed<'a> {
    /// The bytes of the file that the image has at `vaddr`.
    fn at(&self, vaddr: u64, len: u64) -> Option<&'a [u8]> {
        let s = self.load.iter().find(|s| vaddr >= s.vaddr && vaddr.checked_add(len).map_or(false, |e| e <= s.vaddr + s.filesz))?;
        let off = (s.offset + (vaddr - s.vaddr)) as usize;
        self.file.get(off..off.checked_add(len as usize)?)
    }
    /// Is [vaddr, vaddr+len) inside a segment that is writable at load time?
    fn in_image(&self, vaddr: u64, len: u64) -> bool {
        self.load.iter().any(|s| vaddr >= s.vaddr && vaddr.checked_add(len).map_or(false, |e| e <= s.vaddr + s.memsz))
    }
}

fn cstr(d: &[u8], at: usize) -> Option<&str> {
    let rest = d.get(at..)?;
    let n = rest.iter().position(|&c| c == 0)?;
    core::str::from_utf8(&rest[..n]).ok()
}

/// Read and check everything, and resolve every symbol. `resolve` finds a
/// symbol outside the image.
fn parse<'a>(file: &'a [u8], resolve: &dyn Fn(&str) -> Option<u64>) -> Result<Parsed<'a>, Refusal> {
    let short = || bad("the file is cut short");
    if file.len() < 64 || &file[..4] != b"\x7fELF" { return Err(bad("not an ELF file")); }
    if file[4] != 2 || file[5] != 1 { return Err(bad("not a 64-bit little-endian file")); }
    if le16(file, 16) != Some(3) || le16(file, 18) != Some(62) { return Err(bad("not a shared object for x86-64")); }
    let (phoff, phentsize, phnum) = (le64(file, 32).ok_or_else(short)? as usize, le16(file, 54).ok_or_else(short)? as usize, le16(file, 56).ok_or_else(short)? as usize);
    if phentsize != 56 || phnum == 0 || phnum > 64 { return Err(bad("unexpected program headers")); }
    let mut p = Parsed { file, load: Vec::new(), random: Vec::new(), relro: Vec::new(), lo: u64::MAX, hi: 0, needed: Vec::new(), fixups: Vec::new(), exports: Vec::new(), init: None };
    let (mut dynamic, mut note) = (None, Vec::new());
    for i in 0..phnum {
        let at = phoff.checked_add(i * 56).ok_or_else(short)?;
        let s = Segment {
            typ: le32(file, at).ok_or_else(short)?, flags: le32(file, at + 4).ok_or_else(short)?, offset: le64(file, at + 8).ok_or_else(short)?,
            vaddr: le64(file, at + 16).ok_or_else(short)?, filesz: le64(file, at + 32).ok_or_else(short)?, memsz: le64(file, at + 40).ok_or_else(short)?,
        };
        let end = s.offset.checked_add(s.filesz).ok_or_else(short)?;
        if s.typ != PT_LOAD && s.filesz == 0 { continue; }
        if end > file.len() as u64 || s.filesz > s.memsz { return Err(short()); }
        match s.typ {
            PT_LOAD => {
                if s.memsz == 0 { continue; }
                if s.flags & PF_W != 0 && s.flags & PF_X != 0 { return Err(bad("a segment is writable and executable")); }
                if s.vaddr % PAGE != s.offset % PAGE { return Err(bad("a segment is not page aligned")); }
                let (lo, hi) = (s.vaddr & !(PAGE - 1), s.vaddr.checked_add(s.memsz).and_then(|e| e.checked_add(PAGE - 1)).ok_or_else(short)? & !(PAGE - 1));
                // two segments on one page would share its protection
                if p.load.iter().any(|o: &Segment| lo < ((o.vaddr + o.memsz + PAGE - 1) & !(PAGE - 1)) && (o.vaddr & !(PAGE - 1)) < hi) { return Err(bad("segments overlap")); }
                p.lo = p.lo.min(lo);
                p.hi = p.hi.max(hi);
                p.load.push(s);
            }
            PT_DYNAMIC => dynamic = Some(s),
            PT_NOTE => note.push(s),
            PT_OPENBSD_RANDOMIZE => p.random.push(s),
            PT_GNU_RELRO => p.relro.push(s),
            _ => {}
        }
    }
    if p.load.is_empty() || p.hi - p.lo > MAX_SPAN { return Err(bad("no loadable segments, or too large")); }
    for r in &p.random { if !p.in_image(r.vaddr, r.memsz) { return Err(bad("random data outside the image")); } }

    // which kernel it was linked for
    let mine = build_id();
    let theirs = note.iter().filter_map(|s| file.get(s.offset as usize..(s.offset + s.filesz) as usize))
        .flat_map(notes).find(|n| n.0 == b"FreeTNU-kmod\0" && n.1 == 1).map(|n| n.2);
    match theirs {
        None => return Err(bad("it does not say which kernel it was built for")),
        Some(t) if mine.is_empty() || t != mine => return Err(Refusal(ENOEXEC, format!("it was built for kernel {}, this is kernel {}", hex(t), hex(mine)))),
        Some(_) => {}
    }

    // the dynamic section: where the symbols and relocations are
    let d = dynamic.ok_or_else(|| bad("no dynamic section"))?;
    let dynbytes = file.get(d.offset as usize..(d.offset + d.filesz) as usize).ok_or_else(short)?;
    let mut tag = BTreeMap::new();
    let mut needed = Vec::new();
    for e in dynbytes.chunks_exact(16) {
        let (t, v) = (le64(e, 0).unwrap_or(0), le64(e, 8).unwrap_or(0));
        if t == DT_NULL { break; }
        if t == DT_NEEDED { needed.push(v); } else { tag.insert(t, v); }
    }
    if tag.contains_key(&DT_TEXTREL) { return Err(bad("it needs its code changed at load time (not position independent)")); }
    if tag.contains_key(&DT_REL) || tag.contains_key(&DT_RELR) || tag.get(&DT_PLTREL).map_or(false, |v| *v != DT_RELA) { return Err(bad("relocations in a format the loader does not read")); }
    if tag.get(&DT_SYMENT).map_or(false, |v| *v != 24) || tag.get(&DT_RELAENT).map_or(false, |v| *v != 24) { return Err(bad("unexpected symbol or relocation size")); }
    let strtab = match (tag.get(&DT_STRTAB), tag.get(&DT_STRSZ)) { (Some(a), Some(n)) => p.at(*a, *n).ok_or_else(short)?, _ => return Err(bad("no string table")) };
    let symtab_at = *tag.get(&DT_SYMTAB).ok_or_else(|| bad("no symbol table"))?;
    // the SysV hash table is the only place that says how many symbols there are
    let nsyms = match tag.get(&DT_HASH) { Some(h) => le32(p.at(*h, 8).ok_or_else(short)?, 4).unwrap_or(0) as u64, None => return Err(bad("no symbol hash table (link with --hash-style=sysv)")) };
    let symtab = p.at(symtab_at, nsyms.checked_mul(24).ok_or_else(short)?).ok_or_else(short)?;
    for n in needed { p.needed.push(String::from(cstr(strtab, n as usize).ok_or_else(short)?)); }

    // symbols: the image's own become exports; the others must exist
    let mut value = Vec::with_capacity(nsyms as usize); // (address or None, defined here)
    let mut missing = Vec::new();
    for i in 0..nsyms as usize {
        let s = &symtab[i * 24..i * 24 + 24];
        let (name, info, other, shndx, val) = (le32(s, 0).unwrap_or(0), s[4], s[5], le16(s, 6).unwrap_or(0), le64(s, 8).unwrap_or(0));
        let name = cstr(strtab, name as usize).ok_or_else(short)?;
        let (bind, typ) = (info >> 4, info & 15);
        if i == 0 || name.is_empty() { value.push((Some(0), false)); continue; }
        if typ == 6 || typ == 10 { return Err(bad("thread-local or indirect symbols")); }
        if shndx != 0 {
            if shndx < 0xff00 && !p.in_image(val, 0) { return Err(bad("a symbol outside the image")); }
            // an absolute symbol is a number, not a place in the image
            value.push((Some(val), shndx < 0xff00));
            // global, default visibility: other images may use it
            if (bind == 1 || bind == 2) && other & 3 == 0 && shndx < 0xff00 {
                if name == "kmod_init" { p.init = Some(val); } else { p.exports.push((String::from(name), val)); }
            }
            continue;
        }
        match resolve(name) {
            Some(a) => value.push((Some(a), false)),
            // a weak reference may stay empty: the code tests it
            None if bind == 2 => value.push((Some(0), false)),
            None => { missing.push(String::from(name)); value.push((None, false)); }
        }
    }
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(8).map(|s| s.as_str()).collect();
        return Err(Refusal(ENOEXEC, format!("{} symbol{} the kernel does not have: {}{}", missing.len(), if missing.len() == 1 { "" } else { "s" }, shown.join(" "), if missing.len() > 8 { " ..." } else { "" })));
    }

    // relocations: all of them, of known kinds, into the image's data
    for (at, size) in [(DT_RELA, DT_RELASZ), (DT_JMPREL, DT_PLTRELSZ)] {
        let (Some(a), Some(n)) = (tag.get(&at), tag.get(&size)) else { continue };
        let rela = p.at(*a, *n).ok_or_else(short)?;
        for r in rela.chunks_exact(24) {
            let (off, info, addend) = (le64(r, 0).unwrap_or(0), le64(r, 8).unwrap_or(0), le64(r, 16).unwrap_or(0));
            let (sym, kind) = ((info >> 32) as usize, info as u32);
            let target = p.load.iter().find(|s| off >= s.vaddr && off.checked_add(8).map_or(false, |e| e <= s.vaddr + s.memsz));
            match target {
                None => return Err(bad("a relocation outside the image")),
                Some(s) if s.flags & PF_W == 0 => return Err(bad("a relocation in read-only memory")),
                Some(_) => {}
            }
            let (v, here) = match kind {
                R_X86_64_RELATIVE => (addend, true),
                R_X86_64_64 | R_X86_64_GLOB_DAT | R_X86_64_JUMP_SLOT => {
                    let (a, here) = *value.get(sym).ok_or_else(|| bad("a relocation names no symbol"))?;
                    (a.unwrap_or(0).wrapping_add(if kind == R_X86_64_64 { addend } else { 0 }), here)
                }
                k => return Err(Refusal(ENOEXEC, format!("relocation type {} is not supported", k))),
            };
            p.fixups.push((off, v, here));
        }
    }
    if p.init.is_none() { return Err(bad("no kmod_init function")); }
    Ok(p)
}

// ---------------------------------------------------------------- mapping

/// Frames of an image while it is being filled: page number in the image ->
/// frame. Dropped without `keep`: the frames go back.
struct Frames { lo: u64, list: Vec<Option<u64>>, keep: bool }
impl Drop for Frames {
    fn drop(&mut self) { if !self.keep { for f in self.list.iter().flatten() { pmm::free(*f); } } }
}
impl Frames {
    fn ptr(&self, vaddr: u64) -> Option<*mut u8> {
        let f = (*self.list.get(((vaddr - self.lo) / PAGE) as usize)?)?;
        Some(unsafe { phys_to_virt(f).add((vaddr % PAGE) as usize) })
    }
    fn write(&self, mut vaddr: u64, mut data: &[u8]) -> bool {
        while !data.is_empty() {
            let n = ((PAGE - vaddr % PAGE) as usize).min(data.len());
            let Some(p) = self.ptr(vaddr) else { return false };
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), p, n); }
            vaddr += n as u64;
            data = &data[n..];
        }
        true
    }
}

fn oom() -> Refusal { Refusal(ENOMEM, String::from("out of memory")) }

fn install(p: &Parsed, top: bool) -> Result<(u64, u64, u64), Refusal> {
    let pages = (p.hi - p.lo) / PAGE;
    let mut frames = Frames { lo: p.lo, list: alloc::vec![None; pages as usize], keep: false };
    for s in &p.load {
        let (first, last) = ((s.vaddr - p.lo) / PAGE, (s.vaddr + s.memsz - 1 - p.lo) / PAGE);
        for i in first..=last { frames.list[i as usize] = Some(pmm::alloc_zeroed().ok_or_else(oom)?); }
        let data = &p.file[s.offset as usize..(s.offset + s.filesz) as usize];
        if !frames.write(s.vaddr, data) { return Err(bad("a segment does not fit its pages")); }
    }
    let base = place(p.hi - p.lo, top).ok_or_else(oom)?;
    let bias = base.wrapping_sub(p.lo);
    for &(off, v, here) in &p.fixups {
        let v = if here { v.wrapping_add(bias) } else { v };
        if !frames.write(off, &v.to_le_bytes()) { return Err(bad("a relocation outside the image")); }
    }
    for r in &p.random {
        let mut buf = alloc::vec![0u8; r.memsz as usize];
        crate::fs::file::random_bytes(&mut buf);
        // a zero byte first, as the kernel's own guard has: a string copy stops at it
        if let Some(b) = buf.first_mut() { *b = 0; }
        frames.write(r.vaddr, &buf);
    }
    // the pages get the protection they keep: nothing is writable and
    // executable, not even while the image is loaded
    let pml4 = paging::kernel_pml4();
    for s in &p.load {
        let flags = match (s.flags & PF_W != 0, s.flags & PF_X != 0) { (true, _) => paging::W | paging::nx(), (false, true) => 0, (false, false) => paging::nx() };
        let (first, last) = ((s.vaddr - p.lo) / PAGE, (s.vaddr + s.memsz - 1 - p.lo) / PAGE);
        for i in first..=last {
            let f = frames.list[i as usize].ok_or_else(oom)?;
            let va = p.lo + i * PAGE;
            // pages that lie wholly in a read-only-after-loading part
            let sealed = p.relro.iter().any(|r| r.vaddr <= va && va + PAGE <= r.vaddr + r.memsz);
            if !paging::map(pml4, base + i * PAGE, f, if sealed { paging::nx() } else { flags }) { return Err(oom()); }
        }
    }
    frames.keep = true;
    Ok((base, pages, bias))
}

// ---------------------------------------------------------------- loading

fn valid_name(name: &str) -> bool { !name.is_empty() && name.len() <= 32 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') }

/// The image file, if it may be trusted: it and its directory are root's and
/// nobody else can write them. The directory is checked where the name
/// leads (a link from /lib to /usr/lib is fine); the file itself must be a
/// plain file.
fn read_image(name: &str) -> Result<Vec<u8>, Refusal> { read_trusted(&format!("{}.kmod", name)) }

/// A file of the image directory under the same rule (the table that says
/// which image a PCI device needs is as trusted as the images).
/// There is an image of this name (whether it can be loaded is another question).
pub fn exists(name: &str) -> bool { crate::fs::vfs::lookup(&format!("{}/{}.kmod", dir(), name), true).is_ok() }

pub fn read_table(file: &str) -> Option<Vec<u8>> { read_trusted(file).ok() }
/// A file of settings about drivers, if there is one and only root can write it.
pub fn read_config(path: &str) -> Option<Vec<u8>> { read_trusted_at(path, 4096).ok() }

fn read_trusted(file: &str) -> Result<Vec<u8>, Refusal> { read_trusted_at(&format!("{}/{}", dir(), file), MAX_FILE) }

fn read_trusted_at(path: &str, most: usize) -> Result<Vec<u8>, Refusal> {
    use crate::fs::vfs::{self, Kind};
    let dirname = path.rsplit_once('/').map_or("/", |d| d.0);
    let dir = vfs::lookup(dirname, true).map_err(|_| Refusal(ENOENT, format!("{} does not exist", dirname)))?;
    let trusted = |n: &vfs::Node| { let g = n.inner.lock(); g.uid == 0 && g.mode & 0o022 == 0 };
    if !dir.is_dir() || !trusted(&dir) { return Err(Refusal(EACCES, format!("{} is not a directory that only root can write", dirname))); }
    let node = vfs::lookup(path, false).map_err(|_| Refusal(ENOENT, format!("{} does not exist", path)))?;
    if !trusted(&node) { return Err(Refusal(EACCES, format!("{} is not a file that only root can write", path))); }
    vfs::ensure(&node);
    // (a large file of the live system is kept in shared pages: Shm)
    if !matches!(node.inner.lock().kind, Kind::File(_) | Kind::Shm(_)) { return Err(Refusal(EACCES, format!("{} is not a plain file", path))); }
    if node.size() as usize > most { return Err(Refusal(ENOEXEC, format!("{} is larger than {} MiB", path, most >> 20))); }
    vfs::read_file(path).ok_or_else(|| Refusal(ENOENT, format!("{} cannot be read", path)))
}

fn load_one(name: &str, depth: u32) -> Result<(), Refusal> {
    if !valid_name(name) { return Err(Refusal(EINVAL, String::from("not a driver name (a-z, 0-9, - and _)"))); }
    match IMAGES.lock().iter().find(|i| i.name == name).map(|i| i.state) {
        Some(State::Live) => return Err(Refusal(EEXIST, String::from("already loaded"))),
        Some(State::Failed(e)) => return Err(Refusal(EEXIST, format!("it was loaded and its start failed with {}; it is not tried again before a restart", e))),
        None => {}
    }
    let file = read_image(name)?;
    // what the image is built on comes first
    {
        let first = parse(&file, &|_| Some(0))?;
        for n in &first.needed {
            let n = n.strip_suffix(".kmod").unwrap_or(n);
            if IMAGES.lock().iter().any(|i| i.name == n && i.state == State::Live) { continue; }
            if depth >= 4 { return Err(bad("images that need each other in a circle")); }
            load_one(n, depth + 1).map_err(|Refusal(e, why)| Refusal(e, format!("it needs {}, which was not loaded: {}", n, why)))?;
        }
    }
    let parsed = parse(&file, &kernel_symbol)?;
    let (base, pages, bias) = install(&parsed, false)?;
    crate::klog!("kmod: {} loaded: {} KiB, {} symbols bound, built for this kernel ({})", name, pages * 4, parsed.fixups.len(), &hex(build_id())[..12]);
    start(name, &parsed, base, pages, bias)
}

/// The image's own start: registers its drivers, attaches to hardware.
fn start(name: &str, parsed: &Parsed, base: u64, pages: u64, bias: u64) -> Result<(), Refusal> {
    let init: extern "C" fn() -> i32 = unsafe { core::mem::transmute(parsed.init.unwrap_or(0).wrapping_add(bias)) };
    let exports: BTreeMap<String, u64> = parsed.exports.iter().map(|(n, v)| (n.clone(), v.wrapping_add(bias))).collect();
    IMAGES.lock().push(Image { name: String::from(name), base, pages, state: State::Live, exports });
    STARTING.store(crate::proc::current_pid(), Ordering::Relaxed);
    let r = init();
    // (kmodcrash=NAME: is a driver that fails given up properly?)
    if crate::cmdline_arg("kmodcrash") == Some(name) { unsafe { core::ptr::read_volatile(core::hint::black_box(20) as *const u32); } }
    STARTING.store(0, Ordering::Relaxed);
    if r != 0 {
        if let Some(i) = IMAGES.lock().iter_mut().find(|i| i.name == name) { i.state = State::Failed(r); }
        return Err(Refusal(if r < 0 && r > -4096 { r as i64 } else { -5 }, format!("its start failed with {}", r)));
    }
    announce(name);
    Ok(())
}

/// /sys/module/NAME/initstate, as Linux has it for every module. NVIDIA's
/// libraries look there first: without it their EGL finds no GPU at all.
fn announce(name: &str) {
    use crate::fs::vfs;
    let dir = format!("/sys/module/{}", name.replace('-', "_"));
    let _ = vfs::mkdir_p(&dir, 0o555, 0, 0);
    let _ = vfs::write_file(&format!("{}/initstate", dir), b"live\n", 0o444);
}

// ---------------------------------------------------------------- objects of others

/// A relocatable object (`ld -r`) that somebody else compiled for a kernel
/// in the last 2 GiB of the address space, as Linux is: NVIDIA's binary
/// resource manager. It is loaded with an image made for it (`layer`), and
/// each binds what it needs of the other. The rules of images hold: nothing
/// runs before everything is resolved, and no page is writable and
/// executable.
struct Part { file: (usize, usize), size: u64, at: u64, flags: u64 }
struct Object<'a> {
    file: &'a [u8],
    /// by section number
    parts: Vec<Option<Part>>,
    /// (section it applies to, offset and length of the entries)
    relas: Vec<(usize, usize, usize)>,
    symtab: &'a [u8],
    strtab: &'a [u8],
    span: u64,
}
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXEC: u64 = 4;

fn parse_object(file: &[u8]) -> Result<Object<'_>, Refusal> {
    let short = || bad("the object is cut short");
    if file.len() < 64 || &file[..4] != b"\x7fELF" || file[4] != 2 || file[5] != 1 || le16(file, 16) != Some(1) || le16(file, 18) != Some(62) { return Err(bad("not a relocatable object for x86-64")); }
    let (shoff, n) = (le64(file, 40).ok_or_else(short)? as usize, le16(file, 60).ok_or_else(short)? as usize);
    if le16(file, 58) != Some(64) || n == 0 || n > 4096 { return Err(bad("unexpected section headers")); }
    let mut o = Object { file, parts: Vec::new(), relas: Vec::new(), symtab: &[], strtab: &[], span: 0 };
    let mut names = 0;
    for i in 0..n {
        let h = shoff.checked_add(i * 64).and_then(|a| file.get(a..a.checked_add(64)?)).ok_or_else(short)?;
        let (typ, flags, off, size, link, info, align) = (le32(h, 4).unwrap_or(0), le64(h, 8).unwrap_or(0), le64(h, 24).unwrap_or(0) as usize, le64(h, 32).unwrap_or(0), le32(h, 40).unwrap_or(0) as usize, le32(h, 44).unwrap_or(0) as usize, le64(h, 48).unwrap_or(0).max(1));
        if typ != 8 && typ != 0 && off.checked_add(size as usize).map_or(true, |e| e > file.len()) { return Err(short()); }
        let mut part = None;
        match typ {
            2 => { o.symtab = &file[off..off + size as usize]; names = link; }
            4 => o.relas.push((info, off, size as usize)),
            1 | 8 if flags & SHF_ALLOC != 0 && size != 0 => {
                if flags & SHF_WRITE != 0 && flags & SHF_EXEC != 0 { return Err(bad("a section is writable and executable")); }
                if align > PAGE || size > MAX_SPAN { return Err(bad("a section is too large")); }
                // every section starts a page: it has a protection of its own
                part = Some(Part { file: if typ == 8 { (0, 0) } else { (off, size as usize) }, size, at: o.span, flags });
                o.span += crate::mm::align_up(size, PAGE);
            }
            9 | 17 | 18 => return Err(bad("sections of a kind the loader does not read")),
            _ => {}
        }
        o.parts.push(part);
    }
    if o.span == 0 || o.span > MAX_SPAN || o.symtab.is_empty() { return Err(bad("nothing to load, or too much")); }
    let h = shoff + names * 64;
    let (off, size) = (le64(file, h + 24).ok_or_else(short)? as usize, le64(file, h + 32).ok_or_else(short)? as usize);
    o.strtab = file.get(off..off.checked_add(size).ok_or_else(short)?).ok_or_else(short)?;
    Ok(o)
}

impl Object<'_> {
    /// Symbol `i`: its name, whether others may see it, and its address with
    /// the object at `base` (None: it comes from elsewhere).
    fn symbol(&self, i: usize, base: u64) -> Option<(&str, bool, Option<u64>)> {
        let s = self.symtab.get(i * 24..i * 24 + 24)?;
        let (name, shndx, val) = (cstr(self.strtab, le32(s, 0)? as usize)?, le16(s, 6)?, le64(s, 8)?);
        let at = match shndx { 0 => None, 0xfff1 => Some(val), n => Some(base + self.parts.get(n as usize)?.as_ref()?.at + val) };
        Some((name, s[4] >> 4 != 0, at))
    }
}

/// Load the image `layer` as `name`, together with the object `file`.
fn load_object(name: &str, layer: &str, file: &[u8]) -> Result<(), Refusal> {
    if IMAGES.lock().iter().any(|i| i.name == name) { return Err(Refusal(EEXIST, String::from("already loaded"))); }
    let o = parse_object(file)?;
    let count = o.symtab.len() / 24;
    let base = place(o.span, true).ok_or_else(oom)?;
    let mut given: BTreeMap<&str, u64> = BTreeMap::new();
    for i in 1..count { if let Some((n, true, Some(a))) = o.symbol(i, base) { given.insert(n, a); } }
    // the layer: the object's symbols first, then the kernel's
    let image = read_image(layer)?;
    let parsed = parse(&image, &|n| given.get(n).copied().or_else(|| kernel_symbol(n)))?;
    let (lbase, lpages, bias) = install(&parsed, true)?;
    let theirs: BTreeMap<&str, u64> = parsed.exports.iter().map(|(n, v)| (n.as_str(), v.wrapping_add(bias))).collect();
    // the addresses of the object's symbols
    let mut value: Vec<u64> = Vec::with_capacity(count);
    let mut gone: Vec<&str> = Vec::new();
    for i in 0..count {
        value.push(match o.symbol(i, base) {
            Some((_, _, Some(a))) => a,
            Some((n, _, None)) if !n.is_empty() => theirs.get(n).copied().unwrap_or_else(|| { gone.push(n); 0 }),
            // (sections that are not loaded have symbols too)
            _ => 0,
        });
    }
    if !gone.is_empty() { gone.truncate(8); return Err(Refusal(ENOEXEC, format!("the object wants what {} does not have: {}", layer, gone.join(" ")))); }

    let mut frames = Frames { lo: base, list: alloc::vec![None; (o.span / PAGE) as usize], keep: false };
    for f in frames.list.iter_mut() { *f = Some(pmm::alloc_zeroed().ok_or_else(oom)?); }
    for p in o.parts.iter().flatten() { if !frames.write(base + p.at, &o.file[p.file.0..p.file.0 + p.file.1]) { return Err(bad("a section does not fit its pages")); } }
    let mut bound = 0;
    for &(sec, off, len) in &o.relas {
        let Some(p) = o.parts.get(sec).and_then(|p| p.as_ref()) else { continue }; // (of a section that is not loaded)
        for r in o.file[off..off + len].chunks_exact(24) {
            let (at, info, addend) = (le64(r, 0).unwrap_or(0), le64(r, 8).unwrap_or(0), le64(r, 16).unwrap_or(0));
            let v = value.get((info >> 32) as usize).copied().unwrap_or(0).wrapping_add(addend);
            if value.get((info >> 32) as usize).map_or(true, |v| *v == 0) { return Err(bad("a relocation names nothing")); }
            let here = base + p.at + at;
            let wide = info as u32 == R_X86_64_64;
            if at.checked_add(if wide { 8 } else { 4 }).map_or(true, |e| e > p.size) { return Err(bad("a relocation outside its section")); }
            let ok = match info as u32 {
                R_X86_64_64 => frames.write(here, &v.to_le_bytes()),
                // PC32, PLT32
                2 | 4 => { let d = v.wrapping_sub(here) as i64; d as i32 as i64 == d && frames.write(here, &(d as i32).to_le_bytes()) }
                // 32S
                11 => v as i64 as i32 as i64 == v as i64 && frames.write(here, &(v as u32).to_le_bytes()),
                k => return Err(Refusal(ENOEXEC, format!("relocation type {} is not supported", k))),
            };
            if !ok { return Err(bad("a relocation does not reach its target")); }
            bound += 1;
        }
    }
    let pml4 = paging::kernel_pml4();
    for p in o.parts.iter().flatten() {
        let flags = if p.flags & SHF_EXEC != 0 { 0 } else if p.flags & SHF_WRITE != 0 { paging::W | paging::nx() } else { paging::nx() };
        for i in p.at / PAGE..(p.at + p.size).div_ceil(PAGE) {
            if !paging::map(pml4, base + i * PAGE, frames.list[i as usize].ok_or_else(oom)?, flags) { return Err(oom()); }
        }
    }
    frames.keep = true;
    let kib = o.span >> 10;
    // its functions have names in traces, and its pages are counted
    IMAGES.lock().push(Image { name: format!("{}-object", name), base, pages: o.span / PAGE, state: State::Live, exports: BTreeMap::new() });
    crate::klog!("kmod: {} loaded: {} KiB and an object of {} KiB, {} places bound", name, lpages * 4, kib, bound);
    start(name, &parsed, lbase, lpages, bias)
}

/// Load `LAYER.kmod` and the object at `path` as `name`, for the kernel.
pub fn load_with_object(name: &str, layer: &str, path: &str) -> Result<(), i64> {
    let r = read_trusted_at(path, MAX_OBJECT).and_then(|f| load_object(name, layer, &f));
    r.map_err(|Refusal(e, why)| { crate::klog!("kmod: {} ({}) not loaded: {}", name, path, why); e })
}

/// The task that runs a driver's start (0: none).
static STARTING: AtomicU32 = AtomicU32::new(0);

/// Is this the start of an image?
pub fn starting() -> bool { let s = STARTING.load(Ordering::Relaxed); s != 0 && s == crate::proc::current_pid() }

/// A driver image did something the kernel cannot go on from (`what`) in the
/// current task. While it starts, or in a thread of its own after that
/// failed, the machine is worth more than the driver: the image is given up,
/// its devices are silenced, and the display stays on the firmware's
/// framebuffer. True: the caller ends the task with `abandon`. What the
/// driver had locked or half done stays that way; nothing calls it again.
pub fn give_up(what: &str, rip: u64) -> bool {
    let pid = crate::proc::current_pid();
    if pid == 0 || crate::arch::smp::this().in_irq != 0 { return false; }
    let start = STARTING.load(Ordering::Relaxed) == pid;
    // (interrupts are off and this task may have been in the middle of
    // anything: no waiting for locks here)
    let Some(mut images) = IMAGES.try_lock() else { return false };
    let at = images.iter().position(|i| rip >= i.base && rip < i.base + i.pages * PAGE);
    let failed = at.map_or(false, |i| images[i].state != State::Live);
    if !start && !failed { return false; }
    let place = at.map(|i| format!("{}+{:#x}", images[i].name, rip - images[i].base)).unwrap_or_else(|| format!("{:#x}", rip));
    // (a network card's driver that fails takes no display down)
    let screen = images.last().map_or(false, |i| crate::drivers::gpu::is_image(&i.name));
    let nvidia = images.last().map_or(false, |i| i.name.starts_with("nvidia"));
    let whose = images.last().filter(|_| start).map(|i| (i.name.clone(), i.base, i.base + i.pages * PAGE));
    if start { if let Some(i) = images.last_mut() { i.state = State::Failed(-5); } }
    drop(images);
    STARTING.store(0, Ordering::Relaxed);
    if start { LOADER.store(0, Ordering::Relaxed); }
    crate::klog!("\x1b[31mkmod: a driver failed: {} at {}\x1b[0m", what, place);
    if let Some((name, lo, hi)) = whose {
        // (first: what it still has to do would find its card with somebody else)
        extern "C" { fn freetnu_config_forget(lo: u64, hi: u64); }
        unsafe { freetnu_config_forget(lo, hi); }
        if screen { crate::drivers::gpu::give_up(nvidia); } else { crate::drivers::wlan::give_up(&name); }
    }
    true
}

/// The driver image an address is in, and the offset (for call traces; no
/// waiting for the lock).
pub fn image_of(at: u64) -> Option<(String, u64)> {
    let images = IMAGES.try_lock()?;
    images.iter().find(|i| at >= i.base && at < i.base + i.pages * PAGE).map(|i| (i.name.clone(), at - i.base))
}

/// The same without a copy of the name, for code that may not allocate. `f`
/// gets None too when the list of images is in use.
pub fn with_image<R>(at: u64, f: impl FnOnce(Option<(&str, u64)>) -> R) -> R {
    let images = IMAGES.try_lock();
    let i = images.as_ref().and_then(|v| v.iter().find(|i| at >= i.base && at < i.base + i.pages * PAGE));
    f(i.map(|i| (i.name.as_str(), at - i.base)))
}

/// The end of the task `give_up` was about.
pub extern "C" fn abandon() -> ! {
    extern "C" { fn freetnu_survived(); }
    unsafe { freetnu_survived(); }
    crate::guard::forget();
    crate::proc::exit_current(1);
    unsafe { crate::kthread::leave(); }
}

/// The task that loads an image (0: none). One at a time: what a failure takes
/// down is the image of the task it happened in.
static LOADER: AtomicU32 = AtomicU32::new(0);

/// Wait for the turn to load. True: it is this task's (and was not before).
fn my_turn() -> bool {
    let me = crate::proc::current_pid();
    if me == 0 || LOADER.load(Ordering::Relaxed) == me { return false; }
    while LOADER.load(Ordering::Relaxed) != 0 {
        if !crate::kthread::can_sleep() { return false; }
        crate::kthread::ksleep(&LOADER as *const _ as usize, 20, false);
    }
    LOADER.store(me, Ordering::Relaxed);
    true
}

/// Did this image fail as it started, or was it given up?
pub fn failed(name: &str) -> bool { IMAGES.lock().iter().any(|i| i.name == name && i.state != State::Live) }

/// Load `NAME.kmod` for the kernel itself.
pub fn load(name: &str) -> Result<(), i64> {
    let mine = my_turn();
    let r = load_one(name, 0);
    if mine { LOADER.store(0, Ordering::Relaxed); }
    let res = r.map_err(|Refusal(e, why)| {
        crate::klog!("kmod: {} not loaded: {}", name, why);
        e
    });
    // Load nvidia-drm after nvidia-modeset when nvidia-open is active unless disabled.
    if res.is_ok()
        && name == "nvidia-modeset"
        && !matches!(crate::cmdline_arg("nvidia.drm"), Some("off") | Some("0"))
        && !matches!(crate::drivers::gpu::policy(), crate::drivers::gpu::Policy::Safe)
        && crate::cmdline_arg("nvidia") != Some("off")
        && !loaded("nvidia-object")
        && !loaded("nvidia-drm")
        && exists("nvidia-drm")
    {
        if load("nvidia-drm").is_err() {
            crate::klog!("gpu: nvidia-drm was not started: the display stays on the firmware framebuffer");
        }
    }
    res
}

/// Load for a process (a write to /proc/sys/kernel/kmod_load).
pub fn load_for_caller(name: &str) -> Result<(), i64> {
    if !crate::proc::cred::capable(CAP_SYS_MODULE) { return Err(EPERM); }
    load(name)
}

pub fn loaded(name: &str) -> bool { IMAGES.lock().iter().any(|i| i.name == name && i.state == State::Live) }

/// /proc/modules: name, size, state, and its pages by protection as the
/// page tables have them now: code, read-only, writable, and writable and
/// executable at once (always 0, or the loader is wrong).
pub fn report() -> String {
    let mut s = String::new();
    let pml4 = paging::kernel_pml4();
    for i in IMAGES.lock().iter() {
        let (mut x, mut r, mut w, mut wx) = (0, 0, 0, 0);
        for n in 0..i.pages {
            let Some(e) = paging::pte_of(pml4, i.base + n * PAGE).map(|e| e.get()) else { continue };
            if e & paging::P == 0 { continue; }
            match (e & paging::W != 0, paging::nx() != 0 && e & paging::NX == 0) { (true, true) => wx += 1, (true, false) => w += 1, (false, true) => x += 1, (false, false) => r += 1 }
        }
        s.push_str(&format!("{} {} {} code={} ro={} rw={} wx={}\n", i.name, i.pages * PAGE, match i.state { State::Live => String::from("Live"), State::Failed(e) => format!("Failed({})", e) }, x, r, w, wx));
    }
    s
}

/// The image that holds `addr`, for messages about a fault in a driver.
pub fn owner(addr: u64) -> Option<(String, u64)> {
    IMAGES.lock().iter().find(|i| addr >= i.base && addr < i.base + i.pages * PAGE).map(|i| (i.name.clone(), addr - i.base))
}

// ---------------------------------------------------------------- what images may call from here

/// `void freetnu_kmod_log(const char *text)`: one line in the kernel log.
extern "C" fn kmod_log(text: *const u8) {
    if text.is_null() { return; }
    let mut n = 0;
    unsafe {
        while n < 512 && *text.add(n) != 0 { n += 1; }
        crate::klog!("{}", String::from_utf8_lossy(core::slice::from_raw_parts(text, n)).trim_end());
    }
}

/// OpenBSD's name for what a function calls when its stack guard was
/// overwritten (the images are compiled for OpenBSD's ABI).
extern "C" fn stack_smash(func: *const u8, _damaged: i32) -> ! {
    let mut n = 0;
    let name = unsafe {
        while !func.is_null() && n < 128 && *func.add(n) != 0 { n += 1; }
        if func.is_null() { &[][..] } else { core::slice::from_raw_parts(func, n) }
    };
    panic!("stack smashing detected in a driver image: {}", String::from_utf8_lossy(name));
}

pub fn init() {
    export("freetnu_kmod_log", kmod_log as usize as u64);
    if crate::ksyms::lookup("__stack_smash_handler").is_none() { export("__stack_smash_handler", stack_smash as usize as u64); }
    crate::drivers::gpu::export_symbols();
    crate::drivers::pcipower::export_symbols();
    crate::compat::gfx::export_symbols();
    crate::drivers::virtio::gpu::export_symbols();
    crate::compat::nvidia::export_symbols();
    let id = build_id();
    if id.is_empty() { crate::klog!("kmod: this kernel has no build id: driver images cannot be loaded"); }
}

/// /proc/modules, and /proc/sys/kernel/kmod_load: root writes a driver name
/// to load its image, `@gfx` for the GPU driver this machine needs, or
/// `@wlan` for those of its wireless cards.
pub const LOAD_ID: u16 = 2100;
pub fn init_files() {
    use crate::fs::vfs::{self, Device, Kind, ProcFile};
    let _ = vfs::create("/proc/modules", Kind::Proc(ProcFile::Modules), 0o444, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/kernel", 0o555, 0, 0);
    let _ = vfs::create("/proc/sys/kernel/kmod_load", Kind::Dev(Device::Attr(LOAD_ID)), 0o200, 0, 0);
    crate::binfmt::init_files();
}

pub fn attr_write(data: &[u8]) -> i64 {
    let Ok(s) = core::str::from_utf8(data) else { return EINVAL };
    let name = s.trim();
    let r = if name == "@gfx" {
        if !crate::proc::cred::capable(CAP_SYS_MODULE) { Err(EPERM) } else { crate::drivers::gpu::load_driver() }
    } else if name == "@wlan" {
        if !crate::proc::cred::capable(CAP_SYS_MODULE) { Err(EPERM) } else { crate::drivers::wlan::load_drivers() }
    } else { load_for_caller(name) };
    match r { Ok(()) => data.len() as i64, Err(e) => e }
}
