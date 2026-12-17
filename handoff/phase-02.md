# Handoff Ledger — Phase 2: Media Sources, Filesystem, Metadata, Thumbnails & Helpers

Plan: `../plan/phase-02-media-sources-files-metadata.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P2-B1 | Media source contracts & implementations | DONE | 2026-12-17 |
| P2-B2 | FilesService & Linux filesystem integration | DONE | 2026-12-17 |
| P2-B3 | Metadata probing & thumbnail extraction | DONE | 2026-12-17 |
| P2-B4 | Playlist thumbnails & subtitle services | DONE | 2026-12-17 |
| P2-B5 | Helpers, grouping & gesture math | PENDING | — |

---

## P2-B1 — Media source contracts & implementations

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b1---media-source-contracts--implementations

### What was done
Ported all 10 `Screenbox.Core/MediaSources/*.cs` files into `screenbox-core::media_source` (traits, `FileMediaSource`,
`UriMediaSource`, `M3uPlaylistMediaSource`, `ExpandedMediaItem`, `MediaSourceFactory`/`DefaultMediaSourceFactory`,
cross-platform path/URI helpers), moved the exact `FilesHelpers` tables + classification into `helpers::files`,
added `testing::MemoryPlaylistReader` and `screenbox-media::sources::FsPlaylistReader`, and added tracked m3u/hls
fixtures plus 22 core integration tests (8 upstream ports + edge cases) and 5 media filesystem tests. Details and
evidence are in `context/batch-log.md` P2-B1.

### What should be done next
None — promote P2-B2 (active in `CURRENT.md`). P2-B2 should reuse `helpers::files` (`media_type_for_file`,
`is_supported*`) and `media_source::path` helpers instead of duplicating tables or path parsing.

---

## P2-B2 — FilesService & Linux filesystem integration

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b2---filesservice--linux-filesystem-integration

### What was done
Replaced WinRT storage handles with path-based `MediaFile`/`MediaFolder`/`StorageItem` and ported the full
`IFilesService` surface as a synchronous `screenbox_core::services::FilesService` trait implemented by
`screenbox_media::files::FsFilesService`: XDG layout (`XdgDirs`), directory-backed `NeighboringFilesQuery`,
`rfd` XDG-portal pickers behind a `FilePicker` trait + `FakePicker`, `DesktopShell`/`FakeShell` (`FileManager1` via
`gdbus`, `xdg-open` fallback), token→path rule, frame-capture fallback chain, and snapshot saving behind a one-method
`SnapshotSource`. `screenbox-app` now resolves its directories through `XdgDirs` (DB is `<data>/screenbox.db`).
Details, decisions and evidence are in `context/batch-log.md` P2-B2 and `context/architecture.md`.

### What should be done next
None — promote P2-B3. P2-B3 should use `MediaFile::media_type`/`content_type`, `XdgDirs` and `screenbox-media::files`
for its directory layout; P2-B4 writes collages under `XdgDirs::playlist_thumbnails()`.

---

## P2-B3 — Metadata probing & thumbnail extraction

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b3---metadata-probing--thumbnail-extraction

### What was done
Added `screenbox-core::services::{metadata,thumbnails}` (split `SourceMetadataService` / `PlaybackMetadataService`
contracts, `MediaSummary`, `Thumbnail`/`ThumbnailFormat`) and implemented the file half in `screenbox-media`:
`metadata::{tags,video_props,ebml,source}` (`StorageMetadataService`, `probe_file`) and
`thumbnails::{embedded,video_frame,cache}` (`FileThumbnailService`, `FfmpegFrameExtractor`, `ThumbnailCache`).
Tracked fixture matrix + 14 integration tests + a 1k-file probe benchmark (≈4.8k files/s, 0.21 ms/file, 3.8 MB peak
RSS). Details in `context/batch-log.md` P2-B3 and `context/architecture.md` § "Metadata probing & thumbnails".

### Deviations from the plan
- `symphonia` was not added: `lofty 0.26` already reports every audio property needed.
- The `matroska` crate was replaced by a local panic-free EBML scanner — the crate asserts on IDs read from the file,
  which aborts the process under `panic = "abort"`.
- `mp4parse 0.17` is the ISO BMFF reader for video dimensions; ffmpeg stays a subprocess for video thumbnails only.

### What should be done next
None — promote P2-B4. P2-B4 reuses `FileThumbnailService`/`fit_image` for collage source images, `XdgDirs::
playlist_thumbnails()` for the cache and the same atomic write pattern as `ThumbnailCache`.

---

## P2-B4 — Playlist thumbnails & subtitle services

- **Status:** DONE (2026-12-17) · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b4---playlist-thumbnails--subtitle-services

### What was done
Added `screenbox-core::services::{playlist_thumbnails,subtitles}` contracts and helpers,
`screenbox-core::helpers::language` (the 183-entry ISO 639-2→1 table from `LanguageCodes.resw`, track-language
normalization, POSIX locale → BCP-47), and the implementations `screenbox_media::playlist_thumbnails`
(`FilePlaylistThumbnailService`: 400×400 collage, ≤4 artworks, scan ≤32, UniformToFill decode + centre crop, JPEG q85,
atomic temp+rename cache under `<cache>/PlaylistThumbnails/<id>.jpg`, delete-on-empty) and `screenbox_media::subtitles`
(`FileSubtitleService`: strict→fallback name matching, neighbouring-query fast path, preferred-language index). Ported
all 9 upstream service tests plus 9 port-specific cases. Details in `context/batch-log.md` P2-B4 and
`context/architecture.md` § "Playlist collages & subtitle discovery".

### Deviations from the plan
- No `regex` dependency for matching: the token skeleton is a forward scan (`skeleton_matches`) with identical
  semantics and no new dependency; `QueryOptions` reuses the P2-B2 `*` glob.
- `PlaylistThumbnailItem` changed from generic `Arc<S: Located>` to `Arc<dyn MediaSource>` (matching upstream
  `IMediaSource`); `PartialEq` is `Arc::ptr_eq` + group key.
- `SubtitleService::find_preferred_subtitle_index` takes `&[SubtitleLanguage<'_>]` (a borrowed tag/name pair) because
  `screenbox-core::playback::SubtitleTrack` arrives in P4-B2.
- **Upstream bug fixed:** a folder-opened video's queue query is over playable formats only, so upstream's
  neighbouring-query fast path never finds a subtitle and has no fallback. The port falls through to its own
  subtitle-filtered query on a miss.
- `GetPreferredLanguage` maps to `LC_ALL`/`LC_MESSAGES`/`LANG` (POSIX → BCP-47) rather than Windows'
  `GlobalizationPreferences`; `Windows.Globalization.Language` is approximated by a shape check + English name table.

### What should be done next
None — promote P2-B5. P2-B5 should reuse `helpers::language` (it owns `LanguageHelper`) and must not duplicate the
ISO 639 table.

---

## P2-B5 — Helpers, grouping & gesture math

- **Status:** PENDING · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b5---helpers-grouping--gesture-math

### What is being done
Port pure helpers (`Humanizer` via i18n keys, `ChapterHelper`, `GenreHelpers`, `MediaInfoExtensions`, `LanguageHelper`,
`VlcArgumentHelper`, `TouchpadHelper`, `SystemInformation`, grouping/sort structures).

### How it is being done
Planned tasks T2.5.1–T2.5.3, porting six helper test classes and `VlcArgumentHelper` round-trip fuzz; exact sort
comparers audited from `MediaGroupingHelpers`/VMs.

### What should be done next
After P1-B1 (grouping may also need P1-B2): port helpers + tests, verify argument round-trip fuzz and touchpad vectors;
Phase 2 complete → promote P3-B1.
