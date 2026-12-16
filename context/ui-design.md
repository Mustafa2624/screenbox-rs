# Context — UI Design, Pages, Controls, Input & Player UX

> Inventory facts verified from `/home/zain/Projects/screenbox/Screenbox` at P0-B1; complete token/accelerator tables are
> generated/diffed in P6-B1 and P6-B3 (this file is the canonical home for them once produced).

## 1. Visual system (upstream)

- Fluent Design / WinUI 3 look: light/dark/system themes (`General/Theme`, `ElementTheme`), acrylic/Mica-like surfaces,
  rounded cards, subtle strokes, Fluent iconography via two bundled fonts: `Screenbox/Assets/Fonts/ScreenboxFluentIcons.ttf`
  and `ScreenboxMDL2Assets.ttf`; icon glyphs referenced in XAML as `FontIcon Glyph="&#x....;"`/`SymbolIcon`.
- Style sources: `Screenbox/Styles/` (7 files, 2,455 lines: Theme/Colors/Typography/Controls etc.) and
  `Screenbox.UI/Themes/` (25 files, 4,362 lines incl. custom controls/animations).
- Animations: Composition/implicit animations in `Screenbox.UI` and XAML theme transitions (page transitions, menu
  flyouts, connected animation media→player, list item reveal); honor reduce-motion in the port.
- Adaptive layout: XAML `VisualStateManager`/`AdaptiveTrigger` breakpoints per page (NavigationView compact/expanded/
  minimal pane, player overlay layouts, settings/pages responsiveness). Extract exact `MinWindowWidth` values in P6-B1
  (TBD table).
- **English only (LTR).** No RTL mirroring is in scope (scope decision 2026-12-16); keep left/right layout
  decisions phrased logically where natural, but no RTL flag or RTL golden is required. The upstream RTL locales
  (`ar-SA`, `he-IL`) are not extracted.
- **Assets & licences:** see `context/assets.md` for the inventory and per-batch copy plan (fonts for P6-B1, icons/
  artwork for P8-B2, Music Tunnel visualizer for P7-B13). Nothing is copied into the workspace yet.
- **Design tokens** (palette, radii, elevation, heights, paddings, focus stroke, animation durations/easings, type ramp):
  TBD extraction in P6-B1 into this file as JSON/tables with source line refs.

## 2. Pages (24 XAML page pairs)

Top-level `Screenbox/Pages/*.xaml` (18):
- `MainPage` — shell: NavigationView, custom title bar, search box, frame/content, mini player/notifications.
- `HomePage` — recent cards + playlists section.
- `VideosPage`, `AllVideosPage`, `FolderViewPage`, `FolderListViewPage`.
- `MusicPage`, `SongsPage`, `AlbumsPage`, `ArtistsPage`, `AlbumDetailsPage`, `ArtistDetailsPage`.
- `PlaylistsPage`, `PlaylistDetailsPage`.
- `SearchResultPage` (grouped landing).
- `NetworkPage`.
- `PlayQueuePage`.
- `SettingsPage`.
Search category pages `Screenbox/Pages/Search/*.xaml` (6): `ArtistSearchResultPage`, `AlbumSearchResultPage`,
`SongSearchResultPage`, `VideoSearchResultPage`, `PlaylistSearchResultPage` (+ audit names in P7-B6).
Player: `Screenbox/Pages/PlayerPage.xaml` (1,049 lines XAML) + `PlayerPage.xaml.cs`; overlays/modes normal, fullscreen,
compact overlay (PiP), mini, audio-only, visualizer background; hosted video surface via `Controls/PlayerElement`.

Route/ViewModel→Page map: see `architecture.md` §2 (22 routes from `App.xaml.cs:169–191`); `PlayerPage` and `MainPage`
are shell/overlay routes, not in that 22-entry ViewModel map.

## 3. Controls, dialogs, flyouts, behaviors (inventory)

- `Screenbox/Controls/` 19 XAML pairs (6,535 lines), largest: `PlayerControls.xaml` (749 lines),
  `PlayerElement.xaml`, `SeekBar`, `VolumeControl`, `CompositeTrackPicker`, `ChapterPicker`, `PlaybackSpeedControl`,
  `TimeDisplay`, `SelectionBarControl`, `NotificationView`, `PropertiesView`, `MediaListViewItem`,
  `CommonGridViewItem`, `PlayQueueControl`, `CastControl`, Lively/audio-visual selector + player controls.
- `Screenbox/Dialogs/` 14 files (511 lines): properties, set options, playlist dialogs, login dialog, confirmations
  (audit exact names P7-B12).
- `Screenbox/Flyouts/` 2 files (385 lines): `MediaMenuFlyout`, playlist panel/flyout (audit P7-B12/P7-B8).
- `Screenbox/Commands/` 7 files (518 lines): `ShowPropertiesCommand`, `OpenWithCommand`, `OpenInFileExplorerCommand`,
  `OpenUrlCommand`, `SetPlaybackOptionsCommand`?, frame capture/copy commands (audit complete list P7-B12).
- `Screenbox/Behaviors/` 16 files (1,598 lines) — XAML behaviors (keyboard, drag/drop, selection, animations, etc.);
  each is re-expressed in widget/input code (P6-B2/B3), none are ported as a generic behavior framework.

## 4. Keyboard accelerators & shortcuts (from source audit; full table diffed in P6-B3)

Global/shell (MainPage + NavigationView + commands):

| Keys | Action |
|---|---|
| `Ctrl+H` | Home |
| `Ctrl+U` / `Ctrl+D` / `Ctrl+N`? (audit exact nav set in P6-B3; audit recorded Ctrl+H/U/D/N/Q/P/G) | Navigate sections (Music/Videos/Playlists/Queue/Settings etc. — confirm mapping from XAML) |
| `Ctrl+E` | Toggle navigation pane |
| `Ctrl+F` | Focus search |
| `Ctrl+O` | Open file(s) |
| `Ctrl+I` | Properties / media info |
| `Ctrl+K` | Cast |
| `Ctrl+S` | Shuffle toggle |
| `Ctrl+R` | Repeat toggle |
| `F3` | Open in file explorer (menu item, MediaMenuFlyout) |
| `F` / `F11` | Fullscreen toggle (player) |
| `Escape` | Exit fullscreen / close overlay/dialog |
| `Ctrl+M` | Mini/compact overlay (PiP) toggle |
| `P` or `K` | Play/pause toggle |
| `Shift+P` / `PageUp` | Previous |
| `Shift+N` / `PageDown` | Next |
| `Left`/`Right` (+ `Ctrl`/`Shift` modifiers), `J`/`L` | Seek backward/forward (step variants: RewindStep/FastForwardStep; modifier variants per `PlayerPage.xaml` handlers) |
| `,` / `.` | Step one frame backward/forward |
| `Shift+,` / `Shift+.` | Decrease/increase playback rate |
| `+`/`-` (OEM plus/minus), `Add`/`Subtract`, `Up`/`Down` | Volume up/down |
| `M` | Mute toggle |
| `C` | Subtitles toggle? (audit exact; `KeyboardResources.resw` labels) |
| `Ctrl++` / `Ctrl+-` and `1`,`2`,`3`,`4` | Window resize presets? (audit exact `PlayerPage`/`WindowService` mapping) |
| Numpad `0`–`9`, `Home`, `End` | Seek to percentage (10% steps/0%/100%) |

The authoritative table (scope, modifiers, key, handler id, enabled condition, i18n label) is extracted in P6-B3 from
all XAML `<KeyboardAccelerator>` declarations (`MainPage`, `PlayerPage`, `PlayerControls`, `PlayQueueControl`,
`SelectionBarControl`, dialogs/flyouts) and code-behind handlers; P6-B3 gate requires a table diff test against the
source extraction. Localization labels live in `KeyboardResources.resw` (113 keys).

## 5. Pointer / touch / gestures (verified sources)

- Player page `PlayerPage.xaml.cs`/`PlayerElement.xaml.cs`: click/double-click (show/toggle controls, fullscreen),
  pointer move wakes controls, auto-hide timer (`Player/ControlsHideDelay` default 3 s, `Player/ShowControls` true),
  touchpad/touch gesture state machine in `TouchpadHelper` mapped by `PlayerSettingsContext` gesture keys
  (`Player/Gesture/*`): Tap=PlayPause, SwipeUp=IncreaseVolume, SwipeDown=DecreaseVolume, SwipeLeft=Rewind,
  SwipeRight=FastForward on desktop; SlideVertical/SlideHorizontal/PressAndHold bools default true (press-and-hold
  speeds up playback per upstream handler, verify exact multiplier in P7-B10); configurable to `PlaybackActionKind`.
- Selection: Ctrl/Shift click ranges, Ctrl+A, selection bar actions; drag/drop media files into app/player; context menu
  on right-click; item double-click/Enter play behavior.
- Input test constraint: XTEST injection works on X11/Xwayland (`WINIT_UNIX_BACKEND=x11`/unset Wayland for E2E).

## 6. Player UX & modes

- Normal window player page: video surface + overlay top bar (back, title/artist, menu) + bottom `PlayerControls`
  (play/pause, prev/next, seek bar with time/chapters, volume, playback rate, repeat/shuffle, subtitles/audio pickers,
  chapters, fullscreen/PiP, more) + OSD (`PlayerOsdUpdateMessage`).
- Fullscreen, compact overlay/PiP (always-on-top small window), mini (now-playing bar), audio-only (artwork/metadata
  layout), visualizer background (`AudioVisualSelector`, Music Tunnel asset).
- `Player/AutoResize` (`PlayerAutoResizeOption` default Never) resizes window to video dimensions per option; audio-only
  toggles video surface off; controls visibility timers/overrides; title/artist/metadata binding via playback metadata.

## 7. Linux platform differences to document in parity matrix

- Lively Wallpaper → in-app wgpu visualizer + optional wallpaper window mode (compositor-dependent).
- WinUI Acrylic/Mica → custom translucent/gradient layered surfaces in wgpu (no compositor blur dependency; if blur
  requested via portal, optional enhancement only).
- System title bar/chrome via winit CSD on Wayland; caption button layout platform-conventional.
- File pickers via XDG desktop portal or `rfd`; open-folder via `org.freedesktop.FileManager1`/`xdg-open`.
- Xbox/gamepad/removable-Xbox-storage UI paths dropped; gamepad support optional (document).
