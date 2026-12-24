//! /dev/fb0: Linux fbdev-compatible access to the boot framebuffer
//! (read/write/mmap plus FBIOGET_VSCREENINFO / FBIOGET_FSCREENINFO).
use super::console::{FbInfo, FBINFO};

pub fn info() -> Option<FbInfo> { *FBINFO.lock() }

fn size(i: &FbInfo) -> usize { i.pitch * i.height }

/// The framebuffer in the kernel's memory.
pub fn base(i: &FbInfo) -> *mut u8 { if i.virt != 0 { i.virt as *mut u8 } else { crate::mm::phys_to_virt(i.phys) } }

pub fn read(off: usize, buf: &mut [u8]) -> usize {
    let Some(i) = info() else { return 0 };
    let n = buf.len().min(size(&i).saturating_sub(off));
    unsafe { core::ptr::copy_nonoverlapping(base(&i).add(off), buf.as_mut_ptr(), n); }
    n
}

pub fn write(off: usize, data: &[u8]) -> usize {
    let Some(i) = info() else { return 0 };
    let n = data.len().min(size(&i).saturating_sub(off));
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), base(&i).add(off), n); }
    n
}

/// struct fb_var_screeninfo (160 bytes)
pub fn vscreeninfo() -> Option<[u8; 160]> {
    let i = info()?;
    let mut b = [0u8; 160];
    let mut w = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    w(0, i.width as u32); w(4, i.height as u32); w(8, i.width as u32); w(12, i.height as u32);
    w(24, i.bpp as u32);
    // red, green, blue, transp bitfields {offset, length, msb_right}
    w(32, i.rshift as u32); w(36, 8); w(44, i.gshift as u32); w(48, 8); w(56, i.bshift as u32); w(60, 8);
    w(80, 0xFFFF_FFFF); w(84, 0xFFFF_FFFF); // height/width in mm unknown
    w(112, 40000); // pixclock
    Some(b)
}

/// struct fb_fix_screeninfo (68 bytes on x86_64 + padding = 80)
pub fn fscreeninfo() -> Option<[u8; 80]> {
    let i = info()?;
    let mut b = [0u8; 80];
    b[..16].copy_from_slice(b"FreeTNU EFI FB\0\0");
    b[16..24].copy_from_slice(&(i.phys).to_le_bytes()); // smem_start
    b[24..28].copy_from_slice(&(size(&i) as u32).to_le_bytes()); // smem_len
    b[36..40].copy_from_slice(&2u32.to_le_bytes()); // visual: TRUECOLOR
    b[48..52].copy_from_slice(&(i.pitch as u32).to_le_bytes()); // line_length
    Some(b)
}
