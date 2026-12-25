//! /dev/rfkill: the switches of the radios, as on Linux
//! (include/uapi/linux/rfkill.h): 8-byte events {index, type, operation,
//! soft, hard}. A reader first gets one ADD for each radio, then the changes;
//! writing CHANGE or CHANGE_ALL blocks and unblocks.
//!
//! Here radios are run by programs: one that opens this file and calls
//! ioctl(REGISTER, type) has a radio of that type until it closes it, and
//! does what the events say (tnu-btd).
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

const ADD: u8 = 0; const DEL: u8 = 1; const CHANGE: u8 = 2; const CHANGE_ALL: u8 = 3;
/// Ours; the argument is the type (1 Wi-Fi, 2 Bluetooth, ...), the result the index.
const REGISTER: u64 = 0x5280;

#[derive(Clone, Copy)]
struct Radio { idx: u32, ty: u8, soft: bool }
struct Reader { id: u64, q: VecDeque<[u8; 8]> }
struct State { radios: Vec<Radio>, readers: Vec<Reader>, next: u64 }
static S: Mutex<State> = Mutex::new(State { radios: Vec::new(), readers: Vec::new(), next: 0 });

fn event(r: &Radio, op: u8) -> [u8; 8] { let i = r.idx.to_le_bytes(); [i[0], i[1], i[2], i[3], r.ty, op, r.soft as u8, 0] }
impl State {
    fn tell(&mut self, r: &Radio, op: u8) {
        for x in self.readers.iter_mut() { if x.q.len() < 256 { x.q.push_back(event(r, op)); } }
        crate::proc::event();
    }
    fn reader(&mut self, id: u64) -> Option<&mut Reader> { self.readers.iter_mut().find(|r| r.id == id) }
}

pub fn open(flags: u32) -> i64 {
    let mut s = S.lock();
    s.next += 1;
    let id = s.next;
    let q = s.radios.iter().map(|r| event(r, ADD)).collect();
    s.readers.push(Reader { id, q });
    drop(s);
    crate::fs::devfile::install(Arc::new(File { id, own: Mutex::new(None) }), flags)
}

struct File { id: u64, own: Mutex<Option<u32>> }
impl Drop for File {
    fn drop(&mut self) {
        let mut s = S.lock();
        s.readers.retain(|r| r.id != self.id);
        if let Some(i) = *self.own.lock() {
            if let Some(p) = s.radios.iter().position(|r| r.idx == i) { let r = s.radios.remove(p); s.tell(&r, DEL); }
        }
    }
}

impl crate::fs::devfile::DevFile for File {
    fn label(&self) -> String { String::from("/dev/rfkill") }
    fn read(&self, buf: &mut [u8]) -> i64 {
        if buf.is_empty() { return -22; }
        let Some(e) = S.lock().reader(self.id).and_then(|r| r.q.pop_front()) else { return -11 };
        let n = buf.len().min(8);
        buf[..n].copy_from_slice(&e[..n]);
        n as i64
    }
    fn write(&self, d: &[u8]) -> i64 {
        if d.len() < 8 { return -22; }
        let (idx, ty, op, soft) = (u32::from_le_bytes([d[0], d[1], d[2], d[3]]), d[4], d[5], d[6] != 0);
        if !matches!(op, CHANGE | CHANGE_ALL) { return -22; }
        let mut s = S.lock();
        for i in 0..s.radios.len() {
            let r = s.radios[i];
            let meant = if op == CHANGE { r.idx == idx && (ty == 0 || ty == r.ty) } else { ty == 0 || ty == r.ty };
            if meant && r.soft != soft { s.radios[i].soft = soft; let r = s.radios[i]; s.tell(&r, CHANGE); }
        }
        d.len().min(8) as i64
    }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        if req != REGISTER || !(1..=8).contains(&arg) { return -25; }
        let mut own = self.own.lock();
        if own.is_some() { return -16; }
        let mut s = S.lock();
        let idx = (0..).find(|i| !s.radios.iter().any(|r| r.idx == *i)).unwrap_or(0);
        let r = Radio { idx, ty: arg as u8, soft: false };
        s.radios.push(r);
        s.tell(&r, ADD);
        *own = Some(idx);
        idx as i64
    }
    fn poll(&self) -> u16 { 4 | if S.lock().reader(self.id).is_some_and(|r| !r.q.is_empty()) { 1 } else { 0 } }
    fn edge(&self) -> u64 { S.lock().reader(self.id).map_or(0, |r| r.q.len() as u64) }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::ALL) }
}
