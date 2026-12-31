//! /sys/block, /sys/class/block and /sys/dev/block: what LVM, lsblk and
//! others look up about disks, partitions and mapped devices.
use super::{BLKS, dm, loops};
use crate::fs::vfs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const BASE: &str = "/sys/devices/virtual/block";

fn text(path: String, s: &str) { let _ = vfs::unlink(&path, false); let _ = vfs::create(&path, Kind::File(format!("{}\n", s).into_bytes()), 0o444, 0, 0); }
fn link(path: String, to: String) { let _ = vfs::unlink(&path, false); let _ = vfs::create(&path, Kind::Symlink(to), 0o777, 0, 0); }
fn dir(path: &str) { let _ = vfs::mkdir_p(path, 0o755, 0, 0); }
fn clear(path: &str) {
    let Ok(n) = vfs::lookup(path, false) else { return };
    if !n.is_dir() { let _ = vfs::unlink(path, false); return; }
    for (e, _) in vfs::entries(&n) { clear(&format!("{}/{}", path, e)); }
    let _ = vfs::unlink(path, true);
}

struct One { b: usize, name: String, major: u32, minor: u32, part: u32, start: u64, size: u64, label: String }

/// Write everything about disk `d` anew, or take it away.
pub fn disk(d: usize) {
    // (the lists are locked only to look)
    let all: Vec<One> = BLKS.lock().iter().enumerate().filter(|(_, b)| b.disk == d)
        .map(|(i, b)| One { b: i, name: b.name.clone(), major: b.major, minor: b.minor, part: b.part, start: b.start, size: b.count, label: b.label.clone() }).collect();
    let Some(whole) = all.iter().find(|b| b.part == 0) else { return };
    let (ss, model, kind, ro, max) = { let d = super::disk(d); let e = &d.e.lock().dev; (e.sector_size() as u64, e.model(), e.kind(), e.read_only(), e.max_xfer()) };
    let top = format!("{}/{}", BASE, whole.name);
    // a removed disk's name may be another one's by now
    let taken = BLKS.lock().iter().any(|b| b.name == whole.name && b.disk != d && b.count != 0);
    let is_dm = dm::is(whole.b);
    let there = if is_dm { dm::names(whole.minor).is_some() } else { whole.size != 0 || loops::there(whole.b) };
    if taken && !there { return; }
    // (who is on it stays known when its partitions are read again)
    let held: Vec<(String, Vec<String>)> = all.iter().filter_map(|b| {
        let p = if b.part == 0 { format!("{}/holders", top) } else { format!("{}/{}/holders", top, b.name) };
        Some((b.name.clone(), vfs::entries(&vfs::lookup(&p, false).ok()?).into_iter().map(|e| e.0).collect()))
    }).collect();
    clear(&top);
    for b in &all {
        for p in ["/sys/block", "/sys/class/block"] { let _ = vfs::unlink(&format!("{}/{}", p, b.name), false); }
        let _ = vfs::unlink(&format!("/sys/dev/block/{}:{}", b.major, b.minor), false);
    }
    if !there { return; }
    for p in ["/sys/block", "/sys/class/block", "/sys/dev/block"] { dir(p); }
    for b in all.iter().filter(|b| b.part == 0 || b.size != 0) {
        let rel = if b.part == 0 { b.name.clone() } else { format!("{}/{}", whole.name, b.name) };
        let p = format!("{}/{}", BASE, rel);
        dir(&format!("{}/holders", p));
        text(format!("{}/dev", p), &format!("{}:{}", b.major, b.minor));
        text(format!("{}/size", p), &format!("{}", b.size * ss / 512));
        text(format!("{}/ro", p), if ro || is_dm && dm::read_only(b.b) || loops::read_only(whole.b) { "1" } else { "0" });
        text(format!("{}/alignment_offset", p), "0");
        text(format!("{}/discard_alignment", p), "0");
        text(format!("{}/inflight", p), "       0        0");
        let _ = vfs::create(&format!("{}/stat", p), Kind::Proc(vfs::ProcFile::BlkStat(b.b as u32)), 0o444, 0, 0);
        let mut e = format!("MAJOR={}\nMINOR={}\nDEVNAME={}\nDEVTYPE={}", b.major, b.minor, b.name, if b.part == 0 { "disk" } else { "partition" });
        if b.part != 0 {
            text(format!("{}/partition", p), &format!("{}", b.part));
            text(format!("{}/start", p), &format!("{}", b.start * ss / 512));
            e.push_str(&format!("\nPARTN={}", b.part));
            if !b.label.is_empty() { e.push_str(&format!("\nPARTNAME={}", b.label)); }
        }
        text(format!("{}/uevent", p), &e);
        link(format!("{}/subsystem", p), format!("{}class/block", "../".repeat(if b.part == 0 { 4 } else { 5 })));
        link(format!("/sys/class/block/{}", b.name), format!("../../devices/virtual/block/{}", rel));
        link(format!("/sys/dev/block/{}:{}", b.major, b.minor), format!("../../devices/virtual/block/{}", rel));
        for h in held.iter().filter(|h| h.0 == b.name).flat_map(|h| &h.1) { hold(b.b, h, true); }
    }
    link(format!("/sys/block/{}", whole.name), format!("../devices/virtual/block/{}", whole.name));
    dir(&format!("{}/slaves", top));
    for (n, v) in [("range", "16"), ("ext_range", "256"), ("hidden", "0"), ("capability", "0"), ("removable", if matches!(kind, "USB" | "SD" | "CD") { "1" } else { "0" })] { text(format!("{}/{}", top, n), v); }
    let q = format!("{}/queue", top);
    dir(&q);
    let trim = super::discard_max(whole.b);
    let (s, kb) = (format!("{}", ss), format!("{}", max / 1024));
    for (n, v) in [("logical_block_size", &*s), ("physical_block_size", &*s), ("hw_sector_size", &*s), ("minimum_io_size", &*s), ("optimal_io_size", "0"),
        ("dma_alignment", &*format!("{}", super::DMA_ALIGN - 1)), ("rotational", if model.contains(" rpm)") { "1" } else { "0" }), ("max_sectors_kb", &*kb), ("max_hw_sectors_kb", &*kb), ("read_ahead_kb", "128"), ("nr_requests", "64"),
        ("scheduler", "none"), ("discard_granularity", if trim != 0 { &*s } else { "0" }), ("discard_max_bytes", &*format!("{}", trim)), ("discard_max_hw_bytes", &*format!("{}", trim)), ("discard_zeroes_data", "0"), ("zoned", "none"), ("dax", "0"), ("write_cache", "write back"), ("fua", "0")] {
        text(format!("{}/{}", q, n), v);
    }
    if is_dm {
        let Some((name, uuid, suspended)) = dm::names(whole.minor) else { return };
        dir(&format!("{}/dm", top));
        text(format!("{}/dm/name", top), &name);
        text(format!("{}/dm/uuid", top), &uuid);
        text(format!("{}/dm/suspended", top), if suspended { "1" } else { "0" });
    } else if loops::there(whole.b) {
        // (losetup looks here for the files)
        if let Some((path, offset, limit, flags)) = loops::shown(whole.b) {
            let on = |f: u32| if flags & f != 0 { "1" } else { "0" };
            dir(&format!("{}/loop", top));
            for (n, v) in [("backing_file", &*path), ("offset", &*format!("{}", offset)), ("sizelimit", &*format!("{}", limit)), ("autoclear", on(4)), ("partscan", on(8)), ("dio", on(16))] { text(format!("{}/loop/{}", top, n), v); }
        }
    } else {
        dir(&format!("{}/device", top));
        text(format!("{}/device/model", top), &model);
        text(format!("{}/device/vendor", top), kind);
        text(format!("{}/device/type", top), if kind == "CD" { "5" } else { "0" });
    }
}

fn place(b: usize) -> Option<String> {
    let g = BLKS.lock();
    let x = g.get(b)?;
    if x.part == 0 { return Some(format!("{}/{}", BASE, x.name)); }
    let w = g.iter().find(|w| w.disk == x.disk && w.part == 0)?;
    Some(format!("{}/{}/{}", BASE, w.name, x.name))
}

/// Mapped device `dm` is (or is no longer) on block device `b`.
pub fn hold(b: usize, dm: &str, on: bool) {
    let Some(p) = place(b) else { return };
    let (up, down) = (format!("{}/holders/{}", p, dm), format!("{}/{}/slaves/{}", BASE, dm, super::name(b)));
    let ups = "../".repeat(p.matches('/').count() + 1 - BASE.matches('/').count());
    if on { link(up, format!("{}{}", ups, dm)); link(down, format!("../..{}", &p[BASE.len()..])); }
    else { let _ = vfs::unlink(&up, false); let _ = vfs::unlink(&down, false); }
}
