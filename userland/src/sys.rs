//! Raw system calls (Linux x86_64 numbering; FreeTNU extensions at 500+).
use core::arch::asm;

#[inline(always)]
pub unsafe fn syscall6(n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 {
    let ret: i64;
    asm!("syscall", inlateout("rax") n as i64 => ret, in("rdi") a, in("rsi") b, in("rdx") c,
         in("r10") d, in("r8") e, in("r9") f, lateout("rcx") _, lateout("r11") _, options(nostack));
    ret
}
#[inline(always)] pub unsafe fn syscall3(n: u64, a: u64, b: u64, c: u64) -> i64 { syscall6(n, a, b, c, 0, 0, 0) }

pub const SYS_READ: u64 = 0; pub const SYS_WRITE: u64 = 1; pub const SYS_OPEN: u64 = 2; pub const SYS_CLOSE: u64 = 3;
pub const SYS_STAT: u64 = 4; pub const SYS_FSTAT: u64 = 5; pub const SYS_LSTAT: u64 = 6; pub const SYS_LSEEK: u64 = 8;
pub const SYS_BRK: u64 = 12; pub const SYS_IOCTL: u64 = 16; pub const SYS_PIPE: u64 = 22; pub const SYS_YIELD: u64 = 24;
pub const SYS_DUP: u64 = 32; pub const SYS_DUP2: u64 = 33; pub const SYS_NANOSLEEP: u64 = 35; pub const SYS_GETPID: u64 = 39;
pub const SYS_FORK: u64 = 57; pub const SYS_EXECVE: u64 = 59; pub const SYS_EXIT: u64 = 60; pub const SYS_WAIT4: u64 = 61;
pub const SYS_KILL: u64 = 62; pub const SYS_UNAME: u64 = 63; pub const SYS_GETCWD: u64 = 79; pub const SYS_CHDIR: u64 = 80;
pub const SYS_RENAME: u64 = 82; pub const SYS_MKDIR: u64 = 83; pub const SYS_RMDIR: u64 = 84; pub const SYS_LINK: u64 = 86;
pub const SYS_UNLINK: u64 = 87; pub const SYS_SYMLINK: u64 = 88; pub const SYS_READLINK: u64 = 89; pub const SYS_CHMOD: u64 = 90;
pub const SYS_CHOWN: u64 = 92; pub const SYS_SYSINFO: u64 = 505; pub const SYS_GETUID: u64 = 102; pub const SYS_GETGID: u64 = 104;
pub const SYS_SETUID: u64 = 105; pub const SYS_SETGID: u64 = 106; pub const SYS_SETPGID: u64 = 109; pub const SYS_GETPPID: u64 = 110;
pub const SYS_GETPGID: u64 = 121; pub const SYS_REBOOT: u64 = 169; pub const SYS_SETHOSTNAME: u64 = 170;
pub const SYS_GETDENTS64: u64 = 217; pub const SYS_CLOCK_GETTIME: u64 = 228;
pub const SYS_PROCLIST: u64 = 500; pub const SYS_DMESG: u64 = 501; pub const SYS_SETKEYMAP: u64 = 502;
pub const SYS_GETKEYMAP: u64 = 503; pub const SYS_KLOG: u64 = 504;

pub const O_RDONLY: u32 = 0; pub const O_WRONLY: u32 = 1; pub const O_RDWR: u32 = 2;
pub const O_CREAT: u32 = 0o100; pub const O_EXCL: u32 = 0o200; pub const O_TRUNC: u32 = 0o1000;
pub const O_APPEND: u32 = 0o2000; pub const O_NONBLOCK: u32 = 0o4000; pub const O_DIRECTORY: u32 = 0o200000;
pub const O_CLOEXEC: u32 = 0o2000000;

/// Build a NUL-terminated copy of `s` on the stack when short, else heap.
pub fn cstr(s: &str) -> alloc::vec::Vec<u8> { let mut v = alloc::vec::Vec::with_capacity(s.len() + 1); crate::io::push(&mut v, s); v.push(0); v }

pub fn read(fd: i32, buf: &mut [u8]) -> i64 { unsafe { syscall3(SYS_READ, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64) } }
pub fn write(fd: i32, buf: &[u8]) -> i64 { unsafe { syscall3(SYS_WRITE, fd as u64, buf.as_ptr() as u64, buf.len() as u64) } }
pub fn open(path: &str, flags: u32, mode: u32) -> i64 { let p = cstr(path); unsafe { syscall3(SYS_OPEN, p.as_ptr() as u64, flags as u64, mode as u64) } }
pub fn close(fd: i32) -> i64 { unsafe { syscall3(SYS_CLOSE, fd as u64, 0, 0) } }
pub fn flock(fd: i32, op: i32) -> i64 { unsafe { syscall3(73, fd as u64, op as u64, 0) } }
pub fn fsync(fd: i32) -> i64 { unsafe { syscall3(74, fd as u64, 0, 0) } }
pub fn lseek(fd: i32, off: i64, whence: u32) -> i64 { unsafe { syscall3(SYS_LSEEK, fd as u64, off as u64, whence as u64) } }
pub fn brk(addr: u64) -> u64 { unsafe { syscall3(SYS_BRK, addr, 0, 0) as u64 } }
#[repr(C)]
pub struct PollFd { pub fd: i32, pub events: u16, pub revents: u16 }
/// A descriptor that is readable when one of the signals in `mask` (bit n - 1
/// for signal n) has come; they are blocked, so they come no other way.
pub fn signal_fd(mask: u64) -> i64 {
    unsafe { syscall6(14, 0, &mask as *const u64 as u64, 0, 8, 0, 0); syscall6(289, u64::MAX, &mask as *const u64 as u64, 8, 0o2004000, 0, 0) }
}
/// No signal is blocked any more (a child of somebody who uses signal_fd).
pub fn unblock_signals() { let none = 0u64; unsafe { syscall6(14, 2, &none as *const u64 as u64, 0, 8, 0, 0); } }
/// inotify: a descriptor (not blocking, closed at exec), and what it watches
pub fn inotify() -> i64 { unsafe { syscall3(294, 0o2004000, 0, 0) } }
pub fn inotify_watch(fd: i32, p: &str, mask: u32) -> i64 { let c = cstr(p); unsafe { syscall3(254, fd as u64, c.as_ptr() as u64, mask as u64) } }
pub fn poll(p: &mut [PollFd], ms: i32) -> i64 { unsafe { syscall3(7, p.as_mut_ptr() as u64, p.len() as u64, ms as i64 as u64) } }
/// Is there something to read within `ms` milliseconds?
pub fn readable(fd: i32, ms: i32) -> bool {
    let mut p = (fd as u32 as u64) | 1 << 32; // struct pollfd: fd, POLLIN, revents
    unsafe { syscall3(7, &mut p as *mut u64 as u64, 1, ms as i64 as u64) > 0 }
}
pub fn ioctl(fd: i32, req: u64, arg: u64) -> i64 { unsafe { syscall3(SYS_IOCTL, fd as u64, req, arg) } }
pub fn pipe() -> Result<(i32, i32), i64> { let mut fds = [0i32; 2]; let r = unsafe { syscall3(SYS_PIPE, fds.as_mut_ptr() as u64, 0, 0) }; if r < 0 { Err(r) } else { Ok((fds[0], fds[1])) } }
pub fn dup(fd: i32) -> i64 { unsafe { syscall3(SYS_DUP, fd as u64, 0, 0) } }
/// syslog(2)/klogctl: 6 = kernel messages off the console, 7 = on.
pub fn klogctl(action: i32, len: i64) -> i64 { unsafe { syscall3(103, action as u64, 0, len as u64) } }
/// The kernel's messages that nobody has read this way yet.
pub fn klog_new() -> alloc::vec::Vec<u8> {
    let n = klogctl(9, 0);
    if n <= 0 { return alloc::vec::Vec::new(); }
    let mut b = alloc::vec![0u8; n as usize + 256];
    let n = unsafe { syscall3(103, 2, b.as_mut_ptr() as u64, b.len() as u64) };
    b.truncate(n.max(0) as usize);
    b
}
pub fn dup2(a: i32, b: i32) -> i64 { unsafe { syscall3(SYS_DUP2, a as u64, b as u64, 0) } }
pub fn sched_yield() { unsafe { syscall3(SYS_YIELD, 0, 0, 0); } }
pub fn settimeofday(sec: i64, usec: i64) -> i64 { let tv = [sec, usec]; unsafe { syscall3(164, tv.as_ptr() as u64, 0, 0) } }
pub fn sleep_ms(ms: u64) { let ts = [ms / 1000, (ms % 1000) * 1_000_000]; unsafe { syscall3(SYS_NANOSLEEP, ts.as_ptr() as u64, 0, 0); } }
pub fn getpid() -> i32 { unsafe { syscall3(SYS_GETPID, 0, 0, 0) as i32 } }
pub fn getppid() -> i32 { unsafe { syscall3(SYS_GETPPID, 0, 0, 0) as i32 } }
pub fn fork() -> i64 { unsafe { syscall3(SYS_FORK, 0, 0, 0) } }
pub fn exit(code: i32) -> ! { unsafe { syscall3(SYS_EXIT, code as u64, 0, 0); } loop {} }
pub fn wait4(pid: i32, status: &mut i32, options: u32) -> i64 { unsafe { syscall3(SYS_WAIT4, pid as i64 as u64, status as *mut i32 as u64, options as u64) } }
/// Hold back these signals (bit n - 1: signal n) as well; returns the mask before.
pub fn sigblock(set: u64) -> u64 { let mut old = 0u64; unsafe { syscall6(14, 0, &set as *const u64 as u64, &mut old as *mut u64 as u64, 8, 0, 0); } old }
pub fn sigmask(set: u64) { unsafe { syscall6(14, 2, &set as *const u64 as u64, 0, 8, 0, 0); } }
pub fn kill(pid: i32, sig: i32) -> i64 { unsafe { syscall3(SYS_KILL, pid as i64 as u64, sig as u64, 0) } }
/// Ignore a signal from now on; programs started later inherit it.
pub fn ignore(sig: i32) { let act = [1u64, 0, 0, 0]; unsafe { crate::sys::syscall6(13, sig as u64, act.as_ptr() as u64, 0, 8, 0, 0); } } // rt_sigaction, SIG_IGN
pub fn chdir(p: &str) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_CHDIR, c.as_ptr() as u64, 0, 0) } }
pub fn rename(a: &str, b: &str) -> i64 { let (x, y) = (cstr(a), cstr(b)); unsafe { syscall3(SYS_RENAME, x.as_ptr() as u64, y.as_ptr() as u64, 0) } }
pub fn mkdir(p: &str, mode: u32) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_MKDIR, c.as_ptr() as u64, mode as u64, 0) } }
pub fn rmdir(p: &str) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_RMDIR, c.as_ptr() as u64, 0, 0) } }
pub fn link(a: &str, b: &str) -> i64 { let (x, y) = (cstr(a), cstr(b)); unsafe { syscall3(SYS_LINK, x.as_ptr() as u64, y.as_ptr() as u64, 0) } }
pub fn symlink(t: &str, l: &str) -> i64 { let (x, y) = (cstr(t), cstr(l)); unsafe { syscall3(SYS_SYMLINK, x.as_ptr() as u64, y.as_ptr() as u64, 0) } }
pub fn unlink(p: &str) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_UNLINK, c.as_ptr() as u64, 0, 0) } }
pub fn chmod(p: &str, mode: u32) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_CHMOD, c.as_ptr() as u64, mode as u64, 0) } }
pub fn chown(p: &str, uid: u32, gid: u32) -> i64 { let c = cstr(p); unsafe { syscall3(SYS_CHOWN, c.as_ptr() as u64, uid as u64, gid as u64) } }
pub fn getuid() -> u32 { unsafe { syscall3(SYS_GETUID, 0, 0, 0) as u32 } }
pub fn getgroups() -> alloc::vec::Vec<u32> { let mut b = [0u32; 256]; let n = unsafe { syscall3(115, 256, b.as_mut_ptr() as u64, 0) }; b[..n.max(0) as usize].to_vec() }
pub fn getgid() -> u32 { unsafe { syscall3(SYS_GETGID, 0, 0, 0) as u32 } }
pub fn setuid(u: u32) -> i64 { unsafe { syscall3(SYS_SETUID, u as u64, 0, 0) } }
pub fn setgid(g: u32) -> i64 { unsafe { syscall3(SYS_SETGID, g as u64, 0, 0) } }
pub fn setsid() -> i64 { unsafe { syscall3(112, 0, 0, 0) } }

// extended attributes (no-follow variants: `nofollow` true)
pub fn setxattr(p: &str, name: &str, val: &[u8], flags: u64, nofollow: bool) -> i64 {
    let (c, n) = (cstr(p), cstr(name));
    unsafe { syscall6(if nofollow { 189 } else { 188 }, c.as_ptr() as u64, n.as_ptr() as u64, val.as_ptr() as u64, val.len() as u64, flags, 0) }
}
pub fn getxattr(p: &str, name: &str, nofollow: bool) -> Result<alloc::vec::Vec<u8>, i64> {
    let (c, n) = (cstr(p), cstr(name));
    let nr = if nofollow { 192 } else { 191 };
    let len = unsafe { syscall6(nr, c.as_ptr() as u64, n.as_ptr() as u64, 0, 0, 0, 0) };
    if len < 0 { return Err(len); }
    let mut v = alloc::vec![0u8; len as usize];
    let r = unsafe { syscall6(nr, c.as_ptr() as u64, n.as_ptr() as u64, v.as_mut_ptr() as u64, v.len() as u64, 0, 0) };
    if r < 0 { Err(r) } else { v.truncate(r as usize); Ok(v) }
}
pub fn listxattr(p: &str, nofollow: bool) -> Result<alloc::vec::Vec<alloc::string::String>, i64> {
    let c = cstr(p);
    let nr = if nofollow { 195 } else { 194 };
    let len = unsafe { syscall3(nr, c.as_ptr() as u64, 0, 0) };
    if len < 0 { return Err(len); }
    let mut v = alloc::vec![0u8; len as usize];
    let r = unsafe { syscall3(nr, c.as_ptr() as u64, v.as_mut_ptr() as u64, v.len() as u64) };
    if r < 0 { return Err(r); }
    Ok(v[..r as usize].split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| alloc::string::String::from_utf8_lossy(s).into_owned()).collect())
}
pub fn removexattr(p: &str, name: &str, nofollow: bool) -> i64 {
    let (c, n) = (cstr(p), cstr(name));
    unsafe { syscall3(if nofollow { 198 } else { 197 }, c.as_ptr() as u64, n.as_ptr() as u64, 0) }
}
pub fn setpgid(pid: i32, pg: i32) -> i64 { unsafe { syscall3(SYS_SETPGID, pid as u64, pg as u64, 0) } }
pub fn getpgid() -> i32 { unsafe { syscall3(SYS_GETPGID, 0, 0, 0) as i32 } }
pub fn sethostname(h: &str) -> i64 { unsafe { syscall3(SYS_SETHOSTNAME, h.as_ptr() as u64, h.len() as u64, 0) } }
pub fn klog(msg: &str) { unsafe { syscall3(SYS_KLOG, msg.as_ptr() as u64, msg.len() as u64, 0); } }
pub fn set_keymap(k: &str) -> i64 { unsafe { syscall3(SYS_SETKEYMAP, k.as_ptr() as u64, k.len() as u64, 0) } }
/// Install a compiled console keymap (see `kbd::compile`).
pub fn set_keymap_table(t: &[u8]) -> i64 { unsafe { syscall3(SYS_SETKEYMAP, t.as_ptr() as u64, t.len() as u64, 0) } }
pub fn get_keymap() -> alloc::string::String { let mut b = [0u8; 32]; let n = unsafe { syscall3(SYS_GETKEYMAP, b.as_mut_ptr() as u64, 32, 0) }; alloc::string::String::from(core::str::from_utf8(&b[..n.max(0) as usize]).unwrap_or("")) }
pub fn dmesg() -> alloc::vec::Vec<u8> { let mut v = alloc::vec![0u8; 128 * 1024]; let n = unsafe { syscall3(SYS_DMESG, v.as_mut_ptr() as u64, v.len() as u64, 0) }; v.truncate(n.max(0) as usize); v }

pub const REBOOT_RESTART: u64 = 0x01234567;
pub const REBOOT_POWEROFF: u64 = 0x4321FEDC;
pub const REBOOT_HALT: u64 = 0xCDEF0123;
pub fn reboot(cmd: u64) -> i64 { unsafe { syscall3(SYS_REBOOT, 0xfee1dead, 672274793, cmd) } }

pub fn execve(path: &str, argv: &[&str], envp: &[alloc::string::String]) -> i64 {
    let p = cstr(path);
    let a: alloc::vec::Vec<alloc::vec::Vec<u8>> = argv.iter().map(|s| cstr(s)).collect();
    let mut ap: alloc::vec::Vec<u64> = a.iter().map(|v| v.as_ptr() as u64).collect(); ap.push(0);
    let e: alloc::vec::Vec<alloc::vec::Vec<u8>> = envp.iter().map(|s| cstr(s)).collect();
    let mut ep: alloc::vec::Vec<u64> = e.iter().map(|v| v.as_ptr() as u64).collect(); ep.push(0);
    unsafe { syscall3(SYS_EXECVE, p.as_ptr() as u64, ap.as_ptr() as u64, ep.as_ptr() as u64) }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Stat {
    pub dev: u64, pub ino: u64, pub nlink: u64, pub mode: u32, pub uid: u32, pub gid: u32, _pad0: u32, pub rdev: u64, pub size: u64,
    pub blksize: i64, pub blocks: i64, pub atime: u64, pub atime_ns: u64, pub mtime: u64, pub mtime_ns: u64, pub ctime: u64, pub ctime_ns: u64, _unused: [i64; 3],
}
pub const S_IFMT: u32 = 0o170000; pub const S_IFDIR: u32 = 0o040000; pub const S_IFREG: u32 = 0o100000;
pub const S_IFCHR: u32 = 0o020000; pub const S_IFLNK: u32 = 0o120000; pub const S_IFIFO: u32 = 0o010000;
impl Stat {
    pub fn is_dir(&self) -> bool { self.mode & S_IFMT == S_IFDIR }
    pub fn is_file(&self) -> bool { self.mode & S_IFMT == S_IFREG }
    pub fn is_link(&self) -> bool { self.mode & S_IFMT == S_IFLNK }
}
pub fn stat(p: &str) -> Result<Stat, i64> { let c = cstr(p); let mut s = Stat::default(); let r = unsafe { syscall3(SYS_STAT, c.as_ptr() as u64, &mut s as *mut Stat as u64, 0) }; if r < 0 { Err(r) } else { Ok(s) } }
pub fn lstat(p: &str) -> Result<Stat, i64> { let c = cstr(p); let mut s = Stat::default(); let r = unsafe { syscall3(SYS_LSTAT, c.as_ptr() as u64, &mut s as *mut Stat as u64, 0) }; if r < 0 { Err(r) } else { Ok(s) } }
pub fn fstat(fd: i32) -> Result<Stat, i64> { let mut s = Stat::default(); let r = unsafe { syscall3(SYS_FSTAT, fd as u64, &mut s as *mut Stat as u64, 0) }; if r < 0 { Err(r) } else { Ok(s) } }
pub fn readlink(p: &str) -> Result<alloc::string::String, i64> { let c = cstr(p); let mut b = [0u8; 1024]; let r = unsafe { syscall3(SYS_READLINK, c.as_ptr() as u64, b.as_mut_ptr() as u64, 1024) }; if r < 0 { Err(r) } else { Ok(alloc::string::String::from_utf8_lossy(&b[..r as usize]).into_owned()) } }

pub fn getcwd() -> alloc::string::String {
    let mut b = [0u8; 4096];
    let r = unsafe { syscall3(SYS_GETCWD, b.as_mut_ptr() as u64, 4096, 0) };
    if r <= 0 { return alloc::string::String::from("/"); }
    alloc::string::String::from_utf8_lossy(&b[..(r - 1) as usize]).into_owned()
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SysInfo { pub uptime_ms: u64, pub total_kb: u64, pub free_kb: u64, pub procs: u64, pub heap_total: u64, pub heap_used: u64, pub boot_time: u64, pub fs_nodes: u64, pub fs_bytes: u64 }
pub fn sysinfo() -> SysInfo { let mut s = SysInfo::default(); unsafe { syscall3(SYS_SYSINFO, &mut s as *mut SysInfo as u64, 0, 0); } s }

pub struct Utsname { pub sysname: alloc::string::String, pub nodename: alloc::string::String, pub release: alloc::string::String, pub version: alloc::string::String, pub machine: alloc::string::String }
pub fn uname() -> Utsname {
    let mut u = [[0u8; 65]; 6];
    unsafe { syscall3(SYS_UNAME, u.as_mut_ptr() as u64, 0x55_4E54_4652, 0); }
    let f = |i: usize| { let n = u[i].iter().position(|&c| c == 0).unwrap_or(65); alloc::string::String::from_utf8_lossy(&u[i][..n]).into_owned() };
    Utsname { sysname: f(0), nodename: f(1), release: f(2), version: f(3), machine: f(4) }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcInfo { pub pid: u32, pub ppid: u32, pub uid: u32, pub pgid: u32, pub state: u8, pub _pad: [u8; 7], pub cpu_ms: u64, pub mem_kb: u64, pub start_ms: u64, pub name: [u8; 32] }
impl ProcInfo { pub fn name(&self) -> &str { let n = self.name.iter().position(|&c| c == 0).unwrap_or(32); core::str::from_utf8(&self.name[..n]).unwrap_or("?") } }
pub fn proclist() -> alloc::vec::Vec<ProcInfo> {
    let mut v: alloc::vec::Vec<ProcInfo> = alloc::vec::Vec::with_capacity(256);
    let n = unsafe { syscall3(SYS_PROCLIST, v.as_mut_ptr() as u64, 256, 0) };
    unsafe { v.set_len(n.max(0) as usize); }
    v
}

pub fn clock_realtime() -> (u64, u64) { let mut t = [0u64; 2]; unsafe { syscall3(SYS_CLOCK_GETTIME, 0, t.as_mut_ptr() as u64, 0); } (t[0], t[1]) }
pub fn clock_monotonic_ms() -> u64 { let mut t = [0u64; 2]; unsafe { syscall3(SYS_CLOCK_GETTIME, 1, t.as_mut_ptr() as u64, 0); } t[0] * 1000 + t[1] / 1_000_000 }

pub fn strerror(e: i64) -> &'static str {
    match -e {
        1 => "Operation not permitted", 2 => "No such file or directory", 3 => "No such process", 4 => "Interrupted system call",
        5 => "I/O error", 6 => "No such device or address", 7 => "Argument list too long", 8 => "Exec format error",
        9 => "Bad file descriptor", 10 => "No child processes", 11 => "Resource temporarily unavailable", 12 => "Cannot allocate memory",
        13 => "Permission denied", 14 => "Bad address", 15 => "Block device required", 16 => "Device or resource busy",
        17 => "File exists", 18 => "Invalid cross-device link", 19 => "No such device", 20 => "Not a directory",
        21 => "Is a directory", 22 => "Invalid argument", 23 => "Too many open files in system", 24 => "Too many open files",
        25 => "Inappropriate ioctl for device", 26 => "Text file busy", 27 => "File too large", 28 => "No space left on device",
        29 => "Illegal seek", 30 => "Read-only file system", 31 => "Too many links", 32 => "Broken pipe",
        33 => "Numerical argument out of domain", 34 => "Result too large", 35 => "Resource deadlock avoided", 36 => "File name too long",
        37 => "No locks available", 38 => "Function not implemented", 39 => "Directory not empty", 40 => "Too many levels of symbolic links",
        42 => "No message of desired type", 43 => "Identifier removed", 61 => "No data available", 62 => "Timer expired",
        71 => "Protocol error", 74 => "Bad message", 75 => "Value too large for defined data type", 84 => "Invalid or incomplete multibyte character",
        88 => "Socket operation on non-socket", 89 => "Destination address required", 90 => "Message too long", 91 => "Protocol wrong type for socket",
        92 => "Protocol not available", 93 => "Protocol not supported", 94 => "Socket type not supported", 95 => "Operation not supported",
        96 => "Protocol family not supported", 97 => "Address family not supported by protocol", 98 => "Address already in use", 99 => "Cannot assign requested address",
        100 => "Network is down", 101 => "Network is unreachable", 102 => "Network dropped connection on reset", 103 => "Software caused connection abort",
        104 => "Connection reset by peer", 105 => "No buffer space available", 106 => "Transport endpoint is already connected", 107 => "Transport endpoint is not connected",
        108 => "Cannot send after transport endpoint shutdown", 110 => "Connection timed out", 111 => "Connection refused", 112 => "Host is down",
        113 => "No route to host", 114 => "Operation already in progress", 115 => "Operation now in progress", 116 => "Stale file handle",
        117 => "Structure needs cleaning", 122 => "Disk quota exceeded", 123 => "No medium found", 124 => "Wrong medium type",
        125 => "Operation canceled", 130 => "Owner died", 131 => "State not recoverable", 132 => "Operation not possible due to RF-kill",
        _ => "Unknown error",
    }
}
pub fn geteuid() -> u32 { unsafe { syscall3(107, 0, 0, 0) as u32 } }

pub fn chroot(p: &str) -> i64 { let c = cstr(p); unsafe { syscall3(161, c.as_ptr() as u64, 0, 0) } }
pub const MS_RDONLY: u64 = 1; pub const MS_BIND: u64 = 4096; pub const MS_REC: u64 = 16384;
pub fn mount(src: &str, target: &str, fstype: &str, flags: u64) -> i64 {
    let (s, t, f) = (cstr(src), cstr(target), cstr(fstype));
    unsafe { syscall6(165, s.as_ptr() as u64, t.as_ptr() as u64, f.as_ptr() as u64, flags, 0, 0) }
}
pub fn mount_data(src: &str, target: &str, fstype: &str, flags: u64, data: &str) -> i64 {
    let (s, t, f, d) = (cstr(src), cstr(target), cstr(fstype), cstr(data));
    unsafe { syscall6(165, s.as_ptr() as u64, t.as_ptr() as u64, f.as_ptr() as u64, flags, d.as_ptr() as u64, 0) }
}
/// statfs(2): (block size, blocks, free blocks), or -errno
pub fn statfs(path: &str) -> Result<(u64, u64, u64), i64> {
    let c = cstr(path);
    let mut buf = [0u64; 15];
    let r = unsafe { syscall3(137, c.as_ptr() as u64, buf.as_mut_ptr() as u64, 0) };
    if r < 0 { return Err(r); }
    Ok((buf[1], buf[2], buf[3]))
}
/// Fails with EBUSY while a program uses the file system (`umount` detaches it).
pub fn umount_idle(target: &str) -> i64 { let t = cstr(target); unsafe { syscall3(166, t.as_ptr() as u64, 0, 0) } }
pub fn umount(target: &str) -> i64 { let t = cstr(target); unsafe { syscall3(166, t.as_ptr() as u64, 2, 0) } }
pub fn lchown(p: &str, uid: u32, gid: u32) -> i64 { let c = cstr(p); unsafe { syscall3(94, c.as_ptr() as u64, uid as u64, gid as u64) } }
pub fn getegid() -> u32 { unsafe { syscall3(108, 0, 0, 0) as u32 } }
pub fn setgroups(g: &[u32]) -> i64 { unsafe { syscall3(116, g.len() as u64, g.as_ptr() as u64, 0) } }
pub fn setresuid(r: u32, e: u32, s: u32) -> i64 { unsafe { syscall3(117, r as u64, e as u64, s as u64) } }
pub fn setresgid(r: u32, e: u32, s: u32) -> i64 { unsafe { syscall3(119, r as u64, e as u64, s as u64) } }

// ---- FreeTNU storage calls
pub fn sync() -> i64 { unsafe { syscall3(162, 0, 0, 0) } }
fn text_call(n: u64) -> alloc::string::String {
    let len = unsafe { syscall3(n, 0, 0, 0) };
    if len <= 0 { return alloc::string::String::new(); }
    let mut b = alloc::vec![0u8; len as usize + 256];
    let r = unsafe { syscall3(n, b.as_mut_ptr() as u64, b.len() as u64, 0) };
    b.truncate(r.max(0) as usize);
    alloc::string::String::from_utf8_lossy(&b).into_owned()
}
/// Block devices: one line per device, tab separated: name bytes sector_size kind model/label partuuid type
pub fn block_devices() -> alloc::string::String { text_call(507) }
pub fn persist_status() -> alloc::string::String { text_call(508) }
/// Write the running system plus `overlay` (a directory) as a root image to `dev`.
/// With `pass` the partition is encrypted, and stays open as /dev/mapper/newroot.
pub fn persist_install(dev: &str, overlay: Option<&str>, pass: Option<&str>) -> i64 {
    let d = cstr(dev);
    let (o, p) = (overlay.map(cstr), pass.map(cstr));
    let at = |v: &Option<alloc::vec::Vec<u8>>| v.as_ref().map(|v| v.as_ptr() as u64).unwrap_or(0);
    unsafe { syscall3(506, d.as_ptr() as u64, at(&o), at(&p)) }
}

/// Close the mapped device `name` (as `dmsetup remove`).
pub fn unmap(name: &str) -> i64 {
    let fd = open("/dev/mapper/control", O_RDWR | O_CLOEXEC, 0);
    if fd < 0 { return fd; }
    let mut h = [0u8; 312];
    h[0] = 4; // version of the interface: 4.0.0
    h[12..16].copy_from_slice(&312u32.to_le_bytes());
    h[48..48 + name.len()].copy_from_slice(name.as_bytes());
    let e = ioctl(fd as i32, 0xC138_FD04, h.as_mut_ptr() as u64);
    close(fd as i32);
    e
}

// ---- signals
core::arch::global_asm!(".global tnu_sigreturn", "tnu_sigreturn:", "mov eax, 15", "syscall", "ud2");
extern "C" { fn tnu_sigreturn(); }
/// Signals caught since they were last looked at: bit N for signal N.
pub static CAUGHT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
extern "C" fn note(sig: i32) { CAUGHT.fetch_or(1 << (sig & 63), core::sync::atomic::Ordering::SeqCst); }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sig { Default, Ignore, /// recorded in CAUGHT; calls it interrupts return EINTR
    Catch }
pub fn signal(sig: i32, h: Sig) -> i64 {
    let f = match h { Sig::Default => 0, Sig::Ignore => 1, Sig::Catch => note as extern "C" fn(i32) as usize as u64 };
    let act = [f, 0x0400_0000, tnu_sigreturn as unsafe extern "C" fn() as usize as u64, 0]; // SA_RESTORER
    unsafe { syscall6(13, sig as u64, act.as_ptr() as u64, 0, 8, 0, 0) }
}
/// Is the signal ignored (as nohup leaves SIGHUP)?
pub fn is_ignored(sig: i32) -> bool { let mut o = [0u64; 4]; unsafe { syscall6(13, sig as u64, 0, o.as_mut_ptr() as u64, 8, 0, 0); } o[0] == 1 }

pub fn fcntl(fd: i32, cmd: i32, arg: u64) -> i64 { unsafe { syscall3(72, fd as u64, cmd as u64, arg) } }
/// utimensat(2): (seconds, nanoseconds) of access and modification.
pub fn utimens(p: &str, a: (u64, u64), m: (u64, u64), nofollow: bool) -> i64 {
    let c = cstr(p); let t = [a.0, a.1, m.0, m.1];
    unsafe { syscall6(280, -100i64 as u64, c.as_ptr() as u64, t.as_ptr() as u64, if nofollow { 0x100 } else { 0 }, 0, 0) }
}
pub fn mknod(p: &str, mode: u32, dev: u64) -> i64 { let c = cstr(p); unsafe { syscall3(133, c.as_ptr() as u64, mode as u64, dev) } }
pub fn ftruncate(fd: i32, len: u64) -> i64 { unsafe { syscall3(77, fd as u64, len, 0) } }
pub fn umask(m: u32) -> u32 { unsafe { syscall3(95, m as u64, 0, 0) as u32 } }
pub fn memfd(name: &str) -> i64 { let n = cstr(name); unsafe { syscall3(319, n.as_ptr() as u64, 0, 0) } }
/// May this process read (4), write (2) or run (1) the file? With its effective ids.
pub fn access(p: &str, mode: u32) -> bool { let c = cstr(p); unsafe { syscall6(439, -100i64 as u64, c.as_ptr() as u64, mode as u64, 0x200, 0, 0) == 0 || syscall3(21, c.as_ptr() as u64, mode as u64, 0) == 0 } }
/// User and system time of this process, then of its children, in 1/100 s.
pub fn times() -> [u64; 4] { let mut t = [0u64; 4]; unsafe { syscall3(100, t.as_mut_ptr() as u64, 0, 0); } t }
/// Soft and hard limit; `new` sets both.
pub fn rlimit(res: u32, new: Option<[u64; 2]>) -> Result<[u64; 2], i64> {
    let mut old = [0u64; 2];
    let r = unsafe { syscall6(302, 0, res as u64, new.as_ref().map_or(0, |n| n.as_ptr() as u64), old.as_mut_ptr() as u64, 0, 0) };
    if r < 0 { Err(r) } else { Ok(old) }
}
