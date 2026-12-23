> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Context — Architecture

> Facts about the upstream architecture are verified from `/home/zain/Projects/screenbox` (commit `e267e222`).
> Target architecture decisions are **provisional until P0-B2 finishes**; each decision gets finalized there with spike
> evidence.

## 1. Upstream architecture (verified)

- Reference docs: `docs/PROJECT_STRUCTURE.md`, `docs/adr/0001-sqlite-persistence-and-cache-boundaries.md` … `0005-*.md`,
  `AGENTS.md`, `docs/RECENT_MEDIA_TRACKING.md`.
- **Layers:** Views (XAML code-behind minimal) → ViewModels (`Screenbox.Core/ViewModels`, CommunityToolkit.Mvvm
  `ObservableRecipient`/`RelayCommand`) → Contexts (`Screenbox.Core/Contexts`: observable state holders, e.g.
  `PlayerContext`, `PlayQueueContext`, `LibraryContext`, `PlaylistsContext`, `RecentContext`, `CastContext`,
  `WindowContext`, 4 SettingsContexts) + Coordinators (`Screenbox.Core/Coordinators`: stateful, own watchers/timers/
  subscriptions, dispose) + Services (`Screenbox.Core/Services`: stateless operations).
- **Messaging:** `CommunityToolkit.Mvvm.Messaging` (`WeakReferenceMessenger` semantics) with 33 message files under
  `Screenbox.Core/Messages/`; `SuspendingMessage` carries tasks the app awaits on suspend; request/response messages for
  dialogs (`LoginDialogRequestMessage`, `QuestionDialogRequestMessage`), plus value-changed broadcasts.
- **DI:** `Screenbox.Core/Common/ServiceHelpers.cs` registers Core services/contexts/coordinators/VMs/factories;
  `Screenbox/App.xaml.cs` adds app services, navigation map (22 ViewModel→Page pairs, lines 169–191), startup
  (`OnLaunched` navigates to `MainPage`, lines 231/274).
- **Playback isolation:** `Screenbox.Core/Playback/` defines `IMediaPlayer`, `IPlaybackItem`, track lists,
  `PlayQueueBufferManager` (178 lines); LibVLC-specific classes (`VlcMediaPlayer` 595, `VlcPlaybackItem`,
  `Vlc{Audio,Video,Subtitle}TrackList`, `VlcChapterList`, `VlcDialogHandler`) implement them; `PlayerService` (219)
  owns the LibVLC instance; `VlcMetadataService` implements playback metadata; `CastService`/`RendererWatcher` wrap
  renderer discovery. **No VLC types above this boundary (ADR-0002).**
- **Threading rule (ADR-0003):** LibVLC native callbacks must never synchronously call LibVLC Stop/Play; replay on
  `EndReached` is offloaded (`Task.Run`); `DispatcherQueue` used only for synchronous UI state marshalling.
- **Media identity (ADR-0004):** canonical `MediaViewModel` (261 lines) created/deduped by factories, never cloned;
  queue/playlist/recent wrappers hold per-container state (e.g., `IsMediaActive`/playback badges) and reference the
  canonical media by identity. `AlbumViewModel`/`ArtistViewModel`/`PlaylistViewModel`/`MediaCollectionViewModel`
  implement container interfaces. `QueueOrigin` supplies a normalized dedupe entry ID (case-insensitive paths, ordinal
  URIs) used by recent tracking.
- **Coordinators (stateful):** `PlayQueueCoordinator` (1,072 lines; queue mutations, playback events, shuffle/repeat,
  buffer updates, transport controls), `LibraryCoordinator` (332; folder watchers, rescan scheduling),
  `RecentMediaCoordinator` (699; 100-item recent history, origin hydration/relinking, ShowRecent gating, playlist
  change updates), plus 3 smaller ones (audit exact names before P1/P4/P5).
- **Persistence boundaries (ADR-0001):** SQLite `screenbox.db` with 4 replaceable cache tables (`library_folders`,
  `media_records`, `playback_progress`, `recent_entries`) and 2 durable tables (`playlists`, `playlist_items` with
  `ON DELETE CASCADE`); `PRAGMA user_version` = durable schema version 1; cache table drift (column mismatch) →
  drop/recreate cache table only; corrupt DB (SQLite errors 11/26) → attempt playlist salvage, quarantine to
  `screenbox.db.corrupt`, recreate, restore salvaged playlists or import legacy `Playlists/*.json`; transient/IO/lock
  errors must not wipe DB. Full details in `persistence.md`.
- **Metadata/services:** `StorageMetadataService` (source tags), `VlcMetadataService` (playback/live metadata) split per
  ADR-0005; `MediaThumbnailService`, `PlaylistThumbnailService` (519 lines; 400×400 collage, max 4 artworks, scan ≤ 32,
  JPEG q0.85), `SubtitleService` (191), `SearchService` (131), `FilesService` (365), `LibraryService` (755),
  `PlaylistService`, `PlaybackControlService` (navigation decisions), `PlaybackProgressTracker`, `WindowService`,
  `NavigationService`.
- **App services / platform (Windows):** `SystemMediaTransportControls` (SMTC), toast/notifications, display request
  tracker (screen saver), file activation/pickers/MRU tokens, Lively Wallpaper (external dynamic wallpaper),
  `SwapChainPanel` video interop (`Screenbox.VideoView`), Sentry telemetry.
- **Tests:** TUnit 40 classes / 273 `[Test]`; unpackaged because Core avoids WinRT (except abstractions); fakes exist
  for player/service/metadata/settings storage. See `testing-and-input.md`.

## 2. Target Rust architecture (provisional — finalize in P0-B2)

Workspace `/home/zain/Projects/screenbox-rs`, Rust edition 2024, rustc 1.100.1.

### Crates and dependency rule

```
screenbox-app ──► screenbox-ui ──► screenbox-i18n
      │                │
      ├──► screenbox-core ◄── screenbox-media
      │         ▲                 │
      │         └────── screenbox-db
      └──► screenbox-vlc (implements core playback traits; only crate linking/loading libvlc)
```

Verified by `scripts/check-deps.sh` (P0-B3), which reads `cargo metadata` and fails on any violation:

- **`screenbox-ui` does not depend on `screenbox-core`.** The UI is a pure design/widget/input layer; `screenbox-app`
  wires domain data into it. (This changed during P0-B3: the original plan had `ui → core`, which would have let
  widgets import domain types and grow into a second business layer.)
- Only `screenbox-app` may depend on `screenbox-ui` and `screenbox-vlc`.
- Only `screenbox-vlc` may use `unsafe` or `libloading`.

Crate responsibilities (implemented as skeletons in P0-B3):

- `screenbox-core`: domain models/enums/DTOs, messages, state/Contexts, traits (playback, media source, services,
  coordinator interfaces), view-model state, helpers, queue logic, testing fakes. **No UI, libvlc, SQLite, OS
  shell.** `unsafe_code = "forbid"`.
- `screenbox-media`: Linux files/path storage, media sources expansion helpers, metadata probing, thumbnails, playlist
  collages, subtitle discovery, search, library scanner, network discovery, playlist/progress service helpers.
- `screenbox-db`: rusqlite/SQLite schema, recovery, cache/library queries, playlists, recent, progress; implements core
  persistence traits.
- `screenbox-vlc`: libvlc dynamic loader + minimal `unsafe` FFI, RAII handles, `VlcMediaPlayer`/items/tracks/chapters/
  dialogs, PlayerService, metadata service, renderer discoverer, output bridge (vmem/xwindow), audio device, cast.
- `screenbox-ui`: Fluent design tokens/theme/fonts/icons, component library, input/accelerators/gestures, shell/
  navigation page stack, video surface widget. No business logic.
- `screenbox-i18n`: generated locale tables from `.resw` + lookup/format helpers.
- `screenbox-app`: binary entry, composition root, page components + UI-bound ViewModels, platform integrations
  (MPRIS2, desktop activation, screen saver, notifications, wallpaper/visualizer host).
- Enforcement lives in `scripts/check-deps.sh`; the rules and their rationale are listed above. The checker also fails
  when a new workspace crate is added without a rule entry.

### ADR-R decisions (status: **ACCEPTED** 2026-12-16 unless marked otherwise)

| ADR | Topic | Decision | Alternatives rejected | Gate for later verification |
|---|---|---|---|---|
| R1 | UI stack | **`egui` 0.38 + `wgpu` + `winit`** with a custom Fluent layer in `screenbox-ui`; AccessKit for a11y; `ui.image` + `ScrollArea::show_rows` virtualization primitives | **Slint 1.19** (rejected: 144 MB RSS, 21.7 MB binary, erratic pacing 27–62 fps under input, extra `FocusScope` wiring for keys); iced / GTK4+Relm4 (untried; no pixel-level Fluent control, heavier deps) | P6-B2 widget gallery: ≤16.7 ms p95, Fluent visual diff vs upstream screenshots; P9-B3 idle RSS re-baselined with numbers |
| R2 | libvlc loading | **`libloading` dynamic load + dual-ABI adapter.** Probe `libvlc_media_player_event_manager` at load: present ⇒ VLC 3 backend, absent ⇒ VLC 4 backend. Two separate FFI modules because *the same symbol names have different arities across versions* | link-time pkg-config (no system dev package); single-ABI 3.x-only (breaks on Cone 4.x); single-ABI 4.x-only (breaks on every distro shipping 3.0.x) | P4-B1 symbol audit table + both runtimes in CI (3.0.24 from `~/.local/share/screenbox-rs/dev/vlc3`, 4.0.0-dev from Cone) |
| R2b | Video output bridge | Benchmark both, decide at P4-B5 with numbers: (a) `libvlc_video_set_callbacks` vmem → reusable wgpu texture ring → shader; (b) native libvlc vout into an X11 `set_xwindow`/Wayland underlay | xwindow-only; Wayland embedded vout (unstable API) | P4-B5 bench 720p30/1080p60/4K30: copy cost, CPU%, frame latency, drops, RSS |
| R3 | Audio & sleep inhibition | libvlc `audio_output` device API (Pulse/PipeWire); inhibitor via D-Bus `org.freedesktop.ScreenSaver.Inhibit` (+ GNOME fallback) through `zbus` | portaudio/cpal playback (breaks libvlc A/V sync), manual idle timer | P4-B5 mock D-Bus test; real device smoke |
| R4 | Core runtime mapping | Typed `Message` enum + channels; single-writer Contexts; sync-only Dispatcher channel to the winit loop; bounded tokio runtime (≤4 workers) + blocking pool; deterministic `TestClock`/`TestDispatcher` | async broadcast everywhere, global service locator | P1-B2/P1-B3 tests + `ServiceHelpersTests` equivalent |
| R5 | Persistence/settings | `rusqlite` with **bundled** SQLite, WAL; DB `$XDG_DATA_HOME/screenbox/screenbox.db`; settings atomic JSON at `$XDG_CONFIG_HOME/screenbox/settings.json`; cache `$XDG_CACHE_HOME/screenbox/` | JSON library DB, sled, system sqlite (version skew) | P3-B1 schema/PRAGMA/recovery tests; P3-B3 key/default tests |
| R6 | Metadata/thumbnails | `lofty` tags + `symphonia` properties; `image` for collage JPEG; libvlc snapshot only as video-thumbnail fallback; all pure-Rust work on the blocking pool | shelling `ffprobe` per file (process spawn per item), TagLib C bindings | P2-B3/P2-B4 fixture matrix + 1k-file probe benchmark |
| R7 | Platform substitutes | SMTC→MPRIS2 (`zbus`); WinRT tokens/MRU→XDG path persistence (keep the token column for schema compat); Explorer→`org.freedesktop.FileManager1`/`xdg-open`; notifications→`org.freedesktop.Notifications`; Lively→in-app wgpu visualizer + optional wallpaper mode; Xbox/gamepad dropped as a documented platform difference | webview Music Tunnel (`wry`/WebKitGTK) if the wgpu port proves impractical (measure RSS); external wallpaper tool | P4-B5, P8-B1/B2/B3/B4, P7-B13 |

#### ADR-R1 detail (measured, see `context/performance.md`)

Both spikes implemented the same screen: Fluent-ish dark surface, a 180 px preview fed from a CPU pixel buffer at 60 fps,
a virtualized 10,000-row list, a text field, and a button, with frame-time instrumentation and markers for injected input.
egui delivered `Ctrl+H`, `Ctrl+F`, typed text, click and scroll from `scripts/input_inject.py` with no extra glue; Slint
required a `FocusScope` + callback to see the same keys, and its `for` loop had to be swapped for a real `ListView` before
it was fair (an un-virtualized `ScrollView` instantiated all 10k rows: 235 MB RSS, ~30 fps).

Chosen because: pixel-level control needed for exact Fluent chrome (title bar, Mica-like acrylic, reveal borders,
Segoe-style typography metrics), direct wgpu texture binding for libvlc frames (same device as the UI renderer), AccessKit
is built in, one runtime instead of a second declarative engine, and 18.7 MB binary / ~60 fps at 10k rows.

Consequences: we own the widget library, focus/keyboard navigation, IME, and text shaping quality (`egui` + `cosmic-text`
is adequate but not WinUI-identical). Mitigation: P6-B2 builds a gallery page and diffs against upstream screenshots; P6-B3
owns the input/accelerator layer.

#### ADR-R2 detail — the VLC 3 vs VLC 4 ABI split (verified 2026-12-16)

This is the single biggest architectural risk found in P0-B2. Upstream depends on **LibVLCSharp 3.0.24**, i.e. the VLC 3.x
C API. The only runtime installed on this machine is **VLC 4.0.0-dev** (Cone Player), and 4.x is *source-* but not
*binary-* compatible. Verified against locally fetched headers (`/tmp/vlc3-headers`, `/tmp/vlc4-headers`) and by running
both spikes:

| Area | VLC 3.0.24 | VLC 4.0.0-dev | Porting impact |
|---|---|---|---|
| Player construction | `libvlc_media_player_new(inst)` | `libvlc_media_player_new(inst, const struct libvlc_media_player_cbs*, void *opaque)` | different arity → separate `Symbol` types |
| Media creation | `libvlc_media_new_path(inst, path)` | `libvlc_media_new_path(path)` | **same name, different arity** |
| Events | `event_manager` + `event_attach/detach` + `libvlc_event_t` | removed; versioned callback struct (`cbs.version`, callbacks "available since version 0") | 3.x pulls, 4.x pushes |
| Stop | `libvlc_media_player_stop()` (sync) | `libvlc_media_player_stop_async()` only | shutdown sequencing differs |
| Seek | `set_time(mp, t)` / `set_position(mp, p)` | `set_time(mp, t, bool b_fast)` / `set_position(mp, p, bool)` | arity change |
| Volume | `libvlc_audio_set_volume(mp, v)` (exported; `media_player_set_volume` is the 3.x name we probed but it is not exported) | `libvlc_audio_set_volume` present | use the audio_* names |
| Tracks | `get_track_count/description`, `set_track`, `track_description_list_release` | `get_tracklist`, `select_track`, `get_track_from_id`, `libvlc_media_track_t` (libvlc_media_track.h) | rewrite track enumeration |
| Parsing | `media_parse_async`, `media_get_parsed_status` | `libvlc_parser_t` / `libvlc_parser_task` (libvlc_parser.h) | thumbnail/metadata path differs |
| Dialogs | `media_player_set_dialog_callbacks` | `libvlc_dialog_set_callbacks` | same idea, new spelling |
| Delay | `set_subtitle_delay`, `set_audio_delay` | `libvlc_video_set_spu_delay`, `libvlc_audio_set_delay` | renamed |
| Export count | 312 `libvlc_*` | 305 `libvlc_*` | not a superset |

Empirical behaviour of the two runtimes on the same 6 s H.264/AAC fixture with dummy vout/aout:
- **VLC 3.0.24**: `Opening` t=0, `Playing` t=5 ms, `LengthChanged` 6000 ms, `TimeChanged`/`PositionChanged` every ~400 ms,
  `AudioVolume` t=9 s, clean shutdown; 30 attachable events; RSS 58 MB, 10 threads.
- **VLC 4.0.0-dev**: callbacks fire (`state_changed`, `length_changed` = 6 000 000 µs — note **microseconds**, not ms),
  `buffering_complete` repeats, and polling `get_time()` returns implausible values (224 s at t=1 s) while `get_state()`
  reports `2` (Buffering). So **4.x must be driven by callbacks, not polled**, and the time unit/state mapping differs.

Decision: `screenbox-vlc` has `abi::v3` and `abi::v4` modules, each declaring its own typed symbol table, plus one
`Backend` enum selected at load by probing for `libvlc_media_player_event_manager`; `VlcMediaPlayer` normalises both into
the engine-neutral `PlaybackState`/`Timeline` types from `screenbox-core`. Unit tests use a fake backend, so CI passes with
no VLC at all. The dev runtimes are pinned locally:

- VLC 3.0.24 (primary): `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib` (`libvlc.so.5.6.1` + `vlc/plugins`, incl.
  the `vlc-plugin-ffmpeg`/`-alsa` plugin packages). Not ephemeral any more — moved out of `/tmp`.
- VLC 4.0.0-dev (secondary): `~/.local/share/cone-player/usr/lib` (`libvlc.so.12`).

**Loader trick (verified):** `libvlc.so.5` fails with `libvlccore.so.9: cannot open shared object file` unless
`LD_LIBRARY_PATH` is set — but preloading `libvlccore.so.9` by absolute path with `RTLD_GLOBAL` first makes both libvlc
*and* its plugins resolve correctly with no environment variable. `dlopen`ing `libvlccore` then `libvlc` is therefore the
shipping strategy (tested by running the 3.x spike with `env -u LD_LIBRARY_PATH`). Plugin path still needs
`VLC_PLUGIN_PATH` (or a `vlc/plugins` sibling of the lib dir, which libvlc finds by itself) — P4-B1 must set it explicitly
because plugins are loaded lazily and a wrong path fails at *play* time, not at load time.

### Threading & lifecycle model (target)

- **UI thread:** winit `EventLoop` owns UI state + rendering. `Dispatcher` channel accepts synchronous closures only
  (ADR-0003 equivalent). No I/O/DB/libvlc blocking calls on UI thread.
- **IO runtime:** bounded tokio multi-thread runtime, ≤ min(4, cores); blocking file/DB/probe work on `spawn_blocking`
  with cancellation tokens; coordinator tasks joined on shutdown.
- **libvlc native threads:** callbacks only enqueue typed events/`catch_unwind`-guarded; never call libvlc
  synchronously from a callback; replay/next-after-EndReached is spawned off-thread; UI updates marshalled via
  dispatcher.
- **Lifecycle:** composition root init order mirrors upstream: DB init/recovery → settings load → media/player
  services → contexts → coordinators start → initial navigation + background loads. Shutdown (window close/SIGTERM):
  stop coordinators, flush playback progress & pending playlist/recent writes, DB WAL checkpoint, release libvlc
  handles, release inhibitor/MPRIS name.

### Service registry (71 registrations, verified against `ServiceHelpers.cs` in P1-B3)

`PopulateCoreServices` registers **71 entries**: **33 ViewModels** (30 transient + `CommonViewModel`,
`PlaybackSessionViewModel`, `VolumeViewModel` singleton), **5 factories**, **11 contexts** (7 application + 4
settings, all singleton), **5 coordinators** (all singleton: `ILibraryCoordinator`→`LibraryCoordinator`,
`IPlayQueueCoordinator`→`PlayQueueCoordinator`, `IPlayQueueBufferManager`→`PlayQueueBufferManager`,
`IPlaybackProgressTracker`→`PlaybackProgressTracker`, `IRecentMediaCoordinator`→`RecentMediaCoordinator`) and **17
services** (all singleton). There is no `Microsoft.Extensions.DependencyInjection` container, no reflection and no
`Ioc.Default` global locator: the port has an explicit typed `AppServices` container (constructor injection) plus
`CORE_REGISTRATIONS`, a data-only migration checklist of the 71 upstream slots. See the P1-B3 section below.

### Startup / activation flow (upstream → target)

- Upstream `App.xaml.cs` builds `IHost`, registers services, maps 22 ViewModel↔Page routes (lines 169–191), initial
  window navigates `MainPage`, handles activation (file/URI/multi-instance) via manifest associations.
- Target: `screenbox-app::main` parses args → single-instance check (D-Bus activation in P8-B2, respects
  `Advanced/MultipleInstances`) → init tracing/E2E markers → composition root → window/shell → route from activation
  or Home → `SBX_E2E ready` marker when test env.

### Page stack / route table (verified from `App.xaml.cs:169–191`)

1 Home, 2 Playlists, 3 PlaylistDetails, 4 Videos, 5 AllVideos, 6 Music, 7 Songs, 8 Artists, 9 Albums, 10 Network,
11 PlayQueue, 12 Settings, 13 AlbumDetails, 14 ArtistDetails, 15 SearchResult, 16 ArtistSearchResult,
17 AlbumSearchResult, 18 SongSearchResult, 19 VideoSearchResult, 20 PlaylistSearchResult, 21 FolderView,
22 FolderListView. (Plus `PlayerPage` as player overlay/window mode, and `MainPage` shell.)

### Domain layer map — `screenbox-core` (finalized in P1-B1)

`crates/screenbox-core/src/` now holds the shared vocabulary. The port keeps upstream's type names and member
semantics; three things are deliberately different.

| Module | Upstream source | Contents |
|---|---|---|
| `time/` | .NET BCL | `TimeSpan` (signed 100 ns ticks + `"c"` format), `DateTimeOffset` (UTC ticks + offset, ISO-8601 `System.Text.Json` shape) |
| `enums/` | `Enums/*.cs` (16 enums in 15 files) | `csharp_enum!` macro → `#[repr(i32)]`, explicit discriminants, `ALL`/`COUNT`, `as_i32`/`from_i32`, `as_str`/`from_str_exact`, `Display`, `FromStr`, serde |
| `models/media.rs` | `Models/{MediaInfo,MusicInfo,VideoInfo,IMediaProperties,MediaMetadata,ChapterInfo,LanguageInfo}.cs` | `MediaProperties` trait, `MediaInfo` owning both tag sets, `MediaMetadata`, `ChapterInfo`, `LanguageInfo` |
| `models/library.rs` | `Models/{MusicLibrary,VideosLibrary}.cs` | immutable snapshots generic over entity handles, lazy case-insensitive location index (`OnceLock`), `Located` trait |
| `models/queue.rs` | `Models/{QueueOrigin,QueueSession,ShuffleBackup,PlaybackNavigationResult}.cs`, `ViewModels/QueueItemViewModel.cs` | `QueueOrigin` (+ `normalize_location`), `QueueSession<S>`, `QueueSlot`, `MediaSlot`, `ShuffleBackup`, `PlaybackNavigationResult`, `SessionId`, `NeighboringFilesQuery` |
| `models/dto.rs` | `Models/{RawMediaRecordDto,PlaylistRecordDto,RecentEntryDto,MusicCacheRecordDto,VideoCacheRecordDto,RawCacheLoadResultDto,MediaPlaybackProgress,SqlParameterDto}.cs` | persistence DTOs with PascalCase serde derives; `MediaRecordSource`; `SqlValue` enum replacing `object Value` |
| `models/search.rs` | `Models/{SearchResult,SearchSuggestion}.cs` | `SearchResult<S,A,B,P>`, `SearchSuggestion` + `SearchSuggestionData` enum replacing `object? Data` |
| `models/misc.rs` | `Models/{PositionChangedResult,Renderer,PlaylistThumbnailItem}.cs` | `PositionChangedResult`, `Renderer` (plain description), `PlaylistThumbnailItem<S>` |

**View-model-free inversion.** P1-B1 lands before P5-B3's `MediaViewModel`/`AlbumViewModel`/`PlaylistViewModel`/
`QueueItemViewModel`, so models upstream that reach into those types do not name them:

- string-only dependencies become parameters: `QueueOrigin::{single_media, playlist, album, artist, media_collection, library_queue}`
  take the same strings upstream reads from the view model;
- entity-holding models are generic: `MusicLibrary<S,A,R>`, `VideosLibrary<V>`, `QueueSession<S>`, `QueueSlot` trait,
  `MediaSlot<M>`, `PlaybackNavigationResult<S>`, `ShuffleBackup<S>`, `SearchResult<S,A,B,P>`;
- trait-inverted conversions: `RawMediaRecordDto::from_media(&impl MediaRecordSource)`.

**Platform-free**: `NeighboringFilesQuery` is an empty trait, `Renderer` holds strings instead of a `RendererItem`,
`PlaylistThumbnailItem::dedupe_key` only needs `Located`.

**Slot identity is `Arc` pointer identity** (`Arc::ptr_eq`), the port's substitute for C# reference equality in
`QueueSession.items`, `current_item`, `ShuffleBackup::index_of`. A session copy shares its slot handles. One
observable difference: `QueueSession::set_origin` can only stamp slots it owns uniquely (`Arc::get_mut`); every
upstream call site builds a fresh session first, so the difference is unreachable in the ported flow.

**Provider generation pitfalls fixed in `time/`**: the civil-date conversion must add the 306-day offset from the
proleptic epoch (not 719 468, the Unix-epoch constant); the offset parser must validate the hour and minute digits
separately (`+05:30`, hours ≤ 14 with minutes == 0 at 14).

**Time conventions (confirmed against `DatabaseService*.cs`):**

| Field | SQLite column | Rust type | Encoding |
|---|---|---|---|
| `MediaInfo.date_modified` | (none; WinRT only) | `DateTimeOffset` | ISO-8601 in JSON |
| `RawMediaRecordDto.date_added`, `MusicCacheRecordDto.date_added`, `VideoCacheRecordDto.date_added` | `date_added INTEGER` | `DateTimeOffset` | `DateAdded.UtcDateTime.Ticks` = `DateTimeOffset::utc_ticks` |
| `RecentEntryDto.last_played` | `recent_entries.last_played` | `DateTimeOffset` | `LastPlayed.UtcTicks` |
| `PlaylistRecordDto.last_updated` | `playlists.last_updated` | `DateTimeOffset` | `LastUpdated.UtcTicks` |
| `RawMediaRecordDto.duration`, cache `duration` | `duration_ticks INTEGER` | `TimeSpan` | `TimeSpan.Ticks` |
| `MediaPlaybackProgress.position` | `playback_progress.position_ticks` | `TimeSpan` | `Position.Ticks` |

- Ticks are 100 ns, so a 6 s clip is `60_000_000` ticks. VLC 4 reports microseconds (must be multiplied by 10 to get
  ticks); VLC 3 reports milliseconds.
- Reading a timestamp back uses `DateTimeOffset(ticks, TimeSpan.Zero)` — stored timestamps have no offset; a value read
  from a legacy JSON file keeps its offset in the offset field, and equality is by UTC instant (as .NET does).
- ISO-8601 is `System.Text.Json`'s shape: offset always present (`+00:00` for UTC), trailing fractional zeroes
  trimmed (whole seconds have no `.`), up to 7 fractional digits.
- `TimeSpan` JSON is the `"c"` constant format (`"00:04:00"`, `"00:00:01.5000000"`), with lenient read of bare
  integer ticks.

**JSON contract** is `System.Text.Json`'s default over the fixed field order the derives produce: PascalCase property
names, every property written (including defaults and `null`s), enums as member names (serde for every enum writes
the name and reads a name or integer — only `MediaPlaybackType` has an upstream `JsonStringEnumConverter`), spans and
instants as strings above. `serde_json` writes `'` and `+` literally where `System.Text.Json`'s default encoder would
escape them; the parsed value is the same. Golden fixtures live in `crates/screenbox-core/tests/fixtures/json/`
(tracked, unlike the git-ignored root `tests/fixtures/`) and are checked by `tests/json_parity.rs`.

### State, collections, messaging, dispatcher & timers — `screenbox-core` after P1-B2

Everything in this section is thread-confined to the UI thread (no `Send`, no `Sync`, no async runtime) except
where explicitly noted. `crates/screenbox-core/src/` modules:

| Module | Upstream source | Contents |
|---|---|---|
| `state/property.rs` | `ObservableRecipient` / `[ObservableProperty]` | `Property<T>` (value + local listeners; `set` returns `false` for an equal write and does not notify), `ContextId` (monotonic u64), `SubscriptionId`, `ContextNotifier` (id + optional `Rc<MessageBus>`), `same_arc` / `same_handle` (identity comparison) |
| `state/contexts.rs` | `Screenbox.Core/Contexts/**` (11 contexts + `SettingsContextBase.cs`) | 11 contexts (7 app + 4 settings), `SettingsStorage` / `SettingsStorageExt` (`Arc<T>` forwarding impl) / `SettingsCache` / `SettingsContextCore`, `SettingKind`, `settings_context!` |
| `state/timer.rs` | `DispatcherQueueTimer` + `Debounce` | `Clock` trait, `SystemClock`, `TimerQueue` (owns all timers), `Timer` handle (`start`, `stop`, `pause`, `resume`, `set_callback`, repeating), debounce |
| `collections.rs` | `BulkObservableCollection.cs`, `CollectionExtensions.cs` | `ObservableCollection<T>`, `BulkObservableCollection<T>`, `CollectionChange<T>`, `DeferredScope`, `sync_items` / `sync_items_by` / `clear_items`, `ObservableList<T>` |
| `messaging/mod.rs` | `IMessenger` + `MessageBus` | `MessageBus`, `Subscription` (RAII guard), `MessageSender` (weak), `ReplySlot<T>` (`Arc`+`Mutex`+`Condvar`, the only `Send` type here), `PropertyChangedMessage<T>` |
| `messages/*.rs` | `Screenbox.Core/Messages/*.cs` (33 files) | 34 message types + `SettingChangedMessage<C,T>`; grouped as `value`, `request`, `dialog`, `notification`, `plain`, `suspending` |
| `dispatch.rs` | `DispatcherQueueExtensions` | `Dispatcher` trait (`try_enqueue`, `has_thread_access`; object-safe so it sits in `Arc<dyn Dispatcher>`), `DispatcherExt::try_execute_or_enqueue` blanket impl, `QueueDispatcher`, `ThreadDispatcher` + `DispatcherGuard`, `InlineDispatcher`, `ClosedDispatcher` |
| `testing/` | `MemorySettingsStorage`, `DispatcherQueueTestHelper` | `TestClock` (+ `queue()`, `advance_and_poll`), `TestDispatcher` (`run_pending`, `run_next`, `clear`, `detached`), `MemorySettingsStorage`, `MemoryDatabase` (full `DatabaseService` fake for lifecycle/coordinator tests) |
| `helpers/cancellation.rs` | `CancellationToken` | cooperative cancellation flag used by timers and background work |
| `helpers/string_key.rs` | `IStringKey` | `StringKey` trait (`fn key(&self) -> &str`) for grouped list headers (P2-B5/P5-B3) |

**Contexts (11) and property lists.**

Do not read this as a data dump: every context below is a plain struct with typed getters (`x(&self) -> T` / `&T`),
mutating setters (`set_x(&mut self, …) -> bool`, `false` = equal write, no notification), and listeners
(`on_x_changed(&mut self, impl FnMut(&Old, &New)) -> SubscriptionId`, `off_x_changed`). The `&mut self` is the
single-writer rule made visible. A context created with `None` for the bus still notifies local listeners.

| Context | Bus broadcast (`PropertyChangedMessage<T>`) | Properties (default) |
|---|---|---|
| `PlayerContext<P>` | `Option<Arc<P>>` (identity compared — `same_arc`) | `media_player: None` |
| `PlayQueueContext<S>` | local only | `items: BulkObservableCollection<S>` (empty; mutated in place via `items_mut()`), `current_item: None`, `current_index: -1`, `active_session_id: SessionId::EMPTY`, `active_origin: None`, `is_playing: false`, `shuffle_mode: false`, `repeat_mode: MediaPlaybackAutoRepeatMode::None` |
| `LibraryContext<S,A,R,V>` | `MusicLibrary<S,A,R>`, `VideosLibrary<V>` | `music_storage_library: None`, `videos_storage_library: None`, `is_loading_music: false`, `is_loading_videos: false`, `music: MusicLibrary::empty()`, `videos: VideosLibrary::empty()` (needs `S/A/R: Default`) |
| `PlaylistsContext<P>` | local only | `playlists: ObservableCollection<P>` (empty; mutated in place via `playlists_mut()`) |
| `RecentContext<I>` | `Vec<Arc<I>>` | `recent: []`; `MAX_RECENT_ITEMS = 100` (the coordinator enforces the cap, not the context) |
| `CastContext<W>` | local only | `renderer_watcher: None`, `active_renderer: None` |
| `WindowContext` | `WindowViewMode` | `view_mode: WindowViewMode::Default` |
| `GeneralSettingsContext` | each setting | 5 settings |
| `LibrarySettingsContext` | each setting | 4 settings |
| `PlaybackSettingsContext` | each setting | 6 settings |
| `PlayerSettingsContext` | each setting | 21 settings (8 of them desktop gesture defaults) |

Settings property → key → default is the table in `context/persistence.md` §2; the typed accessors and defaults are
generated by one `settings_context!` table per context in `state/contexts.rs`, so the source of truth for the port
is that file and the persistence table is its contract.

**Settings storage contract.** `SettingsStorage` is object-safe: `get_stored(&str) -> Option<Box<dyn Any + Send +
Sync>>` / `set_stored(&str, Box<dyn Any + Send + Sync>)`. `SettingsStorageExt` adds typed `get_value<T>(key,
default)` / `set_value<T>(key, value)`; a missing key **or** a value stored under a different type returns the
default (`value is T` upstream). Implemented for `bool`, `i32`, `f64`, `String`; enums are stored as `i32` via
`PersistedEnum`. `SettingsCache` caches by `&'static str` with the enum cached as the enum (not its integer).
Write order (pinned by tests): cache hit + equal → `false`, no storage write, no notification; otherwise cache,
storage write, local listener (`old`, `new` as `SettingValue`), `PropertyChangedMessage<T>`, then
`SettingChangedMessage<Self, T>`. A first write reads the previous value from storage (`T::default()` when absent)
and always writes and notifies, even if equal to that default. An invalid stored enum integer reads as the
default and is left in storage by an equal write.

**Timers.** `TimerQueue::with_now(Box<dyn Fn() -> u128>)` owns every `Timer`; `TimerQueue::poll` / `poll_until(now)`
fires due timers in `(deadline, creation order)` and returns how many ran. Repeating timers re-arm at
`deadline + interval` (no drift). `INFINITE`, zero and negative intervals never arm. A callback may start, stop or
debounce other timers; a timer whose last handle is dropped unregisters itself (the registry holds `Weak`). The
queue is polled by the app's UI loop once per frame; tests drive it with `TestClock::advance_and_poll`.

**Message bus.** `MessageBus::new()` returns a thread-confined `Rc<MessageBus>`. `subscribe::<T>(handler)` takes
`impl FnMut(&mut T) + 'static` and returns a `Subscription` that unregisters on drop; `broadcast(&mut msg)` calls
every handler of `T` in registration order and returns how many ran. Handlers that re-send use
`bus.sender()` (`MessageSender`, holds a `Weak`). `MessageBus` releases its registry borrow before dispatching, so
a handler may subscribe/unsubscribe; a handler that re-enters the **same** registration panics (documented, caught
by a test). `ReplySlot<T>` is the one cross-thread piece (`Arc<Mutex<…>>` + `Condvar`): a request message carries
it, a responder claims then replies from any thread, the requester either awaits (`reply()` with a timeout) or
polls. Messages with a `ReplySlot` are `ChangePlaybackRateRequestMessage`, `ChangeTimeRequestMessage`,
`ChangeVolumeRequestMessage`, `NavigationViewDisplayModeRequestMessage`, `QueueRequestMessage<S>`,
`QueuePlaybackStateRequestMessage<M>`, `LoginDialogRequestMessage`, `QuestionDialogRequestMessage`; the reply
types are `f64`, `TimeSpan` (no reply payload — the slot is a signal), `i32`, `NavigationViewDisplayMode`,
`QueueSession<S>`, `QueuePlaybackState<M>`, `LoginDialogResult`, `QuestionDialogResult`.

**Exact message inventory — 33 source files, 34 message types.** The plan listed 33 names from memory; the audit of
`Screenbox.Core/Messages/` found 33 files, and `QueuePlaybackStateChangedMessage.cs` declares **two** message
types (`QueuePlaybackStateChangedMessage` and `QueuePlaybackStateRequestMessage`) plus the `QueuePlaybackState`
record, so there are **34 message types**. The port keeps all 34 names 1:1. `SettingChangedMessage` is one of
them: upstream's `SettingChangedMessage<TContext, TValue>` carries the settings context **object** and filters by
`sender`; the port carries the context's `ContextId` plus a private `PhantomData<fn() -> C>` routing marker, so
`SettingChangedMessage<PlayerSettingsContext, bool>` and `SettingChangedMessage<LibrarySettingsContext, bool>` are
different message types and route exclusively (tested). `SettingChangedMessage` is the only message whose payload
is a context id rather than data. Payloads that upstream holds as view-model types are inverted exactly as in
P1-B1: generic over the entity handle (`PlayMediaMessage<M>`, `SetQueueMessage<S>`, `QueueCurrentItemChangedMessage<S>`,
`QueueRequestMessage<S>`, `QueuePlaybackStateRequestMessage<M>`, `QueuePlaybackStateChangedMessage<M>`,
`UpdateMediaOptionsMessage<M>`, `QueueSessionStartedMessage<M>`, `QueuePlaybackState<M>`) and `Arc`-held.
`Size` (for `ChangeAspectRatioMessage`, in `models/misc.rs`) has `FIT = (0, 0)` and `FILL = (NaN, NaN)`.

| Message | File | Kind | Payload / reply |
|---|---|---|---|
| `ChangeAspectRatioMessage` | `Value` | value-changed | `value: Size` |
| `ChangePlaybackRateRequestMessage` | `Request` | request | `value: f64` → `f64` |
| `ChangeTimeRequestMessage` | `Request` | request | `value: TimeSpan`, `is_offset: bool`, `debounce: bool` → signal (`ReplySlot<()>`) |
| `ChangeVolumeRequestMessage` | `Request` | request | `value: i32`, `is_offset: bool` (default `false`) → `i32` |
| `ClearQueueMessage` | `Plain` | broadcast | — |
| `CloseNotificationMessage` | `Plain` | broadcast | — |
| `CriticalErrorMessage` | `Plain` | broadcast | `message: String` |
| `DragDropMessage` | `Plain` | broadcast | `files: Vec<PathBuf>`, `web_link: Option<String>` |
| `LoginDialogRequestMessage` | `Dialog` | request | `title`, `text`, `default_username`, `ask_store_credential: bool`, `cancellation_token` → `Option<LoginDialogResult { username, password, store_credential }>` |
| `NavigationViewDisplayModeRequestMessage` | `Request` | request | `cancellation_token` → `NavigationViewDisplayMode` |
| `NotificationMessage` | `Notification` | broadcast | `level`, `kind` (default `None`), `title: Option<String>`, `message: Option<String>`, `numeric_value: Option<f64>`, `action: Option<NotificationAction { content, command: Arc<dyn Fn() + Send + Sync> }>`, `duration_override: Option<TimeSpan>`; the only message with `set_duration` |
| `OverrideControlsHideDelayMessage` | `Plain` | broadcast | `delay: i32` (seconds) |
| `PlayerControlsVisibilityChangedMessage` | `Value` | value-changed | `value: bool` |
| `PlayerOsdUpdateMessage` | `Notification` | broadcast | `kind: PlaybackCommandKind`, `value: OsdValue` (`None | Text(String) | Number(f64) | Integer(i32)`), `duration: TimeSpan` (default 1 s), `has_message: bool`, `has_badge: bool` |
| `PlayMediaMessage<M>` | `Value` | value-changed | `value: Arc<M>`, `existing: bool` (default `false`) |
| `QuestionDialogRequestMessage` | `Dialog` | request | `title`, `text`, `cancel_text`, `primary_action_text`, `secondary_action_text`, `cancellation_token` → `QuestionDialogResult { None, Primary, Secondary }` (dismissal answers `None`) |
| `QueueCanNavigateChangedMessage` | `Plain` | broadcast | — |
| `QueueCurrentItemChangedMessage<S>` | `Value` | value-changed | `value: Option<Arc<S>>`, `neighboring_files_query: Option<Arc<dyn NeighboringFilesQuery>>` |
| `QueuePlaybackStateChangedMessage<M>` | `Plain` | broadcast | `state: QueuePlaybackState<M>` |
| `QueuePlaybackStateRequestMessage<M>` | `Request` | request | `PhantomData<M>` → `QueuePlaybackState<M> { session_id, origin, current_item, is_playing }` |
| `QueueRequestMessage<S>` | `Request` | request | `PhantomData<S>` → `QueueSession<S>` |
| `QueueSessionStartedMessage<M>` | `Plain` | broadcast | `origin: QueueOrigin`, `media: Option<Arc<M>>`, `replaced_entry_id: Option<String>` |
| `RefreshFolderMessage` | `Plain` | broadcast | — |
| `RepeatModeChangedMessage` | `Value` | value-changed | `value: MediaPlaybackAutoRepeatMode` |
| `ResetPlaybackSessionMessage` | `Plain` | broadcast | — |
| `SetQueueMessage<S>` | `Value` | value-changed | `value: QueueSession<S>`, `should_play: bool` (default `false`) |
| `SuspendingMessage` | `Suspending` | broadcast | collects `SuspendingTask(Box<dyn FnOnce() + Send>)`; the app awaits them on shutdown |
| `TimeChangeOverrideMessage` | `Value` | value-changed | `value: bool` |
| `TogglePlayerVisibilityMessage` | `Plain` | broadcast | — |
| `TogglePlayPauseMessage` | `Plain` | broadcast | `show_badge: bool` |
| `TrackNavigationMessage` | `Plain` | broadcast | `direction: TrackNavigationDirection` |
| `UpdateMediaOptionsMessage<M>` | `Plain` | broadcast | `media: Arc<M>`, `options: String` |
| `VisualizerChangedMessage` | `Plain` | broadcast | `path: String` |

Naming note: the file's `Kind` column (`Value`/`Request`/`Dialog`/`Notification`/`Plain`/`Suspending`) refers to
the source folder/partial and the port's `messages/<kind>.rs`. In the port every message is a plain struct; the
"kind" is visible from whether it has a `ReplySlot` (`slot()`/`claim()`/`reply()`) or is unit-like.

**Dispatcher.** `Dispatcher` is a trait with three methods: `try_enqueue(Box<dyn FnOnce() + Send + 'static>) ->
bool`, `has_thread_access() -> bool`, `try_execute_or_enqueue(impl FnOnce() + Send + 'static) -> bool` (runs
inline when on the UI thread, else enqueues). **Only synchronous closures** cross it — there is no `Future`/`async`
entry point, which is the API-level form of upstream ADR-0003. Implementations: `QueueDispatcher` (FIFO
`drain()`), `ThreadDispatcher::new(ui_thread_id, post)` + `DispatcherGuard` (closes on drop/`close()`),
`InlineDispatcher`, `ClosedDispatcher` (rejects everything), and `TestDispatcher` (queues until `run_pending`).

**Colours of the collection contract.** `ObservableCollection<T>` raises one `CollectionChange<T>` per mutation
(`Insert { index, items }`, `Remove { index, items }`, `Replace { index, old, new }`, `Move { from, to }`,
`Reset`) and the `Count` / `Item[]` property notifications a `Reset` implies. `BulkObservableCollection<T>`
derefs to it and adds `add_range` (empty → nothing; one item outside a defer → `Insert`; else one `Reset`),
`remove_range` / `remove_range_by` (every occurrence; `Reset` only if anything went), `replace_all` (always
`Reset`), `defer_notifications()` (nested scopes coalesce; the outermost drop emits one `Reset` only if something
changed). `sync_items` / `sync_items_by` reproduce `CollectionExtensions.SyncItems` event-for-event (same-instance
no-op → empty reference (Bulk: `Clear`, else backward `RemoveAt`) → empty target (Bulk: `AddRange`, else forward
`Add`) → backward remove of items not in the reference → index-wise `Add` / `IndexOf` + `RemoveAt` + `Insert`
(never `Move`) → trim trailing; pinned event expectations in `tests/collections.rs`). The comparer variants exist
because `Arc<S>` compares by value while upstream's `IndexOf` compares references. `SyncObservableGroups` stays in
P2-B5 with the grouping types.

### Media sources & playlist expansion (P2-B1)

`crates/screenbox-core/src/media_source/` ports `Screenbox.Core/MediaSources/*.cs` as engine-neutral traits and pure
logic; `screenbox-media::sources` supplies the filesystem reader. No WinRT, libvlc or OS crate is used by the core.

| Module | Contents |
|---|---|
| `media_source/mod.rs` | `MediaSource` trait (`Debug + Display + Send + Sync`: `location()`, `name()`, `media_type()`, plus `as_file()` / `as_uri()` / `as_expandable()` downcast accessors defaulting to `None`), `ExpandableMediaSource::expand(&self, &CancellationToken) -> Result<Vec<ExpandedMediaItem>, MediaSourceError>`, `PlaylistReader::read_playlist(&self, path) -> Option<Vec<u8>>`, `MediaSourceError` (`EmptyLocation`, `InvalidUri(String)`, `Cancelled`), `SharedMediaSource = Arc<dyn MediaSource>` |
| `media_source/file.rs` | `FileMediaSource` (`path`, `file_type`, `name`, `media_type`, `token`); both `/` and `\` are separators on every host; `New`/`with_token`; `token()`/`set_token(Option<String>)` use interior mutability (`Mutex`) so the token is mutable through `&self` |
| `media_source/uri.rs` | `UriMediaSource` (`uri()`, `location()` = original string, `name()` = percent-decoded last path segment or empty for opaque URIs, `media_type()` = `Unknown`), `is_non_file_uri` helper; manual scheme detection, percent-decoding and `file:` → local path conversion (no `url` crate / ICU dependency) |
| `media_source/m3u.rs` | `M3uPlaylistMediaSource` wraps a `FileMediaSource` and `Arc<dyn PlaylistReader>`; `as_file()` returns the wrapped file source, `as_expandable()` returns itself |
| `media_source/factory.rs` | `MediaSourceFactory` (`create(&str)`, `create_uri(&str)`) + `DefaultMediaSourceFactory::new(Arc<dyn PlaylistReader>)`; shared child-creation logic for expansion |
| `media_source/expanded.rs` | `ExpandedMediaItem { source: Arc<dyn MediaSource>, title: Option<String>, duration: Option<TimeSpan> }`; `PartialEq`/`Eq` compare the source by `Arc::ptr_eq` (upstream reference equality) and metadata by value |
| `media_source/path.rs` | public cross-platform lexical helpers: `file_name`, `extension` (`.NET` `Path.GetExtension`: `a.tar.gz` → `.gz`, `.bashrc` → `.bashrc`, `file.`/`noext` → `""`), `is_windows_drive_path` (`C:`, `C|`), `is_absolute_path`; private `absolute_base_directory` / `resolve_relative` |
| `helpers/files.rs` | `FilesHelpers` tables and predicates: `SUPPORTED_VIDEO_FORMATS` (27), `SUPPORTED_AUDIO_FORMATS` (25), `SUPPORTED_PLAYLIST_FORMATS` (2), `SUPPORTED_SUBTITLE_FORMATS` (5), `SUPPORTED_FORMATS` (video ++ audio ++ playlist in upstream order); `is_supported_audio`/`video`/`playlist`/`subtitle`/`is_supported` accept `.ext` or `ext` case-insensitively; `media_type_for_extension` (Video → Music → Playlist → Unknown); `media_type_for_file(extension, content_type)` adds the upstream `image*` content-type check (Video → Music → Image → Playlist → Unknown) |
| `testing/mod.rs` | `MemoryPlaylistReader` (map of path → bytes behind an `RwLock`) for I/O-free tests |
| `screenbox-media/src/sources/mod.rs` | `FsPlaylistReader` implements `PlaylistReader` with `std::fs::read(path).ok()` (missing/unreadable → `None`) |

**Path & URI normalization rules.**
- Paths work identically on every host: both `/` and `\` are separators; lexical only (no filesystem access).
  Windows drive paths (`C:\...`, `C:/...`, drive-relative `C:...`, legacy `C|/...`) and absolute `/...` paths are
  file paths, not URIs. `file_type`/`name` preserve input casing while classification is case-insensitive.
- A `file:` URI is converted to a local path: percent escapes are decoded; a leading `/C:/...` (or `/C|/...`)
  becomes Windows form `C:\...` (matching upstream `Uri.LocalPath` assertions); `file://localhost/...` stays local;
  another authority (`file://server/share/...`) becomes a UNC path `\\server\share\...`; POSIX paths keep `/`.
  Query/fragment suffixes are dropped from local paths.
- Any other absolute URI with a non-empty remainder (`https:`, `rtsp:`, `about:`) becomes `UriMediaSource`:
  `location` preserves the original string, `name` is the last path segment including a trailing `/` for directory
  URIs (root URI name is `/`), percent-decoded; opaque URIs have `name == ""`; `media_type` is always `Unknown`.
- `MediaSourceFactory::create` rejects empty/whitespace-only input with `EmptyLocation`; `file:` URIs are converted
  to paths, `.m3u`/`.m3u8` (case-insensitive extension) become `M3uPlaylistMediaSource`, everything else a
  `FileMediaSource`. `create_uri` mirrors `Create(Uri)`: absolute `file:` URI → file/playlist source, other absolute
  URIs → `UriMediaSource`, Windows drive paths accepted as file URIs, relative/bare-scheme strings → `InvalidUri`.
- Reference equality in C# is `Arc::ptr_eq` on `Arc<dyn MediaSource>`; source types deliberately do not implement
  value equality.

**M3U/M3U8 expansion rules** (`M3uPlaylistMediaSource::expand`; synchronous, injected reader; errors only for
cancellation):
1. Read bytes through the injected `PlaylistReader`; unreadable/missing → empty list. Decode UTF-8 by default
   (upstream uses UTF-8 for `.m3u8` and `Encoding.Default`, also UTF-8 on modern .NET, for `.m3u`) with BOM detection
   for UTF-8, UTF-16 LE/BE and UTF-32 LE/BE; invalid sequences are replaced lossily like `StreamReader`.
2. If the content contains `#EXT-X-TARGETDURATION` or `#EXT-X-STREAM-INF` (case-insensitive), return empty so HLS
   manifests play directly.
3. Split on `\n`, drop empty raw entries, trim each line; blank lines and `#` comment lines are ignored (comments do
   not reset a pending `#EXTINF`). `#EXTINF:` (case-insensitive) parses the body up to the first comma: the title is
   the trimmed text after the comma (empty → `None`); the duration is the first space-separated token before the
   comma parsed as invariant `f64` seconds, finite and `>= 0` (negative/NaN/infinite/non-numeric/missing comma →
   `TimeSpan::ZERO`), and only `> 0` is kept on the item.
4. Each non-comment entry resets the pending title/duration after the line, whether or not it succeeds. An entry is
   resolved as: drive/POSIX absolute path stays a path; a `file:` URI becomes a local path; another absolute URI is
   kept; otherwise it resolves relative to the playlist's absolute directory (`.`/`..` normalized, clamped at root,
   query/fragment dropped, percent-decoded) using the playlist path's separator style. Playlists with a relative path
   skip relative entries (upstream cannot build an absolute base URI) but keep absolute entries.
5. Children are created with the same factory rules and the same reader (so nested playlists expand); an entry that
   cannot resolve or create is skipped.
6. `CancellationToken` is checked before every raw line; cancelled expansion returns `Err(MediaSourceError::Cancelled)`
   (upstream's `ThrowIfCancellationRequested` propagates). Everything else (unreadable bytes, HLS, skipped entries)
   follows upstream's empty/skip behaviour.

**Intentionally dropped WinRT surface.** `IFileMediaSource`'s `StorageFile` cache (`TryGetStorageFile`,
`UpdateStorageFile`, `ReleaseStorageFile`) and the `Create(StorageFile)` factory overload exist only to optimise the
WinRT COM proxy. On Linux `FileMediaSource::path` is always synchronously available, so those methods and the five
upstream GC-pinning tests in `MediaSourceTests.cs` are not ported; `Token` remains the opaque `Option<String>`
persistence field (`token()`/`set_token()`), and path-based resolution arrives with `FilesService` in P2-B2. P2-B2
reuses `helpers::files` and `media_source::path` rather than duplicating extension/path rules.

### Filesystem, storage model & XDG layout (P2-B2)

WinRT's shell namespace is replaced by paths. Three value types stand in for the storage handles, the service
contract stays in `screenbox-core`, and every OS call lives in `screenbox-media` behind a trait.

| Module | Contents |
|---|---|
| `screenbox-core/src/models/storage.rs` | `MediaFile` (`path`, `name`, `display_name`, `file_type`, `content_type`, `media_type`, `is_supported*`), `MediaFolder` (`path`, `name` — trailing separators ignored), `StorageItem` union (`is_file`/`is_folder`/`as_file`/`as_folder`/`into_file`/`into_folder`). Pure values: building one never touches the filesystem, and both `/` and `\` are separators so upstream's `C:\...` test strings keep working |
| `screenbox-core/src/services/files.rs` | `FilesService` trait (sync, `Send + Sync`), `QueryOptions` (`file_types` + `name_pattern`), `PickerLocationId` (WinRT numeric values + `xdg_user_dir_variable`), `SnapshotSource` (one-method player capability), `FileServiceError` (`NotFound`/`Io`/`Unsupported`/`Snapshot`/`Cancelled`), `name_pattern_matches` |
| `screenbox-core/src/models/queue.rs` | `NeighboringFilesQuery` gained the three operations the service drives: `index_of` (`FindStartIndexAsync`, `None` = `uint.MaxValue`), `len`, `files_in_range(start, end)` (`GetFilesAsync`), `is_empty` |
| `screenbox-media/src/files/paths.rs` | `XdgDirs`: data/config/cache (`screenbox` suffix), `home`, and the five XDG user directories (`documents`, `downloads`, `music`, `pictures`, `videos`, `desktop`); `database()` = `<data>/screenbox.db`, `settings()` = `<config>/settings.json`, `logs()` = `<cache>/logs`, `playlist_thumbnails()` = `<cache>/PlaylistThumbnails`, `frame_capture_folder()` = `<pictures>/Screenbox`, `app_captures()` = `<data>/Captures`; `from_lookup` (injectable), `with_overrides`, `prepare`, `owns`/`owns_any`, `user_directory(PickerLocationId)`, `Display` for `--print-dirs` |
| `screenbox-media/src/files/query.rs` | `DirectoryQuery`: a `readdir` snapshot filtered by `QueryOptions`, sorted by name (ASCII case-insensitive, exact-name tiebreak), implementing `NeighboringFilesQuery`; `index_of` compares canonically when both paths exist, else literally |
| `screenbox-media/src/files/shell.rs` | `SystemShell` (`show_folder`, `show_items`, `open_with`), `ShellError` (`Unavailable`/`Failed`), `DesktopShell` (`org.freedesktop.FileManager1.ShowItems` via `gdbus`, `xdg-open` fallback), `ShellRequest`/`ShellInvocation` (what would have run), `FakeShell`, `file_uri`, `picker_start_directory` |
| `screenbox-media/src/files/picker.rs` | `FilePicker` trait (`pick_file`/`pick_files`/`save_file`/`pick_folder`), `PickerRequest`/`SaveRequest`, `RfdPicker` (`rfd` over the XDG desktop portal), `FakePicker`, `strip_dots`, `open_filters` |
| `screenbox-media/src/files/service.rs` | `FsFilesService` implementing the full trait over `XdgDirs` + `SystemShell` + `FilePicker`; snapshot scratch/copy policy, token→path lookups, frame-capture fallback chain |
| `screenbox-core/src/media_source/mod.rs` | `local_path_for(location)`: `file:` URI → local path, drive paths unchanged, everything else unchanged — the conversion a drop/CLI argument needs |

**Storage-model mapping.** `StorageFile` → `MediaFile`, `StorageFolder` → `MediaFolder`, `IStorageItem` →
`StorageItem`, `StorageFileQueryResult` → `Arc<dyn NeighboringFilesQuery>`. Deliberately absent: `DateCreated`,
`DateModified`, `Size` (a `stat`; P2-B3's probing job), the destructive `DeleteAsync`/`CopyAsync`/`MoveAsync`
(policy belongs to the calling service), and a full MIME table (`content_type` carries only the `image/*` subset,
because only `image*` changes `GetMediaTypeForFile`; the manifest MIME table in `screenbox-app` is for display).

**XDG layout** (every variable: unset *or empty* → default; relative value → ignored, as the spec requires; missing
`HOME` → relative `.` so path-building never fails):

| Purpose | Path |
|---|---|
| Data (DB, captures fallback) | `$XDG_DATA_HOME/screenbox` (default `~/.local/share/screenbox`) |
| Database | `<data>/screenbox.db` (matches upstream `DatabaseService.DbFileName`) |
| Settings (P3-B3) | `$XDG_CONFIG_HOME/screenbox/settings.json` |
| Cache (logs, collages, snapshot scratch) | `$XDG_CACHE_HOME/screenbox` |
| Logs | `<cache>/logs` |
| Playlist collages (P2-B4) | `<cache>/PlaylistThumbnails` |
| Frame captures | `$XDG_PICTURES_DIR/Screenbox` (default `~/Pictures/Screenbox`) |
| Frame-capture fallback | `<data>/Captures` (upstream `KnownFolders.AppCaptures`) |

`screenbox-app::resolve_dirs` is the only place the CLI overrides (`--data-dir`/`--config-dir`/`--cache-dir`) are
applied, so `--print-dirs`, the log directory, the marker output and the files service all read one layout. The
previous app-local resolver and its `library.db` name are gone; `library.db` existed only in the skeleton.

**Service semantics** (verified against `FilesService.cs`):

- **Neighbouring query:** parent directory of the file, filtered by `QueryOptions` (default: every playable
  format); unreadable parent → `None` (upstream `catch → null`). `get_next_file` = first *supported* result after
  the current index; `get_previous_file` = last supported result before it. Both `None` when the file is not in the
  results (`FindStartIndexAsync == uint.MaxValue`). A subtitle query may include `.srt` entries; navigation skips
  them because only playable files count.
- **Folder listing:** `get_supported_items` filters `readdir` with the supported-format table; unreadable → 
  `NotFound`. `get_supported_item_count` counts files.
- **Pickers:** `pick_file(&[])`/`pick_multiple_files(&[])` become the single "Media" filter over
  `SUPPORTED_FORMATS` (upstream adds `*` too; a portal filter list is not a wildcard, so the port uses the supported
  set). Explicit formats are normalised (`strip_dots`: `.MP4` → `mp4`, deduplicated, `*`/empty dropped). Save dialogs
  keep the `FileTypeChoices` labels and start at the requested `PickerLocationId` (playlist export → music
  directory). A cancelled dialog is `Ok(None)`; a backend failure is `Unsupported`.
- **Shell:** `open_file_location(path)` opens the *parent directory* and is a silent no-op when the path has no
  directory part (upstream's `Path.GetDirectoryName` check); `open_file_location_of(file)` asks the shell to select
  the file (`ItemsToSelect`); `open_folder` opens the folder; `open_with` launches the MIME default (`xdg-open`).
  `ShellError::Unavailable` → `Unsupported`, `Failed` → `Io`. No panic on a missing shell.
- **Recent items:** the token is the item's path (see below); an empty path → `None`.
- **Frame capture:** token → `<Pictures>/Screenbox` (created on demand) → `<data>/Captures`. The pictures branch
  mirrors upstream's `UnauthorizedAccessException` fall-through: a pictures directory that cannot be created is not
  an error, it just moves on to the fallback. `set_frame_capture_folder` returns the folder path and, for a previous
  token, only logs the release — nothing is deleted, because the directory belongs to the user.
- **Snapshot:** scratch folder `<cache>/snapshots/snapshot_<ticks>` (unique by retry, `FailIfExists` equivalent),
  `SnapshotSource::try_take_snapshot` → `false` becomes `FileServiceError::Snapshot` (upstream's
  `Exception("Media player failed to save snapshot")`), the first produced file is copied as
  `Screenbox_yyyyMMdd_HHmmss<ext>` with a ` (n)` suffix until the name is free
  (`NameCollisionOption.GenerateUniqueName`), and the scratch folder is removed on every path, including failure.
  Cancellation is checked before the capture and after it.
- **Path/token lookups:** `try_get_file_from_path`/`try_get_folder_from_path` check `is_file`/`is_dir`;
  `try_get_file_from_token`/`try_get_folder_from_token` accept only absolute paths that exist.
  `resolve_file` is token → path, with a `file:` URI normalised through `media_source::local_path_for`.

**Token→path compatibility rule (T2.2.3, for P3-B2).** Linux has no capability broker: a process reads what the user
reads. The port therefore stores the **resolved path** in the columns that hold an opaque WinRT token:

| Upstream | Column/setting | Port value |
|---|---|---|
| `MostRecentlyUsedList.Add(item)` | `recent_entries.token` | the item's path |
| `FutureAccessList.Add(folder)` | `General/FrameCaptureFolderToken` | the folder's path |
| `TryGetFileFromTokenAsync(token)` | read | path → file, when absolute and existing |

Nothing about the schema changes; only the string's meaning. A token written by the Windows app is not an absolute
Linux path, resolves to `None`, and the caller falls back to `source.path()`, so a copied `screenbox.db` degrades
instead of breaking.

**Intentionally not ported.** The `StorageFile` weak/pin cache (P2-B1 decision, re-confirmed: paths are the handle),
`StorageApplicationPermissions` MRU bookkeeping (there is no list to keep), and `LauncherOptions.DisplayApplicationPicker`
(there is no portable "open with chooser"; `xdg-open` honours the desktop's default association, and the user changes
it in their desktop settings).

### Metadata probing & thumbnails (P2-B3)

Upstream read metadata through WinRT property handlers (`StorageFile.Properties`) and got thumbnails from the shell's
`StorageItemThumbnail`. On Linux both jobs are done in-process from the file itself, behind the same two contracts.

| Module | Contents |
|---|---|
| `screenbox-core/src/services/metadata.rs` | `SourceMetadataService` (`get_media_info`, `get_summary_properties`), `MediaSummary` (`artist` + `duration`, `EMPTY`), `summary_from_media_info`, `PlaybackMetadataItem` (`source()`, `as_any()`), `PlaybackMetadataService` (contract only; implemented in P4-B4) |
| `screenbox-core/src/services/thumbnails.rs` | `MediaThumbnailService` (`get_thumbnail`, `get_default_thumbnail`), `Thumbnail` (bytes + format + pixel size), `ThumbnailFormat` (`Png`/`Jpeg` + MIME/extension), `DEFAULT_THUMBNAIL_SIZE = 1280` |
| `screenbox-media/src/metadata/tags.rs` | `Tags::read`: `lofty` tags and audio properties (`title`, `artist`, `album`, `album_artist`, `composers`, `genre`, `track_number`, `year`, `duration`, `bitrate` in bits/s; video `producers`/`writers`/`subtitle`); `Year` → `RecordingDate` → `OriginalReleaseDate` fallback, `"3/12"` → `3`, multi-values joined with `", "` |
| `screenbox-media/src/metadata/video_props.rs` | `VideoProperties` (displayed width/height after rotation, duration), `ContainerKind` (extension → reader), `read_video_properties`; `mp4parse` for ISO BMFF (`tkhd`/`stsd`, 90°/270° matrix swap), the EBML scanner for Matroska/WebM |
| `screenbox-media/src/metadata/ebml.rs` | `read_matroska_properties` + `MatroskaProperties`: a ~200-line, panic-free EBML header scanner (`Info/TimecodeScale`, `Info/Duration`, first video `TrackEntry`'s pixel/display size), bounded to 8 MiB and stopping at the first `Cluster` |
| `screenbox-media/src/metadata/source.rs` | `StorageMetadataService`: resolve → `stat` → tags → container; `probe_file`; title falls back to `MediaFile::display_name` |
| `screenbox-media/src/thumbnails/embedded.rs` | `read_embedded_picture`, `select_picture` (front cover → other → first), `fit_image` (decode, fit inside `requested_size` on the longest edge, never enlarge; PNG with alpha stays PNG, else JPEG q85), `embedded_thumbnail` |
| `screenbox-media/src/thumbnails/video_frame.rs` | `VideoFrameExtractor` trait, `FfmpegFrameExtractor` (`-ss` before `-i`, `-vf scale` after, one JPEG frame, capped output, 20 s deadline, retry at 0 s for short clips), `FixedFrameExtractor` (tests), `input_arguments`/`output_arguments`/`scale_filter`, `ffmpeg_available` |
| `screenbox-media/src/thumbnails/cache.rs` | `ThumbnailCache`: FNV-1a key over path + size + mtime, `<dir>/<key>-<size>.jpg|.png`, atomic write via temp + rename, size-budget eviction (oldest first) and optional max age, `get`/`put`/`remove`/`clear` |
| `screenbox-media/src/thumbnails/mod.rs` | `FileThumbnailService`: embedded artwork → video frame → the image itself; optional cache; `with_extractor`/`with_cache` |
| `crates/screenbox-media/tests/metadata.rs` | 14 fixture-matrix tests (all audio containers, all video containers, rotation, broken files, summary, cancellation, artwork, ffmpeg frame extraction) |
| `crates/screenbox-media/tests/fixtures/` | tracked fixtures: `music/track.{mp3,flac,ogg,m4a}` (same tags as the E2E fixtures), `music/untagged.mp3`, `music/art.{mp3,flac,m4a}` + `cover.png`, `video/clip.{mp4,mkv,webm}` (96×64), `video/portrait.mp4` (90° matrix), `broken/{not-media.mp4,truncated.mp4,empty.mkv}`; generated by `scripts/make_media_fixtures.py` |
| `crates/screenbox-media/examples/probe_bench.rs` | 1k-file probe throughput + peak RSS (numbers in `context/performance.md`) |

**Service semantics** (verified against `StorageMetadataService.cs`):

- `get_media_info`: cancellation → `None`; not file-backed (a URL) → `None`; unresolvable file → `None`. A resolved
  file always yields a `MediaInfo`, even when nothing parses: the extension-derived media type, `size` and
  `date_modified` are filled from `stat`, which is upstream's `new MediaInfo(mediaType)` fallback for a property
  provider that throws.
- Music: tag title wins, else `MediaFile::display_name` (Windows' property handler does the same). Video: title from
  tags with the same fallback, subtitle/producers/writers from tags, duration from the container (authoritative —
  `lofty`'s audio-track length can be tens of ms longer from codec padding), dimensions from the container.
- `get_summary_properties`: `MediaSummary::EMPTY` for non-file sources, cancellation, unresolvable files and
  unparsable files. Artist is the joined music artist (the raw `System.Music.Artist` property, which exists for any
  tagged file regardless of media type); duration is the container's for video, `lofty`'s otherwise, and only kept
  when positive.
- `get_thumbnail`: `None` for non-file sources, cancellation, unresolvable files, audio without artwork and video
  without an extractable frame. `requested_size == 0` means 1280. An image already inside the limit is returned
  byte-for-byte (no needless re-encode); anything larger is downscaled preserving aspect ratio.
- Thumbnails are **encoded bytes**, not decoded images: `BitmapImage`'s decode-on-the-UI-thread is the port's
  texture upload, and a domain type that carried pixels would leak an imaging library into `screenbox-core`.

**Library choices (ADR-R6, revised by the spike).**

- `lofty 0.26` for tags **and** properties. The ADR split tags (`lofty`) from properties (`symphonia`); the spike
  showed `lofty` already reports duration, sample rate, channels, bit depth and bit rate for every fixture format,
  so `symphonia` would have been carried for nothing and is not a dependency. `default-features = false` drops the
  optional `flate2` (compressed ID3v2 frames only).
- `mp4parse 0.17` (Mozilla, MPL-2.0) for ISO BMFF video dimensions: `tkhd` (16.16 fixed point) and the `stsd`
  sample entry. `lofty` reads mp4 tags but exposes no video dimensions.
- **No `matroska` crate.** It reads MKV/WebM correctly, but its seektable path runs `assert_eq!` on element IDs read
  *from the file*; with `panic = "abort"` in release, a crafted MKV would abort the process. `metadata/ebml.rs`
  replaces it with a length-checked scanner for the six elements the port needs, which also drops the `phf`/
  `bitstream-io` tree. This is a deliberate deviation from "use the crate" and is why corrupt-file tests exist.
- `image 0.25` (`jpeg`, `png` only) for decode/resize/encode. Only formats a thumbnail can arrive in; GIF/WebP
  support would add decoders for art the fixtures do not have.
- **ffmpeg is a subprocess, only for video thumbnails.** Metadata probing never spawns a process (that was the
  rejected ADR option; 1k files at 4.7k/s vs ~3–6 ms per `ffprobe`). Thumbnails are on-demand and bounded by the
  view, so one `ffmpeg` per video without artwork is acceptable until P4 replaces it with
  `libvlc_video_take_snapshot` behind the same `VideoFrameExtractor` trait.

**Threading.** Every function blocks on file I/O, image decode or a child process; nothing is cached inside the
service except the optional `ThumbnailCache`. The app calls them on the blocking pool. `screenbox-media` still has no
async runtime and no `unsafe`.

**Caching.** Upstream got the shell's thumbnail cache for free. Here `ThumbnailCache` is opt-in (the UI owns the
policy): keys include size and mtime so an edited file misses, writes are atomic, and the directory is trimmed to a
32 MiB default by modification time.

### Playlist collages & subtitle discovery (P2-B4)

Two services that upstream placed next to the thumbnail service, ported in the same batch because both are
"derive something from a file the user opened".

| Module | Contents |
|---|---|
| `screenbox-core/src/services/playlist_thumbnails.rs` | `PlaylistThumbnailService` (`read_thumbnail`, `build_and_cache_thumbnail`, `delete_thumbnail`), policy constants `COLLAGE_SIZE = 400`, `MAX_ARTWORK_COUNT = 4`, `MAX_SCAN_COUNT = 32`, `COLLAGE_JPEG_QUALITY = 85`, `COLLAGE_CACHE_FOLDER = "PlaylistThumbnails"` |
| `screenbox-core/src/services/subtitles.rs` | `SubtitleService` (`find_subtitles_for_file`, `find_preferred_subtitle_index`), `SubtitleLanguage` (borrowed `language_tag` + `language`), `tokenize_file_name`, `subtitle_name_pattern`, `fallback_tokens`, `match_subtitle_file_names`, `match_subtitle_files`, `MAX_NEIGHBORING_FILES = 50` |
| `screenbox-core/src/helpers/language.rs` | `ISO_639_2_TO_1` (183 entries from `LanguageCodes.resw`), `LANGUAGE_NAMES`, `try_convert_iso6392_to_iso6391`, `language_display_name`, `is_well_formed_tag`, `track_language`, `preferred_language`, `posix_locale_to_bcp47` |
| `screenbox-core/src/models/misc.rs` | `PlaylistThumbnailItem { source: Arc<dyn MediaSource>, group_key: Option<String> }` with `dedupe_key()`; `PartialEq` is source identity (`Arc::ptr_eq`) + group key, matching C# record equality |
| `screenbox-media/src/playlist_thumbnails.rs` | `FilePlaylistThumbnailService`, `CollageSlot`, `collage_layout`, `decode_slot`, `fit_to_slot` (UniformToFill), `composite_collage`, `encode_jpeg` |
| `screenbox-media/src/subtitles/mod.rs` | `FileSubtitleService`, `subtitle_query`, `read_subtitle_folder` |
| `crates/screenbox-media/tests/playlist_thumbnails.rs` | 9 tests: the 4 upstream collage tests (solid-colour pixel probes at each slot) + containment, cancellation, corrupt-rebuild, nested-cache and a real-fixture end-to-end case |
| `crates/screenbox-media/tests/subtitles.rs` | 9 tests: the 5 upstream subtitle tests + real-folder discovery + name/file agreement + language-tag round trip |

**Collage geometry** (verified line by line against `GetCollageLayout`; `half = 400/2`, `remainder = 400 - half`):

| Artworks | Slots `(x, y, w, h)` |
|---|---|
| 1 | `(0,0,400,400)` full bleed |
| 2 | `(0,0,200,400)`, `(200,0,200,400)` |
| 3 | `(0,0,200,400)` + `(200,0,200,200)` + `(200,200,200,200)` |
| 4 | `(0,0,200,200)`, `(200,0,200,200)`, `(0,200,200,200)`, `(200,200,200,200)` |

Each cell is decoded and fitted with `scale = max(slot_w / w, slot_h / h)`, rounded, then centre-cropped — the
`UniformToFill` + Fant combination upstream asks WIC for, reproduced with `image`'s `Triangle` filter. When a decoder
fails partway the survivors are re-laid-out so no slot stays blank; when nothing survives the cache entry is deleted.

**Collage selection rules.** Scan `min(items.len(), 32)` items; take up to 4; dedupe by group key (else
`loc:<location>`), case-insensitively; **record a key only after its artwork opened**, so an unreadable first track
does not block a later track of the same album; remember failed locations so a repeated unreadable file is probed
once. An empty item list, no readable artwork, or a cancelled token deletes the cache and returns `None` — a playlist
that lost its artwork must stop showing the old picture. Writes are temp + rename; the file name is the id's last path
component, so a separator cannot escape the cache directory.

**Subtitle name rule** (`MatchSubtitleCandidates`): split the video's stem on space and `. _ - [ ] ( ) { } , ; " '`;
strict pass = every token in order (`^Iron.*Man.*2008.*$`); if that finds nothing and there is more than one token,
the fallback drops the last token and keeps at most three (`^Iron.*Man.*$`). Only supported subtitle extensions
(`.srt .vtt .ass .idx .sub`) are candidates, and both passes are case-insensitive. The port implements the pattern as
a forward scan (`skeleton_matches`) rather than a regex — same semantics, no new dependency, no backtracking blowup.

**Deviation (upstream bug, fixed in the port).** `FindSubtitlesForFileAsync` treats the neighbouring query as a fast
path and returns its filtered result with **no fallback**, but the queue builds that query with
`FilesHelpers.SupportedFormats`, which contains no subtitle extension. `MatchSubtitleCandidates` then rejects every
candidate, so upstream never discovers external subtitles for a video opened from a folder — the common case.
`FileSubtitleService` keeps the parameter, uses the query when it does yield subtitles, and otherwise falls through to
its own subtitle-filtered query.

**Deviation (locale).** `LanguageHelper.GetPreferredLanguage` reads Windows' ordered language list; the port reads
`LC_ALL` → `LC_MESSAGES` → `LANG` in `setlocale` precedence and normalizes POSIX form to BCP-47 (`en_US.UTF-8` →
`en-US`, `C`/`POSIX` → `en-US`). `Windows.Globalization.Language` is approximated by `is_well_formed_tag` +
`LANGUAGE_NAMES`; a regional tag names its primary subtag (`en-US` → `English` rather than
`English (United States)`), which nothing in the port displays yet.

**Threading.** Both services block on file I/O and image work and are called from the blocking pool; neither holds
mutable state, so one instance serves every playlist. `screenbox-media` still has no async runtime and no `unsafe`.



`crates/screenbox-core/src/runtime/` turns the domain/state vocabulary into a runnable core:

| Module | Contents |
|---|---|
| `runtime/registry.rs` | `AppServices` (`clock`, `dispatcher`, `settings`, `database`, `telemetry`; `Send + Sync`), `AppServicesBuilder` (requires dispatcher/settings/database, defaults `SystemClock` + `NoopTelemetry`), `ServiceRegistration` / `ServiceLifetime` / `ServiceCategory`, `CORE_REGISTRATIONS` (71 upstream slots in source order with owner crate), `validate_core_registrations`, expected-count constants |
| `runtime/lifecycle.rs` | `SettingsContexts` (the four settings contexts over one shared `Arc<dyn SettingsStorage>`), `Phase` (`Created/Starting/Running/Suspending/Stopped`), `Lifecycle`, `StartupReport`/`ShutdownReport`, `StepOutcome` |
| `runtime/diagnostics.rs` | `LoggingOptions`, `init_logging` → `LogHandle`, file sink with size rotation, `install_panic_hook`, `panic_payload_message`, `TelemetryService` / `NoopTelemetry`, `TELEMETRY_FLUSH_TIMEOUT` (2 s), `DEFAULT_ROTATE_AT_BYTES` (4 MiB) |
| `runtime/errors.rs` | `ResourceKey` / `UserMessage`, `DatabaseError`, `RuntimeError`, `CriticalError`, `RegistryError`, `LifecycleError`, `LoggingError`, known resource-key constants |
| `services/database.rs` | `DatabaseService`: full synchronous port of upstream `IDatabaseService` (15 methods: init, cache load/save, progress replace/load, playlist save/load/list/delete, recent load/upsert/delete/clear, checkpoint), returning `Result<_, DatabaseError>`; implemented by `screenbox-db` in P3-B1 and by `testing::MemoryDatabase` now |
| `helpers/string_key.rs` | `StringKey` (`IStringKey`) trait |

**The upstream graph (71 slots).** ViewModels (33): transient `PlayerElementViewModel`, `PropertyViewModel`,
`ChapterViewModel`, `CompositeTrackPickerViewModel`, `SeekBarViewModel`, `VideosPageViewModel`,
`NetworkPageViewModel`, `FolderViewPageViewModel`, `FolderListViewPageViewModel`, `PlayerControlsViewModel`,
`CastControlViewModel`, `PlayerPageViewModel`, `MainPageViewModel`, `PlayQueuePageViewModel`,
`SettingsPageViewModel`, `PlayQueuePanelViewModel`, `AlbumDetailsPageViewModel`, `ArtistDetailsPageViewModel`,
`PlaylistDetailsPageViewModel`, `SongsPageViewModel`, `AlbumsPageViewModel`, `ArtistsPageViewModel`,
`AllVideosPageViewModel`, `MusicPageViewModel`, `SearchResultPageViewModel`, `NotificationViewModel`,
`HomePageViewModel`, `PlaylistViewModel`, `PlaylistsPageViewModel`, `SelectionViewModel`; singleton
`CommonViewModel`, `PlaybackSessionViewModel`, `VolumeViewModel`. Factories (5): `IMediaSourceFactory` →
`MediaSourceFactory` (singleton, core), `MediaViewModelFactory` and `StorageItemViewModelFactory` (singleton, app),
`ArtistViewModelFactory` and `AlbumViewModelFactory` (transient, app). Contexts (11): `PlayerContext`,
`PlaylistsContext`, `RecentContext`, `CastContext`, `LibraryContext`, `PlayQueueContext`, `WindowContext`,
`PlayerSettingsContext`, `LibrarySettingsContext`, `PlaybackSettingsContext`, `GeneralSettingsContext` (core).
Coordinators (5): `LibraryCoordinator`, `PlayQueueCoordinator`, `PlayQueueBufferManager`, `PlaybackProgressTracker`,
`RecentMediaCoordinator` (core). Services (17, all singleton):

| Service | Implementation | Owner crate |
|---|---|---|
| `ISettingsStorage` | `SettingsStorage` | `screenbox-core` |
| `IDatabaseService` | `DatabaseService` | `screenbox-db` |
| `IPlayerService` | `PlayerService` | `screenbox-vlc` |
| `IFilesService` | `FilesService` | `screenbox-media` |
| `ILibraryService` | `LibraryService` | `screenbox-core` |
| `ISearchService` | `SearchService` | `screenbox-media` |
| `IWindowService` | `WindowService` | `screenbox-app` |
| `ICastService` | `CastService` | `screenbox-vlc` |
| `ISystemMediaTransportControlsService` | `SystemMediaTransportControlsService` | `screenbox-app` |
| `IPlaybackControlService` | `PlaybackControlService` | `screenbox-core` |
| `IQueueService` | `QueueService` | `screenbox-core` |
| `IPlaylistService` | `PlaylistService` | `screenbox-core` |
| `IPlaylistThumbnailService` | `PlaylistThumbnailService` | `screenbox-media` |
| `ISourceMetadataService` | `StorageMetadataService` | `screenbox-media` |
| `IPlaybackMetadataService` | `VlcMetadataService` | `screenbox-vlc` |
| `IMediaThumbnailService` | `MediaThumbnailService` | `screenbox-media` |
| `ISubtitleService` | `SubtitleService` | `screenbox-media` |

The UI-thread-confined application contexts are deliberately **not** fields of `AppServices` (`Send + Sync`): the
settings contexts live in `SettingsContexts`, constructed by `Lifecycle::new` on the thread owning the `Rc<MessageBus>`;
the application contexts are wired by the composition root on the same thread (P7-B1). `SettingsStorage` is
object-safe and `Arc<dyn SettingsStorage + Send + Sync>` itself implements `SettingsStorage`, so all four settings
contexts share one store.

**Startup.** `Lifecycle::start` (only from `Created`; otherwise `LifecycleError::WrongPhase`):
1. `DatabaseService::initialize` — failure is logged and recorded, startup continues degraded (upstream
   `StartupInitAsync` catches and logs).
2. settings load — `SettingsContexts::warm()` reads every one of the 35 settings getters (5 General, 4 Library,
   6 Playback, 20 Player), populating the write-through caches; reads never persist defaults. `ALL_SETTINGS`
   (`screenbox_core::settings`) is the authoritative count.
3. composition-root steps registered with `add_startup_step(name, FnOnce(&AppServices, &CancellationToken) ->
   Result<(), RuntimeError>)`, in registration order (playback services → contexts → coordinators → background
   library/playlist/recent loads; the cancellation token starts the root token for background workers). A failing
   step is logged and recorded; later steps still run. Returns `StartupReport` (`outcomes`, `failures()`,
   `had_failures()`, `elapsed`).

**Suspension/shutdown.** `Lifecycle::suspend` (only from `Running`; a second call returns the stored report without
re-running anything; before start it is `WrongPhase`):
1. cancel the root `CancellationToken`;
2. run composition-root steps registered with `add_suspend_step` (join workers, stop coordinators), each under
   `catch_unwind`;
3. send `SuspendingMessage` on the bus and run each contributed `SuspendingTask` under `catch_unwind` (a panic is
   logged and recorded; the remaining tasks still run);
4. flush telemetry when `TelemetryService::is_enabled()` (2 s budget);
5. `DatabaseService::checkpoint` (WAL truncate) after the save tasks wrote progress, recents and playlists.
Returns `ShutdownReport` (`suspended_tasks`, `failures`, `clean()`, `elapsed`).

**Logging & telemetry.** `LoggingOptions::for_app(test_mode, Some(&log_dir))` defaults to filter `warn` in E2E mode
and `info` otherwise, ANSI on only when stderr is a terminal, and `<cache>/logs/screenbox.log`. `RUST_LOG` overrides
the filter. `init_logging` tees stderr + file (plain, no ANSI in the file), rotates the existing file to
`<name>.1` when it reaches 4 MiB, and returns `LoggingError` instead of panicking if a global subscriber is already
installed. The panic hook logs payload + location + optional backtrace, flushes the file and enabled telemetry, then
chains to the previous hook. `SBX_E2E` marker lines stay on stdout in the app's `e2e` module (not a tracing layer),
so the P0-B4 parser contract is unchanged. Upstream telemetry (`SentryTelemetryService`) is enabled only when a DSN
(`Secrets.SentryDsn`) is non-empty and reports exceptions/diagnostics only (no usage tracking per `PRIVACY.md`); the
port ships `NoopTelemetry` (disabled) as the default and only flushes an enabled backend, with no DSN compiled in.
`--services-check` runs `AppServices` over `MemoryDatabase`/`MemorySettingsStorage`/`InlineDispatcher`, emits
`SBX_E2E ready` between `start()` and `suspend()`, and exits 0 (or 1 with `shutdown reason=error`).

**Errors & resource keys.** `ResourceKey` wraps a `.resw` symbol (structured for translations; English only ships).
`UserMessage` exposes `resource_key()` + non-localised `detail()`. `DatabaseError`/`RuntimeError` map as upstream's
critical dialogs; `CriticalError` maps Linux conditions to existing upstream keys — `NoRenderer` → `CriticalError`,
`LibVlcUnavailable` → `FailedToInitializeNotificationTitle`, `Other` → `CriticalError` — no Windows-only Direct3D
text and no new resource keys (the mirrored `.resw` tables are unchanged). `IContentFrame`, `IDialog`,
`IPropertiesDialog` and `NavigationMetadata` are UI contracts and wait for P7; `StringKey` is in `helpers`.

### Helpers, grouping & gesture math (P2-B5)

The remaining pure helpers from `Screenbox.Core/Helpers/` and `Common/Humanizer.cs`, plus the grouping types that
P5-B3's page view models build on. Everything here is platform-free and lives in `screenbox-core`:

| Module | Contents |
|---|---|
| `helpers/humanizer.rs` | `to_duration(TimeSpan)` / `to_duration_millis(f64)` — `m:ss` under an hour, `h:mm:ss` from one hour, truncated sub-seconds |
| `helpers/chapter.rs` | `ChapterDescription` (raw libvlc chapter), `ChapterCue` (sanitized), `MAX_SUPPORTED_MILLISECONDS`, `from_vlc_descriptions`, `sanitize`, `sanitize_cues` |
| `helpers/genre.rs` | `GENRE_DELIMITERS`, `split_genres(Option<&str>)`, `matches_genre(Option<&str>, target)` |
| `helpers/media_info_ext.rs` | `merge_selective(&target, &source)` (also `MediaInfo::merge_selective`) |
| `helpers/args.rs` | `tokenize_keep_quotes`, `parse_arguments`, `sanitize_arguments`, `format_arguments` |
| `helpers/touchpad.rs` | `WHEEL_DELTA = 120`, `GESTURE_TIMEOUT_MS = 300`, `is_touchpad_delta`, `is_touchpad_delta_f64`, `is_touchpad_delta_at`, `reset` |
| `helpers/grouping.rs` | `ListGrouping<K, V>`, `ObservableGroup<K, V>` (identity equality), `sync_observable_groups` |
| `helpers/media_grouping.rs` | `OTHER_GROUP_SYMBOL = "…"`, `DIGIT_GROUP_LABEL = "0-9"`, `character_group_labels`, `max_group_label_length`, `character_group_label` |
| `helpers/system_info.rs` | `DEVICE_FAMILY = "Linux"`, `is_desktop`, `is_xbox`, three Windows API-contract probes (all `false`) |

**Chapter sanitize rules.** Drop chapters with `start < 0` or `start >= natural` (when `natural > 0`); stable-sort
by start; for each chapter `max_allowed` is the gap to the next chapter, else `natural - start` when `natural > 0`,
else `None`; a non-positive duration becomes `max_allowed` (or zero), a larger duration is clamped to it; a missing
title becomes `""`. `from_vlc_descriptions` first drops offsets outside `0..=MAX_SUPPORTED_MILLISECONDS` and treats a
non-positive/oversized duration as zero. This is upstream's issue-#992 fix, ported case for case.

**Argument grammar** (`helpers/args.rs`, used for `SetOptions` and the global-arguments setting; see also
`context/playback.md`): `"` toggles quote mode and counts as a token start; whitespace outside quotes splits;
`keep_quotes` keeps the quote characters (so `sanitize_arguments` output can be parsed again), `parse_arguments`
drops them; no escape character; unterminated quote runs to end of input. `sanitize_arguments` keeps tokens starting
with `-` except bare `--`, joins with one space, returns `""` for whitespace-only input. `format_arguments` wraps
an argument containing whitespace in `"` (an argument containing a literal `"` cannot round-trip — same as
upstream).

**Touchpad heuristic.** A non-zero delta is granular (touchpad) when `|delta| < 120` or `delta % 120 != 0`; a wheel
notch is touchpad only when it arrives `< 300 ms` after the last granular delta. State is per-thread. Deviation:
the clock is injectable (`is_touchpad_delta_at`) so the timeout is testable, and "no previous delta" is `None`
rather than `0` (upstream's `now - 0 < 300` is true during the first 300 ms of process uptime).

**Grouping.** `ListGrouping<K, V>` is a key + `Vec<V>` (snapshot from `GroupBy`, including empty buckets for the
alphabet index). `ObservableGroup<K, V>` is a key + `Rc<RefCell<BulkObservableCollection<V>>>`: `Clone` aliases the
collection and `PartialEq` is `Rc::ptr_eq`, reproducing C# class reference equality so `sync_observable_groups`
emits the minimal group-list events. `sync_observable_groups` reuses every existing group whose key is in the
reference, creates fresh groups for new keys, syncs the unified list by identity, then syncs each reused group's
items. Deviation: duplicate target keys collapse to the first group instead of throwing (`ToDictionary` upstream).
Upstream's generic `groupFactory` overload is unnecessary because one `ObservableGroup<K, V>` covers the
`ObservableAlbumGroup`/`ObservableArtistGroup`/`ObservableMediaGroup` types that P5-B3 aliases.

**Alphabet labels (deviation).** Upstream asks WinRT `CharacterGroupings` (CLDR collation, locale-dependent).
Without ICU the port hard-codes the en-US label set (`0-9`, `A`–`Z`, `…`) and folds ASCII plus a covered subset of
Latin-1/Latin Extended-A letters to their ASCII base; other scripts and symbols fall into `…`. Replace
`character_group_labels`/`character_group_label` if ICU collation is ever added.

**Other deviations.** `Humanizer::to_duration` emits a negative sign once (upstream's `TimeSpan.ToString` format
prepends a second `-`, producing `"--1:30"`). `GenreHelpers.MatchesGenre` compares with Unicode lowercase folding
rather than `CurrentCultureIgnoreCase` (identical for English tags). `DefaultLogging` is not ported:
`runtime::diagnostics::init_logging` (P1-B3) already owns logging. `DisplayRequestTracker` is P8 (ScreenSaver
inhibit), `VlcMediaExtensions` is P4-B3, `RendererWatcher` is P8, and the `Observable*Group` view-model types are
P5-B3 aliases.

### Playlists, recent & progress services (P3-B4)

The two services above the database layer. Both are `Send + Sync`, hold no message-bus subscription and are called
from the blocking pool; the SQL they drive is documented in `context/persistence.md` §4.

| Module | Contents |
|---|---|
| `services/playlist.rs` | `PlaylistService` trait (`save_playlist`, `load_playlist`, `list_playlists`, `delete_playlist`, `add_to_playlist`, `export_playlist_items`), `DefaultPlaylistService` (`Arc<dyn DatabaseService>` + `Arc<dyn PlaylistThumbnailService>`), `PlaylistServiceError` (`BlankPlaylistId`, `PlaylistNotFound`, `Database`, `Io`), `format_m3u8`, `ABOUT_BLANK`, `NEWLINE` |
| `services/progress_tracker.rs` | `PlaybackProgressTracker` (`update_progress`, `get_position`, `remove_position`, `clear_all`, `snapshot`, `save_to_disk`, `load_from_disk`, `is_loaded`, `last_updated`, `register_suspend_handler`), `CAPACITY = 64` |
| `crates/screenbox-core/tests/playlist_service.rs` | 17 tests: the 3 upstream `PlaylistServiceTests`, blank-id/empty-append/order/`from_media` parity/pass-through, and 8 export cases (golden format, `about:blank` skip, `-1` duration, banker's rounding, unescaped comma, header-only, UTF-8 without BOM and exactly one trailing newline, unwritable path) |
| `crates/screenbox-core/tests/progress_tracker.rs` | 27 tests: the 64-entry eviction, move-to-front only on a cache hit, the remove cache, `clear_all`, whole-table save/load round-trip, swallowed save/load failures, the 64-row load cap, and the suspend flush through `Lifecycle::suspend` |

**Why the tracker is a `Mutex` type, not a coordinator yet.** Upstream's `PlaybackProgressTracker` is registered as a
coordinator and subscribes to `SuspendingMessage` in its constructor. The port's `MessageBus` is thread-confined and
`Subscription` is `!Send`, so a subscription cannot live inside a `Send + Sync` struct that `AppServices` may hold.
The tracker therefore exposes `register_suspend_handler(&Arc<Self>, &Rc<MessageBus>) -> Subscription`, which the
composition root calls on the UI thread (P7-B1); the contributed `SuspendingTask` owns an `Arc` and runs anywhere.
`CORE_REGISTRATIONS` already lists `IPlaybackProgressTracker` as a core coordinator slot.

**Import is deferred.** `ImportPlaylistItemsAsync` is `IQueueService.ParseQueueAsync`, and `QueueService` is P4-B6.
The equivalent result is `MediaSourceFactory::create(path)` → `M3uPlaylistMediaSource::expand`, so P7-B5 can build
the import without a seam in this service.

**Export path rewriting.** A rooted drive path becomes `file:///C:/...` and a UNC path `file://server/share/...`
(what `new Uri(path).AbsoluteUri` yields); everything else is written verbatim. Byte-for-byte UTF-8, no BOM, `\n`
terminators.

### Local-library search (P3-B5) — phase 3 complete

`SearchService` is stateless: it reads the current `LibraryContext`/`PlaylistsContext` snapshots on every call, so
there is nothing to subscribe to and no cache to invalidate. The port keeps that shape and puts the algorithm in
`screenbox-media` (the crate `CORE_REGISTRATIONS` assigns to `ISearchService`) as pure functions, because generic
entity types cannot be `dyn` and nothing needs a trait object.

| Module | Contents |
|---|---|
| `screenbox-core/src/models/library.rs` | `Named` trait (`fn name(&self) -> &str`) next to `Located`; the concrete view models implement it in P5-B3 |
| `crates/screenbox-media/src/search/mod.rs` | `search_local_library`, `search_library` (snapshot form), `get_suggestions`, `suggestions_for_library`, `Query` (prepared query), `find_ignore_case`, `get_ranking`, `rank_with_query`, `MAX_SUGGESTIONS_PER_CATEGORY = 6`, `MAX_TOTAL_SUGGESTIONS = 10`, `INDEX_WEIGHT_FACTOR = 0.1` |
| `crates/screenbox-media/tests/search.rs` | 30 tests: matching, char-index ranking, stable ties, all five categories, empty query, no cap, the 6/10 suggestion caps, `None` fallback, space-in-query branch, word-rank formula, category-order tie-break, non-ASCII folding and `Query` reuse |
| `crates/screenbox-media/examples/search_bench.rs` | 50k-song throughput benchmark (ASCII and non-ASCII), numbers in `context/performance.md` |

**Matching is name-only.** All five categories compare the query against `Name` (`MediaViewModel.Name`,
`AlbumViewModel.Name`, …) with a case-insensitive substring test, rank by match index and keep library order on
ties. Tags, paths and composers are not searched. `SearchResult` has **no cap** and no empty-query guard; the
callers trim first. `GetSuggestions` caps at 6 per category and 10 total, and returns one `None` row carrying the
trimmed query when nothing matches.

**Two documented deviations.** Case-insensitivity is Unicode lowercase folding, not .NET's culture-aware
comparison (Turkish dotless `ı`, `ß`/`SS` differ; English is identical) — the same deviation already recorded for
`LocationIndex` and `helpers::genre`. Album/artist tie order follows `BTreeMap` key order rather than
`Dictionary.Values` insertion order, which only affects *equal-rank* entries because the sort is stable.

**No index.** A single linear scan meets the 16 ms / 50k-song budget (p95 7.8 ms ASCII, 10.0 ms non-ASCII), so the
port builds no prebuilt lowercase index. `Query` folds the query once and prefilters non-ASCII names on their first
character before collecting chars.

**Phase 3 is complete.** P3-B1 through P3-B5 are done; the next batch is P4-B1 (libvlc FFI and safe bindings).

### Library scanning & library state (P5-B1) — phase 5 in progress

Upstream's library is built on Windows StorageLibrary: `StorageLibrary.Folders` is the folder list,
`StorageFileQueryResult` pages the files, `StorageLibraryChangeTracker` says what changed, and
`LibraryService.FetchMusicAsync` assembles `MusicLibrary`/`VideosLibrary`. None of that exists on Linux, so the port
splits the pipeline along the crate boundary and keeps the assembly half where it can be tested without a filesystem.

| Module | Contents |
|---|---|
| `crates/screenbox-core/src/library/records.rs` | `LibrarySongRecord`, `LibraryVideoRecord` (cache-row shaped, `unprobed` constructors) |
| `crates/screenbox-core/src/library/scanner.rs` | `LibraryScanRequest` (`use_cache`, `changed_paths`, `deep()`), `MusicScanSnapshot`/`VideoScanSnapshot` (`from_cache`, `probed`, `errors`), `LibraryScanService` + `LibraryWatcher`/`LibraryWatchGuard` traits, `LibraryError`/`LibraryScanError`, `NoopLibraryWatcher`, `ScanProgress` |
| `crates/screenbox-core/src/library/entities.rs` | `LibraryMediaEntity` (`Located + Named`), `LibraryAlbum<S>`, `LibraryArtist<S>`, `LibraryEntityFactory` |
| `crates/screenbox-core/src/library/grouping.rs` | `album_key`, `artist_key`, `split_artist_names`, `album_display_artist`, `extract_genres`, `AlbumGrouping<S>`, `ArtistGrouping<S>`, `song_identity` |
| `crates/screenbox-core/src/library/service.rs` | `LibraryService<F>` (records → entities → `FactoryMusicLibrary<F>`/`FactoryVideosLibrary<F>`), cache-row builders |
| `crates/screenbox-core/src/library/folders.rs` | `LibraryFolderKind`, `LibraryFolders`, `LibraryFoldersStorage`, `LibraryHandle` (the `StorageLibrary` stand-in), `MemoryLibraryFolders` |
| `crates/screenbox-core/src/library/coordinator.rs` | `LibraryCoordinator<F>`, `LibraryState<F>`, `MusicFetchJob`/`VideoFetchJob`, `MusicFetchOutcome`/`VideoFetchOutcome`, `FetchReport`, `REFRESH_DEBOUNCE`, bus wiring |
| `crates/screenbox-media/src/library/scanner.rs` | `FsLibraryScanner` (walk + probe + cache round-trip), `walk_folders`, `PROBE_BATCH = 50`, record conversion |
| `crates/screenbox-media/src/library/folders.rs` | `JsonLibraryFolders` (`library.json`), `library_folders_path` |
| `crates/screenbox-media/src/library/watcher.rs` | `NotifyLibraryWatcher` (`notify` 8, recursive, extension-filtered), `LibraryWatchers` |

**Configured folders are a JSON document, not a table.** `library_folders` in SQLite is the *cache's* copy of the
folder list and `save_music_cache`/`save_video_cache` replace it wholesale (ADR-0001), so it cannot hold user
configuration. The user's folders live in `$XDG_CONFIG_HOME/screenbox/library.json`
(`{"music":["/abs"],"videos":["/abs"]}`), written atomically (temp + fsync + rename + directory fsync) and
quarantined to `library.json.corrupt` when unreadable, exactly like `settings.json`. No schema change and no new
settings key, so the six-table golden test and the 35-key `ALL_SETTINGS` parity table stay untouched.

**First run is empty.** Upstream starts with the OS Music/Videos libraries; the port starts with no folders, so
`MusicLibrary::is_empty` holds and no scan runs until the user adds one. The "Add folder" picker opens at the XDG
directory. Automatically adopting `XDG_MUSIC_DIR` would index a directory the user never chose.

**`UseIndexer` means cache-trust vs deep rescan.** There is no Windows Search indexer to consult. With
`UseIndexer = true` a valid cache (folder list unchanged) is trusted and validated by comparing its path set against
the directory listing — additions and removals are caught, tags are not re-read. With `UseIndexer = false` every
file is probed. The change-tracker path is replaced by that path-set comparison plus the watcher's changed-path
list, which forces a re-probe of exactly those records.

**Documented deviation — in-place edits without an event.** A file whose *contents* changed while no watcher event
arrived (watcher disabled, inotify overflow, or a tool that preserves the path) keeps its cached tags until a deep
rescan. Upstream's change tracker reports the modification. The cache schema has no mtime column and it is
golden-tested, so closing the gap means a schema change, deferred to a later batch rather than smuggled in here.

**`SearchRemovableStorage` composes to `false`.** Upstream's removable-storage scan runs only when
`SearchRemovableStorage && SystemInformation.IsXbox`; `is_xbox()` is always `false` on Linux, so the composed value
is always `false`. The setting stays visible for parity, the coordinator still subscribes to its changes, and the
removable scan and portable-device watcher are not ported. Mounts under `/run/media/$USER` are ordinary folders the
user can add.

**The coordinator is a three-step pump, not an async task.** `begin_music_fetch` (UI thread: cancel the previous
fetch, set `IsLoadingMusic`, build the request and a `Send` job) → `MusicFetchJob::run` (blocking pool: scan, push
record batches over `mpsc`) → `apply_music_fetch` (UI thread: build the snapshot, swap it in, clear the flag).
`drain()` is the UI-thread pump: it folds watcher paths in, arms the 1 s debounce (`REFRESH_DEBOUNCE`), polls the
timer queue, applies intermediate snapshots and reports which fetches are due. Nothing blocks and no context is
written off the UI thread — the same rule the play queue follows for libvlc callbacks (ADR-0003). A superseded
fetch leaves `IsLoadingMusic` set because its successor already set it, which is upstream's `finally` rule.

**Grouping rules are ported exactly.** Album key `"{trim(lower(album))};{trim(lower(album_artist))}"` with an empty
album name mapping to the unknown album; `Year ??=` on an existing album; the earliest non-default `DateAdded`
wins; artist keys are trimmed lowercase, split on `,`/`;`, with upstream's single-name-prepend special case; genres
are split, de-duplicated case-insensitively (first spelling wins) and sorted lowercase-then-original. Songs map to
albums and artists by `Arc` pointer identity (`song_identity`), which is upstream's reference-keyed dictionary.

**Entity types are traits because snapshots are generic.** `MusicLibrary<S, A, R>` cannot name the entity types the
scanner produces, so `LibraryEntityFactory` is the seam: the coordinator owns a concrete factory, the pipeline is
generic over it, and `AlbumGrouping`/`ArtistGrouping` work through the `LibraryMediaEntity`/`LibraryAlbum`/
`LibraryArtist` traits. P5-B3 supplies `MediaViewModel`/`AlbumViewModel`/`ArtistViewModel`; every trait bound is
`Send + Sync + 'static` so a fetch job can run on a worker and hand its snapshot to the UI thread.

**Watchers report paths, the coordinator debounces.** `notify` runs its own thread and delivers through an
`mpsc::Sender`, filtered to the library's supported extensions, so a `.txt` write never wakes the coordinator.
Debouncing lives in the coordinator because the timer must tick on the UI thread; coalescing in both places would
add latency. A watcher that cannot be created is logged and non-fatal — the next fetch is a full path-set comparison
anyway.

**Scanning rules (verified by the media tests):** folders are walked depth-first in sorted name order (readdir order
is not stable across filesystems); hidden names, `lost+found` and trash directories are skipped; symlinks are
followed with a canonical visited set so a self-referencing link cannot loop; an unreadable or missing folder becomes
one `LibraryScanError` and the walk continues; progress is reported every `PROBE_BATCH = 50` probed files and never
on a pure cache hit.

### Recent media tracking (P5-B2) — phase 5 in progress

`crates/screenbox-core/src/coordinators/recent.rs` ports upstream `RecentMediaCoordinator`: load/persist up to 100
recent origins through `DatabaseService`, hydrate each row against live library/playlist state (or placeholders),
record each `QueueSessionStartedMessage` using `QueueOrigin::entry_id()` as the dedupe key, and publish an
immutable snapshot to `RecentContext`.

**The coordinator owns the context and is generic over a card-type factory seam.** `RecentMediaCoordinator<F:
RecentItemFactory>` owns `RecentContext<dyn RecentItem<F::Media>>` (`context()`/`context_mut()`), plus the
settings, shared `PlaylistsContext<Arc<F::Playlist>>`, `Arc<dyn DatabaseService>`, factory and `now()` clock.
`RecentContext<I>` is `?Sized` so it stores trait-object cards. `RecentItem<M>: Named + 'static` exposes
`kind()`, `media()`, `token()` and `set_token()` (interior mutability, because the collection token is refreshed
through a shared `Arc`); `RecentMedia` exposes `details_loaded()` and `RecentPlaylist: Named` exposes `id()`.
`RecentItemFactory` names the media/song/album/artist/playlist types, supplies the live-lookup and constructor
primitives, and provides the shared `resolve()` and `hydrate()` algorithms. P5-B3 implements the factory for the
real view models.

**Loading is a generation-guarded three-step pump.** `begin_load(force)` gates on `General/ShowRecent`, coalesces
when `!force` and a load is in flight or the list is loaded, and otherwise starts a numbered generation (setting an
in-flight marker). `RecentLoadJob::run(self)` performs the synchronous DB read and is `Send` so the app can run it
on its blocking pool. `apply_load(outcome)` discards stale generations, clears the marker, logs DB errors leaving
the state (and `is_loaded`) unchanged so a later call retries, then hydrates rows, dedupes by item `Arc` pointer
identity, caps at `MAX_RECENT_ITEMS = 100`, swaps the snapshot, sets `is_loaded = true` and publishes. A job dropped
without running clears its marker via compare-exchange. `load(force)` is the synchronous begin+run+apply
convenience. The coordinator is UI-thread-only and holds no lock across messenger dispatch, so a background load
outcome and a recording call can never interleave a partial list.

**Recording mirrors upstream's order, with explicit failure semantics.** `record_session_started(origin, media,
replaced_entry_id)` checks `ShowRecent`; for individually tracked origins it requires `media` and converts the
origin via `single_media_origin`; it ensures the list is loaded with `load(true)` when `!is_loaded || in_flight !=
0` (a fresh sync read supersedes an in-flight background job); checks `ShowRecent` again; computes `entry_id` and
normalizes `replaced_entry_id` (non-empty and different from `entry_id`); resolves the card **before** mutating the
list, and if resolution fails returns `false` leaving state, snapshot and DB untouched. It removes the replaced id
and any existing id, promotes an existing card (replacing a `SingleMedia` wrapper when the live media pointer
differs; refreshing a `MediaCollection` token when non-empty), or inserts the new card at index 0, truncates to 100,
publishes, upserts the `RecentEntryDto` with `last_played = now()` and `media_record = None`, and then calls
`load_details` for a single-media card whose media is not loaded. `remove(item)` matches by `Arc::ptr_eq`, publishes
if removed and deletes the DB row. `clear()` bumps the generation, clears any in-flight marker and queued playlist
changes, empties the list, sets `is_loaded = true`, publishes and clears the DB.

**Hydration and deferred relinking.** A persisted single-media entry reuses its existing card when
`find_music_song(location)` returns the same live media pointer, or wraps the newly found live song; otherwise it
hydrates through `media_from_entry` (path/URI plus optional `media_record`, title fallback) and wraps that. A
media-collection entry with an empty source id resolves to `None`; otherwise it reuses the existing card (refreshing
its token when non-empty) or creates one. Playlist, album and artist entries resolve to a live lookup when present and
otherwise build fresh placeholders (never reusing an old placeholder as live). On music library changes,
`handle_music_library_changed()` ignores the notification while the factory reports loading music, marks
`is_loaded = false` when `ShowRecent` is disabled (so re-enabling reloads), ignores it when not loaded, and
otherwise force-reloads. Playlist collection changes are observed on `PlaylistsContext`: `Remove` deletes matching
playlist cards, `Replace` with the same id swaps the live `Arc` card, and a different id removes the old playlist's
entries. The listener applies changes immediately through a `Weak` reference when possible and otherwise queues them
for `drain()`, which returns `RecentDrainReport { playlist_changes, removed, refreshed }`. `subscribe(this, bus)`
wires `QueueSessionStartedMessage`, `PropertyChangedMessage<MusicLibrary<...>>` and the playlist collection
listener, returning a guard that unregisters all of them on `unsubscribe()` or drop.

**Linux deviations.** WinRT MRU / `FutureAccessList` tokens do not exist: the persisted token is the origin token
for container entries and normally `None` for single-media entries, and hydrating a single-media card never sets a
token; file hydration is path/URI-only, and `MostRecentlyUsedList.Clear()` is absent. `PlaylistsContext` stores
shared `Arc` playlist handles and `Named::name` returns `&str`, so a rename is observed as a same-id
`CollectionChange::Replace` rather than in-place name mutation. The coordinator has no internal lock (upstream's
`Lock`); it relies on UI-thread ownership plus immutable snapshot swaps, and the blocking-pool job API is optional.

**Verified.** `crates/screenbox-core/tests/recent_media_coordinator.rs` has 31 tests covering the upstream scenario
matrix (one album entry across replayed tracks, per-item origins, deferred URL upgrade replacing the original track,
album/artist placeholders and playlist lookups, restart relink, ShowRecent disable/enable, prune at 100, library
change during loading/disabled, force reload reuse/upgrades, snapshot atomicity) plus DB failure/retry, load
coalescing/stale/drop, clear-in-flight, playlist rename/delete and queued drain, bus wiring/unsubscribe and
off-thread job execution. Full workspace gate: 1128 passed, 0 failed, 3 ignored.

**Phase 5 is complete.** P5-B1, P5-B2 and P5-B3 are done; the next batch is P6-B1
(design tokens, typography, icons & theme).

## P5-B3 view models (canonical entities, containers, pages)

**Canonical entity (ADR-0004).** `MediaViewModel` is the one shared entity: `Arc`-shared, **not `Clone`**,
`Send + Sync`, with interior mutability (atomics for the playback/availability flags; `RwLock` for album/artist
handles, options, date added, thumbnail and the loaded `MediaInfo`). It implements `Located`, `Named`,
`QueueMedia`, `LibraryMediaEntity<Album = AlbumViewModel, Artist = ArtistViewModel>` and `MediaRecordSource`.
Identity is the `Arc` pointer; every container and library snapshot holds a handle to the same entity. Upstream
property setters that raise `PropertyChanged` become plain setters here: the UI layer subscribes in P7 through the
message bus, not through per-property events.

**Containers.** `QueueItemViewModel<M>` keeps per-slot `IsMediaActive`/`IsPlaying` (never shared between two
slots wrapping the same media) and a container-only `Origin`. `PlaylistItemViewModel` is a container over the
canonical media; its badges fall through to the media. `RecentMediaItemViewModel` has independent card badges,
updated by an external `bind_playback(bus, card)` subscription (only when the queue tracks items individually).
`MediaCollectionViewModel` is a path/token handle that resolves a live queue on play. `PlaylistViewModel` is a
durable, shareable playlist with a thumbnail state machine. `AlbumViewModel`/`ArtistViewModel` are pure
`Send + Sync` state (`LibraryAlbum`/`LibraryArtist`) with interior mutability; playback badges are bound
externally with `bind_playback`, and commands take `&MessageBus`.

**Factories.** `MediaViewModelFactory` deduplicates by normalized location against the live library snapshot
(case-insensitive; first match wins), creates a source for unknown locations, stamps expanded playlist entries with
their title and both tag-set durations, and builds collage items grouped by album key. `AlbumViewModelFactory`,
`ArtistViewModelFactory` and `StorageItemViewModelFactory` build the relational and folder entities.

**Pages and grouping.** `AlbumsPageViewModel`/`SongsPageViewModel` filter songs and containers by genre and
group by sort order: groups are synced in place below `SYNC_LIMIT = 5000` (identity by `Arc::ptr_eq`) and replaced
wholesale above it, a missing genre is cleared only after loading finishes, and a 5 s debounce refreshes while the
library is loading. `SelectionViewModel` implements the UWP `ItemIndexRange` algebra. `PropertyViewModel`
merges source tags with a buffered or temporary playback probe. `HomePageViewModel` drives recent cards through
the `RecentItem` seam. `helpers::grouping` provides `ObservableGroup`, `KeyedGroup` and the
`ObservableAlbumGroup`/`ObservableMediaGroup`/`ObservableArtistGroup`/`AlbumMediaGroup` aliases plus
`sync_keyed_groups`.

**Linux deviations.** Sources are path-based (`FileMediaSource` has no WinRT `StorageFile` cache); the core has
no async runtime, so upstream `async` methods are synchronous state machines with explicit resume hooks
(`resume_thumbnail`) driven by `TimerQueue`/`TestClock` in tests; the core does not decode images, so a
thumbnail is a handle carrying the encoded bytes and dimensions. `QueueService` resolves files and URIs through
`QueueMediaFactory` (`MediaViewModelFactory` → `MediaSourceFactory`), never building a `FileMediaSource` itself:
`get_or_create_file`/`get_or_create_uri` perform canonical library lookup (file URIs normalize to local paths) and
route `.m3u`/`.m3u8` (case-insensitive) to `M3uPlaylistMediaSource`; expanded entries are fresh handles stamped
with title and both durations by `create_expanded` (no library mutation). Direct file/URI resolution and
`try_create_queue` propagate `MediaSourceError`; collection resolution and neighboring-folder parsing map errors to
`None` without a silent file-source fallback. `QueueCoordinator` likewise expands via `create_expanded`.

**Deferred to P7 (UI-bound, no upstream unit tests).** `NotificationViewModel` (notification flyout state and
auto-dismiss timer), `VolumeViewModel` and `PlaybackSessionViewModel` (player/settings-bound page state). Their
pure state is thin and only meaningful with the UI wiring; the P7 batches own them.

**Verified.** Ported suites: `media_view_model` 11, `media_view_model_factory` 10 (including the 10k-entity
shared-identity bound), `media_collection_view_model` 6, `selection_view_model` 9,
`container_playback_state` 13, `albums_page_view_model` 8, `songs_page_view_model` 8, `property_view_model` 5,
`home_page_view_model` 9, `playlist_view_model` 13.

## 3. Files and tools for this area

- Source graph: `graphify query "<symbol/question>"`, `graphify explain "<symbol>"`, `graphify path "A" "B"` in
  `/home/zain/Projects/screenbox`.
- Upstream docs: `docs/PROJECT_STRUCTURE.md`, `docs/adr/README.md`, `AGENTS.md`, `CONTRIBUTING.md`,
  `docs/RECENT_MEDIA_TRACKING.md`.
- Update this file in each batch that finalizes a decision or changes crate structure; append batch entry to
  `batch-log.md`.

## P6-B4 — Shell, route stack, search and window service (added 2026-12-23)

### Crate split
- `screenbox-ui::shell` remains free of workspace-dependency edges (check-deps R2): `mod.rs` (`ShellState`,
  `shell_state()`, `display_mode()`, `minimal_overlay_full_width()`), `navigation.rs` (`ShellNavItem`, the static
  item table with i18n labels/access keys/tooltips/accelerator ids, cached `ShellNavModel`, pane/back access keys),
  `titlebar.rs` (`ShellTitleBar` wrapper over `widgets::command_bar::TitleBar`, `titlebar_rect`, `caption_order`),
  `transitions.rs` (motion constants + `transition_scale`/`titlebar_slide`/`player_slide`/`nav_label_opacity`),
  and `page_stack.rs` (`PageStack<R>`, `StackSnapshot<R>`, `NestedStateStore<R,S>`).
- `screenbox-app` (new lib modules, binary `shell`/`winit_host`):
  - `window.rs` — `WindowModeController` + exact `get_max_window_size`, `resize_window`, `compact_size` formulas and
    `WindowCommand` outputs (SetFullscreen/SetAlwaysOnTop/SetInnerSize/SetOuterPosition/SetMaximized/Minimize/
    SetCursorVisible). Pure, unit-tested; the winit host is the only executor.
  - `routes.rs` — `RouteId` (24 = 22 VM pages + Main + Player), `VmKind`, `RouteSpec` (title key, P7 owner,
    placeholder flag, static nav parent), `RouteParam` (`None`, `PlayFiles`, `NavigationMetadata`, `Search`,
    `Entity`), `RouteId::name/from_name/vm_kind/spec/top_nav/tabs/tab_parent/selected_nav`, `route_for_nav`,
    `title_for`. Unknown names resolve to `None`.
  - `page_stack.rs` — `Page` trait (`route`, `title`, `owner`, `is_placeholder`, `on_navigate`, `on_back`,
    `can_go_back`, `go_back`) + `PlaceholderPage` + `ContentFrame`: root `PageStack<RouteId>`, nested tab frame
    (`Music` = Songs/Albums/Artists, `Videos` = FolderView/AllVideos) snapshotted on leave via
    `NestedStateStore<RouteId, StackSnapshot<RouteId>>` and restored on return; `navigate` suppresses duplicates,
    `go_back`, `select_tab`, `navigate_child`, `nested_can_go_back`, `nested_go_back`, `snapshot`/`restore`.
  - `search_binding.rs` — `suggestion_icon` (`GlyphConverter.ToSearchSuggestionGlyph`), `accessible_name`
    (`ItemLabelHelper.FormatAccessibleSearchSuggestionName`), `to_suggestion`, `SuggestionTarget`,
    `suggestion_target`, `submit_query`, `submit_outcome`, `replace_in_place`, `closes_pane_on_submit`,
    `changed_by_user_input`.
  - `shell.rs` (binary module) — `Shell` state machine + egui rendering (`ShellOptions` test hooks, winit event
    adapter, `HostCommand` enum, markers, critical error, player placeholder states, minimal overlay buttons).
  - `winit_host.rs` (binary module) — custom winit 0.30 ApplicationHandler with egui-winit 0.38 + egui-wgpu 0.38
    `Painter`, AccessKit `UserEvent`, repaint scheduling, host command execution, marker/quit emission.
- `screenbox-app` dependency changes: added workspace deps `winit 0.30` (x11/wayland/rwh_06), `egui-winit 0.38`
  (accesskit/clipboard/x11/wayland), `pollster 1`; enabled `egui-wgpu`'s `winit` feature; `eframe` moved to
  dev-dependencies only (render_bench example). `probe.rs` removed. check-deps R2/R7 still hold
  (`ui` does not depend on core/media/db/vlc; only app composes `screenbox-ui`).
- `screenbox-core` `WindowContext::view_mode` remains the canonical view-mode state for P7 pages (P7-B1 wires the
  controller updates into the context/broadcast); P6-B4's `WindowModeController` owns the same enum values and is
  ready to drive it.

### Shell/navigation contract
- `Shell::navigate_to(route, param, source)` collapses a Visible player first (`MainPage.NavigateContent` sets
  `PlayerVisible=false` → Minimal/Hidden), navigates the root `ContentFrame`, updates `selected_nav` via
  `route.selected_nav(&param)`, closes overlay panes outside Expanded, emits `action name=navigate`.
- `Shell::go_back()` mirrors `MainPage.TryGoBack`: overlay pane (Compact/Minimal) → visible player (window mode
  exit or collapse) → nested frame → root frame; emits `action name=back handled=... stage=...`.
- `Shell::ui(ui)` renders Mica-like backdrop, the titlebar (`ShellTitleBar`, with the always-visible Back arrow in
  its leading 48 pt slot and Close-only caption) above overlays, NavigationView starting below the titlebar (y=48;
  toggle row first, then search, then items), content placeholder at `(inline_nav, 48)` (minimal closed: below the
  40 pt header row), mini bar when `PlayerVisibilityState::Minimal`, player overlay when `Visible`, critical error
  when set. Content/nav chrome uses the P6-B2 widgets; `NavigationOutcome.controls` reports every clickable rect for
  E2E `control` markers.
- Input path: `WindowEvent` → `Shell::on_window_event` → `dispatch` (registry + `InputContext`) → typed
  `InputAction` → shell state/window commands; consumed events are not passed to egui-winit. `InputContext` derives
  focus from egui's `text_edit_focused`, IME from winit IME events, dialog state from critical error, player flags
  from visibility/window mode and placeholder media session, nav/breadcrumb state from display mode.

### Documentation map
- `context/ui-design.md` §9: route table, nav item/icon/key table, breakpoints/titlebar, search behaviour, window
  mode + platform limitations, placeholders/owners, test hooks, markers, goldens.
- `context/testing-and-input.md`: P6-B4 E2E commands and evidence (appended).

### P6-B4 review corrections (2026-12-23)

- `ContentFrame` back stack now stores a parameter per root back entry; `ContentSnapshot` includes the current and
  back parameters; `go_back` re-runs `on_navigate` with the restored parameter so titles/selection survive Back.
  Same-route navigation with a different parameter pushes a fresh entry (`PageStack::navigate_new_entry`); identical
  route+param is suppressed; nav-item duplicate suppression lives in `Shell::navigate_item`.
- `Shell` keeps `controls_hidden`, `force_closed`, `last_layout_mode`, transition state and key-tip state; window
  controller clears saved bounds on external fullscreen loss and rejects non-finite resize inputs; host wires
  AccessKit initial/deactivation events and external fullscreen changes.
- `window::resize_window` rejects NaN/infinity/negative; `on_fullscreen_changed` clears saved bounds.
- `RouteId::nav_for_vm` maps only the seven top-level page view-models (others clear selection).
