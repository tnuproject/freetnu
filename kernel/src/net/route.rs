//! Routing tables (radix-tree semantics with longest prefix match, kept as
//! small sorted vectors).
use super::addr;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct Route4 { pub dst: [u8; 4], pub prefix: u8, pub gateway: Option<[u8; 4]>, pub ifindex: u32, pub metric: u32 }

#[derive(Clone, Copy)]
pub struct Route6 { pub dst: [u8; 16], pub prefix: u8, pub gateway: Option<[u8; 16]>, pub ifindex: u32, pub metric: u32, pub expires: u64 }

pub struct Table { pub v4: Vec<Route4>, pub v6: Vec<Route6> }

impl Table {
    pub fn new() -> Self { Table { v4: Vec::new(), v6: Vec::new() } }

    pub fn add4(&mut self, dst: [u8; 4], prefix: u8, gateway: Option<[u8; 4]>, ifindex: u32, metric: u32) {
        let dst = (u32::from_be_bytes(dst) & u32::from_be_bytes(addr::mask4(prefix))).to_be_bytes();
        self.v4.retain(|r| !(r.dst == dst && r.prefix == prefix && r.gateway == gateway && r.ifindex == ifindex));
        self.v4.push(Route4 { dst, prefix, gateway, ifindex, metric });
        self.v4.sort_by(|a, b| b.prefix.cmp(&a.prefix).then(a.metric.cmp(&b.metric)));
    }

    pub fn del4(&mut self, dst: [u8; 4], prefix: u8, ifindex: u32) -> bool {
        let before = self.v4.len();
        self.v4.retain(|r| !(r.dst == dst && r.prefix == prefix && (ifindex == 0 || r.ifindex == ifindex)));
        before != self.v4.len()
    }

    pub fn lookup4(&self, dst: &[u8; 4]) -> Option<Route4> {
        self.v4.iter().find(|r| addr::match4(&r.dst, dst, r.prefix)).copied()
    }

    pub fn add6(&mut self, dst: [u8; 16], prefix: u8, gateway: Option<[u8; 16]>, ifindex: u32, metric: u32) {
        self.v6.retain(|r| !(r.dst == dst && r.prefix == prefix && r.gateway == gateway && r.ifindex == ifindex));
        self.v6.push(Route6 { dst, prefix, gateway, ifindex, metric, expires: 0 });
        self.v6.sort_by(|a, b| b.prefix.cmp(&a.prefix).then(a.metric.cmp(&b.metric)));
    }

    pub fn del6(&mut self, dst: [u8; 16], prefix: u8, ifindex: u32) -> bool {
        let before = self.v6.len();
        self.v6.retain(|r| !(r.dst == dst && r.prefix == prefix && (ifindex == 0 || r.ifindex == ifindex)));
        before != self.v6.len()
    }

    pub fn lookup6(&self, dst: &[u8; 16]) -> Option<Route6> {
        self.v6.iter().find(|r| addr::match6(&r.dst, dst, r.prefix)).copied()
    }
}
