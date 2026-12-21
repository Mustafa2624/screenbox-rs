//! `ScrollViewer`: a Fluent-styled scroll container with thin overlay scrollbars and edge fades.
//!
//! Upstream `ScrollViewer` appears in 9 XAML files (settings page, folder views, search results, the
//! play queue). WinUI scroll bars are thin and collapse to an indicator at rest; this wrapper sets
//! egui's floating bar to 6 pt with the palette's stroke/text colours, optionally fades the content
//! edges into the window background, and offers a virtualization pass-through
//! ([`ScrollView::show_viewport`]) plus a row-virtualizing helper for long lists.

use egui::{
    Align2, CornerRadius, Id, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
    containers::scroll_area::ScrollBarVisibility,
};

use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::style::text_at;

/// Scroll bar thickness in logical points (WinUI resting bar is 2 pt, the hover bar 6 pt).
pub const BAR_WIDTH: f32 = 6.0;
/// Height of the edge fade strip.
pub const EDGE_FADE: f32 = 16.0;

/// Scroll axis of a [`ScrollView`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScrollAxis {
    /// Vertical scrolling only.
    Vertical,
    /// Horizontal scrolling only.
    Horizontal,
    /// Both directions.
    Both,
}

/// A Fluent scroll container.
#[derive(Debug)]
pub struct ScrollView<'a> {
    id_salt: &'a str,
    axis: ScrollAxis,
    max_height: Option<f32>,
    max_width: Option<f32>,
    edge_fade: bool,
    margin: Option<Margin>,
    auto_shrink: bool,
    bar_visibility: ScrollBarVisibility,
}

impl<'a> ScrollView<'a> {
    /// Creates a vertical scroll view.
    #[must_use]
    pub const fn vertical(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            axis: ScrollAxis::Vertical,
            max_height: None,
            max_width: None,
            edge_fade: false,
            margin: None,
            auto_shrink: true,
            bar_visibility: ScrollBarVisibility::VisibleWhenNeeded,
        }
    }

    /// Creates a horizontal scroll view.
    #[must_use]
    pub const fn horizontal(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            axis: ScrollAxis::Horizontal,
            max_height: None,
            max_width: None,
            edge_fade: false,
            margin: None,
            auto_shrink: true,
            bar_visibility: ScrollBarVisibility::VisibleWhenNeeded,
        }
    }

    /// Creates a two-axis scroll view.
    #[must_use]
    pub const fn both(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            axis: ScrollAxis::Both,
            max_height: None,
            max_width: None,
            edge_fade: false,
            margin: None,
            auto_shrink: true,
            bar_visibility: ScrollBarVisibility::VisibleWhenNeeded,
        }
    }

    /// Limits the height (enables vertical scrolling inside).
    #[must_use]
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Limits the width.
    #[must_use]
    pub const fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }

    /// Paints background-coloured fades at the scrolling edges.
    #[must_use]
    pub const fn edge_fade(mut self, edge_fade: bool) -> Self {
        self.edge_fade = edge_fade;
        self
    }

    /// Sets the content margin.
    #[must_use]
    pub const fn margin(mut self, margin: Margin) -> Self {
        self.margin = Some(margin);
        self
    }

    /// Shrinks to the content when true (the default); fills the available space otherwise.
    #[must_use]
    pub const fn auto_shrink(mut self, auto_shrink: bool) -> Self {
        self.auto_shrink = auto_shrink;
        self
    }

    /// Forces the scroll bar always visible or hidden.
    #[must_use]
    pub const fn bar_visibility(mut self, visibility: ScrollBarVisibility) -> Self {
        self.bar_visibility = visibility;
        self
    }

    /// Builds the configured [`ScrollArea`] (shared by both show methods).
    fn area(&self) -> ScrollArea {
        let base = match self.axis {
            ScrollAxis::Vertical => ScrollArea::vertical(),
            ScrollAxis::Horizontal => ScrollArea::horizontal(),
            ScrollAxis::Both => ScrollArea::both(),
        };
        let mut area = base
            .id_salt(("scroll-view", self.id_salt))
            .auto_shrink([self.auto_shrink, self.auto_shrink])
            .scroll_bar_visibility(self.bar_visibility);
        if let Some(height) = self.max_height {
            area = area.max_height(height);
        }
        if let Some(width) = self.max_width {
            area = area.max_width(width);
        }
        area
    }

    /// Shows the content and returns its value.
    pub fn show<R>(self, ui: &mut Ui, tokens: &ThemeTokens, content: impl FnOnce(&mut Ui) -> R) -> R {
        let axis = self.axis;
        let edge_fade = self.edge_fade;
        let margin = self.margin;
        let mut inner = None;
        let mut rect = Rect::ZERO;
        with_scroll_style(ui, tokens, |ui| {
            let area = self.area();
            let output = area.show(ui, |ui| match margin {
                Some(margin) => {
                    let mut child = ui.new_child(
                        UiBuilder::new()
                            .max_rect(
                                ui.available_rect_before_wrap()
                                    .shrink2(Vec2::new(f32::from(margin.left), f32::from(margin.top))),
                            )
                            .id_salt("content"),
                    );
                    let value = content(&mut child);
                    ui.advance_cursor_after_rect(child.min_rect());
                    value
                }
                None => content(ui),
            });
            inner = Some(output.inner);
            rect = output.inner_rect;
        });
        if edge_fade {
            paint_edge_fades(ui, rect, tokens, axis);
        }
        inner.expect("ScrollView::show always runs its content")
    }

    /// Shows only the visible part of a virtualized content area.
    pub fn show_viewport<R>(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        content: impl FnOnce(&mut Ui, Rect) -> R,
    ) -> R {
        let axis = self.axis;
        let edge_fade = self.edge_fade;
        let mut inner = None;
        let mut rect = Rect::ZERO;
        with_scroll_style(ui, tokens, |ui| {
            let area = self.area();
            let output = area.show_viewport(ui, |ui, viewport| content(ui, viewport));
            inner = Some(output.inner);
            rect = output.inner_rect;
        });
        if edge_fade {
            paint_edge_fades(ui, rect, tokens, axis);
        }
        inner.expect("ScrollView::show_viewport always runs its content")
    }

    /// Shows `rows` virtualized rows of a fixed height (only visible rows are built).
    pub fn show_rows<R>(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        row_height: f32,
        rows: usize,
        content: impl FnOnce(&mut Ui, std::ops::Range<usize>) -> R,
    ) -> R {
        let axis = self.axis;
        let edge_fade = self.edge_fade;
        let mut inner = None;
        let mut rect = Rect::ZERO;
        with_scroll_style(ui, tokens, |ui| {
            let area = self.area();
            let output = area.show_rows(ui, row_height, rows, content);
            inner = Some(output.inner);
            rect = output.inner_rect;
        });
        if edge_fade {
            paint_edge_fades(ui, rect, tokens, axis);
        }
        inner.expect("ScrollView::show_rows always runs its content")
    }
}

/// Applies the Fluent scroll-bar style for the duration of `content`.
fn with_scroll_style(ui: &mut Ui, tokens: &ThemeTokens, content: impl FnOnce(&mut Ui)) {
    let mut style = egui::Style::clone(ui.style());
    let palette = tokens.palette;
    style.spacing.scroll.bar_width = BAR_WIDTH;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_inner_margin = 2.0;
    style.spacing.scroll.bar_outer_margin = 0.0;
    style.spacing.scroll.floating_width = BAR_WIDTH;
    style.visuals.widgets.inactive.bg_fill = palette.stroke_secondary.to_color32();
    style.visuals.widgets.hovered.bg_fill = palette.text_secondary.to_color32();
    style.visuals.widgets.active.bg_fill = palette.text_primary.to_color32();
    style.visuals.extreme_bg_color = palette.background.to_color32();
    ui.scope_builder(UiBuilder::new().style(style), content);
}

/// Paints soft background-coloured strips at the scrolling edges.
fn paint_edge_fades(ui: &Ui, rect: Rect, tokens: &ThemeTokens, axis: ScrollAxis) {
    if !rect.is_positive() {
        return;
    }
    let base = tokens.palette.background;
    let painter = ui.painter();
    let steps = 6;
    let strip = |alpha: f32| Rgba::new(base.r, base.g, base.b, (alpha * 255.0).round() as u8).to_color32();
    let vertical = matches!(axis, ScrollAxis::Vertical | ScrollAxis::Both);
    let horizontal = matches!(axis, ScrollAxis::Horizontal | ScrollAxis::Both);
    for step in 0..steps {
        let alpha = 0.30 * (1.0 - step as f32 / steps as f32);
        let thickness = EDGE_FADE / steps as f32;
        if vertical {
            let top = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + thickness * step as f32),
                Vec2::new(rect.width(), thickness),
            );
            let bottom = Rect::from_min_size(
                Pos2::new(rect.left(), rect.bottom() - thickness * (step + 1) as f32),
                Vec2::new(rect.width(), thickness),
            );
            painter.rect_filled(top, 0, strip(alpha));
            painter.rect_filled(bottom, 0, strip(alpha));
        }
        if horizontal {
            let left = Rect::from_min_size(
                Pos2::new(rect.left() + thickness * step as f32, rect.top()),
                Vec2::new(thickness, rect.height()),
            );
            let right = Rect::from_min_size(
                Pos2::new(rect.right() - thickness * (step + 1) as f32, rect.top()),
                Vec2::new(thickness, rect.height()),
            );
            painter.rect_filled(left, 0, strip(alpha));
            painter.rect_filled(right, 0, strip(alpha));
        }
    }
}

/// Draws a scroll-bar thumb for the gallery's scroll preview.
pub fn scrollbar_thumb(ui: &Ui, track: Rect, offset: f32, viewport: f32, content: f32, tokens: &ThemeTokens) {
    if content <= viewport || viewport <= 0.0 {
        return;
    }
    let proportion = (viewport / content).clamp(0.05, 1.0);
    let thumb_height = (track.height() * proportion).max(24.0);
    let max_offset = (content - viewport).max(1.0);
    let y = track.top() + (track.height() - thumb_height) * (offset / max_offset).clamp(0.0, 1.0);
    let thumb = Rect::from_min_size(
        Pos2::new(track.right() - BAR_WIDTH, y),
        Vec2::new(BAR_WIDTH, thumb_height),
    );
    ui.painter()
        .rect_filled(thumb, CornerRadius::same(3), tokens.palette.stroke.to_color32());
}

/// The edge-fade colour at a given strength (`0.0..=1.0`), exposed for tests.
#[must_use]
pub fn edge_fade_color(tokens: &ThemeTokens, strength: f32) -> Rgba {
    let base = tokens.palette.background;
    let alpha = (0.30 * strength.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba::new(base.r, base.g, base.b, alpha)
}

/// A sticky section header for a scrolling settings page.
pub fn sticky_section_header(ui: &mut Ui, tokens: &ThemeTokens, label: &str) -> Rect {
    let style = TextRole::BodyStrong.style();
    let height = 32.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0, tokens.palette.background.to_color32());
    let _ = text_at(
        ui,
        Id::unique(("section-header", label)).with("text"),
        Pos2::new(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        &style,
        tokens.palette.text_secondary,
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, tokens.palette.stroke.to_color32()),
    );
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{SystemAppearance, Theme, ThemeTokens};

    #[test]
    fn edge_fade_alpha_grows_with_strength() {
        let tokens = ThemeTokens::resolve(Theme::Light, SystemAppearance::default());
        let weak = edge_fade_color(&tokens, 0.0);
        let strong = edge_fade_color(&tokens, 1.0);
        assert_eq!(weak.a, 0);
        assert!(strong.a > 60 && strong.a < 90, "alpha {}", strong.a);
        assert_eq!(strong.r, tokens.palette.background.r);
    }

    #[test]
    fn thumb_is_hidden_when_content_fits() {
        // No panic and no painting when the content fits the viewport.
        let tokens = ThemeTokens::resolve(Theme::Dark, SystemAppearance::default());
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let track = Rect::from_min_size(Pos2::ZERO, Vec2::new(12.0, 200.0));
            scrollbar_thumb(ui, track, 0.0, 200.0, 100.0, &tokens);
        });
        output.drop_without_applying_deltas();
    }
}
