//! Parts of an address space that have something particular about them: a list
//! of ranges in order, with what each has. Most programs have none.
use alloc::vec::Vec;

#[derive(Clone)]
pub struct Ranges<T>(Vec<(u64, u64, T)>);
impl<T> Default for Ranges<T> { fn default() -> Self { Ranges(Vec::new()) } }

impl<T: Copy + PartialEq> Ranges<T> {
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn all(&self) -> &[(u64, u64, T)] { &self.0 }
    pub fn at(&self, a: u64) -> Option<T> { let i = self.0.partition_point(|r| r.1 <= a); self.0.get(i).filter(|r| r.0 <= a).map(|r| r.2) }
    /// Nothing particular in [start, end) any more, of what `which` says.
    pub fn cut(&mut self, start: u64, end: u64, which: impl Fn(T) -> bool) {
        if self.0.is_empty() { return; }
        self.0 = self.0.iter().flat_map(|r| if which(r.2) { [(r.0, r.1.min(start), r.2), (r.0.max(end), r.1, r.2)] } else { [*r, (0, 0, r.2)] }).filter(|r| r.0 < r.1).collect();
    }
    pub fn set(&mut self, start: u64, end: u64, v: T) {
        self.cut(start, end, |_| true);
        let i = self.0.partition_point(|r| r.0 < start);
        // (neighbours that are the same grow together)
        let (joins, joined) = (i > 0 && self.0[i - 1].1 == start && self.0[i - 1].2 == v, self.0.get(i).is_some_and(|r| r.0 == end && r.2 == v));
        match (joins, joined) {
            (true, true) => { self.0[i - 1].1 = self.0[i].1; self.0.remove(i); }
            (true, false) => self.0[i - 1].1 = end,
            (false, true) => self.0[i].0 = start,
            _ => self.0.insert(i, (start, end, v)),
        }
    }
    /// What was at [from, from + len) is at `to` now.
    pub fn shift(&mut self, from: u64, len: u64, to: u64) {
        let moved: Vec<(u64, u64, T)> = self.0.iter().map(|r| (r.0.max(from), r.1.min(from + len), r.2)).filter(|r| r.0 < r.1).collect();
        self.cut(from, from + len, |_| true);
        for r in moved { self.set(r.0 - from + to, r.1 - from + to, r.2); }
    }
}
