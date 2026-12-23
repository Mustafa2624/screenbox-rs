# Phase U5 — Player surface parity

**Part:** I (compare & fix) · **Status:** PENDING · **Depends on:** U0 (contracts), U1/U2/U3 for shell, lists, controls used inside
**Upstream spec:** `Screenbox/Controls/{PlayerControls,PlayerElement,SeekBar,ChapterProgressBar,ChapterPickerControl,VolumeControl,TimeDisplay,PlaybackSpeedControl,PlayQueueControl,PropertiesView,CompositeTrackPicker,CastControl,ErrorInfo,NotificationView}.xaml(.cs)`,
`Screenbox/Pages/PlayerPage.xaml(.cs)`, `Screenbox.Core/ViewModels/Player*ViewModel`.

**Goal:** every player control at L6 against the real playback service.

**Exit criteria:** U5 contracts DONE; player controls driven against a real media fixture; OSD timing/auto-hide verified;
AccessKit transport semantics verified; user acceptance.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U5-B1 | PlayerControls & OSD | U0, U1 | PENDING |
| U5-B2 | SeekBar, ChapterProgressBar & TimeDisplay | U0 | PENDING |
| U5-B3 | Volume & playback speed | U0 | PENDING |
| U5-B4 | PlayQueueControl | U2, U0 | PENDING |
| U5-B5 | PropertiesView, ChapterPicker & CompositeTrackPicker | U0 | PENDING |
| U5-B6 | NotificationView, CastControl, ErrorInfo & visualizer surfaces | U4, U0 | PENDING |

---

## U5-B1 — PlayerControls & OSD

- **Upstream:** `PlayerControls.xaml(.cs)`, `PlayerPage.xaml` overlay regions.
- **Rust:** `screenbox-app::player`, `screenbox-ui` player widgets.
- **Contract:** `C-PLR-PlayerControls` (L6).
- **Scope:** transport buttons (play/pause, previous, next, seek back/forward, stop), title/subtitle, fullscreen,
  mini-player, volume, speed, queue, properties, OSD show/hide timers, pointer movement wake, auto-hide while playing,
  always visible when paused, keyboard shortcuts, compact width layouts, AccessKit transport semantics.

### Tasks

1. **T-U5-B1-1** Enumerate every control in the upstream player bar with its visibility conditions per player state.
2. **T-U5-B1-2** Implement the state matrix: playing/paused/buffering/ended/error/no-media, live/seekable, audio/video.
3. **T-U5-B1-3** OSD auto-hide timing, wake on pointer/keyboard, hide cursor.
4. **T-U5-B1-4** Responsive layout: which controls drop at which widths exactly as upstream.
5. **T-U5-B1-5** Wire commands to the real PlayerService/contexts; no fake state.
6. **T-U5-B1-6** AccessKit: buttons with names, slider values, state changes announced.

### Test matrix

T1 state matrix; T3 a11y; T4 gallery + real fixture playback; T5 PlayerService integration; T6 widths; T8 legacy player items.

### Gate

Every transport action works against a real fixture; OSD timing verified; auditor sign-off.

---

## U5-B2 — SeekBar, ChapterProgressBar & TimeDisplay

- **Upstream:** `SeekBar.xaml(.cs)`, `CustomSlider.cs`, `ChapterProgressBar.xaml(.cs)`, `TimeDisplay.xaml(.cs)`.
- **Rust:** player widgets.
- **Contracts:** `C-PLR-SeekBar`, `C-PLR-TimeDisplay` (L6).
- **Scope:** buffered vs played ranges, thumb states, chapter markers, drag preview time, seek on release vs live,
  keyboard seek steps, elapsed/remaining toggle, duration formatting (h:mm:ss and negative), live stream behaviour.

### Tasks

1. **T-U5-B2-1** Enumerate upstream states and properties.
2. **T-U5-B2-2** Implement ranges, markers, hover preview, drag behaviour.
3. **T-U5-B2-3** Keyboard steps and a11y value/range.
4. **T-U5-B2-4** Time formatting incl. hour edge cases, remaining mode, unknown duration.

### Test matrix

T1 formatting/range math; T2 seek invariants; T3 a11y; T4 drag and keyboard; T5 real playback; T8 legacy seek items.

### Gate

Seek and chapter markers correct; formatting table complete; auditor sign-off.

---

## U5-B3 — Volume & playback speed

- **Upstream:** `VolumeControl.xaml(.cs)`, `PlaybackSpeedControl.xaml(.cs)`.
- **Rust:** player widgets.
- **Contracts:** `C-PLR-Volume`, `C-PLR-Speed` (L6).
- **Scope:** volume slider, mute toggle and icon states, speed popup/list, rate labels, reset, per-item check state,
  keyboard steps, a11y.

### Tasks

1. **T-U5-B3-1** Enumerate upstream volume/speed states and steps.
2. **T-U5-B3-2** Implement slider + mute + icon mapping.
3. **T-U5-B3-3** Implement speed popup with checked current value.
4. **T-U5-B3-4** a11y roles/values.

### Test matrix

T1 value mapping; T3 a11y; T4 gallery; T5 playback service; T8 legacy items.

### Gate

Mute/volume interplay verified; speed applies to playback; auditor sign-off.

---

## U5-B4 — PlayQueueControl

- **Upstream:** `PlayQueueControl.xaml(.cs)`, `PlayQueuePage.xaml`, queue ViewModels.
- **Rust:** `screenbox-app::player` + `screenbox-ui` list primitives.
- **Contract:** `C-PLR-PlayQueue` (L6).
- **Scope:** queue list, current item indicator, reorder/drag, remove, clear, jump to item, empty state, context menu
  actions, keyboard, virtualization, a11y.

### Tasks

1. **T-U5-B4-1** Enumerate upstream queue actions and enablement.
2. **T-U5-B4-2** Implement list + current-item highlight + auto-scroll.
3. **T-U5-B4-3** Reorder/remove/clear with real queue service.
4. **T-U5-B4-4** Context menu actions parity.
5. **T-U5-B4-5** a11y list semantics and current item.

### Test matrix

T1 queue reducer; T3 a11y; T4 drag reorder; T5 QueueService; T7 long queue; T8 legacy items.

### Gate

Every queue action works; reorder verified; auditor sign-off.

---

## U5-B5 — PropertiesView, ChapterPicker & CompositeTrackPicker

- **Upstream:** `PropertiesView.xaml(.cs)`, `ChapterPickerControl`, `CompositeTrackPicker`.
- **Rust:** player widgets/dialogs.
- **Contracts:** `C-PLR-Properties`, `C-PLR-TrackPicker` (L6).
- **Scope:** properties table (file, codec, resolution, bitrate, tracks…), copy action, chapter list with seek,
  audio/subtitle track selection, closed-caption state, a11y.

### Tasks

1. **T-U5-B5-1** Enumerate every property row and its source.
2. **T-U5-B5-2** Implement the properties table with values from the media/metadata service.
3. **T-U5-B5-3** Chapter list selection seeks the player.
4. **T-U5-B5-4** Track pickers: audio/subtitle lists, selection, off option, apply to playback.
5. **T-U5-B5-5** a11y table/list semantics.

### Test matrix

T1 row model; T3 a11y; T4 gallery with fixture; T5 real metadata; T8 legacy items.

### Gate

Every row populated from real data; track switching works; auditor sign-off.

---

## U5-B6 — NotificationView, CastControl, ErrorInfo & visualizer

- **Upstream:** `NotificationView.xaml(.cs)`, `CastControl.xaml(.cs)`, `ErrorInfo.xaml(.cs)`, visualizer assets.
- **Rust:** `screenbox-app::visualizer`, `screenbox-ui::widgets::feedback`.
- **Contracts:** `C-PLR-Notification`, `C-PLR-Cast`, `C-PLR-ErrorInfo`, `C-VIS-Visualizer` (levels per formula).
- **Scope:** notification content/actions/close/timer (feeds U6-B3), cast device list (deviation for Linux renderers),
  error info with retry/close, core visualizer. Lively wallpaper hosting is an EXTRA and is not ported (U8-B5).

### Tasks

1. **T-U5-B6-1** NotificationView anatomy and actions; hand off behaviour to U6-B3.
2. **T-U5-B6-2** CastControl against libvlc renderer discovery; document Linux substitute.
3. **T-U5-B6-3** ErrorInfo severity/details/retry.
4. **T-U5-B6-4** Visualizer: upstream behaviour and required level; no Lively host.
5. **T-U5-B6-5** a11y for all.

### Test matrix

T1 content model; T3 a11y; T4 gallery; T5 renderer discovery fake; T8 legacy items.

### Gate

Legacy items covered; deviations approved; auditor sign-off.

---

## Phase U5 gate

U5-B1..B6 DONE; player surface driven with a real fixture; OSD and queue verified; deviations approved; user acceptance;
`context/ui-design.md` § player updated.