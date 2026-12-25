# dead_design.md — approaches that were designed and then scrapped

Read this before implementing anything that "was decided earlier". Each entry is the design, and why it died. Do not
re-implement these.

---

## P4-B3 — `MediaHandle` wrapper (`D1`)

**Design:** add `handle::MediaHandle { lib: &'static Libvlc, raw: NonNull<LibvlcMedia> }`, `Clone` via
`libvlc_media_retain`, plus `MediaPlayer::{set_media_handle, media_handle}`.
**Why dead:** `handle::Media` already holds only `&'static Libvlc` + a raw pointer. The wrapper added a second owner
type for no capability. `Media` itself became `Send + Sync` + `'static` (holding `Arc<Instance>`) and is passed around
directly. No `MediaHandle` exists.

## P4-B3 — `unsafe` slice borrow for `PlaybackItem::chapters()` (`D2`)

**Design:** keep chapters in a `RwLock<Box<[ChapterCue]>>` and return a `&[ChapterCue]` with a documented
single-writer invariant.
**Why dead:** unsound as written — a reader's borrow cannot be tied to a held read guard across a `&self` return.
**Replacement:** `ChapterList` leaks one `Box<[ChapterCue]>` per load and stores `Mutex<&'static [ChapterCue]>`, so the
returned slice is genuinely `'static`. Bounded leak, documented at the site.

## P4-B3 — `AtomicBool` "applying from engine" guard

**Design:** one `AtomicBool` set while any engine-reported selection is copied into the track lists; every selection
listener returns early while it is set.
**Why dead:** it would also drop a *user* selection that races the callback. **Replacement:**
`Mutex<Option<i32>> engine_selected` holding the exact index libvlc reported; only that index is skipped.

## P4-B3 — defer the 4.x event gaps to later batches

**Design:** accept that 4.x does not emit `ESAdded`/`ESSelected`/`ChapterChanged`/`SeekableChanged`, and relax the
gated tests to skip those assertions on 4.x.
**Why dead:** the gaps were in our own callback table, not in the runtime. 4.x has `on_track_list_changed`,
`on_track_selection_changed`, `on_chapter_selection_changed` and `on_capabilities_changed`; wiring them made the
shared event table identical on both backends and the tests pass unmodified in substance.

## P4-B3 — keep numeric track ids and stringify only inside 4.x calls

**Design:** `PlayerEvent::Es*{ id: i32 }` stays numeric; the 4.x path converts an `i32` to a string before
`libvlc_media_player_select_track`.
**Why dead:** 4.x ids are opaque (`"spu/4"`, `"audio/2"`), so an `i32` cannot round-trip and 4.x track selection never
matched. **Replacement:** ids are `String` end to end; 3.x converts with `parse_v3_track_id`.

## P4-B3 — relax the gated tests instead of fixing 4.x teardown

**Design:** treat the intermittent `SIGSEGV` (≈1 in 8 runs, after the test passed) as a 4.x runtime bug and mark the
affected test as flaky.
**Why dead:** the crash was ours — `libvlc_media_player_stop_async` only schedules the stop, and releasing the player
before the `Stopped` state tears libvlc's decoder threads down underneath themselves. `wait_for_stopped` fixed it
(0/30 runs after).