# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-17
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P2-B1 — Media source contracts & implementations** (`IN_PROGRESS`)
**Plan:** `plan/phase-02-media-sources-files-metadata.md#p2-b1---media-source-contracts--implementations`
**Previous batches:** Phase 0 complete — P0-B1…P0-B5 DONE; **Phase 1 complete** — P1-B1, P1-B2, **P1-B3 DONE**
(2026-12-17)

**Phase promotion (End Note):** Phase 1 is complete, so Phase 2 was started without asking. P2-B1 depends on P1-B1
(satisfied). P1-B3 also delivered `DatabaseService`, `runtime/{registry,lifecycle,diagnostics,errors}` and
`DispatcherExt`, which later batches build on.

---

## 1. What is being done

Port `Screenbox.Core/MediaSources/*.cs` (10 files) and `Screenbox.Core.Tests/MediaSources/MediaSourceTests.cs`
(318 lines) into engine-neutral, WinRT-free Rust:

- **Contracts:** `IMediaSource` (`Location`, `Name`, `MediaType`), `IFileMediaSource` (`Path`, `FileType`, `Token`,
  cached-file access), `IUriMediaSource` (`Uri`), `IExpandableMediaSource` (`ExpandAsync`/synchronous expansion),
  `IMediaSourceFactory` (`Create` from path/URI).
- **Implementations:** `FileMediaSource`, `UriMediaSource`, `M3uPlaylistMediaSource` (m3u/m3u8 expansion with
  `#EXTINF` titles/durations and relative path/URI resolution), `ExpandedMediaItem` (`Source`, `Title`, `Duration`),
  `MediaSourceFactory` (path/URI detection, `.m3u`/`.m3u8` → expandable).
- **Scope:** pure logic in `screenbox-core`; no manifest/DB/player/UI work. Do not copy assets.

Dependencies already met: P1-B1 domain (`MediaPlaybackType`, `TimeSpan`, `models`), P1-B2/P1-B3 state/helpers
(`CancellationToken` etc.).

## 2. How it is being done

### Tasks (T2.1.1 – T2.1.4, full text in the plan file)

1. **T2.1.1 Port contracts** — mirror the upstream properties/methods (`Location`, `Name`, `MediaType`,
   `IsFromLibrary` if present, `IsExpandable`, expansion that works with an injectable file/subtitle reader,
   token/identity semantics). Engine-neutral traits; no libvlc types. M3U/M3U8 expansion rules from
   `M3uPlaylistMediaSource.cs`: parse local paths and URIs, relative paths resolved against the playlist directory,
   comments, `#EXTINF:<seconds> <artist?> ,<title>` titles/durations, BOM, CRLF, UTF-8 for `.m3u8` (upstream uses
   `Encoding.Default` for `.m3u`, which is UTF-8 on modern .NET — confirm/handle bytes sensibly on Linux),
   HLS manifests (`#EXT-X-TARGETDURATION` / `#EXT-X-STREAM-INF`) return empty (play directly).
2. **T2.1.2 Port implementations** — `FileMediaSource` (path-based; extension/`MediaType` via upstream
   `FilesHelpers` rules, name includes extension in upstream C# `FileMediaSource` — verify tests), `UriMediaSource`
   (`Uri`, `Location = original string`, `Name = last URI segment percent-decoded`, `MediaType = Unknown`),
   `ExpandedMediaItem`, `MediaSourceFactory` (`Create(pathOrUri)`: absolute non-file URI → `UriMediaSource`;
   `file:` URI → local path; `.m3u`/`.m3u8` case-insensitive → `M3uPlaylistMediaSource`; else `FileMediaSource`),
   `UpdateStorageFile` equivalent collapsed to path-based behaviour (WinRT cache hooks disappear or become optional).
3. **T2.1.3 Tests** — port `MediaSourceTests` (~11 NUnit tests; source read in this session): path/URI creation,
   video `.ts`/`.m2ts` classification, `.m3u`/`.m3u8` expandable + `MediaType::Playlist`, file URI normalization,
   `FilesHelpers` extension checks, m3u `#EXTINF` + relative paths, missing/invalid playlist handling, `#EXT-X-*`
   HLS rejection, equality/dedupe if upstream tests cover it. Add small m3u fixtures (tracked under
   `crates/screenbox-core/tests/fixtures/` if files are needed; P0-B4 root `tests/fixtures/` is git-ignored).
4. **T2.1.4 Source-name/metadata conventions** — URL percent-decoding, Windows path input tolerance (C# tests use
   `C:\...` paths; decide whether `FileMediaSource` works on path strings independent of host OS — it should parse
   names/extensions for `C:\Music\...` even on Linux), name extraction without touching the filesystem, dotfile
   notes.

### Key upstream facts (verified in this session)

- `Screenbox.Core/MediaSources/`: `IMediaSource` (24 lines), `IFileMediaSource` (45), `IUriMediaSource` (14),
  `IExpandableMediaSource` (17), `IMediaSourceFactory` (13), `ExpandedMediaItem` (12, record with `Source`, optional
  `Title`, `Duration`), `FileMediaSource` (108), `UriMediaSource` (26), `M3uPlaylistMediaSource` (172),
  `MediaSourceFactory` (61).
- `FileMediaSource`: `Location => Path`; `Path`, `FileType` (`Path.GetExtension`, leading dot), `Name`
  (`Path.GetFileName`, keeps extension), `MediaType = FilesHelpers.GetMediaTypeForExtension(FileType)` (StorageFile
  ctor uses `GetMediaTypeForFile`). Upstream `MediaSourceTests` expects:
  `FileMediaSource_FromPath_PopulatesProperties` (`Name == "AwesomeSong.mp3"`, `.mp3` → `Music`), video `.ts`,
  `.m2ts`, `.mp4` → `Video`, `.m3u`/`.m3u8` → `Playlist` + `IExpandableMediaSource`/`IFileMediaSource`,
  `file:///C:/Media/Track01.flac` → path `C:\Media\Track01.flac` (`Uri.LocalPath` on Windows; Linux port should
  normalize to a sensible path — inspect all tests and document the chosen cross-platform rule).
- `UriMediaSource`: `Location = uri.OriginalString`, `Name = Uri.UnescapeDataString(uri.Segments.Last())` (empty
  when no segments), `MediaType = MediaPlaybackType::Unknown`.
- `MediaSourceFactory.Create(string)`: `Uri.TryCreate(absolute)` && `!uri.IsFile` → `UriMediaSource`; if `uri.IsFile`
  → `uri.LocalPath`; extension `.m3u`/`.m3u8` (ordinal ignore case) → `M3uPlaylistMediaSource`; otherwise
  `FileMediaSource`. `Create(Uri)`: absolute file URI → `Create(localPath)`, else `UriMediaSource`. Upstream has
  `Create(StorageFile)`; on Linux this becomes path-based (no `StorageFile`).
- `M3uPlaylistMediaSource.ExpandAsync`: returns empty on read error or missing file; reads content (UTF-8 `.m3u8`
  with BOM detection; `.m3u` `Encoding.Default` + BOM detection); returns empty if content contains
  `#EXT-X-TARGETDURATION` or `#EXT-X-STREAM-INF` (case-insensitive); splits on `\n` with
  `RemoveEmptyEntries`; trims each line; ignores blank and `#` lines except `#EXTINF:`; `#EXTINF:` parses body to
  first comma (title trimmed, empty → none) and duration text before first space parsed as invariant `double`
  seconds `>= 0` (non-positive/None → `None`); each entry resolves relative against the playlist's directory URI
  (or skips when unresolvable); absolute `file:` URI → local path; creates source through the factory; each entry
  gets `ExpandedMediaItem(source, title, duration)` with title/duration reset after every item (including failures);
  `cancellationToken.ThrowIfCancellationRequested()` per non-empty line.
- `FilesHelpers.GetMediaTypeForExtension` / `IsSupportedAudio`/`Video`/`Playlist` already exists in upstream
  `Screenbox.Core/Helpers/FilesHelpers.cs` (P2-B2 ports `FilesService` + extension table; P2-B1 needs at least the
  subset for source `MediaType` classification, or can keep extension classification local and note that P2-B2 must
  share one table). Check `context/batch-log.md` / `FilesHelpers.cs` before duplicating extension lists.
- **Design decision already made (record in architecture/batch-log):** everything is synchronous. Rust has no
  `ExpandAsync`; implement a synchronous `expand(&self, reader: &impl PlaylistReader, cancel: &CancellationToken) ->
  Vec<ExpandedMediaItem>` (or trait with injected reader) so `screenbox-core` stays I/O-free/testable and background
  threads in the app run it off the UI thread. Keep an `IMediaSource` trait object-safe / enum/dyn-compatible as
  needed for `MediaSourceFactory` returns; prefer `Arc<dyn MediaSource>` or an enum if object safety is simpler.
  `M3uPlaylistMediaSource` needs the factory to create children — avoid a reference cycle: pass `&dyn MediaSourceFactory`
  or create children with a free function/static factory method (upstream injects `IMediaSourceFactory`).
- **WinRT replacement:** `IFileMediaSource` upstream has `TryGetStorageFile` / `UpdateStorageFile` /
  `ReleaseStorageFile` and `Token`. On Linux there is no `StorageFile`; P2-B2 defines the path-based storage model.
  P2-B1 should keep `Path`, `FileType`, `Name`, `MediaType`, and the token semantics as a plain `Option<String>` /
  path fallback (or a minimal cached-path concept), and document what is intentionally dropped until P2-B2.
  `IFileMediaSource` is also used by later services/coordinators; do not bake WinRT names into public Rust API.

### Verification gate

- Ported `MediaSourceTests` pass (all ~11 upstream behaviours plus edge cases); m3u fixture parsing matches
  expected child lists/names/durations/locations.
- `cargo test -p screenbox-core` (lib + all integration tests) green.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `RUSTDOCFLAGS='-D warnings' cargo doc
  --workspace --no-deps`, `./scripts/check-deps.sh`, `cargo deny check`, `./scripts/ci.sh` all green.
- `screenbox-core` still depends on no workspace crate and has no `unsafe`; no libvlc/OS-specific dependency.

### Docs to update when done

- `context/architecture.md`: media-source trait contract, path/URI normalization rules, M3U parsing rules.
- `context/batch-log.md`: P2-B1 entry (facts with source refs, evidence, follow-ups).
- `handoff/phase-02.md`: P2-B1 DONE summary; `handoff/CURRENT.md`: promote **P2-B2**;
  `BATCH_INDEX.md` and `plan/phase-02-media-sources-files-metadata.md` statuses.

### Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core --lib        # fast inner loop
cargo test -p screenbox-core              # lib + collections, json_parity, runtime, state_and_messaging
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
./scripts/ci.sh                           # full gate; --quick skips docs + release build
```

- `cargo fmt --all` after any script edit of `.rs` files; CI starts with `cargo fmt --check`.
- `cargo::unused_dependencies = "warn"` is active; skeleton crates currently declare only deps they use. If
  `screenbox-media`/`screenbox-core` need new deps, add them to the crate manifest and (if shared) the workspace
  table; re-add the removed workspace path deps (`screenbox-media`, `screenbox-db`, `screenbox-vlc`, `screenbox-ui`)
  when a crate starts depending on them. New crates must stay inside `deny.toml` licence allow-list and
  `scripts/check-deps.sh` rules.
- Commit signing unavailable: write message to file and `git -c commit.gpgsign=false commit -F <file>`.
- Manual verification tooling is available if needed (`scripts/headless_x.sh`, `scripts/screenshot_x11.py`); P2-B1
  is pure unit tests, no window needed.
- Keep `tests/e2e/runner.py`, `tests/baselines/budgets.json`, and the `SBX_E2E` marker format untouched.
