# Context — UI Design, Pages, Controls, Input & Player UX

> Inventory facts verified from `/home/zain/Projects/screenbox/Screenbox` at P0-B1; complete token/accelerator tables are
> generated/diffed in P6-B1 and P6-B3 (this file is the canonical home for them once produced).

## 1. Visual system (port)

The port reimplements the Fluent look in `screenbox-ui` (egui/wgpu). Everything below is implemented and
tested; the upstream column points at the file the value was taken from in `/home/zain/Projects/screenbox`
@ `e267e222`.

| Area | Code | Tests |
|---|---|---|
| Tokens | `crates/screenbox-ui/src/tokens.rs` | `tokens::tests`, `tests/tokens_snapshot.rs` |
| Typography | `crates/screenbox-ui/src/typography.rs` | `typography::tests` |
| Fonts | `crates/screenbox-ui/src/fonts.rs` | `tests/icons_fonts.rs` |
| Icons | `crates/screenbox-ui/src/icons.rs` | `tests/icons_fonts.rs` |
| Theme + portal | `crates/screenbox-ui/src/theme.rs` | `theme::tests`, `crates/screenbox-app/tests/p6_b1_theme.rs` |
| Scaling | `crates/screenbox-ui/src/scale.rs` | `scale::tests` |
| Gallery | `crates/screenbox-ui/examples/tokens_gallery.rs` | goldens in `tests/golden/p6-b1/` |

Upstream style sources are `Screenbox/Styles/` (7 files, 2,455 lines: `Button`, `CommandBar`, `Flyout`, `Icon`,
`ItemContainer`, `NavigationView`, `Progress`) and `Screenbox.UI/Controls/` (custom controls and their
`*_themeresources.xaml`). The upstream app does **not** vendor the WinUI resource dictionaries: it consumes them
from the Windows App SDK and overrides only a handful of keys. Where a value is not overridden upstream it is the
standard WinUI 3 / Fluent 2 reference value for the same resource key, and the table says so.

### 1.1 Design tokens (JSON snapshot)

Generated from `DESIGN_TOKENS` in `crates/screenbox-ui/src/tokens.rs`; `tests/tokens_snapshot.rs` fails when this
block and the code drift. Regenerate with:

```
cargo run --offline -p screenbox-ui --example tokens_json -- --fenced
```

```json
{
  "palette_light": {
    "background": "#F3F3F3FF",
    "mica": "#F3F3F3FF",
    "acrylic": "#FCFCFC26",
    "acrylic_fallback": "#F9F9F9FF",
    "card": "#FFFFFFB3",
    "card_secondary": "#FFFFFF80",
    "control": "#FFFFFFB3",
    "control_secondary": "#FFFFFF80",
    "stroke": "#0000000F",
    "stroke_secondary": "#00000009",
    "text_primary": "#000000E4",
    "text_secondary": "#0000009E",
    "text_disabled": "#0000005C",
    "accent": "#005FB8FF",
    "accent_secondary": "#0067C0FF",
    "on_accent": "#FFFFFFFF",
    "hyperlink": "#0067C0FF",
    "error": "#C42B1CFF",
    "warning": "#9D5D00FF",
    "success": "#0F7B0FFF",
    "focus_stroke": "#000000E4",
    "focus_inner": "#FFFFFFB3",
    "shadow": "#00000026"
  },
  "palette_dark": {
    "background": "#202020FF",
    "mica": "#202020FF",
    "acrylic": "#20202080",
    "acrylic_fallback": "#2C2C2CFF",
    "card": "#FFFFFF0D",
    "card_secondary": "#FFFFFF08",
    "control": "#FFFFFF0F",
    "control_secondary": "#FFFFFF1A",
    "stroke": "#FFFFFF12",
    "stroke_secondary": "#FFFFFF18",
    "text_primary": "#FFFFFFFF",
    "text_secondary": "#FFFFFFC5",
    "text_disabled": "#FFFFFF5D",
    "accent": "#60CDFFFF",
    "accent_secondary": "#4CC2FFFF",
    "on_accent": "#000000FF",
    "hyperlink": "#99EBFFFF",
    "error": "#FF99A4FF",
    "warning": "#FCE100FF",
    "success": "#6CCB5FFF",
    "focus_stroke": "#FFFFFFFF",
    "focus_inner": "#000000B3",
    "shadow": "#00000059"
  },
  "palette_high_contrast": {
    "background": "#000000FF",
    "mica": "#000000FF",
    "acrylic": "#000000FF",
    "acrylic_fallback": "#000000FF",
    "card": "#000000FF",
    "card_secondary": "#000000FF",
    "control": "#000000FF",
    "control_secondary": "#000000FF",
    "stroke": "#FFFFFFFF",
    "stroke_secondary": "#FFFFFFFF",
    "text_primary": "#FFFFFFFF",
    "text_secondary": "#FFFFFFFF",
    "text_disabled": "#FFFFFFFF",
    "accent": "#FFFF00FF",
    "accent_secondary": "#FFFF00FF",
    "on_accent": "#000000FF",
    "hyperlink": "#00FFFFFF",
    "error": "#FF8080FF",
    "warning": "#FFFF00FF",
    "success": "#00FF00FF",
    "focus_stroke": "#FFFF00FF",
    "focus_inner": "#000000FF",
    "shadow": "#000000FF"
  },
  "radii": {
    "small": 4,
    "control": 4,
    "medium": 8,
    "large": 12,
    "x_large": 16,
    "circular": 99
  },
  "elevation": {
    "card": {
      "offset_y": 2,
      "blur": 8,
      "spread": 0
    },
    "flyout": {
      "offset_y": 8,
      "blur": 16,
      "spread": 0
    },
    "dialog": {
      "offset_y": 16,
      "blur": 32,
      "spread": 0
    }
  },
  "layout": {
    "control_height_small": 32.0,
    "control_height_medium": 40.0,
    "control_height_large": 48.0,
    "titlebar_standard_height": 32.0,
    "titlebar_tall_height": 48.0,
    "page_header_min_height": 48.0,
    "content_page_padding_x": 56.0,
    "content_page_minimal_padding_x": 16.0,
    "media_page_padding_x": 52.0,
    "media_page_minimal_padding_x": 12.0,
    "top_medium_margin": 12.0,
    "top_large_margin": 16.0,
    "bottom_medium_margin": 12.0,
    "bottom_large_margin": 16.0,
    "content_bottom_margin": 148.0,
    "content_scroll_bottom_margin": 142.0,
    "settings_card_margin_bottom": 4.0,
    "grid_item_width": 168.0,
    "grid_item_thumbnail_height": 160.0,
    "wide_grid_item_width": 232.0,
    "wide_grid_item_thumbnail_height": 128.0,
    "icon_size": 16.0,
    "icon_placeholder_size": 56.0,
    "wide_icon_placeholder_size": 44.0,
    "no_content_icon_size": 128.0,
    "no_content_minimal_icon_size": 96.0,
    "progress_track_height": 2.0
  },
  "focus": {
    "stroke_width": 2,
    "secondary_width": 1,
    "offset": 2,
    "corner_radius": 4
  },
  "motion": {
    "brush_ms": 83,
    "fast_ms": 167,
    "normal_ms": 250,
    "item_ms": 333,
    "mode_ms": 240,
    "controls_hide_ms": 300,
    "page_ms": 500,
    "long_ms": 1000,
    "easing_enter": "quadratic_ease_out",
    "easing_exit": "quadratic_ease_in",
    "easing_move": "quadratic_ease_in_out",
    "easing_linear": "linear"
  },
  "breakpoints": {
    "main_compact_min_width": 701.0,
    "main_expanded_min_width": 1058.0,
    "properties_horizontal_min_width": 720.0,
    "properties_vertical_min_width": 0.0
  }
}
```

Colours serialise as `#RRGGBBAA` (straight alpha, not premultiplied).

### 1.2 Palette

| Token | Light | Dark | High contrast | Upstream / reference |
|---|---|---|---|---|
| `background` | `#F3F3F3` | `#202020` | `#000000` | `SolidBackgroundFillColorBase`; player page base (`PlayerPage.xaml:33,57`) |
| `mica` | `#F3F3F3` | `#202020` | `#000000` | `MicaBackgroundFillColorBase` |
| `acrylic` | `#FCFCFC26` | `#20202080` | `#000000` | acrylic tint + opacity `PlayerPage.xaml:33-35,57-59` (`#FCFCFC` @ 0.15, `#202020` @ 0.5) |
| `acrylic_fallback` | `#F9F9F9` | `#2C2C2C` | `#000000` | `BackgroundAcrylicTintFallbackColor` (`PlayerPage.xaml:34,58`) |
| `card` | `#FFFFFFB3` | `#FFFFFF0D` | `#000000` | `CardBackgroundFillColorDefault` |
| `card_secondary` | `#FFFFFF80` | `#FFFFFF08` | `#000000` | `CardBackgroundFillColorSecondary` |
| `control` | `#FFFFFFB3` | `#FFFFFF0F` | `#000000` | `ControlFillColorDefault` |
| `control_secondary` | `#FFFFFF80` | `#FFFFFF1A` | `#000000` | `ControlFillColorSecondary` |
| `stroke` | `#0000000F` | `#FFFFFF12` | `#FFFFFF` | `ControlStrokeColorDefault` |
| `stroke_secondary` | `#00000009` | `#FFFFFF18` | `#FFFFFF` | `ControlStrokeColorSecondary` / divider |
| `text_primary` | `#000000E4` | `#FFFFFF` | `#FFFFFF` | `TextFillColorPrimary`; secondary-opacity overrides `Styles/ItemContainer.xaml:12,31` |
| `text_secondary` | `#0000009E` | `#FFFFFFC5` | `#FFFFFF` | `TextFillColorSecondary` |
| `text_disabled` | `#0000005C` | `#FFFFFF5D` | `#FFFFFF` | `TextFillColorDisabled` |
| `accent` | `#005FB8` | `#60CDFF` | `#FFFF00` | `AccentFillColorDefault` (replaced by the portal accent when exported) |
| `accent_secondary` | `#0067C0` | `#4CC2FF` | `#FFFF00` | `AccentFillColorSecondary` (derived as 90 % shade when the portal accent is used) |
| `on_accent` | `#FFFFFF` | `#000000` | `#000000` | `TextOnAccentFillColorPrimary`, picked from accent luminance |
| `hyperlink` | `#0067C0` | `#99EBFF` | `#00FFFF` | `AccentTextFillColorPrimary` |
| `error` | `#C42B1C` | `#FF99A4` | `#FF8080` | `SystemFillColorCritical`; used by `Dialogs/DeletePlaylistDialog.xaml:19` |
| `warning` | `#9D5D00` | `#FCE100` | `#FFFF00` | `SystemFillColorCaution` |
| `success` | `#0F7B0F` | `#6CCB5F` | `#00FF00` | `SystemFillColorSuccess` |
| `focus_stroke` | `#000000E4` | `#FFFFFF` | `#FFFF00` | `FocusVisualPrimaryBrush` |
| `focus_inner` | `#FFFFFFB3` | `#000000B3` | `#000000` | `FocusVisualSecondaryBrush` |
| `shadow` | `#00000026` | `#00000059` | `#000000` | `ThemeShadow` colour |

Contrast is unit-tested: light/dark text and status colours clear WCAG AA (4.5:1) on their background, and every
high-contrast pair clears AAA (7:1). Alpha colours are composited over `background` before measuring.

### 1.3 Radii, elevation, layout, focus

| Group | Values | Upstream |
|---|---|---|
| `radii` | `small 4`, `control 4`, `medium 8`, `large 12`, `x_large 16`, `circular 99` | `ControlCornerRadius` 4, `OverlayCornerRadius` 8, media card `Styles/ItemContainer.xaml:70` 8, speed control `PlaybackSpeedControl.xaml:117` 16, `App.xaml:87` 99 |
| `elevation.card` | offset-y 2, blur 8 | `ThemeShadow` resting card |
| `elevation.flyout` | offset-y 8, blur 16 | flyout/menu |
| `elevation.dialog` | offset-y 16, blur 32 | content dialog |
| control heights | 32 / 40 / 48 | `Button` min height; `CompositeTrackPicker.xaml:218` etc. `MinWidth=32`, `LivelyWallpaperSelector.xaml:29` `MinHeight=48` |
| title bar | 32 standard, 48 tall | `Screenbox.UI/Controls/TitleBar/TitleBar_themeresources.xaml:70-71` |
| page header | min height 48 | `App.xaml:63` |
| page padding | content 56, minimal 16; media 52, minimal 12 | `App.xaml:72-76` |
| margins | top/bottom 12 medium, 16 large | `App.xaml:78-81` |
| player reserve | bottom 148, scroll 142 | `App.xaml:83-85` |
| settings cards | 4 between cards | `Pages/SettingsPage.xaml:30` |
| grid items | 168 x 160, wide 232 x 128 | `App.xaml:66-69` |
| icons | 16 standard, 56 grid placeholder, 44 wide placeholder, 128 empty state, 96 minimal empty state | `Styles/Icon.xaml:12-16` |
| progress track | 2 | `Styles/Progress.xaml:9` |
| `focus` | stroke 2, inner 1, offset 2, radius 4 | `FocusVisualPrimaryThickness` / `FocusVisualSecondaryThickness` |

### 1.4 Motion

| Token | ms | Upstream |
|---|---|---|
| `brush_ms` | 83 | `Styles/Button.xaml:121`, `Styles/CommandBar.xaml:101,508,916`, `SplitButton_themeresources.xaml:114,127,141,520,533,546` |
| `fast_ms` | 167 | `Styles/Progress.xaml:106,115,189,199,255,295`; controls transition `PlayerPage.xaml:658` |
| `normal_ms` | 250 | `ControlNormalAnimationDuration`, used by the implicit translations in `Styles/CommandBar.xaml:25-52` |
| `item_ms` | 333 | `Controls/MediaListViewItem.xaml:266-279` |
| `mode_ms` | 240 | `PlayerPage.xaml:764,780` |
| `controls_hide_ms` | 300 | `PlayerPage.xaml:663` |
| `page_ms` | 500 | `PlayerPage.xaml:742` |
| `long_ms` | 1000 | `PlayerPage.xaml:251-257,799` |

Curves: `easing_enter` = `QuadraticEaseOut`, `easing_exit` = `QuadraticEaseIn`, `easing_move` =
`QuadraticEaseInOut`, `easing_linear` = `Linear`; `Easing::evaluate(t)` is unit-tested at the endpoints and midpoint.

Reduced motion: `MotionPreferences { reduce_motion, animations_enabled }` zeroes every duration and switches every
curve to linear via `MotionTokens::effective`, so animated widgets jump to their end state. There is no portal key
for reduced motion (GNOME keeps it in GSettings `org.gnome.desktop.interface enable-animations`), so the shell
passes the preference explicitly and `MotionPreferences::detect()` reads `SCREENBOX_REDUCE_MOTION` /
`SCREENBOX_DISABLE_ANIMATIONS` for headless runs.

### 1.5 Typography and fonts

The UI face is **Inter** (variable, SIL OFL 1.1), registered at four weights of the `wght` axis: regular 400,
medium 500, semibold 600, bold 700. Each weight is its own egui family (`Inter Regular`, `Inter Medium`,
`Inter SemiBold`, `Inter Bold`) and `Inter Regular` is inserted at the front of egui's proportional family, so
unstyled text uses it too. Metric compatibility with Segoe UI Variable is documented rather than exact: Inter has
the same x-height proportion and is the closest open face to Fluent's Segoe UI Variable; line heights come from the
ramp below, not from font metrics.

| Role | Size / line | Weight | Upstream note |
|---|---|---|---|
| `Caption` | 12 / 16 | Regular | `CaptionTextBlockStyle` |
| `Body` | 14 / 20 | Regular | `BodyTextBlockStyle` |
| `BodyStrong` | 14 / 20 | SemiBold | `BodyStrongTextBlockStyle` |
| `Subtitle` | 20 / 28 | SemiBold | `SubtitleTextBlockStyle` |
| `Title` | 28 / 36 | SemiBold | `TitleTextBlockStyle`; `ErrorInfo.xaml:33` message 28 |
| `TitleLarge` | 40 / 52 | SemiBold | `TitleLargeTextBlockStyle`; `App.xaml:60` overrides title medium to 32 |
| `Display` | 68 / 92 | SemiBold | `DisplayTextBlockStyle` |

Upstream overrides on top of the ramp: top navigation item 18 (`App.xaml:59`), `TitleMediumTextBlockStyle` 32
(`App.xaml:60,110-115`), empty-state icon sizes (`Styles/Icon.xaml:12-16`), error emoticon 128 and message 28
(`Controls/ErrorInfo.xaml:30-33`).

`typography::apply_text_styles(ctx)` maps egui's built-ins onto the ramp (`Small` → Caption, `Body` → Body,
`Button` → BodyStrong, `Heading` → Title) and registers `BodyStrong`, `Subtitle`, `TitleLarge`, `Display` as named
styles. `TextStyle::rich_text` / `text_format` carry the ramp's line height, so multi-line copy keeps the Fluent
rhythm.

### 1.6 Icons

Three icon fonts are embedded and each gets its own egui family, so private-use-area codepoints cannot fall through
into the wrong face:

| Family | File | Licence | Used for |
|---|---|---|---|
| `Screenbox Fluent Icons` | `assets/fonts/ScreenboxFluentIcons.ttf` | MIT (upstream generated font) | 55 icons |
| `Screenbox MDL2 Assets` | `assets/fonts/ScreenboxMDL2Assets.ttf` | MIT (Windows UI Library glyphs) | 1 icon (`F00AB`) |
| `Fluent System Icons` | `assets/fonts/FluentSystemIcons-Regular.ttf` | MIT (Microsoft) | 61 icons |

`Icon` (`crates/screenbox-ui/src/icons.rs`) has **117** variants, one per glyph referenced by active upstream XAML
or C#. Each variant knows `upstream()` (the XAML codepoint), `glyph()` (the codepoint actually drawn), `font()` and
`family()`. Coverage rule: use the upstream custom fonts when they cover the codepoint, otherwise fall back to the
closest Fluent System Icons glyph (validated against the font's own `cmap`).

- `E714` (delete in `PlayerControls.xaml`) is inside a commented-out `MenuFlyoutSubItem` (`PlayerControls.xaml:258-263`)
  and is deliberately absent; `E622`, `E623`, `EE95`, `F353` and the doc-only `E8B9` are excluded for the same reason.
- `E7F4`/`E7F5` are active through `RendererGlyphConverter.cs:13`.
- Tests (`tests/icons_fonts.rs`) parse the `cmap` tables (formats 4 and 12) of the embedded fonts and assert every
  glyph exists in its declared font, that the counts are 55 / 1 / 61, that upstream codepoints are unique, that no
  fallback icon was chosen where an upstream font covers the codepoint, and that the three families are distinct.

Gallery tooltips show the mapping, e.g. `Previous` → glyph `U+F629` from `FluentSystemIcons`, upstream `U+E892`.

### 1.7 Theme resolution and the system appearance

`Theme { Light, Dark, System }` maps 1:1 onto the persisted `ElementTheme` integer under `General/Theme`
(`0` Default/System, `1` Light, `2` Dark) through `Theme::from_setting_i32` / `to_setting_i32`. `screenbox-ui`
cannot depend on `screenbox-core`, so the bridge is covered app-side in `crates/screenbox-app/tests/p6_b1_theme.rs`:
`GeneralSettingsContext` is driven through `Default`/`Light`/`Dark` and the resolved `ThemeTokens` follow.

`System` follows the freedesktop settings portal (`org.freedesktop.portal.Desktop`,
`/org/freedesktop/portal/desktop`, `org.freedesktop.portal.Settings.Read`):

| Key | Portal values | Port mapping |
|---|---|---|
| `org.freedesktop.appearance color-scheme` | `0` no preference, `1` prefer dark, `2` prefer light | `ColorScheme`; `0` falls back to light (Fluent's default) |
| `org.freedesktop.appearance accent-color` | `(ddd)` in 0..1 | `Rgba`; replaces accent/hyperlink, derives accent-secondary and on-accent |
| `org.freedesktop.appearance contrast` | `0` no preference, `1` more | `Contrast::High` selects the high-contrast palette |

`read_portal_appearance()` never panics: a missing session bus, a missing key (`Requested setting not found`, which
is what this machine returns for `accent-color`) or an unexpected type falls back to the default appearance.
`PortalAppearanceWatcher` polls once a second on a named thread and hands changed appearances to the UI through a
channel drained once per frame; dropping it stops and joins the thread.

`ThemeTokens::resolve(theme, appearance)` is `Copy` and allocation-free: it selects light/dark/high-contrast, applies
the accent override, and zeroes motion when requested, so a frame can call it freely.

Measured on this machine (2026-12-20, Hyprland session): `color-scheme = 1` (→ Dark under `System`), `contrast = 0`,
`accent-color` → `Requested setting not found` (→ Fluent accent), portal version 2.

### 1.8 Scaling and high-contrast parity

`Scale` wraps the logical→physical factor (`Scale::from_dpi(96.0) == 1.0`, sanitising zero/negative/NaN to 1.0).
`LogicalPoint/Size/Rect` and `PhysicalPoint/Size/Rect` convert through it, and `ScaleTracker::observe(pixels_per_point)`
returns `ScaleChange { previous, current, dpi }` only when the value actually changed, so a widget can re-rasterise on
a monitor change or a compositor scale update. egui lays out in logical points; physical sizes are only needed for
atlas/render-target decisions.

Coordinates are logical and left-to-right; the port is English/LTR and has no RTL flag, mirroring or RTL golden
(scope decision 2026-12-16). Spacing helpers are phrased as start/end where it costs nothing, but nothing mirrors.

High-contrast parity with the upstream (WinUI) build:

| Covered | Divergence |
|---|---|
| Opaque surfaces, no reliance on acrylic transparency | Fixed dark high-contrast palette instead of the user's Windows high-contrast theme |
| Full-white text and strokes, yellow focus ring and accent | No separate light high-contrast variant |
| Status colours with AAA contrast (error `#FF8080`, success `#00FF00`, warning/accent `#FFFF00`, link `#00FFFF`) | User accent colour is ignored while high contrast is active |
| Focus ring width/offset unchanged, so keyboard focus stays visible | |

### 1.9 Visual verification

`crates/screenbox-ui/examples/tokens_gallery.rs` renders the palette swatches, all seven type roles and all 117
icons, and can switch theme/contrast/motion/page from the UI or from the keyboard (`1` light, `2` dark, `3` system,
`h` high contrast, `m` motion, `i` page). Every state change prints a marker line:

```
P6B1_GALLERY theme=dark contrast=normal motion=normal page=icons scale=1.000 resolved=dark high_contrast=false
P6B1_GALLERY_SCALE previous=1.000 current=2.000 dpi=192.0
```

Golden screenshots live in `tests/golden/p6-b1/` (`light-100.png`, `dark-100.png`, `icons-light-100.png`,
`icons-dark-100.png`, `high-contrast-100.png` and the same five at `-200`). They were captured with the repository's
headless harness:

```
scripts/headless_x.sh start 7 1280x720          # 100 %
scripts/headless_x.sh start 8 2560x1440        # 200 %

DISPLAY=:7 WINIT_UNIX_BACKEND=x11 WINIT_X11_SCALE_FACTOR=1 \
  cargo run --offline -p screenbox-ui --example tokens_gallery -- --theme light --page tokens
DISPLAY=:8 WINIT_UNIX_BACKEND=x11 WINIT_X11_SCALE_FACTOR=2 \
  cargo run --offline -p screenbox-ui --example tokens_gallery -- --theme light --page tokens

python3 scripts/input_inject.py --display :7 focus-window "Screenbox Design System"
python3 scripts/input_inject.py --display :7 key 2        # dark
python3 scripts/screenshot_x11.py --display :7 --window 0x00200002 tests/golden/p6-b1/dark-100.png
```

At 200 % the window is 2560x1440 physical for the same 1280x720 logical layout, and the gallery logs
`scale=2.000`; the `-200` screenshots show the same layout at twice the pixel density (glyphs and hairlines stay
sharp because egui rasterises at the physical scale).

Input injection works on X11/Xwayland: the `2`/`1`/`h`/`i` keys and the on-screen buttons were both exercised on the
headless displays and produced the expected `P6B1_GALLERY` markers and screenshots. **Native Wayland has no
equivalent**: the harness only has XTEST (X11/Xwayland) and `wtype`/`ydotool` are not installed, so the keyboard and
click verification runs through Xwayland (`WINIT_UNIX_BACKEND=x11`). On native Wayland the gallery starts, loads
the bundled fonts and logs the same `P6B1_GALLERY` markers (`WAYLAND_DISPLAY=screenbox-hl-wl
WINIT_UNIX_BACKEND=wayland`, 2026-12-20), but the headless Weston used by the harness does not implement the
screen-capture protocol (`grim` reports "compositor doesn't support the screen capture protocol"), so the native
Wayland run was verified from the log markers only; the pixel goldens are Xwayland captures.

### 1.10 Component library (P6-B2): control → widget map

`crates/screenbox-ui/src/widgets/` implements the Fluent controls the upstream XAML uses. Every widget takes the
resolved `&ThemeTokens` explicitly (`Button::new("Save").accent().show(ui, &tokens)`), so a theme change needs no
widget change and there is no global token state. Colours are *derived* from the 23 palette fields
(`style::control_colors`, `tertiary_fill`, `disabled_fill`, `mix`), so the §1.1 token snapshot stays untouched.

| Upstream control (uses) | Widget | Notes / deviations |
|---|---|---|
| `Button` (46), `HyperlinkButton` (21), `AppBarButton` (18), `ToggleButton` (10), `RepeatButton` (6) | `button::Button`, `HyperlinkButton`, `IconButton`, `ToggleButton`, `RepeatButton`, `SplitButton` | Variants Standard/Accent/Subtle/AppBar/Hyperlink/Danger; sizes 32/40/48 pt; accent uses `Role::DefaultButton`. |
| `TextBox` (6), `PasswordBox` (1), `AutoSuggestBox` (1) | `input::TextBox`, `PasswordBox`, `SearchBox`, `AutoSuggestBox` | egui `TextEdit` underneath: selection, clipboard, undo, IME (preedit + commit) and AccessKit values come for free; the module adds header/placeholder/description/error chrome, the focus underline and the suggestion list. |
| `CheckBox` (3), `RadioButton` (0 upstream), `ToggleSwitch` (12), `Slider` (4), `ComboBox` (13) | `selection::{CheckBox, RadioButton, ToggleSwitch, Slider, ComboBox}` | 20 pt box/ring; 40×20 switch track; slider ±1 step / ±5 % page / Home/End; combo opens on click or Down/Enter/Space, arrows move the highlight, Enter commits, Esc cancels. |
| `MenuFlyout` (12), `MenuFlyoutItem` (54), `MenuFlyoutSeparator` (12), `MenuFlyoutSubItem` (5), `RadioMenuFlyoutItem` (27) | `menu::{show_menu, menu_button, context_menu, MenuItem, Submenu, ToolTip}` | One submenu level, matching upstream usage. Toggle rows use `MenuItemCheckBox`; shortcuts render right-aligned. |
| `ContentDialog` (7), `Flyout` (12), `TeachingTip` (0) | `dialog::{ContentDialog, Flyout}`, `feedback::TeachingTip` | Dialogs are modal via `egui::Modal` (backdrop + focus trap), Enter takes the default action, Esc closes. |
| `NavigationView` (12 items, 3 modes), `BreadcrumbBar` (3) | `navigation::{NavigationView, NavItem}` | Expanded 320 pt / compact 48 pt / minimal overlay, from `BreakpointTokens::main_pane_mode`; 48 pt items, 3 pt selection indicator. |
| `ListView` (13), `GridView` (18), `ItemsRepeater` (4) | `collections::{ListView, GridView, GroupedListView, SelectionBar}` | Virtualized via `ScrollArea::show_rows`: 10,000 rows build only the visible window (measured < 40 rows/frame). Grid columns derive from 168×160 (standard) / 232×128 (wide) item sizes. |
| `ScrollViewer` (9) | `scroll::ScrollView` | Axis, max size, edge fade, scroll-bar visibility. |
| `ProgressBar` (9), `ProgressRing` (0), `InfoBar` (2), `PersonPicture` (0), `Image` (3), `ContentUnavailableView` (7) | `feedback::{ProgressBar, ProgressRing, InfoBar, PersonPicture, Image, TeachingTip}` | 2 pt track; InfoBar severities Error/Warning/Success/Informational map to `Alert`/`Status` AccessKit roles. |
| `SettingsCard` (35), `SettingsExpander` (11), `Expander` (4) | composed from the widgets above (P7-B9 builds the page) | Not a widget of their own: a settings card is a labelled row plus a control, which the settings page composes. |

**Popups and overlays (2026-12-21 fix).** Menus, submenus, context menus and the ComboBox drop-down are real
egui popups via `style::popup`: `Popup::show` keeps the memory popup open every frame (a raw `Area` with
`Popup::open_id` was dropped by egui's end-of-pass cleanup after `~2 frames`), closes on Escape and outside clicks
(`CloseOnClickOutside`), and anchors menus to a point and the ComboBox to its own rect with a 4 pt gap, so the
list flips above the control near the screen edge without covering it. `Flyout`, `TeachingTip` and
`ContentDialog` stay caller-state driven (`Modal` for the dialog). `FlyoutResult::dismissed` is Esc or a click
outside both the surface and its target (the target's own click opens/toggles it, so it cannot dismiss), and the
caller closes the flyout when `dismissed || inner` so choosing a command inside it closes it. The ComboBox separates a pointer click from
Enter/Space's synthetic `clicked()` so Enter commits the highlighted option while the list is open.

**Grouped list sticky header.** A group pins its header only once that header has scrolled completely past the
viewport top (so the pinned copy never overlaps the real one), and the pinned band slides up as the next group's
header arrives. The fill plus cached header text paint on the same foreground layer; the first version pinned the
last visible group (overlapping the header it was replacing, which read as a blank band) and painted the text on
the base layer under a foreground fill.

**Input alignment.** `TextBox` and `SearchBox` give the child `TextEdit` a `min_size` equal to the full
control height *and* an explicit `.align(Align2::LEFT_CENTER)`: `min_size` alone only grows the response, because
egui's `TextEdit` widget style is `LEFT_TOP` and overrides the documented singleline default, so the galley stayed
at the top. `tests/widgets.rs::text_inputs_centre_their_text_and_fill_the_control_height` checks the painted galley
top, not just the response height (it fails without the align call).

Not ported because upstream does not use them: `PersonPicture` *as a control* (drawn as an avatar surface),
`TabView`, `Pivot`, `TreeView`, `NumberBox`, `RatingControl`, `SplitView`, `ItemsView`, `SelectorBar`,
`NavigationViewItemSeparator`, `AppBarToggleButton`.

**Keyboard.** Focus follows the WinUI contract: a pointer press focuses the control (`style::focus_on_click`, which
egui does not do by itself — only `TextEdit` self-focuses), Tab/Shift-Tab traverse, Space/Enter activate a focused
click-sensing widget, arrows are locked to the focused slider/combo (`style::lock_focus_arrows`), and dialogs trap
focus through `Modal`. Disabled controls sense nothing at all (`style::allocate_control`), so a press on them cannot
activate, focus or drag.

**Animation.** Interactive transitions go through `animation::progress(..., Transition, tokens)` (Brush 83 ms,
Flyout 167 ms, Standard 250 ms, Item 333 ms, Mode 240 ms, ControlsHide 300 ms, Page 500 ms, Long 1000 ms) with
the token easings; the few non-Brush combinations keep `style::animate_bool` with their token pair. Reduced
motion needs no branch: `MotionTokens::effective` zeroes the durations and egui jumps to the end state.
Indeterminate `ProgressBar` and `ProgressRing` use `animation::ambient_phase` + `drive_ambient`, so at zero
motion they paint a fixed frame and request no repaint (the old `time % long_ms.max(1)` spun a 1 ms flicker
loop). The bar's two pills sweep `animation::ambient_sweep` a whole number of times per `long_ms` period and
`animation::sweep_pill` carries each one from just outside the trailing edge to just outside the leading edge
(clipped to the track), so the loop wrap swaps two invisible positions; the reduced-motion still frame is
`AMBIENT_STILL_PHASE` (0.45), where both pills sit inside the track. `stagger_progress` clears its start time while hidden so a replay staggers again. The gallery feedback
page has an **Animation** section: a "Reveal rows" toggle playing a four-row staggered `SlideIn` (`item_ms`)
reveal.

**Accessibility.** Every interactive widget registers a named node with the Fluent role (Button, DefaultButton,
CheckBox, RadioButton, Switch, Slider, ComboBox, TextInput/PasswordInput/SearchInput, MenuItem/MenuItemCheckBox,
ListBoxOption, ProgressIndicator, Alert/Status, Dialog, Tab). Toggle/selection state and numeric/text values are
reported; password values are never exposed. `crates/screenbox-ui/tests/widgets.rs` (29 tests) asserts the roles,
labels, values, keyboard operation, IME, virtualization, popup persistence and dismissal, input alignment, and
the ambient-animation invariants.

**Visual verification.** `crates/screenbox-ui/examples/widgets_gallery.rs` shows one page per family (buttons,
inputs, selection, navigation, overlays, collections, feedback) with theme/contrast/motion/page switching by key or
button, and prints `P6B2_GALLERY page=… theme=… contrast=… motion=… scale=… resolved=… high_contrast=…` plus
`P6B2_GALLERY_SCALE` on a scale change. Goldens live in `tests/golden/p6-b2/` (`<page>-<light|dark>-<100|200>.png`),
captured by `scripts/capture_widget_goldens.sh` on headless Xwayland `:7` (1280×720) and `:8` (2560×1440,
`WINIT_X11_SCALE_FACTOR=2`), with the pointer parked in a corner so no control is hovered. Pages taller than the
window (the collections grid and grouped list) were also reviewed scrolled in the live gallery — that review found
the nested-scroll-area squeeze and the empty-badge dot. A follow-up defect pass reviewed the refreshed goldens
and drove the overlays page interactively on headless Xwayland: the menu stays open, closes on an outside click,
opens its submenu, and the ComboBox drop-down stays open and flips above the control near the bottom edge; the
grouped list shows its Group A/B/C headers and rows and the input placeholders align with the typed text.

**Text caching (and one bug it caused).** `style::text_at`/`text_in`/`icon_in` cache the laid-out `Arc<Galley>` per
widget id so a steady-state frame paints text without building a `String` (egui's `Painter::text` allocates one per
run). A `Galley` stores the glyph-atlas texel rectangle of every glyph, so the cache is keyed by an `AtlasEpoch`
built from `TextOptions` plus the 80 % fill flag: epaint rebuilds the atlas when `TextOptions` change (an eframe app's
second frame replaces the default `max_texture_side`) or when the atlas fills, and a cache entry that outlived either
would paint whatever glyph now occupies those texels. The first gallery run showed exactly that — garbled letters and
Latin letters where icons belong — and `tests/widget_text_cache.rs` now pins the invalidation.

**Paint-path allocations.** The library's own paint path adds no heap allocations per frame. Measured
with `scripts/widgets_bench.py` (LD_PRELOAD probe `scripts/alloc_probe.c`, headless `Context::run_ui`
loop so no wgpu buffers are involved, allocations per frame above an empty-page baseline):

| Page | What it paints | Allocs/frame above baseline |
|---|---|---|
| `raw` | 75 bare painter primitives (no widgets) | **0.00** |
| `boxes` | 60 `allocate_exact_size(Sense::click())` | **0.00** |
| `textonly` | 15 rows × icon + 2 cached text runs, no widgets | **0.00** |
| `anim` | 30 `animate_bool` transitions | **0.00** |
| `widgets` | every control except TextBox (buttons, check box, switch, slider, combo, progress, InfoBar) | **0.00** |
| `scroll` | egui `ScrollArea::show_rows`, 10,000 rows | 8.47 |
| `rawedit` | bare egui `TextEdit::singleline` | 8.46 |
| `textbox` | `input::TextBox` (chrome + egui TextEdit) | 11.62 |
| `list` | `collections::ListView`, 15 visible rows of 10,000 | 9.58 |
| `grid` | `collections::GridView`, 35 visible cards of 10,000 | 9.55 |
| `grouped` | `collections::GroupedListView`, 15 visible rows of 10,000 | 9.54 |
| `controls` | all controls including TextBox | 11.77 |

egui's own `ScrollArea::show_rows` and `TextEdit` account for the non-zero rows: they are the virtualized
container and the text field, not this crate's drawing. The collection allocation count does not grow with
the dataset: `list` measured 9.54 allocs/frame at 100 rows and 9.58 at 10,000 rows (difference 0.04, gate
≤ 0.5) — the visible window, not the row count, sets the cost. Labels that change numerically (slider
percentage, navigation badge, selection count) go through `style::cached_label(ui, id, key, make)` so
`format!` runs only when the number changes; `style::text_size` caches its layout as well (a galley layout
per call otherwise). `GridView` places each card at a computed rect (`ui.interact`) instead of an
`ui.horizontal` per row, and `GroupedListView` draws its rows at computed rects instead of a `ui.new_child`
per row: those two practices cost a boxed closure, a deep-cloned `Style` and an `Arc::new` UI stack per
row (measured ~28-31 allocs/frame; after the change 9.5, the `ScrollArea` floor).

**Nested scroll areas (egui 0.38).** A `ScrollArea`'s content ui gets the *viewport height* as its max
height (`available_rect_before_wrap().size().at_most(max_size)` in `scroll_area.rs`), not infinity, so a nested
`GridView`/`GroupedListView` inside an outer `ScrollArea` is squeezed into the space left at the current scroll
offset — in the gallery the grid showed only a 68 pt band. The gallery calls `ui.set_max_height(100_000.0)` in `render_page` to lift the cap; the
outer scroll area still measures the true content height. Callers composing these views inside a scroll
area must do the same (or not nest them).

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
