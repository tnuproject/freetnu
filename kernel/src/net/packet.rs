//! AF_PACKET: what tcpdump and its like ask for beside the packets themselves:
//! rings of frames shared with the program (PACKET_RX_RING in its three
//! versions, PACKET_TX_RING), counts, promiscuous interfaces.
use super::iface::IfKind;
use super::socket::SOCK_RAW;
use super::NetState;
use crate::mm::phys_to_virt;
use crate::mm::shm::ShmObj;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{fence, Ordering};

const EBUSY: i64 = -16; const ENODEV: i64 = -19; const EINVAL: i64 = -22; const ENOMEM: i64 = -12; const ENOPROTOOPT: i64 = -92; const EADDRNOTAVAIL: i64 = -99;
/// sll_pkttype
pub const HOST: u8 = 0; pub const BROADCAST: u8 = 1; pub const MULTICAST: u8 = 2; pub const OTHER: u8 = 3; pub const OUTGOING: u8 = 4;
/// tp_status: the program's turn; some were lost; the block was closed by the clock
const USER: u32 = 1; const LOSING: u32 = 4; const TIMEOUT: u32 = 32;
const DESC: u32 = 48;
/// Size of the header of a frame in each version.
const HEAD: [u32; 3] = [32, 32, 48];
fn up(n: u32, to: u32) -> u32 { n.saturating_add(to - 1) & !(to - 1) }

#[derive(Default)]
pub struct Opts {
    ver: usize,
    reserve: u32,
    rx: Option<Ring>,
    tx: Option<Ring>,
    pub auxdata: bool,
    ignore_out: bool,
    /// PACKET_VNET_HDR: ten bytes of a virtio network header come first
    pub vnet: bool,
    seen: u32,
    lost: u32,
    promisc: Vec<u32>,
}

pub struct Ring {
    obj: Arc<ShmObj>, pages: Vec<u64>,
    block: u32, blocks: u32, frame: u32, frames: u32,
    /// the frame, or in version 3 the block, that is next
    head: u32,
    // version 3: room of the program at the start of a block, how long one may
    // stay open (ms), where the next packet goes, how many there are, the last
    // one, the number of the block, since when it is open, times of the first
    own: u32, limit: u64, at: u32, count: u32, last: u32, seq: u64, since: u64, first: [u32; 2], end: [u32; 2],
}

impl Ring {
    fn put(&self, mut at: usize, mut b: &[u8]) {
        while !b.is_empty() {
            let (p, k) = (at / 4096, at % 4096);
            let n = b.len().min(4096 - k);
            unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), phys_to_virt(self.pages[p]).add(k), n); }
            at += n;
            b = &b[n..];
        }
    }
    fn get(&self, mut at: usize, b: &mut [u8]) {
        let mut done = 0;
        while done < b.len() {
            let (p, k) = (at / 4096, at % 4096);
            let n = (b.len() - done).min(4096 - k);
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(self.pages[p]).add(k), b[done..].as_mut_ptr(), n); }
            at += n;
            done += n;
        }
    }
    fn word(&self, at: usize) -> u32 { let v = unsafe { (phys_to_virt(self.pages[at / 4096]).add(at % 4096) as *const u32).read_volatile() }; fence(Ordering::Acquire); v }
    fn set(&self, at: usize, v: u32) { fence(Ordering::Release); unsafe { (phys_to_virt(self.pages[at / 4096]).add(at % 4096) as *mut u32).write_volatile(v) } }
    fn place(&self, i: u32) -> usize { let per = self.block / self.frame; (i / per) as usize * self.block as usize + (i % per * self.frame) as usize }
    pub fn size(&self) -> u64 { self.block as u64 * self.blocks as u64 }

    /// The block is the program's.
    fn close(&mut self, why: u32) {
        let base = self.head as usize * self.block as usize;
        let first = DESC + up(self.own, 8);
        for (i, v) in [2, DESC].into_iter().enumerate() { self.set(base + i * 4, v); }
        for (i, v) in [self.count, first, self.at].into_iter().enumerate() { self.set(base + 12 + i * 4, v); }
        self.put(base + 24, &self.seq.to_le_bytes());
        for (i, v) in [self.first[0], self.first[1], self.end[0], self.end[1]].into_iter().enumerate() { self.set(base + 32 + i * 4, v); }
        self.set(base + 8, USER | why);
        self.seq += 1;
        self.head = (self.head + 1) % self.blocks;
        (self.count, self.at) = (0, 0);
        crate::proc::tell(crate::proc::thing::NET);
    }

    /// A packet: `mac` bytes of link header come first in `data`; `whole` is
    /// how long it was. False: there was no room.
    fn take(&mut self, ver: usize, reserve: u32, vnet: bool, raw: bool, mac: u32, data: &[u8], whole: u32, sll: &[u8; 20], lost: bool) -> bool {
        let ns = crate::time::now_ns();
        let t = [(ns / 1_000_000_000) as u32, (ns % 1_000_000_000) as u32];
        let head = up(HEAD[ver], 16) + 20;
        let net = if raw { up(head + mac.max(16), 16) } else { up(head, 16) + 16 }.saturating_add(reserve);
        let net = if vnet { net.saturating_add(10) } else { net };
        // (the header has 16 bits for it)
        if net > 0xffff { return false; }
        let at = if raw { net - mac } else { net };
        if ver < 2 {
            let base = self.place(self.head);
            if self.word(base) != 0 { return false; }
            let n = (data.len() as u32).min(self.frame.saturating_sub(at));
            self.put(base + at as usize, &data[..n as usize]);
            self.put(base + up(HEAD[ver], 16) as usize, sll);
            let k = if ver == 0 { base + 8 } else { base + 4 };
            for (i, v) in [whole, n, at & 0xffff | net << 16, t[0], if ver == 0 { t[1] / 1000 } else { t[1] }].into_iter().enumerate() { self.set(k + i * 4, v); }
            if ver == 0 { self.set(base + 4, 0); } else { self.put(base + 24, &[0; 8]); }
            self.set(base, USER | if lost { LOSING } else { 0 });
            self.head = (self.head + 1) % self.frames;
            crate::proc::tell(crate::proc::thing::NET);
            return true;
        }
        let first = DESC + up(self.own, 8);
        let n = (data.len() as u32).min((self.block - first).saturating_sub(at));
        let need = up(at + n, 8);
        if self.at != 0 && self.at + need > self.block { self.close(0); }
        let base = self.head as usize * self.block as usize;
        if self.at == 0 {
            if self.word(base + 8) & USER != 0 { return false; }
            (self.at, self.count, self.since, self.first) = (first, 0, super::now_ms(), t);
        } else { self.set(base + self.last as usize, self.at - self.last); }
        let p = base + self.at as usize;
        for (i, v) in [0, t[0], t[1], n, whole, USER | if lost { LOSING } else { 0 }, at & 0xffff | net << 16].into_iter().enumerate() { self.set(p + i * 4, v); }
        self.put(p + 28, &[0; 20]);
        self.put(p + 48, sll);
        self.put(p + at as usize, &data[..n as usize]);
        (self.last, self.count, self.end) = (self.at, self.count + 1, t);
        self.at += need;
        true
    }

    fn full(&self, ver: usize) -> bool {
        if ver < 2 { return self.word(self.place((self.head + self.frames - 1) % self.frames)) != 0; }
        self.word(((self.head + self.blocks - 1) % self.blocks) as usize * self.block as usize + 8) & USER != 0
    }
}

impl Opts {
    pub fn has_ring(&self) -> bool { self.rx.is_some() }
    pub fn ready(&self) -> bool { self.rx.as_ref().is_some_and(|r| r.full(self.ver)) }
    pub fn counts(&mut self, took: bool) { self.seen = self.seen.wrapping_add(1); if !took { self.lost = self.lost.wrapping_add(1); } }
    pub fn wants(&self, kind: u8) -> bool { kind != OUTGOING || !self.ignore_out }
    pub fn take(&mut self, raw: bool, mac: u32, data: &[u8], whole: u32, sll: &[u8; 20]) {
        let Opts { rx: Some(r), ver, reserve, vnet, lost, .. } = self else { return };
        let took = r.take(*ver, *reserve, *vnet, raw, mac, data, whole, sll, *lost != 0);
        self.counts(took);
    }
    /// The object behind a mapping of that size.
    pub fn mapped(&self, len: u64) -> Option<Arc<ShmObj>> { match (&self.rx, &self.tx) { (Some(r), None) | (None, Some(r)) if r.size() == len => Some(r.obj.clone()), _ => None } }
}

/// The address of a packet: struct sockaddr_ll.
pub fn sll(n: &NetState, idx: u32, proto: u16, kind: u8, mac: &[u8; 6]) -> [u8; 20] {
    let mut b = [0u8; 20];
    b[0] = 17;
    b[2..4].copy_from_slice(&proto.to_be_bytes());
    b[4..8].copy_from_slice(&idx.to_le_bytes());
    let hw: u16 = match n.ifp(idx).map(|i| i.kind) { Some(IfKind::Loopback) => 772, Some(IfKind::Tun) => 0xfffe, _ => 1 };
    b[8..10].copy_from_slice(&hw.to_le_bytes());
    b[10] = kind;
    b[11] = if hw == 0xfffe { 0 } else { 6 };
    b[12..18].copy_from_slice(mac);
    b
}
/// Whom a frame that came in is for.
pub fn kind_of(n: &NetState, idx: u32, to: &[u8]) -> u8 {
    let Some(i) = n.ifp(idx) else { return HOST };
    if i.kind != IfKind::Ether && i.kind != IfKind::Wlan || to == i.mac { HOST } else if to == [0xff; 6] { BROADCAST } else if to[0] & 1 != 0 { MULTICAST } else { OTHER }
}

fn new_ring(o: &Opts, v: &[u8], tx: bool) -> Result<Option<Ring>, i64> {
    let w = |i: usize| v.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(block), Some(blocks), Some(frame), Some(frames)) = (w(0), w(1), w(2), w(3)) else { return Err(EINVAL) };
    let v3 = o.ver == 2;
    if v3 && v.len() < 28 { return Err(EINVAL); }
    if blocks == 0 { return if frames != 0 { Err(EINVAL) } else { Ok(None) }; }
    let own = if v3 { w(5).unwrap_or(0) } else { 0 };
    let least = (up(HEAD[o.ver], 16) + 20).saturating_add(o.reserve);
    if block == 0 || block > i32::MAX as u32 || block % 4096 != 0 || frame < least || frame % 16 != 0 { return Err(EINVAL); }
    if v3 && (block as u64) < DESC as u64 + own as u64 + 8 + least as u64 { return Err(EINVAL); }
    let per = block / frame;
    if per == 0 || per.checked_mul(blocks) != Some(frames) { return Err(EINVAL); }
    // (the kernel writes into it without waiting: all of it is there)
    let size = block as u64 * blocks as u64;
    if size / 4096 > crate::mm::pmm::available() as u64 / 2 { return Err(ENOMEM); }
    let obj = Arc::new(ShmObj::new(size));
    let mut pages = Vec::new();
    if pages.try_reserve_exact((size / 4096) as usize).is_err() { return Err(ENOMEM); }
    for i in 0..(size / 4096) as usize { pages.push(obj.frame(i).ok_or(ENOMEM)?); }
    let limit = match w(4) { Some(0) | None => 8, Some(t) => t as u64 };
    let _ = tx;
    Ok(Some(Ring { obj, pages, block, blocks, frame, frames, head: 0, own, limit, at: 0, count: 0, last: 0, seq: 1, since: 0, first: [0; 2], end: [0; 2] }))
}

/// Interfaces listen to everything while somebody asks for that.
fn listen(n: &mut NetState, idx: u32) {
    let on = n.raws.iter().any(|id| n.sockets.get(id).is_some_and(|s| s.pkt.promisc.contains(&idx)));
    if let Some(i) = n.ifp_mut(idx) { let on = on || i.flags & 0x100 != 0 || i.master != 0; i.driver.set_promisc(on); }
}
pub fn closing(n: &mut NetState, id: usize) {
    let Some(so) = n.sockets.get_mut(&id) else { return };
    let mut l = core::mem::take(&mut so.pkt.promisc);
    l.sort_unstable();
    l.dedup();
    for i in l { listen(n, i); }
}

pub fn setsockopt(n: &mut NetState, id: usize, opt: i32, v: &[u8]) -> i64 {
    let iv = v.get(..4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    match opt {
        1 | 2 => { // PACKET_ADD_MEMBERSHIP, DROP: index, type, length, address
            if v.len() < 16 { return EINVAL; }
            let (idx, kind) = (iv.unwrap_or(0) as u32, u16::from_le_bytes([v[4], v[5]]));
            if n.ifp(idx).is_none() { return ENODEV; }
            if kind > 3 { return EINVAL; }
            if kind != 1 { return 0; }
            let Some(so) = n.sockets.get_mut(&id) else { return -9 };
            if opt == 1 { so.pkt.promisc.push(idx); } else { let Some(k) = so.pkt.promisc.iter().position(|i| *i == idx) else { return EADDRNOTAVAIL }; so.pkt.promisc.swap_remove(k); }
            listen(n, idx);
            0
        }
        _ => {
            let Some(so) = n.sockets.get_mut(&id) else { return -9 };
            let o = &mut *so.pkt;
            if let 5 | 13 = opt {
                let old = if opt == 5 { &o.rx } else { &o.tx };
                if old.as_ref().is_some_and(|r| Arc::strong_count(&r.obj) > 1) { return EBUSY; }
                let new = match new_ring(o, v, opt == 13) { Ok(r) => r, Err(e) => return e };
                if new.is_some() && old.is_some() { return EBUSY; }
                if opt == 5 { o.rx = new; so.rq.clear(); so.rq_bytes = 0; } else { o.tx = new; }
                return 0;
            }
            let Some(iv) = iv else { return EINVAL };
            let ring = o.rx.is_some() || o.tx.is_some();
            match opt {
                8 => o.auxdata = iv != 0,
                10 => { if !(0..=2).contains(&iv) { return EINVAL; } if ring { return EBUSY; } o.ver = iv as usize; }
                12 => { if iv < 0 { return EINVAL; } if ring { return EBUSY; } o.reserve = iv as u32; }
                15 => { if so.stype != SOCK_RAW { return EINVAL; } if ring { return EBUSY; } o.vnet = iv != 0; }
                23 => o.ignore_out = iv != 0,
                // COPY_THRESH, ORIGDEV, LOSS, TIMESTAMP (always that of the system), QDISC_BYPASS
                7 | 9 | 14 | 17 | 20 => {}
                _ => return ENOPROTOOPT,
            }
            0
        }
    }
}

pub fn getsockopt(n: &mut NetState, id: usize, opt: i32, asked: Option<i32>) -> Result<Vec<u8>, i64> {
    let o = &mut *n.sockets.get_mut(&id).ok_or(-9i64)?.pkt;
    let i = |v: i32| Ok(v.to_le_bytes().to_vec());
    match opt {
        6 => {
            let (a, b) = (core::mem::take(&mut o.seen), core::mem::take(&mut o.lost));
            let mut v = [a.to_le_bytes(), b.to_le_bytes()].concat();
            if o.ver == 2 { v.extend_from_slice(&[0; 4]); }
            Ok(v)
        }
        8 => i(o.auxdata as i32),
        10 => i(o.ver as i32),
        11 => match asked { Some(v @ 0..=2) => i(HEAD[v as usize] as i32), _ => Err(EINVAL) },
        12 => i(o.reserve as i32),
        15 => i(o.vnet as i32),
        23 => i(o.ignore_out as i32),
        7 | 9 | 14 | 17 | 20 => i(0),
        _ => Err(ENOPROTOOPT),
    }
}

/// Blocks of version 3 that have been open for long enough.
pub fn tick(n: &mut NetState) {
    let now = super::now_ms();
    let NetState { raws, sockets, .. } = n;
    for id in raws.iter() {
        let Some(so) = sockets.get_mut(id) else { continue };
        let Some(r) = so.pkt.rx.as_mut() else { continue };
        if r.count > 0 && now.saturating_sub(r.since) >= r.limit { r.close(TIMEOUT); }
    }
}

/// What waits in the ring for sending: the packets.
pub fn to_send(n: &mut NetState, id: usize) -> Option<Vec<Vec<u8>>> {
    let o = &mut *n.sockets.get_mut(&id)?.pkt;
    let ver = o.ver;
    let r = o.tx.as_mut()?;
    let mut out = Vec::new();
    for _ in 0..r.frames {
        let base = r.place(r.head);
        let status = base + if ver == 2 { 20 } else { 0 };
        if r.word(status) != 1 { break; }
        let (len, at) = (r.word(base + [8, 4, 16][ver]), up(HEAD[ver], 16));
        let mut d = alloc::vec![0u8; len.min(r.frame - at) as usize];
        r.get(base + at as usize, &mut d);
        r.set(status, 0);
        r.head = (r.head + 1) % r.frames;
        out.push(d);
    }
    Some(out)
}
