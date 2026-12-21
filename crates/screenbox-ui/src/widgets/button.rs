//! Fluent buttons: standard, accent, subtle, app-bar, hyperlink, toggle, split and repeat.
//!
//! Upstream: `Screenbox/Styles/Button.xaml` (`SubtleButtonStyle`, `HyperlinkButton`),
//! `Screenbox/Styles/CommandBar.xaml` (`DefaultButtonAppBarButtonStyle`,
//! `AccentButtonAppBarButtonStyle`, `EllipsisDefaultButtonStyle`), `Screenbox.UI/Controls/SplitButtonEx`.

use egui::{
    Align2, CornerRadius, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::{TextRole, TextStyle};

use super::animation::{self, Transition};
use super::style::{
    ControlColors, ControlSize, Metrics, State, Variant, allocate_control, animate_bool, control_colors,
    draw_focus_ring, focus_on_click, icon_in, metrics, mix, text_in, text_size,
};

/// What a button shows: an optional leading icon and a text label.
#[derive(Clone, Copy, Debug)]
pub struct ButtonContent<'a> {
    text: &'a str,
    icon: Option<Icon>,
}

impl<'a> ButtonContent<'a> {
    /// Text-only content.
    #[must_use]
    pub const fn text(text: &'a str) -> Self {
        Self { text, icon: None }
    }

    /// Icon + text content.
    #[must_use]
    pub const fn icon_text(icon: Icon, text: &'a str) -> Self {
        Self {
            text,
            icon: Some(icon),
        }
    }

    /// Icon-only content (the caller supplies the accessible name).
    #[must_use]
    pub const fn icon(icon: Icon) -> Self {
        Self {
            text: "",
            icon: Some(icon),
        }
    }
}

/// The text style of a button of the given size and variant.
///
/// Fluent buttons use Body (14/20); app-bar labels use Caption (12/16) like `AppBarButton`.
#[must_use]
pub fn button_text_style(size: ControlSize, variant: Variant) -> TextStyle {
    if matches!(variant, Variant::AppBar) {
        return TextRole::Caption.style();
    }
    match size {
        ControlSize::Small | ControlSize::Medium => TextRole::Body.style(),
        ControlSize::Large => TextRole::Subtitle.style(),
    }
}

/// A Fluent button.
///
/// ```ignore
/// if Button::new("Save").accent().show(ui, &tokens).clicked() {
///     save();
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Button<'a> {
    content: ButtonContent<'a>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
    tooltip: Option<&'a str>,
    min_width: Option<f32>,
}

impl<'a> Button<'a> {
    /// Standard button with a text label.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self {
            content: ButtonContent::text(text),
            variant: Variant::Standard,
            size: ControlSize::Small,
            enabled: true,
            tooltip: None,
            min_width: None,
        }
    }

    /// Button with a leading icon.
    #[must_use]
    pub const fn with_icon(mut self, icon: Icon) -> Self {
        self.content.icon = Some(icon);
        self
    }

    /// Replaces the content, e.g. [`ButtonContent::icon`] for an icon-only button.
    #[must_use]
    pub const fn content(mut self, content: ButtonContent<'a>) -> Self {
        self.content = content;
        self
    }

    /// Sets the visual variant.
    #[must_use]
    pub const fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Accent-filled primary action.
    #[must_use]
    pub const fn accent(mut self) -> Self {
        self.variant = Variant::Accent;
        self
    }

    /// Borderless, fill only on hover.
    #[must_use]
    pub const fn subtle(mut self) -> Self {
        self.variant = Variant::Subtle;
        self
    }

    /// Flat app-bar command.
    #[must_use]
    pub const fn app_bar(mut self) -> Self {
        self.variant = Variant::AppBar;
        self
    }

    /// Destructive action in the error colour.
    #[must_use]
    pub const fn danger(mut self) -> Self {
        self.variant = Variant::Danger;
        self
    }

    /// Sets the control height tier.
    #[must_use]
    pub const fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Adds a hover tooltip.
    #[must_use]
    pub const fn tooltip(mut self, text: &'a str) -> Self {
        self.tooltip = Some(text);
        self
    }

    /// Forces a minimum width.
    #[must_use]
    pub const fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// The intrinsic width of this button without showing it.
    #[must_use]
    pub fn width(&self, ui: &Ui, tokens: &ThemeTokens) -> f32 {
        if let Some(width) = self.min_width {
            return width;
        }
        let metrics = metrics(tokens, self.size, self.variant);
        let style = button_text_style(self.size, self.variant);
        let text = if self.content.text.is_empty() {
            0.0
        } else {
            text_size(ui, self.content.text, &style, tokens.palette.text_primary).x
        };
        let icon = match (self.content.icon.is_some(), self.content.text.is_empty()) {
            (true, true) => metrics.icon_size,
            (true, false) => metrics.icon_size + metrics.gap,
            (false, _) => 0.0,
        };
        (text + icon + metrics.padding_x * 2.0).max(metrics.height)
    }

    /// Shows the button and returns its response.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let metrics = metrics(tokens, self.size, self.variant);
        let width = self.width(ui, tokens);
        let (rect, response) =
            allocate_control(ui, Vec2::new(width, metrics.height), Sense::click(), self.enabled);
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let t = animation::progress(
            ui,
            response.id.with("fill"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let colors = blended_colors(tokens, self.variant, state, false, t);
        let label = if self.content.text.is_empty() {
            self.tooltip.unwrap_or_default()
        } else {
            self.content.text
        };
        let enabled = self.enabled;
        let role = if self.variant == Variant::Accent {
            Role::DefaultButton
        } else {
            Role::Button
        };
        response.widget_info(|| WidgetInfo::labeled(role, enabled, label));
        paint_button(
            ui,
            response.id,
            rect,
            &metrics,
            self.variant,
            state,
            colors,
            &self.content,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        match self.tooltip {
            Some(text) => response.on_hover_text(text),
            None => response,
        }
    }
}

/// Interpolates between the rest colours and the interacting colours by `t`.
fn blended_colors(
    tokens: &ThemeTokens,
    variant: Variant,
    state: State,
    selected: bool,
    t: f32,
) -> ControlColors {
    let rest = control_colors(tokens, variant, State::Rest, selected);
    let active = control_colors(tokens, variant, state, selected);
    let target = if state.is_interacting() { active } else { rest };
    ControlColors {
        fill: mix(rest.fill, target.fill, t),
        text: mix(rest.text, target.text, t),
        border: mix(rest.border, target.border, t),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_button(
    ui: &Ui,
    id: Id,
    rect: Rect,
    metrics: &Metrics,
    variant: Variant,
    state: State,
    colors: ControlColors,
    content: &ButtonContent<'_>,
) {
    let corner = CornerRadius::same(metrics.radius);
    let painter = ui.painter();
    if colors.fill.a != 0 {
        painter.rect_filled(rect, corner, colors.fill.to_color32());
    }
    if variant.has_border() || (colors.border.a != 0 && state.is_interacting()) {
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, colors.border.to_color32()),
            StrokeKind::Inside,
        );
    }
    let inner = rect.shrink2(Vec2::new(metrics.padding_x, metrics.padding_y));
    paint_content(
        ui,
        id,
        inner,
        content,
        metrics,
        button_text_style(metrics.size, variant),
        colors.text,
        variant,
        state != State::Disabled,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_content(
    ui: &Ui,
    id: Id,
    inner: Rect,
    content: &ButtonContent<'_>,
    metrics: &Metrics,
    style: TextStyle,
    color: Rgba,
    variant: Variant,
    enabled: bool,
) {
    if content.icon.is_none() && content.text.is_empty() {
        return;
    }
    let text_width = if content.text.is_empty() {
        0.0
    } else {
        text_size(ui, content.text, &style, color).x
    };
    let icon_size = if content.icon.is_some() {
        metrics.icon_size
    } else {
        0.0
    };
    let gap = if content.icon.is_some() && !content.text.is_empty() {
        metrics.gap
    } else {
        0.0
    };
    let total = text_width + icon_size + gap;
    let mut x = inner.center().x - total / 2.0;
    if let Some(icon) = content.icon {
        let rect = Rect::from_center_size(
            Pos2::new(x + icon_size / 2.0, inner.center().y),
            Vec2::splat(icon_size),
        );
        icon_in(ui, id.with("icon"), rect, icon, color);
        x += icon_size + gap;
    }
    if !content.text.is_empty() {
        let text_rect = Rect::from_min_max(
            Pos2::new(x, inner.top()),
            Pos2::new(inner.right(), inner.bottom()),
        );
        let painted = text_in(
            ui,
            id.with("text"),
            text_rect,
            Align2::LEFT_CENTER,
            content.text,
            &style,
            color,
        );
        if variant == Variant::Hyperlink && enabled && state_underline(variant) {
            let y = (painted.bottom() - 1.0).min(inner.bottom());
            ui.painter().line_segment(
                [Pos2::new(painted.left(), y), Pos2::new(painted.right(), y)],
                Stroke::new(1.0, color.to_color32()),
            );
        }
    }
}

const fn state_underline(variant: Variant) -> bool {
    matches!(variant, Variant::Hyperlink)
}

/// An icon-only command button (app-bar style).
#[derive(Clone, Copy, Debug)]
pub struct IconButton {
    icon: Icon,
    label: &'static str,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
}

impl IconButton {
    /// Creates an icon button; `label` becomes the accessible name and the tooltip.
    #[must_use]
    pub const fn new(icon: Icon, label: &'static str) -> Self {
        Self {
            icon,
            label,
            variant: Variant::AppBar,
            size: ControlSize::Small,
            enabled: true,
        }
    }

    /// Sets the visual variant.
    #[must_use]
    pub const fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Sets the control size.
    #[must_use]
    pub const fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the button.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        Button::new("")
            .content(ButtonContent::icon(self.icon))
            .variant(self.variant)
            .size(self.size)
            .enabled(self.enabled)
            .tooltip(self.label)
            .min_width(self.size.height(tokens))
            .show(ui, tokens)
    }
}

/// A toggle button that stays filled while checked.
#[derive(Clone, Debug)]
pub struct ToggleButton<'a> {
    content: ButtonContent<'a>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
}

impl<'a> ToggleButton<'a> {
    /// Creates a toggle button.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self {
            content: ButtonContent::text(text),
            variant: Variant::Standard,
            size: ControlSize::Small,
            enabled: true,
        }
    }

    /// Adds a leading icon.
    #[must_use]
    pub const fn with_icon(mut self, icon: Icon) -> Self {
        self.content.icon = Some(icon);
        self
    }

    /// Borderless variant (`SubtleToggleButtonStyle`).
    #[must_use]
    pub const fn subtle(mut self) -> Self {
        self.variant = Variant::Subtle;
        self
    }

    /// Flat app-bar variant.
    #[must_use]
    pub const fn app_bar(mut self) -> Self {
        self.variant = Variant::AppBar;
        self
    }

    /// Sets the control size.
    #[must_use]
    pub const fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the toggle in its `selected` state; `clicked()` reports the toggle request.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, selected: bool) -> Response {
        let metrics = metrics(tokens, self.size, self.variant);
        let style = button_text_style(self.size, self.variant);
        let text = if self.content.text.is_empty() {
            0.0
        } else {
            text_size(ui, self.content.text, &style, tokens.palette.text_primary).x
        };
        let icon = match (self.content.icon.is_some(), self.content.text.is_empty()) {
            (true, true) => metrics.icon_size,
            (true, false) => metrics.icon_size + metrics.gap,
            (false, _) => 0.0,
        };
        let width = (text + icon + metrics.padding_x * 2.0).max(metrics.height);
        let (rect, response) =
            allocate_control(ui, Vec2::new(width, metrics.height), Sense::click(), self.enabled);
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let t = animation::progress(
            ui,
            response.id.with("fill"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let selected_t = animate_bool(
            ui,
            response.id.with("checked"),
            selected,
            tokens.motion.brush_ms,
            tokens.motion.easing_move,
        );
        let variant = self.variant;
        let colors = blend_checked(tokens, variant, state, selected_t, t);
        let label = self.content.text;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
        paint_button(
            ui,
            response.id,
            rect,
            &metrics,
            variant,
            state,
            colors,
            &self.content,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        response
    }
}

/// Blends an unchecked fill with the checked accent fill and the interaction fade.
fn blend_checked(
    tokens: &ThemeTokens,
    variant: Variant,
    state: State,
    checked_t: f32,
    hover_t: f32,
) -> ControlColors {
    let unchecked = blended_colors(tokens, variant, state, false, hover_t);
    let checked_variant = if variant.has_border() {
        variant
    } else {
        Variant::Standard
    };
    let checked = control_colors(tokens, checked_variant, state, true);
    let target = ControlColors {
        fill: mix(unchecked.fill, checked.fill, checked_t),
        text: mix(unchecked.text, checked.text, checked_t),
        border: mix(unchecked.border, checked.border, checked_t),
    };
    if checked_t > 0.0 && matches!(variant, Variant::Standard) {
        return target;
    }
    target
}

/// Which segment of a split button was used.
#[derive(Clone, Debug)]
pub struct SplitOutcome {
    /// Full button area, including the drop-down segment.
    pub response: Response,
    /// `true` when the main segment was activated (click, Enter or Space).
    pub clicked: bool,
    /// `true` when the chevron segment was clicked.
    pub opened_menu: bool,
}

/// A split button: the main part activates, the chevron opens a menu.
#[derive(Clone, Debug)]
pub struct SplitButton<'a> {
    content: ButtonContent<'a>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
}

impl<'a> SplitButton<'a> {
    /// Creates a split button.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self {
            content: ButtonContent::text(text),
            variant: Variant::Standard,
            size: ControlSize::Small,
            enabled: true,
        }
    }

    /// Adds a leading icon.
    #[must_use]
    pub const fn with_icon(mut self, icon: Icon) -> Self {
        self.content.icon = Some(icon);
        self
    }

    /// Accent variant.
    #[must_use]
    pub const fn accent(mut self) -> Self {
        self.variant = Variant::Accent;
        self
    }

    /// Sets the control size.
    #[must_use]
    pub const fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the split button and reports which segment was used.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> SplitOutcome {
        let metrics = metrics(tokens, self.size, self.variant);
        let style = button_text_style(self.size, self.variant);
        let text_w = if self.content.text.is_empty() {
            0.0
        } else {
            text_size(ui, self.content.text, &style, tokens.palette.text_primary).x
        };
        let icon_w = match (self.content.icon.is_some(), self.content.text.is_empty()) {
            (true, true) => metrics.icon_size,
            (true, false) => metrics.icon_size + metrics.gap,
            (false, _) => 0.0,
        };
        let drop_w = metrics.height;
        let width = (text_w + icon_w + metrics.padding_x * 2.0).max(metrics.height) + drop_w;
        let (rect, response) =
            allocate_control(ui, Vec2::new(width, metrics.height), Sense::click(), self.enabled);
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let t = animation::progress(
            ui,
            response.id.with("fill"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let colors = blended_colors(tokens, self.variant, state, false, t);
        let label = self.content.text;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::DefaultButton, enabled, label));
        let main = Rect::from_min_max(rect.min, Pos2::new(rect.right() - drop_w, rect.bottom()));
        let drop = Rect::from_min_max(Pos2::new(rect.right() - drop_w, rect.top()), rect.max);
        let pointer_on_drop = response.interact_pointer_pos().is_some_and(|p| drop.contains(p));
        let corner = CornerRadius::same(metrics.radius);
        let painter = ui.painter();
        if colors.fill.a != 0 {
            painter.rect_filled(rect, corner, colors.fill.to_color32());
        }
        if self.variant.has_border() {
            painter.rect_stroke(
                rect,
                corner,
                Stroke::new(1.0, colors.border.to_color32()),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(drop.left(), rect.top() + 6.0),
                    Pos2::new(drop.left(), rect.bottom() - 6.0),
                ],
                Stroke::new(1.0, colors.border.to_color32()),
            );
        }
        let content_rect = main.shrink2(Vec2::new(metrics.padding_x, metrics.padding_y));
        paint_content(
            ui,
            response.id,
            content_rect,
            &self.content,
            &metrics,
            style,
            colors.text,
            self.variant,
            self.enabled,
        );
        let chevron_rect = Rect::from_center_size(drop.center(), Vec2::splat(metrics.icon_size));
        icon_in(
            ui,
            response.id.with("chevron"),
            chevron_rect,
            Icon::ChevronDown,
            colors.text,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        let activated = response.clicked() && self.enabled;
        SplitOutcome {
            response,
            clicked: activated && !pointer_on_drop,
            opened_menu: activated && pointer_on_drop,
        }
    }
}

/// A button that repeats while held.
#[derive(Clone, Debug)]
pub struct RepeatButton<'a> {
    content: ButtonContent<'a>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
    repeat_ms: u16,
}

/// Result of showing a repeat button.
#[derive(Clone, Debug)]
pub struct RepeatOutcome {
    /// Button response.
    pub response: Response,
    /// `true` on the initial press and once per repeat step while held.
    pub activated: bool,
}

#[derive(Clone, Copy)]
struct RepeatState {
    next_at: f64,
}

impl<'a> RepeatButton<'a> {
    /// Creates a repeat button.
    #[must_use]
    pub const fn new(content: ButtonContent<'a>) -> Self {
        Self {
            content,
            variant: Variant::AppBar,
            size: ControlSize::Small,
            enabled: true,
            repeat_ms: 167,
        }
    }

    /// Sets the visual variant.
    #[must_use]
    pub const fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Sets the control size.
    #[must_use]
    pub const fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sets the repeat interval in milliseconds (defaults to the fast motion token).
    #[must_use]
    pub const fn repeat_ms(mut self, repeat_ms: u16) -> Self {
        self.repeat_ms = repeat_ms;
        self
    }

    /// Shows the button; `activated` is true on press and once per repeat step.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> RepeatOutcome {
        let metrics = metrics(tokens, self.size, self.variant);
        let style = button_text_style(self.size, self.variant);
        let text_w = if self.content.text.is_empty() {
            0.0
        } else {
            text_size(ui, self.content.text, &style, tokens.palette.text_primary).x
        };
        let icon_w = match (self.content.icon.is_some(), self.content.text.is_empty()) {
            (true, true) => metrics.icon_size,
            (true, false) => metrics.icon_size + metrics.gap,
            (false, _) => 0.0,
        };
        let width = (text_w + icon_w + metrics.padding_x * 2.0).max(metrics.height);
        let (rect, mut response) =
            allocate_control(ui, Vec2::new(width, metrics.height), Sense::click(), self.enabled);
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let t = animation::progress(
            ui,
            response.id.with("fill"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let colors = blended_colors(tokens, self.variant, state, false, t);
        let label = self.content.text;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        paint_button(
            ui,
            response.id,
            rect,
            &metrics,
            self.variant,
            state,
            colors,
            &self.content,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        let now = ui.input(|i| i.time);
        let interval = f64::from(self.repeat_ms.max(1)) / 1000.0;
        let step = ui.ctx().data_mut(|d| {
            let state = d.get_temp_mut_or_insert_with(response.id.with("repeat"), || RepeatState {
                next_at: f64::INFINITY,
            });
            if response.is_pointer_button_down_on() {
                // The first press fires at once and starts the repeat clock; later frames fire once
                // the clock is due, otherwise ask for a repaint at that moment.
                if response.clicked() || !state.next_at.is_finite() || now >= state.next_at {
                    state.next_at = now + interval;
                    true
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(
                        (state.next_at - now).max(0.0),
                    ));
                    false
                }
            } else {
                state.next_at = f64::INFINITY;
                false
            }
        });
        let activated = self.enabled && (response.clicked() || step);
        if activated {
            response.mark_changed();
        }
        RepeatOutcome { response, activated }
    }
}

/// A hyperlink-styled button (`HyperlinkButton`).
#[derive(Clone, Debug)]
pub struct HyperlinkButton<'a>(Button<'a>);

impl<'a> HyperlinkButton<'a> {
    /// Creates a hyperlink button.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self(Button::new(text).variant(Variant::Hyperlink))
    }

    /// Shows the link.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        self.0.show(ui, tokens)
    }
}

/// Re-exported so other modules can compute the same widths without showing a button.
#[must_use]
pub fn content_width(
    ui: &Ui,
    content: &ButtonContent<'_>,
    metrics: &Metrics,
    style: &TextStyle,
    color: Rgba,
) -> f32 {
    let text = if content.text.is_empty() {
        0.0
    } else {
        text_size(ui, content.text, style, color).x
    };
    let icon = match (content.icon.is_some(), content.text.is_empty()) {
        (true, true) => metrics.icon_size,
        (true, false) => metrics.icon_size + metrics.gap,
        (false, _) => 0.0,
    };
    (text + icon + metrics.padding_x * 2.0).max(metrics.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{SystemAppearance, Theme, ThemeTokens};

    #[test]
    fn button_text_style_follows_size_and_variant() {
        assert_eq!(
            button_text_style(ControlSize::Small, Variant::Standard),
            TextRole::Body.style()
        );
        assert_eq!(
            button_text_style(ControlSize::Large, Variant::Standard),
            TextRole::Subtitle.style()
        );
        assert_eq!(
            button_text_style(ControlSize::Small, Variant::AppBar),
            TextRole::Caption.style()
        );
    }

    #[test]
    fn blended_colors_move_from_rest_to_hover() {
        let tokens = ThemeTokens::resolve(Theme::Light, SystemAppearance::default());
        let rest = blended_colors(&tokens, Variant::Subtle, State::Rest, false, 0.0);
        let hover = blended_colors(&tokens, Variant::Subtle, State::Hover, false, 1.0);
        assert_eq!(rest.fill.a, 0);
        assert_ne!(hover.fill.a, 0);
        let half = blended_colors(&tokens, Variant::Subtle, State::Hover, false, 0.5);
        assert!(half.fill.a > 0 && half.fill.a < hover.fill.a);
    }
}
