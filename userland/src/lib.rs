//! libtnu — FreeTNU's native userspace runtime (syscalls, allocator, I/O,
//! process, filesystem and terminal helpers). Every FreeTNU program links it.
#![no_std]

extern crate alloc;

pub mod sys;
pub mod apps;
pub mod io;
pub mod fs;
pub mod process;
pub mod env;
pub mod term;
pub mod time;
pub mod users;
pub mod sha256;
pub mod tar;
pub mod util;
pub mod snap;
pub mod tui;
pub mod nc;
pub mod net;
pub mod inflate;
pub mod sign;
pub mod diskfmt;
pub mod dbus;
pub mod obex;
pub mod sudoers;
pub mod polkit;
pub mod kbd;
pub mod bootd;
pub mod units;
pub mod setup;
pub mod regex;
pub mod posix;
pub mod parts;
pub mod disks;
pub mod systems;
pub mod roff;
pub mod man;
/// Firewall rule syntax, shared with the kernel's packet filter.
#[path = "../../kernel/src/net/fwrule.rs"]
pub mod fwrule;
pub mod merge;
mod rt;

pub use alloc::{borrow::ToOwned, boxed::Box, collections, format, string::{String, ToString}, vec, vec::Vec};

pub mod prelude {
    pub use crate::{print, println, eprint, eprintln};
    pub use alloc::{borrow::ToOwned, boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
}

/// Declare the program entry point: `tnu::entry!(main);` with `fn main() -> i32`.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[no_mangle]
        pub extern "C" fn tnu_main() -> i32 { $main() }
    };
}
