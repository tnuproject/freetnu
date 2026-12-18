//! Hello — sample FreeTNU app package (installed to /Applications/Hello).
#![no_std]
#![no_main]
use tnu::prelude::*;
tnu::entry!(main);
fn main() -> i32 {
    let u = tnu::sys::uname();
    println!("\x1b[1;96mHello from /Applications/Hello!\x1b[0m");
    println!("Running on {} {} as {} — installed with tpkg.", u.sysname, u.release, tnu::users::name_of(tnu::sys::geteuid()));
    0
}
