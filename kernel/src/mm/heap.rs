//! Kernel heap (carved out of the largest usable physical region).
use linked_list_allocator::LockedHeap;

#[global_allocator]
static HEAP: LockedHeap = LockedHeap::empty();

pub fn init(virt: *mut u8, size: usize) {
    unsafe { HEAP.lock().init(virt, size); }
}

pub fn stats() -> (usize, usize) {
    let h = HEAP.lock();
    (h.size(), h.used())
}
