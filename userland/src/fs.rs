//! Filesystem helpers.
use crate::sys::{self, Stat};
use alloc::string::String;
use alloc::vec::Vec;

pub struct File { pub fd: i32 }
impl File {
    pub fn open(path: &str) -> Result<File, i64> { let r = sys::open(path, sys::O_RDONLY, 0); if r < 0 { Err(r) } else { Ok(File { fd: r as i32 }) } }
    pub fn create(path: &str, mode: u32) -> Result<File, i64> { let r = sys::open(path, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, mode); if r < 0 { Err(r) } else { Ok(File { fd: r as i32 }) } }
    pub fn append(path: &str) -> Result<File, i64> { let r = sys::open(path, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o644); if r < 0 { Err(r) } else { Ok(File { fd: r as i32 }) } }
    pub fn read_all(&self) -> Vec<u8> {
        // regular files: one allocation of the right size (growing by doubling
        // leaves the brk heap holding every smaller copy: ~2x the file)
        let size = sys::fstat(self.fd).ok().filter(|st| st.mode & 0o170000 == 0o100000).map(|st| st.size as usize).unwrap_or(0);
        let mut out = Vec::new();
        if size > 0 {
            if out.try_reserve_exact(size).is_err() { return out; }
            unsafe { out.set_len(size); }
            let mut got = 0;
            while got < size { let n = sys::read(self.fd, &mut out[got..]); if n <= 0 { break; } got += n as usize; }
            out.truncate(got);
            if got < size { return out; }
        }
        let mut buf = alloc::vec![0u8; 16384];
        loop { let n = sys::read(self.fd, &mut buf); if n <= 0 { break; } out.extend_from_slice(&buf[..n as usize]); }
        out
    }
    pub fn write(&self, d: &[u8]) -> bool { crate::io::write_all(self.fd, d) }
}
impl Drop for File { fn drop(&mut self) { sys::close(self.fd); } }

pub fn read(path: &str) -> Result<Vec<u8>, i64> { Ok(File::open(path)?.read_all()) }
/// The disks or partitions that block device `name` is made of: itself, or for
/// a mapped one (dm-0) those below it.
pub fn block_below(name: &str) -> Vec<String> {
    let l = if name.starts_with("dm-") { read_dir(&alloc::format!("/sys/block/{}/slaves", name)).unwrap_or_default() } else { Vec::new() };
    if l.is_empty() { return alloc::vec![String::from(name)]; }
    l.iter().flat_map(|e| block_below(&e.name)).collect()
}
pub fn read_to_string(path: &str) -> Result<String, i64> { read(path).map(|v| String::from_utf8_lossy(&v).into_owned()) }
pub fn write(path: &str, data: &[u8]) -> Result<(), i64> { let f = File::create(path, 0o644)?; if f.write(data) { Ok(()) } else { Err(-5) } }
pub fn write_mode(path: &str, data: &[u8], mode: u32) -> Result<(), i64> { let f = File::create(path, mode)?; if f.write(data) { Ok(()) } else { Err(-5) } }
/// A new empty file in /tmp under a name nobody can know: a fixed one could be
/// a link that somebody else left there. The caller deletes it.
pub fn temp_file(what: &str, mode: u32) -> Result<String, i64> {
    for _ in 0..8 {
        let mut b = [0u8; 8];
        let r = File::open("/dev/urandom")?;
        if sys::read(r.fd, &mut b) != 8 { return Err(-5); }
        let p = alloc::format!("/tmp/.{}-{:016x}", what, u64::from_le_bytes(b));
        let fd = sys::open(&p, sys::O_WRONLY | sys::O_CREAT | sys::O_CLOEXEC | 0o200 | 0o400000, mode); // O_EXCL, O_NOFOLLOW
        if fd >= 0 { sys::close(fd as i32); return Ok(p); }
        if fd != -17 { return Err(fd); }
    }
    Err(-17)
}
/// A script given to the shell, from such a file.
pub fn run_script(what: &str, data: &[u8]) -> Result<i32, i64> {
    let p = temp_file(what, 0o700)?;
    let r = write(&p, data).map(|_| crate::process::run(&["/bin/tsh", &p]));
    sys::unlink(&p);
    r
}
pub fn append(path: &str, data: &[u8]) -> Result<(), i64> { let f = File::append(path)?; if f.write(data) { Ok(()) } else { Err(-5) } }
pub fn exists(path: &str) -> bool { sys::stat(path).is_ok() }
pub fn is_dir(path: &str) -> bool { sys::stat(path).map(|s| s.is_dir()).unwrap_or(false) }

pub struct DirEntry { pub name: String, pub ino: u64, pub kind: u8 }
impl DirEntry { pub fn is_dir(&self) -> bool { self.kind == 4 } }

/// List a directory (without "." and "..").
pub fn read_dir(path: &str) -> Result<Vec<DirEntry>, i64> {
    let fd = sys::open(path, sys::O_RDONLY | sys::O_DIRECTORY, 0);
    if fd < 0 { return Err(fd); }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 8192];
    loop {
        let n = unsafe { sys::syscall3(sys::SYS_GETDENTS64, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64) };
        if n <= 0 { break; }
        let mut pos = 0usize;
        while pos < n as usize {
            let r = &buf[pos..];
            let ino = u64::from_le_bytes(r[0..8].try_into().unwrap());
            let reclen = u16::from_le_bytes([r[16], r[17]]) as usize;
            let kind = r[18];
            let nend = r[19..reclen].iter().position(|&c| c == 0).unwrap_or(reclen - 19);
            let name = String::from_utf8_lossy(&r[19..19 + nend]).into_owned();
            if name != "." && name != ".." { out.push(DirEntry { name, ino, kind }); }
            pos += reclen;
        }
    }
    sys::close(fd as i32);
    Ok(out)
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') { return String::from(b); }
    if a.ends_with('/') { alloc::format!("{}{}", a, b) } else { alloc::format!("{}/{}", a, b) }
}

pub fn basename(p: &str) -> &str { let t = p.trim_end_matches('/'); if t.is_empty() { return "/"; } t.rsplit('/').next().unwrap_or(t) }
pub fn dirname(p: &str) -> String {
    let t = p.trim_end_matches('/');
    match t.rfind('/') { Some(0) => String::from("/"), Some(i) => String::from(&t[..i]), None => String::from(".") }
}

pub fn mkdir_p(path: &str, mode: u32) -> Result<(), i64> {
    let mut cur = String::new();
    if path.starts_with('/') { cur.push('/'); }
    for c in path.split('/').filter(|c| !c.is_empty()) {
        if !cur.is_empty() && !cur.ends_with('/') { cur.push('/'); }
        cur.push_str(c);
        if !exists(&cur) { let r = sys::mkdir(&cur, mode); if r < 0 && r != -17 { return Err(r); } }
    }
    Ok(())
}

pub fn remove_all(path: &str) -> Result<(), i64> {
    let st = sys::lstat(path)?;
    if st.is_dir() {
        for e in read_dir(path)? { remove_all(&join(path, &e.name))?; }
        let r = sys::rmdir(path); if r < 0 { return Err(r); }
    } else {
        let r = sys::unlink(path); if r < 0 { return Err(r); }
    }
    Ok(())
}

pub fn copy_file(from: &str, to: &str) -> Result<(), i64> {
    let st = sys::stat(from)?;
    // streamed in 1 MiB pieces: files larger than memory copy fine
    let src = sys::open(from, sys::O_RDONLY, 0);
    if src < 0 { return Err(src); }
    let dst = sys::open(to, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, st.mode & 0o7777);
    if dst < 0 { sys::close(src as i32); return Err(dst); }
    let mut buf = alloc::vec![0u8; 1 << 20];
    let res = loop {
        let k = sys::read(src as i32, &mut buf);
        if k < 0 { break Err(k); }
        if k == 0 { break Ok(()); }
        if !crate::io::write_all(dst as i32, &buf[..k as usize]) { break Err(-28); }
    };
    sys::close(src as i32);
    sys::close(dst as i32);
    res?;
    sys::chmod(to, st.mode & 0o7777);
    if sys::geteuid() == 0 { sys::chown(to, st.uid, st.gid); }
    Ok(())
}

pub fn copy_tree(from: &str, to: &str) -> Result<(), i64> {
    // a link stays a link, wherever it leads
    let st: Stat = sys::lstat(from)?;
    if st.is_link() {
        if let Ok(t) = sys::readlink(from) { sys::symlink(&t, to); }
        return Ok(());
    }
    if st.is_dir() {
        mkdir_p(to, st.mode & 0o7777)?;
        sys::chmod(to, st.mode & 0o7777);
        if sys::geteuid() == 0 { sys::chown(to, st.uid, st.gid); }
        for e in read_dir(from)? { copy_tree(&join(from, &e.name), &join(to, &e.name))?; }
        Ok(())
    } else { copy_file(from, to) }
}
