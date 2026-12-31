//! Open files that are a driver's object and have no name: a GPU buffer
//! shared between programs (dma-buf), a fence that becomes readable when the
//! GPU is done (sync_file). The driver creates the object and installs a
//! descriptor for it; from then on it is an open file like any other: it can
//! be duplicated, polled, mapped, closed, and passed over a Unix socket.
use crate::mm::paging::Backing;
use alloc::string::String;
use alloc::sync::Arc;

/// Results are a count or a negative errno, as everywhere in the system-call
/// layer. `EAGAIN` (-11) from `read`/`write` means "nothing now": the caller
/// waits for `poll` to report POLLIN / POLLOUT unless the file is non-blocking.
pub trait DevFile: Send + Sync {
    /// What /proc/<pid>/fd/N shows, e.g. `anon_inode:dmabuf`.
    fn label(&self) -> String;
    fn read(&self, _buf: &mut [u8]) -> i64 { -22 }
    fn write(&self, _data: &[u8]) -> i64 { -22 }
    /// POLL* bits that are true now.
    fn poll(&self) -> u16 { 0 }
    /// May it be in a set of epoll? (Not what has nothing to wait for.)
    fn waits(&self) -> bool { true }
    /// A number that changes when something new can be read (edge-triggered
    /// epoll); files whose readiness never goes back may leave it at 0.
    fn edge(&self) -> u64 { self.poll() as u64 }
    /// The object whose changes are announced (proc::stamp); None: it has to
    /// be asked at every tick.
    fn stamp(&self) -> Option<u64> { None }
    /// When something becomes ready by itself, if nothing is announced before
    /// (uptime in ns; 0: never).
    fn until(&self) -> u64 { 0 }
    fn ioctl(&self, _req: u64, _arg: u64) -> i64 { -25 }
    /// The mapping of [off, off + len); `shared` is MAP_SHARED.
    fn mmap(&self, _off: u64, _len: u64, _prot: u32, _shared: bool) -> Result<Backing, i64> { Err(-19) }
    /// The device node this file was opened by, for a file that stands for
    /// one (a graphics card): fstat shows the node.
    fn node(&self) -> Option<Arc<super::vfs::Node>> { None }
    /// The `struct file` of OpenBSD's code behind this file, or 0.
    fn bsd_file(&self) -> usize { 0 }
    /// NVIDIA's driver: the minor number and the driver's own file.
    fn nv_file(&self) -> Option<(u8, usize)> { None }
    /// A process (pidfd_open).
    fn pidfd(&self) -> Option<&crate::syscall::pidfd::PidFile> { None }
    /// A namespace (/proc/PID/ns).
    fn ns(&self) -> Option<&crate::proc::ns::NsFile> { None }
    /// A message queue (mq_open).
    fn mqueue(&self) -> Option<&crate::syscall::mq::MqFile> { None }
    /// A program or a map (bpf).
    fn bpf_prog(&self) -> Option<Arc<crate::bpf::Prog>> { None }
    fn bpf_map(&self) -> Option<Arc<crate::bpf::Map>> { None }
    /// The object itself, for the system calls that made it.
    fn any(&self) -> Option<&dyn core::any::Any> { None }
    /// Size in bytes if the object has one (lseek SEEK_END, fstat).
    fn size(&self) -> Option<u64> { None }
}

/// An open file for `obj`, not yet in any descriptor table.
pub fn open(obj: Arc<dyn DevFile>, flags: u32) -> super::file::FileRef {
    let label = obj.label();
    super::file::new_file(super::file::FileKind::Dev(obj), flags, &label)
}

/// Install `obj` as a new descriptor of the current process. `flags`:
/// O_RDWR and friends, O_CLOEXEC, O_NONBLOCK.
pub fn install(obj: Arc<dyn DevFile>, flags: u32) -> i64 {
    let f = open(obj, flags & !super::file::O_CLOEXEC);
    crate::syscall::alloc_fd(f, flags & super::file::O_CLOEXEC != 0)
}

/// The driver object behind descriptor `fd` of the current process, if it is
/// one of these files.
pub fn get(fd: u64) -> Option<Arc<dyn DevFile>> {
    let f = crate::syscall::get_fd(fd).ok()?;
    let g = f.lock();
    match &g.kind { super::file::FileKind::Dev(d) => Some(d.clone()), _ => None }
}
