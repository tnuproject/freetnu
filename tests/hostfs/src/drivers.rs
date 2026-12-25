//! A block device that is a file. With CUT=N in the environment the power
//! fails after N sectors: of what was written since the last flush only a
//! part, chosen by chance (SEED), has reached the disk, in units of ATOM
//! sectors (8: what disks of today write at once).
pub mod block {
    use std::collections::BTreeMap;
    use std::fs::File;
    use std::os::unix::fs::FileExt;
    use std::sync::Mutex;
    struct Img { f: File, cut: Option<u64>, seed: u64, late: BTreeMap<u64, [u8; 512]> }
    static F: Mutex<Vec<Img>> = Mutex::new(Vec::new());
    fn env(n: &str) -> Option<u64> { std::env::var(n).ok()?.parse().ok() }
    pub fn open(p: &str) -> usize {
        let mut g = F.lock().unwrap();
        g.push(Img { f: File::options().read(true).write(true).open(p).unwrap(), cut: env("CUT"), seed: env("SEED").unwrap_or(1) | 1, late: BTreeMap::new() });
        g.len() - 1
    }
    pub fn read(d: usize, off: u64, b: &mut [u8]) -> i64 {
        let g = &F.lock().unwrap()[d];
        if g.f.read_exact_at(b, off).is_err() { return -5; }
        if !g.late.is_empty() {
            assert!(off % 512 == 0 && b.len() % 512 == 0);
            for (s, x) in g.late.range(off / 512..off / 512 + b.len() as u64 / 512) { let o = (s * 512 - off) as usize; b[o..o + 512].copy_from_slice(x); }
        }
        b.len() as i64
    }
    pub fn write(d: usize, off: u64, b: &[u8]) -> i64 {
        let g = &mut F.lock().unwrap()[d];
        if g.cut.is_none() { return g.f.write_all_at(b, off).map_or(-5, |_| b.len() as i64); }
        assert!(off % 512 == 0 && b.len() % 512 == 0);
        for (i, c) in b.chunks_exact(512).enumerate() {
            g.late.insert(off / 512 + i as u64, c.try_into().unwrap());
            let n = g.cut.as_mut().unwrap();
            *n -= 1;
            if *n == 0 {
                let unit = env("ATOM").unwrap_or(8);
                let mut last = u64::MAX;
                for (s, x) in &g.late {
                    if s / unit == last { if g.seed & 0x100 != 0 { g.f.write_all_at(x, s * 512).unwrap(); } continue; }
                    last = s / unit;
                    g.seed ^= g.seed << 13; g.seed ^= g.seed >> 7; g.seed ^= g.seed << 17;
                    if g.seed & 0x100 != 0 { g.f.write_all_at(x, s * 512).unwrap(); }
                }
                std::process::exit(9);
            }
        }
        b.len() as i64
    }
    pub fn flush(d: usize) -> bool {
        let g = &mut F.lock().unwrap()[d];
        for (s, x) in std::mem::take(&mut g.late) { g.f.write_all_at(&x, s * 512).unwrap(); }
        true
    }
    // A flush in the background: it has ended when it is asked for the third time.
    pub fn ticket(_: usize) -> u64 { 1 }
    pub fn landed(d: usize, _: u64) -> Option<bool> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 3 != 2 { return None; }
        Some(flush(d))
    }
    pub fn busy(_: usize) -> bool { false }
    pub fn flush_to(d: usize, _: u64) -> bool { flush(d) }
    pub fn size(d: usize) -> u64 { F.lock().unwrap()[d].f.metadata().unwrap().len() }
    pub fn read_only(_: usize) -> bool { false }
    pub fn name(d: usize) -> String { format!("image{}", d) }
}
