# Phase U8 — Player & settings pages

**Part:** II (integration) · **Status:** PENDING · **Depends on:** U3, U4, U5, U6
**Upstream spec:** `Screenbox/Pages/{SettingsPage,PlayerPage}.xaml(.cs)`, `Screenbox/Controls/Player*`,
`Screenbox.Core/ViewModels/{Settings,Player,PlaybackSession}*`, `Screenbox/Dialogs/**`, `Screenbox/Flyouts/**`.

**Goal:** the settings and player surfaces fully integrated: every setting bound, every player action wired, the
player page assembled from the U5 controls.

**Exit criteria:** U8 contracts DONE; settings round-trip and restart-required behaviour verified; player page driven
with real playback; every player menu/dialog action works; user acceptance.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U8-B1 | Settings page | U3, U6 | PENDING |
| U8-B2 | Player page & playback surface | U5-B1, U6 | PENDING |
| U8-B3 | Player controls, pickers & OSD integration | U5-B2..B5, U8-B2 | PENDING |
| U8-B4 | Player menus, dialogs & actions | U3, U5-B5, U8-B2 | PENDING |
| U8-B5 | Windows-only extras retirement (Lively, Xbox shell) | U5-B6 | PENDING |

---

## U8-B1 — Settings page

- **Upstream:** `SettingsPage.xaml(.cs)`, `SettingsViewModel` and all settings contexts.
- **Contract:** `C-PAGE-Settings` (L6).
- **Scope:** every settings section in upstream order, every setting control (toggle, combo, slider, text, button,
  expander, hyperlink), defaults, persistence round-trip, restart-required indicators, reset, about section, privacy
  links (Linux substitute), theme switch, language list (English only + deviation), storage location, library folders.
- **Tasks:**
  1. Enumerate every setting: key, control, default, upstream `file:line`.
  2. Bind each control to the real settings store; verify round-trip.
  3. Implement dependent/disabled states and restart indicators.
  4. Implement about/privacy/open-folder actions with Linux substitutes.
  5. Test: T1 setting mapping; T3 a11y form semantics; T4 each control changed and persisted; T5 store integration;
     T6 themes/scales.
- **Gate:** every upstream setting present and persisted; no dead controls.

## U8-B2 — Player page & playback surface

- **Upstream:** `PlayerPage.xaml(.cs)`, `PlayerElement`, video surface.
- **Contract:** `C-PAGE-Player` (L6).
- **Scope:** video surface (libvlc/wgpu), letterboxing/aspect, fullscreen/PiP/compact, OSD regions, title overlay,
  audio-only layout, error state, loading/buffering indicator, resize handling, cursor hide.
- **Tasks:**
  1. Enumerate upstream layout regions and their visibility per media type.
  2. Wire the video output bridge and resize/aspect handling.
  3. Implement OSD regions and layering (controls, title, notifications).
  4. Implement window mode transitions from the player page.
  5. Test: T1 layout math; T3 a11y; T4 real fixture playback; T6 aspect ratios/widths; T7 video frame path.
- **Gate:** video plays in the page; every region appears per media type; no flicker on mode change.

## U8-B3 — Player controls, pickers & OSD integration

- **Upstream:** `PlayerControls` regions + `ChapterPicker`, `CompositeTrackPicker`, `VolumeControl`, `PlaybackSpeedControl` inside the player.
- **Contract:** `C-PAGE-PlayerControls` (L6).
- **Scope:** integrate the U5 widgets into the player page, OSD auto-hide, keyboard shortcuts, all buttons wired to real contexts, responsive layouts.
- **Tasks:**
  1. Assemble controls into the OSD region.
  2. Wire every command to PlayerService/contexts.
  3. Verify OSD timing and responsive breakpoints.
  4. Test: T4 playback + controls; T5 contexts; T6 widths.
- **Gate:** every control works during playback; OSD verified.

## U8-B4 — Player menus, dialogs & actions

- **Upstream:** `Screenbox/Flyouts/**` (MediaMenuFlyout…), player dialogs, open file/URL dialogs.
- **Contract:** `C-PAGE-PlayerMenus` (L6).
- **Scope:** playback options, audio/subtitle track menus, speed menu, chapters, properties, cast, open file/URL, error
  retry, every MediaMenuFlyout action.
- **Tasks:**
  1. Enumerate every menu and item with its command and enablement.
  2. Wire each to the real service.
  3. Implement dialogs (open file/URL, properties, chapters).
  4. Test: T4 every item; T5 effects on playback; T3 a11y.
- **Gate:** every upstream player menu item works or has an approved deviation.

## U8-B5 — Windows-only extras retirement (Lively wallpaper, Xbox shell)

- **Upstream:** `LivelyWallpaperSelector`, `LivelyWebWallpaperPlayer`, WebView2 (where Lively-only), `SystemInformation.IsXbox`
  device-family branches, Xbox shell code paths, taskbar/jump-list integration.
- **Contract:** `C-EXTRA-WindowsOnly` (L0 inventory + explicit not-ported deviation).
- **Scope:** do **not** port Windows-only extras. No Lively code, selector UI, route or settings key in the Rust app;
  no Xbox shell code; no taskbar integration. No substitute unless the user asks.
- **Tasks:**
  1. Inventory each extra with upstream `file:line` and classify it `EXTRA`.
  2. Confirm no Rust implementation and no UI entry point remains; remove dead placeholders and settings keys. The
     Xbox device-family branch is not ported: the app takes the desktop path. Lively-only WebView2 code is dropped.
  3. Record the not-ported deviation in `LINUX-SPECIFIC.md` §10 and the migration notes.
  4. Test: a guard test that forbidden identifiers/strings do not exist in the production path; unknown settings keys
     are ignored safely on load/save.
- **Gate:** zero Lively/Xbox code or UI in the app; deviation recorded; user sign-off.

---

## Phase U8 gate

U8-B1..B5 DONE; settings fully bound; player page driven with a real fixture; every menu action verified or deviated;
user acceptance; `context/ui-design.md` § settings/player updated.