# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-19
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P5-B1 — LibraryService & LibraryCoordinator**
**Plan:** `plan/phase-05-coordinators-collections.md#p5-b1---libraryservice--librarycoordinator`
**Previous work:** Phases 0–4 complete. P4-B1 `9957e54`, P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 `0cb0119`, P4-B5 `ebce087`, P4-B6 committed (see `git log`).
**This is the first batch of phase 5.**

---

## 1. What is being done

Port the library subsystem: `LibraryService` (SQLite-backed library-folder settings, TV/movie/video folder scan with
metadata cache invalidation, album/artist/song index for music) and `LibraryCoordinator` (the single writer of
`LibraryContext`, wiring `LibraryService` results into the observable collections and the navigation property
`IsLoading`). It is the first production consumer of the phase-4 queue (`QueueService` / `PlayQueueCoordinator`) and
sets up the canonical media entity types the collection ViewModels (P5-B3) will wrap.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.Core/Services/{ILibraryService.cs, LibraryService.cs (755 lines)}`
- `Screenbox.Core/Coordinators/{ILibraryCoordinator.cs, LibraryCoordinator.cs (332 lines)}`
- `Screenbox.Core/Contexts/LibraryContext.cs`, `Screenbox.Core/Contexts/Settings/LibrarySettingsContext.cs`
- `Screenbox.Core/Models/{MusicLibrary.cs, VideosLibrary.cs, MusicInfo.cs, VideoInfo.cs, MusicCacheRecordDto.cs,
  VideoCacheRecordDto.cs, RawCacheLoadResultDto.cs}`, `Screenbox.Core/Helpers/MediaGroupingHelpers.cs`,
  `AlbumMediaGroup.cs`
- Tests: `Screenbox.Core.Tests/Coordinators/LibraryCoordinatorTests.cs` (audit), library pieces referenced by
  `AlbumsPageViewModelTests.cs` / `SongsPageViewModelTests.cs`.

Dependencies already satisfied: P2-B2 (media models, files), P2-B3 (metadata service), P3-B2 (music database/index
records), P3-B3 (library folder settings), P4-B6 (`QueueService`, `PlayQueueCoordinator`).

## 2. Already in place (do not rewrite)

- **`screenbox-media`** (P2): media models (`MediaFile`, `MediaFolder`, `MediaSource`, `FileMediaSource`,
  `MetadataService`, `MediaInfo`), `FsFilesService`, `XdgDirs`, pickers.
- **`screenbox-db` / `screenbox-core::state`** (P3): SQLite connection layer, settings storage, music/media index
  records, `LibrarySettingsContext`, `PlaybackSettingsContext`, `GeneralSettingsContext`.
- **`screenbox-core::queue`** (P4-B6, `context/playback.md` §2f): `QueueService<M>` (`try_create_queue`,
  `try_parse_queue`, `parse_media`/`parse_file`/`parse_uri`, `try_resolve_collection_queue`,
  `is_playlist_origin_path`, `add_neighboring_files`, shuffle/restore/backup, `MAX_QUEUE_SIZE`),
  `PlayQueueCoordinator<M>` (single writer of `PlayQueueContext`, message wiring, deferred play, `drain()`),
  `PlayQueueContext`, `QueueItemViewModel<M>`, `MediaTransportControls` (Noop default; MPRIS2 in P8-B1).
- **`screenbox-core::playback`** (P4-B2/B3/B4): `MediaPlayer`, `PlaybackItem`, `PlayerService`,
  `PlaybackControlService` + `NeighboringQueueParser`, `PlayQueueBufferManager`, `media_buffer_indices`,
  `MediaPlayerEvent`/`EventListenerStore`, track/chapter models, dialogs.
- **`screenbox-core::state::contexts`**: `LibraryContext` (already has the observable collections
  `MusicLibrary`/`VideosLibrary`? audit in recon), `MediaViewModel` (P5-B3), `LibrarySettingsContext`.

## 3. What P5-B1 must do (plan summary — read the full plan section before coding)

- **T5.1.1 Filesystem library model & folder settings:** Linux replacement for UWP `StorageLibrary`/indexer queries —
  configured folder lists per media type in SQLite; `UseIndexer` semantics mapped to cache lookup; removable storage
  best-effort; defaults decision recorded in context.
- **T5.1.2 Port `LibraryService` scanning pipeline:**
  - Enumerate supported media files recursively (extension filter, hidden/system/temp/trash exclusions, symlink
    policy, permission errors collected).
  - Cache flow (`LoadLibraryCacheAsync` → fresh/stale resolution → batch scan with metadata probing on the blocking
    pool, bounded concurrency → progress snapshots → final immutable `MusicLibrary`/`VideosLibrary` → persist cache).
  - Cancellation checks between batches.
- **T5.1.3 Port `LibraryCoordinator`:** owns `LibraryContext` writes; receives library/folder update messages; runs
  `LibraryService` scans; publishes loading/error state; wires `LibrarySettingsContext` changes.
- **T5.1.4 Tests:** ported `LibraryService`/`LibraryCoordinator` tests using temp directories and fakes; scan parity
  snapshot on the fixture music/videos trees; cache round-trip; cancellation; folder add/remove; permission denies;
  no GUI.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline -p screenbox-core ...`.
- Display for libvlc tests: `unset WAYLAND_DISPLAY; DISPLAY=:5 WINIT_UNIX_BACKEND=x11` (headless Weston on `:5`).
- Gated real-libvlc tests only with `--features libvlc-tests` and `SCREENBOX_LIBVLC_DIR`:
  - VLC 3.0.24: `$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib`
  - Cone VLC 4.0.0-dev: `$HOME/.local/share/cone-player/usr/lib`
- Release builds with `codegen-units=1` + thin LTO take ~5 minutes cold; keep benchmarks in `--release`.
- **End Note in the plan:** stop after each batch when it completes — do not start P5-B2.

## 5. Facts worth not re-deriving

- **P4-B6 (full detail in `context/playback.md` §2f and `context/batch-log.md#p4-b6`):**
  - `PlayQueueCoordinator<M: QueueMedia>` over concrete `Slot<M> = QueueItemViewModel<M>`; slots keyed by
    `Arc::ptr_eq`, never media equality; same file twice = two independent slots with atomic badges.
  - `QueueMedia` requires `options() -> Vec<String>` and `set_options(&self, Vec<String>)` (media shared behind `Arc`);
    `MediaViewModel` (P5-B3) must implement it. `TestMedia` backs it with a `Mutex`.
  - Player events bridge over `std::sync::mpsc` (`subscribe_player_events` forwards only `MediaEnded`, `MediaFailed`,
    `PlaybackStateChanged`) and `drain()` applies them on the UI thread — no libvlc call from the callback thread.
  - `drain()` returns notices applied; replacing the player drops the old `PlayerEventQueue` first so stale events
    cannot advance the new queue.
  - Origin stamped once per session (in `try_parse_queue` after dropping the `start` handle, because `Arc::get_mut`
    needs uniqueness); survives shuffle/enqueue/removal; `BroadcastSessionStarted` dedupes on `(session_id, entry_id)`
    unless `replaced_entry_id` is set (placeholder expansion upgrade).
  - `UpdateMediaOptionsMessage`: keeps only `:option` tokens, no-ops when unchanged, replaces options in place and
    evicts buffered playback items for that media except the current slot.
  - `apply_queue_snapshot` diffs in place under 200 items else `replace_items`; `OnCollectionChanged` clears the
    session when empty and drops the neighboring query on manual edits.
  - Shuffle backup only for a non-empty, not-yet-shuffled session; restore replays and clears it; `update_shuffle_backup`
    keeps it in step; shuffle-off with no backup drops the flag.
  - Repeat-one seeks to zero (`on_end_reached`); repeat-all wraps to index 0 via `PlaybackControlService`;
    `previous()` restarts the current item when playing past 5 s.
  - Single-file `next` crosses to the neighboring file and rebuilds a new single-item queue carrying its own
    neighboring query (queue length stays 1).
  - `MediaTransportControls` is object-safe (`update_display(Option<TransportDisplay>)`, `set_playback_state`,
    `set_auto_repeat_mode`, `set_shuffle_enabled`, `clear`); `TransportDisplay { location, title, caption }`;
    `NoopTransportControls` default, MPRIS2 in P8-B1.
  - `MAX_QUEUE_SIZE = 10_000`; `DefaultQueueRandom` is a seeded xorshift (no `rand` dependency).
  - `PlayerContext<P: ?Sized>` holds `PlayerContext<dyn MediaPlayer>` in the coordinator.
- **P4-B5** (`context/playback.md` §2e): `vmem` BGRA primary, `xwindow` X11 fallback; volume 1.0=100%..2.0=200%;
  `DisplayRequestTracker` delivered but wired in P7-B10; `AudioDeviceWatcher` polling.
- **Crate boundaries:** only `screenbox-app` depends on `screenbox-vlc`/`screenbox-ui`; only `screenbox-vlc` contains
  `unsafe` and `libloading`; `screenbox-core`/`screenbox-ui`/`screenbox-app` are `#![forbid(unsafe_code)]`; run
  `scripts/check-deps.sh`.
- **Git:** signing unavailable → `git -c commit.gpgsign=false commit -F <msg-file>`.
- `tests/fixtures/` and `tests/e2e/out/` are regenerated/ignored; tracked fixtures live under
  `crates/*/tests/fixtures/`.