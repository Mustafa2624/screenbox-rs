# Upstream UI map

**Source:** `/home/zain/Projects/screenbox` @ `e267e222`. This file is the starting inventory; U0-B1 completes and
verifies it and writes the machine-readable version to `ui_plan/generated/upstream-usage.md`.

## 1. Upstream UI surface

- **Pages (25):** Home, Music, Videos, AllVideos, Playlists, PlaylistDetails, Albums, AlbumDetails, Artists,
  ArtistDetails, Songs, FolderView, FolderListView, Network, PlayQueue, Settings, Player, Search, plus MainPage.
- **App controls (~24):** CastControl, ChapterPickerControl, ChapterProgressBar, CommonGridViewItem,
  CompositeTrackPicker, CustomSlider, ErrorInfo, LivelyWallpaperSelector, LivelyWebWallpaperPlayer,
  MediaListViewItem, NotificationView, PlaybackSpeedControl, PlayerControls, PlayerElement, PlayQueueControl,
  PropertiesView, SeekBar, SelectionBarControl, TimeDisplay, VolumeControl.
- **Screenbox.UI controls:** NavigationViewEx, CommandBarEx, SplitButtonEx, ContentUnavailableView, TitleBar,
  Primitives.
- **Styles:** Button, CommandBar, Flyout, Icon, ItemContainer, NavigationView, Progress.
- **Supporting folders:** Templates, Flyouts, Dialogs, Behaviors (18 behaviour files), Converters, Triggers,
  Helpers, Themes, Assets (Icons/Fonts/Animations).
- **Raw scan (initial):** 69 XAML files, 128 distinct custom tags. Most used: `interactivity:Interaction` (31 files),
  `ui:IsEqualStateTrigger` (22), `behaviors:OverflowTextToolTipBehavior` (19), `behaviors:ListViewContextBehavior`
  (18), `flyouts:MediaMenuFlyout` (18), `behaviors:AutoFocusBehavior` (15), `behaviors:BringIntoViewWithOffsetBehavior`
  (12), `commands:BindableCommand` (11), `templates:GridViewItemTemplates` (10), `behaviors:GamepadXYNavigationBehavior`
  (9).

## 2. Component -> phase assignment (initial)

| Upstream surface | Rust owner (current) | Required level | Phase |
|---|---|---|---|
| NavigationView / NavigationViewEx, TitleBar, CommandBarEx, page frame, BreadcrumbBar | `screenbox-ui::shell`, `screenbox-ui::widgets::navigation`, `command_bar` | L6 | U1 |
| ListView, GridView, ItemsRepeater, GroupedListView, CommonGridViewItem, MediaListViewItem, SelectionBarControl, ScrollView | `screenbox-ui::widgets::{collections, scroll}` | L6 | U2 |
| TextBox, PasswordBox, AutoSuggestBox, SearchBox, ComboBox, Slider, CheckBox, RadioButton, ToggleSwitch | `screenbox-ui::widgets::{input, selection}` | L6 | U3 |
| MenuFlyout, MediaMenuFlyout, MenuFlyoutSubItem, RadioMenuFlyoutItem, context menus, ToolTip | `screenbox-ui::widgets::menu` | L6 | U3 |
| ContentDialog, Flyout, TeachingTip | `screenbox-ui::widgets::dialog` | L6 | U3 |
| Button, HyperlinkButton, IconButton/AppBarButton, ToggleButton, RepeatButton, SplitButtonEx, DropDownButton | `screenbox-ui::widgets::button` | L6 | U3 |
| InfoBar, ProgressBar, ProgressRing, PersonPicture, Image, AnimatedIcon | `screenbox-ui::widgets::feedback` | L6 | U4 |
| ContentUnavailableView | `screenbox-ui::widgets::collections` (substitute) | L6 | U4 |
| Animations, transitions, theme resources, tokens | `screenbox-ui::widgets::animation`, `theme`, `tokens` | L6 | U4 |
| PlayerControls, PlayerElement, SeekBar, ChapterProgressBar, ChapterPickerControl, VolumeControl, TimeDisplay, PlaybackSpeedControl | `screenbox-ui` + `screenbox-app::player` | L6 | U5 |
| PlayQueueControl, PropertiesView, NotificationView, CompositeTrackPicker, CastControl, ErrorInfo | `screenbox-app::{player, view_models}` | L6 | U5 |
| LivelyWallpaperSelector / LivelyWebWallpaperPlayer | **not ported** (out-of-scope deviation) | L0 | U8-B5 |
| Shell search, notifications, startup | `screenbox-app::shell`, `search_binding`, `services` | L6 | U6 |
| Pages and their ViewModels | `screenbox-app::pages`, `view_models` | L6 | U7/U8 |
| Behaviors, gamepad navigation, drag & drop, accelerators | `screenbox-ui::input`, `screenbox-app::{input_bindings, shell}` | L6 | U9 |

## 3. Rules

1. Every upstream custom tag in the scan maps to exactly one Rust owner or an approved substitute. An unmapped tag
   is a blocker in U0-B1.
2. A Rust widget with no upstream counterpart is marked `SUBSTITUTE` and needs a deviation note with the upstream
   surface it replaces. A Windows-only EXTRA gets no substitute: it is marked `NOT PORTED` with a deviation.
3. Counts and placements are verified per component in its contract (L0 inventory), not trusted from this table.