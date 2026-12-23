//! Physically contiguous memory for graphics drivers.
//!
//! A GPU works faster, and some of its tables only work, with memory in
//! blocks of 64 KiB or 2 MiB. The frame allocator (pmm.rs) hands out single
//! frames from a free list, in which contiguous runs cannot be found again.
//! This allocator takes 2 MiB blocks out of memory that was never used yet
//! (`pmm::take_run`) and cuts them up; when there is none left, only single
//! frames can be had, and the drivers fall back to those (TTM asks for
//! smaller and smaller blocks).
//!
//! Frames come back one at a time (`free_page`), whichever way they were
//! asked for. A block that is free again is kept for the next request, up to
//! `KEEP` of them; the others go back to the frame allocator.
use super::pmm;
use alloc::collections::BTreeMap;
use spin::Mutex;

const BLOCK: u64 = 2 << 20;
const PER: usize = 512;
const KEEP: usize = 16;

struct Block { free: usize, used: [u64; PER / 64] }

impl Block {
    fn range(&self, at: usize, n: usize) -> bool { (at..at + n).all(|i| self.used[i / 64] >> (i % 64) & 1 == 0) }
    fn set(&mut self, at: usize, n: usize, on: bool) {
        for i in at..at + n {
            let bit = 1u64 << (i % 64);
            if on { self.used[i / 64] |= bit; } else { self.used[i / 64] &= !bit; }
        }
    }
    fn find(&self, n: usize, align: usize) -> Option<usize> {
        if self.free < n { return None; }
        let mut i = 0;
        while i + n <= PER {
            if n == 1 && self.used[i / 64] == u64::MAX { i = (i / 64 + 1) * 64; continue; }
            if self.range(i, n) { return Some(i); }
            i += align.max(1);
        }
        None
    }
}

struct State {
    blocks: BTreeMap<u64, Block>,
    empty: usize,
}

static STATE: Mutex<State> = Mutex::new(State { blocks: BTreeMap::new(), empty: 0 });

/// `n` contiguous frames aligned to `align` frames (a power of two), the last
/// byte at or below `high`. Contents undefined.
pub fn alloc(n: usize, align: usize, high: u64) -> Option<u64> {
    if n == 0 || !align.is_power_of_two() { return None; }
    if n == 1 && align == 1 && high == u64::MAX { return pmm::alloc(); }
    let mut s = STATE.lock();
    if n <= PER && align <= PER {
        let hit = s.blocks.iter().filter(|(b, _)| **b + BLOCK - 1 <= high).find_map(|(b, k)| k.find(n, align).map(|i| (*b, i)));
        if let Some((b, i)) = hit {
            let k = s.blocks.get_mut(&b).unwrap();
            let was_empty = k.free == PER;
            k.set(i, n, true);
            k.free -= n;
            if was_empty { s.empty -= 1; }
            return Some(b + i as u64 * 4096);
        }
    }
    let blocks = n.div_ceil(PER);
    let base = pmm::take_run(blocks as u64 * PER as u64, (align as u64).max(PER as u64), high)?;
    let mut left = n;
    for i in 0..blocks {
        let take = left.min(PER);
        let mut k = Block { free: PER - take, used: [0; PER / 64] };
        k.set(0, take, true);
        left -= take;
        s.blocks.insert(base + i as u64 * BLOCK, k);
    }
    Some(base)
}

/// Give one frame back. False: it was not from here (nor from
/// `pmm::alloc`, as far as this allocator can tell).
fn give(pa: u64) -> bool {
    let mut s = STATE.lock();
    let b = pa & !(BLOCK - 1);
    let i = ((pa - b) / 4096) as usize;
    let Some(k) = s.blocks.get_mut(&b) else { return false };
    if k.used[i / 64] >> (i % 64) & 1 == 0 {
        crate::klog!("contig: frame {:#x} freed twice", pa);
        return true;
    }
    k.set(i, 1, false);
    k.free += 1;
    if k.free < PER { return true; }
    if s.empty < KEEP { s.empty += 1; return true; }
    s.blocks.remove(&b);
    drop(s);
    for j in 0..PER as u64 { pmm::free(b + j * 4096); }
    true
}

/// Give back one frame that `alloc` returned (alone or as part of a run).
pub fn free_page(pa: u64) { if !give(pa) { pmm::free(pa); } }

/// (2 MiB blocks held, frames of them in use)
pub fn stats() -> (usize, usize) {
    let s = STATE.lock();
    (s.blocks.len(), s.blocks.values().map(|k| PER - k.free).sum())
}
