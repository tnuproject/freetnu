//! The TCP connection table: control blocks by socket id, plus what a server
//! with thousands of connections needs next to them, so that no packet and
//! no timer tick has to walk all connections:
//!
//! * an index by address pair (demultiplexing) and listeners by port;
//! * the timer queue: every connection is queued once, at or before its
//!   earliest timer;
//! * half-open connections per listener, to bound them (SYN floods);
//! * TIME_WAIT in compact entries instead of whole control blocks;
//! * the keyed hash behind initial sequence numbers (RFC 6528) and SYN
//!   cookies.
use super::addr::IpAddr;
use super::tcp::{TcpCb, TcpState};
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};

/// Local port, remote port, local address, remote address (never mapped).
pub type Tuple = (u16, u16, IpAddr, IpAddr);

/// More closed connections than this: the oldest are forgotten early.
const TW_MAX: usize = 32768;
pub const MSL2: u64 = 30_000;

#[derive(Clone, Copy)]
pub struct TimeWait { pub snd_nxt: u32, pub rcv_nxt: u32, pub ifindex: u32, pub expires: u64 }

pub struct TcpTable {
    map: BTreeMap<usize, TcpCb>,
    conns: BTreeMap<Tuple, usize>,
    listeners: BTreeSet<(u16, usize)>,
    timers: BTreeSet<(u64, usize)>,
    half: BTreeMap<usize, BTreeSet<usize>>,
    tw: BTreeMap<Tuple, TimeWait>,
    /// TIME_WAIT entries in the order they expire (they all last as long)
    tw_q: VecDeque<(u64, Tuple)>,
    secret: [u64; 2],
    /// SYN cookies were sent: ACKs that complete one are expected until then
    pub cookies_until: u64,
    /// next time the log may mention a SYN flood
    pub flood_log: u64,
}

pub fn tuple(cb: &TcpCb) -> Tuple { (cb.local.port, cb.remote.port, cb.local.ip.unmap(), cb.remote.ip.unmap()) }

impl core::ops::Index<&usize> for TcpTable { type Output = TcpCb; fn index(&self, id: &usize) -> &TcpCb { &self.map[id] } }

impl TcpTable {
    pub fn new() -> TcpTable {
        let mut b = [0u8; 16];
        crate::fs::file::random_bytes(&mut b);
        let w = |i: usize| u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]]);
        TcpTable { map: BTreeMap::new(), conns: BTreeMap::new(), listeners: BTreeSet::new(), timers: BTreeSet::new(), half: BTreeMap::new(),
            tw: BTreeMap::new(), tw_q: VecDeque::new(), secret: [w(0), w(8)], cookies_until: 0, flood_log: 0 }
    }

    pub fn get(&self, id: &usize) -> Option<&TcpCb> { self.map.get(id) }
    /// The addresses, `listener` and the Listen state are index keys: change
    /// them only through the methods below.
    pub fn get_mut(&mut self, id: &usize) -> Option<&mut TcpCb> { self.map.get_mut(id) }
    pub fn contains_key(&self, id: &usize) -> bool { self.map.contains_key(id) }
    pub fn iter(&self) -> impl Iterator<Item = (&usize, &TcpCb)> { self.map.iter() }

    pub fn insert(&mut self, id: usize, cb: TcpCb) {
        self.remove(&id);
        if cb.state == TcpState::Listen { self.listeners.insert((cb.local.port, id)); }
        else {
            self.conns.insert(tuple(&cb), id);
            if let (Some(l), TcpState::SynReceived) = (cb.listener, cb.state) { self.half.entry(l).or_default().insert(id); }
        }
        self.map.insert(id, cb);
        self.kick(id);
    }

    pub fn remove(&mut self, id: &usize) -> Option<TcpCb> {
        let cb = self.map.remove(id)?;
        self.listeners.remove(&(cb.local.port, *id));
        let t = tuple(&cb);
        if self.conns.get(&t) == Some(id) { self.conns.remove(&t); }
        if cb.sched != 0 { self.timers.remove(&(cb.sched, *id)); }
        if let Some(l) = cb.listener { self.half_done(l, *id); }
        Some(cb)
    }

    /// Take a dead connection the application still holds out of the index:
    /// the addresses are free for a new one.
    pub fn detach(&mut self, id: usize) { if let Some(t) = self.map.get(&id).map(tuple) { if self.conns.get(&t) == Some(&id) { self.conns.remove(&t); } } }

    pub fn conn(&self, t: &Tuple) -> Option<usize> { self.conns.get(t).copied() }
    pub fn listening(&self, port: u16) -> impl Iterator<Item = usize> + '_ { self.listeners.range((port, 0)..=(port, usize::MAX)).map(|(_, id)| *id) }

    // ---------------------------------------------------- half-open

    pub fn half_open(&self, listener: usize) -> usize { self.half.get(&listener).map_or(0, |s| s.len()) }
    pub fn half_ids(&self, listener: usize) -> alloc::vec::Vec<usize> { self.half.get(&listener).map(|s| s.iter().copied().collect()).unwrap_or_default() }
    /// The handshake is over (or the connection gone).
    pub fn half_done(&mut self, listener: usize, id: usize) {
        if let Some(s) = self.half.get_mut(&listener) { s.remove(&id); if s.is_empty() { self.half.remove(&listener); } }
    }

    // ---------------------------------------------------- timers

    /// Call after a timer of `id` may have been set. Timers move later all
    /// the time (every ACK) and earlier rarely: only the latter touches the
    /// queue, the former is noticed when the old time comes.
    pub fn kick(&mut self, id: usize) {
        let Some(cb) = self.map.get_mut(&id) else { return };
        let due = cb.next_timer();
        if due == 0 || cb.sched != 0 && cb.sched <= due { return; }
        if cb.sched != 0 { self.timers.remove(&(cb.sched, id)); }
        cb.sched = due;
        self.timers.insert((due, id));
    }

    /// The next connection whose time has come (it leaves the queue: kick it
    /// again when done).
    pub fn pop_due(&mut self, now: u64) -> Option<usize> {
        let &(t, id) = self.timers.first()?;
        if t > now { return None; }
        self.timers.pop_first();
        if let Some(cb) = self.map.get_mut(&id) { cb.sched = 0; }
        Some(id)
    }

    // ---------------------------------------------------- TIME_WAIT

    pub fn tw_get(&self, t: &Tuple) -> Option<TimeWait> { self.tw.get(t).copied() }
    pub fn tw_iter(&self) -> impl Iterator<Item = (&Tuple, &TimeWait)> { self.tw.iter() }
    pub fn tw_remove(&mut self, t: &Tuple) { self.tw.remove(t); }

    pub fn tw_add(&mut self, t: Tuple, mut w: TimeWait, now: u64) {
        w.expires = now + MSL2;
        while self.tw.len() >= TW_MAX { match self.tw_q.pop_front() { Some((_, o)) => { self.tw.remove(&o); } None => break } }
        if self.tw.insert(t, w).is_none() { self.tw_q.push_back((w.expires, t)); }
    }

    /// The peer repeated its FIN: wait again for the full time.
    pub fn tw_restart(&mut self, t: &Tuple, now: u64) { if let Some(w) = self.tw.get_mut(t) { w.expires = now + MSL2; } }

    pub fn tw_expire(&mut self, now: u64) {
        while let Some(&(e, t)) = self.tw_q.front() {
            if e > now { break; }
            self.tw_q.pop_front();
            match self.tw.get(&t) {
                Some(w) if w.expires > now => { let e = w.expires; self.tw_q.push_back((e, t)); } // restarted
                Some(_) => { self.tw.remove(&t); }
                None => {}
            }
        }
    }

    // ---------------------------------------------------- keyed hash

    /// SipHash-2-4 of an address pair: without the secret nobody can predict
    /// sequence numbers or forge cookies.
    pub fn hash(&self, t: &Tuple, extra: u64) -> u64 {
        let half = |ip: &IpAddr| match ip {
            IpAddr::V4(a) => (u32::from_be_bytes(*a) as u64, 4),
            IpAddr::V6(a) => { let v = u128::from_be_bytes(*a); ((v >> 64) as u64, v as u64) }
        };
        let ((a, b), (c, d)) = (half(&t.2), half(&t.3));
        let [k0, k1] = self.secret;
        let mut v = [k0 ^ 0x736f_6d65_7073_6575, k1 ^ 0x646f_7261_6e64_6f6d, k0 ^ 0x6c79_6765_6e65_7261, k1 ^ 0x7465_6462_7974_6573];
        fn round(v: &mut [u64; 4]) {
            v[0] = v[0].wrapping_add(v[1]); v[1] = v[1].rotate_left(13) ^ v[0]; v[0] = v[0].rotate_left(32);
            v[2] = v[2].wrapping_add(v[3]); v[3] = v[3].rotate_left(16) ^ v[2];
            v[0] = v[0].wrapping_add(v[3]); v[3] = v[3].rotate_left(21) ^ v[0];
            v[2] = v[2].wrapping_add(v[1]); v[1] = v[1].rotate_left(17) ^ v[2]; v[2] = v[2].rotate_left(32);
        }
        for w in [(t.0 as u64) << 16 | t.1 as u64, a, b, c, d, extra, 48 << 56] { v[3] ^= w; round(&mut v); round(&mut v); v[0] ^= w; }
        v[2] ^= 0xff;
        for _ in 0..4 { round(&mut v); }
        v[0] ^ v[1] ^ v[2] ^ v[3]
    }

    /// Initial sequence number (RFC 6528): a clock, so that a new connection
    /// between the same ports starts after the old one, plus the hash.
    pub fn isn(&self, t: &Tuple, now: u64) -> u32 { (self.hash(t, u64::MAX) as u32).wrapping_add((now as u32).wrapping_mul(250)) }

    /// SYN cookie: 5 bits of time (64 s units), 3 bits of MSS, 24 of hash.
    pub fn cookie(&self, t: &Tuple, peer_isn: u32, mss: u32, now: u64) -> u32 {
        let m = COOKIE_MSS.iter().rposition(|&x| x <= mss).unwrap_or(0) as u32;
        self.cookie_at(t, peer_isn, m, now >> 16)
    }

    fn cookie_at(&self, t: &Tuple, peer_isn: u32, m: u32, tick: u64) -> u32 {
        let top = (tick as u32 & 31) << 3 | m;
        top << 24 | self.hash(t, (peer_isn as u64) << 32 | (tick as u32 as u64) << 3 | m as u64) as u32 & 0xff_ffff
    }

    /// The MSS in a cookie this host sent within the last two minutes.
    pub fn cookie_ok(&self, t: &Tuple, peer_isn: u32, c: u32, now: u64) -> Option<u32> {
        if now >= self.cookies_until { return None; }
        let tick = now >> 16;
        [tick, tick.wrapping_sub(1)].into_iter().find(|k| self.cookie_at(t, peer_isn, c >> 24 & 7, *k) == c).map(|_| COOKIE_MSS[(c >> 24 & 7) as usize])
    }
}

const COOKIE_MSS: [u32; 8] = [216, 536, 1024, 1220, 1300, 1380, 1440, 1460];
