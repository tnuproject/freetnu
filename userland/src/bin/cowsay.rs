//! cowsay — sample "legacy" POSIX package (installed to /usr/bin).
#![no_std]
#![no_main]
use tnu::prelude::*;
tnu::entry!(main);
fn main() -> i32 {
    let a = tnu::env::args();
    let msg = if a.len() > 1 { a[1..].join(" ") } else { String::from_utf8_lossy(&tnu::io::Reader::new(0).read_all()).trim().to_string() };
    let lines: Vec<String> = msg.lines().map(String::from).collect();
    let w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    println!(" {}", "_".repeat(w + 2));
    for (i, l) in lines.iter().enumerate() {
        let (o, c) = if lines.len() == 1 { ('<', '>') } else if i == 0 { ('/', '\\') } else if i + 1 == lines.len() { ('\\', '/') } else { ('|', '|') };
        println!("{} {:<w$} {}", o, l, c, w = w);
    }
    println!(" {}", "-".repeat(w + 2));
    println!("        \\   ^__^\n         \\  (oo)\\_______\n            (__)\\       )\\/\\\n                ||----w |\n                ||     ||");
    0
}
