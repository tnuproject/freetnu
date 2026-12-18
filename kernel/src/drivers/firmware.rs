//! Firmware files for drivers that run from the timer interrupt.
//!
//! Reading the root filesystem may need disk I/O, which must not happen in
//! interrupt context (the ext3 root loads files lazily). Drivers call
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
