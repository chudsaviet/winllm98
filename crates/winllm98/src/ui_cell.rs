//! `UiCell<T>`: a global owned by exactly one thread (the UI thread).
//!
//! Win98 has no useful thread-locals for our purposes (the target spec
//! disables TLS), so shared state is either:
//! - `UiCell<T>` — UI thread only (window handles, layout cache, ...);
//! - `Atomic*` — cross-thread flags;
//! - a buffer behind the single `CRITICAL_SECTION` (later steps).

// Not used until step 5 (chat view, settings); the type is a hard-rule-8
// building block that later steps rely on.
#![allow(dead_code)]

use core::cell::UnsafeCell;

pub struct UiCell<T>(UnsafeCell<T>);

// SAFETY: by construction only the UI thread ever calls `get()`; worker
// threads communicate with it exclusively via PostMessageA and never hold a
// reference into a UiCell.
unsafe impl<T> Sync for UiCell<T> {}

impl<T> UiCell<T> {
    pub const fn new(value: T) -> Self {
        UiCell(UnsafeCell::new(value))
    }

    /// # Safety
    ///
    /// Must be called from the UI thread only. Never hold the returned
    /// reference across a call that can re-enter the window procedure
    /// (SendMessage/MessageBox/TrackPopupMenu): copy out what you need, or
    /// keep the borrow short.
    // SAFETY: the &mut is sound because only one thread (the UI thread) ever
    // calls `get()`; there is no concurrent access to protect against.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut T {
        // SAFETY: the caller guarantees UI-thread-only, non-overlapping use.
        unsafe { &mut *self.0.get() }
    }
}
