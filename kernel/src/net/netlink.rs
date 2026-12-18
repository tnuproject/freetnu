//! A small NETLINK_ROUTE implementation: link and address dumps
//! (RTM_GETLINK / RTM_GETADDR / RTM_GETROUTE), enough for musl/glibc
//! getifaddrs(), if_nameindex() and `ip addr`/`ip route` listings.
use super::socket::EINVAL;
use super::NetState;
use alloc::vec::Vec;

const NLMSG_DONE: u16 = 3;
const NLMSG_ERROR: u16 = 2;
const RTM_NEWLINK: u16 = 16;
const RTM_GETLINK: u16 = 18;
const RTM_NEWADDR: u16 = 20;
const RTM_GETADDR: u16 = 22;
const RTM_NEWROUTE: u16 = 24;
const RTM_GETROUTE: u16 = 26;
const NLM_F_MULTI: u16 = 2;

fn align4(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }

fn attr(v: &mut Vec<u8>, ty: u16, data: &[u8]) {
    v.extend_from_slice(&((4 + data.len()) as u16).to_le_bytes());
    v.extend_from_slice(&ty.to_le_bytes());
    v.extend_from_slice(data);
    align4(v);
}

fn msg(ty: u16, flags: u16, seq: u32, pid: u32, body: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(16 + body.len());
    m.extend_from_slice(&((16 + body.len()) as u32).to_le_bytes());
    m.extend_from_slice(&ty.to_le_bytes());
    m.extend_from_slice(&flags.to_le_bytes());
    m.extend_from_slice(&seq.to_le_bytes());
    m.extend_from_slice(&pid.to_le_bytes());
    m.extend_from_slice(body);
    align4(&mut m);
    m
}

pub fn request(n: &mut NetState, id: usize, data: &[u8]) -> Result<i64, i64> {
    if data.len() < 16 { return Err(EINVAL); }
    let ty = u16::from_le_bytes([data[4], data[5]]);
    let seq = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let pid = n.sockets.get(&id).map(|s| s.pid).unwrap_or(0);
    let mut out = Vec::new();
    match ty {
        RTM_GETLINK => {
            for i in &n.ifs {
                let mut b = Vec::new();
                b.extend_from_slice(&[0, 0]); // family, pad
                let hw: u16 = if i.kind == super::iface::IfKind::Loopback { 772 } else { 1 };
                b.extend_from_slice(&hw.to_le_bytes());
                b.extend_from_slice(&(i.index as i32).to_le_bytes());
                let mut fl = i.flags & 0xffff;
                if i.flags & super::iface::IFF_UP != 0 { fl |= super::iface::IFF_RUNNING; }
                b.extend_from_slice(&fl.to_le_bytes());
                b.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
                let mut name = i.name.as_bytes().to_vec(); name.push(0);
                attr(&mut b, 3, &name); // IFLA_IFNAME
                attr(&mut b, 4, &(i.mtu as u32).to_le_bytes()); // IFLA_MTU
                attr(&mut b, 1, &i.mac); // IFLA_ADDRESS
                attr(&mut b, 2, &if i.kind == super::iface::IfKind::Loopback { [0u8; 6] } else { [0xff; 6] }); // IFLA_BROADCAST
                let st = &i.stats;
                let mut stats = [0u8; 96]; // rtnl_link_stats (u32 fields)
                let f = [st.ipackets, st.opackets, st.ibytes, st.obytes, st.ierrors, st.oerrors, st.idrops, st.odrops];
                for (k, v) in f.iter().enumerate() { stats[k * 4..k * 4 + 4].copy_from_slice(&(*v as u32).to_le_bytes()); }
                attr(&mut b, 7, &stats); // IFLA_STATS
                out.extend(msg(RTM_NEWLINK, NLM_F_MULTI, seq, pid, &b));
            }
        }
        RTM_GETADDR => {
            for i in &n.ifs {
                for a in &i.v4 {
                    let mut b = alloc::vec![2u8, a.prefix, 0x80, 0];
                    b.extend_from_slice(&i.index.to_le_bytes());
                    attr(&mut b, 1, &a.addr); attr(&mut b, 2, &a.addr); // IFA_ADDRESS, IFA_LOCAL
                    if i.kind != super::iface::IfKind::Loopback { attr(&mut b, 4, &a.broadcast); }
                    let mut name = i.name.as_bytes().to_vec(); name.push(0);
                    attr(&mut b, 3, &name);
                    out.extend(msg(RTM_NEWADDR, NLM_F_MULTI, seq, pid, &b));
                }
                for a in &i.v6 {
                    let scope = if a.addr[0] == 0xfe && a.addr[1] & 0xc0 == 0x80 { 253 } else if a.addr == super::addr::LOOPBACK6 { 254 } else { 0 };
                    let mut b = alloc::vec![10u8, a.prefix, 0x80, scope];
                    b.extend_from_slice(&i.index.to_le_bytes());
                    attr(&mut b, 1, &a.addr);
                    out.extend(msg(RTM_NEWADDR, NLM_F_MULTI, seq, pid, &b));
                }
            }
        }
        RTM_GETROUTE => {
            for r in &n.routes.v4 {
                let mut b = alloc::vec![2u8, r.prefix, 0, 0, 254, 3, 0, 1]; // family, dst_len, src_len, tos, table main, proto boot, scope, type unicast
                b.extend_from_slice(&0u32.to_le_bytes());
                if r.prefix > 0 { attr(&mut b, 1, &r.dst); }
                if let Some(g) = r.gateway { attr(&mut b, 5, &g); }
                attr(&mut b, 4, &r.ifindex.to_le_bytes());
                attr(&mut b, 6, &r.metric.to_le_bytes());
                out.extend(msg(RTM_NEWROUTE, NLM_F_MULTI, seq, pid, &b));
            }
        }
        _ => {
            // ack with an error message (EOPNOTSUPP)
            let mut b = (-95i32).to_le_bytes().to_vec();
            b.extend_from_slice(&data[..16]);
            let m = msg(NLMSG_ERROR, 0, seq, pid, &b);
            if let Some(s) = n.sockets.get_mut(&id) { s.nl_reply.push_back(m); }
            return Ok(data.len() as i64);
        }
    }
    let done = msg(NLMSG_DONE, NLM_F_MULTI, seq, pid, &0i32.to_le_bytes());
    if let Some(s) = n.sockets.get_mut(&id) {
        // deliver as one datagram per message batch, like Linux does for dumps
        if !out.is_empty() { s.nl_reply.push_back(out); }
        s.nl_reply.push_back(done);
    }
    Ok(data.len() as i64)
}
