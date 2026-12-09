//! Measuring how much memory a piece of code takes, for the memory budgets.
//!
//! A budget such as "a 45-megapixel JPEG loads within so many megabytes" can
//! only be tested by counting, and the standard library counts nothing. So a
//! test that has a memory budget installs [`Counting`] as its program's
//! allocator and reads the peak from it:
//!
//! ```
//! use ember_fixtures::alloc::Counting;
//!
//! #[global_allocator]
//! static ALLOCATOR: Counting = Counting;
//!
//! let (data, peak) = Counting::measure(|| vec![0u8; 1 << 20]);
//! assert_eq!(data.len(), 1 << 20);
//! assert!(peak >= 1 << 20);
//! ```
//!
//! The counts belong to the whole program, so a measurement means something
//! only while nothing else is allocating: keep a budget test alone in its
//! own file under `tests/`, which makes it a program of its own with one
//! test and no other thread at work.
//!
//! # The one `unsafe` in the repository
//!
//! An allocator can only be written with `unsafe`: that is how Rust's
//! `GlobalAlloc` trait is declared. Everything that ships forbids `unsafe`
//! outright (the workspace's lints). This crate never ships, and it alone
//! turns the rule from "forbid" down to "deny" so that the one
//! implementation below can be allowed by name. It adds nothing to what the
//! system's allocator does but four counters.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Bytes allocated and not yet freed.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// The most `CURRENT` has been since the peak was last reset.
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The system's allocator, counting what passes through it. Install it with
/// `#[global_allocator]` in the test program that needs it; see the
/// [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct Counting;

impl Counting {
    /// Bytes allocated and not yet freed, in the whole program.
    pub fn current() -> usize {
        CURRENT.load(Ordering::Relaxed)
    }

    /// The most that has been allocated at one time since the program
    /// started or [`Counting::reset_peak`] was last called.
    pub fn peak() -> usize {
        PEAK.load(Ordering::Relaxed)
    }

    /// Starts a new measurement: the peak becomes what is allocated now.
    pub fn reset_peak() {
        PEAK.store(Self::current(), Ordering::Relaxed);
    }

    /// Runs `work` and returns its result with the most memory that was
    /// allocated at any one moment while it ran, over and above what was
    /// already allocated when it began. What `work` returns is still alive
    /// at the end, so it is part of the figure.
    ///
    /// Returns a peak of 0 if this allocator is not the program's.
    pub fn measure<T>(work: impl FnOnce() -> T) -> (T, usize) {
        let before = Self::current();
        Self::reset_peak();
        let result = work();
        (result, Self::peak().saturating_sub(before))
    }

    fn grew(by: usize) {
        let now = CURRENT.fetch_add(by, Ordering::Relaxed) + by;
        PEAK.fetch_max(now, Ordering::Relaxed);
    }

    fn shrank(by: usize) {
        CURRENT.fetch_sub(by, Ordering::Relaxed);
    }
}

// SAFETY: every request is passed unchanged to the system's allocator, which
// upholds the trait's contract; the counters are only read and written, and
// no pointer is touched here.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's promises about `layout` are passed on as they
        // are.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            Self::grew(layout.size());
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as for `alloc`.
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            Self::grew(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller promises `pointer` came from this allocator
        // with this layout, and every pointer this allocator hands out came
        // from the system's.
        unsafe { System.dealloc(pointer, layout) };
        Self::shrank(layout.size());
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: as for `dealloc`, with the caller's promise about
        // `new_size` passed on.
        let moved = unsafe { System.realloc(pointer, layout, new_size) };
        if !moved.is_null() {
            if new_size >= layout.size() {
                Self::grew(new_size - layout.size());
            } else {
                Self::shrank(layout.size() - new_size);
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This crate's own tests run on the system's allocator, as every
    /// program does that has not installed this one. The counters then stay
    /// at nothing, and a measurement says 0 rather than something made up.
    /// `tests/alloc.rs` is where it is installed and held to known sizes.
    #[test]
    fn where_it_is_not_installed_it_counts_nothing() {
        let (data, peak) = Counting::measure(|| vec![1u8; 1 << 16]);
        assert_eq!(data.len(), 1 << 16);
        assert_eq!(peak, 0);
        assert_eq!(Counting::current(), 0);
        assert_eq!(Counting::peak(), 0);
    }
}
