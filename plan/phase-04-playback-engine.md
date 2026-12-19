# Phase 4 — Playback Engine, libvlc Bridge & Play Queue Core

**Goal:** port the playback subsystem faithfully: safe libvlc bindings, engine-neutral contracts, `VlcMediaPlayer`
with all events/tracks/chapters/dialogs, playback services (player, metadata, renderer discovery, controls), the
video/audio output bridge, and the full `PlayQueueCoordinator` + `QueueService` + `PlayQueueContext`.

**Phase exit criteria:** libvlc loads and plays fixtures on Linux; all ported playback tests pass incl.
`PlayQueueCoordinatorTests`, `QueueServiceTests`, `PlayQueueBufferManagerTests`, `VlcDialogHandlerTests`;
callback-deadlock soak passes; video frames render through the UI surface at budgeted performance/RSS; queue
scenarios pass via injected input when shell exists (P4-B6 headless + later E2E).

**Upstream invariants to preserve (ADR-0002/0003/0004):**
- Zero `libvlc` types outside `screenbox-vlc`; all playback goes through `IMediaPlayer`/`IPlaybackItem`/track types.
- Never call libvlc Stop/Play/Replay synchronously from a libvlc callback thread; offload/spawn and marshal UI
  synchronously only.
- Canonical media entities are never cloned; queue slots/buffer keying uses slot identity (`QueueItemViewModel`).

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P4-B1 | libvlc FFI & safe bindings | P0-B2, P0-B4 | DONE |
| P4-B2 | Engine-neutral contracts & buffer manager | P1-B1, P4-B1 | DONE |
| P4-B3 | VlcMediaPlayer, items, tracks & dialogs | P4-B2 | DONE |
| P4-B4 | PlayerService, metadata, renderer discovery & controls | P4-B3 | DONE |
| P4-B5 | Video/audio output bridge & display integration | P4-B3 | DONE |
| P4-B6 | PlayQueueCoordinator, QueueService & PlayQueueContext | P4-B2, P4-B4 | DONE |

---

## P4-B1 — libvlc FFI & safe bindings — **DONE** (2026-12-18)

- **Depends on:** P0-B2, P0-B4
- **Source map:** `Screenbox.Core/Playback/VlcMediaPlayer.cs`, `VlcPlaybackItem.cs`, `Vlc*TrackList.cs`,
  `VlcChapterList.cs`, `VlcDialogHandler.cs`, `Helpers/VlcMediaExtensions.cs`, `Helpers/VlcArgumentHelper.cs`,
  `Services/PlayerService.cs`, `Services/CastService.cs`, `Helpers/RendererWatcher.cs`, `Directory.Packages.props`
  (`LibVLCSharp.UWP 3.10.2`, `LibVLC.UWP 3.0.24`).

### Tasks
1. **T4.1.1 Resolve libvlc on this machine and on targets**
   - Dev environment: bundled VLC 4.0.0-dev libs at `~/.local/share/cone-player/usr/lib/` (`libvlc.so.12`,
     `libvlccore.so.9`, plugins under `usr/lib/vlc`); no system `libvlc.pc` as of 2026-12-16.
   - Implement `Loader`: search env `SCREENBOX_LIBVLC_DIR`/`LIBVLC_PATH`, `pkg-config --variable=libdir libvlc`,
     common dirs, and the Cone bundle path; load with `libloading` (or link via build script if pkg-config exists),
     set plugin path discovery (`VLC_PLUGIN_PATH`) carefully and document required runtime env in `context/playback.md`.
   - Handle ABI differences between libvlc 3.x and 4.x (Screenbox targets LibVLC 3.0.24; local test runtime is 4.x):
     bind the stable 3.x API surface used by LibVLCSharp; verify symbols exist at load time and provide clear
     diagnostics; record any 4.x-only symbol differences found.
2. **T4.1.2 Typed FFI surface (`screenbox-vlc::ffi`)**
   - Hand-write or bindgen a minimal, documented `unsafe` surface for: `libvlc_new`, `libvlc_release`, version,
     `libvlc_media_new_path`/`new_location`/`new_fd`? + `add_option`, media parse/event manager, subitems,
     `libvlc_media_player_new`, `set_media`, `play`, `pause`, `stop`, `set_time`, `get_time`, `get_length`,
     `get_position`, `set_position`, `set_rate`, `get_rate`, `set_volume`, `get_volume`, `set_mute`, `get_mute`,
     `set_chapter`, `get_chapter`, `get_chapter_count`, `get_chapter_descriptions`, `next_frame`/`previous_frame`,
     `video_get_size`, `video_get_width/height`, `video_set_aspect_ratio`, `video_set_scale`?, `video_take_snapshot`,
     `video_set_deinterlace`?, `set_subtitle_delay`/`set_audio_delay` (get variants),
     track info APIs: `audio_get_track_count/get_track/get_track_description/get_track_id/set_track`,
     `video_get_track_*`, `media_player_get_tracks`? etc.; event manager:
     `libvlc_media_player_event_manager`, `libvlc_event_attach/detach` for all 16 event types used by
     `VlcMediaPlayer` (MediaPlayerPlaying, Paused, Stopped, EndReached, EncounteredError, Opening, Buffering,
     TimeChanged, PositionChanged?, LengthChanged, SeekableChanged, ESSelected, ESAdded, ESDeleted?, ChapterChanged,
     MediaChanged, MediaSubItemAdded, MediaSubItemTreeAdded, MediaPlayerTitleChanged?, MediaPlayerSnapshotTaken?,
     VolumeChanged, MutedChanged, AudioDevice?, RendererDiscoverer events, MediaPlayerVout?, etc. — audit
     `VlcMediaPlayer.cs` event handlers and attach list exact events);
     audio output/device enumeration (`libvlc_audio_output_list_get`, `audio_output_device_enum`,
     `audio_output_device_set`, `audio_output_set`); media options/media info for metadata
     (`libvlc_media_get_meta`, `libvlc_media_tracks_get`? / `libvlc_media_get_mrl`, `libvlc_media_subitems`);
     dialog callbacks (`libvlc_media_player_set_dialog_callbacks` er, Login/Question/Progress callbacks — the
     DialogHandler part) and their C ABI; `libvlc_media_parse_async`/`get_parsed_status` if needed.
   - Callbacks must be `extern "C"` with `catch_unwind` guards and userdata pointer management (RAII registration
     objects unregister in Drop).
3. **T4.1.3 Safe ownership wrapper** — `Instance`, `Media`, `MediaPlayer` handle wrappers with `Arc`/non-Send
   guarantees documented (callbacks on native threads; wrapper methods callable from runtime threads; define safe
   concurrency); `Send`/`Sync` only where libvlc guarantees; memory-leak tests.
4. **T4.1.4 Smoke example/test** — `crates/screenbox-vlc/examples/probe.rs`: load libvlc from Cone bundle, print
   version, create player, play fixture to `--vout=dummy --aout=dummy`, wait for Playing/EndReached events; log
   timeline. Run under `LIBVLC_PATH` docs. Verify no leaks under repeated create/destroy (ASAN/valgrind if feasible
   or counter tests).

### Rust deliverables
- `crates/screenbox-vlc/{build.rs,src/ffi.rs,src/loader.rs,src/handle.rs,examples/probe.rs}`; runtime path docs.

### Verification gate
- `cargo test -p screenbox-vlc` includes loader test loading modest env-provided libvlc and symbol-check test
  (skipped with clear message when libvlc absent, but must pass on reference machine).
- Probe example plays fixture 2 s and receives Opening→Playing→EndReached event sequence; repeated 100×
  create/play/destroy cycles RSS stable (±5 MB).
- Exact libvlc runtime discovery + env vars documented in `context/playback.md`.

### Handoff & context updates
- `context/playback.md`: libvlc loading protocol, ABI version notes (3.x vs 4.x), event list, required env.
- `context/batch-log.md`: P4-B1 entry.
- `handoff/CURRENT.md`: promote P4-B2.

---

## P4-B2 — Engine-neutral contracts & buffer manager — **DONE** (2026-12-18)

- **Depends on:** P1-B1, P4-B1
- **Source map:** `Screenbox.Core/Playback/{IMediaPlayer.cs, IPlaybackItem.cs, MediaTrack.cs, AudioTrack.cs,
  VideoTrack.cs, SubtitleTrack.cs, ISingleSelectMediaTrackList.cs, ISubtitleTrackList.cs, SingleSelectTrackList.cs,
  IPlayQueueBufferManager.cs, PlayQueueBufferManager.cs (178 lines)}`,
  `Screenbox.Core.Tests/Helpers/{TestMediaPlayer.cs, TestPlayerService.cs}`,
  `Screenbox.Core.Tests/Playback/PlayQueueBufferManagerTests.cs`, `Screenbox.Core.Tests/Playback/VlcDialogHandlerTests.cs`.

### Tasks
1. **T4.2.1 Port playback traits/models (no libvlc types!)**
   - `MediaPlayer` trait: properties (Position, NaturalDuration, Volume, IsMuted, PlaybackRate, SubtitleDelay,
     AudioDelay, NormalizedSourceRect, AudioDevice, PlaybackState, PlaybackItem, CanSeek, IsLoopingEnabled,
     BufferingProgress, NaturalVideoWidth/Height, CanPause, Chapter) and methods (Play, Pause, Stop/Close,
     StepForwardOneFrame, StepBackwardOneFrame, NextChapter, PreviousChapter, TryTakeSnapshot, AddSubtitle,
     SetOptions?, Seek/Position setter behavior) + 16 events (use enum `MediaPlayerEvent` with payload channel or
     observer trait; keep event ordering/threading documented: events delivered off native threads, consumers
     marshal).
   - `PlaybackItem` trait (`IDisposable` → `Drop`), track models `MediaTrack`, `AudioTrack`, `VideoTrack`,
     `SubtitleTrack`, `ChapterCue`, `SingleSelectTrackList`, `SubtitleTrackList`, selection change events.
   - `MediaPlaybackState` enum mapping upstream `Windows.Media.Playback.MediaPlaybackState` (None/Opening/Buffering/
     Playing/Paused/Stopped — exact variants/numeric from source usage) and repeat mode enum.
2. **T4.2.2 Port `PlayQueueBufferManager`** — sliding window using `IQueueService.GetMediaBufferIndices`
   (indices computed in `QueueService`; port in P4-B6 or share pure function now), keyed by queue slot identity
   (`QueueItemViewModel` → slot id), `TryGetPlaybackItem` (by queue slot and by media), `GetOrCreatePlaybackItem`,
   `CleanPlaybackItem(s)`, `Clear`, `UpdateBuffer(player, session, repeatMode)`, dispose semantics. Exact window
   size/repeat wrap behavior comes from `QueueService.GetMediaBufferIndices` — audit and record.
3. **T4.2.3 Test doubles** — Rust `TestMediaPlayer`, `TestPlayerService` implementing traits with scripted
   events/state; used by every later ViewModel/Coordinator test.
4. **T4.2.4 Tests** — port `PlayQueueBufferManagerTests` and `VlcDialogHandlerTests` (dialog result modeling can be
   pure); test buffer window updates on index change/repeat/shuffle/queue replacement, item disposal on eviction.

### Rust deliverables
- `crates/screenbox-core/src/playback/{mod,traits,events,tracks,state}.rs`,
  `crates/screenbox-core/src/playback/buffer.rs`, `crates/screenbox-core/src/testing/player.rs`.

### Verification gate
- Trait objects compile with `TestMediaPlayer`; ported buffer tests + dialog handler tests pass; no libvlc import in
  `screenbox-core` (check-deps).

### Handoff & context updates
- `context/playback.md`: playback trait contract, event delivery model, buffer window rule.
- `context/batch-log.md`: P4-B2 entry.
- `handoff/CURRENT.md`: promote P4-B3.

---

## P4-B3 — VlcMediaPlayer, playback items, tracks & dialogs — **DONE** (2026-12-18)

- **Depends on:** P4-B2
- **Source map:** `Screenbox.Core/Playback/{VlcMediaPlayer.cs (595 lines), VlcPlaybackItem.cs, VlcAudioTrackList.cs,
  VlcVideoTrackList.cs, VlcSubtitleTrackList.cs, VlcChapterList.cs, VlcDialogHandler.cs}`,
  `Screenbox.Core/Helpers/VlcMediaExtensions.cs`, tests `VlcDialogHandlerTests.cs`.

### Tasks
1. **T4.3.1 Port `VlcMediaPlayer` faithfully**
   - Constructor creates `libvlc_media_player_new`, attaches all event handlers, owns dialog handler, audio device
     callbacks (Linux: libvlc audio output device enumeration + default-device change via Pulse/PipeWire events if
     libvlc supports; otherwise poll/on-demand enumeration — document).
   - Event handling rules from `VlcMediaPlayer.cs` (read line-by-line): `TimeChanged` updates Position, raises
     PositionChanged; `LengthChanged` updates NaturalDuration; `Playing`/`Paused`/`Stopped`/`EndReached` state
     transitions and events; `EncounteredError` → MediaFailed; `MediaChanged`/`ESAdded`/`ESSelected` update
     track/subtitle chapter lists and `PlaybackItem`; `Buffering` progress events; `ChapterChanged`; `CanSeek`;
     `NaturalVideoSizeChanged`; volume/mute/rate/delay setters clamp/convert exactly (check volume scaling 0-200%,
     scratch/clamping, delay milliseconds conversion, SubtitleDelay/AudioDelay sign conventions).
   - **Deadlock rule (ADR-0003):** inside `EndReached` handler, Replay must be spawned off the callback thread (Rust:
     `tokio::spawn` / dispatcher enqueue → runtime) — never synchronously call libvlc. Apply to any mutating call
     from callbacks (`MediaEnded` event semantics preserved).
   - `Play()`, `Pause()`, `Close()`, `TryTakeSnapshot(destFolder, width, height)`, `AddSubtitle(file, select)`,
     `StepForward/BackwardOneFrame`, `NextChapter`/`PreviousChapter`, `NaturalSourceRect` normalized crop rect
     (from libvlc video crop), `AudioDevice` selection.
2. **T4.3.2 Port `VlcPlaybackItem` and track lists**
   - Media wrapper creation options (`Media` from source, options, `UpdateMediaOptions` messaging path), parse/
     subitem handling for expandable sources (`SubItems`/`ExpandedMediaItem`); track list wrappers map libvlc track
     descriptions to `AudioTrack`/`VideoTrack`/`SubtitleTrack`, selection setter calls libvlc `set_track` id;
     subtitle track "Disable"/"None" handling; `VlcChapterList`/`VlcChapterList` chapter descriptions to
     `ChapterCue` (`ChapterHelper`); dispose frees media/player handles deterministically (Drop + explicit).
   - `VlcDialogHandler`: implement libvlc dialog callbacks for Login, Question, Progress (types numeric constants),
     relay to UI via messaging (`LoginDialogRequestMessage`, `QuestionDialogRequestMessage`) returning results to
     libvlc; thread-safe blocking bridge with timeouts/cancellation; port `VlcDialogHandlerTests`.
3. **T4.3.3 Add TimedMetadata/other LibVLCSharp surfaces only if used** — audit `VlcMediaPlayer.cs` & tests;
   don't port unused APIs.
4. **T4.3.4 Integration tests with real libvlc** — play fixture, assert events order/state/position advances; seek,
   pause, rate, volume/mute, track switching, chapters, snapshot file created, subtitle file added, frame stepping
   (needs vout dummy? frame stepping needs video output — test in P4-B5), metadata retrieval, playlist media
   (m3u). Stress: 1000 rapid seeks, 500 EndReached→Replay cycles, 200 queue swaps; assert RSS plateau/no deadlock
   (timeouts fail test). Run under both `vout=dummy` and actual output later.

### Rust deliverables
- `crates/screenbox-vlc/src/{player,item,tracks,chapters,dialogs,vlc_media}.rs`, integration tests under
  `crates/screenbox-vlc/tests/` gated on libvlc availability.

### Verification gate
- Ported `VlcDialogHandlerTests` + new VlcMediaPlayer integration tests pass on reference machine with Cone
  libvlc; stress soak passes without deadlock/leak; event-thread assertions ensure no libvlc call from inside
  callback thread (add debug assertion/thread-local guard in wrapper during tests).
- Performance: play 1080p fixture with dummy vout, measure CPU/RSS baseline recorded.

### Handoff & context updates
- `context/playback.md`: VlcMediaPlayer event mapping table, delay/volume units, deadlock-safe pattern,
  dialog callback protocol, track id semantics.
- `context/batch-log.md`: P4-B3 entry.
- `handoff/CURRENT.md`: promote P4-B4.

---

## P4-B4 — PlayerService, metadata, renderer discovery & playback controls — **DONE** (2026-12-18)

- **Depends on:** P4-B3
- **Source map:** `Screenbox.Core/Services/{IPlayerService.cs, PlayerService.cs (219 lines),
  IPlaybackMetadataService.cs, VlcMetadataService.cs, ICastService.cs, CastService.cs,
  IPlaybackControlService.cs, PlaybackControlService.cs}`, `Screenbox.Core/Helpers/RendererWatcher.cs`,
  `Models/Renderer.cs`, `Playback/VlcMediaPlayer.cs` (audio device part),
  `Screenbox.Core/Messages/{UpdateMediaOptionsMessage, Playback...}`,
  tests: `VlcMetadataServiceTests.cs`, `PlaybackControlServiceTests.cs`, `TestPlayerService.cs`.

### Tasks
1. **T4.4.1 Port `PlayerService`** — owns LibVLC instance (initialization arguments: global args from settings
   `Values/GlobalArguments` + defaults; audit `PlayerService.cs` for exact `--no-...`/options), creates/disposes
   `VlcMediaPlayer` instances, attaches `PlayerContext.MediaPlayer`, updates media options
   (`UpdateMediaOptionsMessage` receiver), handles player creation failure (load error → critical error path),
   audio device list & default-device updates, `DisposePlayer`. Check exact LibVLC args upstream passes on UWP
   (e.g. `--no-video-title-show`, hardware decoding flags) and map Linux equivalents; record in context.
2. **T4.4.2 Port `VlcMetadataService` (PlaybackMetadataService)** — reads live metadata from playback item/VLC
   (`libvlc_media_get_meta`/tracks) and maps to `MediaMetadata`/`MediaInfo` updates; port tests
   `VlcMetadataServiceTests` (pure mapping parts tested with fixtures/TestMediaPlayer metadata).
3. **T4.4.3 Port `PlaybackControlService`** — pure next/previous navigation decisions over `QueueSession` +
   repeat mode + shuffle (can next/previous, wrap rules); port `PlaybackControlServiceTests` fully.
4. **T4.4.4 Port `RendererWatcher` + `CastService`** — libvlc renderer discoverer wrapper (event callbacks for
   renderer found/lost, list maintenance, start/stop/dispose) and `CastService.SetActiveRenderer(player, renderer)`;
   test discovery with a local discoverer if available on Linux libvlc; otherwise document availability and verify
   against mock callbacks (full network cast verification in P8-B4).
5. **T4.4.5 Audio device handling** — enumerate libvlc audio output devices (Linux Pulse/PipeWire), default device
   watch/refresh, selection; map to UI `VolumeControl`/`CompositeTrackPicker` expectations; test with available
   dummy/device.

### Rust deliverables
- `crates/screenbox-vlc/src/{services/player.rs, metadata.rs, renderer.rs, audio_device.rs}` and
  `crates/screenbox-core/src/playback_control.rs`.

### Verification gate
- Ported `PlaybackControlServiceTests`/metadata tests pass; `PlayerService` creates a player, publishes
  `PlayerContext` equivalent, notifies option updates without stopping playback (match upstream behavior); renderer
  watcher events tested with fake discoverer callbacks and real discoverer if present.

### Handoff & context updates
- `context/playback.md`: LibVLC args table, metadata source rules, renderer discoverer Linux status (available
  modules discovered), audio device API mapping.
- `context/batch-log.md`: P4-B4 entry.
- `handoff/CURRENT.md`: promote P4-B5.

---

## P4-B5 — Video/audio output bridge & display integration — **DONE** (2026-12-19)

- **Depends on:** P4-B3
- **Source map:** `Screenbox.VideoView/{VideoView.cs, SwapChainPanelExtensions.cs}`,
  `Screenbox/Controls/{PlayerElement.xaml(.cs)}`, `Screenbox/Pages/PlayerPage.xaml(.cs)`,
  `Screenbox.Core/Helpers/DisplayRequestTracker.cs`, `Screenbox.Core/Services/WindowService.cs`,
  `Screenbox.Core/Playback/VlcMediaPlayer.cs` (video callbacks/crop/snapshot),
  `Screenbox/Controls/PlayerElement.xaml.cs` (gestures).

### Tasks
1. **T4.5.1 Bench & select the output bridge (P0-B2 decision ADR-R2)**
   - Option A: libvlc `vmem` video callbacks (`libvlc_video_set_callbacks` + `set_format_callbacks`, RV32/RGBA or
     NV12 format) → write into reusable wgpu texture staging ring → UI samples texture. Benchmark copy cost, CPU,
     latency, RSS at 720p/1080p60/4K.
   - Option B: native libvlc vout into an X11 window id (`libvlc_media_player_set_xwindow`) on Xwayland or a
     Wayland embedded surface (if libvlc 4 supports it); UI composites/hosts the video window. Benchmark same.
   - Record choice, fallback path, and format details (pitch/stride, chroma) in `context/playback.md`.
2. **T4.5.2 Implement `screenbox-vlc::output` bridge**
   - vmem format negotiation callback (width/height/pitches, choose RGBA/RV32 to match wgpu `Bgra8UnormSrgb`/
     `Rgba8UnormSrgb`), frame buffer ring (e.g., 3 textures/slots; lock-free index handoff; drop/overwrite policy
     to avoid stalling decoder), callback-safe minimal work, cleanup on stop/resize/fullscreen/float/compact.
   - Aspect ratio/letterbox/fill fit modes (`Fit`/`Fill`/`CustomAspectRatio`/stretch?), normalized source rect
     from libvlc crop, rotation? (check source), HiDPI scale factor, multi-monitor DPI changes, window resize,
     surface lost/recreate handling, background rendering when PlayerPage hidden (mini/compact overlay windows).
   - `screenbox-ui::video::VideoTexture` or `VideoSurface` widget contract for both egui native texture integration
     and presentation layout; keep video widget independent from playback (scene/visualizer overlays).
3. **T4.5.3 Audio integration & display inhibitor**
   - libvlc audio output/device selection verified with fixtures; mute/volume sync with player events; default
     device watch; volume boost (`Values/MaxVolume` up to 200% upstream? verify) mapping.
   - `DisplayRequestTracker` equivalent: inhibit screen saver/idle via `org.freedesktop.ScreenSaver.Inhibit`/
     `org.gnome.SessionManager.Inhibit` on playback active; release on pause/stop/drop; test with mock D-Bus service.
4. **T4.5.4 Tests & measurements** — render bench example (with UI spike or minimal wgpu window): 1080p60 & 4K
   frame times, dropped frames (libvlc stats/log), RSS, CPU vs budget; verify seek/pause/resize/fullscreen visual
   sanity via screenshot; no leaks across 100 open/close cycles. Port any VideoView logic (SwapChainPanel scaling)
   equivalent tests.

### Rust deliverables
- `crates/screenbox-vlc/src/output/{mod,vmem,xwindow}.rs`,
  `crates/screenbox-ui/src/video.rs` (texture widget), `screenbox-app::platform::screen_saver`.

### Verification gate
- Playback of 1080p fixture renders in a window via chosen bridge; measured RSS/CPU/frame times within budgets in
  `context/performance.md`; fullscreen/resize/rotation/crop/aspect cases correct; screenshot evidence saved.
- Inhibitor acquire/release unit test with mock D-Bus; no per-frame allocation in bridge (instrument with counting
  allocator in test/bench).

### Handoff & context updates
- `context/playback.md`: chosen video bridge + format/ring details, audio device behavior, inhibitor interface.
- `context/performance.md`: output bridge benchmark numbers baseline.
- `context/batch-log.md`: P4-B5 entry.
- `handoff/CURRENT.md`: promote P4-B6.

---

## P4-B6 — PlayQueueCoordinator, QueueService & PlayQueueContext — **DONE** (2026-12-19)

- **Depends on:** P4-B2, P4-B4 (uses buffer manager + playback controls; can integrate with TestMediaPlayer first)
- **Source map:** `Screenbox.Core/Coordinators/{IPlayQueueCoordinator.cs, PlayQueueCoordinator.cs (1,072 lines)}`,
  `Screenbox.Core/Contexts/{PlayQueueContext.cs, PlayerContext.cs}`,
  `Screenbox.Core/Services/{IQueueService.cs, QueueService.cs (534 lines)}`,
  `Screenbox.Core/Models/{QueueSession.cs, QueueOrigin.cs, ShuffleBackup.cs, PlaybackNavigationResult.cs,
  PositionChangedResult.cs, QueueSession... messages}`, `Screenbox.Core/ViewModels/{QueueItemViewModel.cs}`,
  `Screenbox.Core/Messages/{PlayMediaMessage, SetQueueMessage, ClearQueueMessage, QueueRequestMessage,
  QueuePlaybackStateRequestMessage? (audit), UpdateMediaOptionsMessage, QueueSessionStartedMessage,
  QueueCurrentItemChangedMessage, QueuePlaybackStateChangedMessage, QueueCanNavigateChangedMessage,
  RepeatModeChangedMessage, TrackNavigationMessage, TogglePlayPauseMessage, ChangeTimeRequest..., ...}`,
  tests: `Screenbox.Core.Tests/Coordinators/PlayQueueCoordinatorTests.cs`, `Services/QueueServiceTests.cs`,
  `Models/QueueSessionTests.cs`.

### Tasks
1. **T4.6.1 Port `QueueService` pure logic first**
   - All queue builder helpers: `GetMediaBufferIndices(currentIndex, count, repeatMode)` (exact window!), create
     queue sessions from files/folders/albums/artists/playlists/library/search results, shuffle order generation
     and backup restore (`ShuffleBackup`), next/previous navigation helpers used by `PlaybackControlService`,
     expandable/m3u resolution hooks (`TryResolveCollectionQueueAsync` equivalent), neighbor-file enqueue logic
     (`EnqueueAllFilesInFolder` setting behavior). Port `QueueServiceTests` + `QueueSessionTests`.
2. **T4.6.2 Port `PlayQueueCoordinator` (1,072 lines) event/message handlers**
   - Read source thoroughly; reproduce every receive handler and async pipeline:
     - Messages: `Receive(PlayMediaMessage)`, `ProcessPlayMediaAsync`, `Receive(ClearQueueMessage)`,
       `Receive(SetQueueMessage)`, `Receive(UpdateMediaOptionsMessage)`, `Receive(QueueRequestMessage)`,
       `Receive(QueuePlaybackStateRequestMessage)` if exists, `Receive(PropertyChangedMessage<IMediaPlayer?>)` /
       `ProcessMediaPlayerReadyAsync`, `OnContextPropertyChanged` (shuffle/repeat mode handling),
       `HandleShuffleModeChanged`, `HandleRepeatModeChanged`.
     - Methods: `CanNext/CanPrevious`, `NextAsync/PreviousAsync` (with wrap/repeat end behavior), `Clear()`,
       `PlayAsync(item, allowExpand)`, `Enqueue(items, insertIndex)`, `Remove(item)`, `InsertNext(media)`,
       `ResetCurrentItem()`, `ExpandAndPlayAsync`, `CheckSubItemsAsync` (deferred upgrade with `ReplacedEntryId`),
       `RaiseCanNavigateChanged`, `SetCurrentItem(value, shouldPlay)`, `ProcessCurrentItemChangedAsync`,
       `ApplyQueueSnapshot`, `ClearQueue`, `ApplyNavigationResultAsync`, `GetCurrentPlaybackState`,
       `BroadcastPlaybackState`, `OnMediaFailed`, `OnPlaybackStateChanged`, `OnEndReached` (advance to next or
       repeat; use off-callback spawn per ADR-0003), `OnCollectionChanged` (update shuffle backup, buffer, duration),
       `BroadcastSessionStarted` (origin dedupe entry ID + container vs single media recording semantics).
   - State in `PlayQueueContext`: `Items` (observable queue slots `QueueItemViewModel`), `CurrentItem`,
     `CurrentIndex`, `ActiveSessionId`, `ActiveOrigin`, `ShuffleMode`, `RepeatMode`; written exclusively by
     coordinator; observed by VMs/coordinators. Maintain per-slot `QueueItemViewModel` identity and `QueueOrigin`
     semantics (ADR-0004); no cloning of canonical `MediaViewModel`.
   - Buffer prefetch via `PlayQueueBufferManager.UpdateBuffer` on queue/current changes; thumbnails prefetch for
     adjacent items (upstream behavior — inspect source/hook names; port at right abstraction level).
   - Media transport controls hooks (Windows SystemMediaTransportControls in source) → route through a trait so
     P8-B1 MPRIS2 plugs in; port coordinator's transport-controls logic (button pressed next/prev/play/pause etc.,
     repeat mode updates) with a fake transport service test.
3. **T4.6.3 Coordinate with playback events** — `EndReached` → next/repeat; failure/error notification behavior
   (messages to UI); playback state messages; `QueueSessionStartedMessage(Origin, Media, ReplacedEntryId)`;
   `ChangeTimeRequestMessage`/`ChangeVolumeRequestMessage`/`PlaybackRate` request handling thresholds/debounce if
   in coordinator (audit source; some live in PlayerPageViewModel P7).
4. **T4.6.4 Tests & headless E2E** — port `PlayQueueCoordinatorTests` + `QueueServiceTests` + `QueueSessionTests`
   using Rust `TestMediaPlayer`/fakes; add property tests for shuffle (permutation + restore), repeat cycle,
   duplicate media in queue (per-slot identity), expandable placeholder upgrade. Headless scenario runner drives
   real fixtures through `PlayQueueCoordinator` + `VlcMediaPlayer` (no UI): play folder, next/prev, shuffle on/off,
   repeat one/all, remove current, insert next, end of queue → state assertions + leak check.

### Rust deliverables
- `crates/screenbox-core/src/queue/{service,coordinator,context,session}.rs`,
  `crates/screenbox-core/src/view_models/queue_item.rs`, transport trait fake.

### Verification gate
- Ported coordinator/queue/session tests all pass; headless real-libvlc queue scenario passes (fixtures looped
  end-to-end, deadlock-free); debug guard confirms no libvlc calls on callback thread; state transitions match
  source tests; memory stable across 1000 queue operations.

### Handoff & context updates
- `context/playback.md`: complete queue/coordinator behavior summary, buffer indices rule, session/origin
  semantics, transport-controls trait shape, deadlock-safe advance path.
- `context/batch-log.md`: P4-B6 entry.
- `handoff/phase-04.md`: phase complete; `handoff/CURRENT.md`: promote P5-B1.
### End Note
- stop after each batch, when a batch compelets stop.
