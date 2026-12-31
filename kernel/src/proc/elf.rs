//! ELF64 loader: static (ET_EXEC) and position independent / dynamically
//! linked (ET_DYN + PT_INTERP) executables, System V initial stack with the
//! auxiliary vector expected by musl/glibc dynamic loaders. 32-bit i386
//! programs (ELFCLASS32, EM_386) are loaded below 4 GiB with a 32-bit
//! stack and auxiliary vector, and run in compatibility mode.
use super::{USER_STACK_SIZE, USER_STACK_TOP};
use crate::mm::paging::{AddressSpace, Backing, Vma, PROT_EXEC, PROT_READ, PROT_WRITE};
use alloc::string::String;
use alloc::vec::Vec;

pub struct Image { pub entry: u64, pub rsp: u64, pub compat: bool,
    /// made for glibc (its dynamic linker): such a program expects Linux
    /// from uname(2), as FreeBSD gives it to its Linux programs
    pub glibc: bool,
    /// where the arguments start, the environment starts and ends
    pub args: (u64, u64, u64),
    /// the words for the C library (/proc/PID/auxv): where, how many bytes
    pub aux: (u64, u64) }

fn glibc(l: &Loaded) -> bool { l.interp.as_deref().is_some_and(|i| i.rsplit('/').next().is_some_and(|n| n.starts_with("ld-linux"))) }

pub struct Creds { pub uid: u32, pub euid: u32, pub gid: u32, pub egid: u32, pub secure: bool }

fn u16_at(d: &[u8], o: usize) -> u16 { u16::from_le_bytes([d[o], d[o + 1]]) }
fn u32_at(d: &[u8], o: usize) -> u32 { u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) }
fn u64_at(d: &[u8], o: usize) -> u64 { u64::from_le_bytes(d[o..o + 8].try_into().unwrap()) }

/// A file to execute: the start of it, and the object with its pages (large
/// files) or all of it.
pub struct Prog { pub head: Vec<u8>, pub size: usize, pub obj: Option<alloc::sync::Arc<crate::mm::shm::ShmObj>> }

impl Prog {
    pub fn of(node: &crate::fs::vfs::Node, path: &str) -> Result<Prog, i64> {
        use crate::fs::vfs::Kind;
        crate::fs::vfs::ensure(node);
        let id = crate::syscall::fs::stat_node(node).id();
        let mut g = node.inner.lock();
        if !g.loaded { return Err(-5); }
        // a large file in memory: from now on by pages, as mmap does it
        if !g.on_disk && g.vol == 0 {
            if let Kind::File(d) = &g.kind {
                if d.len() as u64 >= crate::fs::diskroot::PAGED_MIN {
                    let o = crate::mm::shm::ShmObj::from_bytes(d).ok_or(-12i64)?;
                    g.kind = Kind::Shm(alloc::sync::Arc::new(o));
                }
            }
        }
        match &g.kind {
            Kind::File(d) => Ok(Prog { size: d.len(), head: d.clone(), obj: None }),
            Kind::Shm(o) => {
                let mut head = alloc::vec![0u8; (o.size() as usize).min(4096)];
                if o.read(0, &mut head) != head.len() { return Err(-5); }
                crate::mm::paging::name_map(o, path, id);
                Ok(Prog { head, size: o.size() as usize, obj: Some(o.clone()) })
            }
            _ => Err(-13),
        }
    }
    /// Bytes [off, off + len), as long as they are in the file.
    fn bytes(&self, off: usize, len: usize) -> Result<alloc::borrow::Cow<'_, [u8]>, i64> {
        let end = off.checked_add(len).filter(|e| *e <= self.size).ok_or(ENOEXEC)?;
        if end <= self.head.len() { return Ok(self.head[off..end].into()); }
        let o = self.obj.as_ref().ok_or(ENOEXEC)?;
        let mut b = Vec::new();
        b.try_reserve_exact(len).map_err(|_| -12i64)?;
        b.resize(len, 0);
        if o.read(off as u64, &mut b) != len { return Err(-5); }
        Ok(b.into())
    }
    /// Map a segment: the pages of the file, private, then zeroes.
    fn segment(&self, space: &AddressSpace, vaddr: u64, off: usize, filesz: usize, memsz: u64, prot: u32) -> Result<(), i64> {
        let (start, end) = (vaddr & !0xfff, (vaddr + memsz + 0xfff) & !0xfff);
        let filled = vaddr + filesz as u64;
        let tail = filled & 0xfff != 0 && memsz > filesz as u64;
        if let (Some(o), true) = (&self.obj, filesz > 0 && off as u64 & 0xfff == vaddr & 0xfff && (!tail || prot & PROT_WRITE != 0)) {
            let split = (filled + 0xfff) & !0xfff;
            // (a segment can begin in the last page of the one before)
            space.munmap(start, end);
            space.add_vma(Vma { start, end: split, prot, backing: Backing::Shm { obj: o.clone(), offset: off as u64 & !0xfff, shared: false }, name: "elf", marks: 0 });
            if end > split { space.add_vma(Vma { start: split, end, prot, backing: Backing::Anon, name: "elf", marks: 0 }); }
            // the rest of the last page is not the file's
            if tail && !space.write(filled, &ZEROES[..(split - filled) as usize]) { return Err(-14); }
            return Ok(());
        }
        if filesz > 0 && off as u64 & 0xfff != vaddr & 0xfff { return Err(ENOEXEC); }
        // the pages with something of the file in them; the rest, which can be
        // any size, comes when it is touched
        let full = if filesz > 0 { (filled + 0xfff) & !0xfff } else { start };
        if end > full { space.munmap(full, end); }
        // map writable first so we can fill it, then set the final protection
        if !space.map_user(start, full - start, crate::mm::paging::prot_flags(prot | PROT_WRITE)) { return Err(-12); }
        for at in (0..filesz).step_by(1 << 20) {
            if !space.write(vaddr + at as u64, &self.bytes(off + at, (filesz - at).min(1 << 20))?) { return Err(-14); }
        }
        space.add_vma(Vma { start, end, prot, backing: Backing::Anon, name: "elf", marks: 0 });
        if prot & PROT_WRITE == 0 { space.mprotect(start, end, prot); }
        Ok(())
    }
}
static ZEROES: [u8; 4096] = [0; 4096];

/// Are bytes [off, off + len) in the file? (Both come from its headers.)
fn inside(off: usize, len: usize, size: usize) -> bool { off.checked_add(len).map_or(false, |e| e <= size) }

pub fn is_elf(d: &[u8]) -> bool { d.len() >= 64 && &d[0..4] == b"\x7fELF" }

const ENOEXEC: i64 = -8;
const PIE_BASE: u64 = 0x0000_5555_5555_4000;

/// Up to `bits` bits of pages: where something is put is not for others to
/// know (ASLR).
fn slide(on: bool, bits: u32) -> u64 {
    let mut b = [0u8; 8];
    if on { crate::fs::file::random_bytes(&mut b); }
    (u64::from_le_bytes(b) & ((1 << bits) - 1)) << 12
}

struct Loaded { base: u64, entry: u64, phdr: u64, phnum: u64, phent: u64, end: u64, interp: Option<String> }

fn load_segments(space: &AddressSpace, f: &Prog, want_base: u64) -> Result<Loaded, i64> {
    let d = &f.head[..];
    if !is_elf(d) || d[4] != 2 || d[5] != 1 { return Err(ENOEXEC); }
    if u16_at(d, 18) != crate::arch::user::MACHINE { return Err(ENOEXEC); }
    let etype = u16_at(d, 16);
    if etype != 2 && etype != 3 { return Err(ENOEXEC); }
    let phoff = u64_at(d, 32) as usize;
    let phent = u16_at(d, 54) as usize;
    let phnum = u16_at(d, 56) as usize;
    if phent != 56 || phnum > 65536 / 56 { return Err(ENOEXEC); }
    let at = u64_at(d, 24);
    let table = f.bytes(phoff, phent * phnum)?;
    let d = &table[..];
    // lowest vaddr for ET_DYN bias
    let mut lo = u64::MAX;
    for i in 0..phnum {
        let o = i * phent;
        if u32_at(d, o) == 1 { lo = lo.min(u64_at(d, o + 16) & !0xfff); }
    }
    if lo == u64::MAX { return Err(ENOEXEC); }
    let bias = if etype == 3 { want_base.wrapping_sub(lo) } else { 0 };
    let mut end = 0u64;
    let mut phdr = 0u64;
    let mut interp = None;
    for i in 0..phnum {
        let o = i * phent;
        let ptype = u32_at(d, o);
        let off = u64_at(d, o + 8) as usize;
        let vaddr = u64_at(d, o + 16).wrapping_add(bias);
        let filesz = u64_at(d, o + 32) as usize;
        let memsz = u64_at(d, o + 40);
        match ptype {
            3 => { // PT_INTERP
                if filesz > 4096 { return Err(ENOEXEC); }
                let s = f.bytes(off, filesz)?;
                let s = s.split(|&c| c == 0).next().unwrap_or(&[]);
                interp = Some(String::from(core::str::from_utf8(s).map_err(|_| ENOEXEC)?));
            }
            6 => phdr = vaddr, // PT_PHDR
            1 => {
                let flags = u32_at(d, o + 4);
                if !crate::mm::paging::user_range(vaddr, memsz) || vaddr < 0x1000 || !inside(off, filesz, f.size) || memsz < filesz as u64 { return Err(ENOEXEC); }
                let mut prot = 0;
                if flags & 4 != 0 { prot |= PROT_READ; }
                if flags & 2 != 0 { prot |= PROT_WRITE; }
                if flags & 1 != 0 { prot |= PROT_EXEC; }
                f.segment(space, vaddr, off, filesz, memsz, prot)?;
                if off == 0 || (phoff >= off && phoff < off + filesz) { if phdr == 0 { phdr = vaddr + (phoff - off) as u64; } }
                end = end.max(vaddr + memsz);
            }
            _ => {}
        }
    }
    Ok(Loaded { base: bias.wrapping_add(lo), entry: at.wrapping_add(bias), phdr, phnum: phnum as u64, phent: phent as u64, end, interp })
}

/// Load `d` into `space`. `read_interp` resolves the PT_INTERP path.
pub fn load(space: &AddressSpace, f: &Prog, argv: &[String], envp: &[String], execfn: &str, cr: &Creds,
            read_interp: &dyn Fn(&str) -> Result<Prog, i64>) -> Result<Image, i64> {
    if is_elf(&f.head) && f.head[4] == 1 { return load32(space, f, argv, envp, execfn, cr, read_interp); }
    // (debuggers ask for the same places each time; a set-id program does not listen)
    let fixed = crate::proc::current_pid() != 0 && crate::proc::with_current(|p| p.persona & 0x4_0000 != 0) && !cr.secure; // ADDR_NO_RANDOMIZE
    let random = crate::sysctl::RANDOMIZE.get() != 0 && !fixed;
    let main = load_segments(space, f, PIE_BASE + slide(random, 28))?;
    // mappings go downwards from here, the dynamic linker is right above
    let top = crate::mm::paging::MMAP_TOP - slide(random, 28);
    space.mmap_top.store(top, core::sync::atomic::Ordering::Relaxed);
    let mut entry = main.entry;
    let mut at_base = 0;
    if let Some(ip) = &main.interp {
        let idata = read_interp(ip)?;
        let li = load_segments(space, &idata, top + slide(random, 8))?;
        if li.interp.is_some() { return Err(ENOEXEC); }
        entry = li.entry;
        at_base = li.base;
    }

    // the clock (vdso.rs)
    let vdso = space.find_free(8192).ok_or(-12i64)?;
    let own = super::with_current(|p| p.ns.time.is_some());
    for (i, (name, prot)) in [("vvar", PROT_READ), ("vdso", PROT_READ | PROT_EXEC)].into_iter().enumerate() {
        let at = vdso + i as u64 * 4096;
        space.add_vma(Vma { start: at, end: at + 4096, prot, backing: Backing::Shm { obj: if own && i == 0 { crate::vdso::plain() } else { crate::vdso::pages() }.clone(), offset: i as u64 * 4096, shared: false }, name, marks: 0 });
    }

    // stack: demand paged, the top 64 KiB populated now
    // (32 MiB at the end stay free: macOS programs want pages at 0x7fffffe00000)
    let stack_top = USER_STACK_TOP - (32 << 20) - slide(random, 22);
    let stack_base = stack_top - USER_STACK_SIZE;
    space.add_vma(Vma { start: stack_base, end: stack_top, prot: PROT_READ | PROT_WRITE, backing: Backing::Anon, name: "stack", marks: 0 });
    if !space.map_user(stack_top - 0x10000, 0x10000, crate::mm::paging::prot_flags(PROT_READ | PROT_WRITE)) { return Err(-12); }
    let mut sp = stack_top;
    let push_bytes = |b: &[u8], sp: &mut u64| -> u64 {
        *sp -= b.len() as u64;
        space.write(*sp, b);
        *sp
    };
    let push_str = |s: &str, sp: &mut u64| -> u64 {
        let mut b = Vec::with_capacity(s.len() + 1);
        b.extend_from_slice(s.as_bytes());
        b.push(0);
        push_bytes(&b, sp)
    };
    // As Linux lays them out, upwards: argv[0] .. argv[n-1], envp[0] ..
    // envp[m-1], the file name; each string right after the one before.
    // Programs that rename themselves rely on it: Wine's preloader moves its
    // arguments down by argv[1] - argv[0], and setproctitle() in sshd, nginx
    // and PostgreSQL writes over argv and the environment as one block.
    let execfn_p = push_str(execfn, &mut sp);
    let mut env_ptrs: Vec<u64> = envp.iter().rev().map(|e| push_str(e, &mut sp)).collect();
    env_ptrs.reverse();
    let mut arg_ptrs: Vec<u64> = argv.iter().rev().map(|a| push_str(a, &mut sp)).collect();
    arg_ptrs.reverse();
    let env = env_ptrs.first().copied().unwrap_or(execfn_p);
    let args = (arg_ptrs.first().copied().unwrap_or(env), env, execfn_p);
    let platform = push_str(crate::arch::user::PLATFORM, &mut sp);
    let mut rnd = [0u8; 16];
    crate::fs::file::random_bytes(&mut rnd);
    let random_at = push_bytes(&rnd, &mut sp);
    sp &= !0xF;
    let (hwcap, hwcap2) = crate::arch::user::hwcap();
    let auxv: [(u64, u64); 21] = [
        (33, vdso + 4096), // AT_SYSINFO_EHDR
        (3, main.phdr), (4, main.phent), (5, main.phnum), (6, 4096), (7, at_base), (8, 0), (9, main.entry),
        (11, cr.uid as u64), (12, cr.euid as u64), (13, cr.gid as u64), (14, cr.egid as u64),
        (16, hwcap), (26, hwcap2), (17, 100), (23, cr.secure as u64), (25, random_at), (31, execfn_p), (15, platform),
        (51, crate::arch::user::LEAST_STACK), // AT_MINSIGSTKSZ
        (0, 0),
    ];
    let mut table: Vec<u64> = Vec::new();
    table.push(arg_ptrs.len() as u64);
    table.extend(&arg_ptrs);
    table.push(0);
    table.extend(&env_ptrs);
    table.push(0);
    for (k, v) in auxv.iter() { table.push(*k); table.push(*v); }
    if table.len() % 2 == 1 { sp -= 8; }
    sp -= (table.len() * 8) as u64;
    let bytes: Vec<u8> = table.iter().flat_map(|w| w.to_le_bytes()).collect();
    if stack_top - sp > 0x10000 - 0x100 {
        // large environments: make sure the pages exist
        if !space.map_user(sp & !0xfff, stack_top - 0x10000 - (sp & !0xfff), crate::mm::paging::prot_flags(PROT_READ | PROT_WRITE)) { return Err(-7); }
    }
    if !space.write(sp, &bytes) { return Err(-14); }
    if stack_top - sp > USER_STACK_SIZE / 4 { return Err(-7); } // E2BIG

    let brk = (main.end + 0xfff) & !0xfff;
    let brk = brk + 0x1000 + slide(random, 13);
    for b in &space.brk { b.store(brk, core::sync::atomic::Ordering::Relaxed); }
    let aux = 16 * auxv.len() as u64;
    Ok(Image { entry, rsp: sp, compat: false, glibc: glibc(&main), args, aux: (sp + bytes.len() as u64 - aux, aux) })
}

// ------------------------------------------------------------ i386

const PIE_BASE32: u64 = 0x5655_6000;
const INTERP_BASE32: u64 = 0xf7f0_0000;
pub const STACK_TOP32: u64 = 0xffff_e000;

fn load_segments32(space: &AddressSpace, f: &Prog, want_base: u64) -> Result<Loaded, i64> {
    let d = &f.head[..];
    if !is_elf(d) || d.len() < 52 || d[4] != 1 || d[5] != 1 { return Err(ENOEXEC); }
    if u16_at(d, 18) != 3 || !cfg!(target_arch = "x86_64") { return Err(ENOEXEC); } // EM_386
    let etype = u16_at(d, 16);
    if etype != 2 && etype != 3 { return Err(ENOEXEC); }
    let phoff = u32_at(d, 28) as usize;
    let phent = u16_at(d, 42) as usize;
    let phnum = u16_at(d, 44) as usize;
    if phent != 32 || phnum > 65536 / 32 { return Err(ENOEXEC); }
    let at = u32_at(d, 24) as u64;
    let table = f.bytes(phoff, phent * phnum)?;
    let d = &table[..];
    let mut lo = u64::MAX;
    for i in 0..phnum {
        let o = i * phent;
        if u32_at(d, o) == 1 { lo = lo.min(u32_at(d, o + 8) as u64 & !0xfff); }
    }
    if lo == u64::MAX { return Err(ENOEXEC); }
    let bias = if etype == 3 { want_base.wrapping_sub(lo) } else { 0 };
    let (mut end, mut phdr, mut interp) = (0u64, 0u64, None);
    for i in 0..phnum {
        let o = i * phent;
        let ptype = u32_at(d, o);
        let off = u32_at(d, o + 4) as usize;
        let vaddr = (u32_at(d, o + 8) as u64).wrapping_add(bias);
        let filesz = u32_at(d, o + 16) as usize;
        let memsz = u32_at(d, o + 20) as u64;
        match ptype {
            3 => {
                if filesz > 4096 { return Err(ENOEXEC); }
                let s = f.bytes(off, filesz)?;
                let s = s.split(|&c| c == 0).next().unwrap_or(&[]);
                interp = Some(String::from(core::str::from_utf8(s).map_err(|_| ENOEXEC)?));
            }
            6 => phdr = vaddr,
            1 => {
                let flags = u32_at(d, o + 24);
                if vaddr + memsz > STACK_TOP32 || vaddr < 0x1000 || !inside(off, filesz, f.size) || memsz < filesz as u64 { return Err(ENOEXEC); }
                let mut prot = 0;
                if flags & 4 != 0 { prot |= PROT_READ; }
                if flags & 2 != 0 { prot |= PROT_WRITE; }
                if flags & 1 != 0 { prot |= PROT_EXEC; }
                f.segment(space, vaddr, off, filesz, memsz, prot)?;
                if off == 0 || (phoff >= off && phoff < off + filesz) { if phdr == 0 { phdr = vaddr + (phoff - off) as u64; } }
                end = end.max(vaddr + memsz);
            }
            _ => {}
        }
    }
    Ok(Loaded { base: bias.wrapping_add(lo), entry: at.wrapping_add(bias), phdr, phnum: phnum as u64, phent: phent as u64, end, interp })
}

/// A 32-bit program: image, dynamic loader, stack and auxiliary vector below 4 GiB.
fn load32(space: &AddressSpace, f: &Prog, argv: &[String], envp: &[String], execfn: &str, cr: &Creds,
          read_interp: &dyn Fn(&str) -> Result<Prog, i64>) -> Result<Image, i64> {
    space.compat.store(true, core::sync::atomic::Ordering::Relaxed);
    let main = load_segments32(space, f, PIE_BASE32)?;
    let mut entry = main.entry;
    let mut at_base = 0;
    if let Some(ip) = &main.interp {
        let idata = read_interp(ip)?;
        let li = load_segments32(space, &idata, INTERP_BASE32)?;
        if li.interp.is_some() { return Err(ENOEXEC); }
        entry = li.entry;
        at_base = li.base;
    }
    let top = STACK_TOP32;
    space.add_vma(Vma { start: top - USER_STACK_SIZE, end: top, prot: PROT_READ | PROT_WRITE, backing: Backing::Anon, name: "stack", marks: 0 });
    if !space.map_user(top - 0x10000, 0x10000, crate::mm::paging::prot_flags(PROT_READ | PROT_WRITE)) { return Err(-12); }
    let mut sp = top;
    let push_bytes = |b: &[u8], sp: &mut u64| -> u64 { *sp -= b.len() as u64; space.write(*sp, b); *sp };
    let push_str = |s: &str, sp: &mut u64| -> u64 {
        let mut b = Vec::with_capacity(s.len() + 1);
        b.extend_from_slice(s.as_bytes());
        b.push(0);
        push_bytes(&b, sp)
    };
    // (the order of the strings: see load())
    let execfn_p = push_str(execfn, &mut sp);
    let mut env_ptrs: Vec<u64> = envp.iter().rev().map(|e| push_str(e, &mut sp)).collect();
    env_ptrs.reverse();
    let mut arg_ptrs: Vec<u64> = argv.iter().rev().map(|a| push_str(a, &mut sp)).collect();
    arg_ptrs.reverse();
    let env = env_ptrs.first().copied().unwrap_or(execfn_p);
    let args = (arg_ptrs.first().copied().unwrap_or(env), env, execfn_p);
    let platform = push_str("i686", &mut sp);
    let mut rnd = [0u8; 16];
    crate::fs::file::random_bytes(&mut rnd);
    let random = push_bytes(&rnd, &mut sp);
    sp &= !0xF;
    let hwcap = crate::arch::cpu::cpuid(1, 0).edx as u64;
    let auxv: [(u64, u64); 19] = [
        (3, main.phdr), (4, main.phent), (5, main.phnum), (6, 4096), (7, at_base), (8, 0), (9, main.entry),
        (11, cr.uid as u64), (12, cr.euid as u64), (13, cr.gid as u64), (14, cr.egid as u64),
        (16, hwcap), (17, 100), (23, cr.secure as u64), (25, random), (31, execfn_p), (15, platform),
        (51, 2048), (0, 0),
    ];
    let mut table: Vec<u32> = Vec::new();
    table.push(arg_ptrs.len() as u32);
    table.extend(arg_ptrs.iter().map(|&p| p as u32));
    table.push(0);
    table.extend(env_ptrs.iter().map(|&p| p as u32));
    table.push(0);
    for (k, v) in auxv.iter() { table.push(*k as u32); table.push(*v as u32); }
    sp -= (table.len() * 4) as u64;
    sp &= !0xF;
    let bytes: Vec<u8> = table.iter().flat_map(|w| w.to_le_bytes()).collect();
    if top - sp > 0x10000 - 0x100 {
        if !space.map_user(sp & !0xfff, top - 0x10000 - (sp & !0xfff), crate::mm::paging::prot_flags(PROT_READ | PROT_WRITE)) { return Err(-7); }
    }
    if !space.write(sp, &bytes) { return Err(-14); }
    if top - sp > USER_STACK_SIZE / 4 { return Err(-7); }
    let brk = ((main.end + 0xfff) & !0xfff) + 0x1000;
    for b in &space.brk { b.store(brk, core::sync::atomic::Ordering::Relaxed); }
    let aux = 8 * auxv.len() as u64;
    Ok(Image { entry, rsp: sp, compat: true, glibc: glibc(&main), args, aux: (sp + bytes.len() as u64 - aux, aux) })
}
