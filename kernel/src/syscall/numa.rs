//! Where memory is to be (mbind, set_mempolicy, get_mempolicy) on a machine
//! with one node: what a program asks for is checked, kept and told again; the
//! pages are all in the same place.
use super::{capable, get, put, uslice, uslice_mut, EFAULT, EINVAL, EPERM};
use crate::proc;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// MPOL_* and its flags, and the nodes.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Policy { mode: u16, flags: u16, nodes: u64 }
const DEFAULT: u16 = 0; const PREFERRED: u16 = 1; const BIND: u16 = 2; const LOCAL: u16 = 4; const PREFERRED_MANY: u16 = 5; const LAST: u16 = 6;
const STATIC: u16 = 1 << 15; const RELATIVE: u16 = 1 << 14; const BALANCING: u16 = 1 << 13;

/// The bits of a node mask: those a machine can have fit into a word.
fn mask(at: u64, most: u64) -> Result<u64, i64> {
    if at == 0 || most <= 1 { return Ok(0); }
    let bits = most - 1;
    if bits > 4096 * 8 { return Err(EINVAL); }
    let mut all = 0;
    for i in 0..bits.div_ceil(64) {
        let w: u64 = get(at + i * 8)?;
        let w = if i == bits / 64 { w & (1 << bits % 64) - 1 } else { w };
        if i == 0 { all = w; } else if i >= 16 && w != 0 { return Err(EINVAL); } else if w != 0 { all |= 1 << 63; }
    }
    Ok(all)
}

fn wanted(mode: u32, nodes: u64, most: u64) -> Result<Policy, i64> {
    let (m, flags) = (mode as u16 & 0x1fff, mode as u16 & 0xe000);
    if mode >> 16 != 0 || m > LAST || flags & STATIC != 0 && flags & RELATIVE != 0 { return Err(EINVAL); }
    if flags & BALANCING != 0 && !matches!(m, BIND | PREFERRED_MANY) { return Err(EINVAL); }
    let n = mask(nodes, most)?;
    let fixed = flags & (STATIC | RELATIVE) != 0;
    match m {
        DEFAULT => if n != 0 { Err(EINVAL) } else { Ok(Policy::default()) },
        PREFERRED if n == 0 => if fixed { Err(EINVAL) } else { Ok(Policy { mode: LOCAL, flags, nodes: 0 }) },
        LOCAL => if n != 0 || fixed { Err(EINVAL) } else { Ok(Policy { mode: LOCAL, flags, nodes: 0 }) },
        // (counted from the first of those it may use)
        _ => { let n = if flags & RELATIVE != 0 { (n != 0) as u64 } else { n & 1 }; if n == 0 { Err(EINVAL) } else { Ok(Policy { mode: m, flags, nodes: n }) } }
    }
}

pub(super) fn set(mode: u32, nodes: u64, most: u64) -> i64 {
    match wanted(mode, nodes, most) { Ok(p) => { proc::with_current(|t| t.nodes = p); 0 } Err(e) => e }
}

pub(super) fn mbind(start: u64, len: u64, mode: u32, nodes: u64, most: u64, flags: u32) -> i64 {
    if flags & !7 != 0 { return EINVAL; }
    if flags & 4 != 0 && !capable(proc::cred::CAP_SYS_NICE) { return EPERM; }
    if start & 0xfff != 0 { return EINVAL; }
    let p = match wanted(mode, nodes, most) { Ok(p) => p, Err(e) => return e };
    let Some(end) = len.checked_add(0xfff).and_then(|l| start.checked_add(l & !0xfff)) else { return EINVAL };
    if end == start { return 0; }
    let Some(sp) = proc::current_space() else { return EFAULT };
    if !super::mem::covered(&sp, start, end) { return EFAULT; }
    let mut v = sp.nodes.lock();
    let mut all: Vec<(u64, u64, Policy)> = v.iter().flat_map(|r| [(r.0, r.1.min(start), r.2), (r.0.max(end), r.1, r.2)]).filter(|r| r.0 < r.1).collect();
    if p != Policy::default() { all.push((start, end, p)); }
    all.sort_unstable_by_key(|r| r.0);
    *v = all;
    0
}

/// `flags`: 1 the node, 2 of an address, 4 the nodes it may use.
pub(super) fn get_policy(out: u64, nodes: u64, most: u64, addr: u64, flags: u32) -> i64 {
    if flags & !7 != 0 || nodes != 0 && most < 1 || flags & 4 != 0 && flags & 3 != 0 || flags & 2 == 0 && flags & 4 == 0 && addr != 0 { return EINVAL; }
    let own = proc::with_current(|t| t.nodes);
    let (value, bits) = if flags & 4 != 0 { (0, 1) } else {
        let p = if flags & 2 != 0 {
            let Some(sp) = proc::current_space() else { return EFAULT };
            if sp.find_vma(addr).is_none() { return EFAULT; }
            let p = sp.nodes.lock().iter().find(|r| addr >= r.0 && addr < r.1).map(|r| r.2);
            if flags & 1 != 0 { let _ = sp.fault(addr, false); }
            p.unwrap_or_default()
        } else { own };
        let v = if flags & 1 == 0 { (p.mode | p.flags) as i32 } else if flags & 2 != 0 || matches!(p.mode, 3 | 6) { 0 } else { return EINVAL };
        (v, p.nodes)
    };
    if out != 0 { if let Err(e) = put(out, value) { return e; } }
    if nodes != 0 && most > 1 {
        let n = ((most - 1).div_ceil(64) * 8).min(4096) as usize;
        match uslice_mut(nodes, n) { Ok(b) => { b.fill(0); b[0] = bits as u8; } Err(e) => return e }
    }
    0
}

/// migrate_pages(2): from and to the only node.
pub(super) fn migrate(most: u64, old: u64, new: u64) -> i64 {
    if most.wrapping_sub(1) > 4096 * 8 { return EINVAL; }
    let n = (most - 1).div_ceil(64) as usize * 8;
    if n == 0 { return EINVAL; }
    let new = match (uslice(old, n), uslice(new, n)) { (Ok(_), Ok(b)) => b, (Err(e), _) | (_, Err(e)) => return e };
    if new[0] & 1 == 0 || new[0] & !1 != 0 || new[1..].iter().any(|&b| b != 0) { return if capable(proc::cred::CAP_SYS_NICE) { EINVAL } else { EPERM }; }
    0
}

/// /sys/devices/system/node/node0/meminfo
pub fn meminfo() -> String {
    let (total, free) = crate::mm::pmm::stats();
    let mut s = String::new();
    for (n, v) in [("MemTotal", total), ("MemFree", free), ("MemUsed", total.saturating_sub(free))] { s.push_str(&format!("Node 0 {:<15}{:>8} kB\n", format!("{}:", n), v * 4)); }
    s
}

/// /sys/devices/system/node
pub fn publish() {
    use crate::fs::vfs::{self, Kind, ProcFile};
    let base = "/sys/devices/system/node";
    let _ = vfs::mkdir_p(&format!("{}/node0", base), 0o755, 0, 0);
    for f in ["online", "possible", "has_cpu", "has_memory", "has_normal_memory"] { let _ = vfs::write_file(&format!("{}/{}", base, f), b"0\n", 0o444); }
    let _ = vfs::write_file(&format!("{}/node0/distance", base), b"10\n", 0o444);
    let _ = vfs::write_file(&format!("{}/node0/numastat", base), b"numa_hit 0\nnuma_miss 0\nnuma_foreign 0\ninterleave_hit 0\nlocal_node 0\nother_node 0\n", 0o444);
    let _ = vfs::create(&format!("{}/node0/meminfo", base), Kind::Proc(ProcFile::NodeInfo), 0o444, 0, 0);
}
/// The processors of the node, once they are counted.
pub fn processors(n: usize) {
    use crate::fs::vfs::{self, Kind};
    let base = "/sys/devices/system/node/node0";
    let _ = vfs::mkdir_p(base, 0o755, 0, 0);
    let _ = vfs::write_file(&format!("{}/cpulist", base), if n > 1 { format!("0-{}\n", n - 1) } else { String::from("0\n") }.as_bytes(), 0o444);
    let words: Vec<String> = (0..n.div_ceil(32)).rev().map(|w| { let k = (n - w * 32).min(32); format!("{:08x}", if k == 32 { u32::MAX } else { (1u32 << k) - 1 }) }).collect();
    let _ = vfs::write_file(&format!("{}/cpumap", base), format!("{}\n", words.join(",")).as_bytes(), 0o444);
    for i in 0..n {
        let _ = vfs::create(&format!("{}/cpu{}", base, i), Kind::Symlink(format!("../../cpu/cpu{}", i)), 0o777, 0, 0);
        let _ = vfs::create(&format!("/sys/devices/system/cpu/cpu{}/node0", i), Kind::Symlink(String::from("../../node/node0")), 0o777, 0, 0);
    }
}
