//! Feedback and media surfaces: `ProgressBar`, `ProgressRing`, `InfoBar`, `TeachingTip`,
//! `PersonPicture`, `Image` and the animation helpers.
//!
//! Upstream: `Screenbox/Styles/Progress.xaml` (`ProgressBarTrackHeight` 2,
//! `ChapterProgressBarStyle`, 167 ms colour transitions), `Screenbox/Controls/ErrorInfo.xaml`,
//! `Screenbox/Controls/NotificationView.xaml`, `Screenbox/Controls/CommonGridViewItem.xaml` (the
//! circular placeholder that stands in for `PersonPicture`), and the thumbnail `Image` elements in
//! the grid templates.

use egui::{
    Align2, Color32, CornerRadius, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui, Vec2,
    WidgetInfo, accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::animation::{self, Transition, ambient_phase, drive_ambient};
use super::style::{self, draw_focus_ring, focus_on_click, icon_in, text_at, text_in, text_size};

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
            for (sweeps, offset) in [(1_u32, 0.0_f32), (2, 0.5)] {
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
        let value = f64::from(self.value.clamp(0.0, 1.0)) * 100.0;
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, "");
            info.value = Some(value);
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
fn arc(painter: &egui::Painter, centre: Pos2, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
    let steps = 24;
    let mut points = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        let angle = start + sweep * (step as f32 / steps as f32);
        points.push(Pos2::new(
            centre.x + radius * angle.cos(),
            centre.y + radius * angle.sin(),
        ));
    }
    for pair in points.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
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
        }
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
        let title_size = text_size(ui, self.title, &body_style, palette.text_primary);
        let message_size = text_size(ui, self.message, &caption_style, palette.text_secondary);
        let height = (title_size.y + message_size.y + 24.0).max(tokens.layout.control_height_large + 16.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let corner = CornerRadius::same(tokens.radii.control);
        let colour = self.severity.color(tokens);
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
            super::selection::draw_check(ui.painter(), marker_rect, colour);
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
        let text_left = rect.left() + 36.0;
        let action_width = self.action.map(|_| 96.0).unwrap_or(0.0);
        let close_width = if self.closable {
            tokens.layout.control_height_small
        } else {
            0.0
        };
        let text_right = rect.right() - 12.0 - action_width - close_width;
        let title_rect = Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 8.0),
            Pos2::new(text_right, rect.top() + 8.0 + title_size.y),
        );
        text_in(
            ui,
            response.id.with("title"),
            title_rect,
            Align2::LEFT_TOP,
            self.title,
            &body_style,
            palette.text_primary,
        );
        let message_rect = Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 8.0 + title_size.y),
            Pos2::new(text_right, rect.bottom() - 8.0),
        );
        text_in(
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
                Pos2::new(rect.right() - 12.0 - close_width - 40.0, rect.center().y),
                Vec2::new(80.0, tokens.layout.control_height_small),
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
            let action_style = TextRole::BodyStrong.style();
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
            close.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close"));
            if close.clicked() {
                outcome.closed = true;
            }
        }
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
#[derive(Clone, Debug, Default)]
pub struct TeachingTipOutcome {
    /// `true` when the primary command was pressed.
    pub primary: bool,
    /// `true` when the close command was pressed.
    pub closed: bool,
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

    /// Shows the tip anchored below `target`.
    pub fn show(self, ctx: &egui::Context, tokens: &ThemeTokens, target: &Response) -> TeachingTipOutcome {
        let mut outcome = TeachingTipOutcome::default();
        let palette = tokens.palette;
        let id = target.id.with("teaching-tip");
        let anchor = target.rect.left_bottom() + Vec2::new(0.0, 8.0);
        let title_style = TextRole::BodyStrong.style();
        let body_style = TextRole::Caption.style();
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(palette.card.composite_over(palette.background).to_color32())
                    .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
                    .corner_radius(CornerRadius::same(tokens.radii.large))
                    .inner_margin(egui::Margin::same(16))
                    .shadow(style::shadow(tokens, tokens.elevation.flyout));
                frame.show(ui, |ui| {
                    ui.set_width(self.width);
                    let size = text_size(ui, self.title, &title_style, palette.text_primary);
                    let (title_rect, _) =
                        ui.allocate_exact_size(Vec2::new(self.width, size.y), Sense::hover());
                    text_at(
                        ui,
                        id.with("title"),
                        title_rect.left_center(),
                        Align2::LEFT_CENTER,
                        self.title,
                        &title_style,
                        palette.text_primary,
                    );
                    let body_size = text_size(ui, self.body, &body_style, palette.text_secondary);
                    let (body_rect, _) =
                        ui.allocate_exact_size(Vec2::new(self.width, body_size.y), Sense::hover());
                    text_in(
                        ui,
                        id.with("body"),
                        body_rect,
                        Align2::LEFT_TOP,
                        self.body,
                        &body_style,
                        palette.text_secondary,
                    );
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
                });
            });
        outcome
    }
}

// ---------------------------------------------------------------------------
// PersonPicture
// ---------------------------------------------------------------------------

/// A circular avatar: initials over an accent-derived fill, or a texture when one is available.
#[derive(Clone, Debug)]
pub struct PersonPicture<'a> {
    name: &'a str,
    size: f32,
    texture: Option<TextureId>,
    icon: Option<Icon>,
}

impl<'a> PersonPicture<'a> {
    /// Creates an avatar for `name` (initials are derived from it).
    #[must_use]
    pub const fn new(name: &'a str) -> Self {
        Self {
            name,
            size: 40.0,
            texture: None,
            icon: None,
        }
    }

    /// Sets the diameter.
    #[must_use]
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Draws a texture (album art) instead of initials.
    #[must_use]
    pub const fn texture(mut self, texture: TextureId) -> Self {
        self.texture = Some(texture);
        self
    }

    /// Draws an icon instead of initials (artist placeholder).
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows the avatar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::hover());
        let centre = rect.center();
        let radius = self.size / 2.0;
        if let Some(texture) = self.texture {
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ui.painter().image(texture, rect, uv, Color32::WHITE);
        } else {
            // Initials on an accent-tinted disc, like WinUI's `PersonPicture` fallback.
            let fill = tokens.palette.accent.to_color32().gamma_multiply(0.18);
            ui.painter().circle_filled(centre, radius, fill);
            if let Some(icon) = self.icon {
                icon_in(
                    ui,
                    response.id.with("icon"),
                    Rect::from_center_size(centre, Vec2::splat(self.size * 0.5)),
                    icon,
                    tokens.palette.accent,
                );
            } else {
                let initials = initials_of(self.name);
                let style = TextRole::BodyStrong.style();
                text_at(
                    ui,
                    response.id.with("initials"),
                    centre,
                    Align2::CENTER_CENTER,
                    &initials,
                    &style,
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
        }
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
                let uv = match self.fit {
                    ImageFit::Cover | ImageFit::Fill => Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    ImageFit::Contain => Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                };
                ui.painter().image(texture, rect, uv, Color32::WHITE);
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
        response.widget_info(|| WidgetInfo::new(Role::Image));
        response
    }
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
