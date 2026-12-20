# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-20
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P6-B1 — Design tokens, typography, icons & theme**
**Plan:** `plan/phase-06-ui-foundation.md#p6-b1---design-tokens-typography-icons--theme`
**Previous work:** Phases 0–5 complete; P5-B3 was the last batch, reopened and fixed on 2026-12-20 (see `git log`,
`context/batch-log.md#p5-b3` and `#p5-b3-fix--queueservice-playlist-resolution-2026-12-20`). P4-B1 `9957e54`,
P4-B2 `0f503b0`, P4-B3 `7e7c18d`, P4-B4 `0cb0119`, P4-B5 `ebce087`, P4-B6 `1015bb2`, P5-B1 `4208a28`,
P5-B2 `8b1ed4d`.
**Phase 6 is in progress (batch 1 of 4).**

---

## 1. What is being done

Build the Fluent design foundation of `screenbox-ui`: the design-token inventory, typography and bundled icon fonts,
the light/dark/system theme engine with live switching, and DPI/scaling primitives. The UI toolkit is egui/wgpu
(P0-B2 ADR). This is the first batch of Phase 6; the component library (P6-B2), input system (P6-B3) and shell
(P6-B4) come after it.

Upstream sources (read-only reference, `e267e222`):

- `Screenbox.UI/Themes/Generic.xaml`, `Screenbox.UI/Themes/*.xaml`, `Screenbox/Styles/{Theme,Colors,Typography,Controls,...}.xaml`
  (7 files, 2,455 lines)
- `Screenbox/Assets/Fonts/` (`ScreenboxFluentIcons.ttf`, `ScreenboxMDL2Assets.ttf`) and `Screenbox/Assets/**` icons
- `Screenbox/Controls/*.xaml` local resources
- `Screenbox.Core/Contexts/Settings/GeneralSettingsContext.cs` (Theme, Language) and
  `Screenbox/Pages/SettingsPage.xaml` appearance section
- upstream `docs/` and `README.md` screenshots

## 2. Already in place (do not rewrite)

- **`screenbox-ui` crate skeleton:** `src/{tokens,theme,fonts,widgets,shell,input,video,lib}.rs` exist; the P6-B1
  modules (`tokens`, `theme`, `fonts`) are placeholder docs only, and `icons`/`typography`/`scale` do not exist yet.
  Dependencies already declared: egui, egui-wgpu, wgpu, thiserror.
- **Settings:** `GeneralSettingsContext` already exposes `Theme` (`General/Theme`) and related settings through the
  P3 settings context; no new settings keys may be added (35-key `ALL_SETTINGS` parity is golden-tested).
- **Localization:** English only (`en-US`), LTR; `screenbox-i18n` is in place. No RTL work is required, but prefer
  logical start/end where natural.
- **App shell hosting:** `screenbox-app` owns the window/runtime; only it may depend on `screenbox-ui`/`screenbox-vlc`.
- **Phase 0–5:** all core systems (models, services, playback, queue, library, recent media, view models) are done;
  changes to them should be avoided unless P6-B1 truly needs one.

## 3. What P6-B1 must do (plan summary — read the full plan section before coding)

- **T6.1.1 Token inventory:** extract palette (light/dark/system), corner radii, elevation, control heights,
  paddings, focus stroke, animation durations/easings and breakpoints from every upstream style file, with source
  line references. Store as Rust token structs plus a JSON dump in `context/ui-design.md`.
- **T6.1.2 Typography & fonts:** bundle `ScreenboxFluentIcons.ttf` and `ScreenboxMDL2Assets.ttf` (licenses into
  `THIRD_PARTY.md`), define the type ramp, choose a metric-compatible open UI font, and build an `Icon` enum from
  XAML glyphs; a test must verify every mapped glyph exists in the bundled font.
- **T6.1.3 Theme engine:** `Theme { Light, Dark, System }` from `General/Theme` with live switching, system color
  scheme/accent through the XDG portal with fallbacks, per-frame token resolution without allocations, and
  reduce-motion/animation timing tokens.
- **T6.1.4 Scaling primitives (no RTL):** DPI scale-change handling, logical vs physical coordinates, documented
  high-contrast parity.
- **T6.1.5 Visual verification:** token swatch + typography + icon gallery example; golden screenshots (light, dark,
  100%, 200%) under `tests/golden/p6-b1/`.

### Rust deliverables
- `crates/screenbox-ui/src/{tokens,theme,fonts,icons,typography,scale}.rs`, `assets/fonts/*`,
  `examples/tokens_gallery.rs`, golden images.

### Verification gate
- Icon glyph test passes for 100% of icons; token snapshot matches the `context/ui-design.md` JSON; gallery
  screenshots stored and visually passing against upstream references; theme switch via `General/Theme` and
  injected input works on Wayland and X11.

### Handoff & context updates
- `context/ui-design.md`: token tables, type ramp, icon list/source refs, breakpoints, theme switching.
- `context/batch-log.md`: P6-B1 entry; `handoff/CURRENT.md`: promote P6-B2.

## 4. Practical commands & environment gotchas

- Build/test offline always: `cargo test --offline`, `cargo clippy --offline ...`.
- UI work needs a display for visual checks; headless token/icon tests do not. Golden screenshots are captured through
  the app's software renderer path where possible.
- `screenbox-core`/`screenbox-ui`/`screenbox-app` are `#![forbid(unsafe_code)]`; only `screenbox-vlc` may use
  `unsafe`/`libloading`.
- Git signing is unavailable: `git -c commit.gpgsign=false commit -F <msg-file>`.
- **End Note in the plan:** stop after each batch when it completes — do not start P6-B2.
- The batch scratchpad rule applies: keep `current_batch.md` four sections, increment read counters, never re-read
  files at counter >= 2 without permission, write design before coding, clear on batch completion.

## 5. Facts worth not re-deriving

- **P5-B3 (full detail in `context/architecture.md` "P5-B3 view models", `context/batch-log.md#p5-b3`):**
  - `MediaViewModel` is the shared `Arc` entity (no `Clone`, `Send + Sync`, interior mutability); containers and
    library snapshots share the pointer, and identity is `Arc::ptr_eq`.
  - `QueueItemViewModel<M>` keeps per-slot badges and container-only origins; `RecentMediaItemViewModel` badges bind
    externally through `bind_playback`; `AlbumViewModel`/`ArtistViewModel` are pure state bound the same way.
  - `PlaylistViewModel` drives the collage state machine synchronously (version + cancellation token per job, resume
    hook); `AlbumsPageViewModel`/`SongsPageViewModel` group below `SYNC_LIMIT = 5000` and validate genres only after
    loading finishes; `SelectedGenre` setters re-filter directly.
  - `MediaViewModelFactory` dedupes by normalized location against the live snapshot and implements
    `QueueMediaFactory`; grouping helpers `KeyedGroup`/`sync_keyed_groups` live in `helpers::grouping`.
  - `QueueService` resolves files and URIs through `QueueMediaFactory` → `MediaViewModelFactory` →
    `MediaSourceFactory`: M3U/M3U8 files, file URIs and folder playlists expand, expanded entries keep title and
    both durations via `create_expanded` (fresh handles, canonical library identity preserved), remote URIs stay
    single `UriMediaSource`s, and source errors propagate instead of falling back to `FileMediaSource`. (P5-B3 was
    reopened and fixed 2026-12-20; see `context/batch-log.md`.)
  - Workspace after the P5-B3 fix: **1237 passed / 0 failed / 3 ignored**; fmt, clippy `-D warnings`, docs
    `-D warnings`, `scripts/check-deps.sh`, `cargo deny check` and `./scripts/ci.sh` passed.
- **Crate boundaries:** only `screenbox-app` depends on `screenbox-vlc`/`screenbox-ui`; only `screenbox-vlc`
  contains `unsafe` and `libloading`; run `scripts/check-deps.sh`.
- `tests/fixtures/` and `tests/e2e/out/` are regenerated/ignored; tracked fixtures live under
  `crates/*/tests/fixtures/`.
