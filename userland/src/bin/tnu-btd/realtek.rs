//! Realtek's controllers work after power-on, but badly: a patch for their ROM
//! (rtl_bt/*, package bt-firmware) makes them whole. A file holds patches for
//! several revisions of the ROM; the right one and the settings of the board
//! go over in pieces of 252 bytes.
use crate::hci::Hci;
use tnu::prelude::*;
use tnu::{fs, sys};

const DIR: &str = "/lib/firmware/rtl_bt";

/// (LMP subversion, HCI revision, HCI version): the file
const CHIPS: [(u16, u16, u8, &str); 13] = [
    (0x8723, 0x0B, 6, "rtl8723b"), (0x8723, 0x0D, 8, "rtl8723d"), (0x8821, 0x0A, 6, "rtl8821a"), (0x8821, 0x0C, 8, "rtl8821c"),
    (0x8761, 0x0A, 6, "rtl8761a"), (0x8761, 0x0B, 10, "rtl8761bu"), (0x8761, 0x0E, 12, "rtl8761cu"), (0x8822, 0x0B, 7, "rtl8822b"),
    (0x8822, 0x0C, 10, "rtl8822cu"), (0x8852, 0x0A, 11, "rtl8852au"), (0x8852, 0x0B, 11, "rtl8852bu"), (0x8852, 0x0C, 12, "rtl8852cu"),
    (0x8851, 0x0B, 12, "rtl8851bu"),
];

/// The patch for revision `rom` out of a file.
fn patch(f: &[u8], rom: u8) -> Option<Vec<u8>> {
    let u2 = |o: usize| Some(u16::from_le_bytes(f.get(o..o + 2)?.try_into().ok()?) as usize);
    let u4 = |o: usize| Some(u32::from_le_bytes(f.get(o..o + 4)?.try_into().ok()?) as usize);
    if f.starts_with(b"RTBTCore") {
        // sections of pieces: a revision, a rank, the bytes
        let (mut at, mut found) = (20, Vec::new());
        for _ in 0..u4(16)? {
            let (kind, end) = (u4(at)?, at + 8 + u4(at + 4)?);
            if matches!(kind, 1 | 2) && end >= at + 12 {
                let mut p = at + 12;
                for _ in 0..u2(at + 8)? {
                    let n = u4(p + 4)?;
                    if *f.get(p)? == rom + 1 { found.push((f[p + 1], f.get(p + 8..p + 8 + n)?)); }
                    p += 8 + n;
                }
            }
            at = end;
        }
        found.sort_by_key(|x| x.0);
        return if found.is_empty() { None } else { Some(found.iter().flat_map(|x| x.1.iter().copied()).collect()) };
    }
    if !f.starts_with(b"Realtech") { return None; }
    let n = u2(12)?;
    let i = (0..n).find(|i| u2(14 + 2 * i) == Some(rom as usize + 1))?;
    let (len, at) = (u2(14 + 2 * n + 2 * i)?, u4(14 + 4 * n + 4 * i)?);
    let mut p = f.get(at..at + len)?.to_vec();
    if len < 4 { return None; }
    p[len - 4..].copy_from_slice(&f[8..12]);
    Some(p)
}

pub fn setup(h: &mut Hci) -> Result<String, String> {
    h.sync(0x0C03, &[], 5000)?;
    let v = h.sync(0x1001, &[], 2000)?;
    if v.len() < 9 || v[5] != 0x5D { return Ok(String::from("no firmware needed")); }
    let (sub, rev) = (u16::from_le_bytes([v[7], v[8]]), u16::from_le_bytes([v[2], v[3]]));
    // the patch changes these numbers: a chip that is not here has it already
    let Some(c) = CHIPS.iter().find(|c| (c.0, c.1, c.2) == (sub, rev, v[1])) else { return Ok(format!("Realtek {:04x}.{:04x}, as it is", sub, rev)); };
    let rom = h.sync(0xFC6D, &[], 2000).ok().and_then(|r| r.get(1).copied()).unwrap_or(0);
    let file = format!("{}/{}_fw.bin", DIR, c.3);
    // it works without, only worse
    let Ok(f) = fs::read(&file) else { return Ok(format!("Realtek, {} is missing: install the package bt-firmware", file)); };
    let Some(mut p) = patch(&f, rom) else { return Ok(format!("Realtek, nothing for ROM {} in {}", rom, file)); };
    if let Ok(b) = fs::read(&format!("{}/{}_config.bin", DIR, c.3)) { p.extend_from_slice(&b); }
    sys::klog(&format!("tnu-btd: loading {} ({} KiB, ROM {})", c.3, p.len() / 1024, rom));
    let n = p.chunks(252).count();
    for (i, d) in p.chunks(252).enumerate() {
        // 0 to 127, then 1 to 127 again and again
        let mut k = if i < 128 { i } else { (i - 1) % 127 + 1 } as u8;
        if i + 1 == n { k |= 0x80; }
        let mut c = vec![k];
        c.extend_from_slice(d);
        h.sync(0xFC20, &c, 3000)?;
    }
    Ok(format!("Realtek, firmware {} loaded", c.3))
}
