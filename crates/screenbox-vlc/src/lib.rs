//! Dynamic libvlc bindings for the Screenbox Linux port.
//!
//! This is the **only** crate permitted to use `unsafe` and the only crate that knows libvlc exists. Two
//! incompatible ABIs must be supported:
//!
//! * **VLC 3.x** (`libvlc.so.5`) — event-manager based, pull-oriented, millisecond timestamps.
//! * **VLC 4.x** (`libvlc.so.12`) — versioned callback structs passed to the constructor, push-oriented,
//!   microsecond timestamps.
//!
//! The backend is selected at load time by probing for `libvlc_media_player_event_manager`, which exists in 3.x and
//! was removed in 4.x. See ADR-R2 in `context/architecture.md` for the full symbol diff.
//!
//! Every `unsafe` block in this crate must carry a `// SAFETY:` comment explaining why the call is sound.

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod abi;
pub mod handle;
pub mod loader;
pub mod output;
pub mod player;
pub mod services;

#[cfg(test)]
pub(crate) mod alloc_counter {
    //! Per-thread allocation counter used by the vmem zero-allocation test.
    //!
    //! Only compiled for this crate's unit tests; production builds link the system allocator directly.

    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    }

    /// Resets the calling thread's allocation count to zero.
    pub(crate) fn reset() {
        ALLOCATIONS.with(|count| count.set(0));
    }

    /// Number of allocations observed on the calling thread since [`reset`].
    pub(crate) fn count() -> usize {
        ALLOCATIONS.with(Cell::get)
    }

    fn bump() {
        // `try_with` avoids touching TLS after it has been destroyed during thread teardown.
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get().saturating_add(1)));
    }

    struct CountingAllocator;

    // SAFETY: every method forwards to `std::alloc::System` with the unchanged arguments; the counter only
    // touches a const-initialised thread-local `Cell<usize>`, which does not allocate.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            bump();
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            bump();
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            bump();
            // SAFETY: forwarded unchanged to the system allocator.
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;
}
