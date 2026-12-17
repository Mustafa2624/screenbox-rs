# Phase 2 — Media Sources, Filesystem, Metadata, Thumbnails & Helpers

**Goal:** port the storage/media domain: engine-neutral media sources, Linux filesystem integration (replacing
WinRT storage tokens/MRU), metadata probing, thumbnails, playlist collages, subtitles, and pure helpers (including
gesture math). No UI, no libvlc playback (metadata probing may use libvlc via a trait implemented later, or tag
libraries/ffmpeg for now).

**Phase exit criteria:** all media-source and helper tests ported; fixture metadata/thumbnail/collage tests green;
Linux path/XDG behavior verified; helper test classes from upstream pass; no WinRT-style I/O in higher layers.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P2-B1 | Media source contracts & implementations | P1-B1 | DONE |
| P2-B2 | FilesService & Linux filesystem integration | P1-B3, P2-B1 | DONE |
| P2-B3 | Metadata probing & thumbnail extraction | P2-B2 | DONE |
| P2-B4 | Playlist thumbnails & subtitle services | P2-B3 | DONE |
| P2-B5 | Helpers, grouping & gesture math | P1-B1 | DONE |

---

## P2-B1 — Media source contracts & implementations

- **Status:** DONE (2026-12-17)
- **Depends on:** P1-B1
- **Source map:** `Screenbox.Core/MediaSources/*.cs` (10 files: `IMediaSource.cs`, `IFileMediaSource.cs`,
  `IUriMediaSource.cs`, `IExpandableMediaSource.cs`, `IMediaSourceFactory.cs`, `FileMediaSource.cs`,
  `UriMediaSource.cs`, `M3uPlaylistMediaSource.cs`, `ExpandedMediaItem.cs`, `MediaSourceFactory.cs`),
  `Screenbox.Core.Tests/MediaSources/MediaSourceTests.cs`.

### Tasks
1. **T2.1.1 Port contracts** — mirror properties/methods (`Location`, `Name`, `MediaType`, `IsFromLibrary`,
   `IsExpandable`, `ExpandAsync`-equivalent that works with an injectable file/subtitle reader, token/identity
   semantics). Make them engine-neutral traits; no libvlc types. Include `M3uPlaylistMediaSource` expand behavior:
   parse `.m3u`/`.m3u8` entries (local paths and URIs, relative paths, comments, `#EXTINF` names, BOM, CRLF) into
   child sources preserving container origin metadata (read `M3uPlaylistMediaSource.cs` exact rules).
2. **T2.1.2 Port implementations** — `FileMediaSource` (path-based; equality/hash semantics for dedupe),
   `UriMediaSource` (http/https/rtsp/etc., display name fallback), `ExpandedMediaItem`,
   `MediaSourceFactory` (`Create` from path/URI; extension→`MediaPlaybackType` using `FilesHelpers` rules:
   audio vs video extensions; unknown → video? verify source), `UpdateStorageFile` equivalent (path refresh).
3. **T2.1.3 Tests** — port `MediaSourceTests` (including token/path normalization, m3u parsing edge cases,
   equality). Add fixture m3u files from P0-B4.
4. **T2.1.4 Source-name/metadata conventions** — URL percent-decoding, Windows path input tolerance
   (convert `\`? only if upstream does), name extraction from path without extension, dotfiles hidden notes.

### Rust deliverables
- `crates/screenbox-core/src/media_source/{mod,file,uri,m3u,expanded,factory}.rs` (traits + pure logic;
  filesystem-dependent expansion helpers in `screenbox-media` if needed) + tests.

### Verification gate
- Ported `MediaSourceTests` pass; m3u fixture parsing matches expected child lists/names/origins.
- `scripts/check-deps.sh` green (core stays free of OS/VLC dependencies).

### Handoff & context updates
- `context/architecture.md`: media-source trait contract, path/URI normalization rules.
- `context/batch-log.md`: P2-B1 entry.
- `handoff/CURRENT.md`: promote P2-B2.

---

## P2-B2 — FilesService & Linux filesystem integration

- **Status:** DONE (2026-12-17)
- **Depends on:** P1-B3, P2-B1
- **Source map:** `Screenbox.Core/Services/{IFilesService,FilesService}.cs` (365 lines),
  `Screenbox.Core/Helpers/FilesHelpers.cs`, `Screenbox.Core/Services/ISettingsStorage.cs`,
  `Screenbox/Commands/{OpenInFileExplorerCommand,OpenWithCommand,OpenUrlCommand}.cs`,
  `Screenbox.Core/Common/ServiceHelpers.cs`, `Screenbox.Core.Tests/Services/FilesServiceTests.cs`.

### Tasks
1. **T2.2.1 Define Linux storage model & paths**
   - Replace WinRT `StorageFile`/`StorageFolder`/`FutureAccessList`/`MostRecentlyUsedList` with path-based
     `MediaFile`/`MediaFolder` value types; support directories, symlinks (canonicalize where needed), URI strings.
   - XDG dirs (overridable by env for tests): data `$XDG_DATA_HOME/screenbox` (default `~/.local/share/screenbox`),
     config `$XDG_CONFIG_HOME/screenbox` (`~/.config/screenbox`), cache `$XDG_CACHE_HOME/screenbox`
     (`~/.cache/screenbox`); DB at `<data>/screenbox.db`; playlist thumbnail cache at `<cache>/PlaylistThumbnails/`;
     frame capture folder default to XDG pictures (`XDG_PICTURES_DIR`/`~/Pictures`) or user-chosen path stored in
     settings (`General/FrameCaptureFolderToken` key reused for path).
2. **T2.2.2 Port `IFilesService` surface to Linux**
   - Map upstream methods (read full interface): `OpenFileLocationAsync(path/file)`, `OpenFolderAsync(folder)`,
     `SetFrameCaptureFolder(folder, previousToken)`, `AddToRecent` token equivalents, `TryGetFileFromTokenAsync`/
     `TryGetFolderFromTokenAsync` → path fallback (`ResolveFileAsync`), file pickers (open files/folders/multiple)
     via XDG portal (`ashpd`) or `rfd`; file drop handling; `FilesHelpers` extension→MediaPlaybackType table and
     `IsSupported` parity (must match upstream extension list exactly — test against manifest + helper source).
   - `OpenFileLocation`: D-Bus `org.freedesktop.FileManager1.ShowItems` if available, else `xdg-open` on parent dir;
     `OpenWith`: `xdg-open`/mime app list; honor failure gracefully (upstream returns without crash).
3. **T2.2.3 Storage tokens compatibility**
   - Upstream `recent_entries.token`/settings folder-token columns store opaque WinRT tokens. On Linux, persist the
     resolved path in the existing token/path field only where needed for schema compatibility; resolution is
     path-based and never requires tokens. Document exact mapping (P3-B2 must keep same columns).
4. **T2.2.4 Testability** — all OS-shell operations behind a `SystemShell` trait; fake for tests.
5. **T2.2.5 Tests** — port `FilesServiceTests` (adapted to Linux paths/temp dirs); test extension mapping and
   `IsSupported` exhaustively against upstream constants; frame capture folder store/restore; path normalization.

### Rust deliverables
- `crates/screenbox-media/src/files/{mod,paths,picker,shell,types}.rs`, `screenbox-core` traits (if service trait
  belongs in core per upstream), XDG path module with test overrides.

### Verification gate
- Ported `FilesServiceTests` pass with fake shell; real-file picker manual smoke (open file dialog returns path).
- Extension classification test enumerates every extension from upstream `FilesHelpers` and matches expected
  `MediaPlaybackType`.
- Data/config/cache dirs created correctly with env overrides under test.
- Manual injected-input scenario (when app shell exists): Ctrl+O opens picker (deferred full verification in E2E).

### Completion notes (2026-12-17)

- **Delivered:** `screenbox-core::models::{MediaFile, MediaFolder, StorageItem}`, `screenbox-core::services::FilesService`
  (+ `QueryOptions`, `PickerLocationId`, `SnapshotSource`, `FileServiceError`), `NeighboringFilesQuery` operations,
  `screenbox-media::files::{XdgDirs, DirectoryQuery, SystemShell/DesktopShell/FakeShell, FilePicker/RfdPicker/FakePicker,
  FsFilesService}`.
- **Tests:** 39 integration tests in `crates/screenbox-media/tests/files.rs`, including both upstream
  `FilesServiceTests` cases adapted to Linux and exhaustive extension classification. 37 unit tests in the media
  modules. Workspace total 410 tests.
- **Picker:** `rfd 0.18` (`xdg-portal` only; no GTK headers, no `wayland` surface). Real-dialog manual smoke is deferred
  to P7-B1, when the app has a window to pass as the portal parent; Ctrl+O E2E is deferred with it.
- **Deviation from plan text:** the plan listed `ashpd` as the alternative; `rfd` was chosen instead because its portal
  backend is synchronous (no async runtime in `screenbox-media`) and it already falls back to `zenity`.
- **Database name correction:** `screenbox-app` now resolves XDG through `screenbox_media::files::XdgDirs` and reports
  `<data>/screenbox.db`, matching upstream `DatabaseService.DbFileName` and `context/persistence.md`; the skeleton's
  `library.db` was wrong. The P0-B4 harness contract is unaffected (it only asserts the data-directory prefix).

### Handoff & context updates
- `context/architecture.md`: Linux path layout, token→path compatibility rule.
- `context/batch-log.md`: P2-B2 entry (exact extension list source line refs).
- `handoff/CURRENT.md`: promote P2-B3.

---

## P2-B3 — Metadata probing & thumbnail extraction

- **Status:** DONE (2026-12-17)
- **Depends on:** P2-B2
- **Source map:** `Screenbox.Core/Services/{ISourceMetadataService,StorageMetadataService}.cs` (207 lines),
  `Screenbox.Core/Services/IPlaybackMetadataService.cs` + `VlcMetadataService.cs` (99 lines),
  `Screenbox.Core/Models/{MediaInfo,MusicInfo,VideoInfo}.cs`, `Screenbox.Core/Helpers/MediaInfoExtensions.cs`,
  `Screenbox.Core.Tests/Services/{StorageMetadataServiceTests,VlcMetadataServiceTests}.cs`,
  `Screenbox.Core.Tests/Helpers/{TestMetadataService.cs,TestMediaPlayer.cs}`.

### Tasks
1. **T2.3.1 Split metadata contracts preserved (ADR-0002/0005)** — `SourceMetadataService` (file/tag probing) and
   `PlaybackMetadataService` (live playback item/VLC metadata, implemented in P4-B4) remain separate traits.
   Implement `SourceMetadataService::get_media_info(source, cancel)` for local files and URLs (URLs: no local tag
   probe; return basic info).
2. **T2.3.2 Tag/property probing with `lofty` + duration/info**
   - Music: title, artists/album artist/composers/genre/track/year/bitrate/duration, album, subtitles, producers,
     writers as available; fallback to filename when tags missing; match `StorageMetadataService` semantics.
   - Video: width/height/video bitrate/duration/year/title/etc. where container metadata exposes them; use
     `symphonia` or `ffprobe` fallback only if needed (decide in P0-B2; prefer pure Rust `lofty`/`symphonia` to
     avoid spawning processes for every file; record RSS/throughput).
   - Cancellation checks between files; no blocking UI; run on blocking pool.
3. **T2.3.3 Thumbnails (`MediaThumbnailService`)**
   - Port `IMediaThumbnailService` methods (read interface: album art from embedded tags, video frame thumbnail,
     source thumbnail, StorageItem thumbnails; check exact signatures). Embedded art via `lofty` picture; video frame
     via ffmpeg/libvlc snapshot abstraction (trait `VideoFrameExtractor`; ffmpeg implementation acceptable now,
     libvlc path can reuse `VlcMediaPlayer::TryTakeSnapshot` in P4). Output encoded bytes/decoded images as
     upstream expects; no UI types (`BitmapImage` replaced by image handle/bytes).
   - Decode aggressively only on demand; cache controlled by UI layer (bounded).
4. **T2.3.4 Tests** — port `StorageMetadataServiceTests`/`MediaThumbnailServiceTests` using fixture media from
   P0-B4 (verify exact tags from generated files, missing-tag fallbacks, invalid file returns null/empty without
   panic, cancellation). Throughput benchmark: probe 1,000 files recorded in `context/performance.md`.

### Rust deliverables
- `crates/screenbox-media/src/metadata/{mod,source,tags,video_props}.rs`,
  `crates/screenbox-media/src/thumbnails/{mod,embedded,video_frame,cache}.rs`, tests + fixtures.

### Verification gate
- Ported service tests pass; fixture matrix green (mp3/flac/ogg/m4a/mp4/mkv/webm + corrupt file).
- `/usr/bin/time -v` or bench script reports metadata throughput and peak RSS on 1k fixtures; record baseline.
- No `unsafe`, no UI/OS-shell dependencies inside `screenbox-media` metadata modules.

### Completion notes (2026-12-17)

- **Delivered:** `screenbox-core::services::{metadata,thumbnails}` (contracts, `MediaSummary`, `Thumbnail`,
  `ThumbnailFormat`, `PlaybackMetadataService` left for P4-B4); `screenbox-media::metadata::{tags,video_props,ebml,source}`
  (`StorageMetadataService`, `probe_file`); `screenbox-media::thumbnails::{embedded,video_frame,cache,FileThumbnailService}`.
- **Tests:** 14 fixture-matrix integration tests in `crates/screenbox-media/tests/metadata.rs` plus 102 lib tests
  (11 of them EBML scanner tests); tracked fixtures under `crates/screenbox-media/tests/fixtures/`.
- **Bench:** 1k-file probe at **≈4.8k files/s, 0.21 ms/file, 3.8 MB peak RSS** (`examples/probe_bench.rs`), recorded
  in `context/performance.md`.
- **Deviation from plan text:** `symphonia` was not added — `lofty` already reports every audio property the port
  needs. `matroska` was dropped in favour of a local panic-free EBML scanner (the crate `assert_eq!`s on IDs read from
  the file, which aborts under `panic = "abort"`). `ffmpeg` remains a subprocess for video thumbnails only; metadata
  probing spawns no process.
- **Deferred:** `PlaybackMetadataService` implementation (P4-B4), `libvlc_video_take_snapshot` behind
  `VideoFrameExtractor` (P4-B2), and wiring the services into `AppServices` (later composition-root batch).

### Handoff & context updates
- `context/architecture.md`: metadata/thumbnail service mapping, crate/lib choices.
- `context/batch-log.md`: P2-B3 entry (lofty/symphonia capabilities/limits discovered).
- `handoff/CURRENT.md`: promote P2-B4.

---

## P2-B4 — Playlist thumbnails & subtitle services

- **Status:** DONE (2026-12-17)
- **Completion notes:** `screenbox-core::services::{playlist_thumbnails,subtitles}`, `helpers::language`,
  `screenbox-media::playlist_thumbnails::{FilePlaylistThumbnailService, collage_layout, decode_slot, fit_to_slot,
  composite_collage, encode_jpeg}`, `screenbox-media::subtitles::{FileSubtitleService, subtitle_query,
  read_subtitle_folder}`; 18 tests (all 9 upstream + 9 port-specific). Exact slot geometry verified against
  `GetCollageLayout` (1 full bleed, 2 vertical halves, 3 = tall left + 2 right squares, 4 = quadrants). Two
  deviations: no regex dependency (forward-scan token match); fixed upstream's bug where the neighbouring-query fast
  path can never contain a subtitle. `PlaylistThumbnailItem` is now `Arc<dyn MediaSource>`. Full evidence in
  `context/batch-log.md` P2-B4 and `context/persistence.md` §3.
- **Depends on:** P2-B3
- **Source map:** `Screenbox.Core/Services/{PlaylistThumbnailService.cs (519 lines), ISubtitleService.cs,
  SubtitleService.cs (191 lines), IPlaylistThumbnailService.cs}`, `Screenbox.Core/Models/PlaylistThumbnailItem.cs`,
  `Screenbox.Core/Helpers/{LanguageHelper.cs, ChapterHelper.cs}`,
  tests: `PlaylistThumbnailServiceTests.cs`, `SubtitleServiceTests.cs`.

### Tasks
1. **T2.4.1 Port `PlaylistThumbnailService`**
   - Constants: 400×400 collage, max 4 artworks, MaxScanCount=32, JPEG quality 0.85, cache folder
     `PlaylistThumbnails/<playlistId>.jpg`. Layout slots (`CollageSlot` record): inspect source for exact slot
     geometry for 1/2/3/4 artworks and replicate pixel-exact placement/resizing (fit/crop semantics).
   - Atomic write (temp + rename), self-healing when missing/corrupt, `ReadThumbnailAsync`, `BuildAndCacheThumbnailAsync`,
     `DeleteThumbnailAsync`; concurrency/duplicate-build safety (mirror lock/semaphore behavior); cancel safety.
2. **T2.4.2 Port `SubtitleService`** — preferred subtitle index selection by language preferences
   (`FindPreferredSubtitleIndex`), subtitle file discovery next to media file (same basename `.srt/.ass/.ssa/.vtt/
   .sub`? match `FilesHelpers`/`SubtitleService` extensions), external subtitle loading; port `LanguageHelper`
   language-name matching/normalization as needed.
3. **T2.4.3 Tests** — port `PlaylistThumbnailServiceTests` (fixture images collages, dimensions/format, cache
   reuse/corruption recovery) and `SubtitleServiceTests` (language preference order, embedded vs external,
   file discovery, cancellation). Use fixture media and `image` crate for assertions.

### Rust deliverables
- `crates/screenbox-media/src/playlist_thumbnails.rs`, `subtitles.rs`, `languages.rs`, cache dir wiring;
  tests and golden fixture JPEG/PNG expecteds under `tests/fixtures/golden/` (or checksum-based assertions).

### Verification gate
- Ported tests pass; generated collage dimensions/bytes match expected layout (hash or per-pixel sample checks);
  corruption/missing cache self-heals; no full-library artwork decode (only up to 32 scanned in order).
- Subtitle preference test matrix passes for all upstream test cases.

### Handoff & context updates
- `context/persistence.md`: playlist thumbnail cache location/atomic-write rules.
- `context/batch-log.md`: P2-B4 entry (exact slot geometry discovered, subtitle extensions).
- `handoff/CURRENT.md`: promote P2-B5.

---

## P2-B5 — Helpers, grouping & gesture math

- **Status:** DONE (2026-12-17)
- **Completion notes:** `screenbox-core::helpers::{humanizer,chapter,genre,media_info_ext,args,touchpad,grouping,
  media_grouping,system_info}`; new models `ChapterCue`/`ChapterDescription` and `MediaInfo::merge_selective`. 70 new
  tests port all 11 `ChapterHelperTests`, 5 `GenreHelpersTests`, 2 `MediaInfoExtensionsTests`, 6 `TouchpadHelperTests`,
  5 `VlcArgumentHelperTests` and the `SyncObservableGroups` event-shape case, plus a 500-case argument round-trip
  corpus and touchpad timeout expiry. Deviations: Humanizer emits one sign; alphabet groups approximate CLDR with a
  hard-coded en-US set (no ICU); touchpad clock injectable; `DefaultLogging` not ported (P1-B3 owns logging). Full
  evidence in `context/batch-log.md` P2-B5 and `context/architecture.md` § "Helpers, grouping & gesture math (P2-B5)".
- **Depends on:** P1-B1 (collection grouping structures may also need P1-B2)
- **Source map:** `Screenbox.Core/Helpers/*` remaining files: `AlbumMediaGroup.cs`, `ChapterHelper.cs`,
  `CollectionExtensions.cs`, `DefaultLogging.cs`, `DisplayRequestTracker.cs`, `GenreHelpers.cs`, `Humanizer.cs`,
  `LanguageHelper.cs`, `ListGrouping.cs`, `MediaGroupingHelpers.cs`, `MediaInfoExtensions.cs`, `Observable*Group.cs`,
  `RendererWatcher.cs` (P8), `SystemInformation.cs`, `TouchpadHelper.cs`, `VlcArgumentHelper.cs`,
  `VlcMediaExtensions.cs`; tests: `ChapterHelperTests`, `CollectionExtensionsTests`, `GenreHelpersTests`,
  `MediaInfoExtensionsTests`, `TouchpadHelperTests`, `VlcArgumentHelperTests`.

### Tasks
1. **T2.5.1 Port pure helpers with exact behavior**
   - `Humanizer`: pluralized time/duration strings via i18n keys (e.g. "5 minutes ago"/duration formatting) — map
     to `screenbox-i18n` once keys ready (P0-B5); keep pure functions testable.
   - `ChapterHelper` (`Sanitize`, `FromVlcDescriptions`-equivalent), `GenreHelpers.SplitGenres`,
     `MediaInfoExtensions`, `SystemInformation` (hostname/device/platform info; Linux equivalents),
     `DefaultLogging` (tracing init helper), `LanguageHelper`.
   - `VlcArgumentHelper.ParseArguments/FormatArguments`: port tokenization/escaping exactly (used for media options
     `SetOptions` and global args in settings); test against upstream cases (quote handling, `:` option prefix).
   - `TouchpadHelper`: port gesture state machine/velocity/step math exactly (tests exist).
2. **T2.5.2 Grouping data structures** — `ListGrouping`, `AlbumMediaGroup`, `ObservableAlbumGroup`,
   `ObservableArtistGroup`, `ObservableMediaGroup`, `MediaGroupingHelpers`: generic group models with localized
   header keys, sorting helpers (`AlbumSortOrder`, `SongSortOrder` comparers: Title/Year/Artist/DateAdded etc. —
   inspect exact comparers in `MediaGroupingHelpers`/ViewModels), `CollectionExtensions` helpers.
3. **T2.5.3 Port helper tests** — all six helper test classes (plus any pure tests not needing WinRT) with identical
   expected values/culture-invariant behavior; note which upstream tests depend on culture strings and adapt via
   `screenbox-i18n` en-US.

### Rust deliverables
- `crates/screenbox-core/src/helpers/{humanizer,chapter,genre,language,grouping,media_info_ext,args,touchpad,system_info}.rs`,
  `screenbox-core::collections` group types, tests.

### Verification gate
- All ported helper tests green; `VlcArgumentHelper` round-trip fuzz test (random strings/quotes → parse → format);
  grouping/sort tests match upstream orderings; TouchpadHelper test vectors match.

### Handoff & context updates
- `context/batch-log.md`: P2-B5 entry; context/playback.md gets argument parsing rules.
- `handoff/phase-02.md`: phase complete; `handoff/CURRENT.md`: promote P3-B1.

### End Note
- Move to the next phase when phase 2 is compeleted. You don't need to ask to move to nth phase.
