//! TCP, modelled on the BSD implementation (tcp_input.c / tcp_output.c /
//! tcp_timer.c): RFC 793 state machine, RFC 6298 retransmission timer
//! (Jacobson/Karels RTT estimation with Karn's algorithm), RFC 5681/6582
//! congestion control (slow start, congestion avoidance, fast retransmit,
//! NewReno fast recovery), RFC 7323 window scaling, MSS option, delayed
//! ACKs, Nagle's algorithm, zero-window probing, keepalives and TIME_WAIT.
use super::addr::{IpAddr, SockAddr};
use super::socket::{Domain, SoState};
use super::{pseudo_checksum, NetState};
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
const ACK: u8 = 0x10;

const RTO_MIN: u64 = 200;
const RTO_MAX: u64 = 60_000;
const RTO_INIT: u64 = 1000;
const MAX_RXT: u32 = 12;
const MAX_SYN_RXT: u32 = 6;
const MSL2: u64 = 30_000;
const DELACK_MS: u64 = 40;
pub const DEFAULT_BUF: usize = 256 * 1024;
const RCV_SCALE: u8 = 3;
const KEEP_IDLE: u64 = 7_200_000;
const KEEP_INTVL: u64 = 75_000;

pub const ECONNREFUSED: i64 = -111;
pub const ECONNRESET: i64 = -104;
pub const ETIMEDOUT: i64 = -110;
pub const EPIPE: i64 = -32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TcpState { Closed, Listen, SynSent, SynReceived, Established, FinWait1, FinWait2, CloseWait, Closing, LastAck, TimeWait }

impl TcpState {
    pub fn linux_code(&self) -> u8 {
        match self {
            TcpState::Established => 1, TcpState::SynSent => 2, TcpState::SynReceived => 3, TcpState::FinWait1 => 4,
            TcpState::FinWait2 => 5, TcpState::TimeWait => 6, TcpState::Closed => 7, TcpState::CloseWait => 8,
            TcpState::LastAck => 9, TcpState::Listen => 10, TcpState::Closing => 11,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            TcpState::Closed => "CLOSED", TcpState::Listen => "LISTEN", TcpState::SynSent => "SYN_SENT", TcpState::SynReceived => "SYN_RCVD",
            TcpState::Established => "ESTABLISHED", TcpState::FinWait1 => "FIN_WAIT_1", TcpState::FinWait2 => "FIN_WAIT_2",
            TcpState::CloseWait => "CLOSE_WAIT", TcpState::Closing => "CLOSING", TcpState::LastAck => "LAST_ACK", TcpState::TimeWait => "TIME_WAIT",
        }
    }
    fn synchronized(&self) -> bool { !matches!(self, TcpState::Closed | TcpState::Listen | TcpState::SynSent | TcpState::SynReceived) }
}

#[inline] fn lt(a: u32, b: u32) -> bool { (a.wrapping_sub(b) as i32) < 0 }
#[inline] fn le(a: u32, b: u32) -> bool { (a.wrapping_sub(b) as i32) <= 0 }
#[inline] fn gt(a: u32, b: u32) -> bool { lt(b, a) }
#[inline] fn ge(a: u32, b: u32) -> bool { le(b, a) }

pub struct TcpCb {
    pub state: TcpState,
    pub local: SockAddr,
    pub remote: SockAddr,
    pub ifindex: u32,
    pub iss: u32, pub snd_una: u32, pub snd_nxt: u32, pub snd_max: u32,
    pub snd_wnd: u32, pub snd_wl1: u32, pub snd_wl2: u32, pub snd_scale: u8, pub max_sndwnd: u32,
    pub irs: u32, pub rcv_nxt: u32, pub rcv_adv: u32, pub rcv_scale: u8,
    pub mss: u32,
    pub cwnd: u32, pub ssthresh: u32, pub dupacks: u32, pub recover: u32, pub in_recovery: bool,
    pub srtt: u64, pub rttvar: u64, pub rto: u64, pub rtt_seq: u32, pub rtt_t: u64,
    pub t_rexmt: u64, pub t_persist: u64, pub t_delack: u64, pub t_2msl: u64, pub t_keep: u64,
    pub rxtshift: u32, pub keep_probes: u32,
    pub sndbuf: VecDeque<u8>,
    pub rcvbuf: VecDeque<u8>,
    pub ooo: BTreeMap<u32, Vec<u8>>,
    pub sndcap: usize, pub rcvcap: usize,
    pub fin_pending: bool, pub fin_sent: bool, pub rcv_fin: bool,
    pub nodelay: bool, pub keepalive: bool, pub acknow: bool, pub ws_ok: bool,
    pub orphan: bool,
    pub error: i64,
    pub listener: Option<usize>,
    pub last_rcv: u64,
}

impl TcpCb {
    fn new(local: SockAddr, remote: SockAddr) -> TcpCb {
        let mut r = [0u8; 4];
        crate::fs::file::random_bytes(&mut r);
        let iss = u32::from_le_bytes(r).wrapping_add((super::now_ms() * 250) as u32);
        TcpCb {
            state: TcpState::Closed, local, remote, ifindex: 0,
            iss, snd_una: iss, snd_nxt: iss, snd_max: iss, snd_wnd: 0, snd_wl1: 0, snd_wl2: 0, snd_scale: 0, max_sndwnd: 0,
            irs: 0, rcv_nxt: 0, rcv_adv: 0, rcv_scale: 0, mss: 536,
            cwnd: 0, ssthresh: 0x7fff_ffff, dupacks: 0, recover: iss, in_recovery: false,
            srtt: 0, rttvar: 0, rto: RTO_INIT, rtt_seq: 0, rtt_t: 0,
            t_rexmt: 0, t_persist: 0, t_delack: 0, t_2msl: 0, t_keep: 0, rxtshift: 0, keep_probes: 0,
            sndbuf: VecDeque::new(), rcvbuf: VecDeque::new(), ooo: BTreeMap::new(), sndcap: DEFAULT_BUF, rcvcap: DEFAULT_BUF,
            fin_pending: false, fin_sent: false, rcv_fin: false, nodelay: false, keepalive: false, acknow: false, ws_ok: false,
            orphan: false, error: 0, listener: None, last_rcv: super::now_ms(),
        }
    }

    fn rcv_wnd(&self) -> u32 {
        let ooo: usize = self.ooo.values().map(|v| v.len()).sum();
        self.rcvcap.saturating_sub(self.rcvbuf.len() + ooo) as u32
    }

    fn data_end(&self) -> u32 { self.snd_una.wrapping_add(self.sndbuf.len() as u32) }
    fn flight(&self) -> u32 { self.snd_max.wrapping_sub(self.snd_una) }
    fn our_mss(&self, n: &NetState) -> u32 {
        let mtu = n.ifs.iter().filter(|i| i.kind != super::iface::IfKind::Loopback).map(|i| i.mtu).min().unwrap_or(1500);
        let mtu = if self.remote.ip.unmap().is_loopback() { 16384 } else { mtu };
        (mtu - if self.remote.ip.unmap().is_v6() { 60 } else { 40 }) as u32
    }
}

// ------------------------------------------------------------ segment output

fn send_segment(n: &mut NetState, local: &SockAddr, remote: &SockAddr, ifindex: u32, seq: u32, ack: u32, flags: u8, win: u16, opts: &[u8], data: &[u8]) {
    let (src, dst) = (local.ip.unmap(), remote.ip.unmap());
    let hl = 20 + opts.len();
    let mut seg = Vec::with_capacity(hl + data.len());
    seg.extend_from_slice(&local.port.to_be_bytes());
    seg.extend_from_slice(&remote.port.to_be_bytes());
    seg.extend_from_slice(&seq.to_be_bytes());
    seg.extend_from_slice(&ack.to_be_bytes());
    seg.push(((hl / 4) as u8) << 4);
    seg.push(flags);
    seg.extend_from_slice(&win.to_be_bytes());
    seg.extend_from_slice(&[0, 0, 0, 0]);
    seg.extend_from_slice(opts);
    seg.extend_from_slice(data);
    let c = pseudo_checksum(&src, &dst, 6, &seg);
    seg[16..18].copy_from_slice(&c.to_be_bytes());
    n.stats.tcp_out += 1;
    let _ = match (src, dst) {
        (IpAddr::V4(s), IpAddr::V4(d)) => super::ip::output(n, Some(s), d, 6, &seg, super::ip::OutOpts { ifindex, ..Default::default() }),
        (IpAddr::V6(s), IpAddr::V6(d)) => super::ip6::output(n, Some(s), d, 6, &seg, super::ip6::OutOpts6 { hops: 0, ifindex }),
        _ => Ok(()),
    };
}

fn send_rst(n: &mut NetState, local: &SockAddr, remote: &SockAddr, seq: u32, ack: u32, with_ack: bool) {
    send_segment(n, local, remote, 0, seq, ack, RST | if with_ack { ACK } else { 0 }, 0, &[], &[]);
}

fn syn_options(mss: u32, ws: bool) -> Vec<u8> {
    let mut o = alloc::vec![2, 4];
    o.extend_from_slice(&(mss as u16).to_be_bytes());
    if ws { o.extend_from_slice(&[1, 3, 3, RCV_SCALE]); }
    o
}

/// tcp_output: send whatever the windows allow.
pub fn output(n: &mut NetState, id: usize) {
    let now = super::now_ms();
    for _ in 0..64 {
        let our_mss;
        {
            let Some(cb) = n.tcp.get(&id) else { return };
            our_mss = cb.our_mss(n);
        }
        let Some(cb) = n.tcp.get_mut(&id) else { return };
        if matches!(cb.state, TcpState::Closed | TcpState::Listen | TcpState::TimeWait) { return; }
        let rwnd = cb.rcv_wnd();
        let win_field = if cb.state == TcpState::SynSent || cb.state == TcpState::SynReceived { rwnd.min(65535) } else { (rwnd >> cb.rcv_scale).min(65535) };
        let (local, remote, ifx) = (cb.local, cb.remote, cb.ifindex);

        // handshake segments
        if cb.state == TcpState::SynSent || cb.state == TcpState::SynReceived {
            if cb.snd_nxt != cb.iss { // SYN already in flight: only ACK-less wait / retransmit handled by timer
                if cb.acknow && cb.state == TcpState::SynReceived {
                    cb.acknow = false;
                    let (iss, rn, ws) = (cb.iss, cb.rcv_nxt, cb.ws_ok);
                    send_segment(n, &local, &remote, ifx, iss, rn, SYN | ACK, win_field as u16, &syn_options(our_mss, ws), &[]);
                }
                return;
            }
            let flags = if cb.state == TcpState::SynSent { SYN } else { SYN | ACK };
            let ws = cb.state == TcpState::SynSent || cb.ws_ok;
            let (iss, rn) = (cb.iss, cb.rcv_nxt);
            cb.snd_nxt = iss.wrapping_add(1);
            cb.snd_max = cb.snd_nxt;
            if cb.t_rexmt == 0 { cb.t_rexmt = now + cb.rto; }
            cb.acknow = false;
            send_segment(n, &local, &remote, ifx, iss, if flags & ACK != 0 { rn } else { 0 }, flags, win_field as u16, &syn_options(our_mss, ws), &[]);
            return;
        }

        let off = cb.snd_nxt.wrapping_sub(cb.snd_una) as usize;
        let avail = cb.sndbuf.len().saturating_sub(off);
        let win = cb.snd_wnd.min(cb.cwnd.max(cb.mss)) as usize;
        let mut len = avail.min(win.saturating_sub(off)).min(cb.mss as usize);
        // Nagle / silly window avoidance
        if len > 0 && len < cb.mss as usize {
            let idle = cb.snd_una == cb.snd_max;
            let all = len == avail;
            let half = cb.max_sndwnd > 0 && len >= (cb.max_sndwnd / 2) as usize;
            if !((idle || cb.nodelay) && all || half) { len = 0; }
        }
        let data_end = cb.data_end();
        let fin_due = cb.fin_pending && off + len == cb.sndbuf.len()
            && cb.snd_nxt.wrapping_add(len as u32) == data_end
            && matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::FinWait1 | TcpState::Closing | TcpState::LastAck)
            && (!cb.fin_sent || lt(cb.snd_nxt.wrapping_add(len as u32), data_end.wrapping_add(1)));
        // window update worth sending?
        let adv_gain = cb.rcv_nxt.wrapping_add(rwnd).wrapping_sub(cb.rcv_adv) as i32;
        let wupdate = adv_gain >= (2 * cb.mss) as i32 || adv_gain as i64 >= (cb.rcvcap / 2) as i64;
        // zero window: arm the persist timer
        if avail > 0 && cb.snd_wnd == 0 && cb.t_rexmt == 0 && cb.t_persist == 0 { cb.t_persist = now + cb.rto.max(500); }
        if len == 0 && !fin_due && !cb.acknow && !wupdate { return; }

        let seq = cb.snd_nxt;
        let mut flags = ACK;
        let data: Vec<u8> = if len > 0 && off + len <= cb.sndbuf.len() { cb.sndbuf.range(off..off + len).copied().collect() } else { Vec::new() };
        if len > 0 && off + len == cb.sndbuf.len() { flags |= PSH; }
        if fin_due { flags |= FIN; }
        cb.snd_nxt = cb.snd_nxt.wrapping_add(len as u32 + if fin_due { 1 } else { 0 });
        if fin_due { cb.fin_sent = true; }
        if gt(cb.snd_nxt, cb.snd_max) {
            if cb.rtt_t == 0 && len > 0 { cb.rtt_t = now; cb.rtt_seq = seq; }
            cb.snd_max = cb.snd_nxt;
        }
        if (len > 0 || fin_due) && cb.t_rexmt == 0 { cb.t_rexmt = now + cb.rto; cb.t_persist = 0; }
        cb.acknow = false;
        cb.t_delack = 0;
        cb.rcv_adv = cb.rcv_nxt.wrapping_add(rwnd);
        let rn = cb.rcv_nxt;
        send_segment(n, &local, &remote, ifx, seq, rn, flags, win_field as u16, &[], &data);
        if len == 0 { return; }
    }
}

// ------------------------------------------------------------ user requests

pub fn connect(n: &mut NetState, id: usize, local: SockAddr, remote: SockAddr, ifindex: u32, nodelay: bool) {
    let mut cb = TcpCb::new(local, remote);
    cb.state = TcpState::SynSent;
    cb.ifindex = ifindex;
    cb.nodelay = nodelay;
    let m = cb.our_mss(n);
    cb.mss = m.min(536).max(536);
    n.tcp.insert(id, cb);
    n.stats.tcp_conn += 1;
    output(n, id);
}

pub fn listen(n: &mut NetState, id: usize, local: SockAddr) {
    let mut cb = TcpCb::new(local, SockAddr { ip: local.ip.unspec_like(), port: 0 });
    cb.state = TcpState::Listen;
    n.tcp.insert(id, cb);
}

/// Queue data for sending. Returns bytes accepted, or -EAGAIN when full.
pub fn send(n: &mut NetState, id: usize, data: &[u8]) -> i64 {
    let Some(cb) = n.tcp.get_mut(&id) else { return EPIPE };
    if cb.error != 0 { return cb.error; }
    if cb.fin_pending || !matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::SynSent | TcpState::SynReceived) { return EPIPE; }
    let space = cb.sndcap.saturating_sub(cb.sndbuf.len());
    if space == 0 { return -11; }
    let k = space.min(data.len());
    cb.sndbuf.extend(&data[..k]);
    output(n, id);
    k as i64
}

/// Read received data: >0 bytes, 0 = EOF, -EAGAIN when nothing yet.
pub fn recv(n: &mut NetState, id: usize, buf: &mut [u8], peek: bool) -> i64 {
    let Some(cb) = n.tcp.get_mut(&id) else { return 0 };
    if cb.rcvbuf.is_empty() {
        if cb.error != 0 { let e = cb.error; return e; }
        if cb.rcv_fin || matches!(cb.state, TcpState::Closed | TcpState::TimeWait | TcpState::CloseWait | TcpState::LastAck | TcpState::Closing) { return 0; }
        return -11;
    }
    let k = buf.len().min(cb.rcvbuf.len());
    for (i, b) in cb.rcvbuf.iter().take(k).enumerate() { buf[i] = *b; }
    if !peek {
        cb.rcvbuf.drain(..k);
        // window opened noticeably: tell the peer
        output(n, id);
    }
    k as i64
}

pub fn shutdown_write(n: &mut NetState, id: usize) {
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    match cb.state {
        TcpState::SynSent | TcpState::Listen | TcpState::Closed => { n.tcp.remove(&id); return; }
        TcpState::SynReceived | TcpState::Established => { cb.fin_pending = true; cb.state = TcpState::FinWait1; }
        TcpState::CloseWait => { cb.fin_pending = true; cb.state = TcpState::LastAck; }
        _ => return,
    }
    output(n, id);
}

/// close(): orphan the connection; it finishes in the background.
pub fn close(n: &mut NetState, id: usize) {
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    cb.orphan = true;
    if !cb.rcvbuf.is_empty() || cb.state == TcpState::SynSent {
        // unread data: abort with RST (RFC 2525)
        let (l, r, s, a, st) = (cb.local, cb.remote, cb.snd_nxt, cb.rcv_nxt, cb.state);
        n.tcp.remove(&id);
        if st != TcpState::SynSent { send_rst(n, &l, &r, s, a, true); }
        return;
    }
    if cb.state == TcpState::Listen {
        n.tcp.remove(&id);
        return;
    }
    shutdown_write(n, id);
}

pub fn abort(n: &mut NetState, id: usize) {
    if let Some(cb) = n.tcp.remove(&id) {
        if cb.state.synchronized() || cb.state == TcpState::SynReceived { send_rst(n, &cb.local, &cb.remote, cb.snd_nxt, cb.rcv_nxt, true); }
    }
}

fn drop_conn(n: &mut NetState, id: usize, err: i64) {
    if let Some(cb) = n.tcp.get_mut(&id) {
        cb.state = TcpState::Closed;
        cb.error = err;
        cb.t_rexmt = 0; cb.t_persist = 0; cb.t_delack = 0; cb.t_2msl = 0;
        let orphan = cb.orphan;
        let listener = cb.listener;
        if orphan || listener.is_some() && !n.sockets.get(&id).map(|s| s.refs > 0).unwrap_or(false) {
            n.tcp.remove(&id);
            if let Some(l) = listener {
                if let Some(ls) = n.sockets.get_mut(&l) { ls.accept_q.retain(|x| *x != id); }
                if !n.sockets.get(&id).map(|s| s.refs > 0).unwrap_or(false) { n.sockets.remove(&id); }
            }
        }
    }
    if let Some(so) = n.sockets.get_mut(&id) { if err != 0 { so.error = err; } so.state = SoState::Closed; }
}

// ------------------------------------------------------------ input

struct Seg<'a> { seq: u32, ack: u32, flags: u8, win: u16, mss: Option<u16>, ws: Option<u8>, data: &'a [u8] }

fn parse(seg: &[u8]) -> Option<(u16, u16, Seg<'_>)> {
    if seg.len() < 20 { return None; }
    let hl = ((seg[12] >> 4) as usize) * 4;
    if hl < 20 || hl > seg.len() { return None; }
    let (mut mss, mut ws) = (None, None);
    let mut i = 20;
    while i < hl {
        match seg[i] {
            0 => break,
            1 => { i += 1; }
            k => {
                if i + 1 >= hl { break; }
                let l = seg[i + 1] as usize;
                if l < 2 || i + l > hl { break; }
                if k == 2 && l == 4 { mss = Some(u16::from_be_bytes([seg[i + 2], seg[i + 3]])); }
                if k == 3 && l == 3 { ws = Some(seg[i + 2].min(14)); }
                i += l;
            }
        }
    }
    Some((u16::from_be_bytes([seg[0], seg[1]]), u16::from_be_bytes([seg[2], seg[3]]), Seg {
        seq: u32::from_be_bytes([seg[4], seg[5], seg[6], seg[7]]),
        ack: u32::from_be_bytes([seg[8], seg[9], seg[10], seg[11]]),
        flags: seg[13], win: u16::from_be_bytes([seg[14], seg[15]]), mss, ws, data: &seg[hl..],
    }))
}

fn find(n: &NetState, local: &SockAddr, remote: &SockAddr) -> Option<usize> {
    let mut listener = None;
    for (id, cb) in n.tcp.iter() {
        if cb.local.port != local.port { continue; }
        if cb.state == TcpState::Listen {
            let lip = cb.local.ip.unmap();
            let fam_ok = match n.sockets.get(id).map(|s| (s.domain, s.v6only)) {
                Some((Domain::Inet, _)) => !local.ip.is_v6(),
                Some((Domain::Inet6, v6only)) => local.ip.is_v6() || !v6only,
                _ => true,
            };
            if fam_ok && (lip.is_unspecified() || lip == local.ip) {
                if !lip.is_unspecified() || listener.is_none() { listener = Some(*id); }
            }
            continue;
        }
        if cb.local.ip.unmap() == local.ip && cb.remote.ip.unmap() == remote.ip && cb.remote.port == remote.port { return Some(*id); }
    }
    listener
}

pub fn input(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, seg: &[u8]) {
    n.stats.tcp_in += 1;
    if pseudo_checksum(src, dst, 6, seg) != 0 { return; }
    let Some((sport, dport, s)) = parse(seg) else { return };
    let local = SockAddr { ip: *dst, port: dport };
    let remote = SockAddr { ip: *src, port: sport };
    if dst.is_multicast() || dst.is_broadcast() { return; }
    let Some(id) = find(n, &local, &remote) else {
        if s.flags & RST == 0 {
            if s.flags & ACK != 0 { send_rst(n, &local, &remote, s.ack, 0, false); }
            else { send_rst(n, &local, &remote, 0, s.seq.wrapping_add(s.data.len() as u32 + if s.flags & SYN != 0 { 1 } else { 0 } + if s.flags & FIN != 0 { 1 } else { 0 }), true); }
        }
        return;
    };
    let now = super::now_ms();
    let state = n.tcp[&id].state;
    match state {
        TcpState::Listen => { listen_input(n, id, idx, local, remote, &s); return; }
        TcpState::SynSent => { synsent_input(n, id, &s); return; }
        _ => {}
    }
    let cb = n.tcp.get_mut(&id).unwrap();
    cb.last_rcv = now;
    cb.keep_probes = 0;
    if cb.keepalive { cb.t_keep = now + KEEP_IDLE; }
    let rwnd = cb.rcv_wnd().max(1);
    let len = s.data.len() as u32 + if s.flags & FIN != 0 { 1 } else { 0 } + if s.flags & SYN != 0 { 1 } else { 0 };
    // acceptability test (RFC 793 p.69)
    let acceptable = if len == 0 {
        le(cb.rcv_nxt, s.seq) && lt(s.seq, cb.rcv_nxt.wrapping_add(rwnd)) || s.seq == cb.rcv_nxt
    } else {
        (le(cb.rcv_nxt, s.seq) && lt(s.seq, cb.rcv_nxt.wrapping_add(rwnd)))
            || (le(cb.rcv_nxt, s.seq.wrapping_add(len - 1)) && lt(s.seq.wrapping_add(len - 1), cb.rcv_nxt.wrapping_add(rwnd)))
    };
    if cb.state == TcpState::TimeWait {
        if s.flags & FIN != 0 { cb.t_2msl = now + MSL2; cb.acknow = true; let (l, r, sn, rn) = (cb.local, cb.remote, cb.snd_nxt, cb.rcv_nxt); send_segment(n, &l, &r, 0, sn, rn, ACK, 0, &[], &[]); }
        return;
    }
    if !acceptable {
        if s.flags & RST == 0 { cb.acknow = true; output(n, id); }
        return;
    }
    if s.flags & RST != 0 {
        let st = cb.state;
        let from_listen = cb.listener.is_some() && st == TcpState::SynReceived;
        if from_listen { let l = cb.listener; n.tcp.remove(&id); if let Some(l) = l { if let Some(ls) = n.sockets.get_mut(&l) { ls.accept_q.retain(|x| *x != id); } } n.sockets.remove(&id); return; }
        let err = if st == TcpState::SynReceived { ECONNREFUSED } else if matches!(st, TcpState::Closing | TcpState::LastAck) { 0 } else { ECONNRESET };
        drop_conn(n, id, err);
        return;
    }
    if s.flags & SYN != 0 {
        // SYN in window in a synchronized state: challenge ACK (RFC 5961)
        cb.acknow = true; output(n, id); return;
    }
    if s.flags & ACK == 0 { return; }

    // ---------------------------------------------------------- ACK processing
    if cb.state == TcpState::SynReceived {
        if lt(cb.snd_una, s.ack) && le(s.ack, cb.snd_max) {
            cb.state = TcpState::Established;
            cb.snd_wnd = (s.win as u32) << cb.snd_scale;
            cb.max_sndwnd = cb.snd_wnd;
            cb.snd_wl1 = s.seq; cb.snd_wl2 = s.ack;
            cb.snd_una = s.ack;
            cb.t_rexmt = 0;
            cb.rxtshift = 0;
            cb.cwnd = (cb.mss * 10).min(14600).max(2 * cb.mss);
            if let Some(l) = cb.listener {
                n.stats.tcp_accepts += 1;
                if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Connected; }
                if let Some(ls) = n.sockets.get_mut(&l) { ls.accept_q.push_back(id); }
            } else if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Connected; }
        } else {
            let (l, r) = (cb.local, cb.remote);
            send_rst(n, &l, &r, s.ack, 0, false);
            return;
        }
    }
    let cb = n.tcp.get_mut(&id).unwrap();
    if gt(s.ack, cb.snd_max) { cb.acknow = true; output(n, id); return; }
    let win = (s.win as u32) << cb.snd_scale;
    if le(s.ack, cb.snd_una) {
        // duplicate ACK?
        if s.ack == cb.snd_una && s.data.is_empty() && s.flags & FIN == 0 && win == cb.snd_wnd && cb.snd_max != cb.snd_una {
            cb.dupacks += 1;
            if cb.dupacks == 3 && !cb.in_recovery {
                // fast retransmit, enter NewReno fast recovery
                let flight = cb.flight();
                cb.ssthresh = (flight / 2).max(2 * cb.mss);
                cb.recover = cb.snd_max;
                cb.in_recovery = true;
                let onxt = cb.snd_nxt;
                cb.snd_nxt = cb.snd_una;
                cb.cwnd = cb.mss;
                cb.rtt_t = 0;
                n.stats.tcp_rexmt += 1;
                output(n, id);
                let cb = n.tcp.get_mut(&id).unwrap();
                cb.cwnd = cb.ssthresh + 3 * cb.mss;
                if gt(onxt, cb.snd_nxt) { cb.snd_nxt = onxt; }
            } else if cb.dupacks > 3 && cb.in_recovery {
                cb.cwnd += cb.mss;
                output(n, id);
            }
        } else if s.ack != cb.snd_una || !s.data.is_empty() {
            cb.dupacks = 0;
        }
    } else {
        // new data acknowledged
        let acked = s.ack.wrapping_sub(cb.snd_una);
        if cb.rtt_t != 0 && gt(s.ack, cb.rtt_seq) {
            let rtt = (now - cb.rtt_t).max(1);
            if cb.srtt == 0 { cb.srtt = rtt * 8; cb.rttvar = rtt * 2; }
            else {
                let delta = rtt as i64 - (cb.srtt / 8) as i64;
                cb.srtt = (cb.srtt as i64 + delta).max(8) as u64;
                cb.rttvar = (cb.rttvar as i64 + (delta.abs() - (cb.rttvar / 4) as i64)).max(4) as u64;
            }
            cb.rto = (cb.srtt / 8 + cb.rttvar).clamp(RTO_MIN, RTO_MAX);
            cb.rtt_t = 0;
        }
        if cb.in_recovery {
            if ge(s.ack, cb.recover) {
                cb.in_recovery = false;
                cb.cwnd = cb.ssthresh.min(cb.flight().saturating_sub(acked) + cb.mss).max(cb.mss);
            } else {
                // partial ACK: retransmit the next hole
                cb.cwnd = cb.cwnd.saturating_sub(acked).saturating_add(cb.mss);
                let save = cb.snd_nxt;
                let data_acked = (acked as usize).min(cb.sndbuf.len());
                cb.sndbuf.drain(..data_acked);
                cb.snd_una = s.ack;
                cb.snd_nxt = s.ack;
                let cw = cb.cwnd;
                cb.cwnd = cb.mss;
                output(n, id);
                let cb = n.tcp.get_mut(&id).unwrap();
                cb.cwnd = cw;
                if gt(save, cb.snd_nxt) { cb.snd_nxt = save; }
                cb.t_rexmt = now + cb.rto;
                return finish_ack(n, id, &s, win, now);
            }
        } else if cb.cwnd < cb.ssthresh {
            cb.cwnd = cb.cwnd.saturating_add(acked.min(cb.mss)); // slow start (RFC 3465, L=1)
        } else {
            cb.cwnd = cb.cwnd.saturating_add((cb.mss * cb.mss / cb.cwnd.max(1)).max(1)); // congestion avoidance
        }
        cb.dupacks = 0;
        let data_acked = (acked as usize).min(cb.sndbuf.len());
        cb.sndbuf.drain(..data_acked);
        cb.snd_una = s.ack;
        if lt(cb.snd_nxt, cb.snd_una) { cb.snd_nxt = cb.snd_una; }
        cb.rxtshift = 0;
        cb.t_rexmt = if cb.snd_una == cb.snd_max { 0 } else { now + cb.rto };
    }
    finish_ack(n, id, &s, win, now)
}

fn finish_ack(n: &mut NetState, id: usize, s: &Seg, win: u32, now: u64) {
    let cb = n.tcp.get_mut(&id).unwrap();
    // send window update (RFC 793 SND.WL1/WL2 rule)
    if lt(cb.snd_wl1, s.seq) || (cb.snd_wl1 == s.seq && le(cb.snd_wl2, s.ack)) {
        if win > cb.snd_wnd { cb.t_persist = 0; }
        cb.snd_wnd = win;
        cb.max_sndwnd = cb.max_sndwnd.max(win);
        cb.snd_wl1 = s.seq; cb.snd_wl2 = s.ack;
    }
    let fin_acked = cb.fin_sent && s.ack == cb.data_end().wrapping_add(1) && cb.snd_una == s.ack;
    let fin_acked = fin_acked || (cb.fin_sent && cb.sndbuf.is_empty() && s.ack == cb.snd_max && cb.snd_una == cb.snd_max);
    match cb.state {
        TcpState::FinWait1 if fin_acked => { cb.state = TcpState::FinWait2; if cb.orphan { cb.t_2msl = now + MSL2 * 2; } }
        TcpState::Closing if fin_acked => { cb.state = TcpState::TimeWait; cb.t_2msl = now + MSL2; cb.t_rexmt = 0; }
        TcpState::LastAck if fin_acked => { drop_conn(n, id, 0); if let Some(c) = n.tcp.get(&id) { if c.orphan { n.tcp.remove(&id); } } return; }
        _ => {}
    }

    // ---------------------------------------------------------- data
    let cb = n.tcp.get_mut(&id).unwrap();
    if !s.data.is_empty() && matches!(cb.state, TcpState::Established | TcpState::FinWait1 | TcpState::FinWait2) {
        let mut seq = s.seq;
        let mut data = s.data;
        if lt(seq, cb.rcv_nxt) {
            let skip = cb.rcv_nxt.wrapping_sub(seq) as usize;
            if skip >= data.len() { data = &[]; } else { data = &data[skip..]; }
            seq = cb.rcv_nxt;
        }
        let room = cb.rcv_wnd() as usize;
        if data.len() > room { data = &data[..room]; }
        if !data.is_empty() {
            if seq == cb.rcv_nxt {
                cb.rcvbuf.extend(data);
                cb.rcv_nxt = cb.rcv_nxt.wrapping_add(data.len() as u32);
                // pull in contiguous out-of-order segments
                while let Some((&k, _)) = cb.ooo.iter().next() {
                    if gt(k, cb.rcv_nxt) { break; }
                    let v = cb.ooo.remove(&k).unwrap();
                    let skip = cb.rcv_nxt.wrapping_sub(k) as usize;
                    if skip < v.len() { cb.rcvbuf.extend(&v[skip..]); cb.rcv_nxt = cb.rcv_nxt.wrapping_add((v.len() - skip) as u32); }
                }
                if !cb.ooo.is_empty() || cb.t_delack != 0 || s.flags & PSH != 0 && data.len() < cb.mss as usize / 2 { cb.acknow = true; }
                else { cb.t_delack = now + DELACK_MS; }
            } else {
                if cb.ooo.len() < 256 { cb.ooo.entry(seq).or_insert_with(|| data.to_vec()); }
                cb.acknow = true; // duplicate ACK triggers the peer's fast retransmit
            }
        }
    }
    // ---------------------------------------------------------- FIN
    let cb = n.tcp.get_mut(&id).unwrap();
    if s.flags & FIN != 0 && s.seq.wrapping_add(s.data.len() as u32) == cb.rcv_nxt && !cb.rcv_fin {
        cb.rcv_nxt = cb.rcv_nxt.wrapping_add(1);
        cb.rcv_fin = true;
        cb.acknow = true;
        match cb.state {
            TcpState::SynReceived | TcpState::Established => cb.state = TcpState::CloseWait,
            TcpState::FinWait1 => {
                let fin_acked = cb.fin_sent && cb.snd_una == cb.snd_max;
                if fin_acked { cb.state = TcpState::TimeWait; cb.t_2msl = now + MSL2; cb.t_rexmt = 0; } else { cb.state = TcpState::Closing; }
            }
            TcpState::FinWait2 => { cb.state = TcpState::TimeWait; cb.t_2msl = now + MSL2; }
            _ => {}
        }
    }
    output(n, id);
}

fn listen_input(n: &mut NetState, lid: usize, idx: u32, local: SockAddr, remote: SockAddr, s: &Seg) {
    if s.flags & RST != 0 { return; }
    if s.flags & ACK != 0 { send_rst(n, &local, &remote, s.ack, 0, false); return; }
    if s.flags & SYN == 0 { return; }
    let (backlog, qlen, domain, uid, v6) = match n.sockets.get(&lid) {
        Some(so) => (so.backlog, so.accept_q.len(), so.domain, so.uid, so.local.ip.is_v6()),
        None => return,
    };
    let pending = n.tcp.values().filter(|c| c.listener == Some(lid) && c.state == TcpState::SynReceived).count();
    if qlen + pending >= backlog.max(1) * 2 { return; } // drop: client will retry
    // child socket (not yet visible to accept)
    let cid = n.new_socket(domain, super::socket::SOCK_STREAM, 6, uid);
    let (lsock, rsock) = if v6 { (SockAddr { ip: local.ip.mapped(), port: local.port }, SockAddr { ip: remote.ip.mapped(), port: remote.port }) } else { (local, remote) };
    if let Some(so) = n.sockets.get_mut(&cid) {
        so.local = lsock; so.remote = rsock; so.connected = true; so.bound = true; so.state = SoState::Connecting; so.listen_parent = Some(lid);
    }
    let mut cb = TcpCb::new(local, remote);
    cb.state = TcpState::SynReceived;
    cb.ifindex = 0;
    let _ = idx;
    cb.irs = s.seq;
    cb.rcv_nxt = s.seq.wrapping_add(1);
    let ours = cb.our_mss(n);
    cb.mss = s.mss.map(|m| m as u32).unwrap_or(536).min(ours).max(64);
    if let Some(ws) = s.ws { cb.ws_ok = true; cb.snd_scale = ws; cb.rcv_scale = RCV_SCALE; }
    cb.snd_wnd = s.win as u32;
    cb.listener = Some(lid);
    if let Some(l) = n.tcp.get(&lid) { cb.nodelay = l.nodelay; }
    n.tcp.insert(cid, cb);
    output(n, cid);
}

fn synsent_input(n: &mut NetState, id: usize, s: &Seg) {
    let ours = n.tcp[&id].our_mss(n);
    let cb = n.tcp.get_mut(&id).unwrap();
    if s.flags & ACK != 0 && (le(s.ack, cb.iss) || gt(s.ack, cb.snd_max)) {
        if s.flags & RST == 0 { let (l, r) = (cb.local, cb.remote); send_rst(n, &l, &r, s.ack, 0, false); }
        return;
    }
    if s.flags & RST != 0 {
        if s.flags & ACK != 0 { drop_conn(n, id, ECONNREFUSED); }
        return;
    }
    if s.flags & SYN == 0 { return; }
    cb.irs = s.seq;
    cb.rcv_nxt = s.seq.wrapping_add(1);
    cb.mss = s.mss.map(|m| m as u32).unwrap_or(536).min(ours).max(64);
    if let Some(ws) = s.ws { cb.ws_ok = true; cb.snd_scale = ws; cb.rcv_scale = RCV_SCALE; } else { cb.snd_scale = 0; cb.rcv_scale = 0; }
    if s.flags & ACK != 0 {
        cb.snd_una = s.ack;
        cb.state = TcpState::Established;
        cb.snd_wnd = s.win as u32; // window in SYN segments is never scaled
        cb.max_sndwnd = cb.snd_wnd;
        cb.snd_wl1 = s.seq; cb.snd_wl2 = s.ack;
        cb.t_rexmt = 0;
        cb.rxtshift = 0;
        cb.cwnd = (cb.mss * 10).min(14600).max(2 * cb.mss);
        if cb.rtt_t != 0 { let rtt = (super::now_ms() - cb.rtt_t).max(1); cb.srtt = rtt * 8; cb.rttvar = rtt * 2; cb.rto = (rtt * 3).clamp(RTO_MIN, RTO_MAX); cb.rtt_t = 0; }
        cb.acknow = true;
        if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Connected; }
        output(n, id);
    } else {
        // simultaneous open
        cb.state = TcpState::SynReceived;
        cb.snd_nxt = cb.iss;
        output(n, id);
    }
}

// ------------------------------------------------------------ timers

pub fn timers(n: &mut NetState) {
    let now = super::now_ms();
    let ids: Vec<usize> = n.tcp.keys().copied().collect();
    for id in ids {
        let Some(cb) = n.tcp.get_mut(&id) else { continue };
        if cb.t_2msl != 0 && now >= cb.t_2msl {
            if cb.state == TcpState::TimeWait || cb.orphan { let o = cb.orphan; drop_conn(n, id, 0); if o { n.tcp.remove(&id); } else if n.tcp.get(&id).map(|c| c.state == TcpState::Closed).unwrap_or(false) && !n.sockets.contains_key(&id) { n.tcp.remove(&id); } continue; }
            cb.t_2msl = 0;
        }
        if cb.t_delack != 0 && now >= cb.t_delack { cb.t_delack = 0; cb.acknow = true; output(n, id); }
        let Some(cb) = n.tcp.get_mut(&id) else { continue };
        if cb.t_rexmt != 0 && now >= cb.t_rexmt {
            cb.rxtshift += 1;
            let limit = if matches!(cb.state, TcpState::SynSent | TcpState::SynReceived) { MAX_SYN_RXT } else { MAX_RXT };
            if cb.rxtshift > limit { drop_conn(n, id, ETIMEDOUT); continue; }
            n.stats.tcp_rexmt += 1;
            let cb = n.tcp.get_mut(&id).unwrap();
            cb.rto = (cb.rto * 2).min(RTO_MAX);
            if cb.rxtshift > 3 { cb.srtt = 0; } // RFC 6298 5.7: back off the estimator
            cb.t_rexmt = now + cb.rto;
            cb.rtt_t = 0;
            let flight = cb.flight();
            cb.ssthresh = (flight / 2).max(2 * cb.mss);
            cb.cwnd = cb.mss;
            cb.in_recovery = false;
            cb.dupacks = 0;
            if matches!(cb.state, TcpState::SynSent | TcpState::SynReceived) {
                cb.snd_nxt = cb.iss; // resend SYN / SYN-ACK
                cb.acknow = false;
            } else {
                cb.snd_nxt = cb.snd_una;
                if cb.fin_sent && cb.sndbuf.is_empty() { cb.fin_sent = false; }
            }
            output(n, id);
            continue;
        }
        if cb.t_persist != 0 && now >= cb.t_persist {
            // zero window probe: force one byte out
            cb.t_persist = now + (cb.rto * 2).min(RTO_MAX);
            if cb.snd_wnd == 0 && !cb.sndbuf.is_empty() {
                let off = cb.snd_nxt.wrapping_sub(cb.snd_una) as usize;
                if off < cb.sndbuf.len() {
                    let b = [cb.sndbuf[off]];
                    let (l, r, seq, ack, x) = (cb.local, cb.remote, cb.snd_nxt, cb.rcv_nxt, cb.ifindex);
                    let w = (cb.rcv_wnd() >> cb.rcv_scale).min(65535) as u16;
                    send_segment(n, &l, &r, x, seq, ack, ACK, w, &[], &b);
                }
            } else { cb.t_persist = 0; output(n, id); }
            continue;
        }
        if cb.keepalive && cb.state == TcpState::Established && cb.t_keep != 0 && now >= cb.t_keep {
            cb.keep_probes += 1;
            if cb.keep_probes > 9 { drop_conn(n, id, ETIMEDOUT); continue; }
            let cb = n.tcp.get_mut(&id).unwrap();
            cb.t_keep = now + KEEP_INTVL;
            let (l, r, seq, ack) = (cb.local, cb.remote, cb.snd_una.wrapping_sub(1), cb.rcv_nxt);
            send_segment(n, &l, &r, 0, seq, ack, ACK, 0, &[], &[]);
        }
    }
}

pub fn set_keepalive(n: &mut NetState, id: usize, on: bool) {
    if let Some(cb) = n.tcp.get_mut(&id) { cb.keepalive = on; cb.t_keep = if on { super::now_ms() + KEEP_IDLE } else { 0 }; }
}
