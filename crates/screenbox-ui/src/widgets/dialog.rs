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
    Align2, Area, CornerRadius, Frame, Id, Key, Margin, Modal, Order, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::button::{Button, ButtonContent};
use super::style::{
    self, ControlSize, Variant, draw_focus_ring, focus_on_click, icon_in, text_at, text_size,
};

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
        let response = modal.show(ctx, |ui| {
            ui.set_width(self.width);
            // Title row: Title role with the close button at the trailing edge.
            let title_style = TextRole::Title.style();
            let title_size = text_size(ui, self.title, &title_style, palette.text_primary);
            let (title_rect, _) = ui.allocate_exact_size(
                Vec2::new(self.width, title_size.y.max(tokens.layout.control_height_small)),
                Sense::hover(),
            );
            let text_rect = Rect::from_min_max(
                title_rect.min,
                Pos2::new(
                    title_rect.right() - tokens.layout.control_height_small,
                    title_rect.bottom(),
                ),
            );
            text_at(
                ui,
                id.with("title"),
                text_rect.left_center(),
                Align2::LEFT_CENTER,
                self.title,
                &title_style,
                palette.text_primary,
            );
            let close_rect = Rect::from_center_size(
                Pos2::new(
                    title_rect.right() - tokens.layout.control_height_small / 2.0,
                    title_rect.center().y,
                ),
                Vec2::splat(tokens.layout.control_height_small),
            );
            let close_response = ui.interact(close_rect, id.with("close-icon"), Sense::click());
            focus_on_click(&close_response);
            if close_response.hovered() {
                ui.painter().rect_filled(
                    close_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                id.with("close-glyph"),
                Rect::from_center_size(close_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::Clear,
                palette.text_secondary,
            );
            close_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close"));
            if close_response.clicked() {
                action = Some(DialogAction::Close);
            }
            if close_response.has_focus() {
                draw_focus_ring(ui.painter(), close_rect, tokens);
            }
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

            // Command row: buttons right-aligned, primary last (WinUI order is primary, secondary,
            // close from the right edge).
            let mut chosen = None;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = Button::new(self.close)
                    .variant(Variant::Standard)
                    .size(ControlSize::Small)
                    .show(ui, tokens);
                if close.clicked() {
                    chosen = Some(DialogAction::Close);
                }
                if let Some(label) = self.secondary {
                    let secondary = Button::new(label)
                        .variant(Variant::Standard)
                        .size(ControlSize::Small)
                        .show(ui, tokens);
                    if secondary.clicked() {
                        chosen = Some(DialogAction::Secondary);
                    }
                }
                if let Some(label) = self.primary {
                    let primary = Button::new(label)
                        .variant(if self.destructive {
                            Variant::Danger
                        } else {
                            Variant::Accent
                        })
                        .size(ControlSize::Small)
                        .show(ui, tokens);
                    if primary.clicked() {
                        chosen = Some(DialogAction::Primary);
                    }
                }
            });
            if chosen.is_some() {
                action = chosen;
            }
            ui.min_rect()
        });
        let rect = response.response.rect;
        if response.should_close() {
            action = Some(DialogAction::Close);
        }
        ctx.memory_mut(|memory| {
            memory.set_modal_layer(egui::LayerId::new(Order::Foreground, id));
        });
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
        if !open {
            return None;
        }
        let palette = tokens.palette;
        let id = target.id.with(("flyout", self.id_salt));
        let anchor = match self.placement {
            FlyoutPlacement::BottomStart => target.rect.left_bottom() + Vec2::new(0.0, 4.0),
            FlyoutPlacement::BottomEnd => target.rect.right_bottom() + Vec2::new(0.0, 4.0),
            FlyoutPlacement::TopStart => target.rect.left_top() + Vec2::new(0.0, -4.0),
            FlyoutPlacement::RightStart => target.rect.right_top() + Vec2::new(4.0, 0.0),
        };
        let mut area = Area::new(id).order(Order::Foreground).fixed_pos(anchor);
        if self.placement == FlyoutPlacement::BottomEnd {
            area = area.pivot(egui::Align2::RIGHT_TOP);
        }
        if self.placement == FlyoutPlacement::TopStart {
            area = area.pivot(egui::Align2::LEFT_BOTTOM);
        }
        let frame = Frame::NONE
            .fill(palette.card.composite_over(palette.background).to_color32())
            .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
            .corner_radius(CornerRadius::same(tokens.radii.large))
            .inner_margin(Margin::same(self.padding))
            .shadow(style::shadow(tokens, tokens.elevation.flyout));
        let inner = area.show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    if let Some(width) = self.width {
                        ui.set_width(width);
                    }
                    content(ui)
                })
                .inner
        });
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
