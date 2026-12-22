//! Firewall rules: syntax, matching and printing.
//!
//! One source file for both sides: the kernel's packet filter (filter.rs)
//! and `tnufw` (userland/src/lib.rs includes this file as `tnu::fwrule`), so a
//! rule the tool accepts is a rule the kernel accepts. Only `core` and
//! `alloc`; tests/fwrule_test.rs runs it on the build host.
//!
//!     default in accept|drop
//!     allow|deny in tcp|udp|icmp|any [PORT[-PORT]] [from CIDR] [on IFACE]
//!
//! `#` starts a comment. The first rule that matches decides, then the
//! default. A set without a `default` line accepts.
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Every new flow walks the list, so its length is bounded.
pub const MAX_RULES: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Proto { Tcp, Udp, Icmp, Any }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cidr { pub net: IpAddr, pub len: u8 }

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rule {
    pub allow: bool,
    pub proto: Proto,
    pub ports: Option<(u16, u16)>,
    pub from: Option<Cidr>,
    pub on: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line { Default(bool), Rule(Rule) }

/// What the rules look at in a packet. `proto` is the IP protocol number;
/// `port` the destination port (TCP and UDP only).
#[derive(Clone, Copy)]
pub struct Packet<'a> { pub proto: u8, pub port: Option<u16>, pub src: IpAddr, pub iface: &'a str }

fn mask(ip: IpAddr, len: u8) -> IpAddr {
    match ip {
        IpAddr::V4(a) => IpAddr::V4(Ipv4Addr::from(u32::from(a) & if len == 0 { 0 } else { u32::MAX << (32 - len as u32) })),
        IpAddr::V6(a) => IpAddr::V6(Ipv6Addr::from(u128::from(a) & if len == 0 { 0 } else { u128::MAX << (128 - len as u32) })),
    }
}

/// Decimal digits only: "+5" and "" are not numbers here.
fn number(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 5 || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
    s.parse().ok()
}

impl Cidr {
    pub fn parse(s: &str) -> Result<Cidr, &'static str> {
        let (a, l) = match s.split_once('/') { Some((a, l)) => (a, Some(l)), None => (s, None) };
        let ip: IpAddr = a.parse().map_err(|_| "invalid address")?;
        let max = if ip.is_ipv4() { 32 } else { 128 };
        let len = match l { Some(l) => number(l).filter(|n| *n <= max).ok_or("invalid prefix length")?, None => max } as u8;
        // host bits are cleared, so the set reads back in one form
        Ok(Cidr { net: mask(ip, len), len })
    }
    pub fn contains(&self, ip: IpAddr) -> bool { self.net.is_ipv4() == ip.is_ipv4() && mask(ip, self.len) == self.net }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}/{}", self.net, self.len) }
}

pub fn parse_ports(s: &str) -> Result<(u16, u16), &'static str> {
    let port = |s: &str| number(s).filter(|n| (1..=65535).contains(n)).map(|n| n as u16).ok_or("invalid port");
    let (a, b) = match s.split_once('-') { Some((a, b)) => (port(a)?, port(b)?), None => { let p = port(s)?; (p, p) } };
    if a > b { return Err("port range is backwards"); }
    Ok((a, b))
}

impl Rule {
    /// The words after `allow in` / `deny in`.
    pub fn parse(allow: bool, words: &[&str]) -> Result<Rule, &'static str> {
        let mut it = words.iter().copied().peekable();
        let proto = match it.next() {
            Some("tcp") => Proto::Tcp, Some("udp") => Proto::Udp, Some("icmp") => Proto::Icmp, Some("any") => Proto::Any,
            Some(_) => return Err("unknown protocol (tcp, udp, icmp or any)"),
            None => return Err("protocol missing"),
        };
        let mut r = Rule { allow, proto, ports: None, from: None, on: None };
        if let Some(w) = it.peek() {
            if !matches!(*w, "from" | "on") {
                r.ports = Some(parse_ports(w)?);
                if proto == Proto::Icmp { return Err("icmp has no ports"); }
                it.next();
            }
        }
        while let Some(w) = it.next() {
            match w {
                "from" if r.from.is_none() => r.from = Some(Cidr::parse(it.next().ok_or("address missing after 'from'")?)?),
                "on" if r.on.is_none() => {
                    let name = it.next().ok_or("interface missing after 'on'")?;
                    if name.len() > 15 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) { return Err("invalid interface name"); }
                    r.on = Some(String::from(name));
                }
                _ => return Err("unexpected word"),
            }
        }
        Ok(r)
    }

    pub fn matches(&self, p: &Packet) -> bool {
        let proto = match self.proto { Proto::Any => true, Proto::Tcp => p.proto == 6, Proto::Udp => p.proto == 17, Proto::Icmp => p.proto == if p.src.is_ipv4() { 1 } else { 58 } };
        proto
            && self.ports.map_or(true, |(a, b)| p.port.map_or(false, |q| a <= q && q <= b))
            && self.from.as_ref().map_or(true, |c| c.contains(p.src))
            && self.on.as_ref().map_or(true, |i| i == p.iface)
    }

    /// The same packets, whatever the verdict.
    pub fn same_match(&self, o: &Rule) -> bool { self.proto == o.proto && self.ports == o.ports && self.from == o.from && self.on == o.on }

    /// Is there a packet both rules match?
    pub fn overlaps(&self, o: &Rule) -> bool {
        let proto = self.proto == o.proto || self.proto == Proto::Any && !(self.ports.is_some() && o.proto == Proto::Icmp)
            || o.proto == Proto::Any && !(o.ports.is_some() && self.proto == Proto::Icmp);
        let ports = match (self.ports, o.ports) { (Some(a), Some(b)) => a.0 <= b.1 && b.0 <= a.1, _ => true };
        let from = match (&self.from, &o.from) { (Some(a), Some(b)) => a.contains(b.net) && a.len <= b.len || b.contains(a.net) && b.len <= a.len, _ => true };
        let on = match (&self.on, &o.on) { (Some(a), Some(b)) => a == b, _ => true };
        proto && ports && from && on
    }

    /// How narrow the rule is: source first, then interface, ports, protocol.
    pub fn specificity(&self) -> (u32, bool, u32, bool) {
        let from = self.from.map_or(0, |c| if c.net.is_ipv4() { c.len as u32 * 4 } else { c.len as u32 });
        (from, self.on.is_some(), self.ports.map_or(0, |(a, b)| 65536 - (b - a) as u32), self.proto != Proto::Any)
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let p = match self.proto { Proto::Tcp => "tcp", Proto::Udp => "udp", Proto::Icmp => "icmp", Proto::Any => "any" };
        write!(f, "{} in {}", if self.allow { "allow" } else { "deny" }, p)?;
        match self.ports { Some((a, b)) if a == b => write!(f, " {}", a)?, Some((a, b)) => write!(f, " {}-{}", a, b)?, None => {} }
        if let Some(c) = &self.from { write!(f, " from {}", c)?; }
        if let Some(i) = &self.on { write!(f, " on {}", i)?; }
        Ok(())
    }
}

/// One line; `None` for blank lines and comments.
pub fn parse_line(line: &str) -> Result<Option<Line>, &'static str> {
    let w: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
    match w[..] {
        [] => Ok(None),
        ["default", "in", "accept"] => Ok(Some(Line::Default(true))),
        ["default", "in", "drop"] => Ok(Some(Line::Default(false))),
        ["default", ..] => Err("expected 'default in accept' or 'default in drop'"),
        ["allow", "in", ref rest @ ..] => Rule::parse(true, rest).map(|r| Some(Line::Rule(r))),
        ["deny", "in", ref rest @ ..] => Rule::parse(false, rest).map(|r| Some(Line::Rule(r))),
        ["allow" | "deny", ..] => Err("expected 'in' (only incoming packets are filtered)"),
        _ => Err("expected 'allow', 'deny' or 'default'"),
    }
}

#[derive(Clone, Default, Debug)]
pub struct RuleSet { pub accept: Option<bool>, pub rules: Vec<Rule> }

impl RuleSet {
    /// The whole text or nothing: the first bad line (its number, from 1)
    /// rejects the set.
    pub fn parse(text: &str) -> Result<RuleSet, (usize, &'static str)> {
        let mut s = RuleSet::default();
        for (i, l) in text.lines().enumerate() {
            match parse_line(l).map_err(|e| (i + 1, e))? {
                None => {}
                Some(Line::Default(a)) => { if s.accept.replace(a).is_some() { return Err((i + 1, "second 'default' line")); } }
                Some(Line::Rule(r)) => { if s.rules.len() == MAX_RULES { return Err((i + 1, "too many rules")); } s.rules.push(r); }
            }
        }
        Ok(s)
    }

    /// Verdict for a new flow: the rule that decided (None: the default).
    pub fn judge(&self, p: &Packet) -> (Option<usize>, bool) {
        match self.rules.iter().position(|r| r.matches(p)) { Some(i) => (Some(i), self.rules[i].allow), None => (None, self.accept.unwrap_or(true)) }
    }
}
