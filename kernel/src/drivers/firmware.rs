//! Firmware files for drivers that run from the timer interrupt.
//!
//! Reading the root filesystem may need disk I/O, which must not happen in
//! interrupt context (the root on disk loads files lazily). Drivers call
//! `get(path)`: it returns the file if it has been read already, otherwise it
//! queues the path and returns `Pending`. The queue is served from process
//! context at the next system call (`service`), and the driver tries again.
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

pub enum Fw { Ready(Arc<Vec<u8>>), Missing, Pending }

enum Slot { Queued, Found(Arc<Vec<u8>>), Missing(u64) }

static FILES: Mutex<BTreeMap<String, Slot>> = Mutex::new(BTreeMap::new());
static LOGGED: Mutex<alloc::collections::BTreeSet<String>> = Mutex::new(alloc::collections::BTreeSet::new());
static WORK: AtomicBool = AtomicBool::new(false);

/// A missing file is looked up again after this long (the package may be
/// installed in the meantime).
const RECHECK_MS: u64 = 3000;

pub fn get(path: &str) -> Fw {
    let Some(mut m) = FILES.try_lock() else { return Fw::Pending };
    let now = crate::arch::pit::uptime_ms();
    match m.get(path) {
        Some(Slot::Found(d)) => return Fw::Ready(d.clone()),
        Some(Slot::Queued) => return Fw::Pending,
        Some(Slot::Missing(t)) if now < t + RECHECK_MS => return Fw::Missing,
        _ => {}
    }
    m.insert(String::from(path), Slot::Queued);
    WORK.store(true, Ordering::Release);
    crate::services::ask(crate::services::FIRMWARE);
    Fw::Pending
}

/// Forget a file once the driver has used it (it can be large).
pub fn release(path: &str) { if let Some(mut m) = FILES.try_lock() { m.remove(path); } }

/// Called from process context (system call entry).
pub fn service() {
    if !WORK.swap(false, Ordering::AcqRel) { return; }
    let queued: Vec<String> = FILES.lock().iter().filter(|(_, s)| matches!(s, Slot::Queued)).map(|(p, _)| p.clone()).collect();
    for p in queued {
        let r = crate::fs::vfs::read_file(&p);
        let first = !LOGGED.lock().contains(&p);
        if first {
            match &r {
                Some(d) => crate::klog!("firmware: loaded {} ({} bytes)", p, d.len()),
                None => crate::klog!("firmware: {} not found", p),
            }
            LOGGED.lock().insert(p.clone());
        }
        let slot = match r { Some(d) => Slot::Found(Arc::new(d)), None => Slot::Missing(crate::arch::pit::uptime_ms()) };
        FILES.lock().insert(p, slot);
    }
}

/// Largest file `load` accepts: the biggest images in linux-firmware for the
/// GPUs we have drivers for are NVIDIA's GSP (about 70 MiB).
pub const MAX_SIZE: usize = 128 << 20;

/// Is `name` a path below the firmware directory and nothing else? Drivers
/// build names from tables, but some take them from options: no `..`, no
/// absolute path, no empty component.
fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() < 200 && !name.starts_with('/')
        && name.split('/').all(|c| !c.is_empty() && c != "." && c != ".." && c.bytes().all(|b| b.is_ascii_graphic()))
}

/// Read the firmware file `name` (for example `i915/tgl_dmc_ver2_12.bin`)
/// now. For code that runs in process context (a driver attaching after the
/// root file system is mounted): unlike `get` it may read the disk. Errors
/// are negative errno values: -22 for a name that is not a plain relative
/// path, -2 when there is no such file, -27 when it is larger than MAX_SIZE.
pub fn load(name: &str) -> Result<Arc<Vec<u8>>, i64> {
    if !valid(name) {
        crate::klog!("firmware: refused name {:?}", name);
        return Err(-22);
    }
    // updates/ first, as on Linux: a file put there by the administrator
    // wins over the package's
    // "iwx-cc-a0-77" may also be in a directory of the driver's, iwx/
    // (Intel's for Wi-Fi: the collection of files has them in intel/iwlwifi/ now)
    let own = name.split_once('-').filter(|_| !name.contains('/')).map(|(d, _)| alloc::format!("{}{}/{}", if d == "iwlwifi" { "intel/" } else { "" }, d, name));
    // (what came with this kernel, where it serves another system, fits it best)
    let parts = crate::kmod::parts().map(|d| alloc::format!("{}/firmware", d));
    for path in ["/lib/firmware/updates"].into_iter().chain(parts.as_deref()).chain(["/lib/firmware"]).flat_map(|d| core::iter::once(name).chain(own.as_deref()).map(move |n| alloc::format!("{}/{}", d, n))) {
        // the node must be a regular file reached without leaving the directory
        let Ok(node) = crate::fs::vfs::lookup(&path, true) else { continue };
        if node.is_dir() { continue; }
        if node.size() as usize > MAX_SIZE {
            crate::klog!("firmware: {} is {} bytes, more than the {} allowed", path, node.size(), MAX_SIZE);
            return Err(-27);
        }
        if let Some(d) = crate::fs::vfs::read_file(&path) {
            if LOGGED.lock().insert(path.clone()) { crate::klog!("firmware: loaded {} ({} bytes)", path, d.len()); }
            return Ok(Arc::new(d));
        }
    }
    if LOGGED.lock().insert(String::from(name)) { crate::klog!("firmware: {} not found in /lib/firmware", name); }
    Err(-2)
}
