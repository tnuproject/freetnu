//! The kernel's exported symbols: name -> address, for code that is linked
//! at run time (loadable driver images) and for anything that wants to name
//! an address in the C part of the kernel.
//!
//! build.rs writes the table: every global symbol the C code in compat/
//! defines, every symbol that code takes from the Rust kernel, and the names
//! listed in compat/ksyms.list (Rust functions marked `#[no_mangle]` that
//! loadable code may need although the built-in C code does not). An entry is
//! two 32-bit offsets, each relative to its own position (address, name), so
//! the table needs no relocation when KASLR moves the kernel.
extern "C" {
    static __ksymtab_start: [i32; 0];
    static __ksymtab_end: [i32; 0];
}

fn table() -> &'static [[i32; 2]] {
    unsafe {
        let (s, e) = ((&raw const __ksymtab_start) as *const [i32; 2], (&raw const __ksymtab_end) as *const [i32; 2]);
        core::slice::from_raw_parts(s, e.offset_from(s) as usize)
    }
}

fn entry(e: &[i32; 2]) -> (u64, &'static str) {
    let at = e as *const [i32; 2] as u64;
    let addr = at.wrapping_add(e[0] as i64 as u64);
    let name = (at + 4).wrapping_add(e[1] as i64 as u64) as *const u8;
    let mut n = 0;
    unsafe {
        while *name.add(n) != 0 { n += 1; }
        (addr, core::str::from_utf8_unchecked(core::slice::from_raw_parts(name, n)))
    }
}

/// Number of exported symbols.
pub fn count() -> usize { table().len() }

/// The address of the exported symbol `name` (the table is sorted by name).
pub fn lookup(name: &str) -> Option<u64> {
    let t = table();
    t.binary_search_by(|e| entry(e).1.cmp(name)).ok().map(|i| entry(&t[i]).0)
}

/// The exported symbol at or before `addr` and the distance to it, for
/// messages ("pci_conf_read+0x1c").
pub fn nearest(addr: u64) -> Option<(&'static str, u64)> {
    table().iter().map(entry).filter(|(a, _)| *a <= addr && addr - *a < 0x10000).max_by_key(|(a, _)| *a).map(|(a, n)| (n, addr - a))
}

/// Every exported symbol, in name order.
pub fn all() -> impl Iterator<Item = (u64, &'static str)> { table().iter().map(entry) }

/// For C and for loadable code: `void *freetnu_ksym_lookup(const char *name)`.
#[no_mangle]
pub extern "C" fn freetnu_ksym_lookup(name: *const u8) -> u64 {
    if name.is_null() { return 0; }
    let mut n = 0;
    unsafe {
        while *name.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(name, n)).ok().and_then(lookup).unwrap_or(0)
    }
}
