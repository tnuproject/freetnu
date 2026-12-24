//! Intel's controllers start in a boot loader and wait for their firmware
//! (ibt-*.sfi, package bt-firmware): all from the Wireless-AC 8260 to
//! the AX211 and BE200. The file is a signed header and a list of
//! HCI commands, sent in pieces; then the chip is told where to start.
use crate::hci::Hci;
use tnu::prelude::*;
use tnu::{fs, sys};

const DIR: &str = "/lib/firmware/intel";
const SEND: u16 = 0xFC09;

fn secure_send(h: &mut Hci, kind: u8, d: &[u8]) -> Result<(), String> {
    for c in d.chunks(252) {
        let mut p = vec![kind];
        p.extend_from_slice(c);
        h.sync(SEND, &p, 3000)?;
    }
    Ok(())
}

/// The file of a chip that describes itself in fields (AX210 and later):
/// its name, and whether it wants the elliptic signature. None: it runs.
fn described(v: &[u8]) -> Result<Option<(String, bool)>, String> {
    let (mut i, mut f) = (1, [None::<u32>; 256]);
    while i + 2 <= v.len() && i + 2 + v[i + 1] as usize <= v.len() {
        f[v[i] as usize] = Some(v[i + 2..i + 2 + v[i + 1] as usize].iter().rev().fold(0, |a, b| a << 8 | *b as u32));
        i += 2 + v[i + 1] as usize;
    }
    let hw = f[0x12].unwrap_or(0) >> 16 & 0x3F;
    match f[0x1C] { Some(3) => return Ok(None), Some(1) => {} o => return Err(format!("Intel {:02x}: unknown firmware state {:?}", hw, o)) }
    if hw >= 0x1E { return Err(format!("Intel {:02x} (Wi-Fi 7, in the processor) loads its firmware in two steps, which is not written yet", hw)); }
    let id = |t: Option<u32>| { let t = t.unwrap_or(0); (((t & 0xFFF) << 4 | t >> 24 & 15) as u16).swap_bytes() };
    Ok(Some((format!("ibt-{:04x}-{:04x}", id(f[0x10]), id(f[0x11])), f[0x2F] == Some(1))))
}

pub fn setup(h: &mut Hci) -> Result<String, String> {
    // the boot loader may answer on either endpoint
    h.usb.boot = true;
    let v = h.sync(0xFC05, &[0xFF], 2000).or_else(|_| h.sync(0xFC05, &[], 2000))?;
    let (name, elliptic, whole) = if v.len() == 10 && v[1] == 0x37 {
        let (hw, rev, fw) = (v[2], v[3], v[4]);
        if fw == 0x23 { h.usb.boot = false; return Ok(format!("Intel {:02x}.{:02x}, firmware running", hw, rev)); }
        if fw != 0x06 { return Err(format!("Intel {:02x}: unknown firmware state {:02x}", hw, fw)); }
        // the boot loader: what it wants to be given
        let p = h.sync(0xFC0D, &[], 2000)?;
        if p.len() < 7 { return Err(String::from("no boot parameters")); }
        (if matches!(hw, 0x0B | 0x0C) { format!("ibt-{}-{}", hw, u16::from_le_bytes([p[4], p[5]])) } else { format!("ibt-{}-{}-{}", hw, rev, v[5]) }, false, false)
    } else {
        match described(&v)? { None => { h.usb.boot = false; return Ok(String::from("Intel, firmware running")); } Some((n, e)) => (n, e, true) }
    };
    let file = format!("{}/{}.sfi", DIR, name);
    let sfi = fs::read(&file).map_err(|_| format!("{} is missing: install the package bt-firmware", file))?;
    if sfi.len() < 968 { return Err(format!("{}: damaged", file)); }
    sys::klog(&format!("tnu-btd: loading {} ({} KiB)", name, sfi.len() / 1024));
    // the newer files are signed twice: RSA, then elliptic
    let twice = whole && sfi[652..656] == [0, 0, 2, 0];
    let body = if twice { 964 } else { 644 };
    if elliptic {
        if !twice { return Err(format!("{}: lacks the signature this chip wants", file)); }
        for (kind, r) in [(0, 644..772), (3, 772..868), (2, 868..964)] { secure_send(h, kind, &sfi[r])?; }
    } else {
        for (kind, r) in [(0, 0..128), (3, 128..384), (2, 388..644)] { secure_send(h, kind, &sfi[r])?; }
    }
    let (mut at, mut from, mut start) = (body, body, 0u32);
    while at + 3 <= sfi.len() {
        let (op, n) = (u16::from_le_bytes([sfi[at], sfi[at + 1]]), 3 + sfi[at + 2] as usize);
        if at + n > sfi.len() { break; }
        if op == 0xFC0E && n >= 7 { start = u32::from_le_bytes(sfi[at + 3..at + 7].try_into().unwrap()); }
        at += n;
        // only whole commands, and a multiple of four bytes
        if (at - from) % 4 == 0 { secure_send(h, 1, &sfi[from..at])?; from = at; }
    }
    h.wait_vendor(0x06, 5000).ok_or("the controller did not accept the firmware")?;
    let mut r = vec![0, 1, 0, 1];
    r.extend_from_slice(&start.to_le_bytes());
    h.usb.command(0xFC01, &r)?;
    h.wait_vendor(0x02, 3000).ok_or("the firmware did not start")?;
    h.usb.boot = false;
    // settings of the board, one command for each
    if let Ok(ddc) = fs::read(&format!("{}/{}.ddc", DIR, name)) {
        let mut i = 0;
        while i < ddc.len() && i + 1 + ddc[i] as usize <= ddc.len() { let n = 1 + ddc[i] as usize; let _ = h.sync(0xFC8B, &ddc[i..i + n], 1000); i += n; }
    }
    Ok(format!("Intel, firmware {} loaded", name))
}
