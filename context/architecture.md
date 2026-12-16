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

### Service registry (upstream counts verified from `ServiceHelpers.cs` audit)

- 31 ViewModels registered (transient except singletons such as `CommonViewModel`, `PlaybackSessionViewModel`,
  `VolumeViewModel` — confirm again in P1-B3), 12 Contexts (singleton), 6 Coordinators + buffer manager + progress
  tracker (singleton), 17 Services (singleton), 4 Factories. Target mirrors this as explicit `AppServices` builder
  (constructor injection, no reflection/global locator).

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

## 3. Files and tools for this area

- Source graph: `graphify query "<symbol/question>"`, `graphify explain "<symbol>"`, `graphify path "A" "B"` in
  `/home/zain/Projects/screenbox`.
- Upstream docs: `docs/PROJECT_STRUCTURE.md`, `docs/adr/README.md`, `AGENTS.md`, `CONTRIBUTING.md`,
  `docs/RECENT_MEDIA_TRACKING.md`.
- Update this file in each batch that finalizes a decision or changes crate structure; append batch entry to
  `batch-log.md`.
