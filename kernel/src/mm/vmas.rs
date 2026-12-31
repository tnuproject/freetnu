//! The mappings of an address space, sorted by where they start.
//!
//! A browser has thousands of them and changes them all the time; every page
//! fault looks one up. So this is a tree, and nothing here goes through all
//! of it but the search for room, which remembers where there was none.
use super::paging::{Backing, Vma};
use alloc::collections::BTreeMap;

#[derive(Clone)]
pub struct Vmas {
    map: BTreeMap<u64, Vma>,
    /// from the last search below `top`: no free gap in [above, top) is
    /// larger than `gap`
    seen: Seen,
}
#[derive(Clone, Copy)]
struct Seen { top: u64, above: u64, gap: u64 }

impl Vma {
    /// The part of the mapping from `at` on.
    pub fn tail(&self, at: u64) -> Vma {
        let mut b = self.clone();
        match &mut b.backing {
            Backing::File { offset, .. } | Backing::Shm { offset, .. } | Backing::Dev { offset, .. } => *offset += at - self.start,
            Backing::Phys { base, .. } => *base += at - self.start,
            Backing::Anon => {}
        }
        b.start = at;
        b
    }
}

impl Vmas {
    pub const fn new() -> Vmas { Vmas { map: BTreeMap::new(), seen: Seen { top: 0, above: 0, gap: 0 } } }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Vma> { self.map.values() }

    /// The mapping `addr` is in.
    pub fn at(&self, addr: u64) -> Option<&Vma> { self.map.range(..=addr).next_back().map(|(_, m)| m).filter(|m| addr < m.end) }

    /// The mappings that have a part in [start, end).
    pub fn over(&self, start: u64, end: u64) -> impl Iterator<Item = &Vma> {
        let first = self.at(start).map_or(start, |m| m.start);
        self.map.range(first..end.max(first)).map(|(_, m)| m)
    }

    /// Those from `at` on, and the last one before it.
    pub fn iter_from(&self, at: u64) -> impl Iterator<Item = &Vma> { self.map.range(at..).map(|(_, m)| m) }
    pub fn before(&self, at: u64) -> Option<&Vma> { self.map.range(..at).next_back().map(|(_, m)| m) }
    /// The mapping that begins at `start` begins at `at` now, below.
    pub fn lower(&mut self, start: u64, at: u64) { if let Some(mut m) = self.map.remove(&start) { m.start = at; self.put(m); } }
    /// Give [start, end) marks, or take them.
    pub fn mark(&mut self, start: u64, end: u64, set: u8, clear: u8) {
        self.each(start, end, |mut m| { m.marks = m.marks & !clear | set; Some(m) });
        self.merge(start, end);
    }

    /// The one that ends at `end`.
    pub fn ending_at(&mut self, end: u64) -> Option<&mut Vma> { self.map.range_mut(..end).next_back().map(|(_, m)| m).filter(|m| m.end == end) }

    fn put(&mut self, m: Vma) { self.map.insert(m.start, m); }

    pub fn len(&self) -> usize { self.map.len() }

    /// Add a mapping; the range is free.
    pub fn add(&mut self, m: Vma) {
        let start = m.start;
        self.put(m);
        self.merge(start, start);
    }

    /// The mapping that begins at `start` ends at `end` now.
    pub fn grow(&mut self, start: u64, end: u64) {
        if let Some(m) = self.map.get_mut(&start) { m.end = end; }
        self.merge(start, start);
    }

    /// Anonymous neighbours that differ in nothing are one mapping, as on
    /// Linux: mremap may name several at once, and there are fewer. Looks at
    /// the mappings from the one before `start` to the one after `end`.
    fn merge(&mut self, start: u64, end: u64) {
        let Some(mut at) = self.map.range(..start).next_back().or_else(|| self.map.range(start..).next()).map(|(k, _)| *k) else { return };
        while at <= end {
            let Some((&k, next)) = self.map.range(at + 1..).next() else { return };
            let a = &self.map[&at];
            if a.end == next.start && a.prot == next.prot && a.name == next.name && a.marks == next.marks && matches!((&a.backing, &next.backing), (Backing::Anon, Backing::Anon)) {
                let e = next.end;
                self.map.remove(&k);
                if let Some(a) = self.map.get_mut(&at) { a.end = e; }
            } else { at = k; }
        }
    }

    /// Take out the mappings of [start, end), or their parts in it.
    pub fn cut(&mut self, start: u64, end: u64) {
        self.each(start, end, |_| None);
        if end >= self.seen.above {
            let lo = self.map.range(..end).next_back().map_or(0, |(_, m)| m.end);
            let hi = self.map.range(end..).next().map_or(u64::MAX, |(k, _)| *k);
            self.seen.gap = self.seen.gap.max(hi.saturating_sub(lo));
        }
    }

    /// Give [start, end) another protection. False if parts are not mapped.
    pub fn protect(&mut self, start: u64, end: u64, prot: u32) -> bool {
        let mut covered = 0;
        self.each(start, end, |mut m| { covered += m.end - m.start; m.prot = prot; Some(m) });
        self.merge(start, end);
        covered == end - start
    }

    /// Replace what is mapped in [start, end), split at the two ends.
    fn each(&mut self, start: u64, end: u64, mut f: impl FnMut(Vma) -> Option<Vma>) {
        let mut from = start;
        while from < end {
            let Some(k) = self.over(from, end).next().map(|m| m.start) else { return };
            let Some(mut m) = self.map.remove(&k) else { return };
            let to = m.end.min(end);
            if m.end > end { self.put(m.tail(end)); m.end = end; }
            if m.start < start { let t = m.tail(start); m.end = start; self.put(m); m = t; }
            if let Some(m) = f(m) { self.put(m); }
            from = to;
        }
    }

    /// A free gap of `len` bytes in [bottom, top), the highest one.
    pub fn room(&mut self, len: u64, bottom: u64, top: u64) -> Option<u64> {
        let s = self.seen;
        let (mut t, mut gap) = if s.top == top && len > s.gap { (s.above, s.gap) } else { (top, 0) };
        for m in self.map.range(..t).rev().map(|(_, m)| m) {
            let free = t.saturating_sub(m.end);
            if free >= len { break; }
            gap = gap.max(free);
            t = t.min(if m.marks & super::paging::GROWS != 0 { m.start.saturating_sub(super::paging::GUARD_GAP) } else { m.start });
            if t < bottom + len { return None; }
        }
        self.seen = Seen { top, above: t, gap };
        (t >= bottom + len).then(|| t - len)
    }
}

/// At boot: the same steps on the tree and on a plain table of pages.
pub fn selftest() -> bool {
    const N: usize = 96;
    let mut v = Vmas::new();
    let mut want = [0u8; N]; // the protection of each page, 0: free
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    for _ in 0..500 {
        let a = rnd(N as u64) as usize;
        let n = (1 + rnd(12) as usize).min(N - a);
        let (s, e) = ((a as u64) << 12, ((a + n) as u64) << 12);
        let prot = 1 + rnd(3) as u32;
        match rnd(4) {
            0 => { v.cut(s, e); want[a..a + n].fill(0); }
            1 => {
                let whole = want[a..a + n].iter().all(|p| *p != 0);
                if v.protect(s, e, prot) != whole { return false; }
                for p in &mut want[a..a + n] { if *p != 0 { *p = prot as u8; } }
            }
            2 => {
                let free = want[a..a + n].iter().all(|p| *p == 0);
                if v.over(s, e).next().is_none() != free { return false; }
                if free { v.add(Vma { start: s, end: e, prot, backing: Backing::Phys { base: s, end: u64::MAX }, name: "", marks: 0 }); want[a..a + n].fill(prot as u8); }
            }
            _ => {
                let best = (0..=N - n).rev().find(|i| want[*i..i + n].iter().all(|p| *p == 0));
                let got = v.room((n as u64) << 12, 0, (N as u64) << 12);
                if got != best.map(|i| (i as u64) << 12) { return false; }
                if let Some(s) = got {
                    v.add(Vma { start: s, end: s + ((n as u64) << 12), prot, backing: Backing::Anon, name: "", marks: 0 });
                    want[(s >> 12) as usize..][..n].fill(prot as u8);
                }
            }
        }
        for (i, w) in want.iter().enumerate() {
            let at = (i as u64) << 12;
            let m = v.at(at + 0xfff);
            if m.map_or(0, |m| m.prot as u8) != *w { return false; }
            if let Some(Vma { start, backing: Backing::Phys { base, .. }, .. }) = m { if start != base { return false; } }
        }
    }
    true
}
