//! The bytes in a pipe: a ring of memory that is filled and emptied in at most
//! two pieces each time.
use alloc::vec::Vec;

#[derive(Default)]
pub struct Ring { mem: Vec<u8>, at: usize, len: usize }

impl Ring {
    pub const fn new() -> Ring { Ring { mem: Vec::new(), at: 0, len: 0 } }
    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn clear(&mut self) { (self.at, self.len) = (0, 0); }
    /// What it has for memory now.
    pub fn capacity(&self) -> usize { self.mem.capacity() }
    /// How much more goes in without more memory.
    pub fn spare(&self) -> usize { self.mem.capacity() - self.len }

    /// `n` bytes from place `from` on: up to the end of the memory, and the rest.
    fn parts(&self, from: usize, n: usize) -> ((usize, usize), (usize, usize)) {
        let cap = self.mem.capacity();
        let from = if from >= cap { from - cap } else { from };
        let k = n.min(cap - from);
        ((from, k), (0, n - k))
    }
    /// The bytes in it, in order.
    pub fn as_slices(&self) -> (&[u8], &[u8]) {
        let (a, b) = self.parts(self.at, self.len);
        // (what is in the ring was written by `fill`)
        unsafe { (core::slice::from_raw_parts(self.mem.as_ptr().add(a.0), a.1), core::slice::from_raw_parts(self.mem.as_ptr(), b.1)) }
    }
    /// Memory for `n` more bytes. False: there is none.
    pub fn reserve(&mut self, n: usize) -> bool {
        if self.spare() >= n { return true; }
        let mut m: Vec<u8> = Vec::new();
        if m.try_reserve_exact((self.len + n).next_power_of_two().max(4096)).is_err() { return false; }
        let (a, b) = self.as_slices();
        m.extend_from_slice(a);
        m.extend_from_slice(b);
        (self.mem, self.at) = (m, 0);
        true
    }
    /// `n` more bytes, which `f` writes: to where, and which part of them that
    /// is. If it says false, none came in. (There is room: `reserve`.)
    pub fn fill(&mut self, n: usize, mut f: impl FnMut(*mut u8, usize, usize) -> bool) -> bool {
        debug_assert!(self.spare() >= n);
        let (a, b) = self.parts(self.at + self.len, n);
        let p = self.mem.as_mut_ptr();
        if !f(unsafe { p.add(a.0) }, 0, a.1) || b.1 > 0 && !f(p, a.1, b.1) { return false; }
        self.len += n;
        true
    }
    pub fn extend(&mut self, d: &[u8]) -> bool {
        self.reserve(d.len()) && self.fill(d.len(), |to, at, n| { unsafe { core::ptr::copy_nonoverlapping(d.as_ptr().add(at), to, n); } true })
    }
    /// The first `n` bytes are gone.
    pub fn drop_front(&mut self, n: usize) {
        if n >= self.len { return self.clear(); }
        self.at += n;
        if self.at >= self.mem.capacity() { self.at -= self.mem.capacity(); }
        self.len -= n;
    }
    /// These come before all others: they were taken out too early.
    pub fn put_back(&mut self, d: &[u8]) -> bool {
        let mut v: Vec<u8> = Vec::new();
        if v.try_reserve_exact((d.len() + self.len).next_power_of_two().max(4096)).is_err() { return false; }
        v.extend_from_slice(d);
        let (a, b) = self.as_slices();
        v.extend_from_slice(a);
        v.extend_from_slice(b);
        (self.len, self.at) = (v.len(), 0);
        self.mem = v;
        true
    }
    /// A copy of the first `n` bytes.
    pub fn peek(&self, n: usize) -> Vec<u8> {
        let (a, b) = self.as_slices();
        let k = n.min(a.len());
        let mut v = a[..k].to_vec();
        v.extend_from_slice(&b[..(n - k).min(b.len())]);
        v
    }
}
