# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-16
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/` (8,784 nodes, 22,318 edges, 308 communities)
**Active batch:** **P1-B1 — Domain models & enums** (`IN_PROGRESS`)
**Plan:** `plan/phase-01-core-runtime.md#p1-b1---domain-models--enums`
**Previous phases:** Phase 0 complete — P0-B1…P0-B5 all DONE (2026-12-16)

---

## 1. What is being done

Port all 15 enums and the 27 model/DTO files from `Screenbox.Core/Enums/*` and `Screenbox.Core/Models/**` into
`crates/screenbox-core` as plain Rust types with `serde` derives, preserving the exact discriminants, nullable fields,
defaults and JSON field names that upstream persists or serializes. No UI, playback or persistence code is written
here — this batch establishes the domain vocabulary every later batch shares.

Batch sequence for phase 1: **P1-B1** (models/enums) → P1-B2 (reactive state, collections, messaging) → P1-B3
(service registry, lifecycle, diagnostics). P1-B1 depends only on P0-B3, so it was unblocked before P0-B5 finished.

## 2. How it is being done

### Tasks (T1.1.1 – T1.1.5, full text in the plan file)

1. **Enums.** All 15 with exact numeric values where they cross the DB/serialized boundary (`MediaPlaybackType`,
   `RecentItemKind`, `NotificationKind/Level`, `AlbumSortOrder`, `SongSortOrder`, …). Verify each against the SQL
   bindings in `Screenbox.Core/Services/DatabaseService*.cs` before choosing `#[repr(i32)]`/`serde_repr` vs plain
   serde strings.
2. **Models/DTOs.** `MediaInfo` (+ `MusicInfo`, `VideoInfo`, properties), `MusicLibrary`, `VideosLibrary`,
   `QueueSession`, `QueueOrigin`, `ShuffleBackup`, `PlaybackNavigationResult`, `PositionChangedResult`,
   `MediaMetadata`, `ChapterInfo`, `SearchResult`, `SearchSuggestion`, `Renderer`, `LanguageInfo`, and the
   persistence DTOs (`RawMediaRecordDto`, `MusicCacheRecordDto`, `VideoCacheRecordDto`, `RawCacheLoadResultDto`,
   `PlaylistRecordDto`, `RecentEntryDto`, `MediaPlaybackProgress`, `PlaylistThumbnailItem`). Preserve `Option<T>` for
   nullable fields and exact defaults.
3. **JSON parity.** Replace `CoreJsonContext` with serde; keep exact property names/casing/enum encodings used by
   legacy playlist files. Golden fixtures under `tests/fixtures/json/` with round-trip tests.
4. **Unit conversions.** Ticks (100 ns) ↔ `Duration`/`TimeSpan`, microseconds ↔ ms, and the `DateTimeOffset` encoding
   used for `DateAdded`/`LastPlayed`/`LastUpdated` (confirm the SQL representation now; P3-B2 will re-check).
5. **Derive/equality semantics.** `QueueOrigin` dedupe-key normalization (case-insensitive paths vs ordinal URIs),
   `QueueSession` identity (ids/`Arc` — finalized in P5-B3), `ShuffleBackup`, and the pure constructors/helpers on
   `QueueOrigin` (`ForPlaylist`, `ForAlbum`, …).

### Constraints & decisions already made (do not re-litigate)

- Licence GPL-3.0-only. `screenbox-core` is the bottom of the crate graph: it may depend on **no** other workspace
  crate and must not use `unsafe` (`scripts/check-deps.sh` enforces both). Std + external crates only.
- `screenbox-ui` must not depend on `screenbox-core`; `screenbox-app` is the only composition root.
- **Localization is English only** (`context/localization.md`). Do not add locale/RTL logic or pull in translated
  strings; user-facing text stays in `screenbox-i18n` keys, not domain models.
- CI must pass with no libvlc installed; unit tests use fakes.
- Do **not** change unrelated features or the harness (`tests/e2e/runner.py`, `budgets.json`, the `SBX_E2E` contract).
- `cargo::unused_dependencies = "allow"` is still on in the workspace — do not treat unused-dep lints as signals.
- Commits: `git -c commit.gpgsign=false commit`, message written to a file first (zsh backticks bite in inline
  heredocs). Path deps carry `version = "0.1.0"`; a new dep needs checking against `deny.toml`.

### Practical commands

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core          # fast inner loop
./scripts/check-deps.sh               # crate boundary rules
python3 scripts/check-generated.py    # i18n/manifest artefacts still current (not touched by P1-B1)
./scripts/ci.sh                       # full gate (fmt, clippy -D warnings, deps, tests, harness, docs, release)
./scripts/ci.sh --quick               # skip docs + release build while iterating
```

## 3. What should be done next

1. Read the 15 enum sources and `DatabaseService*.cs` SQL bindings side by side; write `crates/screenbox-core/src/enums.rs`
   with values verified against the bindings, not guessed from names.
2. Port the models/DTOs into `crates/screenbox-core/src/models/` (or the module layout the plan names); add a golden
   JSON fixture per serialized type under `tests/fixtures/json/` and round-trip tests.
3. Port the pure helpers (`QueueOrigin`, units, equality semantics) with tests; record each discovered fact
   (discriminants, JSON names, tick encoding) in `context/batch-log.md` and the relevant context file.
4. `cargo test -p screenbox-core`, `./scripts/check-deps.sh`, then `./scripts/ci.sh` to green.
5. Append the P1-B1 entry to `context/batch-log.md`; update `context/architecture.md` (model module map, time units);
   flip P1-B1 → DONE in `BATCH_INDEX.md`, `plan/phase-01-core-runtime.md`, `handoff/phase-01.md`; promote **P1-B2**
   here; commit with a `P1-B1: …` message.

## 4. Environment gotchas (all verified)

- **XTEST drops events to an unfocused window** silently; the E2E runner auto-focuses, manual `input_inject.py` must
  `focus-window Screenbox` first on the headless display.
- Headless display: `./scripts/headless_x.sh start 5 1280x720` → `DISPLAY=:5`; E2E: `python3 tests/e2e/runner.py run`.
  Never run E2E while a release build is replacing the binary.
- `tests/fixtures/` and `tests/e2e/out/` are git-ignored; fixtures are regenerated deterministically by
  `scripts/make_fixtures.py`.
- `scripts/ci.sh` itself runs fmt, clippy, check-deps, `cargo test --workspace`, release check, harness dry-run +
  unit tests, `check-generated.py`, docs (`-D warnings`) and the release build (last two skipped with `--quick`). The
  live E2E suite is not in `ci.sh` (needs a display and the release binary).
- Toolchain: rustc/cargo 1.100.1, clippy 0.1.100, rustfmt 1.11.0, cargo-nextest, cargo-deny 0.22.3, cargo-llvm-cov.
- No sudo, no `xdotool`/`xwininfo`/`Xvfb`; `import`/ImageMagick capture is broken — use `scripts/screenshot_x11.py`.
- VLC 3 runtime for later batches: `~/.local/share/screenbox-rs/dev/vlc3/root/usr/lib` (not needed for P1-B1).
