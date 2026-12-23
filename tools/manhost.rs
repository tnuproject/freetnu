//! The manual page formatter of man(1) (userland/src/roff.rs) on the build
//! host: used by tools/check_man.py, and handy for reading a page while
//! writing it.
//!
//!     rustc --edition 2021 -O tools/manhost.rs -o build/manhost
//!     build/manhost render [-w WIDTH] [-a] FILE     formatted page (-a: with bold and underline)
//!     build/manhost lint FILE...                    FILE:LINE: problem; exit status 1 if there is any
//!     build/manhost xrefs FILE...                   FILE<tab>NAME<tab>SECTION<tab>LINE of every .Xr
//!     build/manhost whatis FILE...                  FILE<tab>NAMES<tab>DESCRIPTION, or FILE<tab>.so<tab>TARGET
//!     build/manhost info FILE...                    FILE<tab>TITLE<tab>SECTION<tab>mdoc|man<tab>NAMES<tab>DESCRIPTION
extern crate alloc;

#[path = "../userland/src/roff.rs"]
mod roff;

use std::io::Read;

fn read(path: &str) -> String {
    let mut d = Vec::new();
    match std::fs::File::open(path) {
        Ok(mut f) => { f.read_to_end(&mut d).ok(); }
        Err(e) => { eprintln!("manhost: {}: {}", path, e); std::process::exit(2); }
    }
    String::from_utf8_lossy(&d).into_owned()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let usage = || -> ! { eprintln!("usage: manhost render [-w WIDTH] [-a] FILE | lint FILE... | xrefs FILE... | whatis FILE... | info FILE..."); std::process::exit(2) };
    if a.len() < 3 { usage(); }
    let opt = roff::Options { width: 78, ansi: false, os: "FreeTNU" };
    match a[1].as_str() {
        "render" => {
            let (mut width, mut ansi, mut file) = (78, false, None);
            let mut i = 2;
            while i < a.len() {
                match a[i].as_str() {
                    "-w" => { i += 1; width = a.get(i).and_then(|s| s.parse().ok()).unwrap_or(78); }
                    "-a" => ansi = true,
                    f => file = Some(f.to_string()),
                }
                i += 1;
            }
            let Some(f) = file else { usage() };
            print!("{}", roff::render(&read(&f), &roff::Options { width, ansi, os: "FreeTNU" }).text);
        }
        "lint" => {
            let mut bad = false;
            for f in &a[2..] {
                let src = read(f);
                if roff::so_target(&src).is_some() { continue; }
                let p = roff::render(&src, &opt);
                for (line, m) in &p.problems { println!("{}:{}: {}", f, line, m); bad = true; }
                if p.title.is_empty() { println!("{}:0: no title (.Dt or .TH)", f); bad = true; }
            }
            if bad { std::process::exit(1); }
        }
        "xrefs" => for f in &a[2..] {
            for (n, s, l) in roff::render(&read(f), &opt).xrefs { println!("{}\t{}\t{}\t{}", f, n, s, l); }
        },
        "whatis" => for f in &a[2..] {
            let src = read(f);
            if let Some(t) = roff::so_target(&src) { println!("{}\t.so\t{}", f, t); continue; }
            match roff::name_line(&src) {
                Some((names, desc)) => println!("{}\t{}\t{}", f, names.join(", "), desc),
                None => println!("{}\t\t", f),
            }
        },
        // FILE<tab>TITLE<tab>SECTION<tab>mdoc|man<tab>NAMES<tab>DESCRIPTION
        "info" => for f in &a[2..] {
            let src = read(f);
            if let Some(t) = roff::so_target(&src) { println!("{}\t.so\t{}", f, t); continue; }
            let p = roff::render(&src, &opt);
            let (names, desc) = roff::name_line(&src).unwrap_or_default();
            println!("{}\t{}\t{}\t{}\t{}\t{}", f, p.title, p.section, if p.mdoc { "mdoc" } else { "man" }, names.join(", "), desc);
        },
        _ => usage(),
    }
}
