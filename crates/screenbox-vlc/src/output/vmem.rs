//! `vmem` output bridge: libvlc writes decoded frames into a reusable three-slot picture ring.
//!
//! # Format
//!
//! The format callback overrides libvlc's chroma to **`BGRA`** and sets `pitch = width * 4`, `lines = height`.
//! `BGRA` gives one packed 32-bit pixel per texel with bytes in memory `B, G, R, X` on little-endian Linux,
//! which is exactly `wgpu::TextureFormat::Bgra8Unorm` (gamma space, as egui expects for user textures).
//! libvlc 3 maps `BGRA` through the same packed converter as its `RV32` alias; libvlc 4 aliases `RV32` to its
//! `XRGB` codec instead (bytes `X, R, G, B`), so negotiating `BGRA` is what keeps the memory layout consistent
//! across both supported runtimes. The gated tests in `tests/output.rs` verify the channel order against a
//! solid-red fixture.
//!
//! libvlc's offered width and height are the decoder's storage dimensions, which can be larger than the visible
//! video because decoders align the picture (for example a 320x240 H.264 stream is offered as 320x258). The
//! configured `VmemFormat` records those buffer dimensions; the visible picture occupies the top-left
//! `natural_video_width x natural_video_height` region reported by media track info, and the remaining rows or
//! columns are padding replicated by libvlc's converter. The UI crops to the visible region before fitting.
//!
//! The format callback returns [`SLOT_COUNT`] (3). Buffers are allocated only here, never per frame.
//!
//! # Ring protocol
//!
//! Each slot carries an atomic state:
//!
//! ```text
//! EMPTY ──lock──▶ WRITING ──unlock──▶ DECODED ──display──▶ READY ──UI CAS──▶ READING ──UI done──▶ EMPTY
//!                    ▲                                                                              │
//!                    └──────────────── steal (counts a dropped frame) ◀────────── READY ◀──────────┘
//! ```
//!
//! * **lock** (libvlc decoder thread) reserves a free slot — an `EMPTY` slot first, otherwise a `READY` slot whose
//!   frame the UI has not consumed yet (the previous frame is counted as dropped). A slot that is `WRITING`,
//!   `DECODED` or `READING` is never reused. If all three are momentarily busy the callback yields until one
//!   becomes available; the UI holds a slot only while copying the frame into a `wgpu` texture. No allocation,
//!   lock or wait on a condition variable happens in the callback.
//! * **unlock** marks the slot `DECODED`. Pixel data is complete, but the frame is not exposed to the UI yet.
//! * **display** marks the slot `READY`, stamps it with a monotonically increasing sequence number and publishes
//!   `(sequence, slot)` in one atomic word. libvlc calls display at each picture's playback-clock time; while
//!   paused it periodically redraws the held picture, which repeats lock/unlock/display callbacks with identical
//!   pixels even though the decoder has stopped, so the sequence and counters advance again for a refresh.
//! * **UI** calls [`VmemOutput::with_latest_frame`], which atomically takes the newest `READY` slot into
//!   `READING`, runs a closure with the pixel bytes, and releases the slot to `EMPTY` — including on panic.
//!
//! The format dimensions live behind an `RwLock`: the UI takes the read side while reading a frame, and the format
//! negotiation callback takes the write side when libvlc tears down and rebuilds the video output. That is the only
//! place buffers are (re)allocated. `cleanup` keeps the allocation for reuse and just clears the visible state.
//!
//! # Threading and lifetime
//!
//! libvlc invokes the callbacks from its own decoder and video-output threads. The opaque pointer passed to
//! `libvlc_video_set_callbacks` is the pointer to the `Arc<VmemState>` allocated by [`VmemOutput::attach`]; a clone
//! of that `Arc` is stored inside the [`handle::MediaPlayer`] and dropped only after libvlc has released the player,
//! so every callback sees valid state even if the [`VmemOutput`] handle is dropped first.

use core::ffi::{c_char, c_uint, c_void};
use std::any::Any;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::abi::types::{
    LibvlcVideoCleanupCb, LibvlcVideoDisplayCb, LibvlcVideoFormatCb, LibvlcVideoLockCb, LibvlcVideoUnlockCb,
};
use crate::handle;

/// Number of picture buffers returned by the format callback and managed by the ring.
pub const SLOT_COUNT: usize = 3;

/// FourCC forced in the format callback (`BGRA`: packed 32-bit blue, green, red, alpha).
pub const CHROMA_BGRA: [u8; 4] = *b"BGRA";

/// Bytes per pixel of the negotiated format.
pub const BYTES_PER_PIXEL: u32 = 4;

const SLOT_EMPTY: u8 = 0;
const SLOT_WRITING: u8 = 1;
const SLOT_DECODED: u8 = 2;
const SLOT_READY: u8 = 3;
const SLOT_READING: u8 = 4;

/// Configured pixel format of the frames in the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmemFormat {
    /// Buffer width in pixels offered by libvlc (at least the visible video width; may include alignment padding).
    pub width: u32,
    /// Buffer height in pixels offered by libvlc (at least the visible video height; may include alignment padding).
    pub height: u32,
    /// Bytes per row (`width * 4` for `BGRA`).
    pub pitch: u32,
    /// Number of rows in the buffer (`height` for `BGRA`).
    pub lines: u32,
    /// FourCC bytes; always [`CHROMA_BGRA`].
    pub chroma: [u8; 4],
}

impl VmemFormat {
    /// Bytes per pixel in the negotiated format.
    #[must_use]
    pub const fn bytes_per_pixel(&self) -> u32 {
        BYTES_PER_PIXEL
    }

    /// Total bytes in one frame (`pitch * lines`).
    #[must_use]
    pub const fn byte_len(&self) -> usize {
        self.pitch as usize * self.lines as usize
    }

    /// True when this is the port's packed `BGRA` format.
    #[must_use]
    pub const fn is_bgra(&self) -> bool {
        self.chroma[0] == CHROMA_BGRA[0]
            && self.chroma[1] == CHROMA_BGRA[1]
            && self.chroma[2] == CHROMA_BGRA[2]
            && self.chroma[3] == CHROMA_BGRA[3]
    }
}

/// Cumulative counters for the vmem ring (monotonic for the lifetime of the output).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VmemStats {
    /// Times the lock callback reserved a slot (includes libvlc's paused-picture refreshes).
    pub frames_locked: u64,
    /// Times the unlock callback saw a completed copy (includes paused-picture refreshes).
    pub frames_unlocked: u64,
    /// Times the display callback published a frame (includes paused-picture refreshes).
    pub frames_displayed: u64,
    /// Times the UI consumed a frame through [`VmemOutput::with_latest_frame`].
    pub frames_presented: u64,
    /// `READY` frames overwritten by a newer lock before the UI consumed them.
    pub frames_dropped: u64,
    /// Number of format negotiations (and cleanups) that changed the output configuration.
    pub format_changes: u32,
}

/// Errors from attaching a vmem bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum VmemError {
    /// The player already has a video output bridge installed.
    #[error("a video output bridge is already attached to this media player")]
    AlreadyAttached,
}

#[repr(C, align(32))]
#[derive(Clone, Copy)]
struct AlignedBlock([u8; 32]);

/// One ring slot.
///
/// The `Vec<AlignedBlock>` gives the plane 32-byte alignment as libvlc requires, and its storage is only accessed
/// through raw pointers while the state atomics grant exclusive ownership.
struct Slot {
    data: UnsafeCell<Vec<AlignedBlock>>,
    state: AtomicU8,
    seq: AtomicU64,
}

// SAFETY: while the slot is `WRITING` libvlc is the only writer; while `READING` the UI is the only reader; the
// `Vec` itself is replaced only by the format callback, which libvlc serializes with the picture callbacks, and
// under the format `RwLock` write side (the UI holds the read side while reading).
unsafe impl Sync for Slot {}

impl Slot {
    fn new() -> Self {
        Self {
            data: UnsafeCell::new(Vec::new()),
            state: AtomicU8::new(SLOT_EMPTY),
            seq: AtomicU64::new(0),
        }
    }

    /// Make sure the buffer is at least `bytes` long, reusing an existing allocation when possible.
    fn ensure_bytes(&self, bytes: usize) {
        let blocks = bytes.div_ceil(32);
        // SAFETY: the format callback holds the format write lock and libvlc does not run picture callbacks for
        // the old format while negotiating the new one, so no other thread accesses this `Vec`.
        let vec = unsafe { &mut *self.data.get() };
        if vec.len() < blocks {
            *vec = vec![AlignedBlock([0; 32]); blocks];
        }
    }

    /// Pointer to the 32-byte-aligned plane start.
    fn data_ptr(&self) -> *mut u8 {
        // SAFETY: the `Vec` is not reallocated while any callback or reader uses this pointer (see type docs).
        unsafe { (*self.data.get()).as_mut_ptr().cast::<u8>() }
    }

    fn capacity_bytes(&self) -> usize {
        // SAFETY: the `Vec` is not reallocated while the format read lock is held.
        unsafe { (*self.data.get()).len() * 32 }
    }
}

struct VmemState {
    slots: [Slot; SLOT_COUNT],
    next_slot: AtomicUsize,
    /// Packed `(sequence << 2) | slot_index`; zero means no frame has been displayed yet.
    latest: AtomicU64,
    width: AtomicU32,
    height: AtomicU32,
    pitch: AtomicU32,
    lines: AtomicU32,
    format_generation: AtomicU32,
    format_lock: RwLock<()>,
    frames_locked: AtomicU64,
    frames_unlocked: AtomicU64,
    frames_displayed: AtomicU64,
    frames_presented: AtomicU64,
    frames_dropped: AtomicU64,
    format_changes: AtomicU32,
}

impl VmemState {
    fn new() -> Self {
        Self {
            slots: [Slot::new(), Slot::new(), Slot::new()],
            next_slot: AtomicUsize::new(0),
            latest: AtomicU64::new(0),
            width: AtomicU32::new(0),
            height: AtomicU32::new(0),
            pitch: AtomicU32::new(0),
            lines: AtomicU32::new(0),
            format_generation: AtomicU32::new(0),
            format_lock: RwLock::new(()),
            frames_locked: AtomicU64::new(0),
            frames_unlocked: AtomicU64::new(0),
            frames_displayed: AtomicU64::new(0),
            frames_presented: AtomicU64::new(0),
            frames_dropped: AtomicU64::new(0),
            format_changes: AtomicU32::new(0),
        }
    }

    fn current_format(&self) -> Option<VmemFormat> {
        let width = self.width.load(Ordering::Acquire);
        let height = self.height.load(Ordering::Acquire);
        let pitch = self.pitch.load(Ordering::Acquire);
        let lines = self.lines.load(Ordering::Acquire);
        if width == 0 || height == 0 || pitch == 0 || lines == 0 {
            return None;
        }
        Some(VmemFormat {
            width,
            height,
            pitch,
            lines,
            chroma: CHROMA_BGRA,
        })
    }

    fn stats(&self) -> VmemStats {
        VmemStats {
            frames_locked: self.frames_locked.load(Ordering::Relaxed),
            frames_unlocked: self.frames_unlocked.load(Ordering::Relaxed),
            frames_displayed: self.frames_displayed.load(Ordering::Relaxed),
            frames_presented: self.frames_presented.load(Ordering::Relaxed),
            frames_dropped: self.frames_dropped.load(Ordering::Relaxed),
            format_changes: self.format_changes.load(Ordering::Relaxed),
        }
    }

    /// Reserve a slot for libvlc and write its plane pointer into `planes[0]`.
    fn lock_slot(&self, planes: *mut *mut c_void) -> *mut c_void {
        if planes.is_null() {
            return std::ptr::null_mut();
        }
        let start = self.next_slot.fetch_add(1, Ordering::Relaxed);
        loop {
            for offset in 0..SLOT_COUNT {
                let index = (start + offset) % SLOT_COUNT;
                let slot = &self.slots[index];
                let state = slot.state.load(Ordering::Acquire);
                let reserved = match state {
                    SLOT_EMPTY => slot
                        .state
                        .compare_exchange(SLOT_EMPTY, SLOT_WRITING, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok(),
                    SLOT_READY
                        if slot
                            .state
                            .compare_exchange(SLOT_READY, SLOT_WRITING, Ordering::AcqRel, Ordering::Acquire)
                            .is_ok() =>
                    {
                        self.frames_dropped.fetch_add(1, Ordering::Relaxed);
                        true
                    }
                    _ => false,
                };
                if reserved {
                    self.frames_locked.fetch_add(1, Ordering::Relaxed);
                    let ptr = slot.data_ptr();
                    // SAFETY: libvlc passes an array with at least one plane pointer for the format negotiated.
                    unsafe {
                        *planes = ptr.cast::<c_void>();
                    }
                    return (index + 1) as *mut c_void;
                }
            }
            // All three slots are momentarily held by decoding/display/UI; yield without allocating.
            std::thread::yield_now();
        }
    }

    /// Decode finished writing into the reserved slot.
    fn unlock_slot(&self, picture: *mut c_void) {
        let Some(index) = picture_index(picture) else {
            return;
        };
        let slot = &self.slots[index];
        if slot
            .state
            .compare_exchange(SLOT_WRITING, SLOT_DECODED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.frames_unlocked.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Publish a decoded slot at its playback-clock time.
    fn display_slot(&self, picture: *mut c_void) {
        let Some(index) = picture_index(picture) else {
            return;
        };
        let slot = &self.slots[index];
        let seq = self.frames_displayed.fetch_add(1, Ordering::Relaxed) + 1;
        slot.seq.store(seq, Ordering::Relaxed);
        slot.state.store(SLOT_READY, Ordering::Release);
        self.latest.store((seq << 2) | index as u64, Ordering::Release);
    }

    fn setup(
        &self,
        chroma: *mut c_char,
        width: *mut c_uint,
        height: *mut c_uint,
        pitches: *mut c_uint,
        lines: *mut c_uint,
    ) -> c_uint {
        if chroma.is_null() || width.is_null() || height.is_null() || pitches.is_null() || lines.is_null() {
            return 0;
        }
        // SAFETY: libvlc hands valid pointers to its format arrays and bounds all accesses to 4 entries.
        let (w, h) = unsafe { (*width, *height) };
        if w == 0 || h == 0 {
            return 0;
        }
        let Some(pitch) = w.checked_mul(BYTES_PER_PIXEL) else {
            return 0;
        };
        let Some(bytes) = (pitch as usize).checked_mul(h as usize) else {
            return 0;
        };

        let _guard = self.format_lock.write().unwrap_or_else(PoisonError::into_inner);

        // SAFETY: the pointers were checked non-null and each array has four unsigned entries per the libvlc
        // format callback contract; `chroma` has four bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(CHROMA_BGRA.as_ptr().cast::<c_char>(), chroma, 4);
            *pitches = pitch;
            *lines = h;
        }

        for slot in &self.slots {
            slot.ensure_bytes(bytes);
            slot.seq.store(0, Ordering::Relaxed);
            slot.state.store(SLOT_EMPTY, Ordering::Release);
        }
        self.width.store(w, Ordering::Release);
        self.height.store(h, Ordering::Release);
        self.pitch.store(pitch, Ordering::Release);
        self.lines.store(h, Ordering::Release);
        self.latest.store(0, Ordering::Release);
        self.format_generation.fetch_add(1, Ordering::AcqRel);
        self.format_changes.fetch_add(1, Ordering::Relaxed);

        SLOT_COUNT as c_uint
    }

    fn cleanup(&self) {
        let _guard = self.format_lock.write().unwrap_or_else(PoisonError::into_inner);
        for slot in &self.slots {
            slot.seq.store(0, Ordering::Relaxed);
            slot.state.store(SLOT_EMPTY, Ordering::Release);
        }
        self.latest.store(0, Ordering::Release);
        self.width.store(0, Ordering::Release);
        self.height.store(0, Ordering::Release);
        self.pitch.store(0, Ordering::Release);
        self.lines.store(0, Ordering::Release);
        self.format_changes.fetch_add(1, Ordering::Relaxed);
    }

    /// Reads the newest displayed frame in `callback` and frees the slot again when done.
    fn with_latest_frame<R>(&self, callback: impl FnOnce(&[u8], VmemFormat) -> R) -> Option<R> {
        let _format_guard = self.format_lock.read().unwrap_or_else(PoisonError::into_inner);
        let latest = self.latest.load(Ordering::Acquire);
        if latest == 0 {
            return None;
        }
        let seq = latest >> 2;
        let index = (latest & 0b11) as usize;
        if index >= SLOT_COUNT {
            return None;
        }
        let slot = &self.slots[index];
        if slot.seq.load(Ordering::Acquire) != seq {
            return None;
        }
        if slot
            .state
            .compare_exchange(SLOT_READY, SLOT_READING, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return None;
        }
        let guard = ReadingGuard { slot };
        let format = self.current_format()?;
        let len = format.byte_len().min(slot.capacity_bytes());
        if len == 0 {
            return None;
        }
        // SAFETY: the slot is `READING` (exclusive ownership by this thread), the format read lock prevents buffer
        // replacement, and `len` is bounded by the allocated capacity.
        let data = unsafe { std::slice::from_raw_parts(slot.data_ptr().cast_const(), len) };
        let result = callback(data, format);
        drop(guard);
        self.frames_presented.fetch_add(1, Ordering::Relaxed);
        Some(result)
    }
}

/// Releases a `READING` slot to `EMPTY` even when the frame callback panics.
struct ReadingGuard<'a> {
    slot: &'a Slot,
}

impl Drop for ReadingGuard<'_> {
    fn drop(&mut self) {
        self.slot.state.store(SLOT_EMPTY, Ordering::Release);
    }
}

fn picture_index(picture: *mut c_void) -> Option<usize> {
    let raw = picture as usize;
    let index = raw.checked_sub(1)?;
    (index < SLOT_COUNT).then_some(index)
}

/// Handle to a vmem video-output bridge attached to one [`handle::MediaPlayer`].
///
/// Cloning the handle shares the same ring state. Dropping the last handle does not invalidate callbacks: the
/// player retains an `Arc` to the state until libvlc releases the player.
#[derive(Clone)]
pub struct VmemOutput {
    state: Arc<VmemState>,
}

impl VmemOutput {
    /// Installs the vmem picture and format callbacks on `player`.
    ///
    /// Call this before setting media or starting playback. Only one output bridge can be attached to a player;
    /// attaching a second returns [`VmemError::AlreadyAttached`].
    ///
    /// # Errors
    ///
    /// [`VmemError::AlreadyAttached`] when the player already has a bridge installed.
    pub fn attach(player: &handle::MediaPlayer) -> Result<Self, VmemError> {
        let state = Arc::new(VmemState::new());
        let keepalive: Arc<dyn Any + Send + Sync> = Arc::clone(&state) as Arc<dyn Any + Send + Sync>;
        if !player.keep_vmem_context(keepalive) {
            return Err(VmemError::AlreadyAttached);
        }
        let opaque = Arc::as_ptr(&state).cast_mut().cast::<c_void>();
        let lock: LibvlcVideoLockCb = vmem_lock_cb;
        let unlock: LibvlcVideoUnlockCb = vmem_unlock_cb;
        let display: LibvlcVideoDisplayCb = vmem_display_cb;
        let setup: LibvlcVideoFormatCb = vmem_format_cb;
        let cleanup: LibvlcVideoCleanupCb = vmem_cleanup_cb;
        player.set_vmem_callbacks(lock, Some(unlock), Some(display), opaque);
        player.set_vmem_format_callbacks(setup, Some(cleanup));
        Ok(Self { state })
    }

    /// The currently negotiated pixel format, or `None` while the video output is stopped.
    #[must_use]
    pub fn format(&self) -> Option<VmemFormat> {
        self.state.current_format()
    }

    /// Sequence number of the newest displayed frame, or `0` when none has been displayed.
    ///
    /// The UI uses this to skip the texture upload when no new frame arrived; it is a plain atomic load.
    #[must_use]
    pub fn latest_sequence(&self) -> u64 {
        self.state.latest.load(Ordering::Acquire) >> 2
    }

    /// Calls `callback` with the pixel bytes and format of the newest `READY` frame, if one is available.
    ///
    /// Returns `None` when no frame is ready or the newest frame was already recycled by the decoder before the
    /// UI picked it up (the next `display` will publish a new sequence). The callback path performs no heap
    /// allocation.
    pub fn with_latest_frame<R>(&self, callback: impl FnOnce(&[u8], VmemFormat) -> R) -> Option<R> {
        self.state.with_latest_frame(callback)
    }

    /// A consistent snapshot of the bridge's counters.
    #[must_use]
    pub fn stats(&self) -> VmemStats {
        self.state.stats()
    }

    /// Number of slots in the ring (always [`SLOT_COUNT`]).
    #[must_use]
    pub const fn slot_count(&self) -> usize {
        SLOT_COUNT
    }

    /// Number of format negotiations so far (useful for tests and diagnostics).
    #[must_use]
    pub fn format_generation(&self) -> u32 {
        self.state.format_generation.load(Ordering::Acquire)
    }
}

impl std::fmt::Debug for VmemOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VmemOutput")
            .field("format", &self.format())
            .field("latest_sequence", &self.latest_sequence())
            .field("stats", &self.stats())
            .finish()
    }
}

unsafe extern "C" fn vmem_lock_cb(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void {
    if opaque.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: `opaque` is the pointer to the heap-allocated `Arc<VmemState>` installed by `VmemOutput::attach`
    // and kept alive by the player's keepalive context until libvlc stops invoking callbacks.
    let state = unsafe { &*opaque.cast::<VmemState>() };
    state.lock_slot(planes)
}

unsafe extern "C" fn vmem_unlock_cb(opaque: *mut c_void, picture: *mut c_void, _planes: *const *mut c_void) {
    if opaque.is_null() {
        return;
    }
    // SAFETY: same contract as `vmem_lock_cb`.
    let state = unsafe { &*opaque.cast::<VmemState>() };
    state.unlock_slot(picture);
}

unsafe extern "C" fn vmem_display_cb(opaque: *mut c_void, picture: *mut c_void) {
    if opaque.is_null() {
        return;
    }
    // SAFETY: same contract as `vmem_lock_cb`.
    let state = unsafe { &*opaque.cast::<VmemState>() };
    state.display_slot(picture);
}

unsafe extern "C" fn vmem_format_cb(
    opaque: *mut *mut c_void,
    chroma: *mut c_char,
    width: *mut c_uint,
    height: *mut c_uint,
    pitches: *mut c_uint,
    lines: *mut c_uint,
) -> c_uint {
    if opaque.is_null() {
        return 0;
    }
    // SAFETY: libvlc passes a pointer to its private opaque slot, which holds the pointer given to
    // `libvlc_video_set_callbacks` (`VmemState`), kept alive by the player's keepalive context.
    let raw = unsafe { *opaque };
    if raw.is_null() {
        return 0;
    }
    // SAFETY: same contract as `vmem_lock_cb`.
    let state = unsafe { &*raw.cast::<VmemState>() };
    state.setup(chroma, width, height, pitches, lines)
}

unsafe extern "C" fn vmem_cleanup_cb(opaque: *mut c_void) {
    if opaque.is_null() {
        return;
    }
    // SAFETY: same contract as `vmem_lock_cb`.
    let state = unsafe { &*opaque.cast::<VmemState>() };
    state.cleanup();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alloc_counter;

    fn negotiate(state: &VmemState, width: u32, height: u32) -> (u32, [i8; 4], [u32; 4], [u32; 4]) {
        let mut chroma = [0i8; 4];
        let mut w = width;
        let mut h = height;
        let mut pitches = [0u32; 4];
        let mut lines = [0u32; 4];
        let count = state.setup(
            chroma.as_mut_ptr(),
            &raw mut w,
            &raw mut h,
            pitches.as_mut_ptr(),
            lines.as_mut_ptr(),
        );
        (count, chroma, pitches, lines)
    }

    fn start_frame(state: &VmemState) -> (*mut c_void, *mut u8, [*mut c_void; 4]) {
        let mut planes = [std::ptr::null_mut::<c_void>(); 4];
        let picture = state.lock_slot(planes.as_mut_ptr());
        assert!(!picture.is_null());
        let ptr = planes[0].cast::<u8>();
        assert!(!ptr.is_null());
        (picture, ptr, planes)
    }

    fn finish_frame(state: &VmemState, picture: *mut c_void, fill: u8, width: u32, height: u32) {
        // SAFETY: the slot is `WRITING` and the dimensions were negotiated; writing test pixels is what libvlc
        // would do in this window.
        unsafe {
            std::ptr::write_bytes(
                state.slots[picture_index(picture).unwrap()].data_ptr(),
                fill,
                (width * height * BYTES_PER_PIXEL) as usize,
            );
        }
        state.unlock_slot(picture);
        state.display_slot(picture);
    }

    #[test]
    fn format_negotiation_forces_bgra_and_three_slots() {
        let state = VmemState::new();
        assert_eq!(state.current_format(), None);
        let (count, chroma, pitches, lines) = negotiate(&state, 320, 240);
        assert_eq!(count, 3);
        assert_eq!(chroma, [b'B' as i8, b'G' as i8, b'R' as i8, b'A' as i8]);
        assert_eq!(pitches, [1280, 0, 0, 0]);
        assert_eq!(lines, [240, 0, 0, 0]);
        let format = state.current_format().expect("format installed");
        assert_eq!(
            format,
            VmemFormat {
                width: 320,
                height: 240,
                pitch: 1280,
                lines: 240,
                chroma: *b"BGRA",
            }
        );
        assert!(format.is_bgra());
        assert_eq!(format.bytes_per_pixel(), 4);
        assert_eq!(format.byte_len(), 320 * 240 * 4);
        assert_eq!(state.format_changes.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn format_negotiation_rejects_bad_dimensions() {
        let state = VmemState::new();
        assert_eq!(negotiate(&state, 0, 240).0, 0);
        assert_eq!(negotiate(&state, 320, 0).0, 0);
        assert_eq!(state.current_format(), None);
    }

    #[test]
    fn ring_publishes_latest_frame_through_all_states() {
        let state = VmemState::new();
        negotiate(&state, 4, 2);
        let (picture, ptr, planes) = start_frame(&state);
        assert_eq!(planes[0], ptr.cast::<c_void>());
        // Surely aligned to 32 bytes as libvlc requires.
        assert_eq!(ptr as usize % 32, 0);
        finish_frame(&state, picture, 0xAB, 4, 2);
        assert_eq!(state.latest.load(Ordering::Acquire) >> 2, 1);

        let mut checksum = 0u8;
        let mut seen_len = 0usize;
        let mut seen_format = None;
        let result = state.with_latest_frame(|data, format| {
            seen_len = data.len();
            seen_format = Some(format);
            checksum = data[0] ^ data[data.len() - 1];
        });
        assert_eq!(result, Some(()));
        assert_eq!(seen_len, 4 * 2 * 4);
        assert_eq!(seen_format.unwrap().width, 4);
        assert_eq!(checksum, 0);
        let stats = state.stats();
        assert_eq!(stats.frames_locked, 1);
        assert_eq!(stats.frames_unlocked, 1);
        assert_eq!(stats.frames_displayed, 1);
        assert_eq!(stats.frames_presented, 1);
        assert_eq!(stats.frames_dropped, 0);
        // Consumed frame cannot be consumed twice.
        assert!(state.with_latest_frame(|_, _| ()).is_none());
    }

    #[test]
    fn overwriting_an_unconsumed_ready_frame_counts_as_dropped() {
        let state = VmemState::new();
        negotiate(&state, 2, 2);
        for _ in 0..4 {
            let (picture, _ptr, _planes) = start_frame(&state);
            finish_frame(&state, picture, 0x11, 2, 2);
        }
        let stats = state.stats();
        assert_eq!(stats.frames_displayed, 4);
        assert_eq!(stats.frames_dropped, 1);
        assert_eq!(stats.frames_locked, 4);
        // Latest is still readable once.
        assert!(state.with_latest_frame(|_, _| ()).is_some());
    }

    #[test]
    fn a_reading_slot_is_not_reused_while_the_ui_holds_it() {
        let state = VmemState::new();
        negotiate(&state, 2, 2);
        let (first, first_ptr, _) = start_frame(&state);
        finish_frame(&state, first, 0x22, 2, 2);

        let mut other_ptrs = [std::ptr::null_mut::<u8>(); 3];
        let mut seen_first_byte = 0u8;
        let mut data_change = 0u8;
        let result = state.with_latest_frame(|data, _format| {
            // Hold the first slot in READING while the decoder produces three more frames.
            // SAFETY: reading the first byte of the frame handed to the closure by libvlc.
            seen_first_byte = data[0];
            for (index, slot) in other_ptrs.iter_mut().enumerate() {
                let (picture, ptr, _planes) = start_frame(&state);
                *slot = ptr;
                assert_ne!(ptr, first_ptr, "slot {index} reused the READING buffer");
                finish_frame(&state, picture, 0x33, 2, 2);
            }
            // SAFETY: the READING slot is exclusive to this closure; its bytes must be untouched.
            data_change = data[0] ^ 0x22;
        });
        assert!(result.is_some());
        assert_eq!(seen_first_byte, 0x22);
        assert_eq!(data_change, 0);
        assert!(other_ptrs.iter().all(|ptr| *ptr != first_ptr));
    }

    #[test]
    fn reading_guard_releases_the_slot_when_the_closure_panics() {
        let state = VmemState::new();
        negotiate(&state, 2, 2);
        let (picture, _ptr, _planes) = start_frame(&state);
        finish_frame(&state, picture, 0x44, 2, 2);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            state.with_latest_frame(|_, _| panic!("test panic inside frame callback"));
        }));
        assert!(panicked.is_err());
        // All slots are reclaimable again: a new frame can be published and consumed.
        for _ in 0..3 {
            let (picture, _ptr, _planes) = start_frame(&state);
            finish_frame(&state, picture, 0x55, 2, 2);
        }
        assert!(state.with_latest_frame(|_, _| ()).is_some());
    }

    #[test]
    fn format_change_reallocates_and_clears_the_published_frame() {
        let state = VmemState::new();
        negotiate(&state, 4, 2);
        let (picture, _ptr, _planes) = start_frame(&state);
        finish_frame(&state, picture, 0x66, 4, 2);
        assert_eq!(state.latest.load(Ordering::Acquire) >> 2, 1);

        let (count, _, pitches, lines) = negotiate(&state, 640, 480);
        assert_eq!(count, 3);
        assert_eq!(pitches[0], 640 * 4);
        assert_eq!(lines[0], 480);
        assert_eq!(state.latest.load(Ordering::Acquire), 0);
        assert!(state.with_latest_frame(|_, _| ()).is_none());
        assert_eq!(state.current_format().unwrap().width, 640);
        assert!(state.slots[0].capacity_bytes() >= 640 * 480 * 4);

        let (picture, _ptr, _planes) = start_frame(&state);
        finish_frame(&state, picture, 0x77, 640, 480);
        let mut len = 0usize;
        assert!(
            state
                .with_latest_frame(|data, format| {
                    len = data.len();
                    assert_eq!(format.width, 640);
                })
                .is_some()
        );
        assert_eq!(len, 640 * 480 * 4);
    }

    #[test]
    fn cleanup_clears_the_visible_format_and_latest_frame() {
        let state = VmemState::new();
        negotiate(&state, 2, 2);
        let (picture, _ptr, _planes) = start_frame(&state);
        finish_frame(&state, picture, 0x88, 2, 2);
        state.cleanup();
        assert_eq!(state.current_format(), None);
        assert_eq!(state.latest.load(Ordering::Acquire), 0);
        assert!(state.with_latest_frame(|_, _| ()).is_none());
    }

    #[test]
    fn frame_path_performs_zero_heap_allocations() {
        let state = VmemState::new();
        negotiate(&state, 16, 16);

        // Warm up: allocate the slots and touch any lazily initialised thread-local state.
        let (picture, _ptr, _planes) = start_frame(&state);
        finish_frame(&state, picture, 0x01, 16, 16);
        let _ = state.with_latest_frame(|data, _| data[0]);

        alloc_counter::reset();
        for index in 0..32u8 {
            let (picture, _ptr, _planes) = start_frame(&state);
            finish_frame(&state, picture, index, 16, 16);
            let byte = state.with_latest_frame(|data, _| data[0]).expect("latest frame");
            assert_eq!(byte, index);
        }
        let allocations = alloc_counter::count();
        assert_eq!(
            allocations, 0,
            "lock/unlock/display/with_latest_frame must not allocate"
        );
    }
}
