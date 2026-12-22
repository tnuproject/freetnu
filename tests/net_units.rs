//! Unit tests of the pure parts of the network code (firewall rules and
//! fragment reassembly), run on the build host:
//!
//!     rustc --edition 2021 --test tests/net_units.rs -o build/net_units && build/net_units
#![allow(dead_code)]
extern crate alloc;

#[path = "../kernel/src/net"]
mod net {
    pub mod addr;
    pub mod frag;
    pub mod fwrule;
}
use net::{addr::IpAddr, frag::*, fwrule::*};

fn pkt<'a>(proto: u8, port: u16, src: &str, iface: &'a str) -> Packet<'a> {
    Packet { proto, port: if proto == 6 || proto == 17 { Some(port) } else { None }, src: src.parse().unwrap(), iface }
}
fn ok(set: &str, p: Packet) -> bool { RuleSet::parse(set).unwrap().judge(&p).1 }
fn rule(s: &str) -> Rule { match parse_line(s).unwrap().unwrap() { Line::Rule(r) => r, _ => panic!() } }

/// Small deterministic generator (xorshift).
struct Rng(u64);
impl Rng { fn next(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }

#[test]
fn verdicts() {
    let s = "default in drop\nallow in tcp 22\n\n# web\nallow in tcp 80-443 from 10.0.0.0/8 on eth0 # comment\ndeny in any from 192.0.2.7\nallow in any 53\nallow in udp from 2001:db8::/32\nallow in icmp\n";
    assert!(ok(s, pkt(6, 22, "1.2.3.4", "eth0")));
    assert!(ok(s, pkt(6, 22, "192.0.2.7", "eth0"))); // first match wins
    assert!(!ok(s, pkt(6, 53, "192.0.2.7", "eth0")));
    assert!(ok(s, pkt(6, 53, "192.0.2.8", "eth0")) && ok(s, pkt(17, 53, "192.0.2.8", "eth0")));
    assert!(ok(s, pkt(6, 80, "10.9.8.7", "eth0")) && ok(s, pkt(6, 443, "10.9.8.7", "eth0")));
    assert!(!ok(s, pkt(6, 444, "10.9.8.7", "eth0")) && !ok(s, pkt(6, 79, "10.9.8.7", "eth0")));
    assert!(!ok(s, pkt(6, 80, "10.9.8.7", "eth1")) && !ok(s, pkt(6, 80, "11.0.0.1", "eth0")) && !ok(s, pkt(17, 80, "10.9.8.7", "eth0")));
    assert!(ok(s, pkt(17, 9, "2001:db8:1::1", "eth0")) && !ok(s, pkt(17, 9, "2001:db9::1", "eth0")));
    assert!(ok(s, pkt(1, 0, "9.9.9.9", "eth0")) && ok(s, pkt(58, 0, "fe80::1", "eth0")));
    assert!(!ok(s, pkt(58, 0, "9.9.9.9", "eth0")) && !ok(s, pkt(47, 0, "9.9.9.9", "eth0")));
    assert!(ok("", pkt(6, 1, "1.1.1.1", "x")));
    assert!(!ok("default in accept\ndeny in any from 0.0.0.0/0", pkt(6, 1, "1.1.1.1", "x")));
    assert!(ok("default in accept\ndeny in any from 0.0.0.0/0", pkt(6, 1, "::1", "x"))); // families do not mix
}

#[test]
fn rejects() {
    for (l, line) in [
        ("allow in tcp 0", 1), ("allow in tcp 65536", 1), ("allow in tcp 80-79", 1), ("allow in tcp 80-", 1), ("allow in tcp -80", 1), ("allow in tcp +80", 1),
        ("allow in tcp 80 90", 1), ("allow in sctp 80", 1), ("allow in", 1), ("allow tcp 80", 1), ("allow out tcp 80", 1), ("allow in icmp 8", 1),
        ("allow in tcp from", 1), ("allow in tcp from 10.0.0.0/33", 1), ("allow in tcp from 10.0.0.0/", 1), ("allow in tcp from 10.0.0", 1), ("allow in tcp from ::/129", 1),
        ("allow in tcp from host.example", 1), ("allow in tcp on", 1), ("allow in tcp on eth0 on eth1", 1), ("allow in tcp on averyveryverylongname", 1), ("allow in tcp on a/b", 1),
        ("default in drop\nallow in tcp 1\ndefault in accept", 3), ("default drop", 1), ("default in reject", 1), ("\n\nfoo", 3), ("ALLOW in tcp 1", 1),
    ] { assert_eq!(RuleSet::parse(l).map(|_| ()).unwrap_err().0, line, "{:?}", l); }
    let many = "allow in tcp 1\n".repeat(MAX_RULES);
    assert!(RuleSet::parse(&many).is_ok());
    assert_eq!(RuleSet::parse(&(many + "allow in tcp 1\n")).unwrap_err().0, MAX_RULES + 1);
}

#[test]
fn prints_what_it_parses() {
    for (a, b) in [("allow in tcp 22-22", "allow in tcp 22"), ("deny in any on eth0 from 10.1.2.3/8", "deny in any from 10.0.0.0/8 on eth0"), ("  allow   in udp 1-2 from ::ffff/0", "allow in udp 1-2 from ::/0"), ("allow in icmp from 1.2.3.4", "allow in icmp from 1.2.3.4/32")] {
        assert_eq!(rule(a).to_string(), b);
        assert_eq!(rule(b), rule(a));
    }
    // whatever bytes come in: an error or a rule that reads back the same
    let words = ["allow", "deny", "in", "tcp", "udp", "icmp", "any", "22", "1-65535", "9-3", "from", "on", "eth0", "10.0.0.0/8", "fe80::/10", "1.2.3.4", "default", "drop", "#", "\u{e9}", "/", "-"];
    let mut r = Rng(42);
    let mut good = 0;
    for _ in 0..300_000 {
        let mut l: Vec<&str> = (0..r.next(9)).map(|_| words[r.next(words.len() as u64) as usize]).collect();
        if r.next(4) != 0 { l.splice(0..0, ["allow", "in"]); }
        if let Ok(Some(Line::Rule(x))) = parse_line(&l.join(" ")) { good += 1; assert_eq!(rule(&x.to_string()), x); }
    }
    assert!(good > 1000);
}

#[test]
fn overlap_agrees_with_matching() {
    let mut r = Rng(7);
    let protos = ["tcp", "udp", "icmp", "any"];
    let ports = ["", " 1-3", " 2", " 3-5"];
    let from = ["", " from 10.0.0.0/8", " from 10.1.0.0/16", " from 11.0.0.0/8", " from fe80::/10"];
    let on = ["", " on a", " on b"];
    let mut all: Vec<Rule> = Vec::new();
    for p in protos { for q in ports { for f in from { for o in on { if p != "icmp" || q.is_empty() { all.push(rule(&format!("allow in {}{}{}{}", p, q, f, o))); } } } } }
    let mut pk: Vec<Packet> = Vec::new();
    for p in [1u8, 6, 17, 58, 47] { for q in 0..7 { for s in ["10.0.0.1", "10.1.0.1", "11.0.0.1", "9.9.9.9", "fe80::1", "2001::1"] { for i in ["a", "b", "c"] { pk.push(pkt(p, q, s, i)); } } } }
    for _ in 0..4000 {
        let (a, b) = (&all[r.next(all.len() as u64) as usize], &all[r.next(all.len() as u64) as usize]);
        assert_eq!(a.overlaps(b), pk.iter().any(|p| a.matches(p) && b.matches(p)), "{} / {}", a, b);
    }
}

fn key(id: u32) -> Key { (IpAddr::V4([1, 2, 3, 4]), IpAddr::V4([5, 6, 7, 8]), id, 17) }

#[test]
fn reassembles_in_any_order() {
    let mut r = Rng(99);
    let mut q = Reassembly::new();
    for id in 0..3000 {
        let data: Vec<u8> = (0..1 + r.next(9000)).map(|_| r.next(256) as u8).collect();
        let mut parts = Vec::new();
        let mut o = 0;
        while o < data.len() { let n = ((1 + r.next(180)) * 8) as usize; let e = (o + n).min(data.len()); parts.push((o, e < data.len(), &data[o..e])); o = e; }
        for i in (1..parts.len()).rev() { parts.swap(i, r.next(i as u64 + 1) as usize); }
        let mut out = None;
        for (i, (o, m, d)) in parts.iter().enumerate() {
            assert!(out.is_none());
            out = q.add(key(id), *o, *m, d, 0);
            if out.is_none() && r.next(3) == 0 { assert!(q.add(key(id), *o, *m, d, 0).is_none(), "repeated part {}", i); }
        }
        assert_eq!(out.as_deref(), Some(&data[..]));
    }
}

#[test]
fn hostile_fragments() {
    let mut q = Reassembly::new();
    // past the announced end (used to panic), overlap, beyond 64 KiB, odd size
    assert!(q.add(key(1), 0, false, &[0; 8], 0).is_some());
    assert!(q.add(key(2), 16, false, &[0; 8], 0).is_none() && q.add(key(2), 800, true, &[0; 8], 0).is_none() && q.add(key(2), 0, true, &[0; 16], 0).is_none());
    assert!(q.add(key(3), 0, true, &[0; 16], 0).is_none() && q.add(key(3), 8, false, &[1; 16], 0).is_none() && q.add(key(3), 16, false, &[1; 8], 0).is_none());
    assert!(q.add(key(4), 65528, false, &[0; 8], 0).is_none() && q.add(key(4), 65528, true, &[0; 1480], 0).is_none());
    assert!(q.add(key(5), 0, true, &[0; 7], 0).is_none() && q.add(key(5), 0, true, &[], 0).is_none());
    // random ones: never panics, results are never larger than a datagram
    let mut r = Rng(5);
    for i in 0..400_000u64 {
        let d = vec![1u8; r.next(40) as usize];
        if let Some(x) = q.add(key(r.next(500) as u32), (r.next(8192) * 8 % (8 << r.next(12))) as usize, r.next(2) == 0, &d, i) { assert!(x.len() <= 65535); }
        if i % 1000 == 0 { q.expire(i); }
    }
    q.expire(u64::MAX);
    // 200 000 big fragments that never complete stay within the limit, and
    // an honest datagram still gets through
    for i in 0..200_000u32 { q.add(key(i), 8, true, &[0; 1480], i as u64); }
    assert!(q.add(key(7), 0, true, &[1; 8], 300_000).is_none());
    assert_eq!(q.add(key(7), 8, false, &[2; 3], 300_000).unwrap(), [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2]);
}
