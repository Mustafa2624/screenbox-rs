# Handoff Ledger — Phase 2: Media Sources, Filesystem, Metadata, Thumbnails & Helpers

Plan: `../plan/phase-02-media-sources-files-metadata.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P2-B1 | Media source contracts & implementations | IN_PROGRESS | — |
| P2-B2 | FilesService & Linux filesystem integration | PENDING | — |
| P2-B3 | Metadata probing & thumbnail extraction | PENDING | — |
| P2-B4 | Playlist thumbnails & subtitle services | PENDING | — |
| P2-B5 | Helpers, grouping & gesture math | PENDING | — |

---

## P2-B1 — Media source contracts & implementations

- **Status:** IN_PROGRESS (started 2026-12-17) · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b1---media-source-contracts--implementations

### What is being done
Port engine-neutral media-source traits (`IMediaSource`, file/URI/expandable/factory) and implementations including
M3U/M3U8 playlist expansion, using `Screenbox.Core/MediaSources/*` and `MediaSourceTests`.

### How it is being done
Planned tasks T2.1.1–T2.1.4: traits in core, file/URI normalization, m3u parsing rules, factory extension mapping,
ported tests.

### What should be done next
Active — see `CURRENT.md`. Audit the 10 upstream files under `Screenbox.Core/MediaSources/` and
`MediaSourceTests.cs` (318 lines, ~11 tests), port contracts + file/URI/m3u into `screenbox-core::media_source`,
run the ported tests, verify no OS/VLC deps in core, then update docs and promote P2-B2.

---

## P2-B2 — FilesService & Linux filesystem integration

- **Status:** PENDING · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b2---filesservice--linux-filesystem-integration

### What is being done
Replace WinRT storage tokens/MRU with path-based Linux storage (XDG dirs), port `IFilesService` (pickers, open folder/
file location, open with, frame capture folder), `FilesHelpers` extension table, and tests.

### How it is being done
Planned tasks T2.2.1–T2.2.5: XDG layout (`~/.local/share|config|cache/screenbox`), `SystemShell` trait + fake, portal/
rfd pickers, D-Bus FileManager1/xdg-open, token→path compatibility rule, ported `FilesServiceTests`.

### What should be done next
After P1-B3 + P2-B1: implement paths/types, extension classification test vs upstream, fake shell tests, record exact
extension list refs in context, promote P2-B3.

---

## P2-B3 — Metadata probing & thumbnail extraction

- **Status:** PENDING · **Plan:** ../plan/phase-02-media-sources-files-metadata.md#p2-b3---metadata-probing--thumbnail-extraction

### What is being done
Implement split metadata contracts (source probing vs playback metadata), tag/property probing (`lofty`/`symphonia`,
ffmpeg fallback only if decided), and on-demand thumbnails (embedded art, video frame extraction) without UI types.

### How it is being done
Planned tasks T2.3.1–T2.3.4 with fixture media matrix (mp3/flac/ogg/m4a/mp4/mkv/webm/corrupt), cancellation checks,
blocking pool execution, ported `StorageMetadataServiceTests`/`VlcMetadataServiceTests` pure parts, throughput RSS
baseline.

### What should be done next
After P2-B2: implement metadata + thumbnails, run fixture matrix tests + 1k probe benchmark, record throughput in
`context/performance.md`, promote P2-B4.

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
