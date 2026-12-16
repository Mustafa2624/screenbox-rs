# Phase 9 — Verification, E2E, Performance & Hardening

**Goal:** prove parity end-to-end. Finish porting the complete upstream unit-test suite (273 tests / 40 classes) and
add the missing coverage; run the scripted manual-input E2E + visual golden suite across every page at multiple window
sizes, themes, DPI, and RTL; verify performance and memory budgets with recorded baselines; audit stability (fuzzing,
soak, crash-free shutdown), accessibility, and i18n.

**Phase exit criteria:** all tests green on the reference machine; E2E/golden suite green on both X11/Xwayland and
Wayland; every perf/memory budget in `context/performance.md` measured and passing (or an approved waiver recorded);
soak/fuzz clean; accessibility & i18n audit checklist complete with no unresolved P1 issues.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| P9-B1 | Full test-suite port & coverage gate | P4–P7 | PENDING |
| P9-B2 | Manual-input E2E suite & visual goldens | P7, P0-B4 | PENDING |
| P9-B3 | Performance & memory verification | P9-B1, P9-B2 | PENDING |
| P9-B4 | Stability, fuzzing, accessibility & i18n audit | P9-B1, P9-B2, P9-B3 | PENDING |

---

## P9-B1 — Full test-suite port & coverage gate

- **Depends on:** P4–P7 complete (needs all ported services/coordinators/VMs)
- **Source map:** `Screenbox.Core.Tests/**` (47 files, 8,542 lines; 40 classes, 273 `[Test]`), specifically:
  `Contexts/`, `Coordinators/`, `Database/`, `Factories/`, `Helpers/`, `MediaSources/`, `Models/`, `Playback/`,
  `Services/`, `ViewModels/`, `ViewModels/ContainerPlaybackStateTests.cs`, `Settings`, `Queue*` tests, `README.md`.

### Tasks
1. **T9.1.1 Test inventory matrix** — script extract all upstream test classes/methods into
   `tests/PORTING_MATRIX.md` (class → count → Rust module → status) and keep it updated; ensure every upstream test
   file is accounted for (verify counts against the 273/40 baseline; note any upstream test added/removed in commit).
2. **T9.1.2 Port remaining tests class-by-class** — complete any classes still missing from earlier batches (audit
   after P7): e.g. `PlayerPageViewModelTests`, `SettingsPageViewModelTests`, `SearchResultPageViewModelTests`,
   `VideosPageViewModelTests`, `Folder*ViewModelTests`, `PlaylistsPageViewModelTests`, `PlayerControlsViewModelTests`,
   `SeekBarViewModelTests`, `CompositeTrackPickerViewModelTests`, `CastControlViewModelTests`, `MediaMetadata` tests,
   `StorageItemViewModelFactoryTests`, `AlbumViewModelFactoryTests`, etc. Use fakes from P4-B2/P1; keep assertions
   semantically identical (event order, state values, message payloads, timing-independent).
3. **T9.1.3 Rust-native extra coverage** — add tests for areas upstream fakes can't cover but our design needs:
   threading assertions (no blocking calls on UI/libvlc callback threads), Drop/leak counters for handles/caches,
   property-based tests (shuffle permutes & restores, M3U round-trip, `VlcArgumentHelper` parse/format, queue buffer
   windows, search, settings serialization), cross-crate contract tests.
4. **T9.1.4 Coverage measurement** — run `cargo llvm-cov` (or tarpaulin) per crate; record coverage in
   `context/performance.md`/batch log; set a gate (e.g. ≥ 80% lines overall, ≥ 90% in core/media/db/vlc business logic;
   don't chase UI paint code); fail CI when dropping below threshold.
5. **T9.1.5 Test hygiene** — all tests deterministic (inject clocks, no fixed sleeps > small waits, no reliance on
   host audio device; ffmpeg/libvlc tests gated with clear skips); `cargo nextest run --workspace --all-features`
   green on reference machine; CI shards if needed.

### Rust deliverables
- `tests/PORTING_MATRIX.md`, ported test modules across crates, `.config/nextest.toml`, coverage script
  `scripts/coverage.sh`, coverage report summary in context.

### Verification gate
- Matrix shows 273/273 upstream `[Test]` behaviors mapped to passing Rust tests (with explicit justification for any
  merged/re-parameterized test); `cargo nextest run --workspace` green; coverage threshold met; no flaky retries.

### Handoff & context updates
- `context/testing-and-input.md`: final test inventory, how to run all suites + coverage, fake utilities;
- `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P9-B2.

---

## P9-B2 — Manual-input E2E suite & visual goldens

- **Depends on:** P7 complete, P0-B4 harness
- **Source map:** all `tests/e2e/scenarios` created in P7 (collected/refined here), `scripts/input_inject.py`,
  `scripts/screenshot.sh`, `tests/e2e/runner.py`, upstream README/docs screenshots as visual references,
  `PLAN.md` parity matrix (every row must map to ≥ 1 E2E scenario or unit/integration coverage).

### Tasks
1. **T9.2.1 Scenario catalog completion** — review P7 scenarios per feature matrix; add missing flows:
   keyboard-only full journey (launch → navigate every page → play → seek/adjust volume/track/subtitle → fullscreen/PiP
   → back → settings); mouse-only journey; drag-and-drop files from file manager (simulate DnD via XTEST drag? if
   unreliable under Wayland, test via app file-drop event injection hook + X11 XDND smoke if possible); multi-instance
   activation; RTL locale (ar-SA) layout screenshots; high-DPI (200% via X11/Wayland scale env) screenshots; compact
   window (min width) every page; empty states (empty library/recent/queue/search/no network results); error states
   (unreadable file, corrupt DB backup notice, missing file on playlist, bad stream URL).
2. **T9.2.2 Visual regression system** — capture goldens for every page/state at fixed window size/themes/locales/DPI
   into `tests/golden/` (deterministic animations via test flag); implement image diff with tolerance + region masks for
   video frames/cursor; HTML diff report; update workflow (`--update-goldens`) requires review note in handoff; run on
   both X11/Xwayland and Wayland; verify font rendering consistent (same font stack; if Wayland/X11 fractional scale
   differs, document tolerance).
3. **T9.2.3 E2E on input injection and accessibility paths** — ensure every scenario uses real injected keyboard/mouse
   events (no direct VM calls) unless testing app-level hook; add wait-for-log markers not sleeps; capture artifacts
   (screenshots, logs, bench JSON) per run under `tests/e2e/out/`.
4. **T9.2.4 Runner hardening & CI** — detect missing tools with actionable messages; isolate XDG dirs; cleanup temp
   dirs/processes on timeout; parallelize independent scenarios with separate data dirs/display? (X11 needs serial or
   Xvfb if installed; document); generate HTML/Markdown summary reports.
5. **T9.2.5 Full-suite run & triage** — run all scenarios on both backends (X11 forced via `WINIT_UNIX_BACKEND=x11`;
   native Wayland); record pass/fail + timings; fix failures; re-run until stable twice consecutively.

### Rust deliverables
- `tests/e2e/scenarios/*` complete, `tests/e2e/runner.py` enhancements, `tests/golden/**`, `reports/e2e-summary.md`
  generator.

### Verification gate
- Every PLAN.md feature row maps to at least one E2E scenario or documented automated coverage; full suite green on
  X11/Xwayland and Wayland across two consecutive runs; goldens reviewed and stored; no sleeps longer than necessary
  (lint for `sleep` > 2 s reason).

### Handoff & context updates
- `context/testing-and-input.md`: complete scenario catalog table (name → feature row → commands → artifacts),
  golden workflow, backend quirks; `context/batch-log.md`: entry; `handoff/CURRENT.md`: promote P9-B3.

---

## P9-B3 — Performance & memory verification

- **Depends on:** P9-B1, P9-B2
- **Source map:** `PLAN.md` budgets, `context/performance.md` fixtures/commands, `scripts/bench.py`, P7/P4
  measurements, upstream performance expectations (native AOT C#, LibVLC), ffmpeg-generated large fixtures + 10k
  synthetic library generator.

### Tasks
1. **T9.3.1 Benchmark harness completion** — implement `scripts/bench.py` checks and `tests/baselines/budgets.json`
   evaluation; add release-profile scripts: cold/warm startup (repeat 10×, median/p95), idle RSS/PSS, playback RSS at
   720p/1080p/4K 30/60, scrolling 10k list fps (app tracing frame timers), library scan 10k files cold/warm, metadata
   probe throughput, search latency 50k, queue ops, startup with 10k library + recent populated, memory after 30 min
   soak/including thumbnail scroll churn (bounded caches, leak slope); CPU idle/playing; steady-state allocation count
   (counting allocator feature in debug/bench builds).
2. **T9.3.2 Run baselines & compare budgets** — record table (metric, budget, measured, machine/date/commit) in
   `context/performance.md` + `tests/baselines/latest.json`; flag any miss and fix: likely suspects (thumbnail cache
   eviction, artwork decode, egui tessellation allocations, font atlas growth, texture leaks on page navigation, libvlc
   output buffer ring, unused tokio workers, logging overhead); rerun until all pass or waiver recorded with rationale
   (e.g., 4K software decode depends on GPU/hardware decode; document hardware accel probe).
3. **T9.3.3 Leak & resource checks** — open/close player 100×, navigate pages 500×, create/delete playlists 1000×,
   scroll 10k list 5 min; assert RSS slope ≈ 0 after warm-up, FD/handle count stable (check `/proc/<pid>/fd`),
   thread count bounded, GPU memory not growing (where measurable), libvlc media/player refs freed (Drop counters).
4. **T9.3.4 Startup & responsiveness instrumentation** — keep lightweight markers; verify no UI-thread blocking
   (jank detector: frame > 50 ms during navigation/playback startup logged only in E2E); ensure animations meet
   durations; check keyboard shortcut → visible response latency (seek/volume OSD ≤ 50 ms).
5. **T9.3.5 Report** — write `reports/performance.md` with all results, commands, caveats (software vs hardware
   decode, bundled VLC 4 dev build), and regression thresholds wired into CI script.

### Rust deliverables
- `scripts/bench.py` final, `tests/baselines/*`, `reports/performance.md`, measuring hooks in app, allocation counter
  feature.

### Verification gate
- All budgets in `context/performance.md` pass with recorded evidence (or approved waiver documented in handoff);
  leak checks show no unbounded growth; CI benchmark check script works against a recorded baseline.

### Handoff & context updates
- `context/performance.md`: final baseline tables + methodology + known limits; `context/batch-log.md`: entry;
  `handoff/CURRENT.md`: promote P9-B4.

---

## P9-B4 — Stability, fuzzing, accessibility & i18n audit

- **Depends on:** P9-B1, P9-B2, P9-B3
- **Source map:** all input parsers (M3U, JSON playlists legacy import, settings JSON, SQLite corruption path,
  `VlcArgumentHelper`, URL normalization, manifest/resw parser), i18n resources, UI widgets (P6-B2), upstream
  accessibility/behavior expectations, `PRIVACY.md`, `SECURITY.md`, license files, error paths across services.

### Tasks
1. **T9.4.1 Fuzzing** — `cargo-fuzz` targets (if nightly available; else proptest + property harness) for: M3U parser,
   legacy playlist/settings JSON, `VlcArgumentHelper`; DB corruption fuzz (mutate bytes then open/recover: must never
   panic, keeps salvaged playlists when feasible); resw XML parser; URL handling. Run time-boxed campaigns, fix panics/
   hangs/OOMs; add regression corpus tests.
2. **T9.4.2 Soak & adverse conditions** — 2h+ soak with playback + library watcher changes + queue churn + UI
   navigation (scripted loop); simulated slow/large library, permission-denied folders, removed media during playback,
   network stream drop/reconnect, audio device disappearance (Pulse restart), GPU surface loss/window minimize-
   restore, DB locked by external process, disk full during save (fault injection at filesystem/port layer if feasible),
   corrupt cache tables; assert no crash/deadlock and user-visible errors where appropriate.
3. **T9.4.3 Accessibility audit** — keyboard-only navigation of every page/dialog/flyout with focus ring visible and
   logical order; AccessKit tree dump test for each page (names/roles/values present, no unlabeled icon buttons);
   contrast checks on theme tokens (WCAG AA text contrast for light/dark, focus indicators); reduce-motion support
   (animations disabled honoring desktop setting); high-contrast-ish theme/forced colors if feasible; screen reader
   smoke via `accerciser`/Orca not required if absent — document test method. Fix issues.
4. **T9.4.4 i18n & RTL audit** — verify all UI strings come from `screenbox-i18n` keys (grep gate: no hardcoded
   user-facing English literals in UI code except logs/test fixtures); check every active locale loads and falls back to
   en-US for missing keys; pseudo-localization run (expand strings +30%, brackets) to find truncation/overlap on every
   page golden; RTL (ar-SA/he-IL/fa-IR) layout mirroring of navigation, lists, sliders, icons with direction-agnostic
   glyphs; plural/format-string tests for representative locales; locale switch without restart; inspect list of
   active vs pending locales and document.
5. **T9.4.5 Security & privacy review** — check no shell injection (args passed safely to external tools), credential
   handling/logging (no passwords in logs; libvlc options not dumped in telemetry/log), file permissions of settings/
   DB (user-only 0600/0700 where appropriate), telemetry default off per `PRIVACY.md`, dependency license audit
   (`cargo-deny`), `cargo audit` advisories triage, update `SECURITY` notes if any.
6. **T9.4.6 Closeout report** — `reports/audit.md` with findings + fixes; reopen fixed P7/P8 batches if functional bugs
   found and update their handoffs/logs.

### Rust deliverables
- Fuzz targets + corpus, soak scripts (`tests/soak/*`), accessibility tests, pseudo-loc + RTL scripts,
  `reports/audit.md`, updated privacy/security docs.

### Verification gate
- No fuzz crash in campaign duration (and regression seeds committed); soak passes with memory plateau; accessibility
  audit checklist 100% with no open P1/P2 issues; hardcoded-string grep gate passes; pseudo-loc and RTL goldens
  approved; `cargo deny check` and license audit green; audit report written.

### Handoff & context updates
- `context/localization.md`: final key counts, pseudo-loc/RTL results, active locale list; `context/testing-and-input.md`:
  fuzz/soak commands; `context/batch-log.md`: entry; `handoff/phase-09.md`: phase complete; `handoff/CURRENT.md`:
  promote P10-B1.
