# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-17
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P2-B2 — FilesService & Linux filesystem integration** (`IN_PROGRESS`)
**Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b2---filesservice--linux-filesystem-integration`
**Previous batches:** Phase 0 complete — P0-B1…P0-B5 DONE; **Phase 1 complete** — P1-B1, P1-B2, P1-B3 DONE;
Phase 2 started — **P2-B1 DONE** (2026-12-17), P2-B2 now active.

**Phase promotion (End Note):** P2-B1 is complete, so P2-B2 starts without asking. Dependencies are met:
P1-B3 (`DatabaseService`, `AppServices`, `Lifecycle`, `SettingsStorage`) and P2-B1 (`screenbox_core::media_source`,
`screenbox_core::helpers::files`, `screenbox_media::sources::FsPlaylistReader`).

---

## 1. What is being done

Port `Screenbox.Core/Services/{IFilesService,FilesService}.cs` (365 lines total), the remaining
`Screenbox.Core/Helpers/FilesHelpers.cs` storage-file surface, and `Screenbox.Core.Tests/Services/FilesServiceTests.cs`
(2 tests) to a path-based Linux storage model:

- **Storage model (T2.2.1):** path-based `MediaFile`/`MediaFolder` value types replacing WinRT `StorageFile`/
  `StorageFolder`/`FutureAccessList`/`MostRecentlyUsedList`; directories, symlinks (canonicalise where needed) and
  URI strings; XDG layout (env-overridable for tests):
  - data `$XDG_DATA_HOME/screenbox` (default `~/.local/share/screenbox`), DB `<data>/screenbox.db`
  - config `$XDG_CONFIG_HOME/screenbox` (default `~/.config/screenbox`)
  - cache `$XDG_CACHE_HOME/screenbox` (default `~/.cache/screenbox`), playlist thumbnails `<cache>/PlaylistThumbnails/`
  - frame capture default: XDG pictures (`XDG_PICTURES_DIR`/`~/Pictures`)/Screenbox, overridable via settings key
    `General/FrameCaptureFolderToken` (store path in the existing token field).
- **`IFilesService` port (T2.2.2):** `GetNeighboringFilesQueryAsync`, `GetNextFileAsync`, `GetPreviousFileAsync`
  (neighbouring supported files in the same folder), `GetSupportedItems` / `GetSupportedItemCountAsync`, pickers
  (`PickFileAsync`, `PickMultipleFilesAsync`, `PickSaveFileAsync`, `PickFolderAsync`), `OpenFileLocationAsync(string)`
  and `(MediaFile)`, `OpenFolderAsync`, `AddToRecent`, `GetFrameCaptureFolderAsync`, `SetFrameCaptureFolder`,
  `SaveSnapshotAsync`, `TryGetFileFromPathAsync`, `TryGetFolderFromPathAsync`, `TryGetFileFromTokenAsync`,
  `TryGetFolderFromTokenAsync`, `ResolveFileAsync`.
  - Pickers via XDG portal (`ashpd`) or `rfd` (choose in this batch; keep blocking/async strategy explicit).
  - `OpenFileLocation`: D-Bus `org.freedesktop.FileManager1.ShowItems` when available, else `xdg-open` on parent dir.
  - `OpenWith`: `xdg-open`/MIME app list; failures are logged/ignored (never panic), matching upstream.
  - `SaveSnapshotAsync` currently accepts `IMediaPlayer` (`TryTakeSnapshot` lives in P4-B2/P4-B3); define a narrow
    snapshot trait or defer the player call behind a core contract without pulling libvlc into `screenbox-media`.
    Check upstream P2-B2 scope vs P4; document any deferred playback-dependent piece.
- **Tokens (T2.2.3):** upstream stores opaque WinRT MRU/FutureAccessList tokens in `recent_entries.token` and
  settings folder-token columns. On Linux persist resolved paths in those existing fields (schema compatibility for
  P3-B2); resolution is path-based and must never require tokens. Document exact mapping.
- **Testability (T2.2.4):** every OS-shell operation behind a `SystemShell` trait with a fake for tests; path/XDG
  resolution injectable via environment overrides / root arguments.
- **Tests (T2.2.5):** port `FilesServiceTests` adapted to temp dirs/Linux paths; exhaustive extension classification
  against upstream constants (already seeded in core, verify against source); XDG dirs env overrides; frame capture
  folder store/restore; path normalisation; fake shell tests for OpenFileLocation/OpenFolder/OpenWith failure modes.

**Scope:** Linux filesystem integration and storage model; no DB implementation (P3), no metadata/thumbnail probing
(P2-B3), no UI/picker widgets beyond the service boundary. Do not copy assets.

## 2. How it is being done

### Upstream facts already verified

- `IFilesService` (136 lines) has the surface listed above. `FilesService` (365 lines) wraps `StorageFolder`/
  `StorageFile`, `StorageItemQueryResult`/`StorageFileQueryResult` with `QueryOptions(CommonFileQuery.DefaultQuery,
  FilesHelpers.SupportedFormats)`, `StorageLibrary.GetLibraryAsync(KnownLibraryId.Pictures)` for frame capture
  fallback (create `"Screenbox"` folder), and `StorageApplicationPermissions.{MostRecentlyUsedList,FutureAccessList}`.
  `ResolveFileAsync(IFileMediaSource)`: cached StorageFile → token lookup → path lookup; updates cache; null on failure.
  `SaveSnapshotAsync`: creates temp folder `snapshot_<ticks>`, calls `mediaPlayer.TryTakeSnapshot(tempFolder.Path)`,
  moves/copies produced file to frame-capture folder as `Screenbox_yyyyMMdd_HHmmss<ext>` with unique name, deletes temp.
- `FilesServiceTests.cs` has 2 tests: `ResolveFileAsync_NonExistentFileSource_ReturnsNull`,
  `ResolveFileAsync_ExistingPath_ResolvesAndCachesStorageFile` (the caching assertion maps to the Linux storage model /
  path resolution; the WinRT `TryGetStorageFile` cache itself was intentionally dropped in P2-B1).
- `FilesHelpers.cs`: extension tables/classification are **already ported** in
  `screenbox_core::helpers::files` by P2-B1 (`SUPPORTED_*_FORMATS` exact order/counts, `is_supported*`,
  `media_type_for_extension`, `media_type_for_file(extension, content_type)` with `image*` content-type check).
  P2-B2 only needs the storage-file adapter (`IsSupported*(MediaFile)` / `media_type_for_file`) and must not duplicate
  the lists. `SupportedFormats` order is video ++ audio ++ playlist.
- `OpenFileLocationAsync(string)` upstream: if `Path.GetDirectoryName(path)` non-empty, launch folder path; otherwise
  no-op. `AddToRecent` catches failures and returns `null`; upstream returns token string but Linux can return the
  path (or `Option<String>`).
- P2-B1 helpers available: `screenbox_core::media_source::path::{file_name, extension, is_windows_drive_path,
  is_absolute_path}`; `FileMediaSource` (`path`, `file_type`, `name`, `media_type`, `token()`/`set_token()`);
  `DefaultMediaSourceFactory::new(Arc<dyn PlaylistReader>)`; `screenbox_media::sources::FsPlaylistReader`.
  `screenbox-media` already depends on `screenbox-core` (`Cargo.toml` + `Cargo.lock`).

### Design guidance

- Keep the public Linux storage types engine-neutral and path-based; put core service traits (e.g. `FilesService`
  contract + `MediaFile`/`MediaFolder` types) in `screenbox-core::services` or `screenbox-core::helpers::files` as
  appropriate, with OS-dependent operations implemented in `screenbox-media::files`. Respect crate rules:
  `screenbox-media` may depend only on `screenbox-core` (R4), no `unsafe` outside `screenbox-vlc`.
- Use `std::fs` + `std::env`/`dirs` logic without heavy deps if possible; if adding portal/picker crates, check
  `deny.toml` license allow-list and `cargo::unused_dependencies = "warn"` (add workspace deps only when used).
- Keep all file operations graceful: missing/inaccessible paths return `None`/`Result::Err`, never panic.
  Cancellation tokens where upstream takes them (`SaveSnapshotAsync` etc.).
- Don't regress P2-B1; reuse its `PlaylistReader`/path helpers. If `ResolveFileAsync` becomes path-based, ensure
  `M3uPlaylistMediaSource` keeps working via `FsPlaylistReader`.

### Verification gate

- Ported `FilesServiceTests` pass with temp dirs/fake shell; extra tests for every method's Linux semantics.
- Extension classification exhaustive test matches upstream `FilesHelpers` constants/media types.
- XDG data/config/cache dirs created/resolved correctly under env overrides.
- `screenbox-media` tests green; `screenbox-core` stays free of OS/VLC deps and `unsafe`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `RUSTDOCFLAGS='-D warnings' cargo doc
  --workspace --no-deps`, `./scripts/check-deps.sh`, `cargo deny check`, `./scripts/ci.sh` all green.
- Real file picker manual smoke only when app shell exists (deferred full E2E); fake-shell tests cover logic now.

### Docs to update when done

- `context/architecture.md`: Linux path layout (XDG), storage model, token→path compatibility rule.
- `context/batch-log.md`: P2-B2 entry (exact extension list source refs, service surface/mapping, evidence).
- `handoff/phase-02.md`: P2-B2 DONE summary; `handoff/CURRENT.md`: promote **P2-B3**;
  `BATCH_INDEX.md` and `plan/phase-02-media-sources-files-metadata.md` statuses.

### Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core --lib        # fast inner loop (~182 tests)
cargo test -p screenbox-media             # media crate tests
cargo test -p screenbox-core              # all core integration tests (~278)
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
./scripts/ci.sh                           # full gate; --quick skips docs + release build
```

- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- Clippy `-D warnings` (workspace lints) enforces let-chain collapsing, no `field_reassign_with_default` in tests, no
  redundant closures, `items_after_test_module`, `chunks_exact` → `as_chunks` where constant, `type_complexity`;
  rustdoc `-D warnings` rejects broken intra-doc links. `cargo::unused_dependencies = "warn"` is active.
- Commit signing unavailable: write message to file and `git -c commit.gpgsign=false commit -F <file>`; avoid inline
  heredoc backticks in zsh.
- Headless environment: no sudo, no `xdotool`/`xwininfo`/`Xvfb`; `./scripts/headless_x.sh start 5 1280x720` and
  `scripts/screenshot_x11.py` exist if needed. P2-B2 is service/unit-level; no window needed.
- Root `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data goes under `crates/.../tests/fixtures/`.
- Keep `tests/e2e/runner.py`, `tests/baselines/budgets.json`, and the `SBX_E2E` marker format untouched (P0-B4).
