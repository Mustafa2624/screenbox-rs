# Handoff Ledger — Phase 4: Playback Engine, libvlc Bridge & Play Queue Core

Plan: `../plan/phase-04-playback-engine.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P4-B1 | libvlc FFI & safe bindings | DONE | 2026-12-18 |
| P4-B2 | Engine-neutral contracts & buffer manager | DONE | 2026-12-18 |
| P4-B3 | VlcMediaPlayer, items, tracks & dialogs | IN_PROGRESS | — |
| P4-B4 | PlayerService, metadata, renderer discovery & controls | PENDING | — |
| P4-B5 | Video/audio output bridge & display integration | PENDING | — |
| P4-B6 | PlayQueueCoordinator, QueueService & PlayQueueContext | PENDING | — |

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

- **Status:** PENDING · **Plan:** ../plan/phase-04-playback-engine.md#p4-b3---vlcmediaplayer-items-tracks--dialogs

### What is being done
Port `VlcMediaPlayer` (events, state transitions, position/duration, seek/rate/volume/mute/delay clamping, snapshot,
subtitles, frame stepping, chapters, source rect, audio device), `VlcPlaybackItem`, track lists, chapter list, and
`VlcDialogHandler` login/question/progress bridge.

### How it is being done
Planned tasks T4.3.1–T4.3.4. Must encode the no-sync-libvlc-call-from-callback rule (test debug guard) and exact
volume/delay unit conversions from source. Integration tests with real libvlc on fixtures; stress 1000 seeks / 500
EndReached replays / 200 queue swaps.

### What should be done next
After P4-B2: implement event mapping + items/tracks/dialogs + real VLC integration tests incl. deadlock guard and leak/
RSS checks; document mapping tables in `context/playback.md`, promote P4-B4.

---

## P4-B4 — PlayerService, metadata, renderer discovery & controls

- **Status:** PENDING · **Plan:** ../plan/phase-04-playback-engine.md#p4-b4---playerservice-metadata-renderer-discovery--controls

### What is being done
Port `PlayerService` (LibVLC instance args incl. `GlobalArguments`, player lifecycle, media option updates, audio
devices), `VlcMetadataService`, `PlaybackControlService` (next/prev/repeat/wrap logic), `RendererWatcher`/`CastService`
discovery and `SetActiveRenderer`.

### How it is being done
Planned tasks T4.4.1–T4.4.5; audit exact upstream LibVLC args from `PlayerService.cs`; port `PlaybackControlServiceTests`/
metadata tests; renderer discoverer verified with fake + real Linux discoverer status recorded.

### What should be done next
After P4-B3: implement services, run ported tests, document args table/audio device mapping/renderer module availability
in `context/playback.md`, promote P4-B5.

---

## P4-B5 — Video/audio output bridge & display integration

- **Status:** PENDING · **Plan:** ../plan/phase-04-playback-engine.md#p4-b5---videoaudio-output-bridge--display-integration

### What is being done
Benchmark and choose the video output path (vmem → reusable wgpu texture ring vs native window underlay/xwindow),
implement bridge + letterbox/aspect/crop/HiDPI/resize/surface-loss handling, `VideoSurface` widget contract, audio
integration and D-Bus screen-saver inhibitor.

### How it is being done
Planned tasks T4.5.1–T4.5.4 (bench protocol for 720p/1080p60/4K: copy cost, CPU, latency, RSS); no per-frame allocs
(instrumented via counting allocator); mock D-Bus inhibitor test.

### What should be done next
After P4-B3: run bridge benchmark, implement chosen bridge + fallback, verify visual correctness via screenshots and
budgets, record numbers in `context/performance.md` and bridge format/ring in `context/playback.md`, promote P4-B6.

---

## P4-B6 — PlayQueueCoordinator, QueueService & PlayQueueContext

- **Status:** PENDING · **Plan:** ../plan/phase-04-playback-engine.md#p4-b6---playqueuecoordinator-queueservice--playqueuecontext

### What is being done
Port `QueueService` pure logic (buffer indices, session builders, shuffle/backup, collection resolution, neighbor
enqueue) and the 1,072-line `PlayQueueCoordinator` message handlers + state machine over `PlayQueueContext` with
per-slot `QueueItemViewModel` identity, prefetch, transport hooks, and `EndReached` advance/replay off callback thread.

### How it is being done
Planned tasks T4.6.1–T4.6.4. Port `PlayQueueCoordinatorTests`, `QueueServiceTests`, `QueueSessionTests`; add property
tests for shuffle/repeat/duplicate-slot semantics; headless real-libvlc queue scenario + 1000-op leak check.

### What should be done next
After P4-B2 + P4-B4: port QueueService + tests, then coordinator handlers + tests, run headless real-vlc scenario and
deadlock guard, document queue/origin/transport-hook behavior in `context/playback.md`; Phase 4 complete → promote P5-B1.
