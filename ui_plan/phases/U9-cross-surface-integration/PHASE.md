# Phase U9 — Cross-surface integration

**Part:** II (integration) · **Status:** PENDING · **Depends on:** U6, U7, U8
**Upstream spec:** `Screenbox/Behaviors/**`, `Screenbox/Helpers/**`, `Screenbox/Services/**`,
`Screenbox.Core/Coordinators/**`, `Screenbox/App.xaml.cs`, `Screenbox/Program.cs`.

**Goal:** everything that spans more than one surface: drag & drop, accelerators, gamepad, mini-player/PiP, platform
UI and cross-page flows. This is the last place where components can disagree with each other.

**Exit criteria:** U9 contracts DONE; DnD matrix verified; accelerator scope matrix verified; window modes consistent
across pages; platform UI (MPRIS, notifications, activation) working; cross-page state consistent.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U9-B1 | Drag & drop across pages | U2, U7 | PENDING |
| U9-B2 | Keyboard accelerators, gamepad & focus | U1-B5, U7, U8 | PENDING |
| U9-B3 | Mini-player, PiP & window modes | U1-B2, U8-B2 | PENDING |
| U9-B4 | Platform UI integration | U6, U8 | PENDING |
| U9-B5 | Cross-page dialogs, flows & state consistency | U7, U8 | PENDING |

---

## U9-B1 — Drag & drop across pages

- **Upstream:** drag/drop behaviours, file pickers, playlist drop targets.
- **Rust:** `screenbox-ui::input::pointer`, `screenbox-app::shell`, page drop zones.
- **Contract:** `C-X-DragDrop` (L6).
- **Scope:** drag media items/files from list to queue/playlist/player; drop targets and highlight states; drag
  ghost/thumbnail; cancel (Escape); external file drop from the OS; unsupported payload handling. Wayland data
  device is the primary path, X11 fallback; external DnD is deferred only with a recorded reason (`LINUX-SPECIFIC.md` §4).
- **Tests:** T1 payload model; T3 a11y alternatives (menu actions exist); T4 drag sequences in gallery/app; T5 queue/
  playlist services; T6 X11/Wayland (external DnD may be deferred on Wayland with a reason).
- **Gate:** every drop target driven; external DnD verified or deferred.

## U9-B2 — Keyboard accelerators, gamepad & focus

- **Upstream:** every `KeyboardAccelerator`, access key, `GamepadXYNavigationBehavior`, focus order in each page.
- **Contract:** `C-X-Input` (L6).
- **Scope:** full accelerator table with scopes, global vs page vs focused-control; access keys and underlines; gamepad
  navigation across every page; focus trap/restore; shortcut cheat sheet if upstream has one.
- **Tests:** T1 resolver conflicts; T3 keyboard-only full traversal per page; T4 accelerator matrix; T6 gamepad; T8
  legacy input findings.
- **Gate:** keyboard-only traversal of every page passes; accelerator matrix 100 %.

## U9-B3 — Mini-player, PiP & window modes

- **Upstream:** `MainPage` player mini-bar/restore, window modes, fullscreen, compact overlay.
- **Contract:** `C-X-WindowModes` (L6).
- **Scope:** enter/leave mini-player from every page, restore to player page, PiP window, fullscreen, compact, state
  preservation (playback position, queue, page), titlebar interplay, bounds save/restore. Under a tiling
  compositor (Hyprland): dialogs float, PiP/fullscreen are toplevels, maximize/minimize are compositor-owned
  (`LINUX-SPECIFIC.md` §1). On Wayland the client cannot place or restore window positions; that is compositor policy.
- **Tests:** T1 mode state machine; T3 a11y; T4 each transition; T6 monitors/scale; T8 legacy window findings.
- **Gate:** every transition driven; no state loss; no off-screen window.

## U9-B4 — Platform UI integration

- **Upstream:** media transport, notifications, file activation, single instance, display request.
- **Contract:** `C-X-Platform` (L6).
- **Scope:** MPRIS2 metadata/controls reflected in UI state and vice versa; desktop notifications; file association activation opens the right page; single-instance forwarding; screen-saver inhibitor indicator if
  upstream shows one. Every desktop action goes through a freedesktop interface (portal, D-Bus, xdg-open), never a
  Windows API (`LINUX-SPECIFIC.md` §2).
- **Tests:** T1 mappings; T4 playerctl/dbus commands reflected in UI; T4 second launch forwards; T5 platform services with fakes; T8 regressions.
- **Gate:** UI and platform controls stay in sync both directions. The services behind this UI are completed in
  U10-B1..B5; this batch verifies the UI side only.

## U9-B5 — Cross-page dialogs, flows & state consistency

- **Upstream:** dialogs invoked from several pages, navigation state, queue/playback shared state.
- **Contract:** `C-X-Flows` (L6).
- **Scope:** shared dialogs (add to playlist, delete, properties), navigation from dialogs, selection cleared after
  action, queue/player state consistent across pages, back navigation restoring filters/scroll/selection.
- **Tests:** T1 shared-state reducers; T4 flows started from each entry point; T5 services; T6 widths.
- **Gate:** every flow entry point driven; state consistent after each.

---

## Phase U9 gate

U9-B1..B5 DONE; full input matrix; DnD matrix; window mode matrix; platform UI sync; user acceptance.