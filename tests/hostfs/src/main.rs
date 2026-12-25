//! hostfs FS IMAGE COMMAND ...: the kernel's file system code on an image file.
//!
//!   ls PATH | cat PATH | stat PATH      read
//!   sum                                 checksum, mode, owner and links of every file
//!   work SEED ROUNDS                    many random changes, compared with a model
//!   mkfs                                make one
extern crate alloc;
mod drivers;
mod fs;
mod time { pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() } }
mod mm { pub mod swap { #[allow(dead_code)] #[derive(Clone, Copy)] pub struct Extent { pub first: u32, pub at: u64, pub pages: u32 } } }
#[macro_export]
macro_rules! klog { ($($a:tt)*) => { eprintln!("kernel: {}", format!($($a)*)) } }
use fs::diskfs::DiskFs;
use fs::ext2::{self, FT_DIR, FT_REG, FT_SYMLINK, S_IFDIR, S_IFREG};
use std::collections::BTreeMap;

/// "ext" or "ntfs" on an image.
fn mount(kind: &str, img: usize) -> Box<dyn DiskFs> {
    match kind {
        "ntfs" => Box::new(fs::ntfs::Ntfs::mount(img, fs::ntfs::Owner { uid: 0, gid: 0, fmask: 0o022, dmask: 0o022 }).unwrap()),
        _ => Box::new(ext2::Fs::mount(img).unwrap()),
    }
}

fn find(fs: &mut dyn DiskFs, path: &str) -> u32 {
    let mut at = fs.root();
    for c in path.split('/').filter(|c| !c.is_empty()) { at = fs.read_dir(at).unwrap().into_iter().find(|e| e.0 == c).unwrap_or_else(|| panic!("{}: not found", path)).1; }
    at
}
fn hash(d: &[u8]) -> u64 { d.iter().fold(0xcbf29ce484222325, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3)) }

fn walk(fs: &mut dyn DiskFs, ino: u32, path: &str, out: &mut Vec<String>) {
    let mut l = fs.read_dir(ino).unwrap();
    l.sort();
    for (n, i, t) in l {
        let p = format!("{}/{}", path, n);
        let m = fs.meta(i).unwrap();
        let x: Vec<String> = fs.read_xattrs(i).unwrap().iter().map(|(k, v)| format!("{}={:x}", k, hash(v))).collect();
        let what = match t { FT_DIR => String::from("dir"), FT_SYMLINK => format!("-> {}", fs.read_link(i).unwrap()), FT_REG => { let d = fs.read_file(i).unwrap(); assert_eq!(d.len() as u64, m.size); format!("{} {:016x}", d.len(), hash(&d)) } t => format!("type {}", t) };
        out.push(format!("{:o} {}:{} {} {} {} {}", m.mode, m.uid, m.gid, m.links, p, what, x.join(",")));
        if t == FT_DIR { walk(fs, i, &p, out); }
    }
}

struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) } }

#[derive(Default)]
struct Dir { ino: u32, parent: u32, kids: BTreeMap<String, (u32, u8)> }

/// Random changes, as the kernel makes them at a sync: all of a round, then
/// the directories, then a commit.
fn work(kind: &str, img: usize, seed: u64, rounds: u64) {
    let ntfs = kind == "ntfs";
    let mut r = Rng(seed * 2 + 1);
    let mut files: BTreeMap<u32, (Vec<u8>, u16, Vec<(String, Vec<u8>)>)> = BTreeMap::new();
    let mut dirs: BTreeMap<u32, Dir> = BTreeMap::new();
    {
        let mut fs = mount(kind, img);
        assert!(!fs.read_only(), "mounted read-only");
        let mut todo = vec![(fs.root(), fs.root())];
        while let Some((i, p)) = todo.pop() {
            let kids: BTreeMap<String, (u32, u8)> = fs.read_dir(i).unwrap().into_iter().map(|(n, i, t)| (n, (i, t))).collect();
            for (c, t) in kids.values() {
                if *t == FT_DIR { todo.push((*c, i)); }
                if *t == FT_REG { let m = fs.meta(*c).unwrap(); if m.links == 1 { files.insert(*c, (fs.read_file(*c).unwrap(), m.mode, fs.read_xattrs(*c).unwrap())); } }
            }
            dirs.insert(i, Dir { ino: i, parent: p, kids });
        }
        fs.commit().unwrap();
    }
    // several commits to a mount; it ends properly, or as if the power had failed
    let mut kept: Option<Box<dyn DiskFs>> = None;
    for round in 0..rounds {
        let mut fs = kept.take().unwrap_or_else(|| mount(kind, img));
        let mut dirty: std::collections::BTreeSet<u32> = Default::default();
        for _ in 0..r.below(60) + 1 {
            let dn: Vec<u32> = dirs.keys().copied().collect();
            let d = dn[r.below(dn.len() as u64) as usize];
            match r.below(12) {
                0 => {
                    let ino = fs.alloc_inode(S_IFDIR | 0o755, d).unwrap();
                    let name = format!("dir-{:x}", r.next() & 0xffff_ffff);
                    dirs.get_mut(&d).unwrap().kids.insert(name, (ino, FT_DIR));
                    dirs.insert(ino, Dir { ino, parent: d, kids: BTreeMap::new() });
                    dirty.insert(d); dirty.insert(ino);
                }
                1..=4 => {
                    let many = if r.below(8) == 0 { r.below(400) } else { 1 };
                    for _ in 0..many {
                        let ino = fs.alloc_inode(S_IFREG | 0o644, d).unwrap();
                        let len = if many > 1 { r.below(100) } else { match r.below(4) { 0 => r.below(60), 1 => r.below(200), 2 => r.below(9000), _ => r.below(3 << 20) } } as usize;
                        let s = r.next();
                        let data: Vec<u8> = (0..len).map(|i| ((i as u64).wrapping_mul(s | 1) >> 7) as u8).collect();
                        fs.write_file(ino, &data, 0).unwrap();
                        let name = format!("file-{:x}-{}", r.next() & 0xffff_ffff, "x".repeat(r.below(80) as usize));
                        dirs.get_mut(&d).unwrap().kids.insert(name, (ino, FT_REG));
                        files.insert(ino, (data, 0o644, Vec::new()));
                    }
                    dirty.insert(d);
                }
                5 | 6 => {
                    let l: Vec<u32> = files.keys().copied().collect();
                    if l.is_empty() { continue; }
                    let i = l[r.below(l.len() as u64) as usize];
                    let f = &mut files.get_mut(&i).unwrap().0;
                    let from = r.below(f.len() as u64 + 1) as usize;
                    let add = r.below(200_000) as usize;
                    let b = r.next() as u8;
                    f.truncate(from); f.resize(from + add, b);
                    fs.write_file(i, f, from).unwrap();
                }
                7 | 8 => {
                    // pages in place, holes, cuts
                    let l: Vec<u32> = files.keys().copied().collect();
                    if l.is_empty() { continue; }
                    let i = l[r.below(l.len() as u64) as usize];
                    let f = &mut files.get_mut(&i).unwrap().0;
                    let size = if r.below(3) == 0 { r.below(4 << 20) as usize } else { f.len() };
                    if size < f.len() && size % 4096 != 0 { let e = (size + 4095) / 4096 * 4096; if f.len() > e { f.truncate(e); } }
                    let old = f.len();
                    f.resize(size, 0);
                    let mut idx: std::collections::BTreeSet<u64> = (0..r.below(20)).map(|_| r.below(size as u64 / 4096 + 1)).filter(|i| i * 4096 < size as u64).collect();
                    // (the kernel writes the page that a cut or a growth changes)
                    if size != old && old > 0 { let k = (old.min(size) as u64).saturating_sub(1) / 4096; if k * 4096 < size as u64 { idx.insert(k); } }
                    let b = r.next() as u8;
                    let mut pages: Vec<(u64, Vec<u8>)> = Vec::new();
                    for k in idx {
                        let s = k as usize * 4096;
                        let e = (s + 4096).min(size);
                        if r.below(2) == 0 { for x in &mut f[s..e] { *x = b; } }
                        let mut p = f[s..e].to_vec(); p.resize(4096, 0);
                        pages.push((k, p));
                    }
                    let refs: Vec<(u64, &[u8])> = pages.iter().map(|(k, p)| (*k, p.as_slice())).collect();
                    fs.write_pages(i, &refs, size as u64).unwrap();
                }
                9 => {
                    let l: Vec<u32> = files.keys().copied().collect();
                    if l.is_empty() { continue; }
                    let i = l[r.below(l.len() as u64) as usize];
                    let n = r.below(6);
                    let x: Vec<(String, Vec<u8>)> = (0..n).map(|k| (format!("user.k{}", k), vec![r.next() as u8; r.below(120) as usize])).collect();
                    fs.write_xattrs(i, &x).unwrap();
                    files.get_mut(&i).unwrap().2 = x;
                }
                10 => {
                    let t = "t".repeat(r.below(200) as usize + 1);
                    let ino = fs.alloc_inode(ext2::S_IFLNK | 0o777, d).unwrap();
                    fs.write_link(ino, &t).unwrap();
                    fs.set_meta(ino, ext2::S_IFLNK | 0o777, 0, 0, 1, 1).unwrap();
                    dirs.get_mut(&d).unwrap().kids.insert(format!("link-{:x}", r.next() & 0xffff_ffff), (ino, FT_SYMLINK));
                    dirty.insert(d);
                }
                _ => {
                    // delete something (a file, or an empty directory)
                    let kids: Vec<(String, (u32, u8))> = dirs[&d].kids.iter().map(|(n, v)| (n.clone(), *v)).collect();
                    if kids.is_empty() { continue; }
                    for _ in 0..r.below(kids.len() as u64 / 2 + 2) {
                        let (n, (i, t)) = kids[r.below(kids.len() as u64) as usize].clone();
                        if !dirs[&d].kids.contains_key(&n) || i < if ntfs { 24 } else { 12 } { continue; }
                        if t == FT_REG && !files.contains_key(&i) { continue; }
                        if t == FT_DIR { if !dirs[&i].kids.is_empty() { continue; } dirs.remove(&i); dirty.remove(&i); }
                        files.remove(&i);
                        fs.free_inode(i).unwrap();
                        dirs.get_mut(&d).unwrap().kids.remove(&n);
                        dirty.insert(d);
                    }
                }
            }
        }
        for d in dirty {
            let d = &dirs[&d];
            let l: Vec<(String, u32, u8)> = d.kids.iter().map(|(n, (i, t))| (n.clone(), *i, *t)).collect();
            fs.write_dir(d.ino, d.parent, &l).unwrap();
            let subs = l.iter().filter(|e| e.2 == FT_DIR).count() as u16;
            fs.set_meta(d.ino, S_IFDIR | 0o755, 0, 0, 1_700_000_000, 2 + subs).unwrap();
        }
        for i in files.keys() { let m = fs.meta(*i).unwrap(); if m.links == 0 { fs.set_meta(*i, m.mode, 1000, 1000, 1_700_000_000, 1).unwrap(); } }
        // (sometimes it is still under way while the next changes are made)
        if round % 2 == 0 && round % 9 != 4 { fs.begin().unwrap(); for _ in 0..r.below(6) { let n = fs.last().0; let _ = fs.step(n); ext2::MOVE_FROM.store(if r.below(2) == 0 { 0 } else { 1000 }, std::sync::atomic::Ordering::Relaxed); for _ in 0..r.below(12) { fs.tend().unwrap(); } } } else { fs.commit().unwrap(); }
        match round % 9 { _ if std::env::var("REMOUNT").is_ok() => {} 4 => {} 8 => fs.settle().unwrap(), _ => kept = Some(fs) }
    }
    if let Some(mut fs) = kept { fs.settle().unwrap(); }
    mount(kind, img).settle().unwrap();
    let mut fs = mount(kind, img);
    for (i, (d, _, x)) in &files {
        let got = fs.read_file(*i).unwrap();
        assert_eq!(got.len(), d.len(), "size of inode {}", i);
        assert!(got == *d, "contents of inode {}: first difference at {:?}", i, got.iter().zip(d).position(|(a, b)| a != b));
        let mut p = vec![0u8; 8 * 4096];
        fs.read_pages(*i, 0, &mut p).unwrap();
        let n = d.len().min(p.len());
        assert!(p[..n] == d[..n], "pages of inode {}", i);
        let mut a = fs.read_xattrs(*i).unwrap(); a.sort();
        let mut b = x.clone(); b.sort();
        assert!(a == b, "attributes of inode {}", i);
    }
    for d in dirs.values() {
        let got: BTreeMap<String, (u32, u8)> = fs.read_dir(d.ino).unwrap().into_iter().map(|(n, i, t)| (n, (i, t))).collect();
        assert!(got == d.kids, "directory {}", d.ino);
    }
    println!("work: {} files, {} directories, {} free blocks: as they should be", files.len(), dirs.len(), fs.space().free);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = drivers::block::open(&a[2]);
    let kind = a[1].as_str();
    let arg = |i: usize| a.get(i).map(|s| s.as_str()).unwrap_or("");
    match arg(3) {
        "mkfs" => ext2::mkfs(img, "test").unwrap(),
        "work" => work(kind, img, arg(4).parse().unwrap(), arg(5).parse().unwrap()),
        c => {
            let mut fs = mount(kind, img);
            let x = fs.space();
            eprintln!("{}: {} blocks of {}, {} free, read-only: {}", fs.name(), x.blocks, x.bs, x.free, fs.read_only());
            match c {
                "ls" => { let i = find(fs.as_mut(), arg(4)); for e in fs.read_dir(i).unwrap() { println!("{} {} {}", e.1, e.2, e.0); } }
                "cat" => { use std::io::Write; let i = find(fs.as_mut(), arg(4)); std::io::stdout().write_all(&fs.read_file(i).unwrap()).unwrap(); }
                "sum" => { let mut o = Vec::new(); let root = fs.root(); walk(fs.as_mut(), root, "", &mut o); for l in o { println!("{}", l); } }
                "commit" => { fs.commit().unwrap(); fs.settle().unwrap(); }
                _ => panic!("what?"),
            }
        }
    }
}
