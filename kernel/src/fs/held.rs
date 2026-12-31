//! A lock that counts the changes of what it holds. Who has seen something and
//! the count can tell later, without the lock, whether it is still like that
//! (swift/ways.rs).
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{fence, AtomicU64, Ordering::*};
use spin::{Mutex, MutexGuard};

pub struct Held<T> { turn: AtomicU64, m: Mutex<T> }
pub struct HeldGuard<'a, T> { turn: &'a AtomicU64, g: MutexGuard<'a, T> }

/// What it holds has come to its end.
const OVER: u64 = 1 << 62;

impl<T> Held<T> {
    pub const fn new(v: T) -> Held<T> { Held { turn: AtomicU64::new(0), m: Mutex::new(v) } }
    #[inline] pub fn lock(&self) -> HeldGuard<'_, T> { HeldGuard { turn: &self.turn, g: self.m.lock() } }
    #[inline] pub fn try_lock(&self) -> Option<HeldGuard<'_, T>> { self.m.try_lock().map(|g| HeldGuard { turn: &self.turn, g }) }
    /// See swift::patient.
    pub fn patient(&self) -> Option<HeldGuard<'_, T>> {
        for _ in 0..if crate::arch::smp::count() > 1 { 20_000 } else { 1 } { if let Some(g) = self.try_lock() { return Some(g); } core::hint::spin_loop(); }
        None
    }
    pub fn is_locked(&self) -> bool { self.m.is_locked() }
    pub fn get_mut(&mut self) -> &mut T { *self.turn.get_mut() += 1; self.m.get_mut() }
    /// How often it was changed. With the lock: until now; without: at least.
    #[inline] pub fn turn(&self) -> u64 { self.turn.load(Acquire) }
    /// Nobody finds it any more, and it goes when nobody has the lock.
    pub fn over(&self) { self.turn.store(OVER, Relaxed); fence(SeqCst); }
}
impl<T> Deref for HeldGuard<'_, T> { type Target = T; #[inline] fn deref(&self) -> &T { &self.g } }
impl<T> DerefMut for HeldGuard<'_, T> {
    // (the count comes first: who still sees the old one was here before)
    #[inline] fn deref_mut(&mut self) -> &mut T { self.turn.store(self.turn.load(Relaxed) + 1, Relaxed); fence(Release); &mut self.g }
}
