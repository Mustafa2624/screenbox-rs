//! Selection controls: `CheckBox`, `RadioButton`, `ToggleSwitch`, `Slider` and `ComboBox`.
//!
//! Upstream usage: `ToggleSwitch` (12, settings page), `ComboBox` (13, settings page),
//! `Slider` (4, `VolumeControl`/`PlaybackSpeedControl`/`SeekBar`), `CheckBox` (3, selection lists).

use egui::{
    Align2, CornerRadius, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::animation::{self, Transition};
use super::style::{
    self, State, Variant, allocate_control, animate_bool, cached_label, control_colors, draw_focus_ring,
    focus_on_click, icon_in, lock_focus_arrows, mix, text_at, text_in, text_size,
};

// ---------------------------------------------------------------------------
// CheckBox
// ---------------------------------------------------------------------------

/// A three-state check box value (WinUI `IsThreeState=True`).
///
/// Upstream's `SelectionBar` select-all uses this: unchecked, indeterminate (some items selected)
/// and checked (all selected). [`CheckBox::show`] keeps the plain `bool` API for the two-state case;
/// [`CheckBox::show_three_state`] is the tri-state one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CheckState {
    /// Nothing selected.
    #[default]
    Unchecked,
    /// Some but not all selected (the `E738` dash).
    Indeterminate,
    /// All selected.
    Checked,
}

impl CheckState {
    /// The state after a user toggle, cycling in WinUI's order when `three_state`.
    #[must_use]
    pub const fn toggled(self, three_state: bool) -> Self {
        match (self, three_state) {
            (Self::Unchecked, true) => Self::Indeterminate,
            (Self::Unchecked, false) | (Self::Indeterminate, _) => Self::Checked,
            (Self::Checked, _) => Self::Unchecked,
        }
    }

    /// `true` when the box is fully checked.
    #[must_use]
    pub const fn is_checked(self) -> bool {
        matches!(self, Self::Checked)
    }
}

/// A Fluent check box with a 20 pt box and label.
#[derive(Clone, Debug)]
pub struct CheckBox<'a> {
    label: &'a str,
    enabled: bool,
    description: Option<&'a str>,
}

impl<'a> CheckBox<'a> {
    /// Creates a check box.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            enabled: true,
            description: None,
        }
    }

    /// Secondary description under the label.
    #[must_use]
    pub const fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }

    /// Disables the check box.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the check box; toggles `checked` on click, Enter or Space.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, checked: &mut bool) -> Response {
        let state = if *checked {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        };
        let (response, next) = self.show_state(ui, tokens, state, false);
        if next != state {
            *checked = next.is_checked();
        }
        response
    }

    /// Shows a three-state check box (`IsThreeState=True`): unchecked -> indeterminate -> checked.
    pub fn show_three_state(self, ui: &mut Ui, tokens: &ThemeTokens, state: &mut CheckState) -> Response {
        let (response, next) = self.show_state(ui, tokens, *state, true);
        if next != *state {
            *state = next;
        }
        response
    }

    /// Shared painter for the two- and three-state forms; returns the response and the next state.
    fn show_state(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        state_in: CheckState,
        three_state: bool,
    ) -> (Response, CheckState) {
        let id = ui.auto_id_with(("checkbox", self.label));
        let palette = tokens.palette;
        let box_size: f32 = 20.0;
        let style = TextRole::Body.style();
        let label_size = text_size(ui, self.label, &style, palette.text_primary);
        let caption_style = TextRole::Caption.style();
        let caption_size = self.description.map_or(0.0, |description| {
            text_size(ui, description, &caption_style, palette.text_secondary).y
        });
        let text_block = label_size.y + caption_size;
        let row_height = box_size.max(text_block).max(tokens.layout.control_height_small);
        let width = ui.available_width();
        let (rect, response) =
            allocate_control(ui, Vec2::new(width, row_height), Sense::click(), self.enabled);
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let checked = state_in.is_checked();
        let indeterminate = state_in == CheckState::Indeterminate;
        let toggle_t = animation::progress(ui, id.with("check"), checked, Transition::Brush, tokens);
        let hover_t = animation::progress(
            ui,
            id.with("hover"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let box_rect = Rect::from_center_size(
            Pos2::new(rect.left() + box_size / 2.0, rect.center().y),
            Vec2::splat(box_size),
        );
        let corner = CornerRadius::same(tokens.radii.small);
        let rest = control_colors(tokens, Variant::Standard, State::Rest, false);
        let hover = control_colors(tokens, Variant::Standard, state, false);
        let fill = mix(rest.fill, hover.fill, hover_t);
        let border = mix(rest.border, hover.border, hover_t);
        let painter = ui.painter();
        painter.rect_filled(box_rect, corner, fill.to_color32());
        painter.rect_stroke(
            box_rect,
            corner,
            Stroke::new(1.0, border.to_color32()),
            StrokeKind::Inside,
        );
        let tick_color = if state == State::Disabled {
            palette.background
        } else {
            palette.on_accent
        };
        if indeterminate {
            // WinUI's indeterminate box is the accent fill with the `E738` dash.
            let checked_fill = if state == State::Disabled {
                palette.text_disabled
            } else {
                palette.accent
            };
            painter.rect_filled(box_rect, corner, checked_fill.to_color32());
            if state != State::Disabled {
                draw_indeterminate(ui, box_rect, tick_color);
            } else {
                // On a disabled box the background colour is the readable mark.
                draw_indeterminate(ui, box_rect, palette.background);
            }
        } else if toggle_t > 0.0 {
            let checked_fill = if state == State::Disabled {
                palette.text_disabled
            } else {
                palette.accent
            };
            let fill = mix(fill, checked_fill, toggle_t);
            painter.rect_filled(box_rect, corner, fill.to_color32());
            if toggle_t > 0.5 {
                draw_check(ui, box_rect, tick_color);
            }
        }
        let text_x = box_rect.right() + 8.0;
        let text_color = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.text_primary
        };
        // The label and its description are one block, centred on the row; with no description the
        // label simply sits on the row's centre line.
        let label_y = rect.center().y - text_block / 2.0;
        let label_rect = text_at(
            ui,
            id.with("label"),
            Pos2::new(text_x, label_y),
            Align2::LEFT_TOP,
            self.label,
            &style,
            text_color,
        );
        if let Some(description) = self.description {
            text_at(
                ui,
                id.with("description"),
                Pos2::new(text_x, label_rect.bottom()),
                Align2::LEFT_TOP,
                description,
                &caption_style,
                palette.text_secondary,
            );
        }
        if response.has_focus() {
            draw_focus_ring(ui.painter(), box_rect, tokens);
        }
        // WinUI CheckBox activates on Space (and the pointer); Enter is not its activation key.
        // egui's `clicked()` also reports Enter on a focused widget, so the keyboard path is checked
        // explicitly.
        let clicked = self.enabled
            && (response.clicked_by(egui::PointerButton::Primary)
                || (response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Space))));
        let next = if clicked {
            state_in.toggled(three_state)
        } else {
            state_in
        };
        let label = self.label;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, checked, label));
        if indeterminate {
            // egui's WidgetInfo only carries a boolean selected flag; the AccessKit node takes the
            // third state (Toggled::Mixed) directly so a screen reader announces "mixed".
            response.ctx.accesskit_node_builder(response.id, |node| {
                node.set_toggled(egui::accesskit::Toggled::Mixed);
            });
        }
        let mut response = response;
        if clicked {
            response.mark_changed();
        }
        (response, next)
    }
}

// ---------------------------------------------------------------------------
// RadioButton
// ---------------------------------------------------------------------------

/// A Fluent radio button; the caller keeps the selected value.
#[derive(Clone, Debug)]
pub struct RadioButton<'a> {
    label: &'a str,
    enabled: bool,
}

impl<'a> RadioButton<'a> {
    /// Creates a radio button.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self { label, enabled: true }
    }

    /// Disables the radio button.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the radio button; returns `clicked()` when it should become the selected option.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, selected: bool) -> Response {
        let id = ui.auto_id_with(("radio", self.label));
        let palette = tokens.palette;
        let diameter: f32 = 20.0;
        let style = TextRole::Body.style();
        let text = text_size(ui, self.label, &style, palette.text_primary);
        let row_height = diameter.max(text.y).max(tokens.layout.control_height_small);
        let (rect, response) = allocate_control(
            ui,
            Vec2::new(ui.available_width(), row_height),
            Sense::click(),
            self.enabled,
        );
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let selected_t = animation::progress(ui, id.with("selected"), selected, Transition::Brush, tokens);
        let hover_t = animation::progress(
            ui,
            id.with("hover"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let centre = Pos2::new(rect.left() + diameter / 2.0, rect.center().y);
        let circle = Rect::from_center_size(centre, Vec2::splat(diameter));
        let rest = control_colors(tokens, Variant::Standard, State::Rest, false);
        let hover = control_colors(tokens, Variant::Standard, state, false);
        let fill = mix(rest.fill, hover.fill, hover_t);
        let border = mix(rest.border, hover.border, hover_t);
        let painter = ui.painter();
        painter.circle_filled(centre, diameter / 2.0, fill.to_color32());
        painter.circle_stroke(centre, diameter / 2.0, Stroke::new(1.0, border.to_color32()));
        if selected_t > 0.0 {
            let accent = if state == State::Disabled {
                palette.text_disabled
            } else {
                palette.accent
            };
            painter.circle_stroke(centre, diameter / 2.0, Stroke::new(1.0, accent.to_color32()));
            painter.circle_filled(centre, 5.0 * selected_t, accent.to_color32());
        }
        let text_color = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.text_primary
        };
        text_at(
            ui,
            id.with("label"),
            Pos2::new(circle.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            self.label,
            &style,
            text_color,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), circle, tokens);
        }
        let label = self.label;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, label));
        response
    }
}

// ---------------------------------------------------------------------------
// ToggleSwitch
// ---------------------------------------------------------------------------

/// A Fluent toggle switch (`ToggleSwitch`).
#[derive(Clone, Debug)]
pub struct ToggleSwitch<'a> {
    header: &'a str,
    description: Option<&'a str>,
    enabled: bool,
}

impl<'a> ToggleSwitch<'a> {
    /// Creates a toggle switch with a header label.
    #[must_use]
    pub const fn new(header: &'a str) -> Self {
        Self {
            header,
            description: None,
            enabled: true,
        }
    }

    /// Adds a description line under the header.
    #[must_use]
    pub const fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }

    /// Disables the switch.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the switch; toggles `on` on click, Enter or Space.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, on: &mut bool) -> Response {
        let id = ui.auto_id_with(("toggle", self.header));
        let palette = tokens.palette;
        let track_width = 40.0;
        let track_height = 20.0;
        let header_style = TextRole::Body.style();
        let caption_style = TextRole::Caption.style();
        let header_size = text_size(ui, self.header, &header_style, palette.text_primary);
        let caption_size = self.description.map_or(0.0, |description| {
            text_size(ui, description, &caption_style, palette.text_secondary).y
        });
        let text_block = header_size.y + caption_size;
        let row_height = tokens
            .layout
            .control_height_medium
            .max(text_block.max(track_height));
        let (rect, response) = allocate_control(
            ui,
            Vec2::new(ui.available_width(), row_height),
            Sense::click(),
            self.enabled,
        );
        focus_on_click(&response);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let on_t = animate_bool(
            ui,
            id.with("on"),
            *on,
            tokens.motion.fast_ms,
            tokens.motion.easing_move,
        );
        let hover_t = animation::progress(
            ui,
            id.with("hover"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let track = Rect::from_center_size(
            Pos2::new(rect.right() - track_width / 2.0, rect.center().y),
            Vec2::new(track_width, track_height),
        );
        let rest = control_colors(tokens, Variant::Standard, State::Rest, false);
        let hover = control_colors(tokens, Variant::Standard, state, false);
        let off_fill = mix(rest.fill, hover.fill, hover_t);
        let off_border = mix(rest.border, hover.border, hover_t);
        let on_fill = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.accent
        };
        let fill = mix(off_fill, on_fill, on_t);
        let border = mix(off_border, on_fill, on_t);
        let painter = ui.painter();
        painter.rect_filled(
            track,
            CornerRadius::same(tokens.radii.circular),
            fill.to_color32(),
        );
        painter.rect_stroke(
            track,
            CornerRadius::same(tokens.radii.circular),
            Stroke::new(1.0, border.to_color32()),
            StrokeKind::Inside,
        );
        // Thumb: 12 pt at rest, grows to 14 pt on hover (WinUI ToggleSwitch knob).
        let thumb_radius = mix_radius(6.0, 7.0, hover_t);
        let inset = 4.0 + thumb_radius;
        let travel = track.width() - inset * 2.0;
        let thumb_x = track.left() + inset + travel * on_t;
        let thumb_center = Pos2::new(thumb_x, track.center().y);
        let thumb_color = if on_t > 0.5 {
            if state == State::Disabled {
                palette.background
            } else {
                palette.on_accent
            }
        } else if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.text_secondary
        };
        painter.circle_filled(thumb_center, thumb_radius, thumb_color.to_color32());
        let header_color = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.text_primary
        };
        // Header and description form one block centred on the row, matching the switch track.
        let header_rect = text_at(
            ui,
            id.with("header"),
            Pos2::new(rect.left(), rect.center().y - text_block / 2.0),
            Align2::LEFT_TOP,
            self.header,
            &header_style,
            header_color,
        );
        if let Some(description) = self.description {
            text_at(
                ui,
                id.with("description"),
                Pos2::new(rect.left(), header_rect.bottom()),
                Align2::LEFT_TOP,
                description,
                &caption_style,
                palette.text_secondary,
            );
        }
        if response.has_focus() {
            draw_focus_ring(ui.painter(), track, tokens);
        }
        // ToggleSwitch activates on Space and the pointer; Enter is not its activation key.
        let clicked = self.enabled
            && (response.clicked_by(egui::PointerButton::Primary)
                || (response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Space))));
        if clicked {
            *on = !*on;
        }
        let label = self.header;
        let enabled = self.enabled;
        let value = *on;
        response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, value, label));
        let mut response = response;
        if clicked {
            response.mark_changed();
        }
        response
    }
}

fn mix_radius(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Slider
// ---------------------------------------------------------------------------

/// A Fluent slider with keyboard support.
///
/// Left/Right and Up/Down step by `step` (`SmallChange`), PageUp/PageDown by 5 % of the range
/// (`LargeChange`), Home/End jump to the ends. The fill uses the accent colour and the thumb is a
/// 20 pt circle.
#[derive(Clone, Debug)]
pub struct Slider<'a> {
    label: &'a str,
    min: f64,
    max: f64,
    step: f64,
    enabled: bool,
    show_value: bool,
    width: Option<f32>,
    orientation: SliderOrientation,
    /// `TickFrequency`: snap to these steps while dragging (WinUI `IsThumbToolTipEnabled` sibling).
    tick: Option<f64>,
    /// `IsThumbToolTipEnabled`: the value bubble above the thumb while it is dragged/hovered.
    thumb_tooltip: bool,
}

/// Which way a [`Slider`] runs (WinUI `Orientation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SliderOrientation {
    /// Left to right.
    #[default]
    Horizontal,
    /// Bottom to top (a volume fader).
    Vertical,
}

impl<'a> Slider<'a> {
    /// Creates a slider over `min..=max`.
    #[must_use]
    pub const fn new(label: &'a str, min: f64, max: f64) -> Self {
        Self {
            label,
            min,
            max,
            step: 0.01,
            enabled: true,
            show_value: false,
            width: None,
            orientation: SliderOrientation::Horizontal,
            tick: None,
            thumb_tooltip: true,
        }
    }

    /// Turns the slider into a vertical fader (WinUI `Orientation=Vertical`).
    #[must_use]
    pub const fn vertical(mut self) -> Self {
        self.orientation = SliderOrientation::Vertical;
        self
    }

    /// Snaps to `frequency` steps while dragging (WinUI `TickFrequency`); keyboard steps still use
    /// `step`.
    #[must_use]
    pub const fn tick_frequency(mut self, frequency: f64) -> Self {
        self.tick = Some(frequency);
        self
    }

    /// Shows/hides the value bubble above the thumb (`IsThumbToolTipEnabled`).
    #[must_use]
    pub const fn thumb_tooltip(mut self, show: bool) -> Self {
        self.thumb_tooltip = show;
        self
    }

    /// Sets the step applied by arrow keys and rounding.
    #[must_use]
    pub const fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// Disables the slider.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the numeric value next to the label.
    #[must_use]
    pub const fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// Sets a fixed width; otherwise fills the available width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows the slider and returns the (possibly changed) value.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, value: &mut f64) -> Response {
        let id = ui.auto_id_with(("slider", self.label));
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let label_style = TextRole::Body.style();
        let label_width = if self.label.is_empty() {
            0.0
        } else {
            text_size(ui, self.label, &label_style, palette.text_primary).x + 8.0
        };
        let value_width = if self.show_value { 44.0 } else { 0.0 };
        // A vertical fader is `width` wide and `height`-independent: use the control height as the
        // cross-axis and the requested width as the run.
        let vertical = self.orientation == SliderOrientation::Vertical;
        let size = if vertical {
            Vec2::new(height, width)
        } else {
            Vec2::new(width, height)
        };
        let (rect, response) = allocate_control(ui, size, Sense::click_and_drag(), self.enabled);
        focus_on_click(&response);
        lock_focus_arrows(ui, &response, true, true);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let range = (self.max - self.min).max(f64::EPSILON);
        let mut changed = false;
        if self.enabled {
            let step = self.step.max(f64::EPSILON);
            let (left, right, up, down, home, end, page_up, page_down) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::End),
                    i.key_pressed(egui::Key::PageUp),
                    i.key_pressed(egui::Key::PageDown),
                )
            });
            if response.has_focus() {
                // WinUI: Left/Right and Up/Down move by `SmallChange` (step); PageUp/PageDown move by
                // the 5 % large change. Arrow moves step from the nearest grid point; page moves
                // round in the direction of travel so they still move when 5 % < step (a small
                // range with a coarse step).
                let large = range * 0.05;
                let base = self.min + ((*value - self.min) / step).round() * step;
                let mut next = *value;
                if left || down {
                    next = base - step;
                }
                if right || up {
                    next = base + step;
                }
                if page_down {
                    next = self.min + (((*value - large) - self.min) / step).floor() * step;
                }
                if page_up {
                    next = self.min + (((*value + large) - self.min) / step).ceil() * step;
                }
                if home {
                    next = self.min;
                }
                if end {
                    next = self.max;
                }
                let next = next.clamp(self.min, self.max);
                if (next - *value).abs() > f64::EPSILON {
                    *value = next;
                    changed = true;
                }
                if left || right || up || down || home || end || page_up || page_down {
                    super::style::cancel_directional_focus(ui.ctx());
                }
            }
            // Scrub on press, not only on release: a Fluent slider follows the pointer from the
            // moment the thumb or track is pressed, which is also what a touch drag needs.
            if (response.is_pointer_button_down_on() || response.dragged() || response.clicked())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let track = slider_track(rect, label_width, value_width, self.orientation);
                let t = if vertical {
                    // Bottom to top: the top of the track is the maximum.
                    ((track.bottom() - pointer.y) / track.height().max(1.0)).clamp(0.0, 1.0)
                } else {
                    ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0)
                };
                let mut next = self.min + range * f64::from(t);
                // `TickFrequency`: a drag lands on the nearest tick; otherwise it snaps to the
                // `step` grid (WinUI `StepFrequency`), so a volume slider with step 1 stays an
                // integer while dragging and playback speed lands on 0.25 steps.
                let snap = self.tick.filter(|tick| *tick > 0.0).unwrap_or(step);
                next = self.min + ((next - self.min) / snap).round() * snap;
                next = next.clamp(self.min, self.max);
                if (next - *value).abs() > f64::EPSILON {
                    *value = next;
                    changed = true;
                }
            }
        }
        let fraction = ((*value - self.min) / range).clamp(0.0, 1.0) as f32;
        let track = slider_track(rect, label_width, value_width, self.orientation);
        // `SliderTrackThemeHeight` is 4 pt on the cross axis.
        let track_thickness = 4.0;
        let centre_y = rect.center().y;
        let track_rect = if vertical {
            let centre_x = rect.center().x;
            Rect::from_min_max(
                Pos2::new(centre_x - track_thickness / 2.0, track.top()),
                Pos2::new(centre_x + track_thickness / 2.0, track.bottom()),
            )
        } else {
            Rect::from_min_max(
                Pos2::new(track.left(), centre_y - track_thickness / 2.0),
                Pos2::new(track.right(), centre_y + track_thickness / 2.0),
            )
        };
        let hover_t = animation::progress(
            ui,
            id.with("hover"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        let painter = ui.painter();
        let inactive = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.control_secondary
        };
        painter.rect_filled(track_rect, CornerRadius::same(2), inactive.to_color32());
        let accent = if state == State::Disabled {
            palette.text_disabled
        } else {
            palette.accent
        };
        let filled = if vertical {
            // Vertical: the fill grows from the bottom up.
            Rect::from_min_max(
                Pos2::new(
                    track_rect.left(),
                    track_rect.bottom() - track_rect.height() * fraction,
                ),
                track_rect.max,
            )
        } else {
            Rect::from_min_max(
                track_rect.min,
                Pos2::new(
                    track_rect.left() + track_rect.width() * fraction,
                    track_rect.bottom(),
                ),
            )
        };
        painter.rect_filled(filled, CornerRadius::same(2), accent.to_color32());
        let thumb_radius = mix_radius(10.0, 12.0, hover_t) * if state == State::Disabled { 0.6 } else { 1.0 };
        let thumb_center = if vertical {
            Pos2::new(
                track_rect.center().x,
                track_rect.bottom() - track_rect.height() * fraction,
            )
        } else {
            Pos2::new(track_rect.left() + track_rect.width() * fraction, centre_y)
        };
        let thumb_fill = if state == State::Disabled {
            palette.background
        } else {
            palette.control
        };
        painter.circle_filled(thumb_center, thumb_radius, thumb_fill.to_color32());
        painter.circle_stroke(
            thumb_center,
            thumb_radius,
            Stroke::new(1.0, palette.stroke.to_color32()),
        );
        painter.circle_filled(thumb_center, 6.0, accent.to_color32());
        if !self.label.is_empty() {
            let (pos, anchor) = if vertical {
                (Pos2::new(rect.center().x, rect.bottom()), Align2::CENTER_BOTTOM)
            } else {
                (Pos2::new(rect.left(), centre_y), Align2::LEFT_CENTER)
            };
            text_at(
                ui,
                id.with("label"),
                pos,
                anchor,
                self.label,
                &label_style,
                if state == State::Disabled {
                    palette.text_disabled
                } else {
                    palette.text_primary
                },
            );
        }
        if self.show_value {
            let cap = TextRole::Caption.style();
            // The WinUI slider value text shows the number itself (`{x:Bind VolumeSlider.Value}`),
            // with no unit and without dropping fractional steps (playback speed uses 0.25x steps).
            let current = *value;
            let key = (current * 1000.0).round() as i64;
            let text = cached_label(ui, id.with("value-text"), key, || {
                let text = format!("{current:.2}");
                let text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
                if text.is_empty() || text == "-0" {
                    "0".to_owned()
                } else {
                    text
                }
            });
            text_at(
                ui,
                id.with("value"),
                Pos2::new(rect.right(), centre_y),
                Align2::RIGHT_CENTER,
                &text,
                &cap,
                palette.text_secondary,
            );
        }
        if response.has_focus() {
            draw_focus_ring(ui.painter(), track_rect.expand(4.0), tokens);
        }
        // The thumb value bubble (`IsThumbToolTipEnabled`): a 20 pt card with the number, shown while
        // the thumb is dragged or the slider is hovered.
        if self.thumb_tooltip && self.enabled && (state.is_interacting() || response.dragged()) {
            let current = *value;
            let key = (current * 1000.0).round() as i64;
            let text = cached_label(ui, id.with("thumb-text"), key, || format!("{current:.0}"));
            let cap = TextRole::Caption.style();
            let size = text_size(ui, &text, &cap, palette.text_primary);
            // Keep the bubble inside the screen (a slider at the top edge must not clip it).
            let screen = ui.ctx().content_rect();
            let wanted = Rect::from_center_size(
                Pos2::new(thumb_center.x, thumb_center.y - thumb_radius - 14.0),
                Vec2::new(size.x + 16.0, 20.0),
            );
            let offset = Vec2::new(
                (screen.left() - wanted.left()).max(0.0) - (wanted.right() - screen.right()).max(0.0),
                (screen.top() - wanted.top()).max(0.0) - (wanted.bottom() - screen.bottom()).max(0.0),
            );
            let bubble = wanted.translate(offset);
            ui.painter().rect_filled(
                bubble,
                CornerRadius::same(tokens.radii.control),
                palette.card.composite_over(palette.background).to_color32(),
            );
            ui.painter().rect_stroke(
                bubble,
                CornerRadius::same(tokens.radii.control),
                Stroke::new(1.0, palette.stroke.to_color32()),
                StrokeKind::Inside,
            );
            text_at(
                ui,
                id.with("thumb-value"),
                bubble.center(),
                Align2::CENTER_CENTER,
                &text,
                &cap,
                palette.text_primary,
            );
        }
        let label = self.label;
        let enabled = self.enabled;
        let current = *value;
        response.widget_info(|| WidgetInfo::slider(enabled, current, label));
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        response
    }
}

/// The run of a slider track inside its row (horizontal) or column (vertical).
fn slider_track(rect: Rect, label_width: f32, value_width: f32, orientation: SliderOrientation) -> Rect {
    match orientation {
        SliderOrientation::Horizontal => Rect::from_min_max(
            Pos2::new(rect.left() + label_width + 12.0, rect.top()),
            Pos2::new(rect.right() - value_width - 12.0, rect.bottom()),
        ),
        // Vertical: the track leaves room for the label under the column.
        SliderOrientation::Vertical => Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + 12.0),
            Pos2::new(rect.right(), rect.bottom() - label_width - 12.0),
        ),
    }
}

// ---------------------------------------------------------------------------
// ComboBox
// ---------------------------------------------------------------------------

/// A Fluent drop-down (`ComboBox`) with keyboard navigation.
///
/// The popup is virtualized for long lists (only visible rows are built). Up/Down move the
/// highlight, Enter selects, Esc closes, Home/End jump to the ends.
#[derive(Clone, Debug)]
pub struct ComboBox<'a> {
    label: &'a str,
    header: Option<&'a str>,
    width: Option<f32>,
    enabled: bool,
    placeholder: &'a str,
}

/// Type-ahead buffer state (a short prefix; it resets after a quiet second).
#[derive(Clone, Debug, Default)]
struct ComboTypeAhead {
    buffer: String,
    at: f64,
}

/// Outcome of a combo box frame.
#[derive(Clone, Debug)]
pub struct ComboBoxOutcome {
    /// The header button response.
    pub response: Response,
    /// `true` when the selection changed this frame.
    pub changed: bool,
    /// The popup id, for tests that need to inspect its open state.
    pub popup_id: Id,
}

impl<'a> ComboBox<'a> {
    /// Creates a combo box; `label` is the accessible name.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            header: None,
            width: None,
            enabled: true,
            placeholder: "Select",
        }
    }

    /// Header label above the control.
    #[must_use]
    pub const fn header(mut self, header: &'a str) -> Self {
        self.header = Some(header);
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the control.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the combo box and returns the selected index.
    ///
    /// `options` are the display strings; the returned outcome reports whether the selection
    /// changed. The selection is clamped when the option list shrinks.
    pub fn show(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        selected: &mut usize,
        options: &[&str],
    ) -> ComboBoxOutcome {
        let id = ui.auto_id_with(("combo", self.label));
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let width = self.width.unwrap_or_else(|| ui.available_width().min(240.0));
        if let Some(header) = self.header {
            let style = TextRole::Body.style();
            let size = text_size(ui, header, &style, palette.text_primary);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
            text_at(
                ui,
                id.with("header"),
                rect.left_center(),
                Align2::LEFT_CENTER,
                header,
                &style,
                palette.text_primary,
            );
            ui.add_space(2.0);
        }
        if options.is_empty() {
            *selected = 0;
        } else {
            *selected = (*selected).min(options.len() - 1);
        }
        let (rect, response) = allocate_control(ui, Vec2::new(width, height), Sense::click(), self.enabled);
        focus_on_click(&response);
        lock_focus_arrows(ui, &response, true, false);
        let state = if self.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let popup_id = id.with("popup");
        let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        // The drop-down opens on a click or on Down/Enter/Space while the box has focus, and closes
        // on a second click. Opening and closing both happen before the popup is laid out below, so
        // the list appears on the same frame the user asks for it.
        // Down opens a closed drop-down; once it is open the keys below move the highlight and
        // Enter commits, so this must not also close it.
        let keyboard_activation =
            ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
        let keyboard_open = !was_open
            && response.has_focus()
            && (keyboard_activation || ui.input(|i| i.key_pressed(egui::Key::ArrowDown)));
        // A focused click-sense widget reports Enter/Space as a click too; while the list is open
        // those keys commit (or are ignored), so only a pointer click toggles the drop-down.
        let pointer_toggle = response.clicked() && !keyboard_activation;
        let opened_this_frame = self.enabled && (pointer_toggle || keyboard_open);
        if opened_this_frame {
            if was_open {
                egui::Popup::close_id(ui.ctx(), popup_id);
            } else {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
        }
        let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        let colors = control_colors(tokens, Variant::Standard, state, false);
        let corner = CornerRadius::same(tokens.radii.control);
        let painter = ui.painter();
        painter.rect_filled(rect, corner, colors.fill.to_color32());
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(
                1.0,
                if open || response.has_focus() {
                    palette.accent
                } else {
                    colors.border
                }
                .to_color32(),
            ),
            StrokeKind::Inside,
        );
        let text = options.get(*selected).copied().unwrap_or(self.placeholder);
        let text_color = if state == State::Disabled {
            palette.text_disabled
        } else if options.is_empty() {
            palette.text_secondary
        } else {
            palette.text_primary
        };
        let style = TextRole::Body.style();
        let text_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.top()),
            Pos2::new(rect.right() - height, rect.bottom()),
        );
        text_in(
            ui,
            id.with("value"),
            text_rect,
            Align2::LEFT_CENTER,
            text,
            &style,
            text_color,
        );
        let chevron_rect = Rect::from_center_size(
            Pos2::new(rect.right() - height / 2.0, rect.center().y),
            Vec2::splat(tokens.layout.icon_size),
        );
        icon_in(
            ui,
            id.with("chevron"),
            chevron_rect,
            Icon::ChevronDown,
            palette.text_secondary,
        );
        if response.has_focus() {
            draw_focus_ring(ui.painter(), rect, tokens);
        }
        let label = self.label;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, label));
        // AccessKit ComboBox: the value is the selected option's TEXT (not the index), with the
        // popup's expanded state and list popup hint so a screen reader announces it as a drop-down.
        let value_text = options.get(*selected).copied().unwrap_or(self.placeholder);
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_value(value_text);
            node.set_expanded(open);
            node.set_has_popup(egui::accesskit::HasPopup::Listbox);
        });

        let mut changed = false;
        // Type-ahead (`IsTextSearchEnabled`): typing a prefix while the box has focus selects the
        // first option that starts with it, whether the list is open or not. The buffer resets after
        // one second of silence so a later keystroke starts a new search.
        let typed: Option<String> = if self.enabled && (response.has_focus() || open) {
            ui.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Text(text) if !text.is_empty() => Some(text.clone()),
                    _ => None,
                })
            })
        } else {
            None
        };
        let type_match: Option<usize> = typed.as_deref().and_then(|typed| {
            let now = ui.input(|input| input.time);
            let mut state = ui
                .ctx()
                .data(|data| data.get_temp::<ComboTypeAhead>(id.with("type-ahead")))
                .unwrap_or_default();
            if now - state.at > 1.0 {
                state.buffer.clear();
            }
            state.buffer.push_str(typed);
            state.at = now;
            let prefix = state.buffer.to_lowercase();
            let found = options
                .iter()
                .position(|option| option.to_lowercase().starts_with(&prefix));
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("type-ahead"), state));
            found
        });
        if let Some(index) = type_match {
            if !open && *selected != index {
                *selected = index;
                changed = true;
            }
            ui.ctx().data_mut(|d| d.insert_temp(id.with("highlight"), index));
        }
        if open {
            let row_height = tokens.layout.control_height_small;
            let max_height = row_height * 8.0 + 8.0;
            let card = palette.card.composite_over(palette.background).to_color32();
            let mut highlight = ui
                .ctx()
                .data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("highlight"), || *selected));
            let count = options.len();
            if count > 0 {
                highlight = highlight.min(count - 1);
                // The key that opened the list must not also travel inside it: with Enter or Space
                // the same press would open and immediately commit (closing on the spot), so the
                // first frame only opens. Down and pointer opens are unaffected.
                let (down, up, enter, escape, home, end) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space),
                        i.key_pressed(egui::Key::Escape),
                        i.key_pressed(egui::Key::Home),
                        i.key_pressed(egui::Key::End),
                    )
                });
                let (left, right) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowLeft),
                        i.key_pressed(egui::Key::ArrowRight),
                    )
                });
                if !opened_this_frame {
                    if let Some(index) = type_match {
                        highlight = index;
                    }
                    if down || right {
                        highlight = (highlight + 1) % count;
                    }
                    if up || left {
                        highlight = (highlight + count - 1) % count;
                    }
                    if home {
                        highlight = 0;
                    }
                    if end {
                        highlight = count - 1;
                    }
                    if escape {
                        egui::Popup::close_id(ui.ctx(), popup_id);
                        // P-002: Escape restores focus to the combo box.
                        response.request_focus();
                    } else if enter {
                        if *selected != highlight {
                            *selected = highlight;
                            changed = true;
                        }
                        egui::Popup::close_id(ui.ctx(), popup_id);
                        response.request_focus();
                    }
                }
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(id.with("highlight"), highlight));
            let still_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
            if still_open && count > 0 {
                let mut clicked_option = None;
                let frame = egui::Frame::NONE
                    .fill(card)
                    .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
                    .corner_radius(CornerRadius::same(tokens.radii.large))
                    .inner_margin(egui::Margin::same(4))
                    .shadow(style::shadow(tokens, tokens.elevation.flyout));
                // A real egui popup (`Popup::show` keeps the memory popup alive each frame and
                // closes it on Escape or a click outside; a bare `Area` is dropped after 2 frames).
                style::popup(ui.ctx(), popup_id, rect, 4.0, frame, true, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let scroll = egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .id_salt(id.with("scroll"));
                    let outcome = scroll.show_rows(ui, row_height, count, |ui, range| {
                        let mut picked = None;
                        for index in range {
                            let option = options[index];
                            let row_id = id.with(("option", index));
                            let (row_rect, row_response) = allocate_control(
                                ui,
                                Vec2::new(width - 8.0, row_height),
                                Sense::click(),
                                true,
                            );
                            focus_on_click(&row_response);
                            let is_selected = index == *selected;
                            let is_highlight = index == highlight;
                            let fill = if is_highlight {
                                style::subtle_fill_selected(tokens)
                            } else if row_response.hovered() {
                                style::subtle_fill(tokens)
                            } else {
                                Rgba::new(0, 0, 0, 0)
                            };
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(tokens.radii.control),
                                fill.to_color32(),
                            );
                            text_at(
                                ui,
                                row_id.with("text"),
                                Pos2::new(row_rect.left() + 8.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                option,
                                &style,
                                palette.text_primary,
                            );
                            if is_selected {
                                let tick = Rect::from_center_size(
                                    Pos2::new(row_rect.right() - 16.0, row_rect.center().y),
                                    Vec2::splat(tokens.layout.icon_size),
                                );
                                // Full 16 pt glyph in the accent colour (the check box's 20 pt
                                // tick is inset; a drop-down row is already icon-sized).
                                icon_in(ui, row_id.with("check"), tick, Icon::Check, palette.accent);
                            }
                            row_response
                                .widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, option));
                            style::mark_selected(&row_response, is_selected);
                            if row_response.clicked() {
                                picked = Some(index);
                            }
                        }
                        picked
                    });
                    clicked_option = outcome.inner;
                });
                if let Some(index) = clicked_option {
                    if *selected != index {
                        *selected = index;
                        changed = true;
                    }
                    egui::Popup::close_id(ui.ctx(), popup_id);
                    // The clicked option row disappears with the popup; return focus to the combo
                    // box like the keyboard commit path does.
                    response.request_focus();
                }
            }
        }
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        ComboBoxOutcome {
            response,
            changed,
            popup_id,
        }
    }
}

/// Whether a combo box popup is open (for tests and the gallery).
#[must_use]
pub fn combo_open(ctx: &egui::Context, popup_id: Id) -> bool {
    egui::Popup::is_id_open(ctx, popup_id)
}

/// The accessible state of a slider value, exposed for keyboard tests.
#[must_use]
pub fn slider_fraction(value: f64, min: f64, max: f64) -> f32 {
    if (max - min).abs() < f64::EPSILON {
        0.0
    } else {
        ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
    }
}

/// Draws the Fluent check mark inside `rect`.
///
/// The bundled icon set has no dedicated tick glyph, so the two-stroke tick is painted directly.
pub fn draw_check(ui: &Ui, rect: Rect, color: Rgba) {
    // The Fluent checkmark glyph (upstream `E73E`, bundled `checkmark_24_regular`), not a
    // hand-drawn tick: the plan's icon contract requires the register glyph for checked state.
    // The glyph carries its own optical padding, so it is inset to the WinUI tick box.
    let glyph = rect.shrink(rect.width() * 0.18);
    icon_in(
        ui,
        ui.make_persistent_id(("check-glyph", rect.min.x as i32, rect.min.y as i32)),
        glyph,
        Icon::Check,
        color,
    );
}

/// Draws the Fluent indeterminate dash (upstream `E738`, bundled `subtract_16_regular`).
pub fn draw_indeterminate(ui: &Ui, rect: Rect, color: Rgba) {
    let glyph = rect.shrink(rect.width() * 0.18);
    icon_in(
        ui,
        ui.make_persistent_id(("indeterminate-glyph", rect.min.x as i32, rect.min.y as i32)),
        glyph,
        Icon::Indeterminate,
        color,
    );
}
