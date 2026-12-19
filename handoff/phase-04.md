# Handoff Ledger — Phase 4: Playback Engine, libvlc Bridge & Play Queue Core

Plan: `../plan/phase-04-playback-engine.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P4-B1 | libvlc FFI & safe bindings | DONE | 2026-12-18 |
| P4-B2 | Engine-neutral contracts & buffer manager | DONE | 2026-12-18 |
| P4-B3 | VlcMediaPlayer, items, tracks & dialogs | DONE | 2026-12-18 |
| P4-B4 | PlayerService, metadata, renderer discovery & controls | DONE | 2026-12-18 |
| P4-B5 | Video/audio output bridge & display integration | DONE | 2026-12-19 |
| P4-B6 | PlayQueueCoordinator, QueueService & PlayQueueContext | DONE | 2026-12-19 |

**Preserve ADR-0002/0003/0004 invariants:** no libvlc types outside `screenbox-vlc`; never call libvlc Stop/Play/Replay
synchronously from a libvlc callback (offload first, marshal synchronous UI updates only); canonical media entities
never cloned (slot identity in queue wrappers).

---

## P4-B1 — libvlc FFI & safe bindings

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b1---libvlc-ffi--safe-bindings

### What is being done
Build `screenbox-vlc` FFI: dynamic libvlc loader (env/pkg-config/Cone bundle paths; plugin path docs), typed minimal
`unsafe` surface covering every API/event/dialog used by `VlcMediaPlayer`/services, safe RAII wrappers, smoke probe.

### How it is being done
Planned tasks T4.1.1–T4.1.4. Local runtime has no system libvlc pkg-config; Cone VLC 4.0.0-dev libs at
`~/.local/share/cone-player/usr/lib/` (`libvlc.so.12`, `libvlccore.so.9`). Audit `VlcMediaPlayer.cs` event attach list
for exact symbols; callback `catch_unwind` guards; 3.x/4.x ABI symbol check at load time.

### Outcome
`screenbox-vlc` now loads either runtime, resolves a 127-symbol (3.x) / 115-symbol (4.x) table, and plays a fixture
end to end. `examples/probe.rs` proves `Opening → Playing → EndReached` on both 3.0.24 and 4.0.0-dev; 7 loader tests
pass against each and skip cleanly with no libvlc. Full detail in `context/playback.md` §2a and
`context/batch-log.md#p4-b1`.

### What should be done next
P4-B2 defines the engine-neutral contracts in `screenbox-core`; `PlayerEvent` in `handle.rs` is the raw stream it maps
from. The libvlc log callback and renderer discoverer are carried to P4-B4.

---

## P4-B2 — Engine-neutral contracts & buffer manager

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b2---engine-neutral-contracts--buffer-manager

### What is being done
Port `IMediaPlayer`/`IPlaybackItem`/track/chapter contracts, `MediaPlaybackState`, and `PlayQueueBufferManager`
(slot-keyed sliding window) with `TestMediaPlayer`/`TestPlayerService` doubles.

### How it is being done
Tasks T4.2.1–T4.2.4: `playback::{traits,events,tracks,state,buffer,dialog}`, the five-member `MediaPlaybackState`,
the pure `media_buffer_indices` window function, and the public test doubles in `testing::player`. No libvlc type
entered the crate (`check-deps.sh` still passes).

### Outcome
`screenbox-core::playback` is the complete engine-neutral playback surface: `MediaPlayer` (all `&self`, deliberately
`!Send`/`!Sync`), `PlaybackItem` (`Send + Sync`, idempotent `dispose`), `PlayerService`, 18-event
`MediaPlayerEvent` + `EventListenerStore`, the track models and `Mutex`-backed `SingleSelectTrackList<T>`,
`PlayQueueBufferManager<S>` keyed by slot identity, and the dialog helpers (`handle_error`,
`handle_login_async`, `handle_question_async`) with an explicit `DialogReply<T>`. Verified with 19 integration tests
plus 26 unit tests; the buffer window rule and dialog decision table are written down in `context/playback.md` §2b.

### What should be done next
P4-B3 implements these traits in `screenbox-vlc` (`VlcMediaPlayer`, `VlcPlaybackItem`, track/chapter lists) mapping
the raw `PlayerEvent` stream onto `MediaPlayerEvent`, and calls the dialog helpers from its libvlc callbacks.

---

## P4-B3 — VlcMediaPlayer, items, tracks & dialogs

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b3---vlcmediaplayer-items-tracks--dialogs

### What is being done
Port `VlcMediaPlayer` (events, state transitions, position/duration, seek/rate/volume/mute/delay clamping, snapshot,
subtitles, frame stepping, chapters, source rect, audio device), `VlcPlaybackItem`, track lists, chapter list, and
`VlcDialogHandler` login/question/progress bridge.

### How it was done
Tasks T4.3.1–T4.3.4: `player/{vlc_player,item,tracks,chapters,dialogs,vlc_media}.rs` over `handle.rs`, which gained
chapter/title descriptions, media and player track lists, audio output devices, dialog callbacks and four missing 4.x
callbacks (`on_capabilities_changed`, `on_track_list_changed`, `on_track_selection_changed`,
`on_chapter_selection_changed`). Track ids became strings end to end (3.x numeric, 4.x `"spu/4"`), delays are
**milliseconds**, and 4.x's asynchronous `stop_async` is awaited in teardown.

### Outcome
`VlcMediaPlayer` implements `MediaPlayer`, `VlcPlaybackItem` implements `PlaybackItem`, and both VLC 3.0.24 and
4.0.0-dev pass the gated suite: **21/21 on each** (`--test-threads=1`, 14.9 s / 24.5 s). 31 lib unit tests. Teardown
crash (1 in 8 runs, a `SIGSEGV` inside `libfaad`/`libsoxr` after an async 4.x stop) is gone: 0/30. `clippy -D warnings`,
`rustdoc -D warnings`, `check-deps`, `cargo deny` and `./scripts/ci.sh` all pass. Details and the 3.x vs 4.x behaviour
table are in `context/playback.md` §2c and `context/batch-log.md#p4-b3`.

### What should be done next
P4-B4: `PlayerService::initialize` (instance arguments incl. `--verbose`), the libvlc log callback deferred from
P4-B1, `PlaybackMetadataService`, `PlaybackControlService`, and the renderer discoverer.

---

## P4-B4 — PlayerService, metadata, renderer discovery & controls

- **Status:** DONE (2026-12-18) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b4---playerservice-metadata-renderer-discovery--controls

### What is being done
Port `PlayerService` (LibVLC instance args incl. `GlobalArguments`, player lifecycle, media option updates, audio
devices), `VlcMetadataService`, `PlaybackControlService` (next/prev/repeat/wrap logic), `RendererWatcher`/`CastService`
discovery and `SetActiveRenderer`.

### How it was done
Tasks T4.4.1–T4.4.5: `screenbox-core::playback_control` (`PlaybackControlService` + `NeighboringQueueParser`, 11
unit tests); `screenbox-vlc::services::{player,metadata,renderer,audio_device}`; `handle.rs` gained `VlcTrackInfo`
bitrate/width/height, `set_renderer`, `RendererItem`/`RendererDiscoverer` (3.x event manager, 4.x callback struct)
and discoverer descriptions; `abi` gained `libvlc_renderer_discoverer_list_get`/`_list_release` in both tables.
`PlayerService::{initialize,dispose_player}` use `Arc<dyn MediaPlayer>`; `MediaPlayer::as_any` added. The log
callback is deliberately not bridged (`va_list`), `--aout=winstore`/`--d3d11-upscale-mode` dropped, and
`--no-video-title-show` not added. `UpdateMediaOptionsMessage`/player-context publishing remain P4-B6's.

### Outcome
`cargo test --workspace`: **935 passed, 0 failed** (core lib 347, vlc lib 48). Gated suite on **both** VLC 3.0.24
and 4.0.0-dev: 48 unit + 7 loader + 21 player + **6 services** tests, 0 failed (`--test-threads=1`). VLC 3.0.24
lists 0 discoverers (`RendererWatcher::start` → false); VLC 4.0.0-dev lists 4 (`upnp_renderer`, `avahi_renderer` ×2;
`start` → true). Audio device enumeration works on both (3.x ALSA/PipeWire list; 4.x 2 devices). `clippy -D warnings`,
`rustdoc -D warnings`, `check-deps`, `cargo deny` and `./scripts/ci.sh` all pass. Details: `context/playback.md` §2d
and `context/batch-log.md#p4-b4`.

### What should be done next
P4-B5: benchmark and choose the video output bridge (vmem → wgpu texture ring vs native window), implement
`screenbox-vlc::output` and `screenbox-ui::video`, audio integration + display inhibitor, render bench and
measurements. See `handoff/CURRENT.md` and `plan/phase-04-playback-engine.md#p4-b5`.

---

## P4-B5 — Video/audio output bridge & display integration

- **Status:** DONE (2026-12-19) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b5---videoaudio-output-bridge--display-integration

### What is being done
Benchmark and choose the video output path (vmem → reusable wgpu texture ring vs native window underlay/xwindow),
implement bridge + letterbox/aspect/crop/HiDPI/resize/surface-loss handling, `VideoSurface` widget contract, audio
integration and D-Bus screen-saver inhibitor.

### How it was done
Tasks T4.5.1–T4.5.4: `screenbox-vlc::output::{vmem,xwindow}` over new ABI callback/xwindow bindings in `handle.rs` +
`abi/{types,v3,v4}.rs`; `screenbox-ui::video` layout math, `VideoTexture`, `VideoSurface`; volume gain mapping and
`AudioDeviceWatcher` in `screenbox-vlc`; `DisplayRequestTracker` with mock `dbus-daemon` tests in
`screenbox-app::platform::screen_saver`; `examples/render_bench.rs` for both bridges. vmem negotiates `BGRA` (VLC 3 and
VLC 4 both yield `B,G,R,X`; VLC 4's `RV32` is XRGB), crops decoder-aligned padding from the top-left visible picture
using track info, and uses a 3-slot zero-allocation ring. `vmem` is primary; `xwindow` is the X11 fallback/benchmark
baseline (VLC 3 dev bundle lacks an XCB vout plugin; VLC 4 creates native output).

### Outcome
- **Bridge chosen: vmem → wgpu texture → egui**, `xwindow` kept as the X11 fallback/baseline. Durable reference in
  `context/playback.md` §2e; measurements and screenshots in `context/performance.md` § "P4-B5 video output bridge
  benchmark"; file-by-file detail in `context/batch-log.md#p4-b5`.
- **Verified on both runtimes:** gated `tests/output.rs` 5/5 on VLC 3.0.24 (16.0 s) and Cone VLC 4.0.0-dev (8.1 s) —
  vmem frames + snapshot + seek + pause, solid-red BGRA byte check, audio selection/volume/watch, 100 open/close leak
  gate (fds 4→4 on both; RSS flat on VLC 4, +20 MB on VLC 3 inside the 64 MB guard), xwindow attach/detach.
- **Measurements (release, 1280x720 window):** 720p30 holds source cadence (29.6 fps VLC 3 / 29.2 VLC 4, ≤2 dropped);
  1080p60 software-decodes to 44 fps (VLC 3) / 11 fps (VLC 4) and 2160p30 to 6.6 / 3.0 fps on this 2-core Skylake-U with
  no hardware decode — a decoder ceiling, not a ring limit (`frames_dropped` 0 for every 1080p/4K row). Upload copy
  1.8–3.4 ms at 720p/1080p, 20–21 ms at 4K; UI p95 2.8–7.5 ms at 720p/1080p, 11–23 ms at 4K. RSS 270–286 MB (720p),
  354–372 MB (1080p), 793–797 MB (4K) for the *bench* process; xwindow baseline 275/352/750 MB with `has_vout`=1.
  These exceed the ≤220/≤300 MB playback budgets as measured, which P6-B1/P6-B2 and P9-B3 own (hardware decode,
  UI baseline, allocator); no leak signature (peak == end RSS, flat 100-cycle gate).
- **Tests:** workspace 974 passed / 0 failed / 3 ignored across 33 binaries; clippy `-D warnings`, `check-deps`,
  `cargo deny`, rustdoc and `./scripts/ci.sh` all clean.
- **Known limits documented:** VLC 3.0.24 bundle has no XCB/X11 vout (xwindow is API-only there) and no matroska
  demuxer; VLC 3 `--aout=dummy` pins volume at 0; `DisplayRequestTracker` is delivered + tested but wired into the
  player page in P7-B10; `screenbox-app` relaxes only `unused_dependencies` because `screenbox-ui`/`screenbox-vlc` are
  used by the `render_bench` example and the future shell.

### What should be done next
P4-B6: `PlayQueueCoordinator`, `QueueService`, `PlayQueueContext` (receives `UpdateMediaOptionsMessage`, publishes
player into context, wires `MediaSourceFactory`). See `handoff/CURRENT.md`.

---

## P4-B6 — PlayQueueCoordinator, QueueService & PlayQueueContext

- **Status:** DONE (2026-12-19) · **Plan:** ../plan/phase-04-playback-engine.md#p4-b6---playqueuecoordinator-queueservice--playqueuecontext

### What is being done
Port `QueueService` pure logic (buffer indices, session builders, shuffle/backup, collection resolution, neighbor
enqueue) and the 1,072-line `PlayQueueCoordinator` message handlers + state machine over `PlayQueueContext` with
per-slot `QueueItemViewModel` identity, prefetch, transport hooks, and `EndReached` advance/replay off callback thread.

### How it was done
Tasks T4.6.1–T4.6.4, implemented against the compiler and tests from the first error. `screenbox-core::queue` gained
`service.rs` (`QueueService<M>`, shuffle/restore/backup, playlist + collection resolution, neighboring merge,
`MAX_QUEUE_SIZE`), `coordinator.rs` (`PlayQueueCoordinator<M>` — the single writer of `PlayQueueContext`, message
wiring, deferred play, drain-based event application) and `transport.rs` (`MediaTransportControls` seam for MPRIS2).
`view_models::queue_item` holds the `QueueItemViewModel<M>` slot with atomic badges. Two contract changes were needed
along the way: `QueueMedia::options` returns `Vec<String>` and gained `set_options(&self, ..)` (options live behind a
shared `Arc`), and `PlayerContext<P: ?Sized>` so the coordinator can hold `PlayerContext<dyn MediaPlayer>`.

### Outcome
The play queue is complete and is the single source of queue truth. Upstream semantics are preserved: in-place snapshot
diff under 200 items, origin stamped once per session and carried through shuffle/enqueue/removal, shuffle backup
only for a non-empty unshuffled session, `BroadcastSessionStarted` dedupe on `(session_id, entry_id)` with the
placeholder-expansion `replaced_entry_id` upgrade, `UpdateMediaOptionsMessage` keeping only `:option` tokens and
evicting buffered items except the current slot, repeat-one seeking vs repeat-all wrapping, and `previous()` restarting
past five seconds. Player events (`MediaEnded`/`MediaFailed`/`PlaybackStateChanged`) are forwarded over a channel and
applied by `drain()` on the UI thread, so nothing calls libvlc from a libvlc callback (ADR-0003); replacing the player
drops the stale queue first. 61 queue unit tests + 3 slot tests pass; the gated headless scenario passes on VLC 3.0.24
(20.1 s) and Cone VLC 4.0.0-dev (30.4 s), deadlock-free, with RSS flat across 1000 queue operations on both runtimes.
Workspace tests are 1023 passed / 0 failed / 3 ignored. Durable detail: `context/playback.md` §2f, `context/batch-log.md#p4-b6`.

### What should be done next
**Phase 4 is complete.** Promote P5-B1 (`LibraryService` & `LibraryCoordinator`) in `handoff/CURRENT.md`; P5-B3's
`MediaViewModel` must implement `QueueMedia` to be the production slot media type, P8-B1 implements
`MediaTransportControls` over MPRIS2, and P7-B10 wires the P4-B5 `DisplayRequestTracker` and video surface into the
player page. Stop here per the plan's End Note.
