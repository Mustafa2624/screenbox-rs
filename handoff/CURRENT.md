# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-19
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P4-B6 — PlayQueueCoordinator, QueueService & PlayQueueContext**
**Plan:** `plan/phase-04-playback-engine.md#p4-b6---playqueuecoordinator-queueservice--playqueuecontext`
**Previous work:** Phases 0–3 complete. P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 `0cb0119`, P4-B5 committed (see `git log`).
**This is the final batch of phase 4.**

---

## 1. What is being done

The **play queue core**: port `QueueService` pure logic, `PlayQueueCoordinator` message handlers/state machine,
`PlayQueueContext` and per-slot `QueueItemViewModel` identity, plus the transport-controls trait hook that
MPRIS2 will plug into in P8-B1. Queue items are canonical media entities wrapped by identity; coordinator owns all
writes to the queue context, and `EndReached` advances to the next/repeat item off the libvlc callback thread
(ADR-0003).

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/Coordinators/{IPlayQueueCoordinator.cs, PlayQueueCoordinator.cs}` (1,072 lines)
- `Screenbox.Core/Contexts/{PlayQueueContext.cs, PlayerContext.cs}`
- `Screenbox.Core/Services/{IQueueService.cs, QueueService.cs}` (534 lines)
- `Screenbox.Core/Models/{QueueSession.cs, QueueOrigin.cs, ShuffleBackup.cs, PlaybackNavigationResult.cs,
  PositionChangedResult.cs, ...}`, `Screenbox.Core/ViewModels/QueueItemViewModel.cs`,
  `Screenbox.Core/Messages/{PlayMediaMessage, SetQueueMessage, ClearQueueMessage, QueueRequestMessage,
  UpdateMediaOptionsMessage, QueueSessionStartedMessage, QueueCurrentItemChangedMessage,
  QueuePlaybackStateChangedMessage, QueueCanNavigateChangedMessage, RepeatModeChangedMessage,
  TrackNavigationMessage, TogglePlayPauseMessage, ChangeTimeRequest..., ...}`
- Tests: `Screenbox.Core.Tests/Coordinators/PlayQueueCoordinatorTests.cs`,
  `Services/QueueServiceTests.cs`, `Models/QueueSessionTests.cs`.

Dependencies already satisfied: P4-B2 (engine-neutral contracts, `PlayQueueBufferManager`,
`media_buffer_indices`), P4-B4 (`PlayerService`, `PlaybackControlService`, metadata), P4-B5 (video/audio output,
audio-device watcher, screen-saver tracker).

## 2. Already in place (do not rewrite)

- **`screenbox-core::playback`** (P4-B2/P4-B4): `MediaPlayer` (all `&self`, deliberately `!Send`/`!Sync`),
  `PlaybackItem` (`Send + Sync`, idempotent `dispose`), `PlayerService`, 18-event `MediaPlayerEvent` +
  `EventListenerStore`, track lists, `PlayQueueBufferManager<S>` keyed by slot identity,
  `media_buffer_indices` (current ± 2, ≤ 5, List-repeat wraps), `PlaybackControlService` with
  `NeighboringQueueParser`, and `testing::{TestMediaPlayer, TestPlayerService}`.
- **`screenbox-vlc::player`** (P4-B3): `VlcMediaPlayer` (`MediaPlayer` impl, event bridge, `close`,
  snapshot/frame-step), `VlcPlaybackItem`, track/chapter lists, dialog bridge. Use
  `MediaPlayer::as_any` for `VlcMediaPlayer` downcasts (upstream `player is VlcMediaPlayer` checks).
- **`screenbox-vlc::services`** (P4-B4/P4-B5): `PlayerService::initialize(swap_chain_options) -> Option<Arc<dyn MediaPlayer>>`
  (args: debug `--verbose=3`/release `--verbose=0`, `--no-osd`, then options verbatim),
  `create_playback_item` (applies per-media options at creation), `dispose_player`; `VlcMetadataService`;
  `RendererWatcher`/`CastService`; audio devices + `AudioDeviceWatcher`/`AudioDeviceSnapshot`/`AudioDeviceDelta`.
- **`screenbox-vlc::output`** (P4-B5): `VmemOutput` (primary, `BGRA` → `Bgra8Unorm`, 3-slot ring, padded buffer
  dims cropped via visible size from track info), `XWindowOutput` (X11 fallback; needs runtime with X11 vout).
  `screenbox-ui::video` holds `VideoFit`, `VideoRotation`, `VideoCrop`, `layout_video`, `VideoTexture`,
  `VideoSurface`.
- **`screenbox-app::platform::screen_saver::DisplayRequestTracker`** (P4-B5): refcounted D-Bus inhibitor
  (freedesktop then GNOME fallback), mock-bus tests; player-page wiring remains P7-B10.
- **Volume mapping** (P4-B5): normalized volume 1.0 = 100%, boost up to 2.0 = 200% ↔ libvlc gain `volume * 100`
  integer percent; `AudioDeviceWatcher` is polling-based (no `DefaultAudioRenderDeviceChanged` on Linux).
- **Constraints:** **no `unsafe` outside `screenbox-vlc`**; `screenbox-vlc` keeps
  `#![deny(unsafe_op_in_unsafe_fn)]`, `#![warn(missing_docs)]`, `// SAFETY:` on every `unsafe` block and docs
  on every public item. `screenbox-core` and `screenbox-ui` are `#![forbid(unsafe_code)]`.
  `scripts/check-deps.sh`: only `screenbox-app` may depend on `screenbox-ui`/`screenbox-vlc`; only
  `screenbox-vlc` may depend on `libloading`/contain `unsafe`; `screenbox-ui` must not depend on
  core/media/db/vlc/app/i18n.

## 3. What P4-B6 must do

### T4.6.1 Port `QueueService` pure logic first

- `GetMediaBufferIndices(currentIndex, count, repeatMode)` (exact window — already in core as
  `media_buffer_indices`; reuse it), queue session builders from files/folders/albums/artists/playlists/library/
  search results, shuffle order generation and backup restore (`ShuffleBackup`), next/previous navigation helpers
  used by `PlaybackControlService`, expandable/m3u resolution hooks (`TryResolveCollectionQueueAsync`
  equivalent), neighbor-file enqueue logic (`EnqueueAllFilesInFolder` setting behavior).
- Port `QueueServiceTests` + `QueueSessionTests`. `QueueSession` slot identity is `Arc::ptr_eq`; do not
  re-derive buffer indices.

### T4.6.2 Port `PlayQueueCoordinator` event/message handlers

- Read `PlayQueueCoordinator.cs` thoroughly; reproduce every receive handler and async pipeline:
  - Messages: `PlayMediaMessage`, `ClearQueueMessage`, `SetQueueMessage`, `UpdateMediaOptionsMessage`,
    `QueueRequestMessage`, `QueuePlaybackStateRequestMessage` if present, `PropertyChangedMessage<IMediaPlayer?>`,
    and `QueueRequestMessage`-family requests.
  - Methods: `CanNext/CanPrevious`, `NextAsync/PreviousAsync` (wrap/repeat end behavior), `Clear()`,
    `PlayAsync(item, allowExpand)`, `Enqueue(items, insertIndex)`, `Remove(item)`, `InsertNext(media)`,
    `ResetCurrentItem()`, `ExpandAndPlayAsync`, `CheckSubItemsAsync` (deferred upgrade with
    `ReplacedEntryId`), `RaiseCanNavigateChanged`, `SetCurrentItem(value, shouldPlay)`,
    `ProcessCurrentItemChangedAsync`, `ApplyQueueSnapshot`, `ClearQueue`, `ApplyNavigationResultAsync`,
    `GetCurrentPlaybackState`, `BroadcastPlaybackState`, `OnMediaFailed`, `OnPlaybackStateChanged`,
    `OnEndReached` (advance to next or repeat; use off-callback spawn per ADR-0003), `OnCollectionChanged`
    (update shuffle backup, buffer, duration), `BroadcastSessionStarted` (origin dedupe entry ID + container vs
    single media recording semantics), shuffle/repeat mode handlers.
  - State in `PlayQueueContext`: `Items` (observable queue slots `QueueItemViewModel`), `CurrentItem`,
    `CurrentIndex`, `ActiveSessionId`, `ActiveOrigin`, `ShuffleMode`, `RepeatMode`; coordinator writes
    exclusively; observed by VMs/coordinators. Maintain per-slot `QueueItemViewModel` identity and
    `QueueOrigin` semantics (ADR-0004); no cloning of canonical `MediaViewModel`.
  - Buffer prefetch via `PlayQueueBufferManager.UpdateBuffer` on queue/current changes; thumbnails prefetch for
    adjacent items (inspect upstream source/hook names; port at right abstraction level).
  - Media transport controls (Windows SystemMediaTransportControls) → trait hook; port coordinator logic
    (button pressed next/prev/play/pause, repeat updates) with fake transport test; P8-B1 plugs in MPRIS2.

### T4.6.3 Coordinate with playback events

- `EndReached` → next/repeat; failure/error notification behavior (messages to UI); playback state messages;
  `QueueSessionStartedMessage(Origin, Media, ReplacedEntryId)`;
  `ChangeTimeRequestMessage`/`ChangeVolumeRequestMessage`/`PlaybackRate` request handling thresholds/debounce
  if in coordinator (audit source; some live in PlayerPageViewModel P7).

### T4.6.4 Tests & headless E2E

- Port `PlayQueueCoordinatorTests` + `QueueServiceTests` + `QueueSessionTests` using Rust
  `TestMediaPlayer`/fakes; property tests for shuffle (permutation + restore), repeat cycle, duplicate media in
  queue (per-slot identity), expandable placeholder upgrade.
- Headless scenario runner drives real fixtures through `PlayQueueCoordinator` + `VlcMediaPlayer` (no UI):
  play folder, next/prev, shuffle on/off, repeat one/all, remove current, insert next, end of queue → state
  assertions + leak check (1000 queue ops memory stable); deadlock-free.

### Rust deliverables

- `crates/screenbox-core/src/queue/{service,coordinator,context,session}.rs`,
  `crates/screenbox-core/src/view_models/queue_item.rs`, transport trait fake.

### Verification gate

- Ported coordinator/queue/session tests all pass; headless real-libvlc queue scenario passes (fixtures looped
  end-to-end, deadlock-free); debug guard confirms no libvlc calls on the callback thread; state transitions match
  source tests; memory stable across 1000 queue operations.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps`, `./scripts/check-deps.sh`,
  `cargo deny check`, gated libvlc tests on both runtimes, `./scripts/ci.sh`.

### Handoff & context updates

- `context/playback.md`: queue/coordinator behavior summary, buffer indices rule, session/origin semantics,
  transport-controls trait shape, deadlock-safe advance path.
- `context/performance.md`: any queue measurement if relevant.
- `context/batch-log.md`: P4-B6 entry.
- `handoff/phase-04.md`: mark P4-B6 DONE and phase complete; `handoff/CURRENT.md`: promote P5-B1;
  `current_batch.md`: clear to four headings.

## 4. Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
cargo deny check
cargo fmt --all
./scripts/ci.sh
```

**Gated libvlc tests** (feature `libvlc-tests`, off by default; `--test-threads=1` required — parallel libvlc
instances in one process have crashed):

```bash
# VLC 3.0.24 — no matroska demuxer, 0 renderer discoverers, no xcb/x11 vout plugin in this bundle
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
  cargo test --offline -p screenbox-vlc --features libvlc-tests -- --test-threads=1

# VLC 4.0.0-dev — has libmkv_plugin.so, 4 renderer discoverers, XCB/X11 vout
SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
  cargo test --offline -p screenbox-vlc --features libvlc-tests -- --test-threads=1
```

- Gated `tests/output.rs` (5 tests: vmem frames/snapshot/seek/pause, solid-red BGRA check, audio/volume/watch,
  100 open/close cycles, xwindow attach) needs a working X display for the xwindow test; use
  `scripts/headless_x.sh start 5 1280x720` and `DISPLAY=:5` (status: `scripts/headless_x.sh status`). The
  xwindow test skips cleanly without a reachable X server, and VLC 3 logs `video output creation failed` because
  its bundle has no XCB plugin (API test still passes); VLC 4 creates the native output.
- **Cargo offline:** crates.io returns 403 on this machine; always pass `--offline`.
- VLC 4 prints heavy Fontconfig/Xlib/libva noise on stderr; filter with `grep -vE 'Fontconfig|Xlib|libva|dev' `.
- **Never call libvlc Stop/Play from inside a libvlc callback** (ADR-0003). For vmem, lock/unlock/display run on
  libvlc's decoder/vout thread: minimal work, never call back into libvlc. `EndReached` advance must spawn off the
  callback thread.
- **4.x `stop` is asynchronous**: `VlcMediaPlayer::close`/`set_playback_item(None)` call `wait_for_stopped`
  (≤5 s); keep that path in teardown.
- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- Clippy `-D warnings` gotchas already hit: `collapsible_if`, `collapsible_match`,
  `cloned_ref_to_slice_refs`, `field_reassign_with_default`, `let_and_return`, `new_ret_no_self`,
  non-snake-case fn names, redundant closures, `inconsistent_digit_grouping`, `arc_with_non_send_sync`,
  `too_many_arguments` (7 max), rustdoc redundant/broken/private intra-doc links, cast lints,
  `module_inception`, unused imports. Every public item needs a doc comment; every `unsafe` block a
  `// SAFETY:` comment.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored (regenerated by `scripts/make_fixtures.py`); tracked
  test data lives under `crates/.../tests/fixtures/`. Do not touch `tests/e2e/runner.py`,
  `tests/e2e/test_runner.py`, `tests/baselines/budgets.json`, or the `SBX_E2E` marker protocol.
- Commit signing unavailable: write the message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Upstream C# cannot be executed here (no `dotnet`/`mono`): port by reading source.
- Release builds with `codegen-units=1` + thin LTO take ~5 minutes cold; keep benchmarks in `--release`.
- **End Note in the plan:** stop after each batch when it completes — do not start P5-B1.

## 5. Facts worth not re-deriving

- **P4-B5 (full detail in `context/playback.md` §2e and `context/batch-log.md#p4-b5`):**
  - **Bridge choice:** `vmem` → wgpu texture → egui is primary; `xwindow` (`libvlc_media_player_set_xwindow`) is
    X11 fallback/bench baseline. Only a wgpu texture composites inside egui/Wayland; xwindow needs a runtime with
    an X11 vout plugin (VLC 3 dev bundle lacks it; VLC 4 has it).
  - **Chroma is `BGRA`, not `RV32`:** VLC 3 `RV32` is packed `B,G,R,X`, but VLC 4 aliases `RV32` to XRGB
    (`X,R,G,B`; solid-red byte check read `[255,252,0,0]`). `BGRA` yields `B,G,R,X` on both runtimes →
    `wgpu::TextureFormat::Bgra8Unorm` (gamma space). `VmemFormat::is_bgra()`,
    `VideoPixelFormat::from_chroma(*b"BGRA")`.
  - **Padding:** libvlc's format callback receives decoder-aligned storage dims (VLC 3: 320x240→320x258,
    64x64→64x66, 1280x720→1280x738, 1920x1080→1920x1090); visible picture is top-left 1:1, padding bottom/right.
    Visible size comes from track info (`natural_video_width/height`), UI crops with `VideoCrop`; `render_bench`
    does the same crop.
  - **Pause (VLC 3):** vmem lock/unlock/display keep firing during pause (libvlc redraws held picture), so
    counters/sequence can advance while `Paused`; UI should hold/upload last texture and not assume frozen
    counters.
  - **Snapshot:** `try_take_snapshot` works with vmem active on both runtimes.
  - **Ring:** 3 slots; allocate/reallocate only in format callback; no allocations/locks/condvars in callbacks or
    `with_latest_frame` (counting allocator unit test); `Arc<VmemState>` kept alive in player keepalive until
    after libvlc player release.
  - **Volume:** 1.0 = 100%, boost 2.0 = 200% ↔ libvlc gain integer percent `volume * 100`; negative gain means no
    audio output and is skipped; VLC 3 `--aout=dummy` pins volume at 0.
  - **Audio watcher:** polling `AudioDeviceWatcher::poll` (snapshot/delta); no Linux equivalent of
    `DefaultAudioRenderDeviceChanged`; libvlc `MediaPlayerAudioDevice` maps to `PlayerEvent::AudioDeviceChanged`.
  - **Inhibitor:** `DisplayRequestTracker` tries `org.freedesktop.ScreenSaver` then
    `org.gnome.SessionManager`; refcount 0→1 Inhibit, 1→0 UnInhibit; blocking zbus on control path; errors
    logged/swallowed; mock-bus tests use private `dbus-daemon`. Not yet wired to a player page (P7-B10).
  - **Benchmark harness:** `crates/screenbox-app/examples/render_bench.rs` (`--bridge vmem|xwindow`, `--media`,
    `--seconds`, `--size`, `--fit`, `--rotation`, `--crop`, `--seek-ms`, `--pause-at`, `--resize-at`,
    `--fullscreen-at`, `--x11-display :5`, `--label`) prints JSON + `SBX_E2E bench` marker.
- **P4-B4 (full detail in `context/playback.md` §2d and `context/batch-log.md#p4-b4`):**
  - `PlayerService::initialize` args: debug `--verbose=3` / release `--verbose=0`, `--no-osd`, then
    `swap_chain_options` verbatim; `--aout=winstore` and `--d3d11-upscale-mode` dropped; no libvlc log
    callback (`va_list`); failures log `tracing::error!` and return `None`.
  - `create_playback_item` rejects non-`VlcMediaPlayer`; file/URI sources build media and apply options at
    creation. `dispose_player` calls `close()` then drops the `Arc`.
  - Metadata: `VlcMetadataService::get_media_info` downcasts `PlaybackMetadataItem::as_any`; parse wait 10 s
    cancellation-aware; `VlcTrackInfo` has `bitrate`/`width`/`height`.
  - Audio devices: both runtimes export enum/list_release; 3.0.24 lists ALSA/PipeWire devices, 4.0.0-dev lists
    2 (`"52"`, `"6798"`). Core `MediaPlayer::audio_device()` stays `None`; setter `device.id ?? output_device`.
  - Renderer discovery: 3.0.24 lists **0**; 4.0.0-dev lists **4** (`upnp_renderer` ×2, `avahi_renderer` ×2).
    `RendererWatcher::start` keeps first that starts; `stop` clears without lost events.
  - `UpdateMediaOptionsMessage` receiver and `PlayerContext` publishing belong to **P4-B6**; `VlcPlaybackItem`
    currently has `None` `MediaSourceFactory` until P4-B6 wires playlist expansion.
  - Dialogs: `PlayerService::initialize` does not attach `DialogRegistration`; app attaches its `DialogSink`
    (P7).
- **`MediaPlayer::as_any`** exists (returns `&dyn Any`) for `VlcMediaPlayer` downcasts; `TestMediaPlayer`
  implements it.
- **Track ids are strings** end to end: 3.x numeric (`"4"`), 4.x opaque (`"spu/4"`, `"audio/2"`,
  `"video/1"`).
- **Delays are milliseconds** on public `MediaPlayer` API (`µs/1000.0` out, `ms*1000.0` in,
  `EPSILON = 0.0001`); upstream `double` seconds; libvlc stores µs.
- **`MediaPlaybackState` has five members** (`None=0 … Paused=4`, no `Stopped`); libvlc
  `Stopped`/`EndReached` map to `None`.
- **4.x needs capability/track/chapter callbacks** (all wired in `handle.rs`); teardown waits for async stop.
- **Runtime differences:** 3.x has no matroska demuxer; 3.x `--aout=dummy` pins volume at 0 and swallows
  `set_volume`/`set_muted`; 4.x never emits `ESAdded` for external subtitle via `add_subtitle`; 4.x selects
  subtitle index 0 after load, 3.x leaves `-1`.
- **Core language table** maps `fre`→French and `spa`→"Spanish; Castilian" but not `fra`; raw tag kept.
- **`PlaybackMetadataItem` and `SnapshotSource` are blanket-implemented**; do not add impls.
- **`VlcDialogHandler` progress dialogs are intentional no-ops** upstream; attach half done, real UI sink P7.
- **`ChapterList` leaks one `Box<[ChapterCue]>` per load** by design (bounded; documented at site).
- **`Instance::new` returns `Arc<Instance>`**; `Instance`/`Media`/`MediaPlayer`/`VlcMediaPlayer` are
  `Send + Sync` via documented `unsafe impl`s; only rule stays "never Stop/Play from a callback".
- `services::renderer` listener subscriptions are `RendererSubscription` guards; callbacks run on libvlc
  threads and run inline (UI must marshal to its own thread).
