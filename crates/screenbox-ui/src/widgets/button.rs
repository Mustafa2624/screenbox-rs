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
use super::menu;
use super::style::{
    ControlColors, ControlSize, Metrics, State, Variant, allocate_control, animate_bool, control_colors,
    draw_focus_ring, focus_on_click, icon_in, lock_focus_arrows, metrics, mix, text_in, text_size,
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
        // The Fluent tooltip bubble, not egui's default one, and none on a disabled button
        // (DEF-031).
        if let Some(text) = self.tooltip {
            menu::tooltip_if(self.enabled, &response, tokens, text);
        }
        response
    }
}

/// Interpolates between the rest colours and the interacting colours by `t`.
///
/// A disabled control is never blended: it has no interaction to animate from, and blending it
/// against the rest colours would paint it exactly like an enabled control at rest.
fn blended_colors(
    tokens: &ThemeTokens,
    variant: Variant,
    state: State,
    selected: bool,
    t: f32,
) -> ControlColors {
    if state == State::Disabled {
        return control_colors(tokens, variant, State::Disabled, selected);
    }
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
    /// Accessible name when the visible content has no text (an icon-only toggle).
    label: Option<&'a str>,
    tooltip: Option<&'a str>,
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
            label: None,
            tooltip: None,
        }
    }

    /// Accessible name (and tooltip) for an icon-only toggle whose visible content is empty.
    #[must_use]
    pub const fn label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    /// Adds a hover tooltip.
    #[must_use]
    pub const fn tooltip(mut self, text: &'a str) -> Self {
        self.tooltip = Some(text);
        self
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
        let state = if selected {
            super::selection::CheckState::Checked
        } else {
            super::selection::CheckState::Unchecked
        };
        self.show_state(ui, tokens, state, false).0
    }

    /// Shows a three-state toggle (WinUI `ToggleButton.IsThreeState`): unchecked -> indeterminate
    /// -> checked; the indeterminate state is painted checked and reported as AccessKit
    /// `Toggled::Mixed`.
    pub fn show_three_state(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        state: &mut super::selection::CheckState,
    ) -> Response {
        let (response, next) = self.show_state(ui, tokens, *state, true);
        if next != *state {
            *state = next;
        }
        response
    }

    fn show_state(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        check_state: super::selection::CheckState,
        three_state: bool,
    ) -> (Response, super::selection::CheckState) {
        use super::selection::CheckState;
        let selected = check_state != CheckState::Unchecked;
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
        let label = self.label.unwrap_or(self.content.text);
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
        if check_state == CheckState::Indeterminate {
            // egui's WidgetInfo only carries a bool; the indeterminate state is AccessKit `mixed`.
            response.ctx.accesskit_node_builder(response.id, |node| {
                node.set_toggled(egui::accesskit::Toggled::Mixed);
            });
        }
        if let Some(text) = self.tooltip {
            super::menu::tooltip_if(self.enabled, &response, tokens, text);
        }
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
        let clicked = self.enabled && response.clicked();
        let next = if clicked {
            check_state.toggled(three_state)
        } else {
            check_state
        };
        (response, next)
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
    // Subtle is `SubtleToggleButtonStyle`: its checked states use the same subtle resources as
    // unchecked, so there is no accent fill to blend towards.
    let checked_variant = match variant {
        Variant::Subtle => Variant::Subtle,
        _ if variant.has_border() => variant,
        _ => Variant::Standard,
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
    /// The whole split-button rect (primary + chevron), for anchoring the menu.
    pub rect: Rect,
    /// The primary action segment's response.
    pub response: Response,
    /// The chevron (menu) segment's response.
    pub secondary: Response,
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
    secondary_label: &'a str,
    description: Option<&'a str>,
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
            secondary_label: "More options",
            description: None,
        }
    }

    /// Accessible name of the chevron (menu) segment (`SecondaryButtonAutomationName`).
    #[must_use]
    pub const fn secondary_label(mut self, label: &'a str) -> Self {
        self.secondary_label = label;
        self
    }

    /// Help text announced with the primary action (AccessKit description).
    #[must_use]
    pub const fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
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
    ///
    /// Two independent segments / AccessKit nodes (P6-B2 contract): the primary action segment
    /// (minimum 190 pt, left corner radii) and the 32 pt chevron segment (right corner radii, menu
    /// button with `has_popup` + `expanded`). Enter/Space activate the focused segment; Left/Right
    /// move focus between the segments; disabling the button makes both segments inert.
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
        // WinUI `SplitButtonPrimaryButtonSize` = 190 pt; secondary segment 32 pt wide.
        let primary_w = (text_w + icon_w + metrics.padding_x * 2.0).max(190.0);
        let drop_w = 32.0f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(primary_w + drop_w, metrics.height), Sense::hover());
        let main = Rect::from_min_max(rect.min, Pos2::new(rect.right() - drop_w, rect.bottom()));
        let drop = Rect::from_min_max(Pos2::new(rect.right() - drop_w, rect.top()), rect.max);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        // The primary response keeps the control's own id so existing callers (`response.id`) still
        // anchor the attached menu; the chevron has its own id and its own AccessKit node.
        let primary_id = ui.next_auto_id();
        // Consume the auto id so the next widget allocated in this ui does not get the same id
        // (the RepeatButton after a SplitButton in the gallery was colliding, user report #2).
        ui.skip_ahead_auto_ids(1);
        let primary = ui.interact(main, primary_id, sense);
        let secondary_id = primary.id.with("secondary");
        let secondary = ui.interact(drop, secondary_id, sense);
        if self.enabled {
            focus_on_click(&primary);
            focus_on_click(&secondary);
            // Left/Right move between the two segments (the gamepad-equivalent split button keys).
            lock_focus_arrows(ui, &primary, false, true);
            lock_focus_arrows(ui, &secondary, false, true);
            let (left, right) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::ArrowLeft),
                    input.key_pressed(egui::Key::ArrowRight),
                )
            });
            if primary.has_focus() && right {
                secondary.request_focus();
            }
            if secondary.has_focus() && left {
                primary.request_focus();
            }
        }
        let enabled = self.enabled;
        let label = self.content.text;
        let secondary_label = self.secondary_label;
        let menu_id = primary.id.with("menu");
        let expanded = egui::Popup::is_id_open(ui.ctx(), menu_id);
        primary.widget_info(|| WidgetInfo::labeled(Role::DefaultButton, enabled, label));
        if let Some(description) = self.description {
            let description = description.to_owned();
            primary.ctx.accesskit_node_builder(primary.id, |node| {
                node.set_description(description);
            });
        }
        secondary.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, enabled, secondary_label);
            info.hint_text = Some("Opens a menu".to_owned());
            info
        });
        secondary.ctx.accesskit_node_builder(secondary.id, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(expanded);
        });
        let primary_state = if self.enabled {
            State::of(&primary)
        } else {
            State::Disabled
        };
        let secondary_state = if self.enabled {
            State::of(&secondary)
        } else {
            State::Disabled
        };
        let primary_t = animation::progress(
            ui,
            primary.id.with("fill"),
            primary_state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let secondary_t = animation::progress(
            ui,
            secondary.id.with("fill"),
            secondary_state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let primary_colors = blended_colors(tokens, self.variant, primary_state, false, primary_t);
        let secondary_colors = blended_colors(tokens, self.variant, secondary_state, false, secondary_t);
        let painter = ui.painter();
        let radius = metrics.radius;
        let left_corner = CornerRadius {
            nw: radius,
            sw: radius,
            ne: 0,
            se: 0,
        };
        let right_corner = CornerRadius {
            nw: 0,
            sw: 0,
            ne: radius,
            se: radius,
        };
        // Pointer hover/press fills apply only to the segment under the pointer.
        if primary_colors.fill.a != 0 {
            painter.rect_filled(main, left_corner, primary_colors.fill.to_color32());
        }
        if secondary_colors.fill.a != 0 {
            painter.rect_filled(drop, right_corner, secondary_colors.fill.to_color32());
        }
        if self.variant.has_border() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius),
                Stroke::new(1.0, primary_colors.border.to_color32()),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(drop.left(), rect.top() + 6.0),
                    Pos2::new(drop.left(), rect.bottom() - 6.0),
                ],
                Stroke::new(1.0, primary_colors.border.to_color32()),
            );
        }
        let content_rect = main.shrink2(Vec2::new(metrics.padding_x, metrics.padding_y));
        paint_content(
            ui,
            primary.id,
            content_rect,
            &self.content,
            &metrics,
            style,
            primary_colors.text,
            self.variant,
            self.enabled,
        );
        // The chevron is glyph E96E at 8 pt inside its 12x12 box (plan § Design & icon contract).
        icon_in(
            ui,
            secondary.id.with("chevron"),
            Rect::from_center_size(drop.center(), Vec2::splat(8.0)),
            Icon::SplitButtonChevron,
            secondary_colors.text,
        );
        if primary.has_focus() {
            draw_focus_ring(ui.painter(), main, tokens);
        }
        if secondary.has_focus() {
            draw_focus_ring(ui.painter(), drop, tokens);
        }
        let activated = self.enabled && primary.clicked();
        let menu_activated = self.enabled && secondary.clicked();
        SplitOutcome {
            rect,
            response: primary,
            secondary,
            clicked: activated,
            opened_menu: menu_activated,
        }
    }
}

/// A `DropDownButton`: one button whose content and chevron both open an attached flyout.
///
/// Upstream `SongsPage.xaml:96-162` uses transparent `DropDownButton`s for sort (`E8CB`) and genre
/// filter (`E71C`): a leading content icon, the accent-coloured current value and the chevron. The
/// button never fires a command of its own — clicking anywhere, Enter, Space or Down opens the menu;
/// Escape or an outside click closes it and focus returns to the button.
#[derive(Clone, Debug)]
pub struct DropDownButton<'a> {
    content: ButtonContent<'a>,
    enabled: bool,
    transparent: bool,
    /// The current value painted after the label in the accent colour (`Sort by: Date added`).
    value: Option<&'a str>,
}

impl<'a> DropDownButton<'a> {
    /// Creates a drop-down button.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self {
            content: ButtonContent::text(text),
            enabled: true,
            transparent: true,
            value: None,
        }
    }

    /// Adds the accent-coloured current value shown after the label (`Sort by: Date added`).
    #[must_use]
    pub const fn value(mut self, value: &'a str) -> Self {
        self.value = Some(value);
        self
    }

    /// Adds a leading content icon (`E8CB` sort, `E71C` filter upstream).
    #[must_use]
    pub const fn with_icon(mut self, icon: Icon) -> Self {
        self.content.icon = Some(icon);
        self
    }

    /// Draws the standard control fill instead of the transparent style.
    #[must_use]
    pub const fn filled(mut self) -> Self {
        self.transparent = false;
        self
    }

    /// Disables the button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the button and returns its response; the caller opens the flyout with
    /// [`super::menu::menu_button`] or its own popup on `opened`.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> DropDownOutcome {
        let metrics = metrics(tokens, ControlSize::Small, Variant::Standard);
        let style = button_text_style(ControlSize::Small, Variant::Standard);
        let palette = tokens.palette;
        let text_w = if self.content.text.is_empty() {
            0.0
        } else {
            text_size(ui, self.content.text, &style, palette.text_primary).x
        };
        // The accent value follows the label with the upstream `: ` separator.
        let value_w = self.value.map_or(0.0, |value| {
            text_size(ui, ": ", &style, palette.text_primary).x
                + text_size(ui, value, &style, palette.accent).x
        });
        let icon_w = match (self.content.icon.is_some(), self.content.text.is_empty()) {
            (true, true) => metrics.icon_size,
            (true, false) => metrics.icon_size + metrics.gap,
            (false, _) => 0.0,
        };
        let chevron_w = metrics.icon_size * 0.75 + 4.0;
        let width = (text_w + value_w + icon_w + chevron_w + metrics.padding_x * 2.0).max(metrics.height);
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
        // Transparent style: no rest fill or border, only the hover/press wash.
        let colors = if self.transparent {
            let mut colors = blended_colors(tokens, Variant::Standard, state, false, t);
            colors.fill = super::style::mix(Rgba::new(0, 0, 0, 0), colors.fill, t);
            colors.border = Rgba::new(0, 0, 0, 0);
            colors
        } else {
            blended_colors(tokens, Variant::Standard, state, false, t)
        };
        let label = self.content.text;
        let enabled = self.enabled;
        // The accessible name is the full label + value (`Sort by: Date added`), the upstream
        // `AutomationProperties.Name` binding.
        let accessible = match self.value {
            Some(value) => super::style::cached_label(
                ui,
                response.id.with("accessible-name"),
                super::style::text_hash(&[label, value]),
                || format!("{label}: {value}"),
            ),
            None => {
                super::style::cached_label(ui, response.id.with("accessible-name"), -1, || label.to_owned())
            }
        };
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, enabled, accessible.as_ref());
            info.hint_text = Some("Opens a menu".to_owned());
            info
        });
        // `has_popup` + the expanded state are how a screen reader announces a menu button.
        let expanded = egui::Popup::is_id_open(ui.ctx(), response.id.with("menu"));
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(expanded);
        });
        let corner = CornerRadius::same(metrics.radius);
        let painter = ui.painter();
        if colors.fill.a != 0 {
            painter.rect_filled(rect, corner, colors.fill.to_color32());
        }
        if !self.transparent {
            painter.rect_stroke(
                rect,
                corner,
                Stroke::new(1.0, colors.border.to_color32()),
                StrokeKind::Inside,
            );
        }
        let content_rect = Rect::from_min_max(
            rect.min + Vec2::new(metrics.padding_x, metrics.padding_y),
            Pos2::new(rect.right() - chevron_w - metrics.padding_x * 0.5, rect.bottom()),
        );
        // Layout the label + value as one left-aligned group inside the content rect so the accent
        // value sits immediately after the label, as in the upstream `StackPanel`.
        let group_w = icon_w + text_w + value_w;
        let mut x = content_rect.left() + ((content_rect.width() - group_w) * 0.5).max(0.0);
        if let Some(icon) = self.content.icon {
            let icon_rect = Rect::from_center_size(
                Pos2::new(x + metrics.icon_size / 2.0, content_rect.center().y),
                Vec2::splat(metrics.icon_size),
            );
            icon_in(ui, response.id.with("icon"), icon_rect, icon, colors.text);
            x += metrics.icon_size + metrics.gap;
        }
        if !self.content.text.is_empty() {
            let label_rect = super::style::text_at(
                ui,
                response.id.with("label"),
                Pos2::new(x, content_rect.center().y),
                Align2::LEFT_CENTER,
                self.content.text,
                &style,
                colors.text,
            );
            x = label_rect.right();
        }
        if let Some(value) = self.value {
            let sep = super::style::text_at(
                ui,
                response.id.with("value-sep"),
                Pos2::new(x, content_rect.center().y),
                Align2::LEFT_CENTER,
                ": ",
                &style,
                colors.text,
            );
            x = sep.right();
            let value_colour = if self.enabled {
                palette.accent
            } else {
                palette.text_disabled
            };
            let _ = super::style::text_at(
                ui,
                response.id.with("value"),
                Pos2::new(x, content_rect.center().y),
                Align2::LEFT_CENTER,
                value,
                &style,
                value_colour,
            );
        }
        icon_in(
            ui,
            response.id.with("chevron"),
            Rect::from_center_size(
                Pos2::new(
                    rect.right() - chevron_w * 0.5 - metrics.padding_x * 0.5,
                    rect.center().y,
                ),
                Vec2::splat(metrics.icon_size * 0.75),
            ),
            Icon::ChevronDown,
            colors.text,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        // A drop-down button never fires its own command: every activation opens the flyout.
        let keyboard_open = response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter)
                    || input.key_pressed(egui::Key::Space)
                    || input.key_pressed(egui::Key::ArrowDown)
            });
        DropDownOutcome {
            opened: (response.clicked() || keyboard_open) && self.enabled,
            response,
        }
    }
}

/// Result of showing a [`DropDownButton`].
#[derive(Clone, Debug)]
pub struct DropDownOutcome {
    /// Button response (the menu anchor).
    pub response: Response,
    /// `true` when the button asked to open its flyout.
    pub opened: bool,
}
/// A button that repeats while held.
#[derive(Clone, Debug)]
pub struct RepeatButton<'a> {
    content: ButtonContent<'a>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
    repeat_ms: u16,
    initial_delay_ms: u16,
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
    holding: bool,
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
            initial_delay_ms: 400,
        }
    }

    /// Sets the delay before the first repeat step (default 400 ms).
    #[must_use]
    pub const fn initial_delay_ms(mut self, initial_delay_ms: u16) -> Self {
        self.initial_delay_ms = initial_delay_ms;
        self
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
        let initial_delay = f64::from(self.initial_delay_ms.max(1)) / 1000.0;
        // A hold means the pointer is still pressed *inside* the button: moving the pointer off
        // (or the control becoming disabled) stops the repeat (plan contract).
        let holding = self.enabled && response.is_pointer_button_down_on() && response.hovered();
        // Request the repaint after releasing the context data lock: `request_repaint_after` takes
        // the same lock, and calling it inside `data_mut` deadlocks.
        let mut repaint_in = None;
        let step = ui.ctx().data_mut(|d| {
            let state = d.get_temp_mut_or_insert_with(response.id.with("repeat"), || RepeatState {
                next_at: f64::INFINITY,
                holding: false,
            });
            if holding {
                if !state.holding {
                    // Initial press: fire at once, then wait the initial delay before repeating.
                    state.holding = true;
                    state.next_at = now + initial_delay;
                    true
                } else if now >= state.next_at {
                    // Repeat step: fire and schedule the next one at the repeat interval.
                    state.next_at = now + interval;
                    true
                } else {
                    repaint_in = Some((state.next_at - now).max(0.0));
                    false
                }
            } else {
                state.next_at = f64::INFINITY;
                state.holding = false;
                false
            }
        });
        if let Some(seconds) = repaint_in {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(seconds));
        }
        // A pointer press already fired on the hold frame. `clicked()` fires on release, so counting
        // it again would duplicate the last repeat step; only keyboard activation counts there.
        let pointer_click = response.clicked_by(egui::PointerButton::Primary);
        let activated = self.enabled && (step || (response.clicked() && !pointer_click));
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
