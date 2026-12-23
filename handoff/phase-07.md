> **Authority note (2026-12-23):** historical ledger. P6 delivered (acceptance re-verified by `ui_plan` U0–U5);
> P7–P10 are frozen and superseded by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`). Live status lives in
> `ui_plan/LEDGER.md` and `handoff/CURRENT.md`.

# Handoff Ledger — Phase 7: Pages, Player Surface & Feature Parity

Plan: `../plan/phase-07-pages-and-features.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P7-B1 | Startup wiring, shell & notifications | PENDING | — |
| P7-B2 | Home page & recent cards | PENDING | — |
| P7-B3 | Video library pages | PENDING | — |
| P7-B4 | Music library pages | PENDING | — |
| P7-B5 | Playlists pages & dialogs | PENDING | — |
| P7-B6 | Search experience | PENDING | — |
| P7-B7 | Network page & streaming | PENDING | — |
| P7-B8 | Play queue UI | PENDING | — |
| P7-B9 | Settings page | PENDING | — |
| P7-B10 | Player page & playback surface | PENDING | — |
| P7-B11 | Player controls, pickers & OSD | PENDING | — |
| P7-B12 | Player menus, dialogs & actions | PENDING | — |
| P7-B13 | Visualizer & Lively-equivalent backgrounds | PENDING | — |

Every batch: real core services in app path, ≥1 scripted injected-input E2E scenario under `tests/e2e/`, goldens under
`tests/golden/p7/`, perf/RSS recording where relevant, context + handoff updates before DONE.

---

## P7-B1 — Startup wiring, shell & notifications

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b1---startup-wiring-shell--notifications
- **What:** production composition root (startup order, DI graph), MainPageViewModel bindings/mini player, notifications
  (NotificationView/VM), activation flags/E2E hooks (`--geometry`, `SBX_E2E`, isolated XDG, fast animations), clean shutdown flush.
- **How:** planned tasks T7.1.1–T7.1.5; real services wired; E2E `shell_startup`; notification trigger + screenshot.
- **Next:** after P5-B1/B2 + P6-B4 + P3-B3 → implement, verify launch/navigation/notifications/clean exit, log startup
  timings, update context, promote P7-B2.

## P7-B2 — Home page & recent cards

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b2---home-page--recent-cards
- **What:** Home layout (recent cards + playlists section, empty/loading/responsive states) bound to `RecentContext`, card
  click/overlay/context actions, placeholder relinking, ShowRecent handling.
- **How:** tasks T7.2.1–T7.2.4; port `HomePageViewModelTests`; E2E `home_recent` seeds all 5 kinds, replay/remove/clear/toggle.
- **Next:** after P7-B1 + P5-B2 → implement + E2E/goldens, update `context/ui-design.md`, promote P7-B3.

## P7-B3 — Video library pages

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b3---video-library-pages
- **What:** Videos landing/folders, AllVideos, FolderView/FolderListView layouts, media item/grid widgets, breadcrumbs/back,
  play/enqueue folder actions, selection bar + context menus, virtualization.
- **How:** tasks T7.3.1–T7.3.4; port video page VM tests; E2E `videos_library` (nested fixture tree, play, multi-select
  enqueue, properties/open-location stubs), goldens.
- **Next:** after P7-B1 + P5-B3 → implement + verify 1k-row scroll ≥ 58 fps, update context, promote P7-B4.

## P7-B4 — Music library pages

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b4---music-library-pages
- **What:** Music landing/Songs/Albums/Artists pages, AlbumDetails/ArtistDetails headers/track lists/links, sort selectors
  (`Values/Songs|Albums/SortOrder`) persisted, unknown album/artist buckets, artwork cache.
- **How:** tasks T7.4.1–T7.4.4; port music page VM tests; E2E `music_library` (counts/orderings/persistence/details/play/
  enqueue, header layout), goldens + artwork cache RSS stress.
- **Next:** after P7-B1 + P5-B3 → implement + E2E, update context, promote P7-B5.

## P7-B5 — Playlists pages & dialogs

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b5---playlists-pages--dialogs
- **What:** Playlists landing (collage cards, create/rename/delete/export), PlaylistDetails (header, Play/Shuffle/Enqueue,
  item list, reorder if upstream, remove, selection), add-to-playlist flyout, dialogs, thumbnail refresh.
- **How:** tasks T7.5.1–T7.5.4; port playlist VM tests; E2E `playlists_crud` (create/add/reorder/remove/export M3U8/
  rename/delete/restart), collage file check, goldens.
- **Next:** after P7-B1 + P3-B4 → implement + E2E, update `context/persistence.md` export format, promote P7-B6.

## P7-B6 — Search experience

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b6---search-experience
- **What:** Shell AutoSuggestBox (Ctrl+F, suggestions, keyboard nav, debounce), grouped search results + 6 category pages,
  suggestion actions, empty/loading states.
- **How:** tasks T7.6.1–T7.6.4; port search VM tests; E2E `search_flow` with injected typing, suggestions, results,
  category pages, play result; goldens.
- **Next:** after P7-B1 + P3-B5 → implement + E2E, verify 50k search budget, update context, promote P7-B7.

## P7-B7 — Network page & streaming

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b7---network-page--streaming
- **What:** Network page (locations list/open stream/empty states), OpenUrl dialog/validation/credentials/history,
  streaming UX (buffering, errors, login dialog), network page wiring to P8-B3 backend.
- **How:** tasks T7.7.1–T7.7.4; local HTTP fixture server E2E `network_stream` (play/seek/pause/bad URL error); auth
  login dialog unit tests; goldens.
- **Next:** after P7-B1 + P4-B4 + P8-B3 (contract can be stubbed earlier, final gate needs P8-B3 DONE) → implement +
  E2E, update playback context, promote P7-B8.

## P7-B8 — Play queue UI

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b8---play-queue-ui
- **What:** PlayQueuePage (header, virtualized slot list, current indicator, origin badges, drag reorder if upstream,
  remove/insert-next/clear, context menus, selection), queue panel/flyout, live context bindings/scroll-into-view.
- **How:** tasks T7.8.1–T7.8.4; port page/panel VM tests; E2E `play_queue` (enqueue album+single, jump, remove current,
  insert next, shuffle/repeat, reorder, clear); 1k-queue scroll perf; goldens.
- **Next:** after P7-B1 + P4-B6 → implement + E2E, verify coordinator parity, update context, promote P7-B9.

## P7-B9 — Settings page

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b9---settings-page
- **What:** Full Settings layout (General/Library/Player/Playback/Advanced sections, every control/binding/description,
  relaunch flags), two-way context bindings with conversions/clamps, live theme (language picker hidden while only en-US
ships), frame-capture folder &
  Lively path pickers, global args validation.
- **How:** tasks T7.9.1–T7.9.4; port SettingsPageViewModel tests; exhaustive key→control test; E2E `settings_page` toggles/
  theme/steps/folder + restart persistence; section goldens light/dark.
- **Next:** after P7-B1 + P3-B3 → implement + E2E, finalize settings UI mapping in `context/persistence.md`, promote P7-B10.

## P7-B10 — Player page & playback surface

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b10---player-page--playback-surface
- **What:** Player page layout in all modes (video/audio-only/visualizer slot/overlays/loading/error), PlayerPageViewModel
  behaviors (auto-hide controls, pointer wake, playback session, auto-resize window option, title updates, background
  playback), PlayerElement gestures, fullscreen/PiP/mini transitions via WindowService, display inhibitor.
- **How:** tasks T7.10.1–T7.10.5; port page/element VM tests; E2E `player_core` (video frames, controls auto-hide,
  navigate away/back, fullscreen/resize, PiP, Esc/close, audio-only, inhibitor mock) + perf/RSS capture; goldens.
- **Next:** after P7-B1 + P4-B5/B6 → implement + E2E on Wayland/X11, record playback baseline, update context, promote P7-B11.

## P7-B11 — Player controls, pickers & OSD

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b11---player-controls-pickers--osd
- **What:** Transport bar (play/pause/prev/next, SeekBar w/ chapters/tooltips/time display, volume popup/mute, rate,
  shuffle/repeat, track/chapter pickers, fullscreen/PiP/more, overflow), state/interaction VMs, CompositeTrackPicker/
  ChapterPicker/PlaybackSpeed, OSD messages/timers/overrides.
- **How:** tasks T7.11.1–T7.11.5; port SeekBar/PlayerControls/Volume/Chapter VM tests; E2E `player_controls` with MKV
  2-audio/2-sub/chapters fixture (seek drag, volume keys, speed, tracks, chapter, repeat/shuffle, remaining time, OSD,
  menu-open override); goldens.
- **Next:** after P7-B10 → implement + E2E, verify seek latency budgets, update context, promote P7-B12.

## P7-B12 — Player menus, dialogs & actions

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b12---player-menus-dialogs--actions
- **What:** MediaMenuFlyout matrix per surface, Properties dialog (`PropertiesView`/`PropertyViewModel`), SetOptions
  dialog + option update flow, VlcLogin dialog round-trip, frame capture flow + open-folder action, open-with/open-location.
- **How:** tasks T7.12.1–T7.12.5; port property/command tests; E2E `player_actions` (metadata dialog, options validation/
  apply, frame capture file check, load subtitle, menu visibility matrix, login stub); goldens.
- **Next:** after P7-B10/B11 → implement + E2E, update ui/playback context, promote P7-B13.

## P7-B13 — Visualizer & Lively-equivalent backgrounds

- **Status:** PENDING · **Plan:** ../plan/phase-07-pages-and-features.md#p7-b13---visualizer--lively-equivalent-backgrounds
- **What:** AudioVisualSelector UX, Music Tunnel visualizer renderer (webview vs wgpu port decision, audio-reactive),
  `VisualizerBackground` provider + Linux wallpaper/background substitutes, PCM audio tap + FFT, settings integration.
- **How:** tasks T7.13.1–T7.13.5; deterministic synthetic-spectrum golden; E2E `visualizer` (play audio → non-static
  frames, switch option, pause idles); CPU/RSS/fps measurement; license notes.
- **Next:** after P7-B10 → implement + measure, document approach/compositor support in context/THIRD_PARTY, Phase 7
  complete → promote P8-B1.


## UI rules

Active UI rules: `ui_plan/PROTOCOL.md` + `ui_plan/contracts/` (see `AGENTS.md`). The legacy P6 summary was removed from the tree on 2026-12-23.
