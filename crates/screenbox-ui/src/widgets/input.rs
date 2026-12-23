//! Text inputs: `TextBox`, `PasswordBox`, `SearchBox` and `AutoSuggestBox`.
//!
//! Upstream: `Screenbox/Pages/MainPage.xaml` (`AutoSuggestBox` search entry),
//! `Screenbox/Dialogs/LoginDialog.xaml` (`PasswordBox`), `Screenbox/Pages/SettingsPage.xaml` (`TextBox`).
//!
//! Editing is egui's `TextEdit`, which is IME-safe (the platform draws the preedit and committed text
//! arrives as `Event::Ime(ImeEvent::Commit)`), supports selection, clipboard and undo, and reports its
//! value to AccessKit. This module adds the Fluent chrome: header, placeholder, description, error
//! state, focus underline and the accent border.

use egui::{
    CornerRadius, Id, Margin, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo,
    accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::style::{
    ControlSize, State, Variant, allocate_control, control_colors, draw_focus_ring, icon_in, text_at,
    text_size,
};

/// Visual status of a text input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputStatus {
    /// Normal.
    #[default]
    Normal,
    /// The value failed validation.
    Error,
}

/// Outcome of showing a text box.
#[derive(Clone, Debug)]
pub struct TextBoxResponse {
    /// The inner `TextEdit` response (`changed()`, `lost_focus()`, `has_focus()`).
    pub response: Response,
    /// `true` when the value changed this frame.
    pub changed: bool,
    /// `true` when Enter was pressed while the box had focus.
    pub submitted: bool,
}

/// Applies the shared Fluent `TextEdit` configuration to a single-line or multi-line edit.
#[allow(clippy::too_many_arguments)]
fn configure_text_edit<'t>(
    edit: TextEdit<'t>,
    id: Id,
    edit_rect: Rect,
    height: f32,
    align: egui::Align2,
    text_color: egui::Color32,
    hint: egui::RichText,
    char_limit: usize,
    masked: bool,
) -> TextEdit<'t> {
    edit.id(id)
        .frame(egui::Frame::NONE)
        .margin(Margin::symmetric(0, 0))
        .desired_width(edit_rect.width())
        // `min_size` grows the response to the control height, but the text stays at the top unless
        // the alignment is explicit: egui's `TextEdit` widget style is `LEFT_TOP`, so the documented
        // `LEFT_CENTER` singleline default does not apply.
        .align(align)
        .min_size(Vec2::new(edit_rect.width(), height))
        .text_color(text_color)
        .hint_text(hint)
        .char_limit(char_limit)
        .password(masked)
}

/// WinUI `PasswordRevealMode`: how a password field may show its text.
///
/// Upstream `VlcLoginDialog.xaml:20` uses the WinUI default, [`PasswordRevealMode::Peek`]: the eye
/// button (`E7B3`) appears while the field has focus and text, and the value is only legible for as
/// long as the eye is held down. The value is never exposed to AccessKit in any mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PasswordRevealMode {
    /// Show the eye while focused; reveal only while the eye is pressed.
    #[default]
    Peek,
    /// Never draw the eye; the value stays masked.
    Hidden,
    /// Never mask the value.
    Visible,
}

/// A single-line Fluent text box.
///
/// `id_salt` keys the widget state and the cached text, so it must be stable per field.
#[derive(Debug)]
pub struct TextBox<'a> {
    id_salt: &'a str,
    text: &'a mut String,
    header: Option<&'a str>,
    placeholder: Option<&'a str>,
    description: Option<&'a str>,
    status: InputStatus,
    error_text: Option<&'a str>,
    enabled: bool,
    password: bool,
    char_limit: Option<usize>,
    width: Option<f32>,
    label: Option<&'a str>,
    /// `Some` on a `PasswordBox`: draws the WinUI reveal eye and shows the text while it is pressed.
    reveal: Option<PasswordRevealMode>,
    /// Accessible name of the reveal eye (upstream draws it from the template; there is no resw key).
    reveal_label: &'a str,
    /// Multi-line text area (`AcceptsReturn`).
    multiline: bool,
    /// Read-only (selectable/copyable text that cannot be edited), distinct from disabled.
    read_only: bool,
}

impl<'a> TextBox<'a> {
    /// Creates a text box bound to `text`.
    pub fn new(id_salt: &'a str, text: &'a mut String) -> Self {
        Self {
            id_salt,
            text,
            header: None,
            placeholder: None,
            description: None,
            status: InputStatus::Normal,
            error_text: None,
            enabled: true,
            password: false,
            char_limit: None,
            width: None,
            label: None,
            reveal: None,
            reveal_label: "Show password",
            multiline: false,
            read_only: false,
        }
    }

    /// Header label shown above the box.
    #[must_use]
    pub const fn header(mut self, header: &'a str) -> Self {
        self.header = Some(header);
        self
    }

    /// Placeholder shown while the box is empty.
    #[must_use]
    pub const fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = Some(placeholder);
        self
    }

    /// Secondary description shown below the box.
    #[must_use]
    pub const fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }

    /// Accessible name when it differs from the header.
    #[must_use]
    pub const fn label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    /// Marks the box as invalid and shows `message` below it.
    #[must_use]
    pub const fn error(mut self, message: &'a str) -> Self {
        self.status = InputStatus::Error;
        self.error_text = Some(message);
        self
    }

    /// Disables the box.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Masks the text (`PasswordBox`).
    #[must_use]
    pub const fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// Sets how a masked field may reveal its text (`PasswordRevealMode`).
    #[must_use]
    pub const fn reveal_mode(mut self, mode: PasswordRevealMode) -> Self {
        self.reveal = Some(mode);
        self
    }

    /// Accessible name of the reveal eye, so callers can supply localised copy.
    #[must_use]
    pub const fn reveal_label(mut self, label: &'a str) -> Self {
        self.reveal_label = label;
        self
    }

    /// Makes the box a multi-line text area.
    #[must_use]
    pub const fn multiline(mut self, multiline: bool) -> Self {
        self.multiline = multiline;
        self
    }

    /// Makes the box read-only: the text is selectable and copyable but cannot be edited (a
    /// distinct state from disabled).
    #[must_use]
    pub const fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Limits the number of characters.
    #[must_use]
    pub const fn char_limit(mut self, limit: usize) -> Self {
        self.char_limit = Some(limit);
        self
    }

    /// Sets a fixed width; otherwise the box fills the available width up to 360 pt.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows the text box.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> TextBoxResponse {
        let id = ui.make_persistent_id(("textbox", self.id_salt));
        // Remember that Escape was handled by a focused text field this frame, so global page
        // accelerators (SelectionBar's clear-selection) do not also react to the same key. egui
        // clears focus in `begin_pass` for Escape, so the field's focus from the previous frame is
        // tracked in temp data.
        let edit_id = id.with("edit");
        let focus_key = egui::Id::unique("text-input-focus");
        let prev_text_focus = ui
            .ctx()
            .data(|data| data.get_temp::<Option<egui::Id>>(focus_key))
            .flatten();
        let was_focused = ui.memory(|memory| memory.has_focus(edit_id)) || prev_text_focus == Some(edit_id);
        if was_focused && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            let time = ui.input(|input| input.time);
            ui.ctx()
                .data_mut(|data| data.insert_temp(egui::Id::unique("text-input-escape"), time));
        }
        let palette = tokens.palette;
        let height = if self.multiline {
            tokens.layout.control_height_small * 2.0 + 8.0
        } else {
            tokens.layout.control_height_small
        };
        let error = self.status == InputStatus::Error;
        let width = self.width.unwrap_or_else(|| ui.available_width().min(360.0));

        let header_response = self.header.map(|header| {
            let style = TextRole::Body.style();
            let size = text_size(ui, header, &style, palette.text_primary);
            let (rect, header_response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
            header_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, header));
            text_at(
                ui,
                id.with("header"),
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                header,
                &style,
                palette.text_primary,
            );
            ui.add_space(2.0);
            header_response
        });

        let (outer, _frame_response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        // The text edit child covers the frame, so it is the topmost widget at the pointer and the
        // frame response never reports hover. Test the rect before the child exists instead.
        let state = if !self.enabled {
            State::Disabled
        } else if ui.rect_contains_pointer(outer) {
            State::Hover
        } else {
            State::Rest
        };
        let colors = control_colors(tokens, Variant::Standard, state, false);
        let corner = CornerRadius::same(tokens.radii.control);
        // The fill goes down before the text edit's child UI, otherwise it would be painted over the
        // glyphs (the child's shapes are appended first). The border and focus underline stay after it.
        ui.painter().rect_filled(outer, corner, colors.fill.to_color32());

        // The reveal eye (WinUI `PasswordRevealMode=Peek`): it occupies the trailing slot and is
        // only on screen while the field has focus and something to reveal.
        let mode = self.reveal.unwrap_or(PasswordRevealMode::Hidden);
        let masked = self.password && mode != PasswordRevealMode::Visible;
        // The plan's contract: the eye appears "while focused/typing". Focus is the trigger (typing
        // implies focus), so an unfocused field shows no eye even when it already holds a value.
        let focused_now = ui.memory(|memory| memory.has_focus(id.with("edit")));
        let eye_visible = self.enabled && masked && mode == PasswordRevealMode::Peek && focused_now;
        let eye_width = if eye_visible { height } else { 0.0 };
        let eye_rect = Rect::from_min_max(
            egui::pos2(outer.right() - height, outer.top()),
            outer.right_bottom(),
        );
        // `Peek` unmasks only while the eye is held down. The press is read from the pointer before
        // the text edit is built, because the edit has to be masked or unmasked in this same frame.
        let revealed = eye_visible
            && ui.input(|input| {
                input.pointer.primary_down()
                    && input
                        .pointer
                        .press_origin()
                        .is_some_and(|origin| eye_rect.contains(origin))
            });
        let masked = masked && !revealed;
        // The text edit is built first so the frame can follow focus.
        let edit_rect = Rect::from_min_max(
            egui::pos2(outer.left() + 10.0, outer.top()),
            egui::pos2(outer.right() - 10.0 - eye_width, outer.bottom()),
        );
        let text_color = if self.enabled {
            palette.text_primary
        } else {
            palette.text_disabled
        };
        let builder = if self.enabled {
            egui::UiBuilder::new().max_rect(edit_rect).id_salt(id)
        } else {
            egui::UiBuilder::new().max_rect(edit_rect).id_salt(id).disabled()
        };
        let mut child = ui.new_child(builder);
        let hint = self
            .placeholder
            .map(|placeholder| egui::RichText::new(placeholder).color(palette.text_secondary.to_color32()))
            .unwrap_or_default();
        let char_limit = self.char_limit.unwrap_or(usize::MAX);
        let align = if self.multiline {
            egui::Align2::LEFT_TOP
        } else {
            egui::Align2::LEFT_CENTER
        };
        let output = if self.read_only {
            // An immutable `&str` buffer makes egui treat the field as read-only: selectable and
            // copyable, with AccessKit `read_only` set, but not editable.
            let mut buffer: &str = self.text.as_str();
            let edit = if self.multiline {
                TextEdit::multiline(&mut buffer)
            } else {
                TextEdit::singleline(&mut buffer)
            };
            configure_text_edit(
                edit,
                id.with("edit"),
                edit_rect,
                height,
                align,
                text_color.to_color32(),
                hint,
                char_limit,
                masked,
            )
            .show(&mut child)
        } else {
            let edit = if self.multiline {
                TextEdit::multiline(self.text)
            } else {
                TextEdit::singleline(self.text)
            };
            configure_text_edit(
                edit,
                id.with("edit"),
                edit_rect,
                height,
                align,
                text_color.to_color32(),
                hint,
                char_limit,
                masked,
            )
            .show(&mut child)
        };
        // `Response::interact` rebuilds the response from the widget rect and therefore drops the
        // per-frame flags, so the edit's own `changed`/`lost_focus` are read before extending the
        // hit area to the whole control.
        let changed = output.response.changed();
        let lost_focus = output.response.lost_focus();
        let response = output.response.interact(Sense::click());
        let focused = response.has_focus();
        let submitted = lost_focus && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let painter = ui.painter();
        let border = if error {
            palette.error
        } else if focused {
            palette.accent
        } else {
            colors.border
        };
        painter.rect_stroke(
            outer,
            corner,
            Stroke::new(1.0, border.to_color32()),
            StrokeKind::Inside,
        );
        if focused && !error {
            // Fluent draws a 2 pt accent underline along the bottom edge of a focused TextBox.
            let y = outer.bottom() - 1.0;
            painter.line_segment(
                [
                    egui::pos2(outer.left() + 1.0, y),
                    egui::pos2(outer.right() - 1.0, y),
                ],
                Stroke::new(2.0, palette.accent.to_color32()),
            );
        }
        if focused && error {
            draw_focus_ring(ui.painter(), outer, tokens);
        }

        if eye_visible {
            // The reveal button is not a tab stop in the WinUI template (`IsTabStop="False"`), so it
            // senses clicks without joining the focus order; it never reports the password value.
            let eye_id = id.with("reveal");
            let eye_response = ui.interact(eye_rect, eye_id, Sense::CLICK);
            let eye_tint = if !self.enabled {
                palette.text_disabled
            } else if revealed || eye_response.is_pointer_button_down_on() || eye_response.hovered() {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            if eye_response.hovered() {
                ui.painter().rect_filled(
                    eye_rect.shrink(2.0),
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                eye_id.with("glyph"),
                Rect::from_center_size(eye_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::PasswordReveal,
                eye_tint,
            );
            let label = self.reveal_label;
            eye_response.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, label));
        }

        let name = self.label.or(self.header).or(self.placeholder).unwrap_or("Text");
        let enabled = self.enabled;
        let role = if self.password {
            Role::PasswordInput
        } else if self.multiline {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        let placeholder = self.placeholder.unwrap_or_default();
        let password = self.password;
        // A password field never reports its characters, revealed or not.
        let value: &str = if password { "" } else { self.text.as_str() };
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(role, enabled, name);
            info.current_text_value = Some(value.to_owned());
            info.hint_text = Some(placeholder.to_owned());
            info
        });
        if error {
            // P-015: the invalid state is announced to assistive tech, not only painted in red.
            response.ctx.accesskit_node_builder(response.id, |node| {
                node.set_invalid(egui::accesskit::Invalid::True);
            });
        }

        // The header labels the field and the description (or the error message) describes it,
        // the way WinUI links `Header` and `Description` to the control for screen readers.
        if let Some(header) = header_response {
            associate_label(&header, &response);
        }
        if let Some(message) = self.error_text {
            let style = TextRole::Caption.style();
            let size = text_size(ui, message, &style, palette.error);
            let (rect, message_response) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
            message_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, message));
            text_at(
                ui,
                id.with("error"),
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                message,
                &style,
                palette.error,
            );
            associate_description(&message_response, &response);
        } else if let Some(description) = self.description {
            let style = TextRole::Caption.style();
            let size = text_size(ui, description, &style, palette.text_secondary);
            let (rect, description_response) =
                ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
            description_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, description));
            text_at(
                ui,
                id.with("description"),
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                description,
                &style,
                palette.text_secondary,
            );
            associate_description(&description_response, &response);
        }

        ui.ctx().data_mut(|data| {
            if focused {
                data.insert_temp(focus_key, Some(edit_id));
            } else if prev_text_focus == Some(edit_id) {
                data.insert_temp(focus_key, None::<egui::Id>);
            }
        });
        TextBoxResponse {
            changed,
            submitted,
            response,
        }
    }
}

/// A masked password field (`PasswordBox`).
#[derive(Debug)]
pub struct PasswordBox<'a>(TextBox<'a>);

impl<'a> PasswordBox<'a> {
    /// Creates a masked field with WinUI's default [`PasswordRevealMode::Peek`] eye.
    pub fn new(id_salt: &'a str, text: &'a mut String) -> Self {
        Self(
            TextBox::new(id_salt, text)
                .password(true)
                .reveal_mode(PasswordRevealMode::Peek),
        )
    }

    /// Sets the reveal mode (`Peek` default, `Hidden`, or always `Visible`).
    #[must_use]
    pub const fn reveal(mut self, mode: PasswordRevealMode) -> Self {
        self.0 = self.0.reveal_mode(mode);
        self
    }

    /// Accessible name of the reveal eye.
    #[must_use]
    pub const fn reveal_label(mut self, label: &'a str) -> Self {
        self.0 = self.0.reveal_label(label);
        self
    }

    /// Secondary description shown below the field.
    #[must_use]
    pub const fn description(mut self, description: &'a str) -> Self {
        self.0 = self.0.description(description);
        self
    }

    /// Accessible name when it differs from the header.
    #[must_use]
    pub const fn label(mut self, label: &'a str) -> Self {
        self.0 = self.0.label(label);
        self
    }

    /// Disables the field (and its reveal eye).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.0 = self.0.enabled(enabled);
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.0 = self.0.width(width);
        self
    }

    /// Header label shown above the field.
    #[must_use]
    pub const fn header(mut self, header: &'a str) -> Self {
        self.0 = self.0.header(header);
        self
    }

    /// Placeholder text.
    #[must_use]
    pub const fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.0 = self.0.placeholder(placeholder);
        self
    }

    /// Shows the field.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> TextBoxResponse {
        self.0.show(ui, tokens)
    }
}

/// Outcome of showing a [`SearchBox`].
#[derive(Clone, Debug)]
pub struct SearchBoxResponse {
    /// Inner text edit response.
    pub response: Response,
    /// `true` when the query changed this frame.
    pub changed: bool,
    /// `true` when the clear button emptied the query.
    pub cleared: bool,
    /// `true` when Enter was pressed.
    pub submitted: bool,
    /// The whole control rect (fill, border and its inline buttons), for anchoring a popup and
    /// hit-testing presses against the field rather than only its text area.
    pub frame_rect: Rect,
}

/// A search entry: leading search glyph, placeholder and a clear button while non-empty.
///
/// This is the shell search box (`MainPage.xaml` `AutoSuggestBox`); [`AutoSuggestBox`] adds the
/// suggestion list on top of it.
#[derive(Debug)]
pub struct SearchBox<'a> {
    id_salt: &'a str,
    placeholder: &'a str,
    label: &'a str,
    width: Option<f32>,
    enabled: bool,
    escape_captured: bool,
}

impl<'a> SearchBox<'a> {
    /// Creates a search box (the default placeholder/label come from the i18n table).
    #[must_use]
    pub fn new(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            placeholder: screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
            label: screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
            width: None,
            enabled: true,
            escape_captured: false,
        }
    }

    /// Placeholder shown while empty.
    #[must_use]
    pub const fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Accessible name.
    #[must_use]
    pub const fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the box.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keeps Escape for the owner of the box instead of letting it surrender focus.
    ///
    /// [`AutoSuggestBox`] uses this while its suggestion list is open, so Escape closes the list
    /// and leaves the caret in the box (WinUI `AutoSuggestBox` behaviour) rather than blurring it.
    #[must_use]
    pub const fn capture_escape(mut self, capture: bool) -> Self {
        self.escape_captured = capture;
        self
    }

    /// Shows the search box with explicit display text while still reporting edits through the
    /// response; the caller syncs the bound query when `changed`/`cleared` is set.
    pub fn show_with_text(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        query: &mut String,
        display: &mut String,
    ) -> SearchBoxResponse {
        self.show_inner(ui, tokens, query, Some(display))
    }

    /// Shows the search box.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, query: &mut String) -> SearchBoxResponse {
        self.show_inner(ui, tokens, query, None)
    }

    fn show_inner(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        query: &mut String,
        mut display: Option<&mut String>,
    ) -> SearchBoxResponse {
        let id = ui.make_persistent_id(("searchbox", self.id_salt));
        let edit_id = id.with("edit");
        let focus_key = egui::Id::unique("text-input-focus");
        let prev_text_focus = ui
            .ctx()
            .data(|data| data.get_temp::<Option<egui::Id>>(focus_key))
            .flatten();
        let was_focused = ui.memory(|memory| memory.has_focus(edit_id)) || prev_text_focus == Some(edit_id);
        if was_focused && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            let time = ui.input(|input| input.time);
            ui.ctx()
                .data_mut(|data| data.insert_temp(egui::Id::unique("text-input-escape"), time));
        }
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let width = self.width.unwrap_or_else(|| ui.available_width().min(320.0));
        let (outer, _frame_response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        // The text edit child covers the frame, so it is the topmost widget at the pointer and the
        // frame response never reports hover. Test the rect before the child exists instead.
        let state = if !self.enabled {
            State::Disabled
        } else if ui.rect_contains_pointer(outer) {
            State::Hover
        } else {
            State::Rest
        };
        let colors = control_colors(tokens, Variant::Standard, state, false);
        let corner = CornerRadius::same(tokens.radii.control);
        // The fill goes down before the text edit's child UI: the child's shapes are appended after
        // this one, so painting the fill later would wash the glyphs out with a translucent overlay
        // (the light-theme control fill is white at 70 %). The border stays after the text.
        ui.painter().rect_filled(outer, corner, colors.fill.to_color32());

        // Upstream WinUI `AutoSuggestBox` layout (the Screenbox pane search): the text/placeholder
        // starts at the leading edge and the magnifier query icon sits at the trailing edge. A
        // clear button, when there is text, sits immediately to the left of the query icon.
        let has_text = !display
            .as_deref()
            .map_or(query.is_empty(), |text| text.is_empty());
        let clear_width = if has_text { height } else { 0.0 };
        let trailing = height + clear_width;
        let edit_rect = Rect::from_min_max(
            egui::pos2(outer.left() + 12.0, outer.top()),
            egui::pos2(outer.right() - trailing, outer.bottom()),
        );
        let text_color = if self.enabled {
            palette.text_primary
        } else {
            palette.text_disabled
        };
        let builder = if self.enabled {
            egui::UiBuilder::new().max_rect(edit_rect).id_salt(id)
        } else {
            egui::UiBuilder::new().max_rect(edit_rect).id_salt(id).disabled()
        };
        let mut child = ui.new_child(builder);
        // Arrow keys always belong to the caret; Escape belongs to the caret only when the owner
        // of the box asked for it (the `AutoSuggestBox` list is open).
        let event_filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: self.escape_captured,
            tab: false,
        };
        let output = {
            let target: &mut String = match display.as_deref_mut() {
                Some(text) => text,
                None => query,
            };
            TextEdit::singleline(target)
                .id(id.with("edit"))
                .frame(egui::Frame::NONE)
                .margin(Margin::symmetric(0, 0))
                .desired_width(edit_rect.width())
                .align(egui::Align2::LEFT_CENTER)
                .event_filter(event_filter)
                .min_size(Vec2::new(edit_rect.width(), height))
                .text_color(text_color.to_color32())
                .hint_text(egui::RichText::new(self.placeholder).color(palette.text_secondary.to_color32()))
                .show(&mut child)
        };
        // `Response::interact` rebuilds the response and drops the frame's flags; read them first.
        let changed = output.response.changed();
        let lost_focus = output.response.lost_focus();
        let response = output.response.interact(Sense::click());
        let focused = response.has_focus();
        let mut submitted = lost_focus && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let painter = ui.painter();
        painter.rect_stroke(
            outer,
            corner,
            Stroke::new(
                1.0,
                if focused { palette.accent } else { colors.border }.to_color32(),
            ),
            StrokeKind::Inside,
        );
        let name = self.label;
        let enabled = self.enabled;
        let placeholder = self.placeholder;
        let value = display.as_deref().map_or_else(|| query.clone(), Clone::clone);
        let value_for_info = value.clone();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::SearchInput, enabled, name);
            info.current_text_value = Some(value_for_info.clone());
            info.hint_text = Some(placeholder.to_owned());
            info
        });

        // The query icon (upstream `AutoSuggestBox.QueryIcon="Find"`): a clickable QueryButton that
        // raises QuerySubmitted with the typed query (WinUI AutoSuggestBox template).
        let query_rect = Rect::from_min_max(egui::pos2(outer.right() - height, outer.top()), outer.max);
        let query_button = ui.interact(query_rect, id.with("query-button"), Sense::click());
        if query_button.hovered() && self.enabled {
            ui.painter().rect_filled(
                query_rect.shrink(2.0),
                CornerRadius::same(tokens.radii.control),
                palette.control.to_color32(),
            );
        }
        icon_in(
            ui,
            id.with("search-icon"),
            Rect::from_center_size(query_rect.center(), Vec2::splat(tokens.layout.icon_size)),
            Icon::Search,
            if self.enabled {
                palette.text_secondary
            } else {
                palette.text_disabled
            },
        );
        query_button.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                enabled,
                screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
            )
        });
        if query_button.clicked() && self.enabled {
            submitted = true;
        }

        let mut cleared = false;
        if has_text {
            let clear_rect = Rect::from_min_max(
                egui::pos2(outer.right() - height - clear_width, outer.top()),
                egui::pos2(outer.right() - height, outer.bottom()),
            );
            // The clear button is drawn over the text edit, so it must be allocated after it and
            // sized to its own rect; allocating with the ui's current cursor would put it below.
            let clear_response = ui.allocate_rect(clear_rect, Sense::click());
            let hovered = clear_response.hovered();
            if hovered {
                ui.painter().rect_filled(
                    clear_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                id.with("clear-icon"),
                Rect::from_center_size(clear_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                // Upstream's `AutoSuggestBox` clear button is the standard Cancel glyph (`E711`).
                Icon::Cancel,
                palette.text_secondary,
            );
            clear_response.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    screenbox_i18n::lookup(screenbox_i18n::Key::Clear),
                )
            });
            if clear_response.clicked() {
                if let Some(text) = display.as_mut() {
                    text.clear();
                }
                query.clear();
                cleared = true;
                response.request_focus();
            }
        }

        ui.ctx().data_mut(|data| {
            if focused {
                data.insert_temp(focus_key, Some(edit_id));
            } else if prev_text_focus == Some(edit_id) {
                data.insert_temp(focus_key, None::<egui::Id>);
            }
        });
        SearchBoxResponse {
            response,
            changed,
            cleared,
            submitted,
            frame_rect: outer,
        }
    }
}

/// One entry in an [`AutoSuggestBox`] suggestion list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// Display text; also the text inserted when chosen.
    pub text: String,
    /// Optional secondary line.
    pub detail: Option<String>,
    /// Leading 16 pt glyph (upstream `GlyphConverter.ToSearchSuggestionGlyph`).
    pub icon: Option<Icon>,
    /// Row accessible name when it differs from the display text (upstream
    /// `ItemLabelHelper.FormatAccessibleSearchSuggestionName`, e.g. `Song Sintel`).
    pub accessible_name: Option<String>,
}

impl Suggestion {
    /// Creates a suggestion with just a title.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            detail: None,
            icon: None,
            accessible_name: None,
        }
    }

    /// Sets the accessible name announced for the row (e.g. `Album Abbey Road`).
    #[must_use]
    pub fn accessible_name(mut self, name: impl Into<String>) -> Self {
        self.accessible_name = Some(name.into());
        self
    }

    /// Adds the leading suggestion glyph.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a secondary line.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Outcome of an [`AutoSuggestBox`] frame.
#[derive(Clone, Debug, Default)]
pub struct AutoSuggestOutcome {
    /// Index of the suggestion chosen this frame, if any.
    pub chosen: Option<usize>,
    /// `true` when the query was submitted (Enter with no open suggestion list).
    pub submitted: bool,
    /// `true` when the query changed.
    pub changed: bool,
    /// Whether the suggestion list is open.
    pub open: bool,
    /// Index of the highlighted row while the list is open (Up/Down preview).
    pub highlighted: Option<usize>,
    /// `true` when the "No results" empty-template row was chosen (upstream sends the query-submit
    /// clear/close path without navigating).
    pub empty_chosen: bool,
}

#[derive(Clone, Debug, Default)]
struct SuggestState {
    highlighted: usize,
    dismissed: bool,
    /// Text previewed in the box while the list is open (Up/Down `SuggestionChosen` updates the
    /// text box without mutating the caller's search query).
    preview: Option<String>,
    /// The list was on screen last frame.
    ///
    /// Enter both chooses a suggestion and makes a single-line `TextEdit` surrender focus, so by
    /// the time the choice is handled this frame the box no longer reports focus. Remembering that
    /// the list was open lets Enter choose the highlighted row instead of looking like a submit.
    open: bool,
}

/// Indices of `suggestions` whose text contains `query` (case-insensitive), in original order.
///
/// Upstream `SearchService.SearchLocalLibrary` matches with `IndexOf(query, OrdinalIgnoreCase)`
/// and feeds the filtered list to the `AutoSuggestBox`; callers that own the suggestion source use
/// this helper so typing a non-matching query does not keep stale suggestions in the popup. An
/// empty query returns every suggestion.
#[must_use]
pub fn matching_suggestions(query: &str, suggestions: &[Suggestion]) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return (0..suggestions.len()).collect();
    }
    suggestions
        .iter()
        .enumerate()
        .filter(|(_, suggestion)| suggestion.text.to_lowercase().contains(&needle))
        .map(|(index, _)| index)
        .collect()
}

/// `AutoSuggestBox`: a [`SearchBox`] plus a keyboard-navigable suggestion list.
///
/// Up/Down move the highlight, Enter chooses, Esc closes. The caller owns the query and the
/// suggestions; the highlight and open state are keyed by `id_salt`.
#[derive(Debug)]
pub struct AutoSuggestBox<'a> {
    id_salt: &'a str,
    placeholder: &'a str,
    label: &'a str,
    width: Option<f32>,
    enabled: bool,
    /// `SearchNoResults(text)` template: `{0}` is replaced by the current query.
    empty_template: Option<&'a str>,
    /// Request keyboard focus on the text edit this frame (the pane's Ctrl+F accelerator).
    focus: bool,
}

impl<'a> AutoSuggestBox<'a> {
    /// Creates an auto-suggest box (the default placeholder/label come from the i18n table).
    #[must_use]
    pub fn new(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            placeholder: screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
            label: screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
            width: None,
            enabled: true,
            empty_template: None,
            focus: false,
        }
    }

    /// Requests keyboard focus for the input on this frame (e.g. the pane's Ctrl+F shortcut).
    #[must_use]
    pub const fn focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }

    /// Sets the empty template shown when a non-empty query has no suggestions.
    ///
    /// Upstream binds `SearchNoResults` — `No results for "{0}"` — through the suggestion template
    /// selector's `EmptyTemplate`; `{0}` is replaced by the query. Without a template the list
    /// simply stays closed when there is nothing to suggest.
    #[must_use]
    pub const fn empty_template(mut self, template: &'a str) -> Self {
        self.empty_template = Some(template);
        self
    }

    /// Placeholder shown while empty.
    #[must_use]
    pub const fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Accessible name.
    #[must_use]
    pub const fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the box.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the box and its suggestion list.
    pub fn show(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        query: &mut String,
        suggestions: &[Suggestion],
    ) -> AutoSuggestOutcome {
        let id = ui.make_persistent_id(("autosuggest", self.id_salt));
        let width = self.width.unwrap_or_else(|| ui.available_width().min(320.0));
        let mut state = ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_insert_with(id.with("state"), SuggestState::default)
                .clone()
        });
        let mut display = state.preview.clone().unwrap_or_else(|| query.clone());
        let search = SearchBox::new(self.id_salt)
            .placeholder(self.placeholder)
            .label(self.label)
            .width(width)
            .enabled(self.enabled)
            .capture_escape(true)
            .show_with_text(ui, tokens, query, &mut display);
        if search.changed && !search.cleared {
            *query = display;
        }
        if self.focus && self.enabled {
            search.response.request_focus();
        }
        let mut outcome = AutoSuggestOutcome {
            changed: search.changed || search.cleared,
            // Enter on the closed list (or the trailing query icon) submits the typed query; when
            // a suggestion is chosen the same frame, the chosen branch below clears this.
            submitted: search.submitted,
            ..Default::default()
        };
        if search.cleared {
            outcome.submitted = false;
            query.clear();
        }
        let focused = search.response.has_focus();
        if outcome.changed {
            // A new query reopens a dismissed list and restarts the highlight, so typing after
            // Escape or after choosing a row brings the suggestions back.
            state.preview = None;
            state.highlighted = 0;
            state.dismissed = false;
        }
        // The list stays live for the frame that handles Enter, even though the `TextEdit` has
        // already surrendered focus by then, so a chosen suggestion is still reported.
        let has_query = !query.trim().is_empty();
        // With an empty template the list opens even with nothing to suggest, so the user sees
        // `No results for "x"`; without one it stays closed, as a WinUI `AutoSuggestBox` with no
        // `EmptyTemplate` does.
        // A changed query's suggestions arrive next frame: do not show the empty template for the
        // stale list on the edit frame (prevents a one-frame "No results" flash).
        let mut open = self.enabled
            && (focused || state.open)
            && has_query
            && (!suggestions.is_empty() || (self.empty_template.is_some() && !outcome.changed))
            && !state.dismissed;
        if !open {
            state.preview = None;
        }
        let mut closed_by_escape = false;
        if open {
            let count = suggestions.len();
            if count > 0 {
                state.highlighted = state.highlighted.min(count - 1);
            }
            let (down, up, enter, escape) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if count > 0 {
                if down {
                    state.highlighted = (state.highlighted + 1) % count;
                }
                if up {
                    state.highlighted = (state.highlighted + count - 1) % count;
                }
                if down || up {
                    // Upstream `SuggestionChosen` previews the highlighted text in the box without
                    // mutating the caller's search query.
                    state.preview = suggestions
                        .get(state.highlighted)
                        .map(|suggestion| suggestion.text.clone());
                    ui.ctx().request_repaint();
                }
            }
            if escape {
                // Escape closes the list first and leaves the caret in the box (WinUI).
                state.dismissed = true;
                state.preview = None;
                open = false;
                closed_by_escape = true;
            } else if enter && count > 0 {
                outcome.chosen = Some(state.highlighted);
                state.preview = None;
                open = false;
            } else if enter && count == 0 && self.empty_template.is_some() {
                // Choosing the upstream `SearchSuggestionType.None` row clears and closes without
                // navigating (MainPageViewModel.SelectSuggestion returns null).
                outcome.empty_chosen = true;
                outcome.submitted = false;
                state.dismissed = true;
                open = false;
            }
        }

        if open {
            let palette = tokens.palette;
            let row_height = tokens.layout.control_height_small;
            let count = suggestions.len();
            // Card height: 4 pt inner margins plus the rows and the 2 pt gaps between them. With no
            // suggestions the single "no results" row takes one row's height.
            let rows = count.max(1);
            let popup_size = Vec2::new(
                width,
                rows as f32 * row_height + rows.saturating_sub(1) as f32 * 2.0 + 8.0,
            );
            let screen = ui.ctx().content_rect();
            let field = search.frame_rect;
            let below = field.left_bottom() + Vec2::new(0.0, 4.0);
            let above = field.left_top() - Vec2::new(0.0, popup_size.y + 4.0);
            let room_below = screen.bottom() - below.y;
            let room_above = field.top() - screen.top();
            // Flip above the box when the list would run past the bottom edge and the space above
            // is larger, the way a WinUI `AutoSuggestBox` repositions its list.
            let flip = room_below < popup_size.y && room_above > room_below;
            let pos = if flip { above } else { below };
            let popup_rect = Rect::from_min_size(pos, popup_size);
            // A press anywhere outside the box and its list is a light dismiss.
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let pressed_outside = ui.input(|i| i.pointer.any_pressed())
                && pointer.is_some_and(|p| !field.contains(p) && !popup_rect.contains(p));
            if pressed_outside {
                // Light dismiss: the list closes and focus returns to the input (P-028).
                state.dismissed = true;
                state.preview = None;
                open = false;
                search.response.request_focus();
            } else {
                let card = palette.card.composite_over(palette.background).to_color32();
                egui::Area::new(id.with("popup"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(pos)
                    .show(ui.ctx(), |ui| {
                        let frame = egui::Frame::NONE
                            .fill(card)
                            .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
                            .corner_radius(CornerRadius::same(tokens.radii.large))
                            .inner_margin(Margin::same(4))
                            .shadow(super::style::shadow(tokens, tokens.elevation.flyout));
                        frame.show(ui, |ui| {
                            ui.set_width(width - 8.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if suggestions.is_empty() {
                                // Empty template (`SearchNoResults`): a real selectable row (the
                                // upstream `SearchSuggestionType.None` item) with hover/selection.
                                let template = self.empty_template.unwrap_or_default();
                                let message = template.replace("{0}", query.trim());
                                let (rect, message_response) = allocate_control(
                                    ui,
                                    Vec2::new(ui.available_width(), row_height),
                                    Sense::click(),
                                    true,
                                );
                                if message_response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(tokens.radii.control),
                                        super::style::subtle_fill(tokens).to_color32(),
                                    );
                                }
                                text_at(
                                    ui,
                                    id.with("empty"),
                                    egui::pos2(rect.left() + 12.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &message,
                                    &TextRole::Body.style(),
                                    palette.text_secondary,
                                );
                                message_response
                                    .widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, &message));
                                if message_response.clicked() {
                                    outcome.empty_chosen = true;
                                    outcome.submitted = false;
                                    state.dismissed = true;
                                }
                            }
                            for (index, suggestion) in suggestions.iter().enumerate() {
                                let highlighted = index == state.highlighted;
                                let row_id = id.with(("row", index));
                                let (rect, row_response) = allocate_control(
                                    ui,
                                    Vec2::new(ui.available_width(), row_height),
                                    Sense::click(),
                                    true,
                                );
                                let fill = if highlighted {
                                    super::style::subtle_fill_selected(tokens)
                                } else if row_response.hovered() {
                                    super::style::subtle_fill(tokens)
                                } else {
                                    Rgba::new(0, 0, 0, 0)
                                };
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(tokens.radii.control),
                                    fill.to_color32(),
                                );
                                let style = TextRole::Body.style();
                                // Upstream item template: a 16 pt glyph then the text, 8 pt apart.
                                let mut text_x = rect.left() + 12.0;
                                if let Some(icon) = suggestion.icon {
                                    let icon_rect = Rect::from_center_size(
                                        egui::pos2(text_x + 8.0, rect.center().y),
                                        Vec2::splat(tokens.layout.icon_size),
                                    );
                                    icon_in(ui, row_id.with("icon"), icon_rect, icon, palette.text_secondary);
                                    text_x += tokens.layout.icon_size + 8.0;
                                }
                                text_at(
                                    ui,
                                    row_id.with("text"),
                                    egui::pos2(text_x, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &suggestion.text,
                                    &style,
                                    palette.text_primary,
                                );
                                let label = suggestion
                                    .accessible_name
                                    .as_deref()
                                    .unwrap_or(suggestion.text.as_str());
                                let set_size = count;
                                let position = index + 1;
                                row_response
                                    .widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, label));
                                row_response.ctx.accesskit_node_builder(row_response.id, |node| {
                                    // A screen reader announces where the row sits in the list.
                                    node.set_position_in_set(position);
                                    node.set_size_of_set(set_size);
                                    if let Some(icon) = suggestion.icon {
                                        // `GlyphConverter.ToSearchSuggestionGlyph(Type)` in upstream
                                        // puts the category in the accessible name; the icon here
                                        // is its visual stand-in, so expose it as a description
                                        // unless the caller supplied the formatted accessible name.
                                        if suggestion.accessible_name.is_none() {
                                            node.set_description(icon.upstream().to_string());
                                        }
                                    }
                                });
                                super::style::mark_selected(&row_response, highlighted);
                                if row_response.clicked() {
                                    outcome.chosen = Some(index);
                                }
                            }
                        });
                    });
            }
        }
        if let Some(index) = outcome.chosen
            && let Some(suggestion) = suggestions.get(index)
        {
            *query = suggestion.text.clone();
            outcome.changed = true;
            outcome.submitted = false;
            // Choosing closes the list and keeps it closed until the query changes again. The box
            // keeps focus so typing continues without a second click (WinUI
            // `UpdateTextOnSelect="False"` with the text set directly).
            state.dismissed = true;
            state.highlighted = 0;
            state.preview = None;
            open = false;
            search.response.request_focus();
        }
        if outcome.empty_chosen {
            state.preview = None;
            open = false;
        }
        // P-028: with the list already closed, Escape is not captured — it surrenders focus (the
        // WinUI AutoSuggestBox leaves focus handling to the owner when there is no list to close).
        if !open
            && !closed_by_escape
            && search.response.has_focus()
            && ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            search.response.surrender_focus();
        }
        outcome.open = open;
        outcome.highlighted = if open && !suggestions.is_empty() {
            Some(state.highlighted.min(suggestions.len() - 1))
        } else {
            None
        };
        // `open` is only true while the list is drawn, so a dismissed or emptied list stops
        // capturing Enter on the next frame.
        state.open = open;
        ui.ctx().data_mut(|d| d.insert_temp(id.with("state"), state));
        outcome
    }
}

/// The border colour of an input in a given status (exposed for tests and custom inputs).
#[must_use]
pub fn input_border(tokens: &ThemeTokens, status: InputStatus, focused: bool) -> Rgba {
    if status == InputStatus::Error {
        tokens.palette.error
    } else if focused {
        tokens.palette.accent
    } else {
        tokens.palette.stroke
    }
}

/// Associates a visible label response with a control so screen readers announce the pair.
pub fn associate_label(label: &Response, control: &Response) {
    let node_id = label.id.accesskit_id();
    control.ctx.accesskit_node_builder(control.id, |node| {
        node.clear_label();
        node.push_labelled_by(node_id);
    });
}

/// Associates a visible description response with a control (`described_by`), so a screen reader
/// reads the help or error text after the control's name.
pub fn associate_description(description: &Response, control: &Response) {
    let node_id = description.id.accesskit_id();
    control.ctx.accesskit_node_builder(control.id, |node| {
        node.push_described_by(node_id);
    });
}

/// Default text-box width for an available width, shared with the gallery.
#[must_use]
pub fn default_width(available: f32) -> f32 {
    available.min(360.0)
}

/// Marks a [`ControlSize`] as used by callers that size an input from a button tier.
#[must_use]
pub fn input_height(size: ControlSize, tokens: &ThemeTokens) -> f32 {
    size.height(tokens)
}

#[allow(dead_code)]
fn _id_typecheck(_: Id, _: Rect) {}
