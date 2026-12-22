//! Program startup, heap and panic handling.
use core::alloc::{GlobalAlloc, Layout};
use core::arch::global_asm;
use core::ptr::NonNull;
use linked_list_allocator::Heap;
use spin::Mutex;

global_asm!(
    ".section .text._start",
    ".global _start",
    "_start:",
    "mov rdi, rsp",
    "and rsp, -16",
    "call tnu_start",
    "ud2",
);

extern "C" { fn tnu_main() -> i32; }

#[no_mangle]
unsafe extern "C" fn tnu_start(sp: *const u64) -> ! {
    let argc = *sp as usize;
    let argv = sp.add(1) as *const *const u8;
    let envp = argv.add(argc + 1);
    crate::env::init(argc, argv, envp);
    let mut code = tnu_main();
    crate::io::flush();
    // `echo bad > /proc/sys/...` or a full disk: the output is lost, say so
    if let (0, Some(e)) = (code, crate::io::output_error()) {
        crate::eprintln!("{}: write error: {}", crate::env::args().first().map_or("", |a| crate::fs::basename(a)), crate::sys::strerror(e));
        code = 1;
    }
    crate::sys::exit(code);
}

struct BrkHeap { heap: Mutex<Heap>, }

unsafe impl GlobalAlloc for BrkHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut h = self.heap.lock();
        if h.size() == 0 {
            let start = crate::sys::brk(0) as usize;
            let init = 256 * 1024;
            let end = crate::sys::brk((start + init) as u64) as usize;
            if end < start + init { return core::ptr::null_mut(); }
            h.init(start as *mut u8, init);
        }
        loop {
            if let Ok(p) = h.allocate_first_fit(layout) { return p.as_ptr(); }
            let grow = (layout.size() + layout.align()).max(256 * 1024);
            let grow = (grow + 0xfff) & !0xfff;
            let top = h.top() as usize;
            let new = crate::sys::brk((top + grow) as u64) as usize;
            if new < top + grow { return core::ptr::null_mut(); }
            h.extend(grow);
        }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.heap.lock().deallocate(NonNull::new_unchecked(ptr), layout);
    }
}

#[global_allocator]
static ALLOC: BrkHeap = BrkHeap { heap: Mutex::new(Heap::empty()) };

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    crate::io::flush();
    crate::eprintln!("panic: {}", info);
    crate::sys::exit(101);
}
