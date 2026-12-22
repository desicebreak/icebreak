//! What one plugin's VM allocates through: Rust's allocator, with a count and a
//! limit.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rquickjs::allocator::{Allocator, RustAllocator};

/// Rust's allocator, counting what one runtime holds and refusing what would
/// go past its limit: QuickJS's own limit is off beside a custom allocator.
pub(super) struct Counted {
    pub(super) held: Arc<AtomicUsize>,
    pub(super) limit: usize,
}

// SAFETY: every operation is RustAllocator's own; only a count is kept beside.
unsafe impl Allocator for Counted {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        if !self.fits(size) {
            return std::ptr::null_mut();
        }
        self.took(RustAllocator.alloc(size))
    }
    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        if !count.checked_mul(size).is_some_and(|size| self.fits(size)) {
            return std::ptr::null_mut();
        }
        self.took(RustAllocator.calloc(count, size))
    }
    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        // SAFETY: the caller's promise, passed on.
        unsafe {
            self.gave(ptr);
            RustAllocator.dealloc(ptr);
        }
    }
    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        // SAFETY: as above; a null `ptr` holds nothing yet.
        unsafe {
            let before = if ptr.is_null() {
                0
            } else {
                RustAllocator::usable_size(ptr)
            };
            if !self.fits(new_size.saturating_sub(before)) {
                return std::ptr::null_mut();
            }
            let moved = RustAllocator.realloc(ptr, new_size);
            if !moved.is_null() {
                self.held.fetch_sub(before, Ordering::Relaxed);
            }
            self.took(moved)
        }
    }
    unsafe fn usable_size(ptr: *mut u8) -> usize {
        // SAFETY: the caller's promise, passed on.
        unsafe { RustAllocator::usable_size(ptr) }
    }
}

impl Counted {
    fn fits(&self, more: usize) -> bool {
        self.held.load(Ordering::Relaxed).saturating_add(more) <= self.limit
    }
    fn took(&self, ptr: *mut u8) -> *mut u8 {
        if !ptr.is_null() {
            // SAFETY: RustAllocator just answered it.
            let size = unsafe { RustAllocator::usable_size(ptr) };
            self.held.fetch_add(size, Ordering::Relaxed);
        }
        ptr
    }
    unsafe fn gave(&self, ptr: *mut u8) {
        // SAFETY: a live allocation of RustAllocator, by the caller.
        let size = unsafe { RustAllocator::usable_size(ptr) };
        self.held.fetch_sub(size, Ordering::Relaxed);
    }
}
