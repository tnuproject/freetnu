//! What the firmware says the machine is (SMBIOS): /sys/class/dmi/id, and
//! hw_vendor, hw_prod and hw_ver for the drivers from OpenBSD, which have
//! workarounds for particular machines.
use crate::fs::vfs::{self, Kind};
use crate::mm::phys_to_virt;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Once;

/// File names in /sys/class/dmi/id: (structure type, offset of the string's
/// number in it, name).
const FIELDS: [(u8, usize, &str); 14] = [(1, 4, "sys_vendor"), (1, 5, "product_name"), (1, 6, "product_version"), (1, 0x19, "product_sku"), (1, 0x1a, "product_family"),
    (0, 4, "bios_vendor"), (0, 5, "bios_version"), (0, 8, "bios_date"), (2, 4, "board_vendor"), (2, 5, "board_name"), (2, 6, "board_version"),
    (1, 7, "product_serial"), (2, 7, "board_serial"), (3, 7, "chassis_serial")];
/// They tell one computer from all others: only root reads them.
const OWN: [&str; 4] = ["product_uuid", "product_serial", "board_serial", "chassis_serial"];
static FOUND: Once<Vec<(&'static str, String)>> = Once::new();

fn phys(p: u64, len: usize) -> &'static [u8] {
    crate::mm::paging::map_phys(p, len as u64, false);
    unsafe { core::slice::from_raw_parts(phys_to_virt(p), len) }
}
fn sum(b: &[u8]) -> bool { b.iter().fold(0u8, |a, x| a.wrapping_add(*x)) == 0 }

/// The table: (address, length).
fn table() -> Option<(u64, usize)> {
    let r = crate::limine::SMBIOS.response()?;
    // Limine gives direct-map or physical addresses, by protocol revision
    let at = |a: u64| if a >= 1 << 63 { a - phys_to_virt(0) as u64 } else { a };
    if r.entry_64 != 0 {
        let e = phys(at(r.entry_64), 24);
        if e.starts_with(b"_SM3_") && sum(e) { return Some((u64::from_le_bytes(e[16..24].try_into().unwrap()), u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize)); }
    }
    if r.entry_32 != 0 {
        let e = phys(at(r.entry_32), 31);
        if e.starts_with(b"_SM_") && e[16..].starts_with(b"_DMI_") && sum(&e[16..31]) { return Some((u32::from_le_bytes(e[24..28].try_into().unwrap()) as u64, u16::from_le_bytes([e[22], e[23]]) as usize)); }
    }
    None
}

fn parse(t: &[u8]) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut p = 0;
    while p + 4 <= t.len() {
        let (kind, len) = (t[p], t[p + 1] as usize);
        if len < 4 || p + len > t.len() || kind == 127 { break; }
        let Some(end) = t[p + len..].windows(2).position(|w| w == [0, 0]) else { break };
        let strings: Vec<&[u8]> = t[p + len..p + len + end].split(|c| *c == 0).collect();
        for (k, off, name) in FIELDS {
            if k != kind || off >= len || out.iter().any(|o| o.0 == name) { continue; }
            let Some(s) = (t[p + off] as usize).checked_sub(1).and_then(|i| strings.get(i)) else { continue };
            let s: String = s.iter().take(64).map(|c| if (0x20..0x7f).contains(c) { *c as char } else { '?' }).collect();
            out.push((name, String::from(s.trim())));
        }
        // the number of the machine: its first three parts are little-endian
        if kind == 1 && len >= 0x18 && !out.iter().any(|o| o.0 == "product_uuid") {
            let u = &t[p + 8..p + 0x18];
            if !u.iter().all(|b| *b == 0) && !u.iter().all(|b| *b == 0xff) {
                let mut s = String::new();
                for (i, k) in [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15].iter().enumerate() {
                    if matches!(i, 4 | 6 | 8 | 10) { s.push('-'); }
                    s.push_str(&alloc::format!("{:02x}", u[*k]));
                }
                out.push(("product_uuid", s));
            }
        }
        p += len + end + 2;
    }
    out
}

fn found() -> &'static Vec<(&'static str, String)> {
    FOUND.call_once(|| table().filter(|t| t.0 != 0 && (4..=1 << 20).contains(&t.1)).map_or(Vec::new(), |(p, n)| parse(phys(p, n))))
}
pub fn get(name: &str) -> Option<&'static str> { found().iter().find(|f| f.0 == name).map(|f| f.1.as_str()) }

/// The files, once /sys is there.
pub fn init() {
    if found().is_empty() { return; }
    let dir = "/sys/devices/virtual/dmi/id";
    let _ = vfs::mkdir_p(dir, 0o755, 0, 0);
    let _ = vfs::mkdir_p("/sys/class/dmi", 0o755, 0, 0);
    for (n, v) in found() { let _ = vfs::create(&alloc::format!("{}/{}", dir, n), Kind::File(alloc::format!("{}\n", v).into_bytes()), if OWN.contains(n) { 0o400 } else { 0o444 }, 0, 0); }
    let _ = vfs::create("/sys/class/dmi/id", Kind::Symlink(String::from("../../devices/virtual/dmi/id")), 0o777, 0, 0);
    crate::klog!("smbios: {} {} {}, firmware {} {}", get("sys_vendor").unwrap_or("?"), get("product_name").unwrap_or(""), get("product_version").unwrap_or(""), get("bios_version").unwrap_or(""), get("bios_date").unwrap_or(""));
}

/// For the C code: 0 vendor, 1 product, 2 version. Copies the text, NUL
/// terminated; 0 when the firmware does not say.
#[no_mangle]
pub extern "C" fn freetnu_machine(what: i32, buf: *mut u8, len: usize) -> i32 {
    let Some(s) = get(["sys_vendor", "product_name", "product_version"][what.clamp(0, 2) as usize]) else { return 0 };
    let n = s.len().min(len - 1);
    unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), buf, n); *buf.add(n) = 0; }
    1
}
