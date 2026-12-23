# Context — verified facts index

This directory holds **verified facts that outlive their batch**: decisions, contracts, source line references,
measured numbers and pitfalls. Guesses belong in `handoff/CURRENT.md` open questions, not here.

## How to use

1. Follow the guidance tree: `AGENTS.md` → this index → `handoff/PROTOCOL.md` → `handoff/CURRENT.md` →
   `ui_plan/README.md`.
2. Open only the domain file(s) the current phase needs.
3. Facts are cited as `source path:line` (upstream root `/home/zain/Projects/screenbox`) or a workspace path.
4. Working facts for the current batch belong in `Current batch/current_batch.md`, not here; clear them at batch
   completion (durable ones are promoted here and into `batch-log.md`).

## Active vs historical knowledge

- **Active authority for remaining work:** `ui_plan/` (final plan, contracts, phases, protocol, test strategy).
- **Durable reference:** the domain files below (architecture, playback, persistence, UI design facts,
  localization, testing, performance, assets).
- **Historical record:** `batch-log.md`, `handoff/phase-00..10.md`, and status/process claims inside any context
  file ("batch X is active", "ledger Y is the bar", "done"). They describe the past and are **not instructions**.
  Never repeat old behaviour because an old file says so; if a context file conflicts with `ui_plan/`, `ui_plan/`
  wins and the context file is corrected in the same change.

## Domain files

| File | What it contains |
|---|---|
| `architecture.md` | Upstream architecture rules, target crate graph, dependency rule, threading model, ADR-R1…R7, service/startup map |
| `playback.md` | Playback contracts, libvlc loading/runtime facts, event/unit mappings, queue/coordinator behaviour, output bridge, audio/cast/network protocols |
| `persistence.md` | SQLite schema, cache-vs-durable rules, recovery/migration, settings key table, playlist/recent/progress semantics, thumbnail cache |
| `ui-design.md` | Upstream pages/controls inventory, Fluent tokens/typography/icons, control → widget map, accessibility/keyboard contracts, route table, accelerator table, gesture mapping, player modes |
| `localization.md` | English-only scope, `.resw` key counts (506), generated `screenbox-i18n` API, placeholder/plural/variant rules, manifest extraction |
| `assets.md` | Upstream asset/licence inventory (fonts, icons, artwork, visualizer), copy plan |
| `testing-and-input.md` | Environment tool inventory, egui MCP inspection workflow, input injection (XTEST), fixtures, E2E scenario catalogue, test suite inventory/commands |
| `performance.md` | Budgets, measurement commands, baselines per batch |
| `batch-log.md` | Append-only chronological log of completed batches with facts and evidence (historical record) |
| `lessons-learned.md` | Durable engineering lessons from P6-B2, defect rounds, Wayland verification and independent reviews |
| `../ui_plan/` | The final plan and its own protocol, test strategy, Linux requirements, contracts and ledger |

## Cross-cutting verified facts

### Reference & license
- Upstream `https://github.com/huynhsontung/Screenbox` cloned at `/home/zain/Projects/screenbox`, commit
  `e267e222`; license **GPL-3.0**. The Rust port is a derivative and stays GPL-3.0.
- Knowledge graph in upstream `graphify-out/`: 8,784 nodes / 22,318 edges / 308 communities; manifest 538 code
  files, 20 docs.
- Upstream stack: UWP/.NET 10/C#, WinUI 3, CommunityToolkit.Mvvm + DI, LibVLCSharp.UWP + LibVLC.UWP **3.0.24**,
  Microsoft.Data.Sqlite, TagLibSharp, Sentry, ReswPlus; Native AOT; solution `Screenbox.slnx`.

### Scale (verified via source + graph)
- Core: 49 ViewModels / 8,761 lines; 43 Services / 6,108; 6 Coordinators / 2,248; 12 Contexts / 647; 27 Models /
  1,004; 18 Playback / 1,762; 33 Messages / 703; 10 MediaSources / 492; 22 Helpers / 1,836; 15 Enums / 223;
  4 Factories / 370.
- App: 24 page pairs (9,653 lines); 19 control XAML pairs (6,535); 16 Behaviors (1,598); 7 Styles (2,455);
  14 Dialogs (511); 7 Commands (518); 2 Flyouts (385).
- Shared: `Screenbox.UI` 25 files / 4,362 lines; `VideoView` 2 / 310; `Lively` 13 / 923 (Lively is an EXTRA, not
  ported).
- Tests (`Screenbox.Core.Tests`): 40 classes / 47 files / 8,542 lines / **273 `[Test]` methods** (TUnit); runnable
  unpackaged because Core isolates WinRT; fakes exist (`TestMediaPlayer`, `TestPlayerService`,
  `TestMetadataService`, `MemorySettingsStorage`).
- Localization: **English only**. Upstream has 36 locale dirs (29 active, incl. RTL), the port ships only `en-US`:
  `Resources.resw` **346** + `KeyboardResources.resw` **109** + `ManifestResources.resw` **51** = **506** keys.
  Manifest: **47** active `uap:FileTypeAssociation` (49 raw), **59** extensions, 42 MIME types; `FilesHelpers` has
  54. See `localization.md`.

### Architecture rules (upstream docs + ADRs)
- Layers: Views (XAML) → ViewModels → Contexts/Services/Coordinators. Contexts hold observable state; coordinators
  own watchers/timers/subscriptions; services are stateless. Canonical `MediaViewModel` is never cloned; thin
  wrappers (`QueueItemViewModel`, `PlaylistItemViewModel`, `RecentMediaItemViewModel`) hold container-specific state.
  ~34 message classes mediate cross-layer events.
- ADR-0001: SQLite split cache (droppable/rebuildable) vs durable user data; schema drift rebuilds cache only.
- ADR-0002: engine-neutral playback boundary; LibVLC types isolated to the playback implementation.
- ADR-0003: never call LibVLC synchronously (Stop/Play/Replay) inside native callbacks; escape via `Task.Run`;
  dispatcher only for synchronous UI marshalling.
- ADR-0004: canonical `MediaViewModel` + container wrappers (no copies of canonical media).
- ADR-0005: ViewModel purity/DI; injectable I/O; split source-metadata vs playback-metadata services.

### Workspace status
- Workspace `/home/zain/Projects/screenbox-rs`: 7 crates (`screenbox-{core,db,media,vlc,i18n,ui,app}`).
- Backend phases P0–P5 are delivered. P6 (UI foundation) is delivered but is being re-verified component by
  component; P7+ is frozen. **All remaining work is scheduled in `ui_plan/`** (U0 starts with the P6 reconciliation).
- Harnesses: `scripts/headless_x.sh`, `screenshot_x11.py`, `input_inject.py` (headless Xwayland), `scripts/widgets_bench.py`,
  `scripts/alloc_probe.c` (frame rate, virtualization, allocation attribution).

### Environment / tooling
- **Execution harness:** River Pilot (`ui_plan/RIVER-PILOT.md`) runs the plan: threads in phase warps, reviewer
  threads for audit, user gates via **Needs you**.
- Linux, Wayland-capable host; automated UI runs use headless Xwayland `:9`. No real Wayland compositor is assumed
  unless a phase provides one.
- Rust workspace quality gates: `rustfmt.toml`, `deny.toml`, `nextest.toml`; run the project's standard fmt, clippy,
  test commands before a gate.