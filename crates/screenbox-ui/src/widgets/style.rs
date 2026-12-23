//! Shared Fluent styling for the widget library.
//!
//! Every colour, radius, height, padding and duration a widget paints with is computed here from
//! [`ThemeTokens`], so no widget hard-codes a value and a theme change needs no widget change.
//!
//! Two rules keep the layer honest:
//!
//! * **No new palette fields.** The token JSON in `context/ui-design.md` §1.1 is diff-tested against
//!   `DESIGN_TOKENS`, so a widget-only colour (a pressed fill, a hover tint) is *derived* from the
//!   existing fields — see [`tertiary_fill`] and [`disabled_fill`].
//! * **No per-frame text allocation.** [`text_in`] caches the laid-out [`Galley`] per widget id, so a
//!   steady-state frame paints text without building a `String` (egui's `Painter::text` allocates one
//!   per run).

use std::sync::Arc;

use egui::epaint::Shadow;
use egui::{
    Align2, Color32, CornerRadius, EventFilter, FontId, Frame, Galley, Id, LayerId, Order, Pos2, Rect,
    Response, Stroke, StrokeKind, Ui, Vec2,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::{Easing, Rgba, ShadowTokens};
use crate::typography::TextStyle;

// ---------------------------------------------------------------------------
// Derived fills
// ---------------------------------------------------------------------------

/// WinUI `ControlFillColorTertiary`: the pressed fill of a standard control.
///
/// Upstream is `#4DFFFFFF` in light and `#08FFFFFF` in dark; both are white with a fixed alpha, so the
/// value follows the palette's own white rather than adding a token field.
#[must_use]
pub fn tertiary_fill(tokens: &ThemeTokens) -> Rgba {
    let base = tokens.palette.control;
    let alpha = if tokens.theme == crate::theme::ResolvedTheme::Light {
        0x4D
    } else {
        0x08
    };
    Rgba::new(base.r, base.g, base.b, alpha)
}

/// WinUI `ControlFillColorDisabled`: the flat fill of a disabled standard control.
#[must_use]
pub fn disabled_fill(tokens: &ThemeTokens) -> Rgba {
    let base = tokens.palette.control;
    let alpha = if tokens.theme == crate::theme::ResolvedTheme::Light {
        0x4D
    } else {
        0x0B
    };
    Rgba::new(base.r, base.g, base.b, alpha)
}

// ---------------------------------------------------------------------------
// Variants and states
// ---------------------------------------------------------------------------

/// Visual variants of a Fluent control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    /// Filled, bordered control (`Button`).
    Standard,
    /// Accent-filled primary action.
    Accent,
    /// Borderless, fill only on hover (`SubtleButtonStyle`).
    Subtle,
    /// Transparent until hovered; used for app-bar and player commands.
    AppBar,
    /// Borderless link text.
    Hyperlink,
    /// Destructive action (delete, clear, remove): error text on a transparent fill.
    Danger,
    /// Filled destructive primary action: the accent button shape with the critical fill, as
    /// `DeletePlaylistDialog.xaml` re-points `AccentButtonBackground` at `SystemFillColorCritical`
    /// (DEF-035).
    DangerFilled,
}

impl Variant {
    /// Whether the variant paints an outline at rest.
    #[must_use]
    pub const fn has_border(self) -> bool {
        matches!(
            self,
            Self::Standard | Self::Accent | Self::Danger | Self::DangerFilled
        )
    }

    /// Whether the variant is transparent at rest.
    #[must_use]
    pub const fn is_flat(self) -> bool {
        matches!(self, Self::Subtle | Self::AppBar | Self::Hyperlink | Self::Danger)
    }
}

/// Interaction state of a control, derived from its [`Response`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// Pointer is elsewhere and no button is held.
    Rest,
    /// Pointer is over the control.
    Hover,
    /// Pointer button is held on the control.
    Pressed,
    /// The control does not accept input.
    Disabled,
}

impl State {
    /// Derives the state from a response and the current enabled flag.
    #[must_use]
    pub fn of(response: &Response) -> Self {
        if !response.enabled() {
            Self::Disabled
        } else if response.is_pointer_button_down_on() {
            Self::Pressed
        } else if response.hovered() {
            Self::Hover
        } else {
            Self::Rest
        }
    }

    /// `true` when the pointer is interacting with the control.
    #[must_use]
    pub const fn is_interacting(self) -> bool {
        matches!(self, Self::Hover | Self::Pressed)
    }
}

/// The three colours a control paints with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlColors {
    /// Background fill (may be fully transparent).
    pub fill: Rgba,
    /// Foreground text and icon colour.
    pub text: Rgba,
    /// Outline colour (may be fully transparent).
    pub border: Rgba,
}

impl ControlColors {
    const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);
}

/// Resolves the colours of a variant in a state.
///
/// `selected` applies to toggle buttons: a checked toggle uses the accent family in the standard
/// variant, matching `SplitButtonBackgroundChecked` / `ToggleButton` in WinUI.
#[must_use]
pub fn control_colors(tokens: &ThemeTokens, variant: Variant, state: State, selected: bool) -> ControlColors {
    let palette = tokens.palette;
    let high_contrast = tokens.is_high_contrast();

    if state == State::Disabled {
        let fill = if variant.is_flat() || !variant.has_border() {
            ControlColors::TRANSPARENT
        } else {
            disabled_fill(tokens)
        };
        return ControlColors {
            fill,
            text: palette.text_disabled,
            border: if variant.has_border() {
                palette.stroke_secondary
            } else {
                ControlColors::TRANSPARENT
            },
        };
    }

    // High contrast overrides every variant with the system colour scheme: transparent at rest,
    // highlight fill on interaction, so nothing depends on translucency (see `Button.xaml:44-64`).
    if high_contrast {
        return match state {
            State::Pressed | State::Hover => ControlColors {
                fill: palette.accent,
                text: palette.on_accent,
                border: palette.accent,
            },
            _ if selected && matches!(variant, Variant::Standard) => ControlColors {
                fill: palette.accent,
                text: palette.on_accent,
                border: palette.accent,
            },
            _ => ControlColors {
                fill: ControlColors::TRANSPARENT,
                text: palette.text_primary,
                border: if variant.has_border() {
                    palette.stroke
                } else {
                    ControlColors::TRANSPARENT
                },
            },
        };
    }

    // WinUI default `ToggleButton` checked state is the accent fill. `SubtleToggleButtonStyle`
    // (used by `PlayerToggleButtonStyle` for Shuffle/Repeat/Volume) overrides its Checked states
    // with the subtle resources (`Button.xaml:204,290-350`): transparent at rest, the same subtle
    // hover/press fills as unchecked, so a subtle toggle never turns accent — its content/glyph is
    // what shows the checked state.
    if selected && matches!(variant, Variant::Standard) {
        let fill = match state {
            State::Pressed => palette.accent.shade(0.85),
            State::Hover => palette.accent_secondary,
            _ => palette.accent,
        };
        return ControlColors {
            fill,
            text: palette.on_accent,
            border: if variant.has_border() {
                palette.accent
            } else {
                ControlColors::TRANSPARENT
            },
        };
    }

    match variant {
        Variant::Standard => ControlColors {
            fill: match state {
                State::Pressed => tertiary_fill(tokens),
                State::Hover => palette.control_secondary,
                _ => palette.control,
            },
            text: if state == State::Pressed {
                palette.text_secondary
            } else {
                palette.text_primary
            },
            border: palette.stroke,
        },
        Variant::Accent => ControlColors {
            fill: match state {
                State::Pressed => palette.accent.shade(0.85),
                State::Hover => palette.accent_secondary,
                _ => palette.accent,
            },
            text: palette.on_accent,
            border: ControlColors::TRANSPARENT,
        },
        Variant::Subtle => ControlColors {
            // `SubtleButtonBackgroundPointerOver/Pressed` = `SubtleFillColorSecondary/Tertiary`.
            fill: match state {
                State::Pressed => subtle_fill_selected(tokens),
                State::Hover => subtle_fill(tokens),
                _ => ControlColors::TRANSPARENT,
            },
            text: if state == State::Pressed {
                palette.text_secondary
            } else {
                palette.text_primary
            },
            border: ControlColors::TRANSPARENT,
        },
        Variant::AppBar => ControlColors {
            fill: match state {
                State::Pressed => subtle_fill_selected(tokens),
                State::Hover => subtle_fill(tokens),
                _ => ControlColors::TRANSPARENT,
            },
            text: palette.text_primary,
            border: ControlColors::TRANSPARENT,
        },
        Variant::Hyperlink => ControlColors {
            fill: ControlColors::TRANSPARENT,
            text: if state == State::Pressed {
                palette.hyperlink.shade(0.8)
            } else {
                palette.hyperlink
            },
            border: ControlColors::TRANSPARENT,
        },
        Variant::Danger => ControlColors {
            fill: match state {
                State::Pressed => subtle_fill_selected(tokens),
                State::Hover => subtle_fill(tokens),
                _ => ControlColors::TRANSPARENT,
            },
            text: palette.error,
            border: ControlColors::TRANSPARENT,
        },
        // `DangerFillColorPrimaryBrush` / `SecondaryBrush` (0.9) / `TertiaryBrush` (0.8).
        Variant::DangerFilled => ControlColors {
            fill: match state {
                State::Pressed => palette.error.shade(0.8),
                State::Hover => palette.error.shade(0.9),
                _ => palette.error,
            },
            text: palette.on_accent,
            border: ControlColors::TRANSPARENT,
        },
    }
}

/// Reports a list row's selection through the AccessKit `selected` property.
///
/// egui maps `WidgetInfo::selected` to the `toggled` property for every role, but `ListBoxOption`
/// and `ComboBox` rows are read through `selected` (ARIA `aria-selected`); a screen reader would
/// otherwise never announce the highlighted row.
pub fn mark_selected(response: &Response, selected: bool) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_selected(selected));
}

/// The translucent fill a row uses for hover and selection on a card or flyout surface.
///
/// WinUI's `SubtleFillColorSecondary` is *black* at 4 % in the light theme and *white* at 4 % in the
/// dark theme — not `ControlFillColorSecondary`, which is white at 50 %. Painting the control fill on
/// a near-white flyout card is invisible, which is exactly the bug this helper exists to prevent.
/// In high contrast the system highlight replaces it, because nothing may rely on translucency.
#[must_use]
pub fn subtle_fill(tokens: &ThemeTokens) -> Rgba {
    subtle_fill_with(tokens, 0x0F)
}

/// [`subtle_fill`] for a selected row, one step stronger than hover.
#[must_use]
pub fn subtle_fill_selected(tokens: &ThemeTokens) -> Rgba {
    subtle_fill_with(tokens, 0x1A)
}

fn subtle_fill_with(tokens: &ThemeTokens, alpha: u8) -> Rgba {
    if tokens.is_high_contrast() {
        return tokens.palette.accent;
    }
    // `text_primary` is black in the light theme and white in the dark theme, so its channels give
    // the tint direction and only the alpha has to be chosen.
    let base = tokens.palette.text_primary;
    Rgba::new(base.r, base.g, base.b, alpha)
}

/// Applies a widget's focus ring, using [`crate::tokens::FocusTokens`].
///
/// Two strokes: the 2 px `focus_stroke` outline and the 1 px `focus_inner` line inside it, offset by
/// `FocusTokens::offset` from the control edge (WinUI `FocusVisualPrimary/SecondaryThickness`).
pub fn draw_focus_ring(painter: &egui::Painter, rect: Rect, tokens: &ThemeTokens) {
    let focus = tokens.focus;
    let palette = tokens.palette;
    let offset = f32::from(focus.offset);
    let outer = Rect::from_min_max(rect.min - Vec2::splat(offset), rect.max + Vec2::splat(offset));
    let radius = CornerRadius::same(focus.corner_radius);
    painter.rect_stroke(
        outer,
        radius,
        Stroke::new(f32::from(focus.stroke_width), palette.focus_stroke.to_color32()),
        StrokeKind::Outside,
    );
    let inner = outer.shrink(f32::from(focus.stroke_width));
    painter.rect_stroke(
        inner,
        radius,
        Stroke::new(f32::from(focus.secondary_width), palette.focus_inner.to_color32()),
        StrokeKind::Inside,
    );
}

// ---------------------------------------------------------------------------
// Metrics
// ---------------------------------------------------------------------------

/// Fluent control sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlSize {
    /// 32 pt tall (`Button` default).
    Small,
    /// 40 pt tall.
    Medium,
    /// 48 pt tall (`Button` large).
    Large,
}

impl ControlSize {
    /// Height in logical points for the given tokens.
    #[must_use]
    pub fn height(self, tokens: &ThemeTokens) -> f32 {
        match self {
            Self::Small => tokens.layout.control_height_small,
            Self::Medium => tokens.layout.control_height_medium,
            Self::Large => tokens.layout.control_height_large,
        }
    }
}

/// Padding, height, radius and gap of a control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Size tier the metrics were resolved for.
    pub size: ControlSize,
    /// Total control height.
    pub height: f32,
    /// Horizontal content padding.
    pub padding_x: f32,
    /// Vertical content padding.
    pub padding_y: f32,
    /// Corner radius.
    pub radius: u8,
    /// Inline gap between icon and label.
    pub gap: f32,
    /// Icon edge length.
    pub icon_size: f32,
}

/// Resolves metrics for a variant and size.
///
/// WinUI padding is 11/5 for a 32 pt button, 12/8 for 40 pt and 14/10 for 48 pt; the app-bar variant
/// uses the 8 pt `AppBarButton` padding instead and a wider gap.
#[must_use]
pub fn metrics(tokens: &ThemeTokens, size: ControlSize, variant: Variant) -> Metrics {
    let height = size.height(tokens);
    let (padding_x, padding_y) = match size {
        ControlSize::Small => (11.0, 5.0),
        ControlSize::Medium => (12.0, 8.0),
        ControlSize::Large => (14.0, 10.0),
    };
    let padding_x = if matches!(variant, Variant::AppBar | Variant::Hyperlink) {
        8.0
    } else {
        padding_x
    };
    Metrics {
        size,
        height,
        padding_x,
        padding_y,
        radius: tokens.radii.control,
        gap: 8.0,
        icon_size: tokens.layout.icon_size,
    }
}

/// Converts a token shadow to an egui [`Shadow`].
#[must_use]
pub fn shadow(tokens: &ThemeTokens, shadow: ShadowTokens) -> Shadow {
    Shadow {
        offset: [0, i8::try_from(shadow.offset_y).unwrap_or(i8::MAX)],
        blur: shadow.blur,
        spread: shadow.spread,
        color: tokens.palette.shadow.to_color32(),
    }
}

// ---------------------------------------------------------------------------
// Animation
// ---------------------------------------------------------------------------

impl Easing {
    /// The curve as a plain function pointer, which is what egui's animation helpers take.
    #[must_use]
    pub fn as_fn(self) -> fn(f32) -> f32 {
        match self {
            Self::Linear => |t| t.clamp(0.0, 1.0),
            Self::QuadraticEaseIn => |t| {
                let t = t.clamp(0.0, 1.0);
                t * t
            },
            Self::QuadraticEaseOut => |t| {
                let t = t.clamp(0.0, 1.0);
                1.0 - (1.0 - t) * (1.0 - t)
            },
            Self::QuadraticEaseInOut => |t| {
                let t = t.clamp(0.0, 1.0);
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - 2.0 * (1.0 - t) * (1.0 - t)
                }
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Keyboard focus
// ---------------------------------------------------------------------------

/// Allocates a control's rect. A disabled control senses no clicks at all, so a press on it cannot
/// activate it, take focus or start a drag; its `Response` still reports `enabled() == false`.
pub fn allocate_control(ui: &mut Ui, size: Vec2, sense: egui::Sense, enabled: bool) -> (Rect, Response) {
    let sense = if enabled { sense } else { egui::Sense::hover() };
    ui.allocate_exact_size(size, sense)
}

/// Gives a control keyboard focus when the pointer presses it, the WinUI focus contract.
///
/// egui only moves focus for Tab and arrow keys, and `TextEdit` is the one built-in widget that
/// focuses itself, so a Fluent control calls this right after allocating its rect. Focus lands on
/// the press rather than the release so the focus ring is visible while the button is held down,
/// and so a click followed by Enter/Space works without an extra frame.
///
/// `surrender_focus_on: Clicks` (egui's default) does not fight this: the pressed control is
/// hovered, so egui leaves its focus alone.
pub fn focus_on_click(response: &Response) {
    if response.enabled()
        && (response.clicked() || response.is_pointer_button_down_on())
        && !response.has_focus()
    {
        response.request_focus();
    }
}

/// Keeps arrow keys for the focused control instead of letting egui move focus with them.
///
/// egui treats an unclaimed arrow press as a request to move focus to the nearest widget in that
/// direction, which would walk a slider's focus away while the user nudges its value and would
/// jump out of an open combo box. Call every frame while the control has focus; egui only applies
/// the filter from the second frame of focus, which is why the first key press after a click still
/// traverses.
pub fn lock_focus_arrows(ui: &Ui, response: &Response, vertical: bool, horizontal: bool) {
    if !response.has_focus() {
        return;
    }
    lock_focus_arrows_for(ui.ctx(), response.id, vertical, horizontal);
}

/// [`lock_focus_arrows`] for a caller that only has a [`Response`] (e.g. a menu anchored to a
/// button the caller owns) and not the [`Ui`] the control was allocated in.
///
/// An open menu keeps the arrow keys even though the focused widget is its anchor button: without
/// this, egui treats an unclaimed arrow press as a request to walk focus to the nearest widget in
/// that direction, and the focus — and with it the menu's keyboard handling — leaves the flyout.
pub fn lock_focus_arrows_for(ctx: &egui::Context, id: Id, vertical: bool, horizontal: bool) {
    ctx.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                tab: false,
                horizontal_arrows: horizontal,
                vertical_arrows: vertical,
                escape: false,
            },
        );
    });
}

/// Cancels egui's queued directional focus move for the current frame.
///
/// egui evaluates the arrow keys in `begin_pass` against the filter of the widget focused last
/// frame. When a control moves focus itself (e.g. a list cursor moving to the next row), the
/// newly focused widget starts with the default filter, so egui queues a directional focus move
/// that overrides the control at the end of the frame (focus jumps to the next row or out of the
/// list). Call this only when the control actually consumed an arrow key: Tab must still move
/// focus normally.
pub fn cancel_directional_focus(ctx: &egui::Context) {
    ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
}

/// Animates `target` from 0 to 1 with a token duration and curve.
///
/// `duration_ms` is taken from [`crate::tokens::MotionTokens`]; when motion is reduced the duration is
/// already zero, and egui's animation helper jumps straight to the end state, so a reduced-motion run
/// needs no separate code path.
pub fn animate_bool(ui: &Ui, id: Id, target: bool, duration_ms: u16, easing: Easing) -> f32 {
    ui.ctx()
        .animate_bool_with_time_and_easing(id, target, f32::from(duration_ms) / 1000.0, easing.as_fn())
}

/// Animates an `f32` towards `target` with a token duration.
pub fn animate_value(ui: &Ui, id: Id, target: f32, duration_ms: u16) -> f32 {
    ui.ctx()
        .animate_value_with_time(id, target, f32::from(duration_ms) / 1000.0)
}

/// Linearly blends two colours by `t` in `0.0..=1.0`, including alpha.
///
/// Used to interpolate control fills during a brush transition, so a hover fade also fades the alpha
/// of a translucent Fluent fill instead of snapping it.
#[must_use]
pub fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> u8 {
        let value = f32::from(a) + (f32::from(b) - f32::from(a)) * t;
        value.round().clamp(0.0, 255.0) as u8
    };
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

// ---------------------------------------------------------------------------
// Cached text
// ---------------------------------------------------------------------------

/// Identifies one generation of the glyph atlas.
///
/// A [`Galley`] stores the atlas texel rectangle of every glyph it paints, so it is only valid for
/// the atlas it was laid out against. epaint re-creates that atlas in two situations, and clears its
/// own galley cache for both:
///
/// * the [`TextOptions`](egui::epaint::text::TextOptions) change — most visibly on the first frame of
///   an eframe app, where the renderer's real `max_texture_side` replaces the default; and
/// * the atlas fills past 80 %, at which point `Fonts::begin_pass` empties it.
///
/// A cached galley that outlived either would paint whatever glyph now occupies its texels, which
/// looks like missing and garbled letters. Every cache entry therefore records the epoch it was laid
/// out in and is re-laid out when the epoch moves.
#[derive(Clone, Debug, Default)]
struct AtlasEpoch {
    /// The text options the atlas was built with.
    options: Option<egui::epaint::text::TextOptions>,
    /// The atlas was seen at or above the fill ratio epaint clears it at.
    full: bool,
    /// Monotonic counter bumped whenever the atlas is rebuilt.
    epoch: u32,
}

/// Key for the shared [`AtlasEpoch`] cell.
fn atlas_epoch_key() -> Id {
    Id::unique("screenbox-widgets-atlas-epoch")
}

/// The current glyph-atlas epoch, advanced when epaint rebuilds the atlas.
fn atlas_epoch(ui: &Ui) -> u32 {
    let (options, fill) = ui
        .ctx()
        .fonts(|fonts| (*fonts.options(), fonts.font_atlas_fill_ratio()));
    ui.ctx().data_mut(|data| {
        let state = data.get_temp_mut_or_insert_with(atlas_epoch_key(), AtlasEpoch::default);
        if state.options.as_ref() != Some(&options) || state.full {
            state.epoch = state.epoch.wrapping_add(1);
            state.options = Some(options);
            state.full = false;
        }
        if 0.8 < fill {
            state.full = true;
        }
        state.epoch
    })
}

/// A laid-out text run, cached per widget id so painting allocates nothing.
#[derive(Clone)]
struct CachedGalley {
    text: String,
    size: f32,
    family: egui::FontFamily,
    color: Color32,
    epoch: u32,
    galley: Arc<Galley>,
}

impl CachedGalley {
    fn matches(&self, text: &str, style: &TextStyle, color: Color32, epoch: u32) -> bool {
        self.epoch == epoch
            && self.text == text
            && self.size == style.size_px
            && self.family == style.family()
            && self.color == color
    }
}

/// Lays out and paints a text run at `pos`, reusing the cached galley when nothing changed.
///
/// The cache key is the widget id, so a widget that changes its label (a counter, a filename) pays one
/// layout on change and none while it is static.
pub fn text_at(
    ui: &Ui,
    id: Id,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    style: &TextStyle,
    color: Rgba,
) -> Rect {
    let color32 = color.to_color32();
    let galley = cached_galley(ui, id, text, style, color32);
    let rect = anchor.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color32);
    rect
}

/// Lays out `text` and paints it on `painter` at `pos`, aligned (same galley cache as [`text_at`]).
///
/// Use this when the text belongs to a layer other than the `Ui`'s own painter, e.g. a sticky header
/// painted onto a foreground layer above scrolling content.
#[allow(clippy::too_many_arguments)]
pub fn text_on(
    painter: &egui::Painter,
    ui: &Ui,
    id: Id,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    style: &TextStyle,
    color: Rgba,
) -> Rect {
    let color32 = color.to_color32();
    let galley = cached_galley(ui, id, text, style, color32);
    let rect = anchor.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color32);
    rect
}

/// Shows a foreground popup surface anchored to a point or widget rect and returns `None` while closed.
///
/// The surface is drawn through `egui::Popup`, which keeps the popup alive in egui's popup memory
/// while it is shown and closes it on Escape or a click outside. Pass `keep_open_in_memory = true`
/// for a surface the caller opens with `egui::Popup::open_id`/`toggle_id` (menus, combo boxes) and
/// `false` for a nested surface that lives only while its parent is open (a submenu).
pub fn popup<R>(
    ctx: &egui::Context,
    id: Id,
    anchor: impl Into<egui::PopupAnchor>,
    gap: f32,
    frame: Frame,
    keep_open_in_memory: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let mut surface = egui::Popup::new(id, ctx.clone(), anchor, LayerId::new(Order::Foreground, id))
        .kind(egui::PopupKind::Popup)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .gap(gap)
        .frame(frame);
    if keep_open_in_memory {
        surface = surface.open_memory(None);
    }
    surface.show(add_contents)
}

/// Returns the cached galley for `text`, laying it out only when the text, style or colour changed.
fn cached_galley(ui: &Ui, id: Id, text: &str, style: &TextStyle, color: Color32) -> Arc<Galley> {
    let epoch = atlas_epoch(ui);
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<Arc<CachedGalley>>(id))
        && cached.matches(text, style, color, epoch)
    {
        return cached.galley.clone();
    }
    let galley = layout(ui, text, style, color);
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            id,
            Arc::new(CachedGalley {
                text: text.to_owned(),
                size: style.size_px,
                family: style.family(),
                color,
                epoch,
                galley: galley.clone(),
            }),
        );
    });
    galley
}

/// A wrapped (multi-line) text layout cached per widget id.
#[derive(Clone)]
struct CachedWrappedGalley {
    text: String,
    size: f32,
    family: egui::FontFamily,
    color: Color32,
    width: f32,
    epoch: u32,
    galley: Arc<Galley>,
}

/// A single-line clipped label layout cached per widget id.
#[derive(Clone)]
struct CachedClippedGalley {
    text: String,
    size: f32,
    family: egui::FontFamily,
    color: Color32,
    width: f32,
    epoch: u32,
    galley: Arc<Galley>,
}

/// Lays out `text` on one line, clipped with an ellipsis to `max_width`, cached per `id` so
/// steady frames allocate nothing (CommandBar labels, TitleBar title).
#[must_use]
pub fn clipped_galley(
    ui: &Ui,
    id: Id,
    text: &str,
    style: &TextStyle,
    color: Rgba,
    max_width: f32,
) -> Arc<Galley> {
    let color32 = color.to_color32();
    let epoch = atlas_epoch(ui);
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<Arc<CachedClippedGalley>>(id))
        && cached.epoch == epoch
        && cached.text == text
        && cached.size == style.size_px
        && cached.family == style.family()
        && cached.color == color32
        && (cached.width - max_width).abs() < 0.5
    {
        return cached.galley.clone();
    }
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), style.text_format(color32));
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('\u{2026}');
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            id,
            Arc::new(CachedClippedGalley {
                text: text.to_owned(),
                size: style.size_px,
                family: style.family(),
                color: color32,
                width: max_width,
                epoch,
                galley: galley.clone(),
            }),
        );
    });
    galley
}

/// Lays out `text` wrapped to `max_width`, cached per `id` so steady frames allocate nothing.
#[must_use]
pub fn wrapped_galley(
    ui: &Ui,
    id: Id,
    text: &str,
    style: &TextStyle,
    color: Rgba,
    max_width: f32,
) -> Arc<Galley> {
    let color32 = color.to_color32();
    let epoch = atlas_epoch(ui);
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<Arc<CachedWrappedGalley>>(id))
        && cached.epoch == epoch
        && cached.text == text
        && cached.size == style.size_px
        && cached.family == style.family()
        && cached.color == color32
        && (cached.width - max_width).abs() < 0.5
    {
        return cached.galley.clone();
    }
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), style.text_format(color32));
    job.wrap.max_width = max_width;
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            id,
            Arc::new(CachedWrappedGalley {
                text: text.to_owned(),
                size: style.size_px,
                family: style.family(),
                color: color32,
                width: max_width,
                epoch,
                galley: galley.clone(),
            }),
        );
    });
    galley
}

/// Height of `text` wrapped to `max_width` (cached; see [`wrapped_galley`]).
#[must_use]
pub fn wrapped_height(ui: &Ui, id: Id, text: &str, style: &TextStyle, color: Rgba, max_width: f32) -> f32 {
    wrapped_galley(ui, id, text, style, color, max_width).size().y
}

/// Paints `text` wrapped inside `rect`'s width, aligned; returns the painted rect.
#[must_use]
pub fn wrapped_text_in(
    ui: &Ui,
    id: Id,
    rect: Rect,
    align: Align2,
    text: &str,
    style: &TextStyle,
    color: Rgba,
) -> Rect {
    let galley = wrapped_galley(ui, id, text, style, color, rect.width());
    let size = galley.size();
    let rect = align.anchor_size(rect.min, size);
    ui.painter().galley(rect.min, galley, color.to_color32());
    rect
}

/// Lays out `text` with the ramp's line height.
fn layout(ui: &Ui, text: &str, style: &TextStyle, color: Color32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), style.text_format(color));
    job.wrap.max_width = f32::INFINITY;
    ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
}

/// A cheap, allocation-free content hash for `cached_label` keys when the displayed text is built
/// from strings (equal-length changes such as "Date" -> "Size" must still invalidate the cache).
#[must_use]
pub fn text_hash(parts: &[&str]) -> i64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish() as i64
}

/// A formatted label cached in egui's temp store, keyed by `id` and a cheap number `key`.
///
/// A number that changes every frame (a slider's `60 %`, a badge count) would otherwise call
/// `format!` on every paint, which allocates a `String` per frame — exactly what the P6-B2
/// allocation gate forbids in a paint path. `key` is a value the caller already has (the rounded
/// value, the count); it is compared first and `make` only runs when the displayed number changes.
#[must_use]
pub fn cached_label(ui: &Ui, id: Id, key: i64, make: impl FnOnce() -> String) -> Arc<str> {
    if let Some((cached_key, text)) = ui.ctx().data(|data| data.get_temp::<(i64, Arc<str>)>(id))
        && cached_key == key
    {
        return text;
    }
    let text: Arc<str> = Arc::from(make());
    ui.ctx()
        .data_mut(|data| data.insert_temp(id, (key, text.clone())));
    text
}

/// Size of a text run without painting it.
///
/// Laid out once per (text, style) and cached in egui's temp store: measuring a run allocates a
/// layout job and its galley, so doing it unconditionally put a heap allocation in every row of a
/// virtualized list (and in every button's width pass). Sizes do not depend on the colour, so the
/// key leaves it out.
#[must_use]
pub fn text_size(ui: &Ui, text: &str, style: &TextStyle, color: Rgba) -> Vec2 {
    let key = Id::unique((
        "screenbox-text-size",
        text,
        style.role,
        style.size_px.to_bits(),
        style.line_height_px.to_bits(),
        style.weight,
    ));
    if let Some(size) = ui.ctx().data(|data| data.get_temp::<Vec2>(key)) {
        return size;
    }
    let size = layout(ui, text, style, color.to_color32()).size();
    ui.ctx().data_mut(|data| data.insert_temp(key, size));
    size
}

/// Paints a text run inside `rect`, aligned, and returns the painted rect.
pub fn text_in(
    ui: &Ui,
    id: Id,
    rect: Rect,
    align: Align2,
    text: &str,
    style: &TextStyle,
    color: Rgba,
) -> Rect {
    let color32 = color.to_color32();
    let galley = cached_galley(ui, id, text, style, color32);
    let size = galley.size();
    let pos = align.align_size_within_rect(size, rect);
    ui.painter().galley(pos.min, galley, color32);
    pos
}

/// Paints an icon glyph centred in `rect`.
///
/// The icon font family is chosen by [`Icon::family`], so the three bundled icon faces never mix.
pub fn icon_in(ui: &Ui, id: Id, rect: Rect, icon: Icon, color: Rgba) -> Rect {
    let font = FontId::new(
        rect.height().min(rect.width()) * icon.optical_scale(),
        icon.family(),
    );
    let color32 = color.to_color32();
    let galley = cached_icon(ui, id, icon, font.clone(), color32);
    let pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect);
    ui.painter().galley(pos.min, galley, color32);
    pos
}

#[derive(Clone)]
struct CachedIcon {
    icon: Icon,
    size: f32,
    color: Color32,
    epoch: u32,
    galley: Arc<Galley>,
}

fn cached_icon(ui: &Ui, id: Id, icon: Icon, font: FontId, color: Color32) -> Arc<Galley> {
    let epoch = atlas_epoch(ui);
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<Arc<CachedIcon>>(id))
        && cached.icon == icon
        && cached.size == font.size
        && cached.color == color
        && cached.epoch == epoch
    {
        return cached.galley.clone();
    }
    let mut buffer = [0u8; 4];
    let text = icon.glyph().encode_utf8(&mut buffer);
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = f32::INFINITY;
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            id,
            Arc::new(CachedIcon {
                icon,
                size: font.size,
                color,
                epoch,
                galley: galley.clone(),
            }),
        );
    });
    galley
}

/// Rounds a corner radius token to the egui type.
#[must_use]
pub fn radius(value: u8) -> CornerRadius {
    CornerRadius::same(value)
}
