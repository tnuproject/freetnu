//! Open file descriptions: VFS nodes, pipes, sockets, eventfd, epoll and
//! devices. Generic read/write/poll paths.
use super::mount::{self, Loc, Mnt};
use super::vfs::{self, Device, Kind, Node};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

pub const O_RDONLY: u32 = 0;
pub const O_WRONLY: u32 = 1;
pub const O_RDWR: u32 = 2;
pub const O_ACCMODE: u32 = 3;
pub const O_CREAT: u32 = 0o100;
pub const O_EXCL: u32 = 0o200;
pub const O_NOCTTY: u32 = 0o400;
pub const O_TRUNC: u32 = 0o1000;
pub const O_APPEND: u32 = 0o2000;
/// (with O_DIRECTORY: O_TMPFILE)
pub const O_NAMELESS: u32 = 0o20000000;
pub const O_NOATIME: u32 = 0o1000000;
pub const O_NONBLOCK: u32 = 0o4000;
// (ARM has these in another order)
const ARM: bool = cfg!(target_arch = "aarch64");
pub const O_DIRECT: u32 = if ARM { 0o200000 } else { 0o40000 };
pub const O_DIRECTORY: u32 = if ARM { 0o40000 } else { 0o200000 };
pub const O_NOFOLLOW: u32 = if ARM { 0o100000 } else { 0o400000 };
pub const O_CLOEXEC: u32 = 0o2000000;
pub const O_PATH: u32 = 0o10000000;

pub const POLLIN: u16 = 1;
pub const POLLPRI: u16 = 2;
pub const POLLOUT: u16 = 4;
pub const POLLERR: u16 = 8;
pub const POLLHUP: u16 = 0x10;
pub const POLLNVAL: u16 = 0x20;
pub const POLLRDHUP: u16 = 0x2000;
/// Block::Files: wait for these bits only (poll(2) adds POLLERR and POLLHUP).
pub const POLL_EXACT: u16 = 0x8000;
/// A socket: all that recv(MSG_WAITALL) waits for is there, or no more will come.
pub const POLL_ALL: u16 = 0x4000;

pub const PIPE_CAP: usize = 64 * 1024;
/// Writes of up to this many bytes are never split (POSIX PIPE_BUF).
pub const PIPE_BUF: usize = 4096;

pub struct Pipe {
    pub buf: super::ring::Ring,
    pub readers: usize,
    pub writers: usize,
    /// How often a FIFO was opened for reading and for writing.
    pub opened: [u64; 2],
    /// uid, gid and mode of one without a name
    pub own: (u32, u32, u32),
    /// how much it takes (F_SETPIPE_SZ)
    pub cap: usize,
    /// How often something came into it, and how often there was room again
    /// after it was full (edge-triggered epoll).
    pub came: u64,
    pub room: u64,
    /// When the reader and the writer were last here (time stamp counter), and
    /// how often it was worth it to wait for the other one awake (swift::linger).
    pub last: [u64; 2],
    pub pace: i8,
}
impl Pipe { pub fn new() -> Pipe { Pipe { buf: super::ring::Ring::new(), readers: 0, writers: 0, opened: [0; 2], own: (0, 0, 0o600), cap: PIPE_CAP, came: 0, room: 0, last: [0; 2], pace: 2 } }
    /// Is there room for a page: what poll() calls ready for writing?
    pub fn roomy(&self) -> bool { self.cap.saturating_sub(self.buf.len()) >= PIPE_BUF.min(self.cap) }
}

pub type PipeRef = Arc<Mutex<Pipe>>;

/// `writes` counts write(2) calls, so that edge-triggered epoll sees each one.
pub struct EventFd { pub count: u64, pub semaphore: bool, pub writes: u64 }

#[derive(Clone)]
pub enum FileKind {
    Node(Arc<Node>),
    Snapshot(Vec<u8>),
    PipeRead(PipeRef),
    PipeWrite(PipeRef),
    /// A FIFO opened O_RDWR.
    PipeBoth(PipeRef),
    Socket(crate::net::socket::SocketRef),
    EventFd(Arc<Mutex<EventFd>>),
    Epoll(super::epoll::EpollRef),
    TimerFd(Arc<Mutex<super::anonfd::TimerFd>>),
    SignalFd(Arc<Mutex<super::anonfd::SigFd>>),
    Inotify(super::notify::GroupRef),
    /// a driver's object: dma-buf, sync_file (fs::devfile)
    Dev(Arc<dyn super::devfile::DevFile>),
    /// /proc/PID/mem: what the program was when this was opened. Weak: an
    /// open file does not keep a program's memory after its end.
    Mem(alloc::sync::Weak<crate::mm::paging::AddressSpace>),
    /// /proc/PID/pagemap, kpageflags, kpagecount: a word for each page
    Pages(PagesOf),
}

#[derive(Clone)]
pub enum PagesOf { /** the second: with the numbers of the frames */ Space(alloc::sync::Weak<crate::mm::paging::AddressSpace>, bool), Flags, Count }
impl PagesOf {
    /// The words from `at` on; how many there are.
    fn words(&self, at: u64, out: &mut [u64]) -> usize {
        use crate::mm::{paging, pmm};
        match self {
            PagesOf::Space(s, frames) => {
                let Some(s) = s.upgrade() else { return 0 };
                let n = (out.len() as u64).min((paging::USER_TOP >> 12).saturating_sub(at)) as usize;
                for (i, w) in out[..n].iter_mut().enumerate() { *w = s.page_info((at + i as u64) << 12, *frames); }
                n
            }
            _ => {
                let ram = pmm::ram();
                let n = (out.len() as u64).min((ram.iter().map(|r| r.1).max().unwrap_or(0) >> 12).saturating_sub(at)) as usize;
                let written = if matches!(self, PagesOf::Flags) { crate::proc::current_space().map(|s| s.written()).unwrap_or_default() } else { Default::default() };
                for (i, w) in out[..n].iter_mut().enumerate() {
                    let f = (at + i as u64) << 12;
                    let (known, data, users) = (ram.iter().any(|r| f >= r.0 && f < r.1), pmm::is_data(f), pmm::sharers(f) as u64);
                    *w = match self {
                        PagesOf::Count => users,
                        // NOPAGE; UPTODATE, DIRTY, LRU, MMAP
                        _ if !known => 1 << 20,
                        _ => (data as u64) * (1 << 3 | 1 << 5) | (written.contains(&(f >> 12)) as u64) << 4 | ((users != 0) as u64) << 11,
                    };
                }
                n
            }
        }
    }
}

/// Where a file was opened. Those opened by the same path on one processor
/// share it (swift/ways.rs).
#[derive(Clone, Default)]
pub struct Place {
    pub path: String,
    /// opened by an ordinary task: the mount it is on (None: that of "/"), and
    /// for a file of an overlay its directory and name there (`dir`). `path`
    /// says it too, but others may give that name to something else.
    pub mnt: Option<Arc<Mnt>>,
    /// The directory it was opened in, for those who watch that.
    pub from: Option<Arc<Node>>,
}
impl core::ops::Deref for OpenFile { type Target = Place; #[inline] fn deref(&self) -> &Place { &self.spot } }
impl core::ops::DerefMut for OpenFile { fn deref_mut(&mut self) -> &mut Place { Arc::make_mut(&mut self.spot) } }

pub struct OpenFile {
    pub kind: FileKind,
    /// `path`, `mnt` and `from` of it
    pub spot: Arc<Place>,
    /// an ordinary file or directory: nothing has to be done when it is closed
    pub plain: bool,
    pub offset: u64,
    /// a directory being listed: the name before `offset`, so that entries that
    /// come and go meanwhile make the listing neither skip nor repeat others
    pub listed: Option<(u64, String)>,
    pub flags: u32,
    /// opened by a task in a mount namespace or a chroot: the place, with
    /// its mount (`path` is then only for display)
    pub at: Option<Arc<super::mount::Pos>>,
    pub dir: Option<(Loc, String)>,
    /// EPOLLEXCLUSIVE: the last change some set was told of (epoll::take).
    pub claimed: (u64, u64),
    /// What Landlock keeps its users from (landlock::open).
    pub denied: u32,
    /// Opened by fanotify: nobody is told what is done with it.
    pub quiet: bool,
    /// a call reads or writes it somewhere else: `offset` is not its own now
    pub busy: bool,
    /// Its opening was told, and so its end will be.
    pub told_open: bool,
    /// Who gets a signal about it, and the marks of F_NOTIFY.
    pub owner: Option<alloc::boxed::Box<super::owner::Owner>>,
    pub told: Option<super::notify::GroupRef>,
    /// uid_map, gid_map, setgroups: written with the opener's rights
    pub map: Option<alloc::boxed::Box<crate::proc::cred::MapFile>>,
    /// Edge-triggered epoll: reads that took data or found none, and writes
    /// that ran out of space.
    pub rd_seq: u64,
    pub wr_seq: u64,
    /// /proc/mounts and mountinfo: the last mount-table change reported.
    pub mnt_event: Option<u64>,
    /// /proc files: the text is made again when it is read from the start
    /// An open FIFO, and how often its other side had been opened before.
    pub fifo: Option<(Arc<Node>, u64)>,
    pub proc_src: Option<(super::vfs::ProcFile, u64)>,
    /// The memory it told of when it was opened (`ProcFile::private`).
    pub of_space: alloc::sync::Weak<crate::mm::paging::AddressSpace>,
}

pub type FileRef = Arc<Mutex<OpenFile>>;

impl OpenFile {
    fn writes(&self) -> bool { self.flags & O_ACCMODE != O_RDONLY && self.flags & O_PATH == 0 }
    /// The mount it was opened on; None: that of the initial root.
    pub fn mount(&self) -> Option<&Arc<Mnt>> { self.at.as_ref().map(|a| &a.last().mnt).or(self.mnt.as_ref()) }
    pub fn mount_id(&self) -> u64 { self.mount().map_or(super::mount::ROOT_ID, |m| m.id) }
    pub fn mount_flags(&self) -> u32 { self.mount().map_or(0, |m| m.flags()) }
    /// Remember where a confined task opened this.
    pub fn place(&mut self, at: Arc<super::mount::Pos>) {
        if self.writes() { at.last().mnt.writers.fetch_add(1, core::sync::atomic::Ordering::Relaxed); }
        self.at = Some(at);
    }
}

/// Open files in the whole system (/proc/sys/fs/file-nr).
#[repr(align(128))]
struct Here(core::sync::atomic::AtomicI64);
static OPEN: [Here; crate::arch::smp::MAX_CPUS] = [const { Here(core::sync::atomic::AtomicI64::new(0)) }; crate::arch::smp::MAX_CPUS];
/// (each processor counts for itself: one may be opened here and closed there)
#[inline]
fn opened(n: i64) { OPEN[crate::arch::smp::id()].0.fetch_add(n, core::sync::atomic::Ordering::Relaxed); }
pub fn open_files() -> i64 { OPEN.iter().map(|o| o.0.load(core::sync::atomic::Ordering::Relaxed)).sum::<i64>().max(0) }

/// A file is opened or closed: how many have it, and how many of those write.
fn count(kind: &FileKind, flags: u32, on: bool) {
    let FileKind::Node(n) = kind else { return };
    if flags & O_PATH != 0 { return; }
    for (c, yes) in n.open.iter().zip([flags & O_ACCMODE != O_RDONLY, true]) {
        if yes { if on { c.fetch_add(1, core::sync::atomic::Ordering::Relaxed); } else { c.fetch_sub(1, core::sync::atomic::Ordering::Relaxed); } }
    }
}

impl Drop for OpenFile {
    fn drop(&mut self) {
        count(&self.kind, self.flags, false);
        let quick = crate::swift::inside();
        if quick && crate::swift::path::simple(self) { opened(-1); return; }
        let _k = if quick { crate::swift::path::kernel() } else { None };
        if let Some(w) = self.what() { if self.told_open { super::notify::file(if self.writes() { super::notify::CLOSE_WRITE } else { super::notify::CLOSE_NOWRITE }, w); } }
        if let FileKind::Node(n) = &self.kind {
            let w = n.watch.load(core::sync::atomic::Ordering::Relaxed);
            if w & super::notify::LEASED != 0 { super::owner::closed(); }
            if w != 0 && self.flags & O_PATH == 0 { super::notify::ended(n); }
        }
        opened(-1);
        if let (Some(at), true) = (&self.at, self.writes()) { at.last().mnt.writers.fetch_sub(1, core::sync::atomic::Ordering::Relaxed); }
        // (it only named the pipe or the device, and is not counted there)
        if self.flags & O_PATH != 0 { return; }
        match &self.kind {
            FileKind::PipeRead(p) => { p.lock().readers -= 1; }
            FileKind::PipeWrite(p) => { p.lock().writers -= 1; }
            FileKind::PipeBoth(p) => { let mut g = p.lock(); g.readers -= 1; g.writers -= 1; }
            FileKind::Socket(s) => { crate::net::socket::release(s); }
            FileKind::Node(n) => {
                super::locks::file_gone(Arc::as_ptr(n) as usize, self as *const OpenFile as usize);
                if super::fuse::holds(n) { super::fuse::close(n, self.flags); return; }
                // not under the node's lock: the last close of a terminal removes
                // the node from /dev/pts, which takes it
                let dev = match n.inner.lock().kind { Kind::Dev(d) => Some(d), _ => None };
                match dev {
                    Some(Device::Kbd) => crate::drivers::keyboard::raw_close(),
                    Some(Device::Input(i)) => crate::drivers::input::close(i as usize),
                    Some(Device::Snd(d)) => crate::drivers::sound::close(d, self as *const OpenFile as usize),
                    Some(Device::Usb(u, uid)) => crate::drivers::xhci::usbfs_close(u, uid, self as *const OpenFile as usize),
                    Some(Device::Video(n)) => crate::drivers::uvc::close(n, self as *const OpenFile as usize),
                    Some(Device::PtyM(i)) => crate::pty::master_close(i),
                    Some(Device::Pts(i)) => crate::pty::slave_close(i),
                    // (its own files are opened by the kernel itself, for each piece)
                    Some(Device::Blk(b)) => crate::drivers::block::loops::closed(b as usize),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

pub fn new_file(kind: FileKind, flags: u32, path: &str) -> FileRef {
    opened(1);
    count(&kind, flags, true);
    Arc::new(Mutex::new(OpenFile { kind, offset: 0, listed: None, flags, spot: Arc::new(Place { path: String::from(path), mnt: None, from: None }), plain: false, at: None, dir: None, claimed: (0, 0), denied: 0, quiet: false, busy: false, told_open: false, owner: None, told: None, map: None, rd_seq: 0, wr_seq: 0, mnt_event: None, proc_src: None, of_space: alloc::sync::Weak::new(), fifo: None }))
}

/// Open the FIFO `node`; the number is how often its other side was opened
/// before (somebody who is there already counts as new: when they go, that is
/// the end).
pub fn open_fifo(node: &Arc<Node>, p: PipeRef, path: String, flags: u32) -> (FileRef, u64) {
    let acc = flags & O_ACCMODE;
    let (r, w) = (acc != O_WRONLY, acc != O_RDONLY);
    let other = {
        let mut g = p.lock();
        if g.readers + g.writers == 0 { g.buf.clear(); }
        g.readers += r as usize; g.writers += w as usize;
        g.opened[0] += r as u64; g.opened[1] += w as u64;
        g.opened[r as usize].wrapping_sub((r && g.writers > 0) as u64)
    };
    let f = new_file(if r && w { FileKind::PipeBoth(p) } else if r { FileKind::PipeRead(p) } else { FileKind::PipeWrite(p) }, flags, &path);
    f.lock().fifo = Some((node.clone(), other));
    (f, other)
}

/// A descriptor that only names what `f`, a pipe or a socket, is.
pub fn named(f: &FileRef) -> FileRef {
    let g = f.lock();
    let n = new_file(g.kind.clone(), O_PATH, &g.path);
    { let mut n = n.lock(); (n.at, n.mnt, n.dir, n.fifo) = (g.at.clone(), g.mnt.clone(), g.dir.clone(), g.fifo.clone()); }
    n
}

/// May the caller open the pipe `f` anew? Being given one end does not give
/// the other: like a file it has an owner and a mode.
pub fn may_reopen(f: &FileRef, flags: u32) -> bool {
    let (p, node) = { let g = f.lock(); match &g.kind { FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => (p.clone(), g.fifo.as_ref().map(|f| f.0.clone())), _ => return false } };
    let node = node.unwrap_or_else(|| { let (uid, gid, mode) = p.lock().own; Node::new(Kind::Fifo(p.clone()), mode, uid, gid) });
    let (uid, gid) = crate::proc::with_current(|p| (p.uid, p.gid));
    vfs::access(&node, uid, gid, match flags & O_ACCMODE { O_RDONLY => 4, O_WRONLY => 2, _ => 6 })
}

/// Another descriptor of a pipe, for the end `flags` ask for.
pub fn reopen_pipe(p: PipeRef, fifo: Option<(Arc<Node>, u64)>, flags: u32) -> FileRef {
    let acc = flags & O_ACCMODE;
    let (r, w) = (acc != O_WRONLY, acc != O_RDONLY);
    { let mut g = p.lock(); g.readers += r as usize; g.writers += w as usize; g.opened[0] += r as u64; g.opened[1] += w as u64; }
    let f = new_file(if r && w { FileKind::PipeBoth(p) } else if r { FileKind::PipeRead(p) } else { FileKind::PipeWrite(p) }, flags, "pipe:");
    f.lock().fifo = fifo;
    f
}

pub fn new_pipe() -> (FileRef, FileRef) {
    let (uid, gid) = crate::proc::with_current(|p| (p.uid, p.gid));
    // (not more than an ordinary user may ask for)
    let most = crate::sysctl::knobs::PIPE_MAX.get().max(4096) as usize;
    let cap = if most < PIPE_CAP && !crate::proc::cred::capable(crate::proc::cred::CAP_SYS_RESOURCE) { most } else { PIPE_CAP };
    let p = Arc::new(Mutex::new(Pipe { readers: 1, writers: 1, own: (uid, gid, 0o600), cap, ..Pipe::new() }));
    let r = new_file(FileKind::PipeRead(p.clone()), O_RDONLY, "pipe:");
    let w = new_file(FileKind::PipeWrite(p), O_WRONLY, "pipe:");
    (r, w)
}

pub fn pipe_name(p: &PipeRef) -> String { alloc::format!("pipe:[{}]", Arc::as_ptr(p) as usize & 0xffffff) }

/// Result of an I/O attempt: Ok(n), Err(errno) or Block (retry later).
pub enum Io { Done(i64), Block(crate::proc::Block) }

pub use crate::rng::{add_entropy, random_bytes};

fn would_block(flags: u32, b: crate::proc::Block) -> Io {
    if flags & O_NONBLOCK != 0 { Io::Done(-11) } else { Io::Block(b) }
}

/// Was `f` opened for reading (for writing)? With O_PATH it was for neither, nor
/// with both bits of the access mode. Sockets and event counters go both ways
/// by themselves, and a terminal opened for reading can be written to.
pub fn may(f: &FileRef, write: bool) -> bool {
    let g = f.lock();
    if g.flags & O_PATH != 0 { return false; }
    match g.flags & O_ACCMODE {
        O_RDWR => true,
        O_WRONLY => write,
        O_RDONLY if !write => true,
        O_RDONLY => match &g.kind {
            FileKind::Socket(_) | FileKind::EventFd(_) | FileKind::PipeWrite(_) => true,
            FileKind::Node(n) => matches!(n.inner.lock().kind, Kind::Dev(d) if d.is_tty()),
            _ => false,
        },
        _ => false,
    }
}

/// (The access mode is looked at here once more, before anything else: a call
/// that forgets to ask changes nothing.)
pub fn read(f: &FileRef, buf: &mut [u8]) -> Io {
    if !may(f, false) { return Io::Done(-9); }
    let asked = super::notify::Kept::new(super::notify::ACCESS_PERM, &f.lock());
    if let Some(Err(b)) = asked.map(|k| super::notify::permission(super::notify::ACCESS_PERM, k.what())) { return b.map_or(Io::Done(-1), Io::Block); }
    if let Some(n) = super::fuse::of(f) {
        // (it sleeps until the data is there: the place it goes to is looked at anew)
        let (at, off) = ((buf.as_mut_ptr() as u64, buf.len()), f.lock().offset);
        let data = match super::fuse::read(&n, off, buf.len()) { Ok(d) => d, Err(e) => return Io::Done(e) };
        if at.0 >> 47 == 0 { if let Err(e) = crate::syscall::put_bytes(at.0, &data) { return Io::Done(e); } } else { buf[..data.len()].copy_from_slice(&data); }
        f.lock().offset = off + data.len() as u64;
        return Io::Done(data.len() as i64);
    }
    // a /proc file kept open and rewound (top, mount monitors) is current again
    let again = { let of = f.lock(); if of.offset == 0 && (of.rd_seq > 0 || of.map.is_some()) { of.proc_src } else { None } };
    if let Some((p, space)) = again {
        // may look at this very file: not locked. (The task may be another by
        // now, or run another program, which has rights of its own.)
        let same = p.private().is_none_or(|t| { let now = space_of(t); crate::syscall::pidfd::may_look(t).is_ok() && alloc::sync::Weak::ptr_eq(&f.lock().of_space, &now) });
        let text = if same { super::procfs::generate(p, space) } else { Vec::new() };
        f.lock().kind = FileKind::Snapshot(text);
    }
    let r = read_file(f, buf);
    let mut seen = None;
    // (looking and finding the end is reading, too)
    if let (Io::Done(0), false) = (&r, buf.is_empty()) { let g = f.lock(); if let FileKind::Node(n) = &g.kind { accessed(n, g.flags, g.mount_flags()); } }
    if !matches!(r, Io::Done(0)) { let mut g = f.lock(); g.rd_seq += 1; if let Io::Done(1..) = &r {
        if let FileKind::Node(n) = &g.kind { accessed(n, g.flags, g.mount_flags()); }
        seen = super::notify::Kept::new(super::notify::ACCESS, &g);
    } }
    if let Some(k) = seen { super::notify::file(super::notify::ACCESS, k.what()); }
    r
}

/// A file was read: the time of that, unless the mount or the reader does not want it.
pub fn accessed(n: &Node, flags: u32, mount: u32) {
    if flags & O_NOATIME != 0 || mount & (mount::RO | mount::NOATIME) != 0 { return; }
    let mut g = n.inner.lock();
    match &g.kind { Kind::File(_) | Kind::Shm(_) | Kind::Symlink(_) => {} Kind::Dir(_) if mount & mount::NODIRATIME == 0 => {} _ => return }
    if !super::fuse::is(g.vol) { g.read_now(mount & mount::STRICTATIME != 0); }
}

fn read_file(f: &FileRef, buf: &mut [u8]) -> Io {
    let mut of = f.lock();
    let off = of.offset as usize;
    let flags = of.flags;
    let (io, adv) = match &of.kind {
        FileKind::Snapshot(data) => {
            let n = buf.len().min(data.len().saturating_sub(off));
            if n > 0 { buf[..n].copy_from_slice(&data[off..off + n]); } // reading past the end gives 0 bytes
            (Io::Done(n as i64), n)
        }
        FileKind::PipeRead(p) | FileKind::PipeBoth(p) => {
            let mut pp = p.lock();
            if buf.is_empty() { return Io::Done(0); }
            if pp.buf.is_empty() {
                if pp.writers == 0 { (Io::Done(0), 0) }
                else { (would_block(flags, crate::proc::Block::PipeRead(p.clone())), 0) }
            } else {
                let n = buf.len().min(pp.buf.len());
                let full = !pp.roomy();
                let (a, b) = pp.buf.as_slices();
                let k = n.min(a.len());
                buf[..k].copy_from_slice(&a[..k]);
                buf[k..n].copy_from_slice(&b[..n - k]);
                pp.buf.drop_front(n);
                if full && pp.roomy() { pp.room += 1; }
                (Io::Done(n as i64), 0)
            }
        }
        FileKind::PipeWrite(_) | FileKind::Epoll(_) => (Io::Done(-9), 0),
        FileKind::Pages(p) => {
            if off % 8 != 0 || buf.len() % 8 != 0 { return Io::Done(-22); }
            let p = p.clone();
            drop(of);
            let mut w = alloc::vec![0u64; (buf.len() / 8).min(8192)];
            let n = p.words(off as u64 / 8, &mut w);
            for (b, w) in buf.chunks_exact_mut(8).zip(&w[..n]) { b.copy_from_slice(&w.to_le_bytes()); }
            f.lock().offset += n as u64 * 8;
            return Io::Done(n as i64 * 8);
        }
        FileKind::Mem(m) => {
            let m = m.clone();
            drop(of); // a page of the program may come from a disk
            let Some(space) = m.upgrade() else { return Io::Done(0) };
            // up to the first page that is not there
            let mut n = 0;
            while n < buf.len() {
                let at = off as u64 + n as u64;
                let k = (4096 - (at & 4095) as usize).min(buf.len() - n);
                if !space.read(at, &mut buf[n..n + k]) { break; }
                n += k;
            }
            if n == 0 && !buf.is_empty() { return Io::Done(-5); }
            f.lock().offset += n as u64;
            return Io::Done(n as i64);
        }
        FileKind::Dev(d) => {
            let d = d.clone();
            drop(of); // the driver may look at the file
            let r = d.read(buf);
            if r == -11 { return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
            return Io::Done(r);
        }
        FileKind::Socket(s) => {
            let s = s.clone();
            drop(of);
            return crate::net::socket::read(&s, f, buf, flags);
        }
        FileKind::TimerFd(t) => {
            if buf.len() < 8 { return Io::Done(-22); }
            let mut g = t.lock();
            let n = match g.take() { Ok(n) => n, Err(e) => return Io::Done(e) };
            if n == 0 {
                let dl = g.deadline();
                drop(g); drop(of);
                return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], dl));
            }
            buf[..8].copy_from_slice(&n.to_le_bytes());
            (Io::Done(8), 0)
        }
        FileKind::SignalFd(s) => {
            if buf.len() < 128 { return Io::Done(-22); }
            let (tgid, mask) = { let g = s.lock(); (g.tgid, g.mask) };
            // signals pending for this thread group and selected by the mask
            let bits = crate::proc::with_current(|p| p.sig.pending) & mask;
            let bits = bits | (s.lock().pending & mask);
            if bits == 0 { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
            let sig = bits.trailing_zeros() + 1;
            let bit = 1u64 << (sig - 1);
            // (a child reads its own through the descriptor it inherited)
            let own = crate::proc::with_current(|p| (p.sig.pending & bit != 0).then_some(p.tgid));
            let (i, more) = crate::proc::signal::take_group(own.unwrap_or(tgid), sig);
            if !more { s.lock().pending &= !bit; }
            // struct signalfd_siginfo
            buf[..128].fill(0);
            let mut w = |o: usize, v: u32| buf[o..o + 4].copy_from_slice(&v.to_le_bytes());
            let mut i = i;
            let b = i.seen(&crate::proc::with_current(|p| p.ns.pid.clone()));
            i.f[0] = u64::from_le_bytes(b[16..24].try_into().unwrap());
            let (lo, hi) = (|v: u64| v as u32, |v: u64| (v >> 32) as u32);
            w(0, sig); w(4, i.errno as u32); w(8, i.code as u32);
            if i.code == crate::proc::signal::SI_TIMER { w(24, lo(i.f[0])); w(32, hi(i.f[0])); } else { w(12, lo(i.f[0])); w(16, hi(i.f[0])); }
            if sig == crate::proc::signal::SIGCHLD && i.code > 0 { w(40, lo(i.f[1])); } else { w(44, lo(i.f[1])); w(48, lo(i.f[1])); w(52, hi(i.f[1])); }
            (Io::Done(128), 0)
        }
        FileKind::Inotify(i) => {
            if i.lock().is_empty() { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
            (Io::Done(super::notify::read_inotify(i, buf)), 0)
        }
        FileKind::EventFd(e) => {
            if buf.len() < 8 { return Io::Done(-22); }
            let mut g = e.lock();
            if g.count == 0 { drop(g); drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
            let v = if g.semaphore { 1 } else { g.count };
            g.count -= v;
            buf[..8].copy_from_slice(&v.to_le_bytes());
            (Io::Done(8), 0)
        }
        FileKind::Node(node) => {
            super::vfs::ensure(node);
            let g = node.inner.lock();
            if !g.loaded { return Io::Done(-5); } // could not be read from disk
            match &g.kind {
                Kind::File(d) => {
                    let n = buf.len().min(d.len().saturating_sub(off));
                    if n > 0 { buf[..n].copy_from_slice(&d[off..off + n]); } // reading past the end gives 0 bytes
                    (Io::Done(n as i64), n)
                }
                Kind::Shm(o) => { let n = o.read(off as u64, buf); (Io::Done(n as i64), n) }
                Kind::Dir(_) => (Io::Done(-21), 0),
                Kind::Dev(dev) => match *dev {
                    Device::Console | Device::Vt(_) => {
                        let n = dev.vt().unwrap_or(0);
                        drop(g);
                        if let Err(e) = crate::proc::background(crate::tty::sid_of(n), crate::tty::fg(n), crate::proc::signal::SIGTTIN) { return if e == crate::proc::RESTART { Io::Block(crate::proc::Block::Forever) } else { Io::Done(e) }; }
                        match crate::tty::read(n, buf) {
                            Some(k) => (Io::Done(k as i64), 0),
                            None => (would_block(flags, crate::proc::Block::Tty(n as u8)), 0),
                        }
                    }
                    Device::Null => (Io::Done(0), 0),
                    Device::GfxTest => (Io::Done(-22), 0),
                    Device::Zero => { buf.fill(0); (Io::Done(buf.len() as i64), 0) }
                    Device::Full => { buf.fill(0); (Io::Done(buf.len() as i64), 0) }
                    Device::Random | Device::Urandom => { random_bytes(buf); (Io::Done(buf.len() as i64), 0) }
                    Device::Kmsg => {
                        // one message each time, and then those to come
                        match crate::log::record(off as u64) {
                            Some((m, _)) if m.len() > buf.len() => (Io::Done(-22), 0),
                            Some((m, next)) => { buf[..m.len()].copy_from_slice(&m); (Io::Done(m.len() as i64), next as usize - off) }
                            None => { drop(g); drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
                        }
                    }
                    Device::PtyM(i) | Device::Pts(i) => {
                        let master = matches!(dev, Device::PtyM(_));
                        drop(g);
                        if !master { if let Err(e) = crate::proc::background(crate::pty::sid(i), crate::pty::fg(i), crate::proc::signal::SIGTTIN) { return if e == crate::proc::RESTART { Io::Block(crate::proc::Block::Forever) } else { Io::Done(e) }; } }
                        let r = if master { crate::pty::master_read(i, buf) } else { crate::pty::slave_read(i, buf) };
                        match r {
                            Some(n) => (Io::Done(n), 0),
                            None => { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
                        }
                    }
                    Device::Ptmx | Device::Dri | Device::Card(_) | Device::Nvidia(_) => (Io::Done(-5), 0),
                    Device::Input(i) => {
                        drop(g);
                        if buf.len() < if crate::proc::with_current(|p| p.c32.on) { 16 } else { 24 } { return Io::Done(-22); }
                        let n = crate::drivers::input::read(i as usize, buf);
                        if n == 0 { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
                        (Io::Done(n as i64), 0)
                    }
                    Device::Kbd => {
                        drop(g);
                        let n = crate::drivers::keyboard::raw_read(buf);
                        if n == 0 { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)); }
                        (Io::Done(n as i64), 0)
                    }
                    Device::Fb => {
                        drop(g);
                        let n = crate::drivers::fbdev::read(off, buf);
                        (Io::Done(n as i64), n)
                    }
                    Device::Snd(d @ (0 | 2)) => {
                        drop(g);
                        let key = crate::drivers::drm::key_of(&of);
                        drop(of);
                        return if d == 2 { crate::drivers::sound::timer_read(key, f, buf, flags & O_NONBLOCK != 0) }
                            else { crate::drivers::sound::control_read(d >> 4, key, f, buf, flags & O_NONBLOCK != 0) };
                    }
                    Device::Usb(u, uid) => {
                        drop(g);
                        let n = crate::drivers::xhci::usbfs_read(u, uid, off as u64, buf);
                        (Io::Done(n), n.max(0) as usize)
                    }
                    Device::Tun | Device::Fuse | Device::Uhid | Device::Hidraw(_) | Device::Uinput | Device::Udmabuf | Device::Latency | Device::Rtc | Device::TtyUsb(..) | Device::Rfkill | Device::DmControl | Device::LoopControl | Device::Snd(_) | Device::Video(_) | Device::Tty | Device::Num(..) => (Io::Done(-22), 0),
                    Device::Efi(id) => {
                        drop(g);
                        match crate::drivers::efi::read(id) {
                            Ok(v) => { let n = buf.len().min(v.len().saturating_sub(off)); if n > 0 { buf[..n].copy_from_slice(&v[off..off + n]); } (Io::Done(n as i64), n) }
                            Err(e) => (Io::Done(e), 0),
                        }
                    }
                    Device::Attr(id) => {
                        // (nothing stays locked: a driver may have to wait for its device)
                        drop(g);
                        drop(of);
                        let t = crate::drivers::attr_read(id);
                        let n = buf.len().min(t.len().saturating_sub(off));
                        if n > 0 { buf[..n].copy_from_slice(&t.as_bytes()[off..off + n]); }
                        f.lock().offset += n as u64;
                        return Io::Done(n as i64);
                    }
                    Device::Blk(b) => {
                        drop(g);
                        let n = crate::drivers::block::read(b as usize, off as u64, buf);
                        (Io::Done(n), if n > 0 { n as usize } else { 0 })
                    }
                    Device::BootFile(i) => {
                        let d = crate::fs::persist::boot_file(i);
                        let n = buf.len().min(d.len().saturating_sub(off));
                        if n > 0 { buf[..n].copy_from_slice(&d[off..off + n]); } // reading past the end gives 0 bytes
                        (Io::Done(n as i64), n)
                    }
                },
                Kind::Proc(_) | Kind::Symlink(_) | Kind::Socket(_) | Kind::Fifo(_) | Kind::Ns(_) => (Io::Done(-22), 0),
            }
        }
    };
    of.offset += adv as u64;
    io
}

pub fn write(f: &FileRef, data: &[u8]) -> Io {
    if !may(f, true) { return Io::Done(-9); }
    if let Some(n) = super::fuse::of(f) {
        // (a copy: whose memory this is may be another one's after a sleep)
        let (data, off) = (data.to_vec(), { let g = f.lock(); if g.flags & O_APPEND != 0 { None } else { Some(g.offset) } });
        if off.is_some_and(|o| too_large(o + data.len() as u64)) { return Io::Done(-27); }
        return match super::fuse::write(&n, off, &data) { Ok((end, k)) => { f.lock().offset = end; Io::Done(k as i64) } Err(e) => Io::Done(e) };
    }
    let r = write_file(f, data);
    if !matches!(r, Io::Done(n) if n == data.len() as i64) { f.lock().wr_seq += 1; }
    // the disk writes it later, but it is this program that wants it written
    if let Io::Done(n) = r {
        if n > 0 { super::notify::of(super::notify::MODIFY, f); }
        if n > 0 && crate::arch::smp::this().group != 0 {
            if let Some(d) = node_of(f).and_then(|n| super::diskroot::device_of(&n)) { crate::cgroup::io(d, true, n as u64); }
        }
    }
    r
}

/// RLIMIT_FSIZE: may a file reach `end`? If not, SIGXFSZ is on its way.
pub fn too_large(end: u64) -> bool {
    let most = crate::proc::with_current(|p| p.limits[1].0);
    if end <= most { return false; }
    crate::proc::signal::send(crate::proc::current_pid(), 25);
    true
}

fn write_file(f: &FileRef, data: &[u8]) -> Io {
    let mut of = f.lock();
    let flags = of.flags;
    let cur = of.offset as usize;
    let (io, newoff) = match &of.kind {
        FileKind::Snapshot(_) | FileKind::Node(_) if of.path.ends_with("/uevent") && of.path.starts_with("/sys/") => {
            let p = of.path.clone();
            drop(of);
            return Io::Done(crate::net::uevent_asked(&p, data));
        }
        FileKind::Snapshot(_) => match &of.map { Some(m) => (Io::Done(m.write(of.offset, data)), None), None => (Io::Done(-9), None) },
        FileKind::PipeRead(_) | FileKind::Pages(_) | FileKind::Epoll(_) | FileKind::SignalFd(_) | FileKind::Inotify(_) => (Io::Done(-9), None),
        FileKind::TimerFd(_) => (Io::Done(-22), None),
        FileKind::Mem(m) => {
            let m = m.clone();
            drop(of);
            let Some(space) = m.upgrade() else { return Io::Done(0) };
            if !crate::ptrace::poke(&space, cur as u64, data) { return Io::Done(-5); }
            f.lock().offset += data.len() as u64;
            return Io::Done(data.len() as i64);
        }
        FileKind::Dev(d) => {
            let d = d.clone();
            drop(of);
            let r = d.write(data);
            if r == -11 { return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLOUT)], 0)); }
            return Io::Done(r);
        }
        FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => {
            let mut pp = p.lock();
            if pp.readers == 0 { (Io::Done(-32), None) }
            else {
                let space = pp.cap.saturating_sub(pp.buf.len());
                if space == 0 { (would_block(flags, crate::proc::Block::PipeWrite(p.clone())), None) }
                // A blocking write returns when all of it is written: once there
                // is room it is taken whole (the buffer goes over its nominal
                // size by at most this one write), because the system call is
                // restarted from the start when it sleeps and cannot resume in
                // the middle. Wine treats a short count as a protocol error.
                // Without blocking, up to PIPE_BUF bytes are all or nothing.
                else if flags & O_NONBLOCK != 0 && data.len() <= PIPE_BUF && space < data.len() { (Io::Done(-11), None) }
                else {
                    let n = if flags & O_NONBLOCK != 0 { space.min(data.len()) } else { data.len() };
                    if pp.buf.extend(&data[..n]) { pp.came += 1; (Io::Done(n as i64), None) } else { (Io::Done(-12), None) }
                }
            }
        }
        FileKind::Socket(s) => {
            let s = s.clone();
            drop(of);
            return crate::net::socket::write(&s, f, data, flags);
        }
        FileKind::EventFd(e) => {
            if data.len() < 8 { return Io::Done(-22); }
            let v = u64::from_le_bytes(data[..8].try_into().unwrap());
            if v == u64::MAX { return Io::Done(-22); }
            let mut g = e.lock();
            if u64::MAX - g.count <= v { drop(g); drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLOUT)], 0)); }
            g.count += v;
            g.writes += 1;
            (Io::Done(8), None)
        }
        FileKind::Node(node) => {
            // (opened before it became a swap file, which is the kernel's: ETXTBSY)
            if crate::mm::swap::is_area(node) { return Io::Done(-26); }
            // (no file ends where an offset would be negative)
            let regular = matches!(node.inner.lock().kind, Kind::File(_) | Kind::Shm(_));
            let data = if regular && flags & O_APPEND == 0 && !data.is_empty() {
                let room = (i64::MAX as usize).saturating_sub(cur);
                if room == 0 { return Io::Done(-27); }
                &data[..data.len().min(room)]
            } else { data };
            super::vfs::ensure(node);
            super::vfs::written(node);
            let most = crate::proc::with_current(|p| p.limits[1].0);
            let mut data = data;
            // what still fits on the disk is written
            if !data.is_empty() {
                let at = if flags & O_APPEND != 0 { None } else { Some(cur as u64) };
                match super::room::grow(node, at, data.len() as u64) { Ok(0) => return Io::Done(-28), Ok(n) => data = &data[..n as usize], Err(e) => return Io::Done(e) }
            }
            let mut g = node.inner.lock();
            if !g.loaded { return Io::Done(-5); }
            // what still fits below the limit is written
            if most != u64::MAX && !data.is_empty() {
                let size = match &g.kind { Kind::File(d) => Some(d.len()), Kind::Shm(o) => Some(o.size() as usize), _ => None };
                if let Some(size) = size {
                    let off = if flags & O_APPEND != 0 { size } else { cur };
                    let room = (most as usize).saturating_sub(off);
                    if room == 0 { drop(g); drop(of); too_large(u64::MAX - 1); return Io::Done(-27); }
                    data = &data[..room.min(data.len())];
                }
            }
            let whole = g.vol != 0 && !g.on_disk;
            // a file in memory that grows large goes on in pages: one block
            // would be copied whole each time it has to be larger
            if g.vol == 0 && !g.on_disk && !data.is_empty() {
                let pages = match &g.kind { Kind::File(d) if d.len() >= 1 << 20 && cur.max(if flags & O_APPEND != 0 { d.len() } else { 0 }) + data.len() > d.capacity() || flags & O_APPEND == 0 && cur > d.len() + (1 << 20) => crate::mm::shm::ShmObj::from_bytes(d), _ => None };
                if let Some(o) = pages { g.kind = Kind::Shm(alloc::sync::Arc::new(o)); }
            }
            let sparse = g.on_disk && crate::fs::diskroot::has_flags(g.vol);
            match &mut g.kind {
                Kind::File(d) => {
                    let had = d.len();
                    let off = if flags & O_APPEND != 0 { had } else { cur };
                    // large files on a disk go to the page cache
                    // instead of one block of kernel memory
                    // (and so do those with holes, which take no room there)
                    let big = g.on_disk && ((off + data.len()) as u64 >= crate::fs::diskroot::PAGED_MIN || sparse && off >= had + 4096);
                    if big && crate::fs::diskroot::make_paged(&mut g) {
                        let Kind::Shm(o) = &g.kind else { unreachable!() };
                        let n = o.write(off as u64, data);
                        g.t.m = super::vfs::stamp();
                        g.mark(off);
                        if n == 0 && !data.is_empty() { return Io::Done(-28); }
                        (Io::Done(n as i64), Some((off + n) as u64))
                    } else {
                        let Kind::File(d) = &mut g.kind else { unreachable!() };
                        if !super::vfs::grow(d, off + data.len()) { return Io::Done(-28); }
                        d[off..off + data.len()].copy_from_slice(data);
                        g.t.m = super::vfs::stamp();
                        g.mark(off);
                        (Io::Done(data.len() as i64), Some((off + data.len()) as u64))
                    }
                }
                Kind::Shm(o) if whole && o.is_paged() => {
                    // a large file on a FAT volume being changed: plain data again
                    if !crate::fs::volume::unpage(&mut g) { return Io::Done(-12); }
                    let Kind::File(d) = &mut g.kind else { return Io::Done(-5) };
                    let off = if flags & O_APPEND != 0 { d.len() } else { cur };
                    if !super::vfs::grow(d, off + data.len()) { return Io::Done(-28); }
                    d[off..off + data.len()].copy_from_slice(data);
                    g.t.m = super::vfs::stamp();
                    g.mark(off);
                    (Io::Done(data.len() as i64), Some((off + data.len()) as u64))
                }
                Kind::Shm(o) => {
                    use crate::mm::shm::{SEAL_FUTURE_WRITE, SEAL_GROW, SEAL_WRITE};
                    let off = if flags & O_APPEND != 0 { o.size() as usize } else { cur };
                    if o.sealed(SEAL_WRITE | SEAL_FUTURE_WRITE) { return Io::Done(-1); }
                    let room = if o.sealed(SEAL_GROW) { (o.size() as usize).saturating_sub(off).min(data.len()) } else { data.len() };
                    if room == 0 && !data.is_empty() { return Io::Done(-1); }
                    let data = &data[..room];
                    let n = o.write(off as u64, data);
                    g.t.m = super::vfs::stamp();
                    if n == 0 && !data.is_empty() { return Io::Done(-28); }
                    g.mark(off);
                    (Io::Done(n as i64), Some((off + n) as u64))
                }
                Kind::Dev(d @ (Device::Console | Device::Vt(_))) => { let n = d.vt().unwrap_or(0); drop(g); crate::tty::write(n, data); (Io::Done(data.len() as i64), None) }
                Kind::Dev(Device::PtyM(i)) => { let i = *i; drop(g); (Io::Done(crate::pty::master_write(i, data)), None) }
                Kind::Dev(Device::Pts(i)) => {
                    let i = *i;
                    drop(g);
                    match crate::pty::slave_write(i, data) {
                        Some(n) => (Io::Done(n), None),
                        None => { drop(of); return would_block(flags, crate::proc::Block::Files(alloc::vec![(f.clone(), POLLOUT)], 0)); }
                    }
                }
                Kind::Dev(Device::Kmsg) => {
                    drop(g);
                    if let Ok(s) = core::str::from_utf8(data) {
                        // (<6>: how important it is; the messages here have no levels)
                        let s = s.strip_prefix('<').and_then(|r| r.split_once('>')).filter(|(n, _)| !n.is_empty() && n.len() < 5 && n.bytes().all(|c| c.is_ascii_digit())).map_or(s, |(_, t)| t);
                        crate::klog!("{}", s.trim_end());
                    }
                    (Io::Done(data.len() as i64), None)
                }
                Kind::Dev(Device::Full) => (Io::Done(-28), None),
                // stirred in; anyone may write, so it counts as nothing more
                Kind::Dev(Device::Random | Device::Urandom) => { add_entropy(&data[..data.len().min(4096)]); (Io::Done(data.len() as i64), None) }
                Kind::Dev(Device::Attr(id)) => { let id = *id; drop(g); drop(of); return Io::Done(crate::drivers::attr_write(id, data)); }
                Kind::Dev(Device::Efi(id)) => { let id = *id; drop(g); (Io::Done(crate::drivers::efi::write(id, data)), None) }
                Kind::Dev(Device::Fb) => {
                    drop(g);
                    let n = crate::drivers::fbdev::write(cur, data);
                    (Io::Done(n as i64), Some((cur + n) as u64))
                }
                Kind::Dev(Device::Blk(b)) => {
                    let b = *b as usize;
                    drop(g);
                    let n = crate::drivers::block::write(b, cur as u64, data);
                    (Io::Done(n), if n > 0 { Some(cur as u64 + n as u64) } else { None })
                }
                Kind::Dev(Device::BootFile(_)) => (Io::Done(-30), None),
                Kind::Dev(Device::Input(i)) => { let i = *i as usize; drop(g); (Io::Done(crate::drivers::input::write(i, data)), None) }
                Kind::Dev(_) => (Io::Done(data.len() as i64), None),
                Kind::Dir(_) => (Io::Done(-21), None),
                _ => (Io::Done(-22), None),
            }
        }
    };
    if let Some(o) = newoff { of.offset = o; }
    drop(of);
    if crate::fs::diskroot::writeback_needed() { crate::fs::diskroot::sync_disks(); }
    io
}

/// Readiness mask (POLLIN/POLLOUT/POLLHUP/POLLERR) without blocking.
pub fn poll(f: &FileRef) -> u16 {
    let of = f.lock();
    match &of.kind {
        FileKind::Snapshot(_) => match of.mnt_event {
            // the mount table: always readable, "urgent" when it changed
            Some(seen) => POLLIN | if seen != super::vfs::mount_event() { POLLPRI | POLLERR } else { 0 },
            None => POLLIN | POLLOUT,
        },
        FileKind::Mem(_) => POLLIN | POLLOUT,
        FileKind::Pages(_) => POLLIN,
        FileKind::PipeRead(p) => {
            let g = p.lock();
            let mut r = 0;
            if !g.buf.is_empty() { r |= POLLIN; }
            // a FIFO is not at its end before anybody has written to it
            let new = of.fifo.as_ref().is_some_and(|f| f.1 == g.opened[1]);
            if g.writers == 0 && !new { r |= POLLHUP; }
            r
        }
        FileKind::PipeBoth(p) => { let g = p.lock(); if g.buf.is_empty() { POLLOUT } else if g.roomy() { POLLIN | POLLOUT } else { POLLIN } }
        FileKind::PipeWrite(p) => {
            let g = p.lock();
            if g.readers == 0 { POLLERR | POLLOUT } else if g.roomy() { POLLOUT } else { 0 }
        }
        FileKind::Socket(s) => { let s = s.clone(); drop(of); crate::net::socket::poll(&s) }
        FileKind::EventFd(e) => { let c = e.lock().count; (if c < u64::MAX - 1 { POLLOUT } else { 0 }) | if c > 0 { POLLIN } else { 0 } | if c == u64::MAX { POLLERR } else { 0 } }
        FileKind::TimerFd(t) => if t.lock().ready() { POLLIN } else { 0 },
        FileKind::Dev(d) => { let d = d.clone(); drop(of); d.poll() }
        FileKind::SignalFd(s) => { let g = s.lock(); if g.pending & g.mask != 0 { POLLIN } else { 0 } }
        FileKind::Inotify(i) => if i.lock().is_empty() { 0 } else { POLLIN },
        FileKind::Epoll(e) => {
            let e = e.clone();
            drop(of);
            let ready = e.lock().ready();
            if ready { POLLIN } else { 0 }
        }
        FileKind::Node(n) => {
            let k = match &n.inner.lock().kind { Kind::Dev(d) => Some(*d), _ => None };
            match k {
                Some(d @ (Device::Console | Device::Vt(_))) => POLLOUT | if crate::tty::has_input(d.vt().unwrap_or(0)) { POLLIN } else { 0 },
                Some(Device::Kbd) => if crate::drivers::keyboard::raw_available() { POLLIN } else { 0 },
                Some(Device::Kmsg) => POLLOUT | if of.offset < crate::log::end() { POLLIN } else { 0 },
                Some(Device::Input(i)) => if crate::drivers::input::available(i as usize) { POLLIN } else { 0 },
                Some(Device::Snd(d)) => crate::drivers::sound::poll(d, crate::drivers::drm::key_of(&of)),
                Some(Device::Video(n)) => crate::drivers::uvc::poll(n, crate::drivers::drm::key_of(&of)),
                Some(Device::Usb(u, uid)) => crate::drivers::xhci::usbfs_poll(u, uid, crate::drivers::drm::key_of(&of)),
                Some(Device::PtyM(i)) => {
                    let (r, w) = crate::pty::master_poll(i);
                    (if r { POLLIN } else { 0 }) | if w { POLLOUT } else { 0 }
                }
                Some(Device::Pts(i)) => {
                    let (r, w, hup) = crate::pty::slave_poll(i);
                    (if r { POLLIN } else { 0 }) | (if w { POLLOUT } else { 0 }) | if hup { POLLHUP | POLLIN } else { 0 }
                }
                _ => POLLIN | POLLOUT,
            }
        }
    }
}

/// Whether waiting for `f` can be left to the counters of proc::STAMPS; those
/// it depends on, and those an operation on it moves.
fn stamps(f: &FileRef, moved: bool, on: &mut Vec<u16>) -> bool {
    use crate::proc::stamp_of;
    let of = f.lock();
    match &of.kind {
        FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => on.push(stamp_of(Arc::as_ptr(p) as *const u8 as u64)),
        FileKind::EventFd(e) => on.push(stamp_of(Arc::as_ptr(e) as *const u8 as u64)),
        FileKind::TimerFd(t) => on.push(stamp_of(Arc::as_ptr(t) as *const u8 as u64)),
        FileKind::Inotify(i) => on.push(stamp_of(Arc::as_ptr(i) as *const u8 as u64)),
        // (a signal is an event for all)
        FileKind::SignalFd(_) => {}
        FileKind::Epoll(e) if moved => on.push(stamp_of(Arc::as_ptr(e) as *const u8 as u64)),
        FileKind::Socket(s) => { let s = s.clone(); drop(of); return crate::net::unix::stamps(&s, on); }
        // plain files and texts of /proc are always ready
        FileKind::Node(n) => {
            let g = n.inner.lock();
            let Kind::Dev(d) = &g.kind else { return moved && matches!(g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)) };
            use crate::proc::thing::*;
            on.push(stamp_of(match *d {
                Device::Null | Device::Zero => return moved,
                Device::Input(i) => INPUT + i as u64,
                d @ (Device::Console | Device::Vt(_)) => TTY + d.vt().unwrap_or(0) as u64,
                Device::PtyM(i) | Device::Pts(i) => PTY + i as u64,
                // (the streams go on with the clock)
                Device::Snd(d) if d & 15 == 0 => SOUND,
                Device::Kmsg => LOG,
                _ => return false,
            }));
        }
        FileKind::Snapshot(_) if !moved && of.mnt_event.is_some() => on.push(stamp_of(crate::proc::thing::MOUNTS)),
        FileKind::Snapshot(_) => return moved && of.mnt_event.is_none() && of.map.is_none(),
        FileKind::Dev(d) => match d.stamp() { Some(o) => on.push(stamp_of(o)), None => return false },
        _ => return false,
    }
    true
}

/// A task that found `f` not ready goes to sleep on it.
pub fn depends(f: &FileRef, g: &mut crate::proc::Gate) {
    let e = match &f.lock().kind { FileKind::Epoll(e) => Some(e.clone()), _ => None };
    if let Some(e) = e { return super::epoll::depends(&e, g); }
    if let FileKind::TimerFd(t) = &f.lock().kind {
        let t = t.lock().deadline();
        if t != 0 && (g.until == 0 || t < g.until) { g.until = t; }
    }
    // (the simple display driver's events have a time)
    let d = match &f.lock().kind { FileKind::Dev(d) => Some(d.clone()), _ => None };
    let t = d.map_or(0, |d| d.until());
    if t != 0 && (g.until == 0 || t < g.until) { g.until = t; }
    if !stamps(f, false, &mut g.on) { g.timed = true; }
}

/// What the readiness of `f` depends on, if that is little: at most two
/// counters, and until when it holds (uptime ns; 0: for ever).
pub fn still(f: &FileRef) -> Option<([u16; 2], u8, u64)> {
    let (d, t) = match &f.lock().kind { FileKind::Epoll(_) => return None, FileKind::Dev(d) => (Some(d.clone()), 0), FileKind::TimerFd(t) => (None, t.lock().deadline()), _ => (None, 0) };
    let mut on = Vec::new();
    if !stamps(f, false, &mut on) || on.len() > 2 { return None; }
    let mut a = [0; 2];
    a[..on.len()].copy_from_slice(&on);
    Some((a, on.len() as u8, d.map_or(t, |d| d.until())))
}

/// `poll` and `edge` without the kernel lock, of what is most often waited for
/// (swift.rs).
pub fn poll_now(f: &FileRef) -> Option<(u16, (u64, u64))> {
    use super::epoll::fold;
    use crate::swift::grab;
    let of = grab(f)?;
    let (r, (i, o)) = match &of.kind {
        FileKind::PipeRead(p) => {
            let g = grab(p)?;
            let new = of.fifo.as_ref().is_some_and(|f| f.1 == g.opened[1]);
            return Some(((if g.buf.is_empty() { 0 } else { POLLIN }) | if g.writers == 0 && !new { POLLHUP } else { 0 }, (fold(&[g.came, (g.writers == 0) as u64]), 0)));
        }
        FileKind::PipeWrite(p) => { let g = grab(p)?; return Some((if g.readers == 0 { POLLERR | POLLOUT } else if g.roomy() { POLLOUT } else { 0 }, (0, fold(&[g.room, (g.readers == 0) as u64])))); }
        FileKind::EventFd(e) => { let g = grab(e)?; let c = g.count; ((if c < u64::MAX - 1 { POLLOUT } else { 0 }) | if c > 0 { POLLIN } else { 0 } | if c == u64::MAX { POLLERR } else { 0 }, (g.writes, 0)) }
        FileKind::TimerFd(t) => { let g = grab(t)?; (if g.ready() { POLLIN } else { 0 }, (g.edge(), 0)) }
        FileKind::SignalFd(s) => { let g = grab(s)?; (if g.pending & g.mask != 0 { POLLIN } else { 0 }, (g.pending, 0)) }
        FileKind::Inotify(i) => { let g = grab(i)?; (if g.is_empty() { 0 } else { POLLIN }, (g.count(), 0)) }
        FileKind::Socket(s) => crate::net::socket::poll_now(s)?,
        _ => return None,
    };
    Some((r, (fold(&[i, of.rd_seq]), fold(&[o, of.wr_seq]))))
}

/// `f` is about to be read, written or closed: false if it cannot be told
/// who that concerns.
pub fn touched(f: &FileRef) -> bool {
    let mut on = Vec::new();
    let known = stamps(f, true, &mut on);
    on.into_iter().for_each(|i| { crate::proc::stamp(i); });
    known
}

/// The caller has been told about these events: a mount-table change is
/// reported once.
pub fn poll_ack(f: &FileRef, revents: u16) {
    if revents & (POLLPRI | POLLERR) == 0 { return; }
    let mut of = f.lock();
    if of.mnt_event.is_some() { of.mnt_event = Some(super::vfs::mount_event()); }
}

/// Values that move when something new happened for a reader / a writer; see
/// fs/epoll.rs.
pub fn edge(f: &FileRef) -> (u64, u64) {
    use super::epoll::fold;
    let of = f.lock();
    let (rd, wr) = (of.rd_seq, of.wr_seq);
    let (i, o) = match &of.kind {
        FileKind::PipeRead(p) => { let g = p.lock(); return (fold(&[g.came, (g.writers == 0) as u64]), 0) }
        FileKind::PipeWrite(p) => { let g = p.lock(); return (0, fold(&[g.room, (g.readers == 0) as u64])) }
        FileKind::PipeBoth(p) => { let g = p.lock(); return (g.came, g.room) }
        FileKind::Socket(s) => { let s = s.clone(); drop(of); crate::net::socket::edge(&s) }
        FileKind::EventFd(e) => (e.lock().writes, 0),
        FileKind::TimerFd(t) => (t.lock().edge(), 0),
        FileKind::Dev(d) => { let d = d.clone(); drop(of); (d.edge(), 0) }
        FileKind::SignalFd(s) => (s.lock().pending, 0),
        FileKind::Inotify(i) => (i.lock().count(), 0),
        FileKind::Epoll(e) => { let e = e.clone(); drop(of); let v = e.lock().edge(); (v, 0) }
        FileKind::Snapshot(_) => (if of.mnt_event.is_some() { super::vfs::mount_event() } else { 0 }, 0),
        FileKind::Node(_) | FileKind::Mem(_) | FileKind::Pages(_) => (0, 0),
    };
    (fold(&[i, rd]), fold(&[o, wr]))
}

/// The memory of a task as it is now.
fn space_of(pid: u32) -> alloc::sync::Weak<crate::mm::paging::AddressSpace> { crate::proc::PROCS.lock().get(&pid).and_then(|p| p.space.as_ref().map(Arc::downgrade)).unwrap_or_default() }

pub fn open_node(node: Arc<Node>, path: String, flags: u32) -> FileRef {
    // only a name: no device is opened, no text of /proc made
    if flags & O_PATH != 0 { return new_file(FileKind::Node(node), flags, &path); }
    let (proc_kind, space) = { let g = node.inner.lock(); (if let Kind::Proc(p) = g.kind { Some(p) } else { None }, g.disk_size) };
    let dev = if let Kind::Dev(d) = node.inner.lock().kind { Some(d) } else { None };
    if dev == Some(Device::Kbd) { crate::drivers::keyboard::raw_open(); }
    if let Some(Device::Input(i)) = dev { crate::drivers::input::open(i as usize); }
    let kind = match proc_kind {
        Some(vfs::ProcFile::PidMem(p)) => FileKind::Mem(space_of(p)),
        Some(vfs::ProcFile::PidPages(p)) => FileKind::Pages(PagesOf::Space(space_of(p), crate::proc::cred::capable(crate::proc::cred::CAP_SYS_ADMIN))),
        Some(vfs::ProcFile::PageFlags) => FileKind::Pages(PagesOf::Flags),
        Some(vfs::ProcFile::PageCount) => FileKind::Pages(PagesOf::Count),
        Some(p) => FileKind::Snapshot(super::procfs::generate(p, space)),
        None => FileKind::Node(node),
    };
    use crate::proc::cred::{MapFile, MapKind};
    let map = match proc_kind {
        Some(vfs::ProcFile::PidUidMap(p)) => MapFile::open(MapKind::Uid, p),
        Some(vfs::ProcFile::PidGidMap(p)) => MapFile::open(MapKind::Gid, p),
        Some(vfs::ProcFile::DropCaches) => MapFile::open(MapKind::DropCaches, crate::proc::current_pid()),
        Some(vfs::ProcFile::FaultTrace) => MapFile::open(MapKind::FaultTrace, crate::proc::current_pid()),
        Some(vfs::ProcFile::PidComm(p)) => MapFile::open(MapKind::Comm(p), p),
        Some(vfs::ProcFile::PidOomAdj(p)) => MapFile::open(MapKind::OomAdj(p, false), p),
        Some(vfs::ProcFile::PidOomOld(p)) => MapFile::open(MapKind::OomAdj(p, true), p),
        Some(vfs::ProcFile::LastPid) => MapFile::open(MapKind::LastPid, crate::proc::current_pid()),
        Some(vfs::ProcFile::NetConf(id)) => MapFile::open(MapKind::NetConf(id), crate::proc::current_pid()),
        Some(vfs::ProcFile::PidDump(p)) => MapFile::open(MapKind::Dump(p), p),
        Some(vfs::ProcFile::PidTimes(p)) => MapFile::open(MapKind::Times(p), p),
        Some(vfs::ProcFile::PidSetgroups(p)) => MapFile::open(MapKind::Setgroups, p),
        _ => None,
    };
    opened(1);
    count(&kind, flags, true);
    let mnt_event = (proc_kind.is_some() && (path.ends_with("/mounts") || path.ends_with("/mountinfo"))).then(super::vfs::mount_event);
    Arc::new(Mutex::new(OpenFile { kind, offset: 0, listed: None, flags, spot: Arc::new(Place { path, mnt: None, from: None }), plain: false, at: None, dir: None, claimed: (0, 0), denied: 0, quiet: false, busy: false, told_open: false, owner: None, told: None, map: map.map(alloc::boxed::Box::new), rd_seq: 0, wr_seq: 0, mnt_event, of_space: proc_kind.and_then(|p| p.private()).map(space_of).unwrap_or_default(), proc_src: proc_kind.filter(|p| !matches!(p, vfs::ProcFile::PidMem(_))).map(|p| (p, space)), fifo: None }))
}

/// The same for what is just a file or directory, opened at `spot`:
/// nothing is locked here (swift::path).
pub fn plain_open(node: Arc<Node>, spot: Arc<Place>, flags: u32, at: Option<Arc<super::mount::Pos>>) -> FileRef {
    let plain = at.is_none();
    let kind = FileKind::Node(node);
    opened(1);
    count(&kind, flags, true);
    Arc::new(Mutex::new(OpenFile { kind, offset: 0, listed: None, flags, spot, plain, at, dir: None, claimed: (0, 0), denied: 0, quiet: false, busy: false, told_open: true,
        owner: None, told: None, map: None, rd_seq: 0, wr_seq: 0, mnt_event: None, fifo: None, proc_src: None, of_space: alloc::sync::Weak::new() }))
}

pub fn is_tty(f: &FileRef) -> bool {
    if let FileKind::Node(n) = &f.lock().kind {
        return matches!(n.inner.lock().kind, Kind::Dev(d) if d.is_tty());
    }
    false
}

pub fn node_of(f: &FileRef) -> Option<Arc<Node>> {
    if let FileKind::Node(n) = &f.lock().kind { Some(n.clone()) } else { None }
}

/// What an open file is and the mount it is on, without the way there.
pub fn loc(f: &FileRef) -> Option<Loc> {
    let g = f.lock();
    let FileKind::Node(n) = &g.kind else { return None };
    Some(Loc { node: n.clone(), mnt: g.mount().cloned().unwrap_or_else(|| mount::global_root().mnt) })
}

/// Text for /proc/<pid>/fd/N symlinks.
pub fn describe(f: &FileRef) -> String {
    let g = f.lock();
    match &g.kind {
        FileKind::Node(n) => if g.path.is_empty() { alloc::format!("anon_inode:[{}]", n.ino) } else { g.path.clone() },
        FileKind::Snapshot(_) | FileKind::Mem(_) | FileKind::Pages(_) => g.path.clone(),
        FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => if g.fifo.is_some() { g.path.clone() } else { pipe_name(p) },
        FileKind::Socket(s) => alloc::format!("socket:[{}]", Arc::as_ptr(s) as usize & 0xffffff),
        FileKind::EventFd(_) => String::from("anon_inode:[eventfd]"),
        FileKind::TimerFd(_) => String::from("anon_inode:[timerfd]"),
        FileKind::SignalFd(_) => String::from("anon_inode:[signalfd]"),
        FileKind::Inotify(_) => String::from("anon_inode:inotify"),
        FileKind::Epoll(_) => String::from("anon_inode:[eventpoll]"),
        FileKind::Dev(d) => d.label(),
    }
}

pub fn console() -> FileRef {
    let n = vfs::lookup("/dev/console", true).expect("no /dev/console");
    open_node(n, String::from("/dev/console"), O_RDWR)
}
