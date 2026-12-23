//! Overlays: `ContentDialog`, `Flyout` and the dialog host.
//!
//! Upstream: `Screenbox/Dialogs/*` (14 files: properties, set-options, playlist name, login,
//! confirmations) and `Screenbox/Flyouts/*` (2 files: media menu, playlist panel).
//!
//! A dialog is modal: `egui::Modal` supplies the input-blocking backdrop and the focus trap, and this
//! module adds the Fluent surface (12 pt radius, dialog elevation, 24 pt padding, title/body/command
//! rows), the three-button command area (primary / secondary / close) and Enter/Esc handling with a
//! selectable default button.

use egui::{
    Align2, CornerRadius, Frame, Id, Key, Margin, Modal, Order, Rect, Response, Sense, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::button::{Button, ButtonContent};
use super::style::{self, ControlSize, Variant, text_at, text_size};

/// Which command a dialog's keyboard handling activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogAction {
    /// Primary button (Enter by default).
    Primary,
    /// Secondary button.
    Secondary,
    /// Close button, Esc or a backdrop click.
    Close,
}

/// A `ContentDialog` with the Fluent command layout.
///
/// The caller owns the open/closed state and applies the returned action. `default` selects which
/// button Enter activates; Esc always closes.
#[derive(Clone, Debug)]
pub struct ContentDialog<'a> {
    title: &'a str,
    body: &'a str,
    primary: Option<&'a str>,
    secondary: Option<&'a str>,
    close: &'a str,
    default: DialogAction,
    width: f32,
    destructive: bool,
    /// `IsLightDismissEnabled`: WinUI `ContentDialog` defaults to `false`, so a scrim click does not
    /// close it unless the caller opts in.
    light_dismiss: bool,
}

/// Outcome of a dialog frame.
#[derive(Clone, Debug)]
pub struct DialogOutcome {
    /// The action chosen this frame, if any.
    pub action: Option<DialogAction>,
    /// The dialog surface rect (for goldens and tests).
    pub rect: Rect,
    /// `true` when the dialog is still open after this frame.
    pub open: bool,
}

impl<'a> ContentDialog<'a> {
    /// Creates a dialog with a title, body and a close button.
    #[must_use]
    pub const fn new(title: &'a str, body: &'a str) -> Self {
        Self {
            title,
            body,
            primary: None,
            secondary: None,
            close: "Cancel",
            default: DialogAction::Close,
            width: 420.0,
            destructive: false,
            light_dismiss: false,
        }
    }

    /// Adds the primary (accent) command and makes it the default.
    #[must_use]
    pub const fn primary(mut self, label: &'a str) -> Self {
        self.primary = Some(label);
        self.default = DialogAction::Primary;
        self
    }

    /// Adds the secondary command.
    #[must_use]
    pub const fn secondary(mut self, label: &'a str) -> Self {
        self.secondary = Some(label);
        self
    }

    /// Replaces the close button label.
    #[must_use]
    pub const fn close(mut self, label: &'a str) -> Self {
        self.close = label;
        self
    }

    /// Chooses which button Enter activates.
    #[must_use]
    pub const fn default_action(mut self, action: DialogAction) -> Self {
        self.default = action;
        self
    }

    /// Sets the dialog width (Fluent `ContentDialogMaxWidth` is 548 pt).
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Styles the primary command as destructive (delete confirmation).
    #[must_use]
    pub const fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    /// Allows a click on the scrim to dismiss the dialog (WinUI `IsLightDismissEnabled`).
    ///
    /// Upstream `ContentDialog` leaves this `false`, so a click outside the surface is ignored by
    /// default; only a caller that explicitly opts in closes on a scrim click.
    #[must_use]
    pub const fn light_dismiss(mut self, light_dismiss: bool) -> Self {
        self.light_dismiss = light_dismiss;
        self
    }

    /// Shows the dialog for one frame.
    pub fn show(self, ctx: &egui::Context, tokens: &ThemeTokens) -> DialogOutcome {
        let palette = tokens.palette;
        let id = Id::unique(("content-dialog", self.title));
        let mut action = None;

        let (esc, enter) = ctx.input(|input| (input.key_pressed(Key::Escape), input.key_pressed(Key::Enter)));
        if esc {
            action = Some(DialogAction::Close);
        } else if enter {
            action = Some(self.default);
        }

        let modal = Modal::new(id)
            .backdrop_color(palette.background.to_color32().gamma_multiply(0.5))
            .frame(
                Frame::NONE
                    .fill(palette.card.composite_over(palette.background).to_color32())
                    .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
                    .corner_radius(CornerRadius::same(tokens.radii.x_large))
                    .inner_margin(Margin::same(24))
                    .shadow(style::shadow(tokens, tokens.elevation.dialog)),
            );
        // P-002: remember who opened the dialog so focus can return to it on close.
        let invoker = ctx
            .data(|data| data.get_temp::<Option<Id>>(id.with("invoker")).flatten())
            .or_else(|| ctx.memory(|memory| memory.focused()));
        if ctx.data(|data| data.get_temp::<bool>(id.with("shown")).is_none()) {
            ctx.data_mut(|data| data.insert_temp(id.with("invoker"), invoker));
        }
        let response = modal.show(ctx, |ui| {
            ui.set_width(self.width);
            // Title row: Title role with the close button at the trailing edge.
            let title_style = TextRole::Title.style();
            let title_size = text_size(ui, self.title, &title_style, palette.text_primary);
            let (title_rect, _) = ui.allocate_exact_size(
                Vec2::new(self.width, title_size.y.max(tokens.layout.control_height_small)),
                Sense::hover(),
            );
            // WinUI's `ContentDialog` has no close glyph in the title row: the close command lives
            // in the command area only, so the title row is just the title (DEF-036).
            text_at(
                ui,
                id.with("title"),
                title_rect.left_center(),
                Align2::LEFT_CENTER,
                self.title,
                &title_style,
                palette.text_primary,
            );
            ui.add_space(12.0);

            // Body: Body role, wrapping to the dialog width.
            let body_style = TextRole::Body.style();
            let galley = ui.ctx().fonts_mut(|fonts| {
                let mut job = egui::text::LayoutJob::single_section(
                    self.body.to_owned(),
                    body_style.text_format(palette.text_primary.to_color32()),
                );
                job.wrap.max_width = self.width;
                fonts.layout_job(job)
            });
            let (body_rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter()
                .galley(body_rect.min, galley, palette.text_primary.to_color32());
            ui.add_space(24.0);

            // Command row: primary, secondary and close from the left, right-aligned as a group
            // (the WinUI command area order). The buttons are added in that order on purpose: egui's
            // Tab order follows the order widgets are added, so Tab visits primary, secondary,
            // close, exactly as in a WinUI `ContentDialog` (DEF-034).
            let mut specs: Vec<(&str, DialogAction, Variant)> = Vec::with_capacity(3);
            if let Some(label) = self.primary {
                specs.push((
                    label,
                    DialogAction::Primary,
                    if self.destructive {
                        Variant::DangerFilled
                    } else {
                        Variant::Accent
                    },
                ));
            }
            if let Some(label) = self.secondary {
                specs.push((label, DialogAction::Secondary, Variant::Standard));
            }
            specs.push((self.close, DialogAction::Close, Variant::Standard));
            let spacing = ui.spacing().item_spacing.x;
            let group: f32 = specs
                .iter()
                .map(|(label, ..)| Button::new(label).size(ControlSize::Small).width(ui, tokens))
                .sum::<f32>()
                + spacing * (specs.len().saturating_sub(1)) as f32;
            let mut chosen = None;
            let mut default_response = None;
            let mut buttons: Vec<Response> = Vec::with_capacity(3);
            let first_frame = ctx.data(|data| data.get_temp::<bool>(id.with("shown")).is_none());
            let default = self.default;
            let previous_focus = ctx.memory(|memory| memory.focused());
            let command_ids: Vec<Id> = ctx
                .data(|data| data.get_temp::<Vec<Id>>(id.with("commands")))
                .unwrap_or_default();
            // egui's own Tab walk leaves the row at either end; WinUI wraps. Intercept only the
            // wrap edge BEFORE the buttons are built: clear the queued directional move and focus
            // the wrap target, otherwise egui's `give_to_next` steals focus on the next idle frame
            // (DEF-034 / dialog Tab wrap). Non-edge Tab presses are left to egui's normal walk.
            let tab_pressed = ctx.input(|input| input.key_pressed(Key::Tab));
            if tab_pressed && !command_ids.is_empty() {
                // Read Shift from the Tab key event itself: `input.modifiers` is the end-of-frame
                // state and is already back to NONE after a Shift+Tab press+release in one frame.
                let shift = ctx.input(|input| {
                    input.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key {
                                key: Key::Tab,
                                pressed: true,
                                modifiers,
                                ..
                            } if modifiers.shift
                        )
                    })
                });
                let prev_pos = previous_focus
                    .and_then(|focused| command_ids.iter().position(|command| *command == focused));
                let wrap = match prev_pos {
                    None => previous_focus.is_none(),
                    Some(pos) if shift => pos == 0,
                    Some(pos) => pos + 1 == command_ids.len(),
                };
                if wrap {
                    let target = if shift {
                        *command_ids.last().expect("non-empty")
                    } else {
                        command_ids[0]
                    };
                    ctx.memory_mut(|memory| {
                        memory.move_focus(egui::FocusDirection::None);
                        memory.request_focus(target);
                    });
                }
            }
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - group).max(0.0));
                for (label, action, variant) in specs {
                    let response = Button::new(label)
                        .variant(variant)
                        .size(ControlSize::Small)
                        .show(ui, tokens);
                    if response.clicked() {
                        chosen = Some(action);
                    }
                    if action == default {
                        default_response = Some(response.clone());
                    }
                    buttons.push(response);
                }
            });
            // WinUI focuses the default command when the dialog opens, and Tab cycles through the
            // command row only, wrapping at both ends. egui's own Tab walk stops at the last
            // widget, so the wrap is requested here (DEF-034).
            if first_frame {
                if let Some(response) = &default_response {
                    response.request_focus();
                }
                ctx.data_mut(|data| data.insert_temp(id.with("shown"), true));
            }
            ctx.data_mut(|data| {
                data.insert_temp(
                    id.with("commands"),
                    buttons.iter().map(|button| button.id).collect::<Vec<Id>>(),
                );
            });
            if chosen.is_some() {
                action = chosen;
            }
            ui.min_rect()
        });
        let rect = response.response.rect;
        // `Modal::should_close` also reports a backdrop click; the plan and WinUI both require that
        // only an explicit `light_dismiss` opt-in dismisses the dialog on a scrim click, while Esc
        // still closes it.
        let escape = ctx.input(|input| input.key_pressed(Key::Escape));
        let scrim_click = self.light_dismiss && response.backdrop_response.clicked();
        // Esc always closes; a scrim click only when the caller opted in.
        if scrim_click || (response.response.should_close() && (self.light_dismiss || escape)) {
            action = Some(DialogAction::Close);
        }
        ctx.memory_mut(|memory| {
            memory.set_modal_layer(egui::LayerId::new(Order::Foreground, id));
        });
        if action.is_some() {
            // The next opening focuses its default command again.
            ctx.data_mut(|data| data.remove_temp::<bool>(id.with("shown")));
            // P-002: focus returns to the invoking control when the dialog closes.
            if let Some(invoker) = invoker {
                ctx.memory_mut(|memory| memory.request_focus(invoker));
            }
            ctx.data_mut(|data| data.remove_temp::<Option<Id>>(id.with("invoker")));
        }
        DialogOutcome {
            action,
            rect,
            open: action.is_none(),
        }
    }
}

/// A `Flyout`: a light-dismiss popover anchored to a widget, used for pickers and inline panels.
///
/// Unlike [`ContentDialog`] it does not block the rest of the UI. The caller owns `open`; Esc and a
/// click outside close it.
#[derive(Clone, Debug)]
pub struct Flyout<'a> {
    id_salt: &'a str,
    placement: FlyoutPlacement,
    width: Option<f32>,
    padding: i8,
}

/// Where a flyout is anchored relative to its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlyoutPlacement {
    /// Below the target, left-aligned.
    BottomStart,
    /// Below the target, right-aligned.
    BottomEnd,
    /// Above the target, left-aligned.
    TopStart,
    /// To the right of the target, top-aligned (menu sub-menu style).
    RightStart,
}

impl<'a> Flyout<'a> {
    /// Creates a flyout; `id_salt` must be unique per target.
    #[must_use]
    pub const fn new(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            placement: FlyoutPlacement::BottomStart,
            width: None,
            padding: 12,
        }
    }

    /// Sets the placement relative to the target.
    #[must_use]
    pub const fn placement(mut self, placement: FlyoutPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Sets the inner padding in logical points.
    #[must_use]
    pub const fn padding(mut self, padding: i8) -> Self {
        self.padding = padding;
        self
    }

    /// Shows the flyout when `open`; returns `None` when closed.
    pub fn show<R>(
        self,
        ctx: &egui::Context,
        tokens: &ThemeTokens,
        target: &Response,
        open: bool,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<FlyoutResult<R>> {
        let palette = tokens.palette;
        let id = target.id.with(("flyout", self.id_salt));
        if !open {
            // Closing the flyout clears the "was open" marker so the next opening moves focus in
            // again.
            ctx.data_mut(|data| data.remove_temp::<bool>(id.with("was-open")));
            return None;
        }
        // The anchor sits on the target edge the placement asks for, with the Fluent 4 pt gap, and
        // egui's popup tries the mirror alignments when the preferred one would leave the window
        // (DEF-037).
        let (anchor, align) = match self.placement {
            FlyoutPlacement::BottomStart => (
                target.rect.left_bottom() + Vec2::new(0.0, 4.0),
                egui::RectAlign::BOTTOM_START,
            ),
            FlyoutPlacement::BottomEnd => (
                target.rect.right_bottom() + Vec2::new(0.0, 4.0),
                egui::RectAlign::BOTTOM_END,
            ),
            FlyoutPlacement::TopStart => (
                target.rect.left_top() + Vec2::new(0.0, -4.0),
                egui::RectAlign::TOP_START,
            ),
            FlyoutPlacement::RightStart => (
                target.rect.right_top() + Vec2::new(4.0, 0.0),
                egui::RectAlign::RIGHT_START,
            ),
        };
        let frame = Frame::NONE
            .fill(palette.card.composite_over(palette.background).to_color32())
            .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
            .corner_radius(CornerRadius::same(tokens.radii.large))
            .inner_margin(Margin::same(self.padding))
            .shadow(style::shadow(tokens, tokens.elevation.flyout));
        let surface = egui::Popup::new(id, ctx.clone(), anchor, egui::LayerId::new(Order::Foreground, id))
            .kind(egui::PopupKind::Popup)
            .align(align)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .open(true)
            .gap(0.0)
            .frame(frame);
        // P-011: move focus into the surface to its first focusable child. egui runs a popup's
        // first frame as a sizing pass with the content disabled, so the move is attempted for a
        // couple of frames: releasing the anchor's focus and setting the Next direction before the
        // content registers makes egui give focus to the first focusable widget that registers
        // afterwards, which is the flyout's first child.
        let was_open = ctx.data(|data| data.get_temp::<bool>(id.with("was-open")).unwrap_or(false));
        if !was_open {
            ctx.data_mut(|data| data.insert_temp(id.with("focus-frames"), 2u8));
        }
        let focus_frames = ctx.data(|data| data.get_temp::<u8>(id.with("focus-frames")).unwrap_or(0));
        if focus_frames > 0 {
            target.surrender_focus();
            ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::Next));
        }
        let inner = surface.show(|ui| {
            if let Some(width) = self.width {
                ui.set_width(width);
            }
            content(ui)
        })?;
        ctx.data_mut(|data| data.insert_temp(id.with("was-open"), true));
        if focus_frames > 0 {
            // Stop trying once something took focus or the attempts ran out.
            let got_focus = ctx.memory(|memory| memory.focused()).is_some();
            let remaining = if got_focus { 0 } else { focus_frames - 1 };
            ctx.data_mut(|data| data.insert_temp(id.with("focus-frames"), remaining));
        }
        // Esc and a click anywhere outside the surface dismiss the flyout. A click on the target
        // that opened it is the toggle's own click, not an outside click: the flyout is shown in
        // the same frame the button reports `clicked()`, so treating it as a dismissal would make
        // the caller reopen it and the flyout could never be closed by its own button either.
        let click = ctx.input(|input| {
            input
                .pointer
                .primary_clicked()
                .then(|| input.pointer.interact_pos())
                .flatten()
        });
        let outside_click =
            click.is_some_and(|pos| !inner.response.rect.contains(pos) && !target.rect.contains(pos));
        let dismissed = ctx.input(|input| input.key_pressed(Key::Escape)) || outside_click;
        if dismissed {
            // P-002 / P-011: focus returns to the anchor when the flyout is dismissed.
            target.request_focus();
        }
        Some(FlyoutResult {
            inner: inner.inner,
            rect: inner.response.rect,
            dismissed,
        })
    }
}

/// The content and frame result of a shown flyout.
#[derive(Clone, Debug)]
pub struct FlyoutResult<R> {
    /// The content's return value.
    pub inner: R,
    /// The flyout surface rect.
    pub rect: Rect,
    /// `true` when Esc or a click outside asked to close it.
    pub dismissed: bool,
}

/// A modal overlay panel drawn without the `Modal` helper, for the player's compact-overlay surface.
///
/// Returns the panel rect and whether the backdrop was clicked.
pub fn scrim(ui: &mut Ui, tokens: &ThemeTokens, opacity: f32) -> (Rect, Response) {
    let rect = ui.ctx().content_rect();
    let fill = tokens
        .palette
        .background
        .to_color32()
        .gamma_multiply(opacity.clamp(0.0, 1.0));
    ui.painter().rect_filled(rect, 0, fill);
    let response = ui.interact(rect, Id::unique("scrim"), Sense::click());
    response.widget_info(|| WidgetInfo::new(Role::Unknown));
    (rect, response)
}

/// The Fluent `ContentDialog` maximum width (WinUI `ContentDialogMaxWidth`).
pub const MAX_WIDTH: f32 = 548.0;

/// The Fluent `ContentDialog` minimum width.
pub const MIN_WIDTH: f32 = 320.0;

/// The accent border a destructive dialog's surface carries (used by tests).
#[must_use]
pub fn dialog_border(tokens: &ThemeTokens) -> Rgba {
    tokens.palette.stroke
}

/// The dialog backdrop colour for a token set.
#[must_use]
pub fn dialog_backdrop(tokens: &ThemeTokens) -> Rgba {
    tokens.palette.background
}

/// The default content-dialog width for a window width.
#[must_use]
pub fn dialog_width(window_width: f32) -> f32 {
    (window_width * 0.4).clamp(MIN_WIDTH, MAX_WIDTH)
}

/// A surface rect helper used by the gallery to place the dialog preview.
#[must_use]
pub fn centered_rect(container: Rect, size: Vec2) -> Rect {
    Rect::from_center_size(container.center(), size)
}

/// Re-exported for callers that build a custom dialog body.
pub type DialogButton<'a> = Button<'a>;

/// Re-exported icon-only command content.
pub type DialogIcon = ButtonContent<'static>;

#[allow(dead_code)]
fn _assert_stroke_used(_: StrokeKind, _: Icon) {}
