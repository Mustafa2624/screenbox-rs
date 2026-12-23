> **Authority note (2026-12-23):** this file is durable reference knowledge. Active UI rules, contracts and
> acceptance are in `ui_plan/`. Status or process claims below (an "active" batch, a ledger being the bar, what
> was "done") are historical, not instructions. Where this file conflicts with `ui_plan/`, `ui_plan/` wins.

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
| `Fluent System Icons` | `assets/fonts/FluentSystemIcons-Regular.ttf` | MIT (Microsoft) | 69 icons |

`Icon` (`crates/screenbox-ui/src/icons.rs`) has **125** variants, one per glyph referenced by active upstream XAML
or C# plus the UI glyphs the P6-B2 design contract requires (`E73E` check, `E738` indeterminate, `E7B3` password
reveal, `E711` cancel/clear, `E80F` Home, `E8CE` MapDrive, `E76C` breadcrumb/submenu chevron). Each variant knows `upstream()` (the XAML codepoint), `glyph()` (the codepoint actually drawn), `font()` and
`family()`. Coverage rule: use the upstream custom fonts when they cover the codepoint, otherwise fall back to the
closest Fluent System Icons glyph (validated against the font's own `cmap`).

- `E714` (delete in `PlayerControls.xaml`) is inside a commented-out `MenuFlyoutSubItem` (`PlayerControls.xaml:258-263`)
  and is deliberately absent; `E622`, `E623`, `EE95`, `F353` and the doc-only `E8B9` are excluded for the same reason.
- `E7F4`/`E7F5` are active through `RendererGlyphConverter.cs:13`.
- Tests (`tests/icons_fonts.rs`) parse the `cmap` tables (formats 4 and 12) of the embedded fonts and assert every
  glyph exists in its declared font, that the counts are 55 / 1 / 69, that upstream codepoints are unique, that no
  fallback icon was chosen where an upstream font covers the codepoint, and that the three families are distinct.

Gallery tooltips show the mapping, e.g. `Previous` → glyph `U+F629` from `FluentSystemIcons`, upstream `U+E892`.
The gallery's **Icon register** section lists every `Icon` with its variant name and upstream codepoint
(`Name U+XXXX`), which is how the register is diffed against upstream by eye. `E76C` maps to the bundled
`chevron_right_16_regular` (`U+F2B0`) because the bundled font's own `E76C` slot is an unrelated dashed glyph.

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
| `Button` (46), `HyperlinkButton` (21), `AppBarButton` (18), `ToggleButton` (10), `RepeatButton` (6), `SplitButton` (3), `DropDownButton` (2) | `button::{Button, HyperlinkButton, IconButton, ToggleButton, RepeatButton, SplitButton, DropDownButton}` | Variants Standard/Accent/Subtle/AppBar/Hyperlink/Danger; sizes 32/40/48 pt; accent uses `Role::DefaultButton`. `SplitButton` has two AccessKit nodes (primary action + chevron menu) and Enter/Space/Left/Right on the segments; `DropDownButton` only opens its menu (click/Enter/Space/Down), is transparent by default, paints `Label: <accent value>` and exposes `has_popup=menu` + `expanded`. |
| `TextBox` (6), `PasswordBox` (1), `AutoSuggestBox` (1) | `input::TextBox`, `PasswordBox`, `SearchBox`, `AutoSuggestBox` | egui `TextEdit` underneath: selection, clipboard, undo, IME (preedit + commit) and AccessKit values come for free; the module adds header/placeholder/description/error chrome, the focus underline and the suggestion list. |
| `CheckBox` (3), `RadioButton` (0 upstream), `ToggleSwitch` (12), `Slider` (4), `ComboBox` (13) | `selection::{CheckBox, RadioButton, ToggleSwitch, Slider, ComboBox}` | 20 pt box/ring; 40×20 switch track; slider ±1 step / ±5 % page / Home/End; combo opens on click or Down/Enter/Space, arrows move the highlight, Enter commits, Esc cancels. |
| `MenuFlyout` (12), `MenuFlyoutItem` (54), `MenuFlyoutSeparator` (12), `MenuFlyoutSubItem` (5), `RadioMenuFlyoutItem` (27) | `menu::{show_menu, menu_button, context_menu, MenuItem, Submenu, ToolTip}` | One submenu level, matching upstream usage. Toggle rows use `MenuItemCheckBox`; shortcuts render right-aligned. |
| `ContentDialog` (7), `Flyout` (12), `TeachingTip` (0) | `dialog::{ContentDialog, Flyout}`, `feedback::TeachingTip` | Dialogs are modal via `egui::Modal` (backdrop + focus trap), Enter takes the default action, Esc closes. |
| `NavigationView` (12 items, 3 modes) | `navigation::{NavigationView, NavItem}` | Expanded 320 pt / compact 48 pt / minimal overlay, from `BreakpointTokens::main_pane_mode`; 40 pt rows with a 36 pt highlight inset 2 pt, 3 pt accent selection bar, badges, footer and settings row, disabled items. Nav icons per `MainPage.xaml:105-197`: Home `E80F`, Music `Audio` E8D6, Videos `MoviesGlyph` E8B2, Network `MapDrive` E8CE, Queue `PlaylistMusicGlyph` E93F, Playlists `PlaylistGlyph` F00A8, Settings fallback `E713`. |
| `CommandBar`/`CommandBarEx`, `TitleBar` | `command_bar::{CommandBar, Command, TitleBar, TitleBarHeight, CaptionButton}` | CommandBar: 68 pt `AppBarButton` cells with icon over label (64 pt row), 48 pt compact icon-only, lowest-priority commands overflow into a `…` (`E712`) flyout. TitleBar interface for P6-B4: 32 pt Standard / 48 pt Tall, 16 pt icon with 16 pt margin, 12 pt single-line trimmed title, 46 pt caption buttons (drawn geometrically — they are OS chrome, not upstream glyphs), drag region excludes captions, double-click reports `toggle_maximize`, window drag reports `dragging`. |
| `BreadcrumbBar` (3: `NetworkPage.xaml`, `FolderViewPage`, `VideosPage`) | `navigation::BreadcrumbBar` | Real compose-from-primitives widget (the earlier page-title substitute is rejected by the P6-B2 plan). 32 pt row, Body 14 crumbs, 12 pt `E76C` chevrons, link-coloured clickable crumbs, last crumb bold/primary and non-clickable, `Role::Link` + `aria-current=page`, click/Enter raises `clicked(index)`; narrow width keeps the last crumb and collapses leading crumbs into a `…` (`E712`) button with a keyboard-reachable menu flyout of the hidden crumbs; empty path allocates nothing. Upstream wiring: `FolderViewPageViewModel.OnBreadcrumbBarItemClicked(index)`. |
| `ListView` (13), `GridView` (18), `ItemsRepeater` (4) | `collections::{ListView, GridView, GroupedListView, SelectionBar, ContentUnavailableView}` | Virtualized via `ScrollArea::show_rows`: 10,000 rows build only the visible window (measured < 40 rows/frame). Grid columns derive from 168×160 (standard) / 232×128 (wide) item sizes. `ListView` keyboard: Up/Down/Home/End/PageUp/PageDown move the cursor in widget state (a scrolled-out row has no widget) and scroll it into view; `SelectionMode::Extended` does click / Ctrl+click / Shift+click / Shift+arrow ranges / Space / Ctrl+A and returns the whole `selection` set. `SelectionBar` select-all is the tri-state check box (indeterminate `E738`), Escape clears. `ContentUnavailableView` is the 680 pt max-width icon (128/96) + title (28 pt) + message + action panel. |
| `ScrollViewer` (9) | `scroll::ScrollView` | Axis, max size, edge fade, scroll-bar visibility. |
| `ProgressBar` (9), `ProgressRing` (0), `InfoBar` (2), `Image` (3) | `feedback::{ProgressBar, ProgressRing, InfoBar, Image, Avatar, TeachingTip}` | 2 pt track; InfoBar severities Error/Warning/Success/Informational map to `Alert`/`Status` AccessKit roles. Artist avatars are `Image::avatar(name)` (circular fan-mesh clip of the texture, initials on an accent-tinted disc while undecoded); `PersonPicture` was removed as a standalone widget per the plan. |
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

Not ported because upstream does not use them: `PersonPicture` *as a control* (replaced by `Image::avatar`),
`TabView`, `Pivot`, `TreeView`, `NumberBox`, `RatingControl`, `SplitView`, `ItemsView`, `SelectorBar`,
`NavigationViewItemSeparator`, `AppBarToggleButton`.

**What changes on activation (click / Enter / Space), and what does not.** The user asked for an explicit
contract per control; this is derived from upstream (`Screenbox/Styles/Button.xaml`,
`Screenbox/Controls/PlayerControls.xaml`, `GlyphConverter.cs`, WinUI defaults for styles upstream does not override).

| Control | Activation effect | Visual change on activation | Upstream evidence |
|---|---|---|---|
| `Button` (Standard/Accent/Subtle/AppBar/Danger) | runs the command; hover/pressed/focus are transient only | **nothing persistent** — a command button never changes its variant or fill after a click | `Button.xaml` visual states rest/hover/pressed only |
| Player transport button (Play/Pause) | toggles the caller's play state | glyph + accessible name/tooltip change (Play ↔ Pause); the button is a **subtle** button (`PlayerButtonStyle` → `SubtleButtonStyle`) and never turns accent | `PlayerControls.xaml:359-371`, `Button.xaml:188-194`, `GlyphConverter.ToPlayPauseGlyph` |
| `ToggleButton` standard | toggles checked state | checked = **accent fill + on-accent content** (WinUI default ToggleButton template) | WinUI 3 default, no upstream override (`PlaybackSpeedControl.xaml:109-162`, `PlayQueueControl.xaml:150`, `PlaylistsPage.xaml:136`) |
| `ToggleButton::subtle` (`SubtleToggleButtonStyle`) | toggles checked state | checked keeps the **subtle transparent** background; the glyph/label the caller swaps shows the state (Shuffle ↔ ShuffleOff); AccessKit `toggled` changes | `Button.xaml:204,290-350`; `PlayerControls.xaml:521-547`; `GlyphConverter.ToShuffleGlyph` |
| `IconButton` | runs the command | none persistent (the gallery changes the glyph only when the underlying state changes) | `CommandBar.xaml` |
| `SplitButton` | primary runs the command; chevron opens the menu | none persistent; hover/press fills only on the hovered segment; focus ring on the focused segment | `SplitButtonEx` / plan contract |
| `DropDownButton` | opens the attached menu | none persistent; AccessKit `expanded` flips | `SongsPage.xaml:96-162` |
| `RepeatButton` | repeats while held | none persistent | plan contract |
| `CheckBox` | toggles checked | unchecked 20 pt box → accent fill with `E73E` tick; three-state indeterminate = accent fill with `E738` dash | plan § Design & icon contract |
| `RadioButton` | selects the group member | accent ring + 5 pt dot moves to the chosen radio | WinUI RadioButton |
| `ToggleSwitch` | toggles on/off | thumb slides across the 40×20 track and the track turns accent | WinUI ToggleSwitch |
| `Slider` | moves the value | thumb follows the value and the accent fill grows from the minimum end | WinUI Slider |
| `ComboBox` | closes with the chosen option | closed value text becomes the chosen option; expanded state flips while open | WinUI ComboBox |
| Text inputs (`TextBox`/`PasswordBox`/`SearchBox`/`AutoSuggestBox`) | edits/commits text | no persistent fill change; focused = 2 pt accent underline (or error colour) | plan input contract |
| `NavigationView` item | navigates | 3 pt accent selection bar + control fill move to the activated item | `NavigationView.xaml` |
| `BreadcrumbBar` crumb | navigates up to that folder | caller replaces the trail with the new path; the last crumb stays bold/primary | plan BreadcrumbBar contract |
| `ListView`/`GridView` item | selects (or activates) per mode | selected row = `control_secondary` fill + accent bar (ListView) / selected card fill; multi-select shows an 18 pt checkbox overlay | `ItemContainer.xaml`, plan collections contract |
| `SelectionBar` | runs a command / clears / selects all | the bar appears while the selection is non-empty; the count text updates; select-all shows the tri-state `E738` dash | `SelectionBarControl.xaml` |
| `MenuFlyout` command item | runs the command | menu closes (focus returns to the invoker) | plan menu contract |
| `MenuFlyout` multi-select toggle (`MenuItem::toggle`) | flips the option | the check glyph follows the caller's state and **the menu stays open** so several toggles can be flipped in one visit; close by clicking the anchor, clicking outside, Escape or Tab. (Port decision requested by the user; WinUI's default closes the flyout on any item activation — recorded deviation.) | plan menu contract + user request |
| `MenuFlyout` radio (`RadioMenuFlyoutItem`, `menu::radio_rows`) | chooses one of the group | the check moves within the group and the menu closes | plan menu contract |
| `MenuFlyout` submenu item | runs/chooses | the menu closes (a toggle inside a submenu keeps it open) | plan menu contract |
| `ContentDialog` button | closes with the action | none persistent; focus returns to the invoking control | plan dialog contract |
| `TitleBar` caption button | window action | none persistent (system hover fill only) | `TitleBar.cs` |

**Keyboard.** Focus follows the WinUI contract: a pointer press focuses the control (`style::focus_on_click`, which
egui does not do by itself — only `TextEdit` self-focuses), Tab/Shift-Tab traverse, Space/Enter activate a focused
click-sensing widget, arrows are locked to the focused slider/combo (`style::lock_focus_arrows`), and dialogs trap
focus through `Modal`. Disabled controls sense nothing at all (`style::allocate_control`), so a press on them cannot
activate, focus or drag.

**Animation.** Interactive transitions go through `animation::progress(..., Transition, tokens)` (Brush 83 ms,
Flyout 167 ms, Standard 250 ms, Item 333 ms, Mode 240 ms, ControlsHide 300 ms, Page 500 ms, Long 1000 ms) with
the token easings; the few non-Brush combinations keep `style::animate_bool` with their token pair. Reduced
motion zeroes transition durations so egui jumps to the end state, but it is not the same as disabled
animations: `ThemeTokens::is_static()` is true only when `animations_enabled == false`. Indeterminate
`ProgressBar` and `ProgressRing` use `animation::ambient_phase` + `drive_ambient`: with animations disabled
they paint the fixed `AMBIENT_STILL_PHASE` frame and request no repaint; under reduced motion they keep
animating essential progress feedback at half speed (2 s cycle, the bar uses one calm pill instead of two,
repaint capped at ~30 Hz); normal motion runs the full sweep/spin at 60 Hz. (This supersedes the earlier
plan wording "reduced-motion fixed frame" per the user's defect report; upstream's WinUI progress controls
keep animating under reduced motion too.) The bar's two pills sweep `animation::ambient_sweep` a whole number of times per `long_ms` period and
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
`P6B2_GALLERY_SCALE` on a scale change. Goldens live in `tests/golden/p6-b2/` (`<page>-<light|dark>-<100|200>.png`,
plus the high-contrast `<page>-<light|dark>-high-100.png` pass — 42 files), captured by
`scripts/capture_widget_goldens.sh` on headless Xwayland `:7` (1280×720) and `:8` (2560×1440,
`WINIT_X11_SCALE_FACTOR=2`; `DISP_LOW`/`DISP_HIGH` override the displays so a capture does not collide with a gallery
running under MCP inspection), every pass with `--motion disabled` (deterministic frozen progress still frames;
reduced-motion animation is covered by the motion-mode unit test), and the pointer parked in a corner so no control is
hovered. `scripts/compare_widget_goldens.py` is the tolerance-based regression gate (per-channel tolerance,
differing-pixel ratio and mean-difference limits; `--capture` runs a fresh capture into a temp directory on
`DISP_LOW`/`DISP_HIGH` and compares it to `tests/golden/p6-b2/`). The gallery's Icon register section lists each of the 125 `Icon` variants with its upstream codepoint. Pages taller than the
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


### 1.11 P6-B2 follow-up decisions (2026-12-23)

**Menu submenu hover / click (defect 1).** A submenu row opens on hover only after a 300 ms dwell
(`SUBMENU_HOVER_DELAY`) and closes when the pointer leaves both the row and the submenu surface. Clicking the
row pins it open; clicking it again closes it. Keyboard Right/Enter opens it pinned (stays until Left/Escape or a
choice). Hover-opened state is `sub_pinned == false` in `MenuState`.

**List/GridView hover and keyboard focus (defect 2).** Pointer-over fills on list rows and grid cards use the
83 ms `Transition::Brush` (WinUI `ListViewItem`/`GridViewItem` pointer-over transition), not the 333 ms item-reveal
token, so moving between rows does not cross-fade two highlights. Keyboard moves request focus on the target row
immediately, and `style::lock_focus_arrows_for` also cancels egui's queued directional focus move
(`memory.move_focus(FocusDirection::None)`): egui evaluates arrows in `begin_pass` against the previous focused
widget's filter, which used to override the list's own cursor on the next frame and walk focus out of the list.

**Collection scrolling and selection (defects 3, 4, 8).** `ListView`/`GridView` scroll math uses the `show_rows`
stride (`row_height + item_spacing.y`) and consumes the pending keyboard scroll offset once (so wheel/drag scroll
works after keyboard navigation). `GroupedListView` has a keyboard cursor over item rows (skipping headers),
scrolling the target into view and activating with Enter/Space; its flat row indices now match
`flat_index`/`locate` (headers counted before their items). All three collection scroll areas enable
`ScrollSource { drag: DragScroll::Always, .. }` so touch/finger or pointer drag scrolls on desktops where egui's
`DragScroll::OnTouch` never activates. In Extended selection, clicking the trailing checkbox toggles membership
(`toggle_member`) instead of replacing the selection; grid card checkboxes do the same.

**Slider snapping (defect 7 / P-012).** Pointer drag/scrub snaps to `TickFrequency` when configured, otherwise to
`StepFrequency` (`step`); keyboard moves also land on the step grid. The gallery Volume slider (`step(1.0)`) is
therefore always an integer while dragging and via keys; playback speed snaps to 0.25 steps.

**AutoSuggest filtering (defect 5).** The widget is presentation-only; the caller owns the suggestion source
(plan: "typing updates suggestions with the caller's debounce/cancellation"). `input::matching_suggestions(query,
suggestions)` implements upstream `SearchService.SearchLocalLibrary` matching (case-insensitive substring) and is
used by the gallery's Auto suggest box and by the Navigation page's pane search; the gallery also passes
`SearchNoResults` (`No results for "{0}"`) as the empty template. `NavigationView` always binds the empty template
on its pane `AutoSuggestBox`.

**Title bar app icon (defect 6).** Upstream `MainPage.xaml:70-72` uses `ImageIcon` from
`Assets/Square44x44Logo.png` for the title bar (blue rounded square with white play triangle) while the
navigation Videos item uses `MoviesGlyph` `E8B2`. `TitleBar::app_logo()` paints the 16 pt brand mark (accent
rounded square + white triangle); the gallery title bars use it, the navigation pane keeps `Icon::Movies`.

**Navigation pane search icon and compact demo (defects 1-2 of the third review).** The compact/minimal
`PaneSearchButton` drawn beside the rail was removed from `NavigationView` per user direction; Ctrl+F (or the
caller's search request) opens the pane and `NavigationView::focus_search(true)` focuses the pane `AutoSuggestBox`.
The gallery's separate "Compact pane" demo was removed because the main Navigation pane already collapses to the
compact rail. `NavigationView::search(false)` still hides the search box entirely.

**Selection bar demo commands (defect 3).** `SelectionBar` stays a pure component that reports `command` /
`cleared` / `select_all`. The gallery's Extended-selection bar now acts on its demo list: Play marks the first
selected row as playing and clears the selection; Add to queue adds the selected count to the queue counter and
clears the selection; Remove deletes the selected rows from the demo list; Clear/Select-all behave as labelled.

**Motion modes (defect 4).** See the Motion paragraph above: normal = full ambient animation; reduced = transitions
instant, essential progress animation at half speed with one pill and ~30 Hz repaint; disabled = frozen still
frame with no repaint. `ThemeTokens.motion_preferences` carries the resolved preference; `is_static()` means
animations disabled, `is_reduced_motion()` means reduced motion.

**Image async pipeline (P-014).** `feedback::AsyncImage` takes an `ImageDecoder` closure
(`Arc<dyn Fn(&str) -> Result<ColorImage, String> + Send + Sync>`) run on a worker thread (never the UI thread),
polls a channel, uploads the decoded `ColorImage` as a texture cached by source key, fades the texture in with
the 167 ms Flyout token, paints the placeholder/dominant-colour card while loading (`ImageLoadState::Loading`)
and the broken-image fallback (`Icon::MoviesOff`, description "Image unavailable") on decode failure. The gallery
feedback page demonstrates a procedural decoded cover and a broken source. `Image::opacity` multiplies the
texture tint (and avatar mesh vertex alpha).

**Large-list hot path (bench regression fix).** `GroupedListView` maps keyboard positions to flat row indices
with `item_flat_at`/`item_position` walking only the group list (O(groups)); the earlier per-frame `item_flats`
vector over all items cost 10,000 entries (80 KB) per frame on the 10,000-item bench. All three collections
check keyboard focus with `focused_id == row_id(state.active)` (plus `pending_focus`) instead of scanning every
row per frame, so keyboard handling is O(1) in the dataset size.

**Paint-path allocation follow-up (P-032).** `feedback::arc` walks polyline points directly (no Vec per frame);
`Avatar` caches its fan `Arc<Mesh>` keyed by texture and rect; menu width is cached per surface id + content
signature; CommandBar labels and the TitleBar title use `style::clipped_galley` (cached single-line ellipsis
layout); wrapped text uses `style::wrapped_galley`/`wrapped_height`. `WidgetInfo` text values are built lazily by
egui's `widget_info` only when AccessKit is active.

**Menu / drop-down check glyphs (dark-mode defect).** `ToggleMenuFlyoutItem` / `RadioMenuFlyoutItem`
checked rows draw the full 16 pt `Icon::Check` glyph in the item foreground (`text_primary`, so white in dark
mode and black in light mode) instead of a shrunk accent-coloured tick; the ComboBox selected-row check keeps the
accent colour but also uses the full 16 pt glyph. Verified in light and dark gallery screenshots.

**Goldens and compare (P-022).** Goldens are captured with `--motion disabled` for deterministic still frames
and compared with `scripts/compare_widget_goldens.py` (tolerance 3 per channel, max 0.2 % differing pixels, max
mean absolute difference 0.75).

### 1.12 Independent quality-review fixes (2026-12-23)

`rust-code-reviewer` reviewed the uncommitted B2 changes against explicit criteria; the full report and per-item
resolution are in `Subagent findings/RUST_CODE_REVIEW_FINDINGS.md` (repo root). Fixes applied and covered by targeted tests:

- **AsyncImage lifecycle:** disconnected channel (panicking decoder) and poisoned lock become `Failed` instead of
  staying `Loading`; state key is a global `Id::unique` by source; a `Failed` entry created without a decoder is
  retried when a decoder widget appears; the source/texture cache is bounded to 64 sources (oldest state removed,
  dropping its `TextureHandle`).
- **Menu submenu keyboard ownership:** the root surface is the single owner of keyboard handling; the child
  submenu ignores keys and renders `inherited_highlight` from the root's `sub_highlight`; Left closes the submenu
  on the root; no child `MenuState` is stored, and close clears any submenu state. Reopening no longer reuses a
  stale highlight, and toggles inside submenus keep the menu open.
- **SelectionBar global keys:** Delete/Escape only act when no text field owns the keyboard, no popup is open, no
  modal layer is active, and no focused text field handled Escape this frame (TextBox/SearchBox record focused-field
  Escape across egui's `begin_pass` focus clear); keys are consumed when handled.
- **Focus locking:** `lock_focus_arrows_for` sets `escape: false` and no longer cancels focus direction globally; a
  new `cancel_directional_focus` is called only when a list/menu/slider consumes an arrow key, so Tab still walks
  out of a list and Escape surrenders focus.
- **Dialog Tab wrap:** only the wrap edge is intercepted before the buttons render (clears `FocusDirection`, requests
  the wrap target; Shift read from the Tab key event); idle frames keep the wrapped focus.
- **Slider PageUp/PageDown:** direction-aware snapping (`ceil`/`floor`) so 5 % < step still moves; arrow steps start
  from the nearest grid point.
- **CommandBar:** all-fit check before reserving overflow width.
- **Context menu:** clicks inside the popup rect (`ctx.read_response(id)`) are not outside clicks, so multi-select
  toggle rows keep a context menu open.
- **ContentUnavailableView:** height includes the action button row, so wrapped messages do not push the action
  over following content.
- **Cache keys:** `style::text_hash` keys DropDownButton accessible names and SelectionBar tooltips (equal-length
  value changes invalidate); `pending_focus` is cleared when a count/group change removes its target.
- **Avatar:** all 48 fan wedges emitted (`1..=segments`), one bounded cache entry per avatar keyed with rect+alpha,
  initials cached; ComboBox pointer selection returns focus to the combo; Breadcrumb overflow uses
  `menu::menu_button` (arrow lock + focus restore).
- **Golden scripts:** mean absolute difference over all three channels, negative tolerance rejected with exit 2,
  `--capture` failure returns setup exit 2 and cleans the temp dir, capture script checks both display passes and
  stops headless displays on failure.
- **Verified non-defect:** `stagger_progress` is already instant when motion is static because `motion.normal_ms`
  is zeroed by `MotionTokens::effective` (so `stagger_delay_ms` is 0 and no delayed repaint is scheduled).

## 8. P6-B3 input system — accelerators, pointer, gestures & DnD

Upstream reference: `/home/zain/Projects/screenbox` @ `e267e222`. The registry fixture is generated by
`scripts/extract-accelerators.py` (`crates/screenbox-ui/tests/fixtures/accelerators.json`): **80 active XAML
declarations + 1 commented-out Space declaration** (`PlayerControls.xaml:371`, handled by the PlayerPage
preview key-down/up hold as `player.space_hold`; total 81 `<KeyboardAccelerator` grep matches) plus **16**
code-behind/preview keys. `crates/screenbox-ui/tests/input_registry.rs` asserts every row matches the typed
`REGISTRY` in `screenbox-ui::input::accelerators`.

### 8.1 Hotkey display, Linux key mapping, OSD badges

- **Display names** (`keyboard::format_chord`): Windows modifier order `Ctrl`, `Alt`, `Windows`, `Shift`,
  joined by the localized `KeyboardAcceleratorValueSeparator` (`+`); key names come from
  `KeyboardResources.resw` (`Esc`, `Space`, `PageUp`, `PageDown`, `Home`, `End`, `Left`, `Up`, `Right`, `Down`,
  `Delete`, `Num 0`–`Num 9`); letters, digits, `F1`–`F24`, OEM literals `=`, `-`, `,`, `.`, `+` are literal;
  a key equal to a modifier part is not repeated. Tooltips: `{label} ({accelerator})` with the first enabled
  accelerator when a keyboard is present (`format_tooltip`; Hebrew RTL hook kept for parity).
- **Linux physical key mapping** (`KeyCode::from_evdev`, layout-independent): KEY_EQUAL 13 → `OemPlus`
  (upstream 0xBB), KEY_COMMA 51 → `OemComma` (0xBC), KEY_MINUS 12 → `OemMinus` (0xBD), KEY_DOT 52 →
  `OemPeriod` (0xBE); KEY_KPPLUS 78 → `Add`, KEY_KPMINUS 74 → `Subtract`; KEY_KP0–9 82/79/80/81/75/76/77/71/72/73 →
  `Numpad(0..9)` distinct from top-row KEY_1..0 2..11 → `Digit(1..0)`; KEY_F1..F12 59..68/87/88 and F13..24
  183..194 → `Function`; arrows 103–108, Home/End/PageUp/PageDown 102/107/104/109, Delete 111, Space 57,
  Enter 28/96, Escape 1, Tab 15, letters 16..25/30..38/44..50. `KeyCode::from_egui` covers egui-driven tests
  (`Key::Plus`/`Minus`/`Comma`/`Period` map to the OEM keys; backend callers with winit physical keycodes use
  `from_evdev`).
- **OSD badge glyphs** (`OsdKind::icon`, `GlyphConverter.ToOsdBadgeGlyph`): Play `E768` (`Icon::Play`), Pause `E769`,
  Rewind `E973` (`ChevronLeftMed`), FastForward `E974` (`ChevronRightMed`), Next `E893`, Previous `E892`, Volume
  level glyphs `E992`–`E995` (0/mute `E74F`), RateUp `E628` (`FastForward`), RateDown `E627` (`Rewind`).
- **Scope precedence**: dialog > popup/menu > player > page/list > shell > global; an open dialog allows only
  dialog entries, an open menu only popup entries; a focused text input blocks bare keys but keeps
  Ctrl/Alt/Windows/function keys; IME composition blocks all shortcuts. Disabled conditions block action and OSD.

### 8.2 Accelerator registry (96 entries)

| id | scope | chord | action | enabled | repeat | label key | display override | upstream |
|---|---|---|---|---|---|---|---|---|
| `playqueue.select_all` | List | `Ctrl+A` | `SelectAll` | ListHasItems | IgnoreRepeat | SelectAll |  | `Screenbox/Controls/PlayQueueControl.xaml:244` |
| `more.open_files` | Popup | `Ctrl+O` | `OpenFiles` | MoreMenuOpen | IgnoreRepeat | OpenFiles |  | `Screenbox/Controls/PlayerControls.xaml:76` |
| `more.properties` | Popup | `Ctrl+I` | `Properties` | MoreMenuOpen | IgnoreRepeat | Properties |  | `Screenbox/Controls/PlayerControls.xaml:110` |
| `more.save_frame` | Popup | `Shift+S` | `SaveFrame` | MoreMenuOpen | IgnoreRepeat | SaveCurrentFrame |  | `Screenbox/Controls/PlayerControls.xaml:191` |
| `more.cast` | Popup | `Ctrl+K` | `Cast` | MoreMenuOpen | IgnoreRepeat | Cast |  | `Screenbox/Controls/PlayerControls.xaml:203` |
| `more.compact_overlay` | Popup | `Ctrl+M` | `ToggleCompactOverlay` | MoreMenuOpen | IgnoreRepeat | CompactOverlayToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:290` |
| `more.fullscreen_f` | Popup | `F` | `ToggleFullscreen` | MoreMenuOpen | IgnoreRepeat | FullscreenToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:306` |
| `more.fullscreen_f11` | Popup | `F11` | `ToggleFullscreen` | MoreMenuOpen | IgnoreRepeat | FullscreenToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:310` |
| `player.play_pause_p` | Player | `P` | `PlayPause` | ActiveItemAndMedia | IgnoreRepeat | PlayPause |  | `Screenbox/Controls/PlayerControls.xaml:369` |
| `player.play_pause_k` | Player | `K` | `PlayPause` | ActiveItemAndMedia | IgnoreRepeat | PlayPause |  | `Screenbox/Controls/PlayerControls.xaml:370` |
| `player.previous_track_shift_p` | Player | `Shift+P` | `PreviousTrack` | ActiveItemAndMedia | IgnoreRepeat | PreviousTrack |  | `Screenbox/Controls/PlayerControls.xaml:371` |
| `player.previous_track_page_up` | Player | `PageUp` | `PreviousTrack` | ActiveItemAndMedia | IgnoreRepeat | PreviousTrack |  | `Screenbox/Controls/PlayerControls.xaml:387` |
| `player.next_track_shift_n` | Player | `Shift+N` | `NextTrack` | ActiveItemAndMedia | IgnoreRepeat | NextTrack |  | `Screenbox/Controls/PlayerControls.xaml:391` |
| `player.next_track_page_down` | Player | `PageDown` | `NextTrack` | ActiveItemAndMedia | IgnoreRepeat | NextTrack |  | `Screenbox/Controls/PlayerControls.xaml:405` |
| `player.mute_button` | Player | `M` | `ToggleMute` | ActiveItem | IgnoreRepeat | MuteToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:409` |
| `player.shuffle` | Player | `Ctrl+S` | `ToggleShuffle` | ActiveItem | IgnoreRepeat | ShuffleMode_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:511` |
| `player.repeat` | Player | `Ctrl+R` | `ToggleRepeat` | ActiveItem | IgnoreRepeat | RepeatMode_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:532` |
| `player.subtitle_toggle` | Player | `C` | `ToggleSubtitle` | SubtitleSingleTrack | IgnoreRepeat |  |  | `Screenbox/Controls/PlayerControls.xaml:548` |
| `player.subtitle_cycle_forward` | Player | `Ctrl+C` | `CycleSubtitleForward` | ActiveItemAndMedia | IgnoreRepeat |  |  | `Screenbox/Controls/PlayerControls.xaml:562` |
| `player.subtitle_cycle_backward` | Player | `Ctrl+Shift+C` | `CycleSubtitleBackward` | ActiveItemAndMedia | IgnoreRepeat |  |  | `Screenbox/Controls/PlayerControls.xaml:563` |
| `player.compact_overlay_button` | Player | `Ctrl+M` | `ToggleCompactOverlay` | ActiveItem | IgnoreRepeat | CompactOverlayToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:567` |
| `player.fullscreen_button_f` | Player | `F` | `ToggleFullscreen` | PlayerVisible | IgnoreRepeat | FullscreenToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:599` |
| `player.fullscreen_button_f11` | Player | `F11` | `ToggleFullscreen` | PlayerVisible | IgnoreRepeat | FullscreenToggle_Variant0 |  | `Screenbox/Controls/PlayerControls.xaml:617` |
| `selection.delete` | List | `Delete` | `DeleteSelection` | SelectionRemoveVisible | IgnoreRepeat | Delete | Del | `Screenbox/Controls/SelectionBarControl.xaml:44` |
| `selection.clear` | List | `Escape` | `ClearSelection` | SelectionVisible | IgnoreRepeat | Clear |  | `Screenbox/Controls/SelectionBarControl.xaml:110` |
| `player.mute_toggle` | Player | `M` | `ToggleMute` | ActiveItemAndMedia | IgnoreRepeat | MuteToggle_Variant0 |  | `Screenbox/Controls/VolumeControl.xaml:59` |
| `media_menu.open_in_explorer` | Popup | `F3` | `OpenInFileExplorer` | MediaMenuOpenWithLocation | IgnoreRepeat |  |  | `Screenbox/Flyouts/MediaMenuFlyout.xaml:69` |
| `home.select_all` | List | `Ctrl+A` | `SelectAll` | ListHasItems | IgnoreRepeat | SelectAll |  | `Screenbox/Pages/HomePage.xaml:200` |
| `shell.toggle_pane` | Shell | `Ctrl+E` | `TogglePane` | Always | IgnoreRepeat |  |  | `Screenbox/Pages/MainPage.xaml:97` |
| `shell.focus_search` | Shell | `Ctrl+F` | `FocusSearch` | Always | IgnoreRepeat | SearchBoxToolTip |  | `Screenbox/Pages/MainPage.xaml:100` |
| `shell.navigate_home` | Shell | `Ctrl+H` | `NavigateHome` | Always | IgnoreRepeat | Home |  | `Screenbox/Pages/MainPage.xaml:110` |
| `shell.navigate_music` | Shell | `Ctrl+U` | `NavigateMusic` | Always | IgnoreRepeat | MusicLibrary |  | `Screenbox/Pages/MainPage.xaml:121` |
| `shell.navigate_videos` | Shell | `Ctrl+D` | `NavigateVideos` | Always | IgnoreRepeat | VideoLibrary |  | `Screenbox/Pages/MainPage.xaml:134` |
| `shell.navigate_network` | Shell | `Ctrl+N` | `NavigateNetwork` | Always | IgnoreRepeat | Network |  | `Screenbox/Pages/MainPage.xaml:145` |
| `shell.navigate_queue` | Shell | `Ctrl+Q` | `NavigateQueue` | Always | IgnoreRepeat | PlayQueue |  | `Screenbox/Pages/MainPage.xaml:162` |
| `shell.navigate_playlists` | Shell | `Ctrl+P` | `NavigatePlaylists` | Always | IgnoreRepeat | Playlists |  | `Screenbox/Pages/MainPage.xaml:175` |
| `shell.navigate_settings` | Shell | `Ctrl+G` | `NavigateSettings` | Always | IgnoreRepeat | Settings |  | `Screenbox/Pages/MainPage.xaml:196` |
| `autosuggest.focus_search` | Shell | `Ctrl+F` | `FocusSearch` | Always | IgnoreRepeat | SearchBoxToolTip |  | `Screenbox/Pages/MainPage.xaml:220` |
| `player.volume_up_plus` | Player | `OemPlus` | `VolumeUp` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:123` |
| `player.volume_up_add` | Player | `Add` | `VolumeUp` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:124` |
| `player.volume_down_minus` | Player | `OemMinus` | `VolumeDown` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:125` |
| `player.volume_down_subtract` | Player | `Subtract` | `VolumeDown` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:126` |
| `player.volume_up_up` | Player | `Up` | `VolumeUp` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:127` |
| `player.volume_down_down` | Player | `Down` | `VolumeDown` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:128` |
| `player.seek_backward` | Player | `Left` | `SeekBackward` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:130` |
| `player.seek_backward_double` | Player | `Ctrl+Left` | `SeekBackwardDouble` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:131` |
| `player.seek_backward_slow` | Player | `Shift+Left` | `SeekBackwardSlow` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:135` |
| `player.seek_forward` | Player | `Right` | `SeekForward` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:139` |
| `player.seek_forward_double` | Player | `Ctrl+Right` | `SeekForwardDouble` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:140` |
| `player.seek_forward_slow` | Player | `Shift+Right` | `SeekForwardSlow` | PlayerVisible | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:144` |
| `player.rewind_step` | Player | `J` | `RewindStep` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:148` |
| `player.fast_forward_step` | Player | `L` | `FastForwardStep` | MediaPresent | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:149` |
| `player.frame_step_forward` | Player | `OemPeriod` | `FrameStepForward` | PlayerVisiblePausedCanSeek | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml:151` |
| `player.frame_step_backward` | Player | `OemComma` | `FrameStepBackward` | PlayerVisiblePausedCanSeek | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml:152` |
| `player.rate_up` | Player | `Shift+OemPeriod` | `RateUp` | PlayerVisible | Repeat | PlaybackSpeed |  | `Screenbox/Pages/PlayerPage.xaml:154` |
| `player.rate_down` | Player | `Shift+OemComma` | `RateDown` | PlayerVisible | Repeat | PlaybackSpeed |  | `Screenbox/Pages/PlayerPage.xaml:158` |
| `player.resize_grow` | Player | `Ctrl+OemPlus` | `ResizeGrow` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:163` |
| `player.resize_shrink` | Player | `Ctrl+OemMinus` | `ResizeShrink` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:167` |
| `player.resize_50` | Player | `Number1` | `Resize50Percent` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:171` |
| `player.resize_100` | Player | `Number2` | `Resize100Percent` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:172` |
| `player.resize_150` | Player | `Number3` | `Resize150Percent` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:173` |
| `player.resize_fit` | Player | `Number4` | `ResizeFit` | MediaPresentNotCompactFullscreen | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:174` |
| `player.seek_percent_0` | Player | `NumberPad0` | `SeekPercent(0)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:176` |
| `player.seek_percent_10` | Player | `NumberPad1` | `SeekPercent(10)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:177` |
| `player.seek_percent_20` | Player | `NumberPad2` | `SeekPercent(20)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:178` |
| `player.seek_percent_30` | Player | `NumberPad3` | `SeekPercent(30)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:179` |
| `player.seek_percent_40` | Player | `NumberPad4` | `SeekPercent(40)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:180` |
| `player.seek_percent_50` | Player | `NumberPad5` | `SeekPercent(50)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:181` |
| `player.seek_percent_60` | Player | `NumberPad6` | `SeekPercent(60)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:182` |
| `player.seek_percent_70` | Player | `NumberPad7` | `SeekPercent(70)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:183` |
| `player.seek_percent_80` | Player | `NumberPad8` | `SeekPercent(80)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:184` |
| `player.seek_percent_90` | Player | `NumberPad9` | `SeekPercent(90)` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:185` |
| `player.seek_start` | Player | `Home` | `SeekStart` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:186` |
| `player.seek_end` | Player | `End` | `SeekEnd` | PlayerVisibleAndMedia | Repeat |  |  | `Screenbox/Pages/PlayerPage.xaml:187` |
| `player.escape` | Player | `Escape` | `EscapePlayer` | PlayerVisible | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml:189` |
| `player.restore_button` | Player | `I` | `RestorePlayer` | PlayerVisibleMinimal | IgnoreRepeat | PlayerRestoreKey |  | `Screenbox/Pages/PlayerPage.xaml:384` |
| `player.minimize_button` | Player | `I` | `MinimizePlayer` | PlayerVisibleFullscreen | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml:528` |
| `playlist.delete_menu` | Popup | `Delete` | `DeleteSelection` | PlaylistDeleteMenuOpen | IgnoreRepeat | Delete |  | `Screenbox/Pages/PlaylistsPage.xaml:67` |
| `playlist.delete_button` | List | `Delete` | `DeleteSelection` | SelectionRemoveVisible | IgnoreRepeat | Delete |  | `Screenbox/Pages/PlaylistsPage.xaml:172` |
| `playlists.select_all` | List | `Ctrl+A` | `SelectAll` | ListHasItems | IgnoreRepeat | SelectAll |  | `Screenbox/Pages/PlaylistsPage.xaml:193` |
| `shell.back.alt_left` | Shell | `Alt+Left` | `Back` | Always | IgnoreRepeat | Back |  | `Screenbox/Pages/MainPage.xaml.cs:208-222` |
| `shell.back.mouse_xbutton1` | Shell | `XButton1` | `Back` | Always | IgnoreRepeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:239-246` |
| `shell.gamepad.rewind` | Shell | `GamepadRightThumbstickLeft` | `RewindStep` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.rewind_shoulder` | Shell | `GamepadLeftShoulder` | `RewindStep` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.fast_forward` | Shell | `GamepadRightThumbstickRight` | `FastForwardStep` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.fast_forward_shoulder` | Shell | `GamepadRightShoulder` | `FastForwardStep` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.rewind_trigger` | Shell | `GamepadLeftTrigger` | `RewindStep` | QueueNonEmptyAndPlayerVisible | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.fast_forward_trigger` | Shell | `GamepadRightTrigger` | `FastForwardStep` | QueueNonEmptyAndPlayerVisible | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.volume_up` | Shell | `GamepadRightThumbstickUp` | `VolumeUp` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.volume_down` | Shell | `GamepadRightThumbstickDown` | `VolumeDown` | QueueNonEmpty | Repeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.play_pause` | Shell | `GamepadX` | `PlayPause` | QueueNonEmpty | IgnoreRepeat | PlayPause |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `shell.gamepad.toggle_player` | Shell | `GamepadView` | `TogglePlayer` | QueueNonEmptyAndPlayerOrNavExpanded | IgnoreRepeat |  |  | `Screenbox/Pages/MainPage.xaml.cs:80-88` |
| `player.gamepad.queue` | Player | `GamepadY` | `ShowPlayQueue` | PlayerVisibleNotCompact | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml.cs:73-101` |
| `player.gamepad.menu` | Player | `GamepadMenu` | `ShowPlayerMenu` | PlayerVisible | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml.cs:73-101` |
| `player.gamepad.hide_controls` | Player | `GamepadB` | `HidePlayerControls` | PlayerVisibleDefaultControls | IgnoreRepeat |  |  | `Screenbox/Pages/PlayerPage.xaml.cs:73-101` |
| `player.space_hold` | Player | `Space` | `PlayPauseHold` | PlayerVisible | IgnoreRepeat | PlayPause |  | `Screenbox/Pages/PlayerPage.xaml.cs:471-492` |

The one commented-out upstream declaration: `Screenbox/Controls/PlayerControls.xaml:371` `Space`
(`<!--<KeyboardAccelerator Key="Space" .../>-->`); Space is handled by PlayerPage preview keydown/keyup
(`player.space_hold`, 500 ms hold-to-speed state machine).

### 8.3 Gestures, touchpad and wheel math

| Rule | Value (upstream source) | Port |
|---|---|---|
| Touchpad wheel heuristic | delta 0 → false; granular = abs(delta) < 120 or delta % 120 != 0; granular always touchpad and records timestamp; wheel-like within < 300 ms of last granular is touchpad and refreshes timestamp (`TouchpadHelper.cs`) | `gestures::is_touchpad_delta_at` + thread-local state, `reset_touchpad()`; injectable clock (documented deviation) |
| Tap gesture | tap disabled or no media → ignore; first click debounces 200 ms; second click within 200 ms cancels the pending tap (`PlayerElementViewModel.OnClick`) | `PlayerGestures::on_click` / `tick` (`ClickOutcome::{Ignore,Pending,DoubleTap}`) |
| Swipe | 100 px cumulative threshold; dominant axis; only when perpendicular slide setting is disabled; X>0 → SwipeRight, Y>0 → SwipeDown; change = 5 (`ProcessSwipeGesture`) | `process_swipe` |
| Slide lock | 50 px dominant axis when setting enabled; vertical volume = trunc(-(deltaY / RawPixelsPerViewPixel)); horizontal seek = 200 ms * deltaX / scale, baseline captured at lock time; non-seekable horizontal ignored (`ProcessSlideGesture`) | `process_slide` returns `SlideEffect::{VolumeDelta, Seek{offset_ms,target_ms}}`; `on_manipulation_completed` resets orientation and emits 100 ms controls-delay override + time override false |
| Hold gesture | enabled only when GesturePressAndHold and not paused; effective speed 2.0x or 4.0x when current rate >= 2.0; RateUp infinite OSD; Completed/Canceled restore previous rate + RateDown OSD (`ProcessHoldingGesture`) | `process_holding` (`HoldingState::{Started,Completed,Canceled}`) |
| Gesture actions | `None/PlayPause/Rewind/FastForward/DecreaseVolume/IncreaseVolume/DecreaseRate/IncreaseRate/PreviousTrack/NextTrack/PreviousChapter/NextChapter`; rate delta = change/20 (change=5 → 0.25), clamp 0.25–4.0; Rewind/FastForward use configured 5 s steps (`ProcessPlayerGesture`) | `action_effect` returns `GestureEffect { effect, osd, time_change_override }` |
| Desktop defaults | Tap=PlayPause, SwipeUp=IncreaseVolume, SwipeDown=DecreaseVolume, SwipeLeft=Rewind, SwipeRight=FastForward, SlideVertical/Horizontal/PressAndHold=true, Rewind/FastForwardStep=5 s (`PlayerSettingsContext.cs`) | `GestureSettings::desktop()` |
| Player vertical wheel | ±2 volume; touchpad inverted (`ProcessPointerWheelInput`) | `player_wheel_volume_step` |
| Player horizontal wheel | `-(delta/12)` s, minimum magnitude 0.5 s, 1 s debounced baseline, time override + position status | `player_wheel_seek_seconds`, `WheelSeekState::apply` |
| Volume slider wheel | ±5, touchpad inverted (`VolumeControl.xaml.cs:72-82`) | `volume_slider_wheel_step` |
| Seek bar wheel | 5 s default, Ctrl 10 s, Shift 2 s; touchpad inverted; signed-time OSD (`SeekBarViewModel.cs:204-237`) | `seek_bar_wheel_millis` |
| List wheel | normal scroll; no Ctrl+wheel zoom upstream | `WheelSurface::List` → `WheelOutcome::ListScroll` |
| Play/pause hold | Space/GamepadX preview: 500 ms debounce if press-and-hold enabled and playing; release before → toggle once; after → rate 2.0/4.0x + infinite RateUp OSD, restore + RateDown OSD; P/K immediate, no double-fire | `PlayPauseHold` (`press/tick/release/cancel`, `HoldOutcome`) |

### 8.4 Pointer, cursor, drag & drop

- Player click (`OnPlayerClick`): controls hidden → show controls + restart auto-hide delay; controls visible + tap
  gesture disabled → hide controls; controls visible + tap gesture configured → delegate to the 200 ms tap
  debounce and focus the first control. Double-click player → toggle fullscreen; double-click title bar → maximize.
- Mouse buttons: `XButton1` → Back; primary/secondary are selection/context gestures; middle and `XButton2`
  are inert (forward button out of scope). Cursor: hidden only while player is visible and controls hidden;
  default elsewhere; restored on show/exit.
- Pointer motion: visibility override suppresses show/delay; while dragging the seek bar controls stay shown
  without restarting the hide delay; otherwise show controls and restart `ControlsHideDelay` (default 3 s, 0 clamped to
  3000 ms). Leaving the window does not hide controls immediately.
- DnD decisions (`pointer::dnd_drag_over` / `dnd_drop`): shell NavigationView accepts files/folders/URIs with
  operation Link and caption "Play" → PlayFiles (enqueue-all-folder setting) or PlayUri; Player root: a single
  supported subtitle file with current media → AddExternalSubtitle (SubtitleAdded notification in P7), single URI →
  PlayUri, files/folders → PlayFiles; PlayQueue appends files; Playlist adds items; unsupported/empty/subtitle-only
  elsewhere rejected with no change. Backend hook is winit DnD (Wayland data-device / X11 XDND), non-blocking.
- App bindings (`crates/screenbox-app/src/input_bindings.rs`): maps UI gesture `PlaybackActionKind` ↔ core
  `PlaybackActionKind` (same integer values 0–11), `OsdKind` → core `PlaybackCommandKind` (PlayPause resolved from
  playing state), and wraps `dispatch` + hold/gesture/wheel-seek state for winit backends; `InputTarget` records typed
  `InputAction`s deterministically for tests.

### 8.5 Verification status (PASS 2026-12-23; backend hookup promoted to P6-B4 T6.4.6)

- Done and tested: fixture extraction/diff (80 XAML + 1 commented + 16 code-behind = 96 registry entries),
  table-driven dispatch, precedence/focus/IME, disabled conditions, repeat policy, mirrored shortcuts, hold state
  machine, keyboard display/evdev mapping, OSD badge glyph mapping, pointer/wheel/DnD decisions, touchpad
  heuristic and gesture vectors, app bindings tests.
- Probe routed through the real registry (`crates/screenbox-app/src/probe.rs`): egui key events → `InputEvent`
  (`KeyCode::from_egui` on the egui physical key, Ctrl/Alt/Shift) → `InputBindings::handle_key` → typed
  `InputAction` → probe action + marker. The probe owns **no** shortcuts; the old ad-hoc `Ctrl+H` toggle / `F10` /
  `Ctrl+Q` quit are gone (`Ctrl+Q` is `NavigateQueue` upstream). `focused_text_input: ctx.text_edit_focused()` and
  IME preedit/commit state feed `InputContext`, so bare-key accelerators are blocked while typing.
- Injected X11 E2E (headless Xwayland `:9`, `tests/e2e/runner.py run --case input`): `Ctrl+E` toggles pane
  (visible 0→1), `Ctrl+F` focuses search, typed `beethoven` arrives with no `navigate` marker emitted, `Ctrl+H` →
  Home, `Ctrl+U` → Music, `Alt+Left` → Back; window closed via `WM_DELETE_WINDOW` (`input_inject.py
  close-window`), exit 0. All 8 harness cases pass (`startup`, `input`, `click`, `scroll`, `idle-memory`,
  `bad-args`, `print-dirs`, `print-manifest`).
- Native Wayland marker smoke (`WINIT_UNIX_BACKEND=wayland`, `WAYLAND_DISPLAY=screenbox-hl-wl`,
  `--exit-after 1500`): `startup`, `window`, `first_frame` (94.6 ms), `texture`, `button` markers, `frame`
  heartbeat, `exit_after`, `quit`, `shutdown reason=clean`, exit 0. XTEST input cannot be injected into native
  Wayland (no `wtype`/`ydotool`), so input on Wayland is verified via the Xwayland path and the Wayland run is
  markers-only.
- Promoted to **P6-B4 T6.4.6** (removes the B3/B4 boundary ambiguity): winit event-loop hookup via
  `eframe::App::raw_input_hook`/`output_hook` (raw physical keycodes `KeyCode::from_evdev` for exact OEM/numpad
  identity, pointer `XButton1`/`Extra1`, wheel + touchpad heuristic, DnD `hovered_files`/`dropped_files`, gamepad)
  and the full shell/player injected-input E2E matrix on X11 + native Wayland (needs the real window/shell). No
  deferred target is faked in the app path; every shortcut already lives in the registry + fixture.

## 9. P6-B4 — Shell, route table, search, window modes & winit host

Shell state lives in `crates/screenbox-ui/src/shell/{mod,titlebar,transitions,page_stack,navigation}.rs`
and the app modules `crates/screenbox-app/src/{window,routes,page_stack,search_binding,shell,winit_host}.rs`.
`probe.rs` was retired; the app binary runs the real shell through its own winit 0.30 + egui-winit 0.38 +
egui-wgpu 0.38 host (`winit_host.rs`; decision D4 in `Current batch/current_batch.md`/batch log — eframe's `raw_input_hook`
collapses numpad vs top-row digits and loses wheel phase/DnD/back-button identity).

### 9.1 Route table (24 routes = 22 VM pages + Main + Player)

| Route (`name`) | VM kind | Title (en-US key) | Placeholder owner | Static nav item | Nested tabs |
|---|---|---|---|---|---|
| `main` (MainPage) | — | `AppShortName` ("Screenbox") | real shell | — | — |
| `player` (PlayerPage) | — | `SettingsCategoryPlayer` ("Player") | P7-B10 | — | — |
| `home` | Home | `Home` | P7-B2 | Home | — |
| `videos` | Videos | `VideoLibrary` | P7-B3 | Videos | `folder_view`, `all_videos` |
| `all_videos` | AllVideos | `AllVideos` | P7-B3 | Videos | — |
| `folder_view` | FolderView | `Folder` | P7-B3 | metadata root | — |
| `folder_list_view` | FolderListView | `Folder` | P7-B3 | metadata root | — |
| `music` | Music | `MusicLibrary` | P7-B4 | Music | `songs`, `albums`, `artists` |
| `songs` | Songs | `Songs` | P7-B4 | Music | — |
| `albums` | Albums | `Albums` | P7-B4 | Music | — |
| `artists` | Artists | `Artists` | P7-B4 | Music | — |
| `album_details` | AlbumDetails | `PropertyAlbum` ("Album") or entity label | P7-B4 | metadata root (Music) | — |
| `artist_details` | ArtistDetails | `Artist` or entity label | P7-B4 | metadata root (Music) | — |
| `network` | Network | `Network` | P7-B7 | Network | — |
| `play_queue` | PlayQueue | `PlayQueue` | P7-B8 | Play queue | — |
| `playlists` | Playlists | `Playlists` | P7-B5 | Playlists | — |
| `playlist_details` | PlaylistDetails | `Playlists` or entity label | P7-B5 | metadata root (Playlists) | — |
| `settings` | Settings | `Settings` | P7-B9 | Settings (footer) | — |
| `search_result` | SearchResult | `SearchResultHeader` with query | P7-B6 | none (cleared) | — |
| `{artist,album,song,video,playlist}_search_result` | Artist/Album/Song/Video/PlaylistSearchResult | matching `SearchResult*Header` | P7-B6 | none (cleared) | — |

- Route params (`RouteParam`): `None`, `PlayFiles(bool)`, `NavigationMetadata { root_vm, label }`,
  `Search { query }`, `Entity { label }`; placeholders accept any parameter and ignore it (`PlaceholderPage`).
- Selection sync (`MainPage.xaml.cs:274-303`): top-level page type or nested tab selects its static `nav_parent`;
  otherwise `NavigationMetadata.root_vm` selects its root (Music for album/artist/details, Playlists for playlist,
  Videos/Network for folders); direct detail navigation (plain `Entity`/`Search` param) clears selection. Settings
  is a real footer route and selects like the others.
- Duplicate navigation (`route == current`) is suppressed (no back entry, `action name=navigate_suppressed`).
  Nested tab frames snapshot/restore through `NestedStateStore<RouteId, StackSnapshot<RouteId>>` (Music/Videos);
  back precedence: overlay pane (Compact/Minimal) → visible player (mode exit else collapse) → nested frame → root
  frame. Unknown route names (`RouteId::from_name`) resolve to `None` (no navigation).
- `Main` is the shell itself; `Player` is the overlay page (placeholder until P7-B10). Every route except `Main`
  is a P6-B4 placeholder page rendering the localized title (TitleMedium 32/40) + centered
  `Placeholder — <Page> (<P7-Bx>)` marker and an AccessKit heading; replaced per owning batch in P7.

### 9.2 NavigationView items, keys & adaptive chrome

Exact `MainPage.xaml:102-200` items (`screenbox_ui::shell::navigation::ShellNavItem`):

| Tag | Label (`Key`) | Icon glyph (register) | Shortcut | Tooltip | Access key |
|---|---|---|---|---|---|
| `home` | Home (`Home`) | Home E80F | Ctrl+H | `Home (Ctrl+H)` | NH |
| `music` | Music (`MusicLibrary`) | Audio E8D6 | Ctrl+U | `Music (Ctrl+U)` | NM |
| `videos` | Videos (`VideoLibrary`) | MoviesGlyph E8B2 | Ctrl+D | `Videos (Ctrl+D)` | NV |
| `network` | Network (`Network`) | MapDrive E8CE | Ctrl+N | `Network (Ctrl+N)` | NN |
| *(separator)* | — | — | — | — | — |
| `queue` | Play queue (`PlayQueue`) | PlaylistMusicGlyph E93F (RTL PlaylistMusicMirrored F006F) | Ctrl+Q | `Play queue (Ctrl+Q)` | NQ |
| `playlists` | Playlists (`Playlists`) | PlaylistGlyph F00A8 | Ctrl+P | `Playlists (Ctrl+P)` | NP |
| `settings` (footer) | Settings (`Settings`) | Setting E713 fallback | Ctrl+G | `Settings (Ctrl+G)` | NS |

Pane/key strings: toggle `NE`, pane search `NF`, back `B`, close `B` (`KeyboardResources`). Key-tip layer shows the
first character; after it is pressed the item tip narrows to the second (`NH` → `N`, then `H`). The shell disables the
widget's own Ctrl+E/Ctrl+F handling (`.pane_keys(false)`) so the P6-B3 registry is the single shortcut source.

| Display mode (width) | Closed pane | Open pane | Titlebar layout | Content |
|---|---|---|---|---|
| Expanded (≥ 1058) | 48 pt icon rail, `ShellState::Compact` | 320 pt inline pane, `Expanded` | back arrow always in 0–48 slot; icon 48–64; title 80; Close right | below titlebar (y=48): pane toggle row, search, items; content x=320 |
| Compact (701–1057) | 48 pt rail, `Compact` | 320 pt overlay below titlebar above content + dim scrim, `CompactPaneOverlay`; light-dismiss scrim click; selecting an item or search submit/choose closes it | same 48 pt titlebar inset (user-directed Linux layout; no 72/100 slot) | below titlebar; content x=48 |
| Minimal (< 701) | hidden; pane toggle + search buttons in a 40 pt header row below titlebar (`Minimal`) | full-width overlay pane below titlebar with light-dismiss scrim (`Minimal`, pane=1); item/search close it; back closes it first | same 48 pt titlebar inset | content starts below the 40 pt minimal header row; padding 16 |
| Player visible (`Visible`) | — | — | titlebar collapsed | player overlay (z-index 2); `Hidden` |
| Critical error | — | — | 16, Standard 32; back arrow hidden | ErrorInfo; nav collapsed; `CriticalErrorVisible` |

- Breakpoints are `BreakpointTokens::fluent()` 701/1058 (`display_mode`). Initial pane open: Expanded only; closed
  by default in Compact/Minimal. `shell_state()` resolves `Hidden`/`CriticalErrorVisible` ahead of navigation states.
- Reduced motion zeros the transition offsets (titlebar ±24, player frame −272, 200 ms label fade); tested in
  `shell::transitions`.

### 9.3 Title bar & window chrome

- `ShellTitleBar` wraps the P6-B2 `TitleBar`: 48 pt Tall on normal shell, 32 pt Standard in critical error; left
  margin 48 in Expanded/Compact/Minimal/CompactPaneOverlay (user-directed layout: back arrow always occupies the
  leading 0–48 titlebar slot, the pane toggle/search live below the titlebar, so the titlebar icon/title no longer
  shift with the display mode), 16 in critical error (back arrow hidden), 0 hidden. The embedded upstream
  `Square44x44Logo.targetsize-*_altform-unplated.png` icon (16/32/48 selected by DPI; 16×16 at x=48–64; 256 px for the
  winit window icon; same image in light/dark) is followed by a 16 pt gap and the title at x=80 in Caption 12/16.
  Caption buttons: Linux shell shows only the Close button (46 pt wide, AccessKit `Close`; `TitleBar::close_only(true)`;
  no minimize/maximize chrome — user-directed; double-click titlebar still toggles maximize and WM shortcuts remain).
  The standalone P6-B2 `TitleBar` keeps all three captions by default. Drag region excludes the Close button;
  press-drag starts `Window::drag_window`; inactive window tints caption glyphs #9B9B9B light / #717171 dark.
- Navigation pane geometry: NavigationView starts below the titlebar (y=48, height = window height − 48): first row
  is the pane toggle (hamburger, 40×36 at x=4), then the search box row, then items. The widget's own back button is
  disabled in the shell (`back_button(false)`); the always-visible titlebar Back button calls the same `go_back`
  precedence (no-op at root).
- Titlebar is drawn above the navigation overlay (egui Tooltip order) so it stays visible in compact/minimal
  overlays; drag region starts at the state margin, leaving the pane toggle/back/header buttons (x < 48) clickable.
- No app-enforced minimum window size (upstream `SetMinWindowSize` commented out); default window 1280×720; centred
  by the compositor; `--geometry WxH[+X+Y]` sets logical inner size/physical position (test hook); window state is
  **never** persisted across launches.
- Window modes (`WindowModeController`, pure): `Default`/`Compact`/`FullScreen`; `GetMaxWindowSize` = work area
  (else raw screen with 48 pt taskbar reserve) ÷ scale − 16 on both axes; `ResizeWindow(desired, scalar)` exact
  upstream algorithm (negative/empty → None; scalar 0 → fit min ratio; aspect preserved; width clamped to max;
  returns `newWidth/desiredWidth`); compact size 240×240 audio / `240×aspect × 240` video; fullscreen/compact
  remember in-session windowed bounds and restore size+position on exit; compact ignores fullscreen toggle; external
  fullscreen loss resets mode to Default; Escape/GoBack exits the mode first; `HideCursor`/`ShowCursor` only toggle
  when state changes; `always_on_top` command skipped and logged when unsupported.
- Platform limitations (documented): X11 supports borderless fullscreen, always-on-top (`WindowLevel::
  AlwaysOnTop` → `_NET_WM_STATE_ABOVE`), cursor hide, maximize/minimize and `drag_window` through winit/xcb.
  Wayland: fullscreen/xdg-toplevel, resize, minimize, cursor visibility and interactive move work via xdg-shell;
  always-on-top has no xdg-shell request and winit exposes no layer-shell, so the compact mode switch still
  resizes to 240×240 and the window-level request is a documented graceful no-op (log/tracing), never a fake
  success. No layer-shell dependency added in P6-B4. Multi-monitor fullscreen uses the compositor's current-output
  fullscreen. DPI: scale factor is read from winit and `egui_winit` handles scale-change events.

### 9.4 Shell search (real `SearchService` wiring)

- The pane `AutoSuggestBox` binds `search_query`; `.focus_search` is set by Ctrl+F, the pane search button
  (placeholder and compact rail icon button) and the minimal header search button; in Compact/Minimal the pane opens
  first. Accessible name `SearchBoxToolTip`; placeholder `SearchBoxPlaceholderText`; empty template
  `SearchNoResults` (`No results for "{0}"`) renders when the suggestion list resolves to no category rows.
- Suggestions come from `screenbox_media::search::get_suggestions` over the shell's library snapshot
  (`SearchLibrary`): empty until P7-B1 wires `FetchLibraries`; `--test-mode` + `SCREENBOX_E2E_SEARCH_FIXTURE=1`
  seeds a deterministic fixture (Sintel/Beethoven items across Song, Video, Artist, Album, Playlist) strictly for
  E2E. `None`-type suggestions (no match) are filtered out so the widget shows the empty template; category rows
  carry `GlyphConverter.ToSearchSuggestionGlyph` icons (Song Audio, Album MusicAlbum, Artist Contact, Video Movies,
  Playlist Playlist), accessible name `ItemLabelHelper.FormatAccessibleSearchSuggestionName` (`Song X`, `Album X`,
  `Artist X`, `Video X`, others text).
- Typing (`UserInput` change) updates the list in place with stable order (`search_binding::replace_in_place`
  tested); no flicker/animation; empty query clears the list. Up/Down moves the highlight (reported as
  `search_highlight`; text is not mutated on highlight — `UpdateTextOnSelect=False`; Enter/click chooses and sets
  the text once). Escape closes the list first and keeps text; a second Escape releases focus in the widget; clear
  button clears text and suggestions; outside click closes the list.
- QuerySubmitted with a chosen suggestion (`SelectSuggestion`): media (Song/Video) → `PlayMedia` (P6-B4 opens the
  placeholder player overlay Visible with the item considered active; playback/OSD deferred to P7-B10/B11 and
  reported `deferred=1`); Album/Artist/Playlist → `AlbumDetails`/`ArtistDetails`/`PlaylistDetails` with a plain
  `Entity` param (selection cleared, matching upstream direct Navigate). Raw query → trim; non-empty →
  `search_local_library` (count recorded) → `SearchResult` placeholder with `Search { query }`; empty →
  `search_noop` (no navigation). After either path query and suggestions clear; if the pane is open in
  Compact/Minimal it closes. Search chords remain inactive while the text field owns bare keys, while
  Ctrl/Alt/global chords still dispatch (P6-B3 contract).

### 9.5 Player visibility placeholder states & critical error

- `PlayerVisibilityState::{Hidden, Minimal, Visible}`. `Visible`: `ShellState::Hidden`, titlebar/nav collapsed and
  a black full-window placeholder page (`Player` heading + `Placeholder — Player (P7-B10)`), no fake surface or
  controls. `Minimal`: shell stays interactive with a 40 pt bottom mini bar inside the content region showing the
  same marker and a real `Restore immersive view` button wired to `RestorePlayer` (`I` also works when the player is
  Minimal). `Hidden`: nothing shown. Navigation away from a visible player first collapses it to Minimal when the
  session has a queue item else Hidden; Esc/GoBack exits fullscreen/compact first and otherwise collapses
  Visible → Minimal/Hidden. The minimal queue flag is derived from file activation / DnD / drawn media / test hook
  until the real queue arrives in P7-B8 (P7-B1 replaces the snapshot).
- Critical error (`SCREENBOX_E2E_CRITICAL_ERROR=1` test hook; real startup failure path `Shell::set_critical_error`
  ready for P7-B1): titlebar Standard 32 with 16 pt margin; navigation hidden; centered ErrorInfo with a 128 px
  accent sad face (drawn strokes, no emoji font), description `Critical error`, message, `CriticalErrorMoreInformation`
  and the GitHub link in hyperlink colour; AccessKit Alert on the message; navigation/shortcut dispatch disabled via
  the dialog context; window closes cleanly via WM_CLOSE.

### 9.6 Winit host & input hookup (T6.4.6)

- `winit_host.rs` owns `EventLoop<UserEvent = AccessKit | Repaint>`; window attributes: title from manifest, X11
  name/app-id `screenbox`, 1280×720 default, `--geometry`, no min size, code-drawn icon, Wayland name via winit.
  wgpu surface uses `egui_wgpu::Winit::Painter` with a display-handle-backed `WgpuSetup` (required on this
  Xwayland/GL host); AccessKit adapter initialised through `egui_winit::State::init_accesskit`; repaint callback
  schedules `ControlFlow::WaitUntil`; idle runs ~1 frame/s (heartbeat), animations request frames through egui.
- Event order: raw `WindowEvent` → `Shell::on_window_event` (registry) → if consumed, egui-winit is skipped for
  that event; otherwise egui-winit handles text/widgets. Handled chords execute before widgets so nothing fires
  twice; key releases are always forwarded unless they belong to a consumed press. Physical winit `KeyCode`s map
  directly to registry keys preserving numpad vs top-row (`Numpad5` vs `Digit5`), OEM `=`/`,`/`-`/`.`, F1–F24,
  arrows, Home/End/PageUp/PageDown, Delete, Space/Enter/Escape/Tab; winit `ModifiersChanged` drives modifiers;
  `MouseButton::Back` → `MouseXButton1` → Back; `MouseWheel` (line/pixel delta + touch phase) → player
  volume/seek wheel outcomes over a visible media session or forwarded list scroll otherwise; drag over the
  player feeds `PlayerGestures::process_slide` (cursor moves with left button down) and ``gesture slide`` markers;
  Space press drives `PlayPauseHold` with tick frames every ~40 ms and release/500 ms preview markers;
  `HoveredFile`/`DroppedFile` classify by path and run `pointer::dnd_drag_over`/`dnd_drop`; `Ime::Preedit`/`Commit`
  feed `ime_composing`; `Focused`/`Resized`/`Moved`/maximized keep shell state and bounds current. Gamepad keys are
  delivered by `Shell::inject_gamepad` (no virtual device on this host).
- Shell input context: `focused_text_input = ctx.text_edit_focused()` (updated each frame), `ime_composing`,
  `dialog_open` for critical error, player flags from visibility/window mode, `media_present`/`active_item`/`can_seek`/
  `playing` when a placeholder media session is active (opened file, DnD play, search media choose, or test hook),
  `subtitle_tracks = 1` in that session so `C` dispatches; list/selection flags remain false until real lists exist
  (selection shortcuts are blocked → no action, no OSD; unit tests cover enabled dispatch).
- Deferred player actions (transport/seek/volume/mute/shuffle/repeat/subtitles/menus/selection): dispatched through
  the registry, reported as `input` + `action name=deferred action=<Action>` markers; no playback state, transport
  UI or OSD is faked. Resize actions genuinely resize the placeholder window (current size × scalar; fit uses
  scalar 0 and max size) until P7-B10 supplies video dimensions.
- Known E2E limitations (documented, not hidden): XTEST cannot inject touch/multi-touch swipe/pinch, gamepad or
  DnD; those are exercised by unit/gesture tests plus the `SCREENBOX_E2E_GAMEPAD`/`SCREENBOX_E2E_DROP` test hooks
  (and drag slide through the pointer path). Winit auto-repeat classification is covered by P6-B3 unit tests.
  Horizontal wheel/seek-bar surfaces have unit coverage; X11 XTEST wheel is vertical only. Native Wayland runs
  markers-only (no XTEST/capture).

### 9.7 Test & E2E hooks (all test-mode only)

- `SCREENBOX_E2E_THEME=light|dark|system` (deterministic theme and goldens).
- `SCREENBOX_E2E_CRITICAL_ERROR=1|message` (critical-error state).
- `SCREENBOX_E2E_MEDIA=1` (placeholder player session with an active media item so the full input matrix dispatches;
  also set by positional file activation and by a search media suggestion / DnD play).
- `SCREENBOX_E2E_SEARCH_FIXTURE=1` (deterministic suggestion library; never reachable without `--test-mode`).
- `SCREENBOX_E2E_GAMEPAD=<KeyCode names comma-separated>` (injects gamepad presses on first frame).
- `SCREENBOX_E2E_DROP=<paths comma-separated>` (simulates DnD drops; classification and target matrix for real).
- CLI: `--test-mode`, `--test-fast-animations` (motion disabled), `--geometry WxH[+X+Y]`, `--exit-after MS`,
  `--data-dir/--config-dir/--cache-dir`, `--print-dirs`, `--print-manifest`, `--services-check`.
- E2E markers (`SBX_E2E ...`, all fields percent-encoded): `startup`, `shutdown`, `window created=1`,
  `first_frame ms`, `frame n/fps/p50/p95/max`, `quit reason`, `state` (state/mode/width/pane/route/title/selected/
  back/player/view_mode, emitted on change), `window_mode mode/width/height`, `player visibility/marker`,
  `error shown/message`, `control label/x/y/w/h/sx/sy` (nav items, toggle, back, search, caption buttons, minimal
  buttons, Restore button; re-emitted when rect changes), `action name=...` (toggle_pane, focus_search, navigate,
  navigate_suppressed, back, player_collapse, player_visibility, escape_player, restore_player, minimize_player,
  toggle_player, fullscreen, compact_overlay, maximize, caption, resize, search_choose, play_media, search_submit,
  search_noop, drop_play, deferred, exit_after), `input action/scope/id/repeat` (registry dispatch), `text value`
  (search query changes), `search open/query`, `search_suggestions count/query/empty_template`, `suggestion
  index/kind/text/accessible/icon`, `search_highlight index/text`, `wheel surface/kind/...`, `gesture kind/...`,
  `hold phase/toggle/rate/osd`, `dnd kind/target/accepted/operation/action/path`, `key` not emitted.
- `scripts/input_inject.py` adds `keydown`/`keyup` (held combos for hold tests); `tests/e2e/runner.py` steps
  `click_control`, `keydown`, `keyup`, `drag`, `scroll`; 17 builtin cases include `startup`, `input`, `click`,
  `scroll`, `idle-memory`, `shell_navigation`, `shell_compact`, `shell_minimal`, `shell_search`,
  `shell_search_details`, `window_modes`, `input_matrix`, `critical_error`, `dnd_drop`, CLI cases.
- Goldens: `scripts/capture_shell_goldens.sh` captures `tests/golden/p6-b4/`: expanded (1280×720), compact
  (800×600), minimal (600×360) and critical error in light/dark at 100 %, plus expanded light/dark at 200 %
  (2560×1440 display, `WINIT_X11_SCALE_FACTOR=2`), with `--test-mode --test-fast-animations`.

### 9.8 P6-B4 review corrections (2026-12-23)

The upstream-parity and code-review findings (see `Current batch/P6-B4_Problems.md` §9) correct several P6-B4
details recorded above: titlebar left margins are 48/72/100 (Expanded/CompactOverlay, Compact, Minimal), 16 critical,
0 hidden with centred content (icon at margin, title at margin+32); NavigationView starts at y=0 behind the
transparent titlebar with back (4,4,40,40; disabled at root) + toggle below, 40 pt search area + 8 pt gap, items at
y≈132, compact rail Search button in the search area, minimal closed back+toggle at y=4 (no search header) and
minimal open as a 320 pt overlay with Close + shifted toggle + light-dismiss scrim; nav item selected/hover use
subtle fill (not `control`), labels start at x=48, icon/label text primary, indicator 3×16 at x=pane+4, separator
8 pt full width; pane background transparent inline (acrylic only over overlays), single content-grid border from
y=0; critical error uses the rebuilt `ErrorInfo.xaml` layout; mini player is a 128 pt overlay with 12/10 (8/6
minimal) margins; search Up/Down previews suggestion text in the box, clicking the query icon submits, the
"No results" row is selectable, and unmatched-suggestion submit clears without navigating; player Escape hides
controls in Default and Back/GoBack exits compact/fullscreen first; catalogue playback from search/DnD defaults to
Minimal. User-directed deviations (close-only caption, unplated icon asset, FSI fallback glyphs) and the no-screenshot/
no-golden rule are recorded in `Current batch/P6-B4_Problems.md` §9 and `context/component_rules` workflow files.

### 9.9 Pane brand correction (user report, 2026-12-23)

The Screenbox icon + "Screenbox" title are painted by the NavigationView expanded pane header (logo x=48..64,
title x=80 after the back arrow; minimal open x=88/120) and disappear whenever the pane is compacted/closed
(compact rail, expanded-closed, minimal closed). The shell titlebar is now only the transparent drag strip +
Close caption; it no longer paints the app logo/title.
