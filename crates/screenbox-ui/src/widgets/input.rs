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
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let error = self.status == InputStatus::Error;
        let width = self.width.unwrap_or_else(|| ui.available_width().min(360.0));

        if let Some(header) = self.header {
            let style = TextRole::Body.style();
            let size = text_size(ui, header, &style, palette.text_primary);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y), Sense::hover());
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
        }

        let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let state = if self.enabled {
            State::of(&frame_response)
        } else {
            State::Disabled
        };
        let colors = control_colors(tokens, Variant::Standard, state, false);
        let corner = CornerRadius::same(tokens.radii.control);
        // The fill goes down before the text edit's child UI, otherwise it would be painted over the
        // glyphs (the child's shapes are appended first). The border and focus underline stay after it.
        ui.painter().rect_filled(outer, corner, colors.fill.to_color32());

        // The text edit is built first so the frame can follow focus.
        let edit_rect = outer.shrink2(Vec2::new(10.0, 0.0));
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
        let output = TextEdit::singleline(self.text)
            .id(id.with("edit"))
            .frame(egui::Frame::NONE)
            .margin(Margin::symmetric(0, 0))
            .desired_width(edit_rect.width())
            // `min_size` grows the response to the control height, but the text stays at the top
            // unless the alignment is explicit: egui's `TextEdit` widget style is `LEFT_TOP`, so
            // the documented `LEFT_CENTER` singleline default does not apply.
            .align(egui::Align2::LEFT_CENTER)
            .min_size(Vec2::new(edit_rect.width(), height))
            .text_color(text_color.to_color32())
            .hint_text(
                self.placeholder
                    .map(|placeholder| {
                        egui::RichText::new(placeholder).color(palette.text_secondary.to_color32())
                    })
                    .unwrap_or_default(),
            )
            .char_limit(self.char_limit.unwrap_or(usize::MAX))
            .password(self.password)
            .show(&mut child);
        let response = output.response.interact(Sense::click());
        let focused = response.has_focus();
        let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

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

        let name = self.label.or(self.header).or(self.placeholder).unwrap_or("Text");
        let enabled = self.enabled;
        let role = if self.password {
            Role::PasswordInput
        } else {
            Role::TextInput
        };
        let placeholder = self.placeholder.unwrap_or_default();
        let password = self.password;
        let value: &str = if password { "" } else { self.text.as_str() };
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(role, enabled, name);
            info.current_text_value = Some(value.to_owned());
            info.hint_text = Some(placeholder.to_owned());
            info
        });

        if let Some(message) = self.error_text {
            let style = TextRole::Caption.style();
            let size = text_size(ui, message, &style, palette.error);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
            text_at(
                ui,
                id.with("error"),
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                message,
                &style,
                palette.error,
            );
        } else if let Some(description) = self.description {
            let style = TextRole::Caption.style();
            let size = text_size(ui, description, &style, palette.text_secondary);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
            text_at(
                ui,
                id.with("description"),
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                description,
                &style,
                palette.text_secondary,
            );
        }

        TextBoxResponse {
            changed: response.changed(),
            submitted,
            response,
        }
    }
}

/// A masked password field (`PasswordBox`).
#[derive(Debug)]
pub struct PasswordBox<'a>(TextBox<'a>);

impl<'a> PasswordBox<'a> {
    /// Creates a masked field.
    pub fn new(id_salt: &'a str, text: &'a mut String) -> Self {
        Self(TextBox::new(id_salt, text).password(true))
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
    /// `true` when the clear button emptied the query.
    pub cleared: bool,
    /// `true` when Enter was pressed.
    pub submitted: bool,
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
}

impl<'a> SearchBox<'a> {
    /// Creates a search box.
    #[must_use]
    pub const fn new(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            placeholder: "Search",
            label: "Search",
            width: None,
            enabled: true,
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

    /// Shows the search box.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, query: &mut String) -> SearchBoxResponse {
        let id = ui.make_persistent_id(("searchbox", self.id_salt));
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let width = self.width.unwrap_or_else(|| ui.available_width().min(320.0));
        let (outer, frame_response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let state = if self.enabled {
            State::of(&frame_response)
        } else {
            State::Disabled
        };
        let colors = control_colors(tokens, Variant::Standard, state, false);
        let corner = CornerRadius::same(tokens.radii.control);

        let clear_width = if query.is_empty() { 0.0 } else { height };
        let edit_rect = Rect::from_min_max(
            egui::pos2(outer.left() + 32.0, outer.top()),
            egui::pos2(outer.right() - clear_width, outer.bottom()),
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
        let output = TextEdit::singleline(query)
            .id(id.with("edit"))
            .frame(egui::Frame::NONE)
            .margin(Margin::symmetric(0, 0))
            .desired_width(edit_rect.width())
            .align(egui::Align2::LEFT_CENTER)
            .min_size(Vec2::new(edit_rect.width(), height))
            .text_color(text_color.to_color32())
            .hint_text(egui::RichText::new(self.placeholder).color(palette.text_secondary.to_color32()))
            .show(&mut child);
        let response = output.response.interact(Sense::click());
        let focused = response.has_focus();
        let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let painter = ui.painter();
        painter.rect_filled(outer, corner, colors.fill.to_color32());
        painter.rect_stroke(
            outer,
            corner,
            Stroke::new(
                1.0,
                if focused { palette.accent } else { colors.border }.to_color32(),
            ),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            egui::pos2(outer.left() + 16.0, outer.center().y),
            Vec2::splat(tokens.layout.icon_size),
        );
        icon_in(
            ui,
            id.with("search-icon"),
            icon_rect,
            Icon::Search,
            if self.enabled {
                palette.text_secondary
            } else {
                palette.text_disabled
            },
        );

        let name = self.label;
        let enabled = self.enabled;
        let placeholder = self.placeholder;
        let value = query.as_str();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::SearchInput, enabled, name);
            info.current_text_value = Some(value.to_owned());
            info.hint_text = Some(placeholder.to_owned());
            info
        });

        let mut cleared = false;
        if !query.is_empty() {
            let clear_rect = Rect::from_min_max(egui::pos2(outer.right() - height, outer.top()), outer.max);
            let (rect, clear_response) = allocate_control(ui, clear_rect.size(), Sense::click(), true);
            let clear_rect = Rect::from_min_size(clear_rect.min, rect.size());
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
                Icon::Clear,
                palette.text_secondary,
            );
            clear_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Clear search"));
            if clear_response.clicked() {
                query.clear();
                cleared = true;
                response.request_focus();
            }
        }

        SearchBoxResponse {
            response,
            cleared,
            submitted,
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
}

impl Suggestion {
    /// Creates a suggestion with just a title.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            detail: None,
        }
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
}

#[derive(Clone, Copy, Debug)]
struct SuggestState {
    highlighted: usize,
    dismissed: bool,
    /// The list was on screen last frame.
    ///
    /// Enter both chooses a suggestion and makes a single-line `TextEdit` surrender focus, so by
    /// the time the choice is handled this frame the box no longer reports focus. Remembering that
    /// the list was open lets Enter choose the highlighted row instead of looking like a submit.
    open: bool,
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
}

impl<'a> AutoSuggestBox<'a> {
    /// Creates an auto-suggest box.
    #[must_use]
    pub const fn new(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            placeholder: "Search",
            label: "Search",
            width: None,
            enabled: true,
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
        let search = SearchBox::new(self.id_salt)
            .placeholder(self.placeholder)
            .label(self.label)
            .width(width)
            .enabled(self.enabled)
            .show(ui, tokens, query);
        let mut outcome = AutoSuggestOutcome {
            changed: search.response.changed(),
            submitted: search.submitted && suggestions.is_empty(),
            ..Default::default()
        };
        if search.cleared {
            outcome.changed = true;
            outcome.submitted = false;
        }
        let focused = search.response.has_focus();
        let mut state = ui.ctx().data_mut(|d| {
            *d.get_temp_mut_or_insert_with(id.with("state"), || SuggestState {
                highlighted: 0,
                dismissed: false,
                open: false,
            })
        });
        if outcome.changed {
            state.highlighted = 0;
            state.dismissed = false;
        }
        // The list stays live for the frame that handles Enter, even though the `TextEdit` has
        // already surrendered focus by then, so a chosen suggestion is still reported.
        let open = (focused || state.open)
            && !query.trim().is_empty()
            && !suggestions.is_empty()
            && !state.dismissed;
        if open {
            let count = suggestions.len();
            state.highlighted = state.highlighted.min(count - 1);
            let (down, up, enter, escape) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if down {
                state.highlighted = (state.highlighted + 1) % count;
            }
            if up {
                state.highlighted = (state.highlighted + count - 1) % count;
            }
            if escape {
                state.dismissed = true;
            } else if enter {
                outcome.chosen = Some(state.highlighted);
            } else {
                outcome.open = true;
            }
        }
        // `open` is only true while the list is drawn, so a dismissed or emptied list stops
        // capturing Enter on the next frame.
        state.open = outcome.open;
        ui.ctx().data_mut(|d| d.insert_temp(id.with("state"), state));

        if outcome.open {
            let palette = tokens.palette;
            let row_height = tokens.layout.control_height_small;
            let anchor = search.response.rect.left_bottom();
            let card = palette.card.composite_over(palette.background).to_color32();
            egui::Area::new(id.with("popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor + Vec2::new(0.0, 4.0))
                .show(ui.ctx(), |ui| {
                    let frame = egui::Frame::NONE
                        .fill(card)
                        .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
                        .corner_radius(CornerRadius::same(tokens.radii.large))
                        .inner_margin(Margin::same(4))
                        .shadow(super::style::shadow(tokens, tokens.elevation.flyout));
                    frame.show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (index, suggestion) in suggestions.iter().enumerate() {
                            let highlighted = index == state.highlighted;
                            let row_id = id.with(("row", index));
                            let (rect, row_response) = allocate_control(
                                ui,
                                Vec2::new(width - 8.0, row_height),
                                Sense::click(),
                                true,
                            );
                            super::style::focus_on_click(&row_response);
                            let fill = if highlighted {
                                palette.control_secondary
                            } else if row_response.hovered() {
                                palette.control
                            } else {
                                Rgba::new(0, 0, 0, 0)
                            };
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(tokens.radii.control),
                                fill.to_color32(),
                            );
                            let style = TextRole::Body.style();
                            text_at(
                                ui,
                                row_id.with("text"),
                                egui::pos2(rect.left() + 12.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &suggestion.text,
                                &style,
                                palette.text_primary,
                            );
                            let label = suggestion.text.as_str();
                            row_response.widget_info(|| {
                                WidgetInfo::selected(Role::ListBoxOption, true, highlighted, label)
                            });
                            if row_response.clicked() {
                                outcome.chosen = Some(index);
                            }
                        }
                    });
                });
        }
        if let Some(index) = outcome.chosen
            && let Some(suggestion) = suggestions.get(index)
        {
            *query = suggestion.text.clone();
            outcome.changed = true;
            outcome.open = false;
            ui.ctx().data_mut(|d| {
                let state = d.get_temp_mut_or_insert_with(id.with("state"), || SuggestState {
                    highlighted: 0,
                    dismissed: false,
                    open: false,
                });
                state.dismissed = false;
            });
        }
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
