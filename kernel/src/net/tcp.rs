//! TCP, modelled on the BSD implementation (tcp_input.c / tcp_output.c /
//! tcp_timer.c): RFC 793 state machine, RFC 6298 retransmission timer
//! (Jacobson/Karels RTT estimation with Karn's algorithm), RFC 5681/6582
//! congestion control (slow start, congestion avoidance, fast retransmit,
//! NewReno fast recovery), RFC 7323 window scaling, MSS option, delayed
//! ACKs, Nagle's algorithm, zero-window probing, keepalives and TIME_WAIT;
//! SYN cookies when a listener has too many half-open connections. The
//! connection table with its indexes is in tcptab.rs.
use super::addr::{IpAddr, SockAddr};
use super::socket::{Domain, SoState};
use super::tcptab::{tuple, TimeWait, Tuple, MSL2};
use super::{pseudo_checksum, NetState};
use crate::sysctl;
use alloc::collections::{BTreeMap, VecDeque};
use crate::fs::ring::Ring;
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
/// Half-open connections of a listener and connections nobody holds any more
/// are given up earlier (about 30 s and 2 minutes): peers that vanished, or
/// that acknowledge without ever opening their window, must not pile up.
const MAX_SYNACK_RXT: u32 = 4;
const MAX_ORPHAN_RXT: u32 = 8;
/// Out-of-window segments without data are answered at most this often, so
/// that two confused peers (or a forger) cannot start an ACK storm.
const CHALLENGE_MS: u64 = 100;
/// Buffers a connection grew are given back after this much idle time.
const SHRINK_MS: u64 = 2000;
const SHRINK_MIN: usize = 16 * 1024;
const DELACK_MS: u64 = 40;
pub const DEFAULT_BUF: usize = 256 * 1024;
const RCV_SCALE: u8 = 3;
/// The largest window the scale can express.
const MAX_RCVBUF: usize = 65535 << RCV_SCALE;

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
    pub rcvbuf: Ring,
    pub ooo: BTreeMap<u32, Vec<u8>>,
    pub sndcap: usize, pub rcvcap: usize,
    pub fin_pending: bool, pub fin_sent: bool, pub rcv_fin: bool,
    pub nodelay: bool, pub keepalive: bool, pub acknow: bool, pub ws_ok: bool,
    /// TCP_CORK; what is written with MSG_MORE; until when a small segment is
    /// held back for it
    pub cork: bool, pub more: bool, pub t_cork: u64,
    pub orphan: bool,
    pub error: i64,
    pub listener: Option<usize>,
    pub last_rcv: u64,
    /// zero window probes sent; `probes` those since the peer last answered
    pub persist: u32, pub probes: u32,
    pub t_challenge: u64, pub t_shrink: u64,
    /// time this connection is queued at (tcptab::TcpTable::kick)
    pub sched: u64,
    pub keep: Keep,
    /// the socket at the other end, when it is one of this machine (0: not
    /// looked for yet, FAR: it is not)
    pub twin: usize,
}

/// Keepalive settings of a socket: 0 = the system's (net.ipv4.tcp_keepalive_*).
#[derive(Clone, Copy, Default)]
pub struct Keep { pub idle_ms: u64, pub intvl_ms: u64, pub count: u32 }

impl Keep {
    fn idle(&self) -> u64 { if self.idle_ms != 0 { self.idle_ms } else { sysctl::KEEPALIVE_TIME.get() * 1000 } }
    fn intvl(&self) -> u64 { if self.intvl_ms != 0 { self.intvl_ms } else { sysctl::KEEPALIVE_INTVL.get() * 1000 } }
    fn count(&self) -> u32 { if self.count != 0 { self.count } else { sysctl::KEEPALIVE_PROBES.get() as u32 } }
}

/// What a connection takes from its socket (or its listener's).
#[derive(Clone, Copy, Default)]
pub struct Options { pub nodelay: bool, pub keepalive: bool, pub keep: Keep, pub rcvcap: usize, pub sndcap: usize }

impl TcpCb {
    fn new(local: SockAddr, remote: SockAddr, iss: u32, o: Options) -> TcpCb {
        let now = super::now_ms();
        let cap = |v: usize| if v == 0 { DEFAULT_BUF } else { v };
        TcpCb {
            state: TcpState::Closed, local, remote, ifindex: 0,
            iss, snd_una: iss, snd_nxt: iss, snd_max: iss, snd_wnd: 0, snd_wl1: 0, snd_wl2: 0, snd_scale: 0, max_sndwnd: 0,
            irs: 0, rcv_nxt: 0, rcv_adv: 0, rcv_scale: 0, mss: 536,
            cwnd: 0, ssthresh: 0x7fff_ffff, dupacks: 0, recover: iss, in_recovery: false,
            srtt: 0, rttvar: 0, rto: RTO_INIT, rtt_seq: 0, rtt_t: 0,
            t_rexmt: 0, t_persist: 0, t_delack: 0, t_2msl: 0, t_keep: if o.keepalive { now + o.keep.idle() } else { 0 }, rxtshift: 0, keep_probes: 0,
            sndbuf: VecDeque::new(), rcvbuf: Ring::new(), ooo: BTreeMap::new(), sndcap: cap(o.sndcap), rcvcap: cap(o.rcvcap).min(MAX_RCVBUF),
            cork: false, more: false, t_cork: 0, fin_pending: false, fin_sent: false, rcv_fin: false, nodelay: o.nodelay, keepalive: o.keepalive, acknow: false, ws_ok: false,
            orphan: false, error: 0, listener: None, last_rcv: now, persist: 0, probes: 0, t_challenge: 0, t_shrink: 0, sched: 0, keep: o.keep, twin: 0,
        }
    }

    /// Out-of-order data is not subtracted (as in BSD): it lies inside this
    /// window already, and a window that shrinks with every segment after a
    /// loss keeps the sender from recognizing duplicate ACKs.
    fn rcv_wnd(&self) -> u32 { self.rcvcap.saturating_sub(self.rcvbuf.len()) as u32 }

    /// The window field of a segment after the handshake.
    fn win_field(&self) -> u16 { (self.rcv_wnd() >> self.rcv_scale).min(65535) as u16 }

    /// The earliest timer that is set (0: none).
    pub fn next_timer(&self) -> u64 {
        [self.t_rexmt, self.t_persist, self.t_delack, self.t_2msl, self.t_keep, self.t_shrink, self.t_cork].into_iter().filter(|t| *t != 0).min().unwrap_or(0)
    }

    /// The connection is over: no more timers, no more buffers.
    fn finish(&mut self) {
        self.t_rexmt = 0; self.t_persist = 0; self.t_delack = 0; self.t_2msl = 0; self.t_keep = 0; self.t_shrink = 0; self.t_cork = 0;
        self.sndbuf = VecDeque::new();
        self.ooo = BTreeMap::new();
    }

    /// Stop retransmitting into a closed window: probe it instead.
    fn start_persist(&mut self, now: u64) {
        self.t_rexmt = 0;
        self.snd_nxt = self.snd_una;
        if self.t_persist == 0 { self.t_persist = now + self.rto.max(500); }
    }

    fn data_end(&self) -> u32 { self.snd_una.wrapping_add(self.sndbuf.len() as u32) }
    fn flight(&self) -> u32 { self.snd_max.wrapping_sub(self.snd_una) }
    fn our_mss(&self, n: &NetState) -> u32 { mss_for(n, &self.remote.ip.unmap()) }
}

fn mss_for(n: &NetState, remote: &IpAddr) -> u32 {
    let mtu = n.ifs.iter().filter(|i| i.kind != super::iface::IfKind::Loopback).map(|i| i.mtu).min().unwrap_or(1500);
    let mtu = if remote.is_loopback() { 16384 } else { mtu };
    (mtu - if remote.is_v6() { 60 } else { 40 }) as u32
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
        (IpAddr::V6(s), IpAddr::V6(d)) => super::ip6::output(n, Some(s), d, 6, &seg, super::ip6::OutOpts6 { ifindex, ..Default::default() }),
        _ => Ok(()),
    };
}

fn send_rst(n: &mut NetState, idx: u32, local: &SockAddr, remote: &SockAddr, seq: u32, ack: u32, with_ack: bool) {
    send_segment(n, local, remote, scope(idx, remote), seq, ack, RST | if with_ack { ACK } else { 0 }, 0, &[], &[]);
}

fn syn_options(mss: u32, ws: bool) -> Vec<u8> {
    let mut o = alloc::vec![2, 4];
    o.extend_from_slice(&(mss as u16).to_be_bytes());
    if ws { o.extend_from_slice(&[1, 3, 3, RCV_SCALE]); }
    o
}

/// The interface matters only for link-local peers: the same address can
/// exist on every link.
fn scope(idx: u32, remote: &SockAddr) -> u32 { if matches!(remote.ip, IpAddr::V6([0xfe, b, ..]) if b & 0xc0 == 0x80) { idx } else { 0 } }

/// Tell the peer where we are, without data.
fn send_ack(n: &mut NetState, id: usize) {
    let Some(cb) = n.tcp.get(&id) else { return };
    let (l, r, x, s, a, w) = (cb.local, cb.remote, cb.ifindex, cb.snd_max, cb.rcv_nxt, cb.win_field());
    send_segment(n, &l, &r, x, s, a, ACK, w, &[], &[]);
}

/// tcp_output: send whatever the windows allow.
pub fn output(n: &mut NetState, id: usize) {
    if let Some(to) = friend(n, id) { push(n, id, to); }
    output1(n, id);
    n.tcp.kick(id);
}

fn output1(n: &mut NetState, id: usize) {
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
            cb.rcv_adv = cb.rcv_nxt.wrapping_add(win_field);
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
            // (what was sent before goes again whatever its size: held back here,
            // a lost small segment would never be repeated)
            let again = lt(cb.snd_nxt, cb.snd_max);
            let held = (cb.cork || cb.more) && !cb.fin_pending;
            if !((idle || cb.nodelay) && all || half || again) { len = 0; }
            else if held && !again { len = 0; if cb.t_cork == 0 { cb.t_cork = now + 200; } }
        } else if len == avail { cb.t_cork = 0; }
        else {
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
        if avail > 0 && cb.snd_wnd == 0 && cb.t_rexmt == 0 && cb.t_persist == 0 { cb.persist = 0; cb.probes = 0; cb.start_persist(now); }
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

pub fn connect(n: &mut NetState, id: usize, local: SockAddr, remote: SockAddr, ifindex: u32, o: Options) {
    let iss = n.tcp.isn(&(local.port, remote.port, local.ip.unmap(), remote.ip.unmap()), super::now_ms());
    let mut cb = TcpCb::new(local, remote, iss, o);
    cb.state = TcpState::SynSent;
    cb.ifindex = ifindex;
    n.tcp.insert(id, cb);
    n.stats.tcp_conn += 1;
    output(n, id);
}

pub fn listen(n: &mut NetState, id: usize, local: SockAddr, o: Options) {
    let mut cb = TcpCb::new(local, SockAddr { ip: local.ip.unspec_like(), port: 0 }, 0, o);
    cb.state = TcpState::Listen;
    cb.t_keep = 0;
    n.tcp.insert(id, cb);
}

/// Queue data for sending. Returns bytes accepted, or -EAGAIN when full.
/// (`whole`: see unix.rs.)
pub fn send(n: &mut NetState, id: usize, data: &[u8], more: bool, whole: bool) -> i64 {
    let Some(cb) = n.tcp.get_mut(&id) else { return EPIPE };
    if cb.error != 0 { return cb.error; }
    if cb.fin_pending || !matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::SynSent | TcpState::SynReceived) { return EPIPE; }
    let space = cb.sndcap.saturating_sub(cb.sndbuf.len());
    if space == 0 { return -11; }
    let mut direct = 0;
    if cb.sndbuf.is_empty() && !more && !cb.cork {
        cb.more = false;
        if let Some(to) = friend(n, id) {
            let p = n.tcp.get_mut(&to).unwrap();
            let k = data.len().min(p.rcv_wnd() as usize);
            crate::proc::stamp(super::unix::stamp_of(to));
            if k > 0 && p.rcvbuf.extend(&data[..k]) { credit(n, id, to, k); direct = k; }
            if direct == data.len() { return direct as i64; }
        }
    }
    let data = &data[direct..];
    let cb = n.tcp.get_mut(&id).unwrap();
    let k = if whole { data.len() } else { space.min(data.len()) };
    cb.sndbuf.extend(&data[..k]);
    cb.more = more;
    output(n, id);
    (direct + k) as i64
}

// ------------------------------------------------------ inside this machine

/// Bytes for a socket of this same machine need no packets, unless somebody
/// looks at those: they are put where it reads them, and both ends count as if
/// a segment had come and had been answered.
const FAR: usize = usize::MAX;

/// The socket at the other end, if it is here.
fn twin(n: &mut NetState, id: usize) -> Option<usize> {
    let cb = n.tcp.get(&id)?;
    if cb.twin == FAR { return None; }
    if cb.twin != 0 { return Some(cb.twin); }
    if !matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::FinWait1 | TcpState::FinWait2) { return None; }
    let t = n.tcp.conn(&(cb.remote.port, cb.local.port, cb.remote.ip.unmap(), cb.local.ip.unmap())).filter(|t| *t != id);
    n.tcp.get_mut(&id)?.twin = t.unwrap_or(FAR);
    t
}

/// ... and it can be handed the bytes now: nothing is under way to it, and
/// nobody wants to see packets or to decide about them.
fn friend(n: &mut NetState, id: usize) -> Option<usize> {
    let cb = n.tcp.get(&id)?;
    if cb.twin == FAR || cb.fin_sent || cb.error != 0 || cb.snd_una != cb.snd_max || cb.snd_nxt != cb.snd_una
        || !matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::FinWait1 | TcpState::LastAck) { return None; }
    let to = twin(n, id)?;
    let (cb, p) = (n.tcp.get(&id)?, n.tcp.get(&to)?);
    if p.local.port != cb.remote.port || p.remote.port != cb.local.port || p.rcv_nxt != cb.snd_nxt || p.rcv_fin || p.orphan || p.error != 0 || !p.ooo.is_empty()
        || !matches!(p.state, TcpState::Established | TcpState::FinWait1 | TcpState::FinWait2) { return None; }
    if super::ct::active(n) || n.sockets.get(&to).is_none_or(|s| s.filter.is_some()) { return None; }
    let lo = n.ifs.iter().find(|i| i.kind == super::iface::IfKind::Loopback && i.flags & super::iface::IFF_UP != 0)?.index;
    // (a capture on another interface does not see them anyway)
    let elsewhere = |s: &super::socket::Socket| s.domain == super::socket::Domain::Packet && s.pkt_ifindex != 0 && s.pkt_ifindex != lo;
    if n.raws.iter().any(|r| !n.sockets.get(r).is_some_and(elsewhere)) { return None; }
    Some(to)
}

/// `k` bytes went from `id` into the buffer of its friend `to`.
fn credit(n: &mut NetState, id: usize, to: usize, k: usize) {
    let now = super::now_ms();
    let p = n.tcp.get_mut(&to).unwrap();
    p.rcv_nxt = p.rcv_nxt.wrapping_add(k as u32);
    p.last_rcv = now; p.keep_probes = 0; p.probes = 0;
    if p.keepalive { p.t_keep = now + p.keep.idle(); }
    let cb = n.tcp.get_mut(&id).unwrap();
    cb.snd_nxt = cb.snd_nxt.wrapping_add(k as u32);
    (cb.snd_una, cb.snd_max) = (cb.snd_nxt, cb.snd_nxt);
    (cb.t_rexmt, cb.rxtshift, cb.rtt_t, cb.dupacks) = (0, 0, 0, 0);
    cb.last_rcv = now; cb.keep_probes = 0; cb.probes = 0;
    if cb.keepalive { cb.t_keep = now + cb.keep.idle(); }
    n.stats.tcp_out += 1; n.stats.tcp_in += 1; n.stats.ip_out += 1; n.stats.ip_in += 1;
    if let Some(i) = n.ifs.iter_mut().find(|i| i.kind == super::iface::IfKind::Loopback) {
        i.stats.opackets += 1; i.stats.ipackets += 1; i.stats.obytes += k as u64 + 40; i.stats.ibytes += k as u64 + 40;
    }
    window(n, id, to);
}

/// What `to` has room for is known to `id` at once.
fn window(n: &mut NetState, id: usize, to: usize) {
    let p = n.tcp.get_mut(&to).unwrap();
    p.rcv_adv = p.rcv_nxt.wrapping_add(p.rcv_wnd());
    let (win, ack) = (p.win_field() as u32, p.rcv_nxt);
    let cb = n.tcp.get_mut(&id).unwrap();
    cb.snd_wnd = win << cb.snd_scale;
    cb.max_sndwnd = cb.max_sndwnd.max(cb.snd_wnd);
    cb.snd_wl2 = ack;
    if win > 0 { cb.t_persist = 0; }
}

/// What `id` still holds goes to its friend, as far as there is room.
fn push(n: &mut NetState, id: usize, to: usize) -> bool {
    let room = n.tcp.get(&to).map_or(0, |p| p.rcv_wnd() as usize);
    let cb = n.tcp.get_mut(&id).unwrap();
    let mut k = cb.sndbuf.len().min(room);
    // (TCP_CORK, MSG_MORE: what fills no segment waits for more)
    if (cb.cork || cb.more) && !cb.fin_pending { k -= k % cb.mss.max(1) as usize; }
    if k == 0 { return false; }
    let mut q = core::mem::take(&mut cb.sndbuf);
    crate::proc::stamp(super::unix::stamp_of(to));
    let p = n.tcp.get_mut(&to).unwrap();
    let (a, b) = q.as_slices();
    let i = k.min(a.len());
    let ok = p.rcvbuf.reserve(k) && p.rcvbuf.extend(&a[..i]) && p.rcvbuf.extend(&b[..k - i]);
    if ok { q.drain(..k); }
    let cb = n.tcp.get_mut(&id).unwrap();
    if q.is_empty() && q.capacity() > SHRINK_MIN { cb.t_shrink = super::now_ms() + SHRINK_MS; }
    cb.sndbuf = q;
    if ok { credit(n, id, to, k); n.tcp.kick(id); for s in [id, to] { crate::proc::stamp(super::unix::stamp_of(s)); } }
    ok
}

/// `to` has read: there is room for what `id` holds.
fn room(n: &mut NetState, id: usize, to: usize) {
    if !push(n, id, to) { window(n, id, to); }
}

/// `len` bytes that `f` writes, for the lane (swift/local.rs): how many went,
/// and to whom. None, and nothing has changed: the long way.
pub fn quick_send(n: &mut NetState, id: usize, len: usize, nonblock: bool, f: impl FnMut(*mut u8, usize, usize) -> bool) -> Option<(usize, usize)> {
    let cb = n.tcp.get(&id)?;
    if len == 0 || cb.fin_pending || cb.cork || cb.more || !cb.sndbuf.is_empty() { return None; }
    let to = friend(n, id)?;
    let p = n.tcp.get_mut(&to)?;
    let room = p.rcv_wnd() as usize;
    if room == 0 { return None; }
    let k = if nonblock { room.min(len) } else { len };
    if !p.rcvbuf.reserve(k) || !p.rcvbuf.fill(k, f) { return None; }
    credit(n, id, to, k);
    Some((k, to))
}

/// The same for reading: `f` takes them. Err: there is nothing yet.
pub fn quick_recv(n: &mut NetState, id: usize, len: usize, f: impl FnOnce((&[u8], &[u8]), usize) -> bool) -> Option<Result<(usize, usize), ()>> {
    let cb = n.tcp.get(&id)?;
    if cb.error != 0 { return None; }
    if cb.rcvbuf.is_empty() { return (!cb.rcv_fin && matches!(cb.state, TcpState::Established | TcpState::FinWait1 | TcpState::FinWait2)).then_some(Err(())); }
    if len == 0 { return None; }
    let from = twin(n, id)?;
    if friend(n, from)? != id || n.tcp.get(&from)?.fin_pending { return None; }
    let cb = n.tcp.get_mut(&id)?;
    let k = len.min(cb.rcvbuf.len());
    if !f(cb.rcvbuf.as_slices(), k) { return None; }
    cb.rcvbuf.drop_front(k);
    let shrink = cb.rcvbuf.is_empty() && cb.rcvbuf.capacity() > SHRINK_MIN;
    if shrink { cb.t_shrink = super::now_ms() + SHRINK_MS; n.tcp.kick(id); }
    room(n, from, id);
    Some(Ok((k, from)))
}

/// recv(MSG_WAITALL) of `k` bytes: does it have to wait? Then there will be
/// room for all of them.
pub fn want(n: &mut NetState, id: usize, k: usize) -> bool {
    let Some(cb) = n.tcp.get_mut(&id) else { return false };
    if cb.rcvbuf.len() >= k || cb.rcvbuf.is_empty() || cb.error != 0 || cb.rcv_fin || matches!(cb.state, TcpState::Closed | TcpState::TimeWait | TcpState::CloseWait | TcpState::LastAck | TcpState::Closing) { return false; }
    if cb.rcvcap < k + 65536 { cb.rcvcap = k + 65536; output(n, id); }
    true
}

/// Read received data: >0 bytes, 0 = EOF, -EAGAIN when nothing yet. `len` can
/// be more than `buf` takes: the rest is dropped. `peek`: from that byte on,
/// and nothing is taken.
pub fn recv(n: &mut NetState, id: usize, buf: &mut [u8], len: usize, peek: Option<usize>) -> i64 {
    let Some(cb) = n.tcp.get_mut(&id) else { return 0 };
    let skip = peek.unwrap_or(0);
    if cb.rcvbuf.len() <= skip {
        if cb.error != 0 { let e = cb.error; return e; }
        if cb.rcv_fin || matches!(cb.state, TcpState::Closed | TcpState::TimeWait | TcpState::CloseWait | TcpState::LastAck | TcpState::Closing) { return 0; }
        return -11;
    }
    let k = len.min(cb.rcvbuf.len() - skip);
    {
        let m = k.min(buf.len());
        let (a, b) = cb.rcvbuf.as_slices();
        let x = a.get(skip..).unwrap_or_default();
        let y = &b[skip.saturating_sub(a.len())..];
        let i = m.min(x.len());
        buf[..i].copy_from_slice(&x[..i]);
        buf[i..m].copy_from_slice(&y[..m - i]);
    }
    if peek.is_none() {
        cb.rcvbuf.drop_front(k);
        if cb.rcvbuf.is_empty() && cb.rcvbuf.capacity() > SHRINK_MIN { cb.t_shrink = super::now_ms() + SHRINK_MS; }
        if let Some(a) = twin(n, id) { if friend(n, a) == Some(id) { room(n, a, id); if n.tcp.get(&a).is_some_and(|c| c.fin_pending) { output(n, a); } } }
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

/// close(): orphan the connection; it finishes in the background. `reset`
/// (SO_LINGER with a zero timeout): abort it instead.
pub fn close(n: &mut NetState, id: usize, reset: bool) {
    let now = super::now_ms();
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    match cb.state {
        TcpState::Closed | TcpState::Listen | TcpState::SynSent => { n.tcp.remove(&id); return; }
        TcpState::TimeWait => { time_wait(n, id); return; }
        _ => {}
    }
    // unread data: abort with RST (RFC 2525)
    if reset || !cb.rcvbuf.is_empty() { abort(n, id); return; }
    cb.orphan = true;
    if cb.state == TcpState::FinWait2 {
        // shutdown() came first and the peer already acknowledged our FIN:
        // its own may never come, and nobody is left to wait for it
        cb.t_2msl = now + sysctl::FIN_TIMEOUT.get() * 1000;
        n.tcp.kick(id);
        return;
    }
    shutdown_write(n, id);
    n.tcp.kick(id);
}

pub fn abort(n: &mut NetState, id: usize) {
    if let Some(cb) = n.tcp.remove(&id) {
        if (cb.state.synchronized() && cb.state != TcpState::TimeWait) || cb.state == TcpState::SynReceived { send_rst(n, cb.ifindex, &cb.local, &cb.remote, cb.snd_max, cb.rcv_nxt, true); }
    }
}

/// Nobody holds this connection any more and it is in TIME_WAIT: a compact
/// entry replaces the control block.
fn time_wait(n: &mut NetState, id: usize) {
    if let Some(cb) = n.tcp.remove(&id) {
        n.tcp.tw_add(tuple(&cb), TimeWait { snd_nxt: cb.snd_max, rcv_nxt: cb.rcv_nxt, ifindex: cb.ifindex, expires: 0 }, super::now_ms());
    }
}

pub fn drop_conn(n: &mut NetState, id: usize, err: i64) {
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    if cb.orphan { n.tcp.remove(&id); return; }
    if let Some(l) = cb.listener {
        // not accepted yet: accept() must not find it
        n.tcp.remove(&id);
        if let Some(ls) = n.sockets.get_mut(&l) { ls.accept_q.retain(|x| *x != id); }
        n.sockets.remove(&id);
        return;
    }
    cb.state = TcpState::Closed;
    cb.error = err;
    cb.finish();
    n.tcp.detach(id);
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

/// The listener for a new connection: a bound address wins over a wildcard;
/// listeners sharing a port with SO_REUSEPORT get connections by hash.
fn find_listener(n: &NetState, local: &SockAddr, remote: &SockAddr) -> Option<usize> {
    let score = |id: usize| -> Option<(bool, bool)> {
        let lip = n.tcp.get(&id)?.local.ip.unmap();
        let so = n.sockets.get(&id)?;
        let fam_ok = match so.domain { Domain::Inet => !local.ip.is_v6(), _ => local.ip.is_v6() || !so.v6only };
        if fam_ok && (lip.is_unspecified() || lip == local.ip) { Some((!lip.is_unspecified(), so.reuseport)) } else { None }
    };
    let mut best: Option<(usize, bool, bool)> = None;
    let mut same = 0u64;
    for id in n.tcp.listening(local.port) {
        let Some((exact, shared)) = score(id) else { continue };
        match best {
            Some((_, e, _)) if e == exact => same += 1,
            Some((_, true, _)) => {}
            _ => { best = Some((id, exact, shared)); same = 1; }
        }
    }
    let (id, exact, shared) = best?;
    if same < 2 || !shared { return Some(id); }
    let k = n.tcp.hash(&(local.port, remote.port, local.ip, remote.ip), 0) % same;
    n.tcp.listening(local.port).filter(|i| score(*i).map_or(false, |(e, _)| e == exact)).nth(k as usize)
}

/// Does this segment belong to a connection this host already has? (The
/// packet filter lets those pass. A SYN that would replace a connection in
/// TIME_WAIT is a new one.)
pub fn known(n: &NetState, dst: &IpAddr, dport: u16, src: &IpAddr, sport: u16, seg: &[u8]) -> bool {
    let t = (dport, sport, *dst, *src);
    let new = seg.get(13).map_or(true, |f| f & (SYN | ACK) == SYN);
    match n.tcp.conn(&t) {
        Some(id) => !(new && n.tcp[&id].state == TcpState::TimeWait),
        None => !new && n.tcp.tw_get(&t).is_some(),
    }
}

pub fn input(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, seg: &[u8]) {
    n.stats.tcp_in += 1;
    if pseudo_checksum(src, dst, 6, seg) != 0 { return; }
    let Some((sport, dport, s)) = parse(seg) else { return };
    let local = SockAddr { ip: *dst, port: dport };
    let remote = SockAddr { ip: *src, port: sport };
    if dst.is_multicast() || matches!(dst, IpAddr::V4(d) if n.is_bcast4(idx, d)) { return; }
    let t: Tuple = (dport, sport, *dst, *src);
    if let Some(w) = n.tcp.tw_get(&t) { if time_wait_input(n, idx, &t, &w, &local, &remote, &s) { return; } }
    let id = match n.tcp.conn(&t) {
        // the application still holds the old connection, the peer moved on
        Some(id) if n.tcp[&id].state == TcpState::TimeWait && s.flags & (SYN | ACK | RST) == SYN && gt(s.seq, n.tcp[&id].rcv_nxt) && find_listener(n, &local, &remote).is_some() => {
            drop_conn(n, id, 0);
            None
        }
        x => x,
    };
    let id = match id {
        Some(id) => id,
        None => match find_listener(n, &local, &remote) {
            Some(l) => match listen_input(n, l, idx, local, remote, &s) { Some(id) => id, None => return },
            None => {
                if s.flags & RST == 0 { refuse(n, idx, &local, &remote, &s); }
                return;
            }
        },
    };
    conn_input(n, id, &s);
    n.tcp.kick(id);
}

/// RST for a segment no connection wants (RFC 793 p.36).
fn refuse(n: &mut NetState, idx: u32, local: &SockAddr, remote: &SockAddr, s: &Seg) {
    if s.flags & ACK != 0 { send_rst(n, idx, local, remote, s.ack, 0, false); }
    else { send_rst(n, idx, local, remote, 0, s.seq.wrapping_add(s.data.len() as u32 + if s.flags & SYN != 0 { 1 } else { 0 } + if s.flags & FIN != 0 { 1 } else { 0 }), true); }
}

/// A segment for a connection in TIME_WAIT. False: the entry is gone and the
/// SYN opens a new connection (a client that reuses its port within 30 s;
/// RFC 1122 4.2.2.13).
fn time_wait_input(n: &mut NetState, idx: u32, t: &Tuple, w: &TimeWait, local: &SockAddr, remote: &SockAddr, s: &Seg) -> bool {
    if s.flags & RST != 0 {
        if s.seq == w.rcv_nxt { n.tcp.tw_remove(t); }
        return true;
    }
    if s.flags & (SYN | ACK) == SYN && gt(s.seq, w.rcv_nxt) { n.tcp.tw_remove(t); return false; }
    if s.flags & FIN != 0 { n.tcp.tw_restart(t, super::now_ms()); }
    // an old SYN gets this ACK too: the peer answers with an RST, which
    // clears the entry, and its next SYN gets through
    if s.flags & (FIN | SYN) != 0 || !s.data.is_empty() || s.seq != w.rcv_nxt { send_segment(n, local, remote, scope(idx, remote), w.snd_nxt, w.rcv_nxt, ACK, 65535, &[], &[]); }
    true
}

fn conn_input(n: &mut NetState, id: usize, s: &Seg) {
    let now = super::now_ms();
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    match cb.state {
        TcpState::Closed | TcpState::Listen => return,
        TcpState::SynSent => { synsent_input(n, id, s); return; }
        _ => {}
    }
    cb.last_rcv = now;
    cb.keep_probes = 0;
    cb.probes = 0;
    if cb.keepalive { cb.t_keep = now + cb.keep.idle(); }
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
        if s.flags & RST != 0 { if s.seq == cb.rcv_nxt { drop_conn(n, id, 0); } return; }
        if s.flags & FIN != 0 { cb.t_2msl = now + MSL2; }
        if len != 0 || s.seq != cb.rcv_nxt { send_ack(n, id); }
        return;
    }
    // (retransmitted data is always answered: its ACK was lost)
    let challenge = |cb: &mut TcpCb| { let ok = len > 1 || now >= cb.t_challenge; if ok { cb.t_challenge = now + CHALLENGE_MS; cb.acknow = true; } ok };
    if !acceptable {
        if s.flags & RST == 0 && challenge(cb) { output(n, id); }
        return;
    }
    if s.flags & RST != 0 {
        // only the exact sequence number resets: any other in the window may
        // be a guess (RFC 5961); the real peer repeats it after our ACK
        if s.seq != cb.rcv_nxt { if challenge(cb) { output(n, id); } return; }
        let st = cb.state;
        let err = if st == TcpState::SynReceived { ECONNREFUSED } else if matches!(st, TcpState::Closing | TcpState::LastAck) { 0 } else { ECONNRESET };
        drop_conn(n, id, err);
        return;
    }
    if s.flags & SYN != 0 {
        // SYN in window in a synchronized state: challenge ACK (RFC 5961)
        if challenge(cb) { output(n, id); }
        return;
    }
    if s.flags & ACK == 0 { return; }
    if !s.data.is_empty() && cb.orphan && gt(s.seq.wrapping_add(s.data.len() as u32), cb.rcv_nxt) {
        // new data after close(): nobody will read it, and the peer must know
        // (it would fill the window and wait)
        abort(n, id);
        return;
    }

    // ---------------------------------------------------------- ACK processing
    if cb.state == TcpState::SynReceived {
        if lt(cb.snd_una, s.ack) && le(s.ack, cb.snd_max) {
            let child_of = cb.listener;
            if let Some(l) = child_of {
                // accept queue full: ignore the ACK. Our SYN-ACK is repeated and
                // the peer's data too, so the connection completes when the
                // server catches up
                if n.sockets.get(&l).map_or(true, |ls| ls.accept_q.len() > ls.backlog) { return; }
                n.tcp.half_done(l, id);
            }
            let cb = n.tcp.get_mut(&id).unwrap();
            cb.state = TcpState::Established;
            cb.snd_wnd = (s.win as u32) << cb.snd_scale;
            cb.max_sndwnd = cb.snd_wnd;
            cb.snd_wl1 = s.seq; cb.snd_wl2 = s.ack;
            cb.snd_una = s.ack;
            cb.t_rexmt = 0;
            cb.rxtshift = 0;
            cb.cwnd = (cb.mss * 10).min(14600).max(2 * cb.mss);
            if let Some(l) = child_of {
                n.stats.tcp_accepts += 1;
                if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Connected; }
                if let Some(ls) = n.sockets.get_mut(&l) { ls.accept_q.push_back(id); }
            } else if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Connected; }
        } else {
            let (l, r, x) = (cb.local, cb.remote, cb.ifindex);
            send_rst(n, x, &l, &r, s.ack, 0, false);
            return;
        }
    }
    let cb = n.tcp.get_mut(&id).unwrap();
    if gt(s.ack, cb.snd_max) { if now >= cb.t_challenge { cb.t_challenge = now + CHALLENGE_MS; cb.acknow = true; output(n, id); } return; }
    let win = (s.win as u32) << cb.snd_scale;
    if le(s.ack, cb.snd_una) {
        // duplicate ACK?
        if s.ack == cb.snd_una && s.data.is_empty() && s.flags & FIN == 0 && win == cb.snd_wnd && cb.snd_max != cb.snd_una && cb.t_rexmt != 0 {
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
                return finish_ack(n, id, s, win, now);
            }
        } else if cb.cwnd < cb.ssthresh {
            cb.cwnd = cb.cwnd.saturating_add(acked.min(cb.mss)); // slow start (RFC 3465, L=1)
        } else {
            cb.cwnd = cb.cwnd.saturating_add((cb.mss * cb.mss / cb.cwnd.max(1)).max(1)); // congestion avoidance
        }
        cb.dupacks = 0;
        let data_acked = (acked as usize).min(cb.sndbuf.len());
        cb.sndbuf.drain(..data_acked);
        if cb.sndbuf.is_empty() && cb.sndbuf.capacity() > SHRINK_MIN { cb.t_shrink = now + SHRINK_MS; }
        cb.snd_una = s.ack;
        if lt(cb.snd_nxt, cb.snd_una) { cb.snd_nxt = cb.snd_una; }
        cb.rxtshift = 0;
        cb.t_rexmt = if cb.snd_una == cb.snd_max { 0 } else { now + cb.rto };
    }
    finish_ack(n, id, s, win, now)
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
        TcpState::FinWait1 if fin_acked => { cb.state = TcpState::FinWait2; if cb.orphan { cb.t_2msl = now + sysctl::FIN_TIMEOUT.get() * 1000; } }
        TcpState::Closing if fin_acked => { cb.state = TcpState::TimeWait; cb.t_2msl = now + MSL2; cb.t_rexmt = 0; }
        TcpState::LastAck if fin_acked => { drop_conn(n, id, 0); return; }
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
        let room = (cb.rcv_wnd() as usize).saturating_sub(seq.wrapping_sub(cb.rcv_nxt) as usize);
        if data.len() > room { data = &data[..room]; }
        // not all of it was new and fits: say what we have. The peer probes a
        // closed window with one byte and gives up when nobody answers
        if data.len() < s.data.len() { cb.acknow = true; }
        if !data.is_empty() {
            if seq == cb.rcv_nxt {
                // (no memory: as if it had been lost on the way)
                if !cb.rcvbuf.extend(data) { return; }
                cb.rcv_nxt = cb.rcv_nxt.wrapping_add(data.len() as u32);
                // pull in contiguous out-of-order segments
                // (the lowest in sequence space: the numbers may wrap)
                while let Some(k) = cb.ooo.keys().copied().min_by_key(|k| k.wrapping_sub(cb.rcv_nxt) as i32) {
                    if gt(k, cb.rcv_nxt) { break; }
                    let v = cb.ooo.remove(&k).unwrap();
                    let skip = cb.rcv_nxt.wrapping_sub(k) as usize;
                    if skip < v.len() { if !cb.rcvbuf.extend(&v[skip..]) { break; } cb.rcv_nxt = cb.rcv_nxt.wrapping_add((v.len() - skip) as u32); }
                }
                if !cb.ooo.is_empty() || cb.t_delack != 0 || s.flags & PSH != 0 && data.len() < cb.mss as usize / 2 { cb.acknow = true; }
                else { cb.t_delack = now + DELACK_MS; }
            } else {
                let held: usize = cb.ooo.values().map(|v| v.len()).sum();
                if cb.ooo.len() < 256 && held + data.len() <= cb.rcvcap { cb.ooo.entry(seq).or_insert_with(|| data.to_vec()); }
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
    // TIME_WAIT of a closed socket needs only a few bytes
    if n.tcp.get(&id).map_or(false, |cb| cb.state == TcpState::TimeWait) {
        if n.tcp[&id].orphan { time_wait(n, id); } else if let Some(cb) = n.tcp.get_mut(&id) { let t = cb.t_2msl; cb.finish(); cb.t_2msl = t; }
    }
}

/// A segment for a listener. Returns the new connection when the segment
/// completes a SYN cookie and must be processed further.
fn listen_input(n: &mut NetState, lid: usize, idx: u32, local: SockAddr, remote: SockAddr, s: &Seg) -> Option<usize> {
    if s.flags & RST != 0 { return None; }
    let now = super::now_ms();
    let t: Tuple = (local.port, remote.port, local.ip, remote.ip);
    let (backlog, qlen) = n.sockets.get(&lid).map(|so| (so.backlog, so.accept_q.len()))?;
    if s.flags & ACK != 0 {
        let mss = if s.flags & SYN == 0 { n.tcp.cookie_ok(&t, s.seq.wrapping_sub(1), s.ack.wrapping_sub(1), now) } else { None };
        let Some(mss) = mss else { refuse(n, idx, &local, &remote, s); return None };
        if qlen > backlog { return None; }
        let iss = s.ack.wrapping_sub(1);
        let id = new_child(n, lid, idx, local, remote, iss, s.seq.wrapping_sub(1), Some(mss as u16), None)?;
        let cb = n.tcp.get_mut(&id)?;
        cb.snd_nxt = s.ack;
        cb.snd_max = s.ack;
        return Some(id);
    }
    if s.flags & SYN == 0 { return None; }
    // the server is behind with accept(): drop, the client will retry
    if qlen > backlog { return None; }
    if n.tcp.half_open(lid) >= backlog.max(16) {
        // Too many unfinished handshakes, most likely a flood of forged SYNs.
        // Answer without keeping anything: the sequence number is a cookie
        // that a real client brings back in its ACK (it only loses window
        // scaling), so the flood cannot lock anybody out.
        if now >= n.tcp.flood_log { n.tcp.flood_log = now + 60_000; crate::klog!("tcp: possible SYN flood on port {}: sending cookies", local.port); }
        let ours = mss_for(n, &remote.ip);
        let c = n.tcp.cookie(&t, s.seq, s.mss.map_or(536, |m| m as u32).min(ours), now);
        n.tcp.cookies_until = now + 128_000;
        send_segment(n, &local, &remote, scope(idx, &remote), c, s.seq.wrapping_add(1), SYN | ACK, 65535, &syn_options(ours, false), &[]);
        return None;
    }
    let iss = n.tcp.isn(&t, now);
    let id = new_child(n, lid, idx, local, remote, iss, s.seq, s.mss, s.ws)?;
    n.tcp.get_mut(&id)?.snd_wnd = s.win as u32;
    output(n, id);
    None
}

/// Socket and control block of an incoming connection (in SYN_RCVD, not yet
/// visible to accept). Like on Linux it inherits the listener's options.
fn new_child(n: &mut NetState, lid: usize, idx: u32, local: SockAddr, remote: SockAddr, iss: u32, irs: u32, mss: Option<u16>, ws: Option<u8>) -> Option<usize> {
    let l = n.sockets.get(&lid)?;
    let (domain, uid, v6, o) = (l.domain, l.uid, l.domain == Domain::Inet6, l.tcp_options());
    let keep = (l.reuseaddr, l.reuseport, l.v6only, l.nodelay, l.keepalive, l.keep, l.linger, l.rcvbuf, l.sndbuf, l.tcp_bufs);
    let cid = n.new_socket(domain, super::socket::SOCK_STREAM, 6, uid);
    let so = n.sockets.get_mut(&cid)?;
    (so.reuseaddr, so.reuseport, so.v6only, so.nodelay, so.keepalive, so.keep, so.linger, so.rcvbuf, so.sndbuf, so.tcp_bufs) = keep;
    let map = |a: SockAddr| SockAddr { ip: if v6 { a.ip.mapped() } else { a.ip }, port: a.port };
    so.local = map(local); so.remote = map(remote); so.connected = true; so.bound = true; so.state = SoState::Connecting; so.listen_parent = Some(lid);
    let ours = mss_for(n, &remote.ip);
    let mut cb = TcpCb::new(local, remote, iss, o);
    cb.state = TcpState::SynReceived;
    cb.ifindex = scope(idx, &remote);
    cb.irs = irs;
    cb.rcv_nxt = irs.wrapping_add(1);
    cb.mss = mss.map_or(536, |m| m as u32).min(ours).max(64);
    if let Some(ws) = ws { cb.ws_ok = true; cb.snd_scale = ws; cb.rcv_scale = RCV_SCALE; }
    cb.listener = Some(lid);
    cb.rcv_adv = cb.rcv_nxt;
    n.tcp.insert(cid, cb);
    Some(cid)
}

fn synsent_input(n: &mut NetState, id: usize, s: &Seg) {
    let ours = n.tcp[&id].our_mss(n);
    let cb = n.tcp.get_mut(&id).unwrap();
    if s.flags & ACK != 0 && (le(s.ack, cb.iss) || gt(s.ack, cb.snd_max)) {
        if s.flags & RST == 0 { let (l, r) = (cb.local, cb.remote); send_rst(n, 0, &l, &r, s.ack, 0, false); }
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
    n.tcp.tw_expire(now);
    // each is queued again for a later time, so this ends
    while let Some(id) = n.tcp.pop_due(now) {
        run_timers(n, id, now);
        n.tcp.kick(id);
        crate::proc::tell(crate::proc::thing::NET);
    }
}

fn run_timers(n: &mut NetState, id: usize, now: u64) {
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    if cb.t_2msl != 0 && now >= cb.t_2msl {
        cb.t_2msl = 0;
        if cb.state == TcpState::TimeWait || cb.orphan { drop_conn(n, id, 0); return; }
    }
    if cb.t_shrink != 0 && now >= cb.t_shrink {
        // VecDeque never gives memory back by itself: without this every idle
        // keep-alive connection would hold its largest response
        cb.t_shrink = 0;
        if cb.sndbuf.is_empty() { cb.sndbuf = VecDeque::new(); }
        if cb.rcvbuf.is_empty() { cb.rcvbuf = Ring::new(); }
    }
    if cb.t_delack != 0 && now >= cb.t_delack { cb.t_delack = 0; cb.acknow = true; output(n, id); }
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    if cb.t_cork != 0 && now >= cb.t_cork {
        // held back long enough: out with it
        cb.t_cork = 0;
        let kept = core::mem::take(&mut cb.cork); cb.more = false;
        output(n, id);
        if let Some(cb) = n.tcp.get_mut(&id) { cb.cork = kept; }
    }
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    if cb.t_rexmt != 0 && now >= cb.t_rexmt {
        if cb.state.synchronized() && cb.snd_wnd == 0 && !cb.sndbuf.is_empty() {
            // the peer took back its window: that is not loss, and must not
            // end the connection after a dozen silent timeouts
            cb.persist = 0; cb.probes = 0;
            cb.start_persist(now);
            return;
        }
        cb.rxtshift += 1;
        let limit = match cb.state { TcpState::SynSent => MAX_SYN_RXT, TcpState::SynReceived => MAX_SYNACK_RXT, _ if cb.orphan => MAX_ORPHAN_RXT, _ => MAX_RXT };
        if cb.rxtshift > limit { drop_conn(n, id, ETIMEDOUT); return; }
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
        return;
    }
    if cb.t_persist != 0 && now >= cb.t_persist {
        let near = friend(n, id).is_some();
        let cb = n.tcp.get_mut(&id).unwrap();
        if cb.snd_wnd != 0 || cb.sndbuf.is_empty() { cb.t_persist = 0; output(n, id); return; }
        // zero window probe: one byte, further and further apart. A peer that
        // answers may keep its window closed as long as it likes; one that
        // does not is gone, and nobody waits for an orphan
        if cb.probes >= MAX_RXT || cb.orphan && cb.persist >= MAX_ORPHAN_RXT { let o = cb.orphan; if o { abort(n, id); } else { drop_conn(n, id, ETIMEDOUT); } return; }
        cb.persist += 1;
        cb.t_persist = now + (cb.rto.max(500) << cb.persist.min(7)).min(RTO_MAX);
        // (one of this machine is there, and says itself when it has room)
        if near { return; }
        cb.probes += 1;
        let b = [cb.sndbuf[0]];
        // the byte counts as sent: a peer that has room again acknowledges it
        if cb.snd_max == cb.snd_una { cb.snd_max = cb.snd_una.wrapping_add(1); }
        let (l, r, seq, ack, x, w) = (cb.local, cb.remote, cb.snd_una, cb.rcv_nxt, cb.ifindex, cb.win_field());
        send_segment(n, &l, &r, x, seq, ack, ACK, w, &[], &b);
        return;
    }
    if cb.t_keep != 0 && now >= cb.t_keep {
        let alive = matches!(cb.state, TcpState::Established | TcpState::CloseWait | TcpState::FinWait1 | TcpState::FinWait2);
        if !cb.keepalive || cb.state == TcpState::Closed { cb.t_keep = 0; return; }
        if !alive || cb.t_rexmt != 0 || cb.t_persist != 0 { cb.t_keep = now + cb.keep.idle(); return; } // other timers watch the peer
        cb.keep_probes += 1;
        if cb.keep_probes > cb.keep.count() { drop_conn(n, id, ETIMEDOUT); return; }
        cb.t_keep = now + cb.keep.intvl();
        let (l, r, x, seq, ack, w) = (cb.local, cb.remote, cb.ifindex, cb.snd_una.wrapping_sub(1), cb.rcv_nxt, cb.win_field());
        send_segment(n, &l, &r, x, seq, ack, ACK, w, &[], &[]);
    }
}

pub fn set_keepalive(n: &mut NetState, id: usize, on: bool, keep: Keep) {
    let now = super::now_ms();
    if let Some(cb) = n.tcp.get_mut(&id) {
        cb.keepalive = on;
        cb.keep = keep;
        cb.keep_probes = 0;
        cb.t_keep = if on && cb.state != TcpState::Listen { now + keep.idle() } else { 0 };
    }
    n.tcp.kick(id);
}

/// ICMPv6 "packet too big": routers do not fragment IPv6, so the connection
/// must use smaller segments or it stalls. `seq` is the one quoted in the
/// error (a forged error has to guess it).
pub fn path_mtu(n: &mut NetState, t: &Tuple, seq: u32, mtu: u32) {
    let Some(id) = n.tcp.conn(t) else { return };
    let Some(cb) = n.tcp.get_mut(&id) else { return };
    let mss = mtu.max(1280) - 60;
    if mss >= cb.mss || !cb.state.synchronized() || lt(seq, cb.snd_una) || ge(seq, cb.snd_max) { return; }
    cb.mss = mss;
    cb.cwnd = cb.cwnd.max(2 * mss);
    cb.snd_nxt = cb.snd_una;
    cb.rtt_t = 0;
    output(n, id);
}
