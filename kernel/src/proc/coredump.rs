//! What is left of a program that a signal ended (core(5)): an ELF file with
//! its registers and memory, in a file or, if core_pattern begins with '|',
//! given to a program (systemd-coredump).

use super::{signal::Info, with_current, Process, State, PROCS};
use crate::fs::file::{self, FileKind, FileRef, Io};
use crate::fs::vfs::{self, Kind};
use crate::mm::paging::{AddressSpace, Backing, Vma, NODUMP};
use crate::sysctl::{self, knobs};
use alloc::{boxed::Box, format, string::String, string::ToString, sync::Arc, vec, vec::Vec};
use core::sync::atomic::{AtomicU32, Ordering};

/// What a program has in its dump unless it says otherwise: private and shared
/// anonymous memory, the headers of its files, private large pages.
pub const FILTER: u32 = 0x33;

struct About { pid: u32, tid: u32, seen: u32, seen_tid: u32, uid: u32, gid: u32, name: String, exe: String, most: u64, dumpable: u32, filter: u32, space: Arc<AddressSpace> }

fn note(out: &mut Vec<u8>, name: &str, kind: u32, data: &[u8]) {
    for v in [name.len() as u32 + 1, data.len() as u32, kind] { out.extend_from_slice(&v.to_le_bytes()); }
    for b in [name.as_bytes(), data] {
        out.extend_from_slice(b);
        if core::ptr::eq(b, name.as_bytes()) { out.push(0); }
        while out.len() % 4 != 0 { out.push(0); }
    }
}

/// The registers of one thread: NT_PRSTATUS and what belongs to it.
fn thread(out: &mut Vec<u8>, p: &Process, sig: u32, info: Option<&Info>, first: impl FnOnce(&mut Vec<u8>)) {
    use crate::arch::user::{get_set, set_size};
    let ns = p.ns.pid.clone();
    let mut b = Vec::new();
    for v in [sig as i32, info.map_or(0, |i| i.code), info.map_or(0, |i| i.errno), sig as i32] { b.extend_from_slice(&v.to_le_bytes()); }
    for v in [p.sig.pending, p.sig.mask] { b.extend_from_slice(&v.to_le_bytes()); }
    for v in [p.pid, p.ppid, p.pgid, p.sid] { b.extend_from_slice(&super::ns::inner(&ns, v).to_le_bytes()); }
    for us in [p.cpu_us, 0, p.child_us, 0] { for v in [us / 1_000_000, us % 1_000_000] { b.extend_from_slice(&v.to_le_bytes()); } }
    b.extend_from_slice(&get_set(p, 1, 0));
    b.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
    note(out, "CORE", 1, &b);
    first(out);
    for (name, kind) in [("CORE", 2u32), ("LINUX", 0x202), ("LINUX", 0x401)] {
        if let Some(n) = set_size(p, kind as u64) { note(out, name, kind, &get_set(p, kind as u64, n as usize)); }
    }
}

/// Where the mapping has its file, and which: for NT_FILE.
fn file_of(v: &Vma, exe: &str) -> Option<(u64, String)> {
    let off = match &v.backing { Backing::File { offset, .. } | Backing::Shm { offset, .. } => *offset, _ => 0 };
    crate::mm::paging::map_name(&v.backing).map(|n| (off, n)).or_else(|| (v.name == "elf").then(|| (off, exe.into())))
}

/// How much of a mapping goes into the dump.
fn wanted(sp: &AddressSpace, v: &Vma, filter: u32) -> u64 {
    let all = v.end - v.start;
    if v.name == "vdso" { return all; }
    if v.marks & NODUMP != 0 { return 0; }
    match &v.backing {
        Backing::Anon if v.name != "elf" => if filter & 1 != 0 { all } else { 0 },
        Backing::Shm { shared: true, .. } => if filter & if crate::mm::paging::map_name(&v.backing).is_some() { 8 } else { 2 } != 0 { all } else { 0 },
        Backing::Anon | Backing::File { .. } | Backing::Shm { .. } => {
            // (a file whose pages the program changed is its own memory)
            if filter & 4 != 0 || filter & 1 != 0 && (v.prot & 2 != 0 || sp.usage(v.start, v.end).anon != 0 && v.name != "elf") { return all; }
            let mut m = [0u8; 4];
            if filter & 16 != 0 && v.prot & 1 != 0 && file_of(v, "").is_none_or(|f| f.0 == 0) && sp.read(v.start, &mut m) && m == *b"\x7fELF" { 4096 } else { 0 }
        }
        _ => 0,
    }
}

/// Headers and notes; then what of the memory follows, and where.
fn head(a: &About, info: &Info) -> Option<(Vec<u8>, Vec<(u64, u64, u64)>)> {
    let sp = &a.space;
    let list: Vec<Vma> = sp.vmas.lock().iter().filter(|v| v.name != "vvar").cloned().collect();
    let mut notes = Vec::new();
    let (aux, args) = with_current(|p| (p.aux_at, p.cmdline.clone()));
    {
        let procs = PROCS.lock();
        let me = procs.get(&a.tid)?;
        let ns = me.ns.pid.clone();
        thread(&mut notes, me, info.sig, Some(info), |out| {
            let mut b = vec![0u8, b'R', 0, 0, 0, 0, 0, 0];
            b.extend_from_slice(&0u64.to_le_bytes());
            for v in [me.ruid, me.rgid, super::ns::inner(&ns, a.pid), super::ns::inner(&ns, me.ppid), super::ns::inner(&ns, me.pgid), super::ns::inner(&ns, me.sid)] { b.extend_from_slice(&v.to_le_bytes()); }
            let mut n = [0u8; 16]; for (d, s) in n[..15].iter_mut().zip(a.name.bytes()) { *d = s; }
            let mut l = [0u8; 80]; for (d, s) in l[..79].iter_mut().zip(args.join(" ").bytes()) { *d = s; }
            b.extend_from_slice(&n); b.extend_from_slice(&l);
            note(out, "CORE", 3, &b);
            note(out, "CORE", 0x5349_4749, &info.seen(&ns));
            let mut v = vec![0u8; aux.1.min(1024) as usize];
            if sp.read(aux.0, &mut v) { note(out, "CORE", 6, &v); }
            let files: Vec<(u64, u64, u64, String)> = list.iter().filter_map(|v| file_of(v, &a.exe).map(|(o, n)| (v.start, v.end, o / 4096, n))).collect();
            let mut b = Vec::new();
            for v in [files.len() as u64, 4096] { b.extend_from_slice(&v.to_le_bytes()); }
            for f in &files { for v in [f.0, f.1, f.2] { b.extend_from_slice(&v.to_le_bytes()); } }
            for f in &files { b.extend_from_slice(f.3.as_bytes()); b.push(0); }
            note(out, "CORE", 0x4649_4c45, &b);
        });
        for p in procs.values().filter(|p| p.tgid == a.pid && p.pid != a.tid && !matches!(p.state, State::Zombie(_))) { thread(&mut notes, p, 0, None, |_| {}); }
    }
    let n = list.len() + 1;
    // (more than fit into e_phnum are told by the first section header)
    let many = n >= 0xffff;
    let start = 64 + 56 * n as u64;
    let mut h = Vec::with_capacity(start as usize + notes.len());
    h.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let half = |h: &mut Vec<u8>, v: u16| h.extend_from_slice(&v.to_le_bytes());
    half(&mut h, 4); half(&mut h, if cfg!(target_arch = "aarch64") { 183 } else { 62 });
    h.extend_from_slice(&1u32.to_le_bytes());
    let mut at = (start + notes.len() as u64).next_multiple_of(4096);
    let sizes: Vec<u64> = list.iter().map(|v| wanted(sp, v, a.filter)).collect();
    let end = at + sizes.iter().sum::<u64>();
    for v in [0, 64, if many { end } else { 0 }] { h.extend_from_slice(&v.to_le_bytes()); }
    h.extend_from_slice(&0u32.to_le_bytes());
    for v in [64, 56, n.min(0xffff) as u16, 64, many as u16, 0] { half(&mut h, v); }
    let seg = |h: &mut Vec<u8>, kind: u32, flags: u32, w: [u64; 6]| { h.extend_from_slice(&kind.to_le_bytes()); h.extend_from_slice(&flags.to_le_bytes()); for v in w { h.extend_from_slice(&v.to_le_bytes()); } };
    seg(&mut h, 4, 0, [start, 0, 0, notes.len() as u64, 0, 4]);
    let mut parts = Vec::new();
    for (v, size) in list.iter().zip(sizes) {
        seg(&mut h, 1, (v.prot & 1) << 2 | v.prot & 2 | (v.prot & 4) >> 2, [at, v.start, 0, size, v.end - v.start, 4096]);
        if size != 0 { parts.push((at, v.start, size)); }
        at += size;
    }
    h.extend_from_slice(&notes);
    if many { parts.push((end, 0, n as u64)); }
    Some((h, parts))
}

/// Where a dump goes: a file takes what is there, a pipe also the gaps.
struct Out { f: FileRef, at: u64, pipe: bool, most: u64, reader: u32 }
impl Out {
    fn put(&mut self, mut b: &[u8]) -> bool {
        while !b.is_empty() {
            let left = self.most.saturating_sub(self.at).min(b.len() as u64) as usize;
            if left == 0 { return false; }
            let n = if self.pipe { left.min(65536) } else { left };
            match file::write(&self.f, &b[..n]) {
                Io::Done(n) if n > 0 => { self.at += n as u64; b = &b[n as usize..]; }
                Io::Done(-11) | Io::Block(_) if self.pipe => if !self.wait() { return false; },
                _ => return false,
            }
        }
        true
    }
    /// The program that reads has to come forward. False: it is gone, or this one was killed.
    fn wait(&self) -> bool {
        crate::kthread::ksleep(self as *const _ as usize, 5, false);
        !with_current(|p| p.kill.is_some()) && PROCS.lock().get(&self.reader).is_some_and(|p| !matches!(p.state, State::Zombie(_)))
    }
    fn skip(&mut self, to: u64) -> bool {
        if self.pipe { let none = [0u8; 4096]; while self.at < to { let n = (to - self.at).min(4096) as usize; if !self.put(&none[..n]) { return false; } } }
        else { self.at = to; self.f.lock().offset = to; }
        true
    }
}

/// core_pattern with what its % stand for.
fn name(pattern: &str, a: &About, sig: u32) -> String {
    let mut out = String::new();
    let mut it = pattern.chars();
    let mut numbered = false;
    while let Some(c) = it.next() {
        if c != '%' { out.push(c); continue; }
        match it.next() {
            None => break,
            Some('%') => out.push('%'),
            Some('p') => { numbered = true; out += &a.seen.to_string(); }
            Some('P') => out += &a.pid.to_string(),
            Some('i') => out += &a.seen_tid.to_string(),
            Some('I') => out += &a.tid.to_string(),
            Some('u') => out += &a.uid.to_string(),
            Some('g') => out += &a.gid.to_string(),
            Some('d') => out += &a.dumpable.to_string(),
            Some('s') => out += &sig.to_string(),
            Some('t') => out += &(crate::time::now_ns() / 1_000_000_000).to_string(),
            Some('c') => out += &if a.most == u64::MAX { String::from("18446744073709551615") } else { a.most.to_string() },
            Some('C') => out += &crate::arch::smp::this().id.to_string(),
            Some('h') => out += &crate::syscall::process::name_of(false),
            Some('e') => out.extend(a.name.chars().map(|c| if c == '/' { '!' } else { c })),
            Some('f') => out.extend(a.exe.rsplit('/').next().unwrap_or("").chars()),
            Some('E') => out.extend(a.exe.chars().map(|c| if c == '/' { '!' } else { c })),
            Some(_) => {}
        }
    }
    if !pattern.starts_with('|') && !numbered && knobs::CORE_USES_PID.get() != 0 { out += &format!(".{}", a.seen); }
    out
}

/// The file of a dump: made anew, or an ordinary one of the user's own.
fn open(path: &str, a: &About) -> Option<FileRef> {
    // (what a program with more rights leaves behind is root's, and at a sure place)
    if a.dumpable == 2 && !path.starts_with('/') { return None; }
    let mut at = crate::syscall::path::resolve_at(-100, path, false).ok()?;
    if at.check_rw().is_err() { return None; }
    let node = match at.node() {
        Ok(n) => {
            {
                let g = n.inner.lock();
                if !matches!(g.kind, Kind::File(_) | Kind::Shm(_)) || g.uid != a.uid || g.nlink != 1 || a.dumpable == 2 { return None; }
            }
            if !vfs::access(&n, a.uid, a.gid, 2) { return None; }
            let n = at.node_w(true).ok()?;
            { let mut g = n.inner.lock(); match &mut g.kind { Kind::File(d) => d.clear(), Kind::Shm(o) => o.truncate(0), _ => {} } g.loaded = true; g.t.m = vfs::stamp(); g.mark(0); }
            n
        }
        Err(_) => {
            let (dir, name) = at.creatable().ok()?;
            let n = vfs::create_in(&dir, &name, Kind::File(Vec::new()), 0o600, if a.dumpable == 2 { 0 } else { a.uid }, if a.dumpable == 2 { 0 } else { a.gid }).ok()?;
            at.created(n.clone());
            n
        }
    };
    let f = file::open_node(node, at.path.clone(), file::O_RDWR);
    at.opened(&f);
    Some(f)
}

/// Dumps that are being written to programs.
static PIPES: AtomicU32 = AtomicU32::new(0);

/// The current process is about to end by `info`: write what is left of it.
/// The caller holds nothing. True: it was written (WCOREDUMP).
pub fn dump(info: &Info) -> bool {
    let pattern = sysctl::text("kernel/core_pattern");
    let piped = pattern.starts_with('|');
    let Some(a) = with_current(|p| {
        let most = p.limits[4].0;
        let how = if p.dumpable == 1 { 1 } else { knobs::SUID_DUMPABLE.get() as u32 };
        if !piped && most < 4096 || how == 0 || p.kthread || p.c32.on || p.kill.is_some() || pattern.is_empty() { return None; }
        let ns = &p.ns.pid;
        Some(About { pid: p.tgid, tid: p.pid, seen: super::ns::inner(ns, p.tgid), seen_tid: super::ns::inner(ns, p.pid), uid: p.uid, gid: p.gid, name: p.name.clone(), exe: p.exe.clone(),
            most, dumpable: how, filter: p.dump_filter, space: p.space.clone()? })
    }) else { return false };
    if !crate::kthread::can_sleep() { return false; }
    let mut out = if piped {
        let words: Vec<String> = pattern[1..].split_ascii_whitespace().map(|w| name(w, &a, info.sig)).collect();
        if words.is_empty() || !words[0].starts_with('/') { return false; }
        let limit = knobs::CORE_PIPE.get() as u32;
        if limit != 0 && PIPES.load(Ordering::Relaxed) >= limit { crate::klog!("Pid {}({}) over core_pipe_limit", a.pid, a.name); return false; }
        let (r, w) = file::new_pipe();
        w.lock().flags |= file::O_NONBLOCK;
        if let FileKind::PipeWrite(p) = &w.lock().kind { p.lock().cap = 1 << 20; }
        let args: Vec<&str> = words.iter().map(|w| w.as_str()).collect();
        let Ok(pid) = super::helper(args[0], &args, Some(r)) else { return false };
        PIPES.fetch_add(1, Ordering::Relaxed);
        Out { f: w, at: 0, pipe: true, most: u64::MAX, reader: pid }
    } else {
        let Some(f) = open(&name(&pattern, &a, info.sig), &a) else { return false };
        Out { f, at: 0, pipe: false, most: a.most, reader: 0 }
    };
    let done = write(&a, info, &mut out);
    if out.pipe {
        let (reader, wait) = (out.reader, knobs::CORE_PIPE.get() != 0);
        out.f = file::new_pipe().1; // (its end of the pipe is closed: that was all)
        // it looks at /proc/PID, too
        let end = Out { f: out.f.clone(), at: 0, pipe: true, most: 0, reader };
        while wait && end.wait() {}
        PIPES.fetch_sub(1, Ordering::Relaxed);
    } else {
        // (what is missing at the end is a gap)
        if let Some(n) = file::node_of(&out.f) { let mut g = n.inner.lock(); g.mark(0); }
    }
    crate::klog!("{}[{}]: core dump{}", a.name, a.pid, if done { "" } else { " not complete" });
    true
}

fn write(a: &About, info: &Info, out: &mut Out) -> bool {
    let Some((h, parts)) = head(a, info) else { return false };
    if !out.put(&h) { return false; }
    let mut page = Box::new([0u8; 4096]);
    for (at, from, size) in parts {
        let own = a.space.find_vma(from).is_some_and(|v| matches!(v.backing, Backing::Anon));
        if !out.skip(at) { return false; }
        if from == 0 {
            // the first section header, with the number of segments
            let mut s = [0u8; 64];
            s[32..40].copy_from_slice(&1u64.to_le_bytes());
            s[44..48].copy_from_slice(&(size as u32).to_le_bytes());
            if !out.put(&s) { return false; }
            continue;
        }
        for i in 0..size / 4096 {
            let v = from + i * 4096;
            // (what was never touched is empty, and stays a gap)
            if own && a.space.page_info(v, false) >> 62 == 0 || !a.space.read(v, &mut page[..]) || page.iter().all(|b| *b == 0) { continue; }
            if !out.skip(at + i * 4096) || !out.put(&page[..]) { return false; }
            if i % 256 == 255 { crate::kthread::yield_now(); if with_current(|p| p.kill.is_some()) { return false; } }
        }
        // (the end of a file has to be there)
        if out.at < at + size { if !out.skip(at + size - 1) || !out.put(&[0]) { return false; } }
    }
    true
}
