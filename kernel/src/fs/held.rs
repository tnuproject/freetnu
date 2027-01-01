//! A lock that counts the changes of what it holds. Who has seen something and
//! the count can tell later, without the lock, whether it is still like that
//! (swift/ways.rs).
use core::ops::{Deref, DerefMut};
use core::cell::UnsafeCell;
use core::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering::*};

/// `who`: how many look at it together (`share`), or `ONE`, who may change it.
pub struct Held<T> { turn: AtomicU64, who: AtomicU32, v: UnsafeCell<T> }
pub struct HeldGuard<'a, T> { of: &'a Held<T> }
pub struct SharedGuard<'a, T> { of: &'a Held<T> }
unsafe impl<T: Send> Send for Held<T> {}
unsafe impl<T: Send + Sync> Sync for Held<T> {}

const ONE: u32 = 1 << 31;
/// Somebody waits for all of it: no more who look.
const WANTED: u32 = 1 << 30;

/// What it holds has come to its end.
const OVER: u64 = 1 << 62;

impl<T> Held<T> {
    pub const fn new(v: T) -> Held<T> { Held { turn: AtomicU64::new(0), who: AtomicU32::new(0), v: UnsafeCell::new(v) } }
    #[inline] pub fn lock(&self) -> HeldGuard<'_, T> {
        if self.who.compare_exchange_weak(0, ONE, Acquire, Relaxed).is_err() { self.wait(); }
        HeldGuard { of: self }
    }
    #[inline(never)]
    fn wait(&self) {
        loop {
            let w = self.who.load(Relaxed);
            if w & !WANTED == 0 { if self.who.compare_exchange_weak(w, ONE, Acquire, Relaxed).is_ok() { return; } }
            else if w & (WANTED | ONE) == 0 { self.who.fetch_or(WANTED, Relaxed); }
            core::hint::spin_loop();
        }
    }
    #[inline] pub fn try_lock(&self) -> Option<HeldGuard<'_, T>> {
        let w = self.who.load(Relaxed);
        (w & !WANTED == 0 && self.who.compare_exchange(w, ONE, Acquire, Relaxed).is_ok()).then(|| HeldGuard { of: self })
    }
    /// To look at it, together with others who do.
    #[inline] pub fn share(&self) -> Option<SharedGuard<'_, T>> {
        if self.who.load(Relaxed) & (ONE | WANTED) != 0 { return None; }
        if self.who.fetch_add(1, Acquire) & ONE != 0 { self.who.fetch_sub(1, Relaxed); return None; }
        Some(SharedGuard { of: self })
    }
    /// See swift::patient.
    pub fn patient(&self) -> Option<HeldGuard<'_, T>> {
        for _ in 0..if crate::arch::smp::count() > 1 { 20_000 } else { 1 } { if let Some(g) = self.try_lock() { return Some(g); } core::hint::spin_loop(); }
        None
    }
    pub fn is_locked(&self) -> bool { self.who.load(Relaxed) & !WANTED != 0 }
    pub fn get_mut(&mut self) -> &mut T { *self.turn.get_mut() += 1; self.v.get_mut() }
    /// How often it was changed. With the lock: until now; without: at least.
    #[inline] pub fn turn(&self) -> u64 { self.turn.load(Acquire) }
    /// Nobody finds it any more, and it goes when nobody has the lock.
    pub fn over(&self) { self.turn.store(OVER, Relaxed); fence(SeqCst); }
}
impl<T> Drop for HeldGuard<'_, T> { #[inline] fn drop(&mut self) { self.of.who.fetch_and(!(ONE | WANTED), Release); } }
impl<T> Drop for SharedGuard<'_, T> { #[inline] fn drop(&mut self) { self.of.who.fetch_sub(1, Release); } }
impl<T> Deref for SharedGuard<'_, T> { type Target = T; #[inline] fn deref(&self) -> &T { unsafe { &*self.of.v.get() } } }
impl<T> Deref for HeldGuard<'_, T> { type Target = T; #[inline] fn deref(&self) -> &T { unsafe { &*self.of.v.get() } } }
impl<T> DerefMut for HeldGuard<'_, T> {
    // (the count comes first: who still sees the old one was here before)
    #[inline] fn deref_mut(&mut self) -> &mut T { self.of.turn.store(self.of.turn.load(Relaxed) + 1, Relaxed); fence(Release); unsafe { &mut *self.of.v.get() } }
}
