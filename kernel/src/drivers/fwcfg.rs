//! QEMU's fw_cfg device: named blobs the host hands to the guest. Used for
//! one thing: more kernel options without rebuilding the boot image,
//!
//!     qemu-system-x86_64 ... -fw_cfg name=opt/freetnu.cmdline,string="em=bsd"
//!
//! which is how the tests choose drivers. Only looked at when the CPU says
//! it runs under a hypervisor; on real hardware the ports are never touched.
use crate::arch::cpu::{cpuid, inb, outw};
use alloc::vec::Vec;

const SELECT: u16 = 0x510;
const DATA: u16 = 0x511;
const SIGNATURE: u16 = 0x0000;
const FILE_DIR: u16 = 0x0019;

fn read(buf: &mut [u8]) { for b in buf { *b = unsafe { inb(DATA) }; } }

/// The contents of the fw_cfg file `name`, if this is a QEMU guest that has
/// one (at most 4 KiB of it).
pub fn file(name: &str) -> Option<Vec<u8>> {
    if cpuid(1, 0).ecx & 1 << 31 == 0 { return None; }
    let mut sig = [0u8; 4];
    unsafe { outw(SELECT, SIGNATURE); }
    read(&mut sig);
    if &sig != b"QEMU" { return None; }
    unsafe { outw(SELECT, FILE_DIR); }
    let mut n = [0u8; 4];
    read(&mut n);
    for _ in 0..u32::from_be_bytes(n).min(256) {
        // struct FWCfgFile { be32 size; be16 select; be16 reserved; char name[56]; }
        let mut e = [0u8; 64];
        read(&mut e);
        let len = e[8..].iter().position(|&c| c == 0).unwrap_or(56);
        if &e[8..8 + len] != name.as_bytes() { continue; }
        let size = u32::from_be_bytes([e[0], e[1], e[2], e[3]]).min(4096) as usize;
        let mut data = alloc::vec![0u8; size];
        unsafe { outw(SELECT, u16::from_be_bytes([e[4], e[5]])); }
        read(&mut data);
        return Some(data);
    }
    None
}
