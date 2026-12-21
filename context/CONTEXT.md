# Context — Verified Facts Index

This directory holds **important, verified facts extracted from each completed batch** (decisions, contracts, source
line references, measured numbers, pitfalls). Update it in the same change that completes a batch; guesses belong in
`handoff/CURRENT.md` open questions, not here.

## How to use

1. Read `current_batch.md` (the active batch's scratchpad: facts, per-file notes, design, read counters), then this
   index + `batch-log.md` latest entries + the domain file(s) relevant to the active batch.
2. Facts are cited as `source path:line` (upstream root `/home/zain/Projects/screenbox`) or workspace path.
3. When a fact changes (e.g., a decision finalized from provisional → final), update the domain file and note the batch
   in `batch-log.md`.
4. Working facts for the *current* batch belong in `current_batch.md`, not here — this directory holds only facts that
   outlive their batch. `current_batch.md` is cleared at batch completion.

## Domain files

| File | What it contains |
|---|---|
| `architecture.md` | Upstream architecture rules, target crate graph, dependency rule, threading model, ADR-R1…R7 (provisional → final in P0-B2), service/startup map |
| `playback.md` | Playback contracts, libvlc loading/runtime facts, event/unit mappings, queue/coordinator behavior, output bridge, audio/cast/network protocols |
| `persistence.md` | SQLite schema (exact tables/columns), cache-vs-durable rules, recovery/migration, settings key table, playlist/recent/progress semantics, thumbnail cache |
| `ui-design.md` | Upstream pages/controls inventory, Fluent tokens/typography/icons (P6-B1), control → widget map and widget accessibility/keyboard contracts (P6-B2, §1.10), route table, accelerator table, gesture mapping, player modes |
| `localization.md` | Scope: **English only**. `.resw` key counts (506), generated `screenbox-i18n` API, placeholder/plural/variant rules, manifest extraction (47 associations/59 extensions), `FilesHelpers` cross-check, extension recipe for a new language |
| `assets.md` | Upstream asset/licence inventory (fonts, icons, artwork, visualizer), copy plan per batch |
| `testing-and-input.md` | Environment tool inventory, input injection (XTEST), screenshots, fixtures, E2E scenario catalog, test suite inventory/commands |
| `performance.md` | Budgets, measurement commands, baselines collected per batch |
| `batch-log.md` | Append-only chronological log of completed batches with facts and evidence |

## Cross-cutting verified facts (as of 2026-12-16, P0-B1)

### Reference & license
- Upstream repo `https://github.com/huynhsontung/Screenbox` cloned at `/home/zain/Projects/screenbox`, commit
  `e267e222`; license **GPL-3.0** (`LICENSE`). The Rust port is a derivative and stays GPL-3.0.
- Knowledge graph in `/home/zain/Projects/screenbox/graphify-out/`: `graph.json` 8,784 nodes / 22,318 edges / 308
  communities, `GRAPH_REPORT.md`, `graph.html` (aggregated 308-community view), `manifest.json` (538 code files, 20
  docs), `cost.json`. Temp `.graphify_*` pipeline files were removed after completion; `cache/` remains.
- Upstream stack: UWP/.NET 10/C#, WinUI 3, CommunityToolkit.Mvvm + DI, LibVLCSharp.UWP + LibVLC.UWP **3.0.24**,
  Microsoft.Data.Sqlite, TagLibSharp, Sentry, ReswPlus; Native AOT enabled; solution `Screenbox.slnx`.

### Scale (verified via source + graph)
- Core (`Screenbox.Core`): 49 ViewModels / 8,761 lines; 43 Services / 6,108; 6 Coordinators / 2,248; 12 Contexts /
  647; 27 Models / 1,004; 18 Playback / 1,762; 33 Messages / 703; 10 MediaSources / 492; 22 Helpers / 1,836; 15 Enums
  / 223; 4 Factories / 370.
- App (`Screenbox`): 18 top-level page XAML + 6 search page XAML (24 page pairs, 9,653 lines); 19 control XAML pairs
  (6,535); 16 Behaviors (1,598); 7 Styles (2,455); 14 Dialogs (511); 7 Commands (518); 2 Flyouts (385).
- Shared: `Screenbox.UI` 25 files / 4,362 lines; `VideoView` 2 / 310; `Lively` 13 / 923.
- Tests (`Screenbox.Core.Tests`): 40 classes / 47 files / 8,542 lines / **273 `[Test]` methods** (TUnit); can run
  unpackaged because Core isolates WinRT; fakes exist (`TestMediaPlayer`, `TestPlayerService`, `TestMetadataService`,
  `MemorySettingsStorage`).
- Localization: **English only** (scope decision 2026-12-16). Upstream has 36 locale dirs (29 active incl. `en-US`, RTL:
  `ar-SA`, `he-IL`), but the port extracts and ships ONLY `en-US`: `Resources.resw` **346** keys, `KeyboardResources.resw`
  **109**, `ManifestResources.resw` **51** = **506** (raw `<data name=` grep gives 350/113/55/518 because 4 schema
  comments contain the pattern). The pipeline is locale-generic: a new language is `crates/screenbox-i18n/resources/
  <locale>/*.resw` + rebuild. Manifest: **47** active `uap:FileTypeAssociation` (49 raw — `.dvr-ms`, `.wpl` commented
  out), **59** extensions, 42 MIME types; `FilesHelpers` has 54 (manifest-only `.3gp2 .3gpp .adts .mka .mpg4 .qt`,
  helpers-only `.mpa`). See `context/localization.md`.

### Architecture rules (upstream docs + ADRs)
- Layers: Views (XAML) → ViewModels → Contexts/Services/Coordinators. Contexts are observable state holders;
  coordinators own watchers/timers/subscriptions; services are stateless. Canonical `MediaViewModel` is never cloned;
  thin wrappers (`QueueItemViewModel`, `PlaylistItemViewModel`, `RecentMediaItemViewModel`) hold container-specific
  state. ~34 message classes mediate cross-layer events (exact count/table to finalize in P1-B2).
- ADR-0001: SQLite split cache (droppable/rebuildable) vs durable user data; schema drift rebuilds cache only.
- ADR-0002: engine-neutral playback boundary; LibVLC types isolated to playback implementation.
- ADR-0003: never call LibVLC synchronously (Stop/Play/Replay) inside native callbacks; escape via `Task.Run`;
  dispatcher only for synchronous UI marshalling.
- ADR-0004: canonical `MediaViewModel` + container wrappers (no copies of canonical media).
- ADR-0005: ViewModel purity/DI; injectable I/O and split source-metadata vs playback-metadata services.

### Workspace status
- Workspace `/home/zain/Projects/screenbox-rs`: 7 crates (`screenbox-{core,db,media,vlc,i18n,ui,app}`), phases 0–5
  complete, phase 6 in progress.
- **Active batch P6-B3** (input system, accelerators & gestures). P6-B2 (Fluent component library) complete 2026-12-20.
- Harnesses: `scripts/headless_x.sh` + `screenshot_x11.py` + `input_inject.py` (headless Xwayland visual/input),
  `scripts/widgets_bench.py` + `scripts/alloc_probe.c` (frame rate, virtualization, allocation attribution).

### Open questions / to verify in the batch that owns them
- Exact UI stack final choice (P0-B2 spike).
- libvlc 3.x API symbols available in bundled VLC 4 dev `libvlc.so.12` (P0-B2 load spike, full mapping P4-B1).
- Exact message inventory count/table (P1-B2); exact enum storage encodings and relaunch-required settings (P3-B3).
- Threading/relink details of `RecentMediaCoordinator` (P5-B2). High-DPI/IME behaviour is covered by P6-B1
  (`scale.rs`) and P6-B2 (IME-safe `TextBox`, `tests/widgets.rs`); native-Wayland IME with a real input method is
  still unverified (no capture/XTEST there).
- Some plan task references list candidate upstream files from the deep audit; always confirm exact file names/lines
  with `graphify`/grep before implementing.
