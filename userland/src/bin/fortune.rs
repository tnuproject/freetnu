//! fortune — sample legacy package depending on fortune-data.
#![no_std]
#![no_main]
use tnu::prelude::*;
tnu::entry!(main);
fn main() -> i32 {
    let Ok(d) = tnu::fs::read_to_string("/usr/share/fortune/fortunes") else { eprintln!("fortune: no fortunes installed (tpkg install fortune-data)"); return 1 };
    let items: Vec<&str> = d.split("\n%\n").filter(|s| !s.trim().is_empty()).collect();
    if items.is_empty() { return 1; }
    let mut b = [0u8; 4];
    if let Ok(f) = tnu::fs::File::open("/dev/urandom") { tnu::sys::read(f.fd, &mut b); }
    println!("{}", items[u32::from_le_bytes(b) as usize % items.len()].trim());
    0
}
