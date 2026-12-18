use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ALLOC: Cell<u64> = const { Cell::new(0) };
    static FREE: Cell<u64> = const { Cell::new(0) };
}

pub struct TrackingAllocator;

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ACTIVE.try_with(|v| v.get()).unwrap_or(false) {
            let _ = ALLOC.try_with(|v| v.set(v.get() + 1));
        }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ACTIVE.try_with(|v| v.get()).unwrap_or(false) {
            let _ = FREE.try_with(|v| v.set(v.get() + 1));
        }
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if ACTIVE.try_with(|v| v.get()).unwrap_or(false) {
            let _ = ALLOC.try_with(|v| v.set(v.get() + 1));
            let _ = FREE.try_with(|v| v.set(v.get() + 1));
        }
        System.realloc(ptr, layout, size)
    }
}

pub fn begin() {
    ALLOC.with(|v| v.set(0));
    FREE.with(|v| v.set(0));
    ACTIVE.with(|v| v.set(true));
}
pub fn end() -> (u64, u64) {
    ACTIVE.with(|v| v.set(false));
    (ALLOC.with(Cell::get), FREE.with(Cell::get))
}
