//! /dev/uhid: input devices whose reports a program brings, as on Linux
//! (include/uapi/linux/uhid.h). tnu-btd uses it for Bluetooth keyboards and
//! mice. Every open file is one device; it lasts until it is destroyed or
//! closed. Its keys and movements join those of the other devices
//! (input.rs), so nothing new appears in /dev/input.
use super::hid::Hid;
use super::touchpad;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

const DESTROY: u32 = 1; const START: u32 = 2; const STOP: u32 = 3; const OPEN: u32 = 4;
const CREATE2: u32 = 11; const INPUT2: u32 = 12;
/// struct uhid_event: the type, then a union as large as CREATE2's part
const EVENT: usize = 4 + 128 + 64 + 64 + 2 + 2 + 4 * 4 + 4096;

struct Uhid { h: Mutex<Option<Hid>>, q: Mutex<VecDeque<Vec<u8>>> }
static ALL: Mutex<Vec<Arc<Uhid>>> = Mutex::new(Vec::new());

pub fn open(flags: u32) -> i64 { crate::fs::devfile::install(Arc::new(File(Arc::new(Uhid { h: Mutex::new(None), q: Mutex::new(VecDeque::new()) }))), flags) }

/// From the timer: keys held down.
pub fn poll() {
    let Some(all) = ALL.try_lock() else { return };
    for u in all.iter() { if let Some(mut h) = u.h.try_lock() { if let Some(h) = h.as_mut() { h.repeat(); } } }
}

struct File(Arc<Uhid>);
impl File {
    fn tell(&self, ty: u32, rest: &[u8]) {
        let mut e = Vec::from(ty.to_le_bytes());
        e.extend_from_slice(rest);
        self.0.q.lock().push_back(e);
        crate::proc::event();
    }
    fn destroy(&self) -> bool {
        ALL.lock().retain(|u| !Arc::ptr_eq(u, &self.0));
        match self.0.h.lock().take() { Some(mut h) => { h.release(); true } None => false }
    }
}
impl Drop for File { fn drop(&mut self) { self.destroy(); } }

impl crate::fs::devfile::DevFile for File {
    fn label(&self) -> String { String::from("/dev/uhid") }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let Some(e) = self.0.q.lock().pop_front() else { return -11 };
        let n = e.len().min(buf.len());
        buf[..n].copy_from_slice(&e[..n]);
        let z = EVENT.min(buf.len());
        if z > n { buf[n..z].fill(0); }
        n.max(z) as i64
    }
    fn write(&self, d: &[u8]) -> i64 {
        if d.len() < 4 { return -22; }
        let r16 = |o: usize| d.get(o..o + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        match u32::from_le_bytes(d[..4].try_into().unwrap()) {
            CREATE2 => {
                let size = r16(260);
                let Some(rd) = d.get(280..280 + size).filter(|r| !r.is_empty() && size <= 4096) else { return -22 };
                if self.0.h.lock().is_some() { return -114; }
                let h = Hid::new(touchpad::parse_descriptor(rd));
                if h.absolute() && crate::fs::vfs::lookup("/dev/input/event4", true).is_err() { super::input::register(super::input::TABLET); }
                let name = &d[4..132];
                crate::klog!("uhid: {}", String::from_utf8_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(128)]));
                *self.0.h.lock() = Some(h);
                ALL.lock().push(self.0.clone());
                self.tell(START, &0u64.to_le_bytes());
                self.tell(OPEN, &[]);
            }
            INPUT2 => {
                let Some(r) = d.get(6..6 + r16(4)) else { return -22 };
                match self.0.h.lock().as_mut() { Some(h) => h.report(r), None => return -22 }
                crate::proc::event();
            }
            DESTROY => { if !self.destroy() { return -22; } self.tell(STOP, &[]); }
            9..=14 => {}
            _ => return -95,
        }
        d.len() as i64
    }
    fn poll(&self) -> u16 { 4 | if self.0.q.lock().is_empty() { 0 } else { 1 } }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::ALL) }
}
