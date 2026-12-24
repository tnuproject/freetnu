//! virtio-rng (FreeBSD's virtio_random): the host's entropy source. A
//! virtual machine has little randomness of its own right after boot, and
//! clones of one image start out identical; this feeds the kernel's
//! generator (/dev/urandom, getrandom) at boot and every few seconds after.
//! Nothing here waits for the device beyond a moment at boot: a request is
//! queued and collected from the timer tick whenever the host answers.
use super::{addr, Device, Seg, Virtq, F_ANY_LAYOUT, VENDOR};
use crate::arch::pit;
use crate::drivers::net::Dma;
use crate::drivers::pci::{self, PciDevice};
use alloc::vec::Vec;
use spin::Mutex;

/// Bytes asked for per request.
const CHUNK: usize = 64;
/// Time between requests once the generator is seeded.
const PERIOD_MS: u64 = 10_000;
/// How long the boot waits for the first bytes.
const BOOT_WAIT_MS: u64 = 100;

struct Rng {
    dev: Device,
    vq: Virtq,
    buf: Dma,
    /// a request is with the device
    pending: bool,
    /// bytes collected but not yet taken by the generator (it was busy)
    held: usize,
    next: u64,
    total: u64,
}

static RNGS: Mutex<Vec<Rng>> = Mutex::new(Vec::new());

pub fn probe() {
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.vendor == VENDOR && matches!(d.device, 0x1005 | 0x1044)).cloned().collect();
    for d in devs {
        match attach(&d) {
            Ok(mut r) => {
                // the first bytes before the first program runs, if the host has them at hand
                r.step();
                let start = pit::uptime_us();
                while r.total == 0 && pit::uptime_us() - start < BOOT_WAIT_MS * 1000 { r.step(); core::hint::spin_loop(); }
                if r.total > 0 { crate::klog!("vtrng {}: {}; seeded the random generator with {} bytes from the host", addr(&d), r.dev.transport(), r.total); }
                else { crate::klog!("vtrng {}: {}; the host has no entropy yet (it is taken when it comes)", addr(&d), r.dev.transport()); }
                RNGS.lock().push(r);
            }
            Err(e) => crate::klog!("vtrng {}: {}", addr(&d), e),
        }
    }
}

fn attach(d: &PciDevice) -> Result<Rng, &'static str> {
    let mut dev = Device::open(d)?;
    // the device has no feature bits of its own
    dev.negotiate(F_ANY_LAYOUT, 0)?;
    let vq = match dev.queue(0, 8) { Ok(q) => q, Err(e) => { dev.fail(); return Err(e); } };
    let buf = match Dma::new(4096) { Some(b) => b, None => { dev.fail(); return Err("out of memory"); } };
    dev.driver_ok();
    Ok(Rng { dev, vq, buf, pending: false, held: 0, next: 0, total: 0 })
}

impl Rng {
    /// Collect an answered request, pass it on, queue the next when due.
    /// Never waits.
    fn step(&mut self) {
        if self.pending {
            if let Some((_, len)) = self.vq.pop() {
                self.pending = false;
                // the device may give fewer bytes than asked, even none
                self.held = (len as usize).min(CHUNK);
                self.next = pit::uptime_ms() + if self.held == 0 { 1000 } else { PERIOD_MS };
            }
        }
        if self.held > 0 && crate::fs::file::add_entropy(self.buf.slice(0, self.held)) {
            self.total += self.held as u64;
            // not kept longer than needed
            self.buf.slice_mut(0, CHUNK).fill(0);
            self.held = 0;
        }
        if !self.pending && self.held == 0 && !self.vq.broken() && pit::uptime_ms() >= self.next {
            if self.vq.add(&[Seg::inp(self.buf.phys, CHUNK)], 0).is_some() {
                self.vq.kick();
                self.pending = true;
            }
        }
    }
}

/// Timer tick (interrupt context: only ever try the locks).
pub fn tick() {
    let Some(mut g) = RNGS.try_lock() else { return };
    for r in g.iter_mut() { r.step(); }
}

/// The device has forgotten its queue (suspend to RAM).
pub fn resume() {
    for r in RNGS.lock().iter_mut() {
        let ok = r.dev.restart().and_then(|_| r.dev.negotiate(F_ANY_LAYOUT, 0)).and_then(|_| r.dev.program(&mut r.vq));
        match ok { Ok(()) => { r.dev.driver_ok(); r.pending = false; r.next = 0; } Err(e) => crate::klog!("vtrng: {}", e) }
    }
}
