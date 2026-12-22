//! What one plugin's VM allocates through: Rust's allocator, with a count and a
//! limit.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rquickjs::allocator::{Allocator, RustAllocator};

/// What a full heap is given for the error an interrupt throws and its
/// backtrace.
const ERROR_BYTES: usize = 64 * 1024;

/// Rust's allocator, counting what one runtime holds and refusing what would
/// go past its limit: QuickJS's own limit is off beside a custom allocator.
pub(super) struct Counted {
    held: Arc<AtomicUsize>,
    limit: usize,
    /// How far past the limit an interrupt has let it go.
    ceiling: Arc<AtomicUsize>,
}

/// The way to give one runtime's heap room while the runtime owns its allocator.
pub(super) struct Room {
    held: Arc<AtomicUsize>,
    ceiling: Arc<AtomicUsize>,
}

impl Room {
    pub(super) fn for_the_error(&self) {
        let ceiling = self.held.load(Ordering::Relaxed) + ERROR_BYTES;
        self.ceiling.store(ceiling, Ordering::Relaxed);
    }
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
    pub(super) fn new(held: Arc<AtomicUsize>, limit: usize) -> Counted {
        Counted {
            held,
            limit,
            ceiling: Arc::default(),
        }
    }

    pub(super) fn room(&self) -> Room {
        Room {
            held: Arc::clone(&self.held),
            ceiling: Arc::clone(&self.ceiling),
        }
    }

    fn fits(&self, more: usize) -> bool {
        let limit = self.limit.max(self.ceiling.load(Ordering::Relaxed));
        self.held.load(Ordering::Relaxed).saturating_add(more) <= limit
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
