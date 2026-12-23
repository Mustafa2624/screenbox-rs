# Batch Index — Screenbox Linux/Rust Port

Status legend: `PENDING` · `IN_PROGRESS` · `DONE` · `BLOCKED`
Each batch has a full recursive plan in its phase file and a handoff entry in `handoff/phase-XX.md`.
Handoff (what is being done / how / next) → `handoff/CURRENT.md` + `handoff/phase-XX.md`.
Context (important facts from each batch) → `context/batch-log.md` + domain files.

> **From 2026-12-23:** all remaining work is governed by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`).
> Rows for P6 record **delivery only** — acceptance is re-verified by `ui_plan` U0–U5; do not treat `DONE`
> here as accepted. P7+ rows are historical/frozen; do not start them from this index.

| Batch | Name | Phase | Depends on | Primary crates / outputs | Status |
|---|---|---|---|---|---|
| P0-B1 | Graphify & source inventory | P0 | — | `graphify-out/*`, `context/*` seeds | DONE |
| P0-B2 | Architecture decisions & spikes | P0 | P0-B1 | ADR decisions in `context/architecture.md` | DONE |
| P0-B3 | Rust workspace & quality gates | P0 | P0-B2 | workspace `Cargo.toml`, crate skeletons, CI | DONE |
| P0-B4 | Test, input-injection & benchmark harness | P0 | P0-B3 | `scripts/*`, `tests/e2e` skeleton | DONE |
| P0-B5 | Localization & manifest extraction pipeline (English only) | P0 | P0-B3 | `screenbox-i18n`, `manifest.json` | DONE |
| P1-B1 | Domain models & enums | P1 | P0-B3 | `screenbox-core::models`, `::enums` | DONE |
| P1-B2 | Reactive state, collections & messaging | P1 | P1-B1 | `screenbox-core::state`, `::messaging`, `::collections` | DONE |
| P1-B3 | Service registry, lifecycle & diagnostics | P1 | P1-B2 | `screenbox-core::runtime`, logging/crash hooks | DONE |
| P2-B1 | Media source contracts & implementations | P2 | P1-B1 | `screenbox-core::media_source`, `screenbox-media::sources` | DONE |
| P2-B2 | FilesService & Linux filesystem integration | P2 | P1-B3, P2-B1 | `screenbox-media::files`, XDG dirs, pickers | DONE |
| P2-B3 | Metadata probing & thumbnail extraction | P2 | P2-B2 | `screenbox-media::metadata`, `::thumbnails` | DONE |
| P2-B4 | Playlist thumbnails & subtitle services | P2 | P2-B3 | `screenbox-media::playlist_thumbnails`, `::subtitles` | DONE |
| P2-B5 | Helpers, grouping & gesture math | P2 | P1-B1 | `screenbox-core::helpers` | DONE |
| P3-B1 | SQLite database layer & recovery | P3 | P1-B3 | `screenbox-db` schema/init/recovery | DONE |
| P3-B2 | DTOs & library cache queries | P3 | P3-B1 | `screenbox-core::dto`, `screenbox-db::{cache,bind}` | DONE |
| P3-B3 | Settings storage & contexts | P3 | P1-B2, P3-B1 | `screenbox-core::settings`, settings store | DONE |
| P3-B4 | Playlists, recent & playback progress services | P3 | P3-B2 | `screenbox-db::{playlists,recent,progress}`, services | DONE |
| P3-B5 | Search service & index | P3 | P2-B5, P3-B2 | `screenbox-media::search` / `screenbox-core::search` | DONE |
| P4-B1 | libvlc FFI & safe bindings | P4 | P0-B2, P0-B4 | `screenbox-vlc` sys/bindings + smoke example | DONE |
| P4-B2 | Engine-neutral contracts & buffer manager | P4 | P1-B1, P4-B1 | `screenbox-core::playback`, `::buffer` | DONE |
| P4-B3 | VlcMediaPlayer, items, tracks & dialogs | P4 | P4-B2 | `screenbox-vlc::{player,item,tracks,dialogs}` | DONE |
| P4-B4 | PlayerService, metadata, renderer discovery & controls | P4 | P4-B3 | `screenbox-vlc::services`, `screenbox-core::playback_control` | DONE |
| P4-B5 | Video/audio output bridge & display integration | P4 | P4-B3 | `screenbox-vlc::output`, `screenbox-ui::video` | DONE |
| P4-B6 | PlayQueueCoordinator, QueueService & PlayQueueContext | P4 | P4-B2, P4-B4 | `screenbox-core::queue`, coordinator | DONE |
| P5-B1 | LibraryService & LibraryCoordinator | P5 | P2-B2/B3, P3-B2, P4-B6 | `screenbox-media::library`, `screenbox-core::library` | DONE |
| P5-B2 | RecentMediaCoordinator | P5 | P3-B4, P4-B6 | `screenbox-core::recent` | DONE |
| P5-B3 | Collection ViewModels, factories & grouping | P5 | P5-B1, P5-B2 | `screenbox-core::view_models` | DONE |
| P6-B1 | Design tokens, typography, icons & theme | P6 | P0-B2 | `screenbox-ui::{tokens,theme,fonts,icons,typography,scale}` | DONE |
| P6-B2 | egui/wgpu Fluent component library | P6 | P6-B1 | `screenbox-ui::widgets`, gallery demo | DONE (delivered; acceptance re-verified by `ui_plan` U0–U4) |
| P6-B3 | Input system, accelerators & gestures | P6 | P6-B2, P2-B5 | `screenbox-ui::input` | DONE (2026-12-23; winit hookup/E2E promoted to P6-B4 T6.4.6) |
| P6-B4 | Navigation shell, page stack & window modes | P6 | P6-B2/B3 | `screenbox-ui::shell`, `screenbox-app::{shell,routes,window,page_stack,search_binding,winit_host}` | DONE (2026-12-23; delivered; acceptance re-verified by `ui_plan` U1) |
| P7-B1 | Startup wiring, shell & notifications | P7 | P5-B1/B2, P6-B4, P3-B3 | `screenbox-app::{main,shell,notifications}` | FROZEN (superseded by `ui_plan` U6) |
| P7-B2 | Home page & recent cards | P7 | P7-B1, P5-B2 | `screenbox-app::pages::home` | FROZEN — see ui_plan |
| P7-B3 | Video library pages | P7 | P7-B1, P5-B3 | `screenbox-app::pages::videos` | FROZEN — see ui_plan |
| P7-B4 | Music library pages | P7 | P7-B1, P5-B3 | `screenbox-app::pages::music` | FROZEN — see ui_plan |
| P7-B5 | Playlists pages & dialogs | P7 | P7-B1, P3-B4 | `screenbox-app::pages::playlists` | FROZEN — see ui_plan |
| P7-B6 | Search experience | P7 | P7-B1, P3-B5 | `screenbox-app::pages::search` | FROZEN — see ui_plan |
| P7-B7 | Network page & streaming | P7 | P7-B1, P4-B4, P8-B3 | `screenbox-app::pages::network` | FROZEN — see ui_plan |
| P7-B8 | Play queue UI | P7 | P7-B1, P4-B6 | `screenbox-app::pages::queue` | FROZEN — see ui_plan |
| P7-B9 | Settings page | P7 | P7-B1, P3-B3 | `screenbox-app::pages::settings` | FROZEN — see ui_plan |
| P7-B10 | Player page & playback surface | P7 | P7-B1, P4-B5/B6 | `screenbox-app::player::page` | FROZEN — see ui_plan |
| P7-B11 | Player controls, pickers & OSD | P7 | P7-B10 | `screenbox-app::player::controls` | FROZEN — see ui_plan |
| P7-B12 | Player menus, dialogs & actions | P7 | P7-B10/B11 | `screenbox-app::player::actions` | FROZEN — see ui_plan |
| P7-B13 | Visualizer (native wgpu); Lively is not ported | P7 | P7-B10 | `screenbox-app::visualizer` | FROZEN — see ui_plan |
| P8-B1 | MPRIS2 & media transport | P8 | P4-B6, P7-B10 | `screenbox-app::platform::mpris` | FROZEN — see ui_plan |
| P8-B2 | Desktop integration & file associations | P8 | P7-B1, P2-B2 | `screenbox-app::platform::desktop`, packaging desktop files | FROZEN — see ui_plan |
| P8-B3 | Network shares & remote browsing | P8 | P4-B1, P7-B7 | `screenbox-media::network` | FROZEN — see ui_plan |
| P8-B4 | Casting & renderer discovery | P8 | P4-B4 | `screenbox-vlc::renderer`, UI `CastControl` | FROZEN — see ui_plan |
| P9-B1 | Full test-suite port & coverage gate | P9 | P4–P7 | all test suites | FROZEN — see ui_plan |
| P9-B2 | Manual-input E2E suite (no visual goldens) | P9 | P7, P0-B4 | `tests/e2e` | FROZEN — see ui_plan |
| P9-B3 | Performance & memory verification | P9 | P9-B1/B2 | baselines + perf report | FROZEN — see ui_plan |
| P9-B4 | Stability, fuzzing, accessibility & i18n audit | P9 | P9-B1/B2/B3 | audit reports + fixes | FROZEN — see ui_plan |
| P10-B1 | Release builds, packaging & distribution | P10 | P9 | release binaries, flatpak/AppImage/AUR/deb | FROZEN — see ui_plan |
| P10-B2 | Documentation, migration notes & closeout | P10 | P10-B1 | final docs, parity sign-off | FROZEN — see ui_plan |

**Currently active:** none. All remaining work is scheduled in `ui_plan/`; the next unit is `ui_plan` U0
(reconciliation, contracts & parity harness).


## UI rules

The active UI rules are in `ui_plan/PROTOCOL.md`, the contracts under `ui_plan/contracts/`, and `AGENTS.md`.
The legacy P6 component-rules summary is no longer in the tree; resemblance comparisons use `compare resemblance/` images.
