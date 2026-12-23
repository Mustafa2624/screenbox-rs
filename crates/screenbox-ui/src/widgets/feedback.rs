//! Feedback and media surfaces: `ProgressBar`, `ProgressRing`, `InfoBar`, `TeachingTip`,
//! `PersonPicture`, `Image` and the animation helpers.
//!
//! Upstream: `Screenbox/Styles/Progress.xaml` (`ProgressBarTrackHeight` 2,
//! `ChapterProgressBarStyle`, 167 ms colour transitions), `Screenbox/Controls/ErrorInfo.xaml`,
//! `Screenbox/Controls/NotificationView.xaml`, `Screenbox/Controls/CommonGridViewItem.xaml` (the
//! circular placeholder that stands in for `PersonPicture`), and the thumbnail `Image` elements in
//! the grid templates.

use egui::{
    Align2, Color32, CornerRadius, Id, Key, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
    Vec2, WidgetInfo, accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::animation::{self, Transition, ambient_phase, drive_ambient};
use super::style::{self, draw_focus_ring, focus_on_click, icon_in, text_at, text_size};

// ---------------------------------------------------------------------------
// ProgressBar
// ---------------------------------------------------------------------------

/// A Fluent `ProgressBar` (2 pt track, rounded ends, determinate or indeterminate).
#[derive(Clone, Debug)]
pub struct ProgressBar {
    value: f32,
    indeterminate: bool,
    show_paused: bool,
    width: Option<f32>,
    error: bool,
}

impl ProgressBar {
    /// Creates a determinate bar with `value` in `0.0..=1.0`.
    #[must_use]
    pub const fn new(value: f32) -> Self {
        Self {
            value,
            indeterminate: false,
            show_paused: false,
            width: None,
            error: false,
        }
    }

    /// Creates an indeterminate (marquee) bar.
    #[must_use]
    pub const fn indeterminate() -> Self {
        Self {
            value: 0.0,
            indeterminate: true,
            show_paused: false,
            width: None,
            error: false,
        }
    }

    /// Paints the paused colour (the seek bar uses it while buffering).
    #[must_use]
    pub const fn paused(mut self, paused: bool) -> Self {
        self.show_paused = paused;
        self
    }

    /// Uses the error colour.
    #[must_use]
    pub const fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// Sets a fixed width; otherwise fills the available width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows the bar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let palette = tokens.palette;
        let height = tokens.layout.control_height_small;
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let track_height = tokens.layout.progress_track_height;
        let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_height));
        let radius = CornerRadius::same((track_height / 2.0) as u8);
        let painter = ui.painter();
        painter.rect_filled(track, radius, palette.control_secondary.to_color32());
        let fill_color = if self.error {
            palette.error
        } else if self.show_paused {
            palette.warning
        } else {
            palette.accent
        };
        if self.indeterminate {
            // WinUI's indeterminate bar is two pills sweeping at different rates over a shared
            // period. Each sweeps a whole number of times per period and travels fully across the
            // track (off both ends at the wrap), clipped to the track; the first version clamped
            // the pill inside the track, which parked it at the leading edge for part of each pass
            // and wrapped the fast pill (speed 1.35) at an arbitrary point, so it visibly jumped.
            let phase = ambient_phase(ui, tokens);
            let easing = tokens.motion.easing_enter;
            let pill_width = (track.width() * 0.32).clamp(16.0, track.width());
            let clip = painter.with_clip_rect(track.intersect(rect));
            // Reduced motion keeps one slow, calm pill; normal motion runs both staggered pills.
            let pills: &[(u32, f32)] = if tokens.is_reduced_motion() {
                &[(1, 0.0)]
            } else {
                &[(1, 0.0), (2, 0.5)]
            };
            for &(sweeps, offset) in pills {
                let t = animation::ambient_sweep(phase, sweeps, offset, easing);
                let pill = animation::sweep_pill(track, pill_width, t);
                if pill.width() > 0.5 {
                    clip.rect_filled(pill, radius, fill_color.to_color32());
                }
            }
            drive_ambient(ui, tokens);
        } else {
            let fraction = self.value.clamp(0.0, 1.0);
            let filled = Rect::from_min_size(track.min, Vec2::new(track.width() * fraction, track_height));
            if filled.width() > 0.5 {
                painter.rect_filled(filled, radius, fill_color.to_color32());
            }
        }
        // P-033: an indeterminate bar reports no numeric value; a determinate one reports 0..=100.
        let value = (!self.indeterminate).then(|| f64::from(self.value.clamp(0.0, 1.0)) * 100.0);
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, "");
            info.value = value;
            info
        });
        response
    }
}

/// A `ProgressRing` (spinner).
#[derive(Clone, Debug)]
pub struct ProgressRing {
    size: f32,
    determinate: Option<f32>,
}

impl ProgressRing {
    /// Creates an indeterminate ring of `size` logical points.
    #[must_use]
    pub const fn new(size: f32) -> Self {
        Self {
            size,
            determinate: None,
        }
    }

    /// Makes the ring determinate with `value` in `0.0..=1.0`.
    #[must_use]
    pub const fn value(mut self, value: f32) -> Self {
        self.determinate = Some(value);
        self
    }

    /// Shows the ring.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let palette = tokens.palette;
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::hover());
        let centre = rect.center();
        let radius = self.size / 2.0 - 2.0;
        let stroke = Stroke::new(2.0, palette.control_secondary.to_color32());
        ui.painter().circle_stroke(centre, radius, stroke);
        let accent = Stroke::new(2.0, palette.accent.to_color32());
        match self.determinate {
            Some(value) => {
                let sweep = (value.clamp(0.0, 1.0)) * std::f32::consts::TAU;
                arc(
                    ui.painter(),
                    centre,
                    radius,
                    -std::f32::consts::FRAC_PI_2,
                    sweep,
                    accent,
                );
            }
            None => {
                let start = ambient_phase(ui, tokens) * std::f32::consts::TAU;
                arc(
                    ui.painter(),
                    centre,
                    radius,
                    start,
                    std::f32::consts::FRAC_PI_2,
                    accent,
                );
                drive_ambient(ui, tokens);
            }
        }
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, "");
            info.value = self.determinate.map(|value| f64::from(value) * 100.0);
            info
        });
        response
    }
}

/// Paints a circular arc as a short polyline (egui has no arc shape).
///
/// The points are walked directly instead of being collected into a `Vec` every frame, so the
/// indeterminate ring allocates nothing while it animates (P-032).
fn arc(painter: &egui::Painter, centre: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    let steps = 24u32;
    let point = |step: u32| {
        let angle = start + sweep * (step as f32 / steps as f32);
        Pos2::new(centre.x + radius * angle.cos(), centre.y + radius * angle.sin())
    };
    let mut previous = point(0);
    for step in 1..=steps {
        let next = point(step);
        painter.line_segment([previous, next], stroke);
        previous = next;
    }
}

// ---------------------------------------------------------------------------
// InfoBar
// ---------------------------------------------------------------------------

/// Severity of an [`InfoBar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InfoBarSeverity {
    /// Informational (accent).
    Informational,
    /// Success (green).
    Success,
    /// Warning (amber).
    Warning,
    /// Error (red).
    Error,
}

impl InfoBarSeverity {
    /// The status colour for this severity.
    #[must_use]
    pub fn color(self, tokens: &ThemeTokens) -> Rgba {
        match self {
            Self::Informational => tokens.palette.accent,
            Self::Success => tokens.palette.success,
            Self::Warning => tokens.palette.warning,
            Self::Error => tokens.palette.error,
        }
    }

    /// The leading marker glyph for this severity.
    ///
    /// The bundled icon fonts have no status glyphs (the upstream app draws InfoBar icons from the
    /// WinUI symbol font, which is not bundled), so the marker is a character from the UI face:
    /// `i` for information and `!` for warning/error. Success draws a tick with
    /// [`super::selection::draw_check`].
    #[must_use]
    pub const fn marker(self) -> &'static str {
        match self {
            Self::Informational => "i",
            Self::Success => "",
            Self::Warning | Self::Error => "!",
        }
    }

    /// The AccessKit role used for the message.
    #[must_use]
    pub const fn role(self) -> Role {
        match self {
            Self::Error => Role::Alert,
            _ => Role::Status,
        }
    }
}

/// A Fluent `InfoBar`: severity stripe, message, optional action and a close button.
#[derive(Clone, Debug)]
pub struct InfoBar<'a> {
    title: &'a str,
    message: &'a str,
    severity: InfoBarSeverity,
    action: Option<&'a str>,
    closable: bool,
    width: Option<f32>,
    open: bool,
}

/// What an [`InfoBar`] reported.
#[derive(Clone, Debug, Default)]
pub struct InfoBarOutcome {
    /// `true` when the action button was pressed.
    pub action: bool,
    /// `true` when the close button was pressed.
    pub closed: bool,
}

impl<'a> InfoBar<'a> {
    /// Creates an informational bar.
    #[must_use]
    pub const fn new(title: &'a str, message: &'a str) -> Self {
        Self {
            title,
            message,
            severity: InfoBarSeverity::Informational,
            action: None,
            closable: true,
            width: None,
            open: true,
        }
    }

    /// Sets the open state (`IsOpen`): toggling it plays the 167 ms open/close transition.
    #[must_use]
    pub const fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Sets the severity.
    #[must_use]
    pub const fn severity(mut self, severity: InfoBarSeverity) -> Self {
        self.severity = severity;
        self
    }

    /// Adds an action button label.
    #[must_use]
    pub const fn action(mut self, label: &'a str) -> Self {
        self.action = Some(label);
        self
    }

    /// Shows or hides the close button.
    #[must_use]
    pub const fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Sets a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows the bar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> InfoBarOutcome {
        let palette = tokens.palette;
        let mut outcome = InfoBarOutcome::default();
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let body_style = TextRole::Body.style();
        let caption_style = TextRole::Caption.style();
        let colour = self.severity.color(tokens);
        let id = ui.make_persistent_id(("infobar", self.title, self.message));
        // IsOpen transition: the 167 ms Flyout token; reduced motion snaps to the end state.
        let t = animation::progress(ui, id.with("open"), self.open, Transition::Flyout, tokens);
        if t <= 0.0 {
            return outcome;
        }
        let action_style = TextRole::BodyStrong.style();
        // P-013: action button width follows its label instead of a fixed 80 pt box.
        let action_width = self.action.map_or(0.0, |action| {
            text_size(ui, action, &action_style, palette.accent).x + 24.0
        });
        let close_width = if self.closable {
            tokens.layout.control_height_small
        } else {
            0.0
        };
        let text_left_offset = 36.0;
        let text_width = (width - text_left_offset - 12.0 - action_width - close_width - 8.0).max(120.0);
        // P-013: the title and message wrap to the available text width and the bar height is
        // measured from the wrapped text.
        let title_h = style::wrapped_height(
            ui,
            id.with("title-size"),
            self.title,
            &body_style,
            palette.text_primary,
            text_width,
        );
        let message_h = style::wrapped_height(
            ui,
            id.with("message-size"),
            self.message,
            &caption_style,
            palette.text_secondary,
            text_width,
        );
        let height = (title_h + message_h + 24.0).max(tokens.layout.control_height_large + 16.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let previous_opacity = ui.opacity();
        ui.set_opacity(previous_opacity * t);
        let corner = CornerRadius::same(tokens.radii.control);
        ui.painter().rect_filled(
            rect,
            corner,
            palette.card.composite_over(palette.background).to_color32(),
        );
        ui.painter().rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, palette.stroke.to_color32()),
            StrokeKind::Inside,
        );
        // Severity stripe on the leading edge.
        let stripe = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        ui.painter().rect_filled(stripe, corner, colour.to_color32());
        let marker_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 20.0, rect.center().y),
            Vec2::splat(tokens.layout.icon_size),
        );
        if self.severity == InfoBarSeverity::Success {
            super::selection::draw_check(ui, marker_rect, colour);
        } else {
            text_at(
                ui,
                response.id.with("marker"),
                marker_rect.center(),
                Align2::CENTER_CENTER,
                self.severity.marker(),
                &TextRole::BodyStrong.style(),
                colour,
            );
        }
        let text_left = rect.left() + text_left_offset;
        let text_right = text_left + text_width;
        let title_rect = Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 8.0),
            Pos2::new(text_right, rect.top() + 8.0 + title_h),
        );
        let _ = style::wrapped_text_in(
            ui,
            response.id.with("title"),
            title_rect,
            Align2::LEFT_TOP,
            self.title,
            &body_style,
            palette.text_primary,
        );
        let message_rect = Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 8.0 + title_h),
            Pos2::new(text_right, rect.top() + 8.0 + title_h + message_h),
        );
        let _ = style::wrapped_text_in(
            ui,
            response.id.with("message"),
            message_rect,
            Align2::LEFT_TOP,
            self.message,
            &caption_style,
            palette.text_secondary,
        );
        if let Some(action) = self.action {
            let action_rect = Rect::from_center_size(
                Pos2::new(
                    rect.right() - 12.0 - close_width - action_width / 2.0,
                    rect.center().y,
                ),
                Vec2::new(action_width, tokens.layout.control_height_small),
            );
            let action_response = ui.interact(action_rect, response.id.with("action"), Sense::click());
            focus_on_click(&action_response);
            if action_response.hovered() {
                ui.painter().rect_filled(
                    action_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            text_at(
                ui,
                response.id.with("action-text"),
                action_rect.center(),
                Align2::CENTER_CENTER,
                action,
                &action_style,
                palette.accent,
            );
            action_response.widget_info(|| WidgetInfo::labeled(Role::Button, true, action));
            if action_response.clicked() {
                outcome.action = true;
            }
            if action_response.has_focus() {
                draw_focus_ring(ui.painter(), action_rect, tokens);
            }
        }
        if self.closable {
            let close_rect = Rect::from_center_size(
                Pos2::new(
                    rect.right() - 12.0 - tokens.layout.control_height_small / 2.0,
                    rect.center().y,
                ),
                Vec2::splat(tokens.layout.control_height_small),
            );
            let close = ui.interact(close_rect, response.id.with("close"), Sense::click());
            focus_on_click(&close);
            if close.hovered() {
                ui.painter().rect_filled(
                    close_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                response.id.with("close-icon"),
                Rect::from_center_size(close_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::Clear,
                palette.text_secondary,
            );
            close.widget_info(|| {
                WidgetInfo::labeled(
                    Role::Button,
                    true,
                    screenbox_i18n::lookup(screenbox_i18n::Key::Close),
                )
            });
            if close.clicked() {
                outcome.closed = true;
            }
        }
        ui.set_opacity(previous_opacity);
        let role = self.severity.role();
        let title = self.title;
        let message = self.message;
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(role, true, title);
            info.current_text_value = Some(message.to_owned());
            info
        });
        outcome
    }
}

/// A `TeachingTip`: an anchored coach mark with a title, body and one or two commands.
#[derive(Clone, Debug)]
pub struct TeachingTip<'a> {
    title: &'a str,
    body: &'a str,
    primary: Option<&'a str>,
    close: &'a str,
    width: f32,
}

/// What a [`TeachingTip`] reported.
#[derive(Clone, Debug)]
pub struct TeachingTipOutcome {
    /// `true` when the primary command was pressed.
    pub primary: bool,
    /// `true` when the close command was pressed, or Escape was pressed.
    pub closed: bool,
    /// The tip surface rect (for goldens and tests).
    pub rect: Rect,
}

impl Default for TeachingTipOutcome {
    fn default() -> Self {
        Self {
            primary: false,
            closed: false,
            rect: Rect::NOTHING,
        }
    }
}

impl<'a> TeachingTip<'a> {
    /// Creates a tip.
    #[must_use]
    pub const fn new(title: &'a str, body: &'a str) -> Self {
        Self {
            title,
            body,
            primary: None,
            close: "Got it",
            width: 320.0,
        }
    }

    /// Adds a primary command.
    #[must_use]
    pub const fn primary(mut self, label: &'a str) -> Self {
        self.primary = Some(label);
        self
    }

    /// Replaces the close command label.
    #[must_use]
    pub const fn close(mut self, label: &'a str) -> Self {
        self.close = label;
        self
    }

    /// Sets the width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Shows the tip anchored 8 pt below `target`.
    ///
    /// Escape closes it, and the tip is a popup so egui keeps it inside the window near an edge
    /// (DEF-038).
    pub fn show(self, ctx: &egui::Context, tokens: &ThemeTokens, target: &Response) -> TeachingTipOutcome {
        let mut outcome = TeachingTipOutcome::default();
        let palette = tokens.palette;
        let id = target.id.with("teaching-tip");
        outcome.closed = ctx.input(|input| input.key_pressed(Key::Escape));
        let anchor = target.rect.left_bottom() + Vec2::new(0.0, 8.0);
        let title_style = TextRole::BodyStrong.style();
        let body_style = TextRole::Caption.style();
        let frame = egui::Frame::NONE
            .fill(palette.card.composite_over(palette.background).to_color32())
            .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
            .corner_radius(CornerRadius::same(tokens.radii.large))
            .inner_margin(egui::Margin::same(16))
            .shadow(style::shadow(tokens, tokens.elevation.flyout));
        let surface = egui::Popup::new(
            id,
            ctx.clone(),
            anchor,
            egui::LayerId::new(egui::Order::Foreground, id),
        )
        .kind(egui::PopupKind::Popup)
        .align(egui::RectAlign::BOTTOM_START)
        .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
        .open(true)
        .gap(0.0)
        .frame(frame);
        let Some(inner) = surface.show(|ui| {
            ui.set_width(self.width);
            let size = text_size(ui, self.title, &title_style, palette.text_primary);
            let (title_rect, title_response) =
                ui.allocate_exact_size(Vec2::new(self.width, size.y), Sense::hover());
            let _ = text_at(
                ui,
                id.with("title"),
                title_rect.left_center(),
                Align2::LEFT_CENTER,
                self.title,
                &title_style,
                palette.text_primary,
            );
            title_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, self.title));
            // The body wraps to the tip width; a long caption must not run past the surface
            // (DEF-039).
            let body_galley = ui.ctx().fonts_mut(|fonts| {
                let mut job = egui::text::LayoutJob::single_section(
                    self.body.to_owned(),
                    body_style.text_format(palette.text_secondary.to_color32()),
                );
                job.wrap.max_width = self.width;
                fonts.layout_job(job)
            });
            let (body_rect, body_response) = ui.allocate_exact_size(body_galley.size(), Sense::hover());
            ui.painter()
                .galley(body_rect.min, body_galley, palette.text_secondary.to_color32());
            body_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, self.body));
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = super::button::Button::new(self.close)
                    .variant(super::style::Variant::Standard)
                    .show(ui, tokens);
                if close.clicked() {
                    outcome.closed = true;
                }
                if let Some(primary) = self.primary {
                    let button = super::button::Button::new(primary).accent().show(ui, tokens);
                    if button.clicked() {
                        outcome.primary = true;
                    }
                }
            });
        }) else {
            return outcome;
        };
        outcome.rect = inner.response.rect;
        outcome
    }
}

/// A circular artist avatar: an [`Image`] clipped to a circle, or initials when there is no art.
///
/// The plan is explicit that upstream has no standalone `PersonPicture` — artist avatars are
/// circular-clipped images — so this helper lives on `Image` rather than being its own control.
#[derive(Clone, Debug)]
pub struct Avatar<'a> {
    image: Image,
    name: &'a str,
}

impl<'a> Avatar<'a> {
    /// Shows the avatar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.image.size, Sense::hover());
        let centre = rect.center();
        let radius = self.image.size.x.min(self.image.size.y) / 2.0;
        let alpha = (self.image.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        match self.image.texture {
            Some(texture) => {
                // A circular fan mesh clips the texture, so no square corner shows through. One
                // cached entry per avatar (keyed by name + texture) stores the mesh plus the rect
                // and alpha it was built for: steady frames reuse the `Arc<Mesh>` without
                // rebuilding vertices, a moved/resized/faded avatar replaces that single entry
                // instead of growing the temp store, and all 48 wedges are emitted (P-032).
                let key = ui.make_persistent_id(("avatar-mesh", self.name, texture));
                let rect_key = (
                    rect.min.x.round() as i32,
                    rect.min.y.round() as i32,
                    rect.width().round() as i32,
                    rect.height().round() as i32,
                    alpha,
                );
                type CachedMesh = ((i32, i32, i32, i32, u8), std::sync::Arc<egui::epaint::Mesh>);
                let cached = ui.ctx().data(|data| data.get_temp::<CachedMesh>(key));
                let mesh = if let Some((cached_key, mesh)) = cached
                    && cached_key == rect_key
                {
                    mesh
                } else {
                    let mut mesh = egui::epaint::Mesh::with_texture(texture);
                    let segments = 48u32;
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: centre,
                        uv: Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)).center(),
                        color: Color32::from_white_alpha(alpha),
                    });
                    for index in 0..=segments {
                        let angle = std::f32::consts::TAU * index as f32 / segments as f32;
                        let offset = Vec2::new(angle.cos(), angle.sin()) * radius;
                        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: centre + offset,
                            uv: Pos2::new(
                                uv.min.x + (offset.x / self.image.size.x + 0.5) * uv.width(),
                                uv.min.y + (offset.y / self.image.size.y + 0.5) * uv.height(),
                            ),
                            color: Color32::from_white_alpha(alpha),
                        });
                    }
                    for index in 1..=segments {
                        mesh.indices.extend_from_slice(&[0, index, index + 1]);
                    }
                    let mesh = std::sync::Arc::new(mesh);
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(key, (rect_key, mesh.clone())));
                    mesh
                };
                ui.painter().add(egui::Shape::mesh(mesh));
            }
            None => {
                // Placeholder: initials on an accent-tinted disc (WinUI person-picture fallback).
                ui.painter().circle_filled(
                    centre,
                    radius,
                    tokens.palette.accent.to_color32().gamma_multiply(0.18),
                );
                let initials = style::cached_label(
                    ui,
                    response.id.with("initials"),
                    style::text_hash(&[self.name]),
                    || initials_of(self.name),
                );
                text_at(
                    ui,
                    response.id.with("initials"),
                    centre,
                    Align2::CENTER_CENTER,
                    initials.as_ref(),
                    &TextRole::BodyStrong.style(),
                    tokens.palette.accent,
                );
            }
        }
        let name = self.name;
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
        response
    }
}

/// Up to two initials from a display name.
#[must_use]
pub fn initials_of(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace() {
        if let Some(first) = word.chars().next() {
            out.extend(first.to_uppercase());
        }
        if out.chars().count() == 2 {
            break;
        }
    }
    if out.is_empty() {
        out.push('?');
    }
    out
}

// ---------------------------------------------------------------------------
// Image
// ---------------------------------------------------------------------------

/// How an [`Image`] is fitted into its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFit {
    /// Preserve aspect ratio, fill the box and crop (media thumbnails).
    Cover,
    /// Preserve aspect ratio, fit inside the box.
    Contain,
    /// Stretch to the box.
    Fill,
}

/// A rounded media image with a placeholder while the texture is absent.
#[derive(Clone, Debug)]
pub struct Image {
    size: Vec2,
    texture: Option<TextureId>,
    fit: ImageFit,
    radius: Option<u8>,
    placeholder: Icon,
    texture_size: Option<Vec2>,
    name: Option<&'static str>,
    opacity: f32,
}

impl Image {
    /// Creates an image box of `size` with no texture yet.
    #[must_use]
    pub const fn new(size: Vec2) -> Self {
        Self {
            size,
            texture: None,
            fit: ImageFit::Cover,
            radius: None,
            placeholder: Icon::Media,
            texture_size: None,
            name: None,
            opacity: 1.0,
        }
    }

    /// Sets the paint opacity (0..=1); used for the fade-in after an async decode.
    #[must_use]
    pub const fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Sets the decoded texture's pixel size, used by the Cover/Contain UV math.
    ///
    /// Without it the whole texture maps onto the box (Fill semantics) because a `TextureId` does
    /// not carry its dimensions.
    #[must_use]
    pub const fn texture_size(mut self, size: Vec2) -> Self {
        self.texture_size = Some(size);
        self
    }

    /// Sets the accessible name of the image (album / thumbnail description).
    #[must_use]
    pub const fn name(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// Sets the decoded texture.
    #[must_use]
    pub const fn texture(mut self, texture: TextureId) -> Self {
        self.texture = Some(texture);
        self
    }

    /// Sets the fit mode.
    #[must_use]
    pub const fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// Overrides the corner radius (defaults to the media-card radius).
    #[must_use]
    pub const fn radius(mut self, radius: u8) -> Self {
        self.radius = Some(radius);
        self
    }

    /// Sets the placeholder glyph shown before the texture arrives.
    #[must_use]
    pub const fn placeholder(mut self, icon: Icon) -> Self {
        self.placeholder = icon;
        self
    }

    /// Makes this a circular artist avatar (`Screenbox` draws artist art as a circular-clipped
    /// `Image`; there is no standalone `PersonPicture` upstream).
    ///
    /// The texture is clipped to a circle with a textured fan mesh, and without a texture the box
    /// falls back to `initials` on an accent-tinted disc, the WinUI person-picture placeholder.
    #[must_use]
    pub fn avatar<'a>(mut self, name: &'a str) -> Avatar<'a> {
        self.radius = Some(255);
        Avatar { image: self, name }
    }

    /// Shows the image.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::hover());
        let radius = self.radius.unwrap_or(tokens.radii.medium);
        let corner = CornerRadius::same(radius);
        // Placeholder surface: a faint control fill so a missing thumbnail still reads as a card.
        ui.painter()
            .rect_filled(rect, corner, tokens.palette.control.to_color32());
        match self.texture {
            Some(texture) => {
                // Fill stretches the whole texture to the box. Cover / Contain preserve the
                // texture aspect (when its size is known): Cover crops the centre, Contain
                // letterboxes with the UV range inside the box.
                let uv = match (self.fit, self.texture_size) {
                    (ImageFit::Fill, _) | (_, None) => Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    (fit, Some(tex)) if tex.x > 0.0 && tex.y > 0.0 => {
                        let box_aspect = rect.width() / rect.height().max(1.0);
                        let tex_aspect = tex.x / tex.y;
                        if fit == ImageFit::Cover {
                            // Crop the centre of the texture to the box aspect.
                            if tex_aspect > box_aspect {
                                let frac = box_aspect / tex_aspect;
                                let margin = (1.0 - frac) * 0.5;
                                Rect::from_min_max(Pos2::new(margin, 0.0), Pos2::new(1.0 - margin, 1.0))
                            } else {
                                let frac = tex_aspect / box_aspect;
                                let margin = (1.0 - frac) * 0.5;
                                Rect::from_min_max(Pos2::new(0.0, margin), Pos2::new(1.0, 1.0 - margin))
                            }
                        } else {
                            // Contain: draw the aspect-correct sub-rect inside the box; the
                            // texture is letterboxed, so we shrink the destination rect instead
                            // of the UV and keep the full texture visible.
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
                        }
                    }
                    _ => Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                };
                let dest = if self.fit == ImageFit::Contain
                    && let Some(tex) = self.texture_size
                    && tex.x > 0.0
                    && tex.y > 0.0
                {
                    let box_aspect = rect.width() / rect.height().max(1.0);
                    let tex_aspect = tex.x / tex.y;
                    if tex_aspect > box_aspect {
                        let h = rect.width() / tex_aspect;
                        Rect::from_center_size(rect.center(), Vec2::new(rect.width(), h))
                    } else {
                        let w = rect.height() * tex_aspect;
                        Rect::from_center_size(rect.center(), Vec2::new(w, rect.height()))
                    }
                } else {
                    rect
                };
                let alpha = (self.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                ui.painter()
                    .image(texture, dest, uv, Color32::from_white_alpha(alpha));
            }
            None => {
                let glyph = if self.size.y > 140.0 {
                    tokens.layout.icon_placeholder_size
                } else {
                    tokens.layout.wide_icon_placeholder_size
                };
                icon_in(
                    ui,
                    response.id.with("placeholder"),
                    Rect::from_center_size(rect.center(), Vec2::splat(glyph)),
                    self.placeholder,
                    tokens.palette.text_disabled,
                );
            }
        }
        let name = self.name;
        response.widget_info(|| match name {
            Some(name) => WidgetInfo::labeled(Role::Image, true, name),
            None => WidgetInfo::new(Role::Image),
        });
        response
    }
}

/// The load state of an [`AsyncImage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageLoadState {
    /// The background decoder is still running; the placeholder or dominant-colour card is shown.
    Loading,
    /// The decoded texture is uploaded and painted (with a fade-in).
    Ready,
    /// The decoder failed; the broken-image fallback is shown.
    Failed,
}

/// What [`AsyncImage::show`] reported.
#[derive(Clone, Debug)]
pub struct AsyncImageOutcome {
    /// The image widget response.
    pub response: Response,
    /// The load state painted this frame.
    pub state: ImageLoadState,
}

/// A background image decoder: maps a source key to decoded pixels. It runs on a worker thread,
/// never on the UI thread.
pub type ImageDecoder =
    std::sync::Arc<dyn Fn(&str) -> Result<egui::ColorImage, String> + Send + Sync + 'static>;

/// Upper bound on cached decoded image sources; the oldest source is dropped (its texture freed)
/// when a new source starts beyond this limit.
const ASYNC_IMAGE_CACHE_LIMIT: usize = 64;

#[derive(Clone)]
struct AsyncImageState {
    source: String,
    /// Whether this entry was started with a decoder (a `Failed` entry created without one may
    /// be retried by a later widget that supplies a decoder).
    has_decoder: bool,
    phase: AsyncImagePhase,
}

#[derive(Clone)]
enum AsyncImagePhase {
    Loading {
        rx: std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<Result<egui::ColorImage, String>>>>,
    },
    Ready {
        texture: egui::TextureHandle,
        size: Vec2,
    },
    Failed,
}

/// An image whose pixels are decoded off the UI thread and cached by source key.
///
/// The decode runs on a worker thread through the caller-supplied [`ImageDecoder`]; the UI thread
/// only polls the channel and uploads the finished `ColorImage` as a texture. While loading, the
/// placeholder (or the caller's dominant-colour card) is shown; once decoded the texture fades in
/// over the 167 ms flyout token; a decoder error shows the broken-image fallback. Decoded textures
/// stay cached in egui's temp store keyed by source, so revisiting a source is instant.
pub struct AsyncImage<'a> {
    id_salt: &'a str,
    source: &'a str,
    size: Vec2,
    fit: ImageFit,
    radius: Option<u8>,
    name: Option<&'a str>,
    dominant: Option<Rgba>,
    placeholder: Icon,
    decoder: Option<ImageDecoder>,
}

impl<'a> AsyncImage<'a> {
    /// Creates an async image box for `source` (a path/key handed to the decoder).
    #[must_use]
    pub const fn new(id_salt: &'a str, source: &'a str, size: Vec2) -> Self {
        Self {
            id_salt,
            source,
            size,
            fit: ImageFit::Cover,
            radius: None,
            name: None,
            dominant: None,
            placeholder: Icon::Media,
            decoder: None,
        }
    }

    /// Sets the background decoder (runs on a worker thread).
    #[must_use]
    pub fn decoder(mut self, decoder: ImageDecoder) -> Self {
        self.decoder = Some(decoder);
        self
    }

    /// Sets the fit mode.
    #[must_use]
    pub const fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// Overrides the corner radius.
    #[must_use]
    pub const fn radius(mut self, radius: u8) -> Self {
        self.radius = Some(radius);
        self
    }

    /// Accessible name.
    #[must_use]
    pub const fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    /// Dominant-colour card painted while the image is loading.
    #[must_use]
    pub const fn dominant(mut self, colour: Rgba) -> Self {
        self.dominant = Some(colour);
        self
    }

    /// Placeholder glyph painted while the image is loading.
    #[must_use]
    pub const fn placeholder(mut self, icon: Icon) -> Self {
        self.placeholder = icon;
        self
    }

    /// Shows the image, starting or polling its background decode.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> AsyncImageOutcome {
        let ctx = ui.ctx().clone();
        // Decoded textures are cached by a global source key (not the parent Ui id), so two
        // widgets in different containers showing the same source share one decode/texture.
        let state_key = Id::unique(("async-image-state", self.source));
        let mut state = ctx.data(|data| data.get_temp::<AsyncImageState>(state_key));
        let needs_start = match &state {
            None => true,
            Some(cached) => {
                cached.source != self.source
                    || (self.decoder.is_some()
                        && !cached.has_decoder
                        && matches!(cached.phase, AsyncImagePhase::Failed))
            }
        };
        if needs_start {
            let has_decoder = self.decoder.is_some();
            if let Some(decoder) = self.decoder.clone() {
                let (tx, rx) = std::sync::mpsc::channel();
                let source = self.source.to_owned();
                let repaint = ctx.clone();
                // Decode off the UI thread; wake the UI when the result is ready. If the decoder
                // panics, `tx` is dropped and the receiver reports `Disconnected` below.
                std::thread::spawn(move || {
                    let result = decoder(&source);
                    let _ = tx.send(result);
                    repaint.request_repaint();
                });
                state = Some(AsyncImageState {
                    source: self.source.to_owned(),
                    has_decoder,
                    phase: AsyncImagePhase::Loading {
                        rx: std::sync::Arc::new(std::sync::Mutex::new(rx)),
                    },
                });
            } else {
                state = Some(AsyncImageState {
                    source: self.source.to_owned(),
                    has_decoder,
                    phase: AsyncImagePhase::Failed,
                });
            }
            if let Some(state) = &state {
                ctx.data_mut(|data| {
                    data.insert_temp(state_key, state.clone());
                    // Bounded in-memory texture cache: keep the most recent sources, dropping the
                    // oldest state (which drops its `TextureHandle` and frees the texture).
                    let order_key = Id::unique("async-image-cache-order");
                    let mut order = data.get_temp::<Vec<Id>>(order_key).unwrap_or_default();
                    order.retain(|id| *id != state_key);
                    order.push(state_key);
                    while order.len() > ASYNC_IMAGE_CACHE_LIMIT {
                        let oldest = order.remove(0);
                        data.remove::<AsyncImageState>(oldest);
                    }
                    data.insert_temp(order_key, order);
                });
            }
        }
        let mut state = state.expect("state was initialised above");
        if let AsyncImagePhase::Loading { rx } = &state.phase {
            // A panicking decoder drops its sender; a poisoned lock means the UI-side lock was
            // poisoned. Both must become the broken-image fallback instead of staying Loading.
            let received = match rx.lock() {
                Err(_) => Some(Err("image decoder state poisoned".to_owned())),
                Ok(receiver) => match receiver.try_recv() {
                    Ok(result) => Some(result),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("image decoder stopped".to_owned()))
                    }
                },
            };
            if let Some(result) = received {
                match result {
                    Ok(image) => {
                        let size = Vec2::new(image.width() as f32, image.height() as f32);
                        let texture = ctx.load_texture(
                            format!("async-image:{}", self.source),
                            image,
                            egui::TextureOptions::LINEAR,
                        );
                        state.phase = AsyncImagePhase::Ready { texture, size };
                    }
                    Err(_) => state.phase = AsyncImagePhase::Failed,
                }
                ctx.data_mut(|data| data.insert_temp(state_key, state.clone()));
                ctx.request_repaint();
            }
        }
        match &state.phase {
            AsyncImagePhase::Ready { texture, size } => {
                let fade_id = ui.make_persistent_id(("async-image-fade", self.id_salt, self.source));
                let fade = animation::progress(ui, fade_id, true, Transition::Flyout, tokens);
                let mut image = Image::new(self.size)
                    .texture(texture.id())
                    .texture_size(*size)
                    .fit(self.fit)
                    .opacity(fade)
                    .placeholder(self.placeholder);
                if let Some(radius) = self.radius {
                    image = image.radius(radius);
                }
                let response = image.show(ui, tokens);
                if let Some(name) = self.name {
                    let name = name.to_owned();
                    response.ctx.accesskit_node_builder(response.id, |node| {
                        node.set_label(name);
                    });
                }
                AsyncImageOutcome {
                    response,
                    state: ImageLoadState::Ready,
                }
            }
            AsyncImagePhase::Loading { .. } => {
                let response = async_placeholder(
                    ui,
                    tokens,
                    self.size,
                    self.placeholder,
                    self.dominant,
                    self.radius,
                    self.name,
                    "Loading image",
                );
                AsyncImageOutcome {
                    response,
                    state: ImageLoadState::Loading,
                }
            }
            AsyncImagePhase::Failed => {
                let response = async_placeholder(
                    ui,
                    tokens,
                    self.size,
                    Icon::MoviesOff,
                    None,
                    self.radius,
                    self.name,
                    "Image unavailable",
                );
                AsyncImageOutcome {
                    response,
                    state: ImageLoadState::Failed,
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn async_placeholder(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    size: Vec2,
    icon: Icon,
    dominant: Option<Rgba>,
    radius: Option<u8>,
    name: Option<&str>,
    description: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let corner = CornerRadius::same(radius.unwrap_or(tokens.radii.medium));
    let fill = dominant
        .unwrap_or(tokens.palette.control)
        .composite_over(tokens.palette.background)
        .to_color32();
    ui.painter().rect_filled(rect, corner, fill);
    let glyph = if size.y > 140.0 {
        tokens.layout.icon_placeholder_size
    } else {
        tokens.layout.wide_icon_placeholder_size
    };
    icon_in(
        ui,
        response.id.with("placeholder"),
        Rect::from_center_size(rect.center(), Vec2::splat(glyph)),
        icon,
        tokens.palette.text_disabled,
    );
    let label = name.unwrap_or("Image").to_owned();
    let description = description.to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_description(description);
    });
    response
}

// ---------------------------------------------------------------------------
// Animations
// ---------------------------------------------------------------------------

/// Implicit enter/exit animation for a page or panel, driven by [`crate::tokens::MotionTokens`].
///
/// Returns the current progress in `0.0..=1.0`; the caller offsets/opacity-blends its content with
/// it. With reduced motion the duration is zero and this returns the end state immediately.
#[must_use]
pub fn page_transition(ui: &Ui, id: Id, visible: bool, tokens: &ThemeTokens) -> f32 {
    animation::progress(ui, id.with("page-transition"), visible, Transition::Page, tokens)
}

/// Menu / flyout enter animation progress (`fast_ms`).
#[must_use]
pub fn flyout_transition(ui: &Ui, id: Id, open: bool, tokens: &ThemeTokens) -> f32 {
    animation::progress(ui, id.with("flyout-transition"), open, Transition::Flyout, tokens)
}

/// List item reveal progress (`item_ms`), used for staggered entrance.
#[must_use]
pub fn item_reveal(ui: &Ui, id: Id, revealed: bool, tokens: &ThemeTokens) -> f32 {
    animation::progress(ui, id.with("item-reveal"), revealed, Transition::Item, tokens)
}

/// Applies an entrance offset and opacity to `rect` from an animation progress.
#[must_use]
pub fn entrance_rect(rect: Rect, progress: f32, offset: f32) -> Rect {
    let progress = progress.clamp(0.0, 1.0);
    rect.translate(Vec2::new(0.0, (1.0 - progress) * offset))
}

/// The colour of a progress bar track for a token set (exposed for tests).
#[must_use]
pub fn track_color(tokens: &ThemeTokens) -> Rgba {
    tokens.palette.control_secondary
}

/// The fill colour of a progress bar for a severity and token set.
#[must_use]
pub fn progress_fill(tokens: &ThemeTokens, severity: InfoBarSeverity) -> Rgba {
    severity.color(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_two_words() {
        assert_eq!(initials_of("Taylor Swift"), "TS");
        assert_eq!(initials_of("Adele"), "A");
        assert_eq!(initials_of("  "), "?");
        assert_eq!(initials_of("the weeknd"), "TW");
    }

    #[test]
    fn entrance_rect_moves_up_into_place() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0));
        assert_eq!(entrance_rect(rect, 0.0, 12.0).min.y, 12.0);
        assert_eq!(entrance_rect(rect, 1.0, 12.0).min.y, 0.0);
        assert_eq!(entrance_rect(rect, 0.5, 12.0).min.y, 6.0);
    }
}
