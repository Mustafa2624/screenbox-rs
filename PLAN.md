# Screenbox → Linux (Rust) Port — Master Plan

> **Status:** Historical charter (planning complete 2026-12-16). Execution is governed by `ui_plan/` since 2026-12-23.
> **Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0).
> **Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities).
> **Goal:** a Linux-native Rust rewrite of Screenbox with the **same design**, **same architecture**, **same
> playback behavior**, and **equal-or-better performance and memory use**.
>
> **Update 2026-12-23:** all remaining work is scheduled in `ui_plan/` (the final plan). This document is the
> project charter; where it conflicts with `ui_plan/` or the user rules (UI acceptance, test evidence,
> Windows-only extras), `ui_plan/` wins.

---

## 1. Non-negotiables (Definition of Done for the whole port)

1. **Same design** — every page, dialog, flyout, control, visual state, theme (light/dark/system), animation,
   adaptive layout breakpoint, Fluent material, icon, tooltip, context menu, and keyboard accelerator from the
   upstream app exists in the port and matches upstream layout. Windows-only extras that do not contribute to the
   app (Xbox shell, Lively Wallpaper, taskbar integration) are **not ported** and are recorded as out-of-scope
   deviations; core platform features get Linux equivalents (XDG portals, D-Bus, MPRIS, Wayland/X11) per
   `ui_plan/LINUX-SPECIFIC.md`.
2. **Same design architecture** — MVVM with ViewModels ↔ Contexts ↔ Coordinators ↔ Services; engine-neutral
   playback contracts with libvlc isolated behind them; canonical `MediaViewModel`-equivalent entities plus thin
   container wrappers; typed messaging; the same persistence boundaries (cache vs durable).
3. **Same performance or better** — cold start, navigation, scrolling, seeking, and playback responsiveness meet
   `context/performance.md` budgets; UI stays 60 fps during playback and list scrolling.
4. **Low memory** — RSS/PSS budgets in `context/performance.md`; no per-frame allocations in steady playback; bounded
   thumbnail/art caches; virtualized collections; lazy metadata loading.
5. **Full parity test suite** — all 273 upstream Core tests (40 classes) have Rust equivalents; every UI flow has a
   scripted manual-input E2E scenario (input injection; visual observations reported in chat, no screenshot files);
   accessibility and keyboard-only checks pass. RTL/locale checks are limited to English (see the localization
   scope decision).
6. **Packagable on Linux** — builds with stable Rust, runs on Wayland and X11, installs with `.desktop` entries and
   file associations, MPRIS2 media controls, and an acceptable license (GPL-3.0, same as upstream).

---

## 2. Source system inventory (verified 2026-12-16)

| Area | Scale / Facts |
|---|---|
| Solution | `Screenbox` (UWP app), `Screenbox.Core` (business logic), `Screenbox.UI` (shared controls/themes), `Screenbox.VideoView`, `Screenbox.Lively`, `Screenbox.Core.Tests` |
| Code corpus | 538 code files (432 `.cs`, 69 `.xaml`); ~61k lines C#/XAML across app + core + tests + libs |
| Core | 251 `.cs` files: 49 ViewModels (8,761 lines), 43 Services (6,108), 6 Coordinators (2,248), 12 Contexts (647), 27 Models (1,004), 18 Playback (1,762), 33 Messages (703), 10 MediaSources (492), 22 Helpers (1,836), 15 Enums (223), 4 Factories (370) |
| App layer | 24 pages + 6 search pages (9,653 lines), 19 control pairs (6,535), 16 behaviors (1,598), 9 Flyouts/Dialogs, 7 styles (2,455), 7 commands, 8 converters |
| Playback | LibVLCSharp + LibVLC.UWP 3.0.24 (`VlcMediaPlayer` 595 lines, `PlayQueueCoordinator` 1,072 lines, `PlayQueueBufferManager` 178 lines) |
| Persistence | SQLite `screenbox.db`: 6 tables — cache: `library_folders`, `media_records`, `playback_progress`, `recent_entries`; durable: `playlists`, `playlist_items`; `PRAGMA user_version=1`; corrupt recovery |
| Localization | **English only** (scope decision 2026-12-16). `en-US` `.resw`: `Resources.resw` (346 keys), `KeyboardResources.resw` (109), `ManifestResources.resw` (51) → **506 keys**. Upstream ships 36 locale dirs (7 pending) and the extraction pipeline is locale-generic, so adding a language is a data drop, not a code change |
| Tests | 40 test classes, 273 `[Test]` methods (TUnit) in `Screenbox.Core.Tests`; unpackaged tests with fakes (`TestMediaPlayer`, `TestPlayerService`, `TestMetadataService`, `MemorySettingsStorage`) |
| Docs | `docs/PROJECT_STRUCTURE.md`, `docs/RECENT_MEDIA_TRACKING.md`, ADR-0001…0005, `.github/instructions/*` |
| License | GPL-3.0 |

The generated graph is the authoritative structural map: query it before porting any subsystem
(`graphify query "<question>"`, `graphify explain "<symbol>"`, `graphify path "A" "B"` from
`/home/zain/Projects/screenbox`).

---

## 3. Target Rust architecture (summary — full detail in `context/architecture.md`)

**Stack decision (recommended; gated by spike P0-B2):** Rust 2024 edition · `winit` (Wayland + X11) · `wgpu`
(GPU renderer) · `egui` immediate-mode UI with a custom **Fluent design system** layer in `screenbox-ui` ·
`libvlc` via a dedicated `screenbox-vlc` FFI crate for playback parity · `rusqlite` (bundled SQLite, WAL) ·
`tokio` (bounded async runtime for I/O & metadata) · `notify` (library watchers) · `serde`/`serde_json` ·
`zbus` (MPRIS2/Desktop integration) · `lofty`/`symphonia` for tag metadata (with libvlc metadata for live playback) ·
`ffmpeg` or libvlc snapshot for thumbnails. Alternatives evaluated in P0-B2: Slint, iced, GTK4/Relm4.

### Workspace layout

```
screenbox-rs/
  Cargo.toml                    # workspace, release profile (LTO, opt-level 3, strip)
  crates/
    screenbox-core/             # models, enums, messages, contexts, coordinators, view-model state, playback traits
    screenbox-media/            # media sources, files, metadata, thumbnails, subtitles, playlists, search helpers
    screenbox-db/               # SQLite layer: schema, cache, durable playlists, recent, progress, recovery
    screenbox-vlc/              # safe libvlc wrapper + IMediaPlayer impl, track lists, chapters, renderer discovery, vmem bridge
    screenbox-ui/               # Fluent design tokens, egui/wgpu primitives, components, input/accelerators, animations
    screenbox-i18n/             # generated strings/resources from .resw (active locales)
    screenbox-app/              # binary: winit shell, pages, view-models, wiring, platform integrations
  assets/                       # fonts, icons, visualizer assets (carried from upstream, license-checked)
  scripts/                      # input_inject.py, screenshot.sh, fixtures, benchmarks, CI
  tests/e2e/                    # scripted input-injection runs + assertion helpers
```

### Dependency rule (mirrors upstream, enforced by CI dependency check)

- `screenbox-core` has **no** UI, libvlc, SQLite, or OS-API dependency. Playback is traits only.
- `screenbox-vlc` implements `screenbox-core` playback traits; it is the **only** crate that links libvlc.
- `screenbox-db` implements persistence traits from `screenbox-core`; no ViewModel/UI types.
- `screenbox-media` implements storage/metadata/thumbnail/subtitle services; no UI types.
- `screenbox-app` ViewModels read/write Contexts via Coordinators/Services; no direct OS calls in ViewModels.
- `screenbox-ui` depends only on presentation types (tokens, egui/wgpu, screenbox-i18n); no business logic.

### Threading & lifecycle model (ADR-0003 equivalent)

- **UI thread:** winit event loop owns all UI state; `Dispatcher` channel executes **synchronous** updates only.
- **IO runtime:** bounded `tokio` multi-thread runtime (≤ min(4, cores)) for file/DB/metadata/network work;
  CPU/blocking work on `spawn_blocking` with a bounded pool; cancellation via `CancellationToken`.
- **libvlc callbacks:** native threads only enqueue typed events onto an app channel; **never** call libvlc
  synchronously from a callback (no Stop/Play/Replay inline). Replay is spawned off the callback.
- **Coordinators:** singleton owners of watchers/timers/subscriptions; `Drop` releases them.

### Data flow (preserved from upstream)

`Views` → `ViewModels` (state structs, commands) → `Messages/Contexts` → `Coordinators` → `Services` →
`screenbox-vlc` / `screenbox-db` / `screenbox-media`. Contexts are written only by services/coordinators and
observed by ViewModels; circular deps forbidden. 33 upstream message types map 1:1 to typed event enums/channels.

---

## 4. Feature-parity matrix (each row maps to batches in `plan/phase-*.md`)

| # | Feature / surface | Upstream source (primary) | Rust target | Batch(es) |
|---|---|---|---|---|
| 1 | App startup, DI wiring, file/URI activation, multi-instance | `App.xaml.cs`, `Program.cs` | `screenbox-app::main` | P0-B3, P7-B1, P8-B2 |
| 2 | Shell, NavigationView (9 items), content frame, 22 routes | `MainPage.xaml/.cs`, `NavigationService.cs` | `screenbox-app::shell` | P6-B4, P7-B1 |
| 3 | Home page + Recent cards (5 kinds, max 100) | `HomePage`, `HomePageViewModel`, `RecentMediaCoordinator` | `screenbox-app::pages::home` | P5-B2, P7-B2 |
| 4 | Video library: folders, all videos, folder/group views | `VideosPage`, `AllVideosPage`, `FolderViewPage`, `FolderListViewPage`, `LibraryService` | `screenbox-app::pages::videos` | P5-B1, P7-B3 |
| 5 | Music library: songs/albums/artists/details | `MusicPage`, `SongsPage`, `AlbumsPage`, `ArtistsPage`, `AlbumDetailsPage`, `ArtistDetailsPage`, `BaseMusicContentViewModel` | `screenbox-app::pages::music` | P5-B1/B3, P7-B4 |
| 6 | Playlists CRUD, items, collage thumbnails, export | `PlaylistsPage`, `PlaylistDetailsPage`, dialogs, `PlaylistService`, `PlaylistThumbnailService` | `screenbox-app::pages::playlists` | P2-B4, P3-B4, P7-B5 |
| 7 | Search: box, suggestions, 6 result pages | `SearchResultPage*`, `SearchService`, `AutoSuggestBox` | `screenbox-app::pages::search` | P3-B5, P7-B6 |
| 8 | Network: open URL, streams, login dialogs, cast | `NetworkPage`, `OpenUrlDialog`, `CastControl`, `CastService`, `RendererWatcher` | `screenbox-app::pages::network` | P4-B4, P7-B7, P8-B3/B4 |
| 9 | Play queue: page, panel/flyout, queue control, shuffle/repeat/origin | `PlayQueuePage`, `PlayQueuePanel`, `PlayQueueControl`, `PlayQueueCoordinator`, `QueueService`, `PlayQueueContext` | `screenbox-core::queue` | P4-B6, P7-B8 |
| 10 | Settings (5 categories, all toggles, relaunch-required) | `SettingsPage.xaml`, `SettingsPageViewModel`, 4 SettingsContexts | `screenbox-app::pages::settings` | P3-B3, P7-B9 |
| 11 | Player page & modes (normal, fullscreen, compact overlay, mini, audio-only, visualizer) | `PlayerPage`, `PlayerPageViewModel`, `PlayerElement`, `WindowService` | `screenbox-app::player` | P4-B5, P6-B4, P7-B10 |
| 12 | Player controls, seek bar, chapters, volume, speed, track picker, OSD | `PlayerControls`, `SeekBar`, `VolumeControl`, `CompositeTrackPicker`, `ChapterPicker`, `PlaybackSpeedControl`, `TimeDisplay` + VMs | `screenbox-app::player::controls` | P4-B3/B4, P7-B11 |
| 13 | Player menus/dialogs/actions: context menu, properties, aspect ratio, options, snapshot, subtitles, login | `MediaMenuFlyout`, `PropertiesDialog`, `SetOptionsDialog`, `VlcLoginDialog`, `ShowPropertiesCommand`, `OpenWithCommand`, `SetPlaybackOptionsCommand` | `screenbox-app::player::actions` | P7-B12 |
| 14 | Hotkeys / accelerators (global nav + player + window + selection) | XAML `KeyboardAccelerator` declarations, `KeyboardAcceleratorHelper`, `PlayerPageViewModel.Handle*Key`, `PlayerControlsViewModel` | `screenbox-ui::input` | P6-B3 |
| 15 | Gestures / touchpad (tap, swipe, slide, press-and-hold, hold-to-speed) | `PlayerElement.xaml.cs`, `TouchpadHelper`, `PlayerPageViewModel`, `PlaybackSettingsContext` | `screenbox-ui::input` | P2-B5, P6-B3, P7-B10 |
| 16 | Playback engine parity (VLC events, tracks, chapters, rates, delays, aspect, snapshot, frames, options) | `VlcMediaPlayer`, `VlcPlaybackItem`, `Vlc*TrackList`, `VlcChapterList`, `VlcDialogHandler`, `VlcArgumentHelper` | `screenbox-vlc` | P4-B1…B5 |
| 17 | Media metadata & thumbnails, subtitle discovery/preference | `StorageMetadataService`, `VlcMetadataService`, `MediaThumbnailService`, `SubtitleService`, `FilesHelpers` | `screenbox-media` | P2-B2/B3/B4 |
| 18 | SQLite caches, playlists, progress, recent, corruption recovery, legacy JSON import | `DatabaseService*.cs`, `CoreJsonContext` | `screenbox-db` | P3-B1/B2/B4 |
| 19 | Localization — **English only** (pipeline locale-generic) | `Strings/en-US/*.resw`, ReswPlus patterns | `screenbox-i18n` | P0-B5, P9-B4 |
| 20 | System media controls (Windows SMTC → MPRIS2), display sleep prevention | `SystemMediaTransportControlsService`, `DisplayRequestTracker` | `screenbox-app::platform` | P8-B1 |
| 21 | File associations, “open file location”, OS notifications, desktop integration | `FilesService`, `OpenInFileExplorerCommand`, `appxmanifest` | `screenbox-app::platform` | P8-B2 |
| 22 | Visualizer (Music Tunnel, native wgpu); Lively wallpaper hosting is **not ported** | `Assets/Visualizers/Music Tunnel`, `AudioVisualSelector` | `screenbox-app::visualizer` | U5-B6, U8-B5 |
| 23 | Performance & memory budgets, E2E injected-input suite, soak/fuzz | tests + new harness | `tests/e2e`, `scripts/` | P0-B4, P9-B2/B3/B4 |
| 24 | Packaging (.desktop, MIME, AUR/AppImage/Flatpak, libvlc bundling) | `Package.appxmanifest`, icons | `packaging/` | P10-B1 |

---

## 5. Recursive phase index

Each phase file is the complete recursive plan: phase → batches → tasks → steps, with explicit source files,
Rust deliverables, verification gates, and handoff/context updates. **Do not start a batch whose `Depends on`
is not `DONE`.**

| Phase | File | Batches | Outcome |
|---|---|---|---|
| P0 | `plan/phase-00-foundation-and-harness.md` | P0-B1…B5 | Graph, decisions/spikes, workspace, test/input/bench harness, i18n extraction |
| P1 | `plan/phase-01-core-runtime.md` | P1-B1…B3 | Domain models, reactive state/messaging, service registry & lifecycle |
| P2 | `plan/phase-02-media-sources-files-metadata.md` | P2-B1…B5 | Media sources, Linux files, metadata/thumbnails/subtitles, helpers |
| P3 | `plan/phase-03-persistence-settings-search.md` | P3-B1…B5 | SQLite layer + recovery, DTO/cache, settings, playlists/recent/progress, search |
| P4 | `plan/phase-04-playback-engine.md` | P4-B1…B6 | libvlc FFI, playback contracts, VlcMediaPlayer, services, video/audio bridge, play queue |
| P5 | `plan/phase-05-coordinators-collections.md` | P5-B1…B3 | Library/Recent coordinators, collection ViewModels & factories |
| P6 | `plan/phase-06-ui-foundation.md` | P6-B1…B4 | Fluent tokens/theme, egui component library, input/accelerators/gestures, shell/window modes |
| P7 | `plan/phase-07-pages-and-features.md` | P7-B1…B13 | Startup/shell, every page, player surface/controls/actions, visualizer |
| P8 | `plan/phase-08-platform-integration.md` | P8-B1…B4 | MPRIS2, desktop integration, network shares, casting |
| P9 | `plan/phase-09-verification-hardening.md` | P9-B1…B4 | Test-suite port, injected-input E2E, perf/memory, stability/accessibility/i18n |
| P10 | `plan/phase-10-packaging-release.md` | P10-B1…B2 | Release builds/packages, docs, migration notes, closeout |

Total: **54 batches** (see `BATCH_INDEX.md` for dependencies, outputs, status).

**Critical path (historical):** P0 → P1 → P2/P3 (parallel) → P4 → P5 → P6 → P7 → P8 → P9 → P10.
**Current path:** the delivered backend (P0–P5) + the remaining work scheduled in `ui_plan/` U0–U12
(see `ui_plan/MASTER-PLAN.md` and `ui_plan/COVERAGE-MAP.md`).

---

## 6. Performance & memory budgets (full protocol in `context/performance.md`)

Measured on the reference Linux machine (Hyprland/Wayland, x86_64). Record actuals per batch; regressions block merge.

| Metric | Budget |
|---|---|
| Cold start → Home first frame | ≤ 600 ms (warm ≤ 350 ms) |
| Idle RSS (Home, empty library) | ≤ 70 MB |
| Idle RSS after 10k-item library scan (home visible) | ≤ 130 MB |
| 1080p30 local playback RSS (incl. libvlc) | ≤ 220 MB |
| 4K playback RSS | ≤ 300 MB |
| UI frame time during playback / scroll | ≤ 16.7 ms p95 at 60 Hz |
| Steady-state playback heap allocations | ~0 per frame (no per-frame alloc in render path) |
| Seek input → visible OSD/seek change | ≤ 50 ms; local seek completion ≤ 250 ms |
| Library scan (10k files, warm cache) | ≥ 500 files/s, RSS growth bounded |
| Thumbnail-load list scroll (1k items) | ≥ 58 fps avg; thumbnails decoded only when visible |
| Empty/paused idle CPU | < 1% on one core, zero busy loops |

Design rules backing the budgets: single canonical media objects (`Arc`/slot store), thin container wrappers,
bounded LRU image/texture caches keyed by visible viewport, virtualized lists, lazy metadata, `smol_str`/`Arc<str>`
for hot strings, no per-frame `String`/`Vec` in paint code, reused video frame buffers, tokio pool bounded to
≤ 4 workers, release profile with LTO + `codegen-units=1` + `strip`, measured allocator choice (glibc vs
mimalloc) based on RSS data, no GC pauses (native).

---

## 7. Testing & manual-input strategy (detail in `context/testing-and-input.md`)

1. **Unit/contract tests** — port every upstream `Screenbox.Core.Tests` test class; fake player/service doubles
   first (`TestMediaPlayer` equivalent in `screenbox-core::testing`); snapshot tests for JSON DTOs, SQL schema,
   settings keys, localization keys, hotkey table.
2. **Integration tests** — real fixture media generated by `ffmpeg` (audio/video/subtitle/chapter/m3u); local HTTP
   stream fixture; SQLite corruption fixtures; library trees.
3. **Manual-input E2E** — `scripts/input_inject.py` (python ctypes → `libX11`/`libXtst` XTEST; no extra packages)
   sends real key/mouse events. No screenshot files are created for acceptance (user rule).
   Run the app under the X11/Xwayland backend (`WINIT_UNIX_BACKEND=x11`) so XTEST events land reliably; each UI
   batch defines concrete scenarios (key sequence → expected state assertion). For egui surfaces,
   interactive functional inspection is **MCP-first**: drive the running gallery/app through the `egui` MCP
   (`ui_attach`, `ui_widget_tree`, `ui_click`, `ui_press_key`, `ui_type_text`, `ui_wait_for`, …; the app must be built
   with eframe's `inspection` feature and run with `EGUI_INSPECTION=1`), reusing one instance instead of relaunching.
4. **Visual verification (chat)** — no screenshot files or visual goldens are created (user rule). Visual states
   are checked at fixed window sizes, light/dark and 100/200 %, English only (LTR), by driving the UI through
   MCP/tests and describing the observed result in chat; the user reviews and accepts the visuals. Interactions are
   proven by the widget tree/tests, never by the picture.
5. **Performance/memory harness** — `scripts/bench.py` samples `/proc/<pid>/status` (VmRSS/VmHWM), `smaps_rollup`
   (PSS), frame timings from app tracing, `perf stat`; baseline stored under `tests/baselines/`.

Environment inventory (verified 2026-12-16):
`rustc/cargo 1.100.1` · `ffmpeg` · `sqlite3 3.55.0` · `python3` · `node/npm` · `gcc/cmake` · `pkg-config` ·
`libXtst.so.6` + `libX11` (for injector) · `wmctrl` · `grim` · ImageMagick `import` · display `:0` (Xwayland) +
`wayland-1` (Hyprland) · `libvlc.so.12`/`libvlccore.so.9` (VLC 4.0.0-dev bundled in
`~/.local/share/cone-player/usr/lib`, no system libvlc/pkg-config) · `vlc` wrapper at `~/.local/bin/vlc` is Cone
Player · `mpv` · GTK4 4.24, SDL2 2.32, Qt6 present. Missing: `xdotool`, `ydotool`, `wtype`, `Xvfb`,
`python-xlib`, `pyautogui`.

---

## 8. Handoff & context protocol (schemas in `handoff/PROTOCOL.md`)

- **Batch scratchpad** — `Current batch/current_batch.md` (in `Current batch/`) is the live working file for the active batch, with four
  fixed sections: **i. Total Information**, **ii. Information about specific file**, **iii. Design/Approach**,
  **iv. Read counter**. Facts and decisions are written there as they are learned; every file read increments its
  counter for orientation only — **there is no read limit**; re-read any file whenever the notes are incomplete or
  wrong (rule owned by `handoff/PROTOCOL.md` § 3). The file is cleared at batch completion.
- **Handoff files** answer **what is being done, how it is being done, what should be done next**.
  `handoff/CURRENT.md` is the single live handoff for the active batch; each `handoff/phase-XX.md` keeps the
  per-phase ledger and completed-batch summary. Overwrite `CURRENT.md` at every handoff; never leave it stale.
- **Context files** hold **important verified facts extracted from each batch** (decisions, API contracts,
  source line references, measured numbers, pitfalls). `context/batch-log.md` gets one structured entry per batch;
  long-lived facts are promoted into the domain context files (`architecture.md`, `playback.md`, `persistence.md`,
  `ui-design.md`, `localization.md`, `testing-and-input.md`, `performance.md`).
- Every batch plan lists exactly what must be written into handoff and context before the batch can be marked DONE.

---

## 9. Top risks & mitigations

| Risk | Impact | Mitigation / gate |
|---|---|---|
| libvlc not available as system dev package on target | Playback blocker | P4-B1: probe `pkg-config libvlc`, env `LIBVLC_PATH`, and bundled libvlc (Cone’s `libvlc.so.12`); dynamic loading via `libloading` + documented runtime paths; Flatpak/AppImage bundles libvlc; spike early |
| Wayland video embedding latency/copy overhead | Perf/memory budget miss | P4-B5 benchmarks both libvlc vmem→wgpu texture and native window underlay (`xwindow`/Wayland vout); choose measured winner; keep fallback |
| Exact Fluent visual parity with non-WinUI toolkit | Design drift | P0-B2/P6-B1/B2: token extraction + MCP-driven state inspection; user visual review (no golden files); reuse repo icon fonts + open metric-compatible UI font; ADR before coding |
| egui accessibility & complex XAML controls | Usability gap | AccessKit integration, keyboard/focus/IME audit in P6-B2/P9-B4; if spike fails, fall back to Slint/GTK decision recorded in P0-B2 |
| Windows-only features (Lively, Xbox, WinRT tokens, SMTC) | Scope creep | Core services get Linux equivalents (MPRIS, portals, XDG); Windows-only extras are not ported and are recorded as out-of-scope deviations (`ui_plan/LINUX-SPECIFIC.md`) |
| UWP/WinRT file access model assumes sandbox tokens | Data-flow bugs | P2-B2 path-based model with XDG dirs; token column preserved for schema compatibility but Linux resolution is path-based |
| Performance regressions across batches | Slow drift | Budgets + baseline harness from P0-B4; P9-B3 is a hard gate; CI scripts compare baselines |
| Localization encoding/placeholder bugs (3 `.resw`, 506 en-US keys) | Missing strings / broken formatting | P0-B5 compile-time key enum + build-time parse (a malformed `.resw` fails the build) + placeholder/entity tests; `check-generated.py` catches drift |

---

## 10. Execution protocol (per batch)

1. Follow the guidance tree in `AGENTS.md`: read `context/CONTEXT.md`, `handoff/PROTOCOL.md`, `handoff/CURRENT.md`,
   then the active unit in `ui_plan/` (`ui_plan/README.md` → phase → contract).
2. Mark the unit `IN_PROGRESS` in `ui_plan/LEDGER.md` and its phase file; update `handoff/CURRENT.md`; reset
   `Current batch/current_batch.md` to its four empty headings.
3. **Reconnaissance is written down as it happens**: every fact goes into `Current batch/current_batch.md` § i/ii, every
   design decision into § iii, and every file read increments § iv for orientation only (no read limit).
4. Implement in dependency order given by the batch Tasks; reference upstream files with graphify when unsure.
5. Run the batch **Verification Gate** exactly (automated tests + injected-input manual scenarios + measurements).
6. Append facts to `context/batch-log.md`, promote durable facts to domain context files.
7. Update `handoff/phase-XX.md`, promote the next batch into `handoff/CURRENT.md`, flip statuses, and clear
   `Current batch/current_batch.md` back to its headings.
8. Commit with Conventional Commits; never batch-commit across gates.

A batch may be split into smaller PRs if needed, but its gate is required before any dependent batch starts.


## UI component rules

Active rules: `ui_plan/PROTOCOL.md` and the contracts in `ui_plan/contracts/`; resemblance is checked against the
`compare resemblance/` images. The legacy P6 summary was removed from the tree on 2026-12-23.
