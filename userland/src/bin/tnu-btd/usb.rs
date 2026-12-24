//! The controller's USB transport (Bluetooth Core, Vol 4 Part B) through
//! usbfs: commands are control transfers, events come on the interrupt
//! endpoint, data on the two bulk ones.
use tnu::prelude::*;
use tnu::{fs, sys};

#[repr(C)]
struct Urb { ty: u8, ep: u8, _p: u16, status: i32, flags: u32, _p2: u32, buf: u64, len: i32, actual: i32, start: i32, packets: i32, errors: i32, signr: u32, ctx: u64 }
const SUBMIT: u64 = 0x8038550A; const REAP: u64 = 0x4008550D; const CLAIM: u64 = 0x8004550F; const CONTROL: u64 = 0xC0185500; const DETACH: u64 = 0xC0105512;

struct Xfer { urb: Box<Urb>, data: Vec<u8> }
#[derive(Clone, PartialEq, Debug)]
pub enum Pkt { Event(Vec<u8>), Acl(Vec<u8>) }

pub struct Usb {
    pub fd: i32, pub path: String, pub vid: u16, pub pid: u16,
    ev: (u8, usize), tx: u8,
    xfers: Vec<Xfer>, evbuf: Vec<u8>, aclbuf: Vec<u8>,
    /// Intel's boot loader sends events on the bulk endpoint and takes the firmware there
    pub boot: bool,
    pub gone: bool,
}

/// The endpoints of the HCI interface (class E0/01/01): events, data in, data out.
fn endpoints(d: &[u8]) -> Option<(u8, (u8, usize), u8, u8)> {
    let (mut i, mut hci, mut num) = (18, d.len() >= 7 && d[4..7] == [0xE0, 1, 1], 0);
    let whole = hci;
    let (mut ev, mut rx, mut tx) = (None, None, None);
    while i + 2 <= d.len() && d[i] >= 2 && i + d[i] as usize <= d.len() {
        let x = &d[i..i + d[i] as usize];
        if x[1] == 4 && x.len() >= 9 {
            if ev.is_some() && rx.is_some() && tx.is_some() { break; }
            hci = x[5..8] == [0xE0, 1, 1] || (whole && x[2] == 0);
            if hci { num = x[2]; }
        }
        if x[1] == 5 && x.len() >= 7 && hci {
            match (x[3] & 3, x[2] & 0x80 != 0) { (3, true) => ev = Some((x[2], (x[4] as usize | (x[5] as usize) << 8) & 0x7FF)), (2, true) => rx = Some(x[2]), (2, false) => tx = Some(x[2]), _ => {} }
        }
        i += x.len();
    }
    Some((num, ev?, rx?, tx?))
}

/// The first Bluetooth controller on the bus.
pub fn find() -> Option<String> {
    for bus in fs::read_dir("/dev/bus/usb").ok()? {
        for dev in fs::read_dir(&format!("/dev/bus/usb/{}", bus.name)).unwrap_or_default() {
            let p = format!("/dev/bus/usb/{}/{}", bus.name, dev.name);
            if fs::read(&p).is_ok_and(|d| d.len() > 18 && endpoints(&d).is_some()) { return Some(p); }
        }
    }
    None
}

impl Usb {
    pub fn open(path: &str) -> Result<Usb, String> {
        let d = fs::read(path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
        let (iface, ev, rx, tx) = endpoints(&d).ok_or("not a Bluetooth controller")?;
        let fd = sys::open(path, sys::O_RDWR | 0o2000000 | 0o4000, 0) as i32;
        if fd < 0 { return Err(format!("{}: {}", path, sys::strerror(fd as i64))); }
        let det = [iface as u32, 0x5516, 0, 0];
        sys::ioctl(fd, DETACH, det.as_ptr() as u64);
        let n = iface as u32;
        let r = sys::ioctl(fd, CLAIM, &n as *const u32 as u64);
        if r < 0 { sys::close(fd); return Err(format!("{}: {}", path, sys::strerror(r))); }
        let mut u = Usb { fd, path: path.to_string(), vid: u16::from_le_bytes([d[8], d[9]]), pid: u16::from_le_bytes([d[10], d[11]]), ev, tx,
            xfers: Vec::new(), evbuf: Vec::new(), aclbuf: Vec::new(), boot: false, gone: false };
        for _ in 0..4 { u.submit(3, ev.0, vec![0; ev.1.max(16)])?; }
        for _ in 0..6 { u.submit(3, rx, vec![0; 1032])?; }
        Ok(u)
    }

    fn submit(&mut self, ty: u8, ep: u8, data: Vec<u8>) -> Result<(), String> {
        // (interrupt endpoints: type 1; the kernel takes the endpoint's own)
        let ty = if ep == self.ev.0 { 1 } else { ty };
        let mut x = Xfer { urb: Box::new(Urb { ty, ep, _p: 0, status: 0, flags: 0, _p2: 0, buf: 0, len: data.len() as i32, actual: 0, start: 0, packets: 0, errors: 0, signr: 0, ctx: 0 }), data };
        x.urb.buf = x.data.as_ptr() as u64;
        let r = sys::ioctl(self.fd, SUBMIT, &*x.urb as *const Urb as u64);
        if r < 0 { if r == -19 { self.gone = true; } return Err(format!("USB transfer: {}", sys::strerror(r))); }
        self.xfers.push(x);
        Ok(())
    }

    pub fn command(&mut self, op: u16, params: &[u8]) -> Result<(), String> {
        let mut p = vec![op as u8, (op >> 8) as u8, params.len() as u8];
        p.extend_from_slice(params);
        if self.boot && op == 0xFC09 { return self.submit(3, self.tx, p); }
        let mut c = [0u8; 24];
        c[0] = 0x20;
        c[6..8].copy_from_slice(&(p.len() as u16).to_le_bytes());
        c[8..12].copy_from_slice(&2000u32.to_le_bytes());
        c[16..24].copy_from_slice(&(p.as_ptr() as u64).to_le_bytes());
        let r = sys::ioctl(self.fd, CONTROL, c.as_mut_ptr() as u64);
        if r < 0 { if r == -19 { self.gone = true; } return Err(format!("command {:04x}: {}", op, sys::strerror(r))); }
        Ok(())
    }
    pub fn acl(&mut self, p: Vec<u8>) -> Result<(), String> { self.submit(3, self.tx, p) }

    /// What has come in since the last time. (USB cuts packets at will: they
    /// are put together again by the lengths in their headers.)
    pub fn reap(&mut self) -> Vec<Pkt> {
        let mut out = Vec::new();
        loop {
            let mut at = 0u64;
            let r = sys::ioctl(self.fd, REAP, &mut at as *mut u64 as u64);
            if r < 0 { if r == -19 { self.gone = true; } break; }
            let Some(i) = self.xfers.iter().position(|x| &*x.urb as *const Urb as u64 == at) else { continue };
            let x = self.xfers.swap_remove(i);
            if x.urb.ep & 0x80 == 0 { continue; }
            // (written by the kernel behind the compiler's back)
            let (st, n) = unsafe { (core::ptr::read_volatile(&x.urb.status), core::ptr::read_volatile(&x.urb.actual)) };
            let d = &x.data[..(n.max(0) as usize).min(x.data.len())];
            if x.urb.ep == self.ev.0 || self.boot { self.evbuf.extend_from_slice(d); } else { self.aclbuf.extend_from_slice(d); }
            while self.evbuf.len() >= 2 && self.evbuf.len() >= 2 + self.evbuf[1] as usize { let n = 2 + self.evbuf[1] as usize; out.push(Pkt::Event(self.evbuf.drain(..n).collect())); }
            while self.aclbuf.len() >= 4 {
                let n = 4 + u16::from_le_bytes([self.aclbuf[2], self.aclbuf[3]]) as usize;
                if self.aclbuf.len() < n { break; }
                out.push(Pkt::Acl(self.aclbuf.drain(..n).collect()));
            }
            if matches!(st, -19 | -108) { self.gone = true; break; }
            let (ep, len) = (x.urb.ep, x.data.len());
            if self.submit(3, ep, vec![0; len]).is_err() { break; }
        }
        out
    }
}
impl Drop for Usb { fn drop(&mut self) { sys::close(self.fd); } }
