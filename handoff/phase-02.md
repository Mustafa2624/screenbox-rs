# Handoff Ledger — Phase 2: Media Sources, Filesystem, Metadata, Thumbnails & Helpers

Plan: `../plan/phase-02-media-sources-files-metadata.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P2-B1 | Media source contracts & implementations | DONE | 2026-12-17 |
| P2-B2 | FilesService & Linux filesystem integration | DONE | 2026-12-17 |
| P2-B3 | Metadata probing & thumbnail extraction | DONE | 2026-12-17 |
| P2-B4 | Playlist thumbnails & subtitle services | PENDING | — |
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

- **Status:** PENDING · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b4---playlist-thumbnails--subtitle-services

### What is being done
Port `PlaylistThumbnailService` collage generation (400×400, up to 4 artworks, scan ≤ 32, JPEG 0.85, atomic cache
under `<cache>/PlaylistThumbnails/<id>.jpg`, self-heal) and `SubtitleService` preferred-language/+ sidecar discovery.

### How it is being done
Planned tasks T2.4.1–T2.4.3, using upstream source for exact `CollageSlot` geometry and subtitle extensions; ported
tests with fixture images/media.

### What should be done next
After P2-B3: implement both services, golden/checksum collage tests, subtitle preference matrix, update
`context/persistence.md` + batch log, promote P2-B5.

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
