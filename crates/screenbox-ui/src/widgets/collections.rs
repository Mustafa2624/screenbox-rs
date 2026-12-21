//! Collections: virtualized `ListView`, `GridView`, grouped list and the item container.
//!
//! Upstream: `Screenbox/Styles/ItemContainer.xaml` (`MediaListViewItemStyle` MinHeight 44,
//! `MediaGridViewItemStyle` with the 8 pt `MediaItemCornerRadius`), `Screenbox/Templates/*`
//! (`GridViewItemTemplates`, `GroupedViewTemplates`), `Screenbox/Controls/MediaListViewItem.xaml`,
//! `CommonGridViewItem.xaml` and `Screenbox/Pages/*` (`ListView` 13 uses, `GridView` 18 uses,
//! `ItemsRepeater` 4 uses for the home sections).
//!
//! Every collection is virtualized through [`egui::ScrollArea::show_rows`] or `show_viewport`, so a
//! 10,000-row library builds only the visible rows each frame. The grid computes its column count
//! from the available width and the 168x160 (`LayoutTokens::grid_item_width` /
//! `grid_item_thumbnail_height`) or 232x128 wide item size, and virtualizes by row.

use egui::{
    Align2, CornerRadius, Id, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, accesskit::Role,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::{TextRole, TextStyle};

use super::animation::{self, Transition};
use super::style::{
    self, State, Variant, allocate_control, control_colors, draw_focus_ring, focus_on_click, icon_in,
    text_at, text_in, text_size,
};

/// Row height of the compact media list (`MediaListViewItemStyle` MinHeight 44 plus spacing).
pub const LIST_ROW_HEIGHT: f32 = 48.0;

/// Which item layout a [`GridView`] uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridLayout {
    /// 168x160 cards (media thumbnails).
    Standard,
    /// 232x128 wide cards (videos and albums).
    Wide,
}

impl GridLayout {
    /// Item width and thumbnail height for this layout.
    #[must_use]
    pub fn size(self, tokens: &ThemeTokens) -> Vec2 {
        match self {
            Self::Standard => Vec2::new(
                tokens.layout.grid_item_width,
                tokens.layout.grid_item_thumbnail_height,
            ),
            Self::Wide => Vec2::new(
                tokens.layout.wide_grid_item_width,
                tokens.layout.wide_grid_item_thumbnail_height,
            ),
        }
    }

    /// Total row height including the two caption lines and spacing.
    #[must_use]
    pub fn row_height(self, tokens: &ThemeTokens) -> f32 {
        self.size(tokens).y + 44.0
    }
}

/// Selection mode of a collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    /// One item at a time.
    Single,
    /// Multiple items; clicking toggles membership.
    Multiple,
    /// No selection (read-only lists).
    None,
}

/// What the user did in a collection this frame.
#[derive(Clone, Debug, Default)]
pub struct CollectionOutcome {
    /// Index activated (click or Enter) this frame.
    pub activated: Option<usize>,
    /// Index whose selection was toggled this frame.
    pub toggled: Option<usize>,
    /// Index right-clicked this frame (context-menu anchor).
    pub context: Option<usize>,
    /// `true` when the item under the pointer was hovered this frame (for the gallery's hover demo).
    pub hovered: Option<usize>,
}

/// One list row: leading icon or thumbnail placeholder, title, optional subtitle and trailing text.
#[derive(Clone, Debug)]
pub struct ListRow<'a> {
    /// Primary text.
    pub title: &'a str,
    /// Secondary text (artist, path, duration).
    pub subtitle: Option<&'a str>,
    /// Trailing text (duration, size).
    pub trailing: Option<&'a str>,
    /// Leading icon when there is no thumbnail.
    pub icon: Option<Icon>,
    /// `true` when the item is playing (shows the playing glyph).
    pub playing: bool,
}

impl<'a> ListRow<'a> {
    /// Creates a row with a title.
    #[must_use]
    pub const fn new(title: &'a str) -> Self {
        Self {
            title,
            subtitle: None,
            trailing: None,
            icon: None,
            playing: false,
        }
    }

    /// Adds a subtitle.
    #[must_use]
    pub const fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// Adds trailing text.
    #[must_use]
    pub const fn trailing(mut self, trailing: &'a str) -> Self {
        self.trailing = Some(trailing);
        self
    }

    /// Adds a leading icon.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Marks the row as the playing item.
    #[must_use]
    pub const fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }
}

/// A virtualized `ListView` over `rows.len()` items.
///
/// `row(index)` builds the row description for an index; only visible indices are requested, so the
/// closure may format text (it runs for ~15 rows per frame at 720 pt).
#[derive(Debug)]
pub struct ListView<'a> {
    id_salt: &'a str,
    count: usize,
    row_height: f32,
    selection: SelectionMode,
    max_height: Option<f32>,
    empty_text: &'a str,
}

impl<'a> ListView<'a> {
    /// Creates a list of `count` rows.
    #[must_use]
    pub const fn new(id_salt: &'a str, count: usize) -> Self {
        Self {
            id_salt,
            count,
            row_height: LIST_ROW_HEIGHT,
            selection: SelectionMode::Single,
            max_height: None,
            empty_text: "Nothing here yet",
        }
    }

    /// Overrides the row height.
    #[must_use]
    pub const fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// Sets the selection mode.
    #[must_use]
    pub const fn selection(mut self, mode: SelectionMode) -> Self {
        self.selection = mode;
        self
    }

    /// Limits the height (the list scrolls inside).
    #[must_use]
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Text shown when the list is empty.
    #[must_use]
    pub const fn empty_text(mut self, text: &'a str) -> Self {
        self.empty_text = text;
        self
    }

    /// Shows the list. `selected` holds the selected indices; `row` describes one index.
    pub fn show<'r>(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        selected: &[usize],
        mut row: impl FnMut(usize) -> ListRow<'r>,
    ) -> CollectionOutcome {
        let mut outcome = CollectionOutcome::default();
        let id = ui.make_persistent_id(("list", self.id_salt));
        if self.count == 0 {
            empty_state(ui, tokens, self.empty_text);
            return outcome;
        }
        let mut area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, self.max_height.is_none()]);
        if let Some(height) = self.max_height {
            area = area.max_height(height);
        }
        area.show_rows(ui, self.row_height, self.count, |ui, range| {
            for index in range {
                let row = row(index);
                let is_selected = selected.contains(&index);
                let result = list_row(
                    ui,
                    id.with(("row", index)),
                    &row,
                    self.row_height,
                    is_selected,
                    tokens,
                );
                if result.hovered {
                    outcome.hovered = Some(index);
                }
                if result.clicked {
                    if self.selection == SelectionMode::Multiple {
                        outcome.toggled = Some(index);
                    } else {
                        outcome.activated = Some(index);
                    }
                }
                if result.secondary_clicked {
                    outcome.context = Some(index);
                }
                if result.activated_by_key {
                    outcome.activated = Some(index);
                }
            }
        });
        outcome
    }
}

/// One list row's interaction result.
#[derive(Clone, Copy, Debug, Default)]
struct RowResult {
    clicked: bool,
    secondary_clicked: bool,
    activated_by_key: bool,
    hovered: bool,
}

fn list_row(
    ui: &mut Ui,
    id: Id,
    row: &ListRow<'_>,
    height: f32,
    selected: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let width = ui.available_width();
    let (rect, response) = allocate_control(ui, Vec2::new(width, height), Sense::click(), true);
    list_row_response(ui, id, rect, response, row, selected, tokens)
}

/// A list row painted at an explicit rect, for containers that lay rows out themselves (the grouped
/// list). Avoiding `ui.new_child` per row matters: each child UI allocates a stack entry in egui,
/// which showed up as one allocation per row in the allocation bench.
fn list_row_at(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    row: &ListRow<'_>,
    selected: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let response = ui.interact(rect, id, Sense::click());
    list_row_response(ui, id, rect, response, row, selected, tokens)
}

fn list_row_response(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    response: Response,
    row: &ListRow<'_>,
    selected: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let palette = tokens.palette;
    focus_on_click(&response);
    let state = State::of(&response);
    let hover_t = animation::progress(
        ui,
        id.with("hover"),
        state.is_interacting() && !selected,
        Transition::Item,
        tokens,
    );
    let highlight = rect.shrink2(Vec2::new(4.0, 1.0));
    let fill = if selected {
        palette.control_secondary
    } else {
        style::mix(Rgba::new(0, 0, 0, 0), palette.control, hover_t)
    };
    if fill.a != 0 {
        ui.painter().rect_filled(
            highlight,
            CornerRadius::same(tokens.radii.medium),
            fill.to_color32(),
        );
    }
    if selected {
        // A 2 pt accent bar marks the selected row.
        let bar = Rect::from_min_max(
            Pos2::new(highlight.left(), highlight.top() + 6.0),
            Pos2::new(highlight.left() + 3.0, highlight.bottom() - 6.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), palette.accent.to_color32());
    }
    let mut x = highlight.left() + 10.0;
    let icon = row.icon.or(if row.playing {
        Some(Icon::StatusPlaying)
    } else {
        None
    });
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(Pos2::new(x + 12.0, highlight.center().y), Vec2::splat(24.0));
        icon_in(
            ui,
            id.with("icon"),
            icon_rect,
            icon,
            if row.playing {
                palette.accent
            } else {
                palette.text_secondary
            },
        );
        x += 32.0;
    }
    let trailing_width = row
        .trailing
        .map(|text| text_size(ui, text, &TextRole::Caption.style(), palette.text_secondary).x + 16.0)
        .unwrap_or(8.0);
    let text_right = highlight.right() - trailing_width;
    let style = TextRole::Body.style();
    if let Some(subtitle) = row.subtitle {
        let two_line = Rect::from_min_max(
            Pos2::new(x, highlight.top() + 6.0),
            Pos2::new(text_right, highlight.bottom()),
        );
        text_in(
            ui,
            id.with("title"),
            two_line,
            Align2::LEFT_TOP,
            row.title,
            &style,
            palette.text_primary,
        );
        let caption = TextRole::Caption.style();
        let second = Rect::from_min_max(
            Pos2::new(x, highlight.center().y + 2.0),
            Pos2::new(text_right, highlight.bottom()),
        );
        text_in(
            ui,
            id.with("subtitle"),
            second,
            Align2::LEFT_TOP,
            subtitle,
            &caption,
            palette.text_secondary,
        );
    } else {
        text_at(
            ui,
            id.with("title"),
            Pos2::new(x, highlight.center().y),
            Align2::LEFT_CENTER,
            row.title,
            &style,
            palette.text_primary,
        );
    }
    if let Some(trailing) = row.trailing {
        let caption = TextRole::Caption.style();
        text_at(
            ui,
            id.with("trailing"),
            Pos2::new(highlight.right() - 8.0, highlight.center().y),
            Align2::RIGHT_CENTER,
            trailing,
            &caption,
            palette.text_secondary,
        );
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), highlight, tokens);
    }
    let title = row.title;
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, title));
    RowResult {
        clicked: response.clicked(),
        secondary_clicked: response.secondary_clicked(),
        activated_by_key: response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)),
        hovered: response.hovered(),
    }
}

/// One grid card.
#[derive(Clone, Debug)]
pub struct GridItem<'a> {
    /// Caption title.
    pub title: &'a str,
    /// Secondary caption.
    pub subtitle: Option<&'a str>,
    /// Placeholder glyph drawn in the thumbnail area.
    pub icon: Option<Icon>,
    /// Accent text (e.g. "Playing").
    pub badge: Option<&'a str>,
}

impl<'a> GridItem<'a> {
    /// Creates a card with a title.
    #[must_use]
    pub const fn new(title: &'a str) -> Self {
        Self {
            title,
            subtitle: None,
            icon: None,
            badge: None,
        }
    }

    /// Adds a subtitle.
    #[must_use]
    pub const fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// Sets the placeholder glyph.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds an accent badge.
    #[must_use]
    pub const fn badge(mut self, badge: &'a str) -> Self {
        self.badge = Some(badge);
        self
    }
}

/// A virtualized `GridView`.
#[derive(Debug)]
pub struct GridView<'a> {
    id_salt: &'a str,
    count: usize,
    layout: GridLayout,
    selection: SelectionMode,
    max_height: Option<f32>,
    empty_text: &'a str,
    min_columns: usize,
}

impl<'a> GridView<'a> {
    /// Creates a grid of `count` cards.
    #[must_use]
    pub const fn new(id_salt: &'a str, count: usize) -> Self {
        Self {
            id_salt,
            count,
            layout: GridLayout::Standard,
            selection: SelectionMode::Single,
            max_height: None,
            empty_text: "Nothing here yet",
            min_columns: 1,
        }
    }

    /// Selects the card layout.
    #[must_use]
    pub const fn layout(mut self, layout: GridLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Sets the selection mode.
    #[must_use]
    pub const fn selection(mut self, mode: SelectionMode) -> Self {
        self.selection = mode;
        self
    }

    /// Limits the height.
    #[must_use]
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Text shown when empty.
    #[must_use]
    pub const fn empty_text(mut self, text: &'a str) -> Self {
        self.empty_text = text;
        self
    }

    /// Forces at least this many columns.
    #[must_use]
    pub fn min_columns(mut self, columns: usize) -> Self {
        self.min_columns = columns.max(1);
        self
    }

    /// The number of columns this grid will use for the current width.
    #[must_use]
    pub fn columns(&self, ui: &Ui, tokens: &ThemeTokens) -> usize {
        let item = self.layout.size(tokens).x;
        let available = ui.available_width().max(item);
        let columns = ((available + 12.0) / (item + 12.0)).floor() as usize;
        columns.max(self.min_columns)
    }

    /// Shows the grid; `item(index)` describes one card.
    pub fn show<'r>(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        selected: &[usize],
        mut item: impl FnMut(usize) -> GridItem<'r>,
    ) -> CollectionOutcome {
        let mut outcome = CollectionOutcome::default();
        let id = ui.make_persistent_id(("grid", self.id_salt));
        if self.count == 0 {
            empty_state(ui, tokens, self.empty_text);
            return outcome;
        }
        let columns = self.columns(ui, tokens);
        let row_height = self.layout.row_height(tokens);
        let rows = self.count.div_ceil(columns);
        let mut area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, self.max_height.is_none()]);
        if let Some(height) = self.max_height {
            area = area.max_height(height);
        }
        let card = self.layout.size(tokens);
        let gap = 12.0;
        area.show_rows(ui, row_height, rows, |ui, range| {
            for row_index in range {
                // One allocation per row for the row band; each card is placed at its computed x.
                // (An `ui.horizontal` + `spacing_mut` per row boxed a closure and deep-cloned the
                // style per row, which the allocation bench attributed to the grid.)
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height), Sense::hover());
                for column in 0..columns {
                    let index = row_index * columns + column;
                    if index >= self.count {
                        break;
                    }
                    let cell = Rect::from_min_size(
                        Pos2::new(row_rect.left() + column as f32 * (card.x + gap), row_rect.top()),
                        Vec2::new(card.x, row_height),
                    );
                    let card_data = item(index);
                    let is_selected = selected.contains(&index);
                    let result = grid_card(
                        ui,
                        id.with(("card", index)),
                        cell,
                        &card_data,
                        card,
                        is_selected,
                        tokens,
                    );
                    if result.hovered {
                        outcome.hovered = Some(index);
                    }
                    if result.clicked {
                        if self.selection == SelectionMode::Multiple {
                            outcome.toggled = Some(index);
                        } else {
                            outcome.activated = Some(index);
                        }
                    }
                    if result.secondary_clicked {
                        outcome.context = Some(index);
                    }
                    if result.activated_by_key {
                        outcome.activated = Some(index);
                    }
                }
            }
        });
        outcome
    }
}

fn grid_card(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    item: &GridItem<'_>,
    size: Vec2,
    selected: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let palette = tokens.palette;
    let response = ui.interact(rect, id, Sense::click());
    focus_on_click(&response);
    let state = State::of(&response);
    let hover_t = animation::progress(
        ui,
        id.with("hover"),
        state.is_interacting(),
        Transition::Item,
        tokens,
    );
    // Pressed cards scale down slightly (`GridViewItemPressedScale`).
    let scale = 1.0 - 0.02 * if state == State::Pressed { 1.0 } else { 0.0 };
    let card_rect = Rect::from_min_size(rect.min, size);
    let card_rect = Rect::from_center_size(card_rect.center(), card_rect.size() * scale);
    let corner = CornerRadius::same(tokens.radii.medium);
    let fill = if selected {
        palette.accent.to_color32().gamma_multiply(0.35)
    } else {
        palette.control.to_color32()
    };
    ui.painter().rect_filled(card_rect, corner, fill);
    if selected {
        ui.painter().rect_stroke(
            card_rect,
            corner,
            Stroke::new(2.0, palette.accent.to_color32()),
            StrokeKind::Inside,
        );
    } else if state.is_interacting() {
        ui.painter().rect_stroke(
            card_rect,
            corner,
            Stroke::new(1.0, palette.stroke.to_color32()),
            StrokeKind::Inside,
        );
    }
    if let Some(icon) = item.icon {
        let placeholder = if size.y > 140.0 {
            tokens.layout.icon_placeholder_size
        } else {
            tokens.layout.wide_icon_placeholder_size
        };
        icon_in(
            ui,
            id.with("placeholder"),
            Rect::from_center_size(card_rect.center(), Vec2::splat(placeholder)),
            icon,
            palette.text_disabled,
        );
    }
    if let Some(badge) = item.badge.filter(|badge| !badge.is_empty()) {
        let style = TextRole::Caption.style();
        let size = text_size(ui, badge, &style, palette.on_accent);
        let pill = Rect::from_min_size(
            Pos2::new(card_rect.left() + 8.0, card_rect.bottom() - 26.0),
            Vec2::new(size.x + 12.0, 18.0),
        );
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(tokens.radii.circular),
            palette.accent.to_color32(),
        );
        text_at(
            ui,
            id.with("badge"),
            pill.center(),
            Align2::CENTER_CENTER,
            badge,
            &style,
            palette.on_accent,
        );
    }
    let caption_style = TextRole::Body.style();
    let caption_rect = Rect::from_min_max(
        Pos2::new(rect.left(), card_rect.bottom() + 4.0),
        Pos2::new(rect.right(), rect.bottom()),
    );
    text_in(
        ui,
        id.with("title"),
        caption_rect,
        Align2::LEFT_TOP,
        item.title,
        &caption_style,
        palette.text_primary,
    );
    if let Some(subtitle) = item.subtitle {
        let style = TextRole::Caption.style();
        let second = Rect::from_min_max(
            Pos2::new(rect.left(), card_rect.bottom() + 24.0),
            Pos2::new(rect.right(), rect.bottom()),
        );
        text_in(
            ui,
            id.with("subtitle"),
            second,
            Align2::LEFT_TOP,
            subtitle,
            &style,
            palette.text_secondary,
        );
    }
    if hover_t > 0.0 && !selected {
        ui.painter().rect_stroke(
            card_rect,
            corner,
            Stroke::new(1.0, palette.stroke_secondary.to_color32()),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), card_rect, tokens);
    }
    let title = item.title;
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, title));
    RowResult {
        clicked: response.clicked(),
        secondary_clicked: response.secondary_clicked(),
        activated_by_key: response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)),
        hovered: response.hovered(),
    }
}

/// A grouped list with sticky headers.
///
/// Upstream: `Screenbox/Templates/GroupedViewTemplates.xaml` and `Screenbox/Controls/GroupingOverview`
/// behaviours (`GroupingOverviewBehavior.cs`). Headers are drawn inside the scroll area and repeated
/// at the top of the viewport while their group is in view (the "sticky" effect), which is what
/// WinUI's grouped `ListView` does.
#[derive(Debug)]
pub struct GroupedListView<'a> {
    id_salt: &'a str,
    groups: Vec<(&'a str, usize)>,
    row_height: f32,
    max_height: Option<f32>,
}

impl<'a> GroupedListView<'a> {
    /// Creates a grouped list; `groups` is `(header, item count)` in display order.
    #[must_use]
    pub fn new(id_salt: &'a str, groups: Vec<(&'a str, usize)>) -> Self {
        Self {
            id_salt,
            groups,
            row_height: LIST_ROW_HEIGHT,
            max_height: None,
        }
    }

    /// Overrides the row height.
    #[must_use]
    pub const fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// Limits the height.
    #[must_use]
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Total item count across groups.
    #[must_use]
    pub fn len(&self) -> usize {
        self.groups.iter().map(|(_, count)| *count).sum()
    }

    /// `true` when there are no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The flat row index of `(group, item)` including header rows, as used by [`Self::show`].
    #[must_use]
    pub fn flat_index(&self, group: usize, item: usize) -> Option<usize> {
        let mut flat = 0;
        for (index, (_, count)) in self.groups.iter().enumerate() {
            if index == group {
                return (item < *count).then_some(flat + 1 + item);
            }
            flat += 1 + count;
        }
        None
    }

    /// Maps a flat row index back to `(group, item)`; `None` for a header row.
    #[must_use]
    pub fn locate(&self, flat: usize) -> Option<(usize, usize)> {
        let mut cursor = 0;
        for (group, (_, count)) in self.groups.iter().enumerate() {
            if flat == cursor {
                return None;
            }
            if flat < cursor + 1 + count {
                return Some((group, flat - cursor - 1));
            }
            cursor += 1 + count;
        }
        None
    }

    /// Shows the grouped list.
    pub fn show<'r>(
        self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        selected: &[usize],
        mut row: impl FnMut(usize, usize) -> ListRow<'r>,
    ) -> CollectionOutcome {
        let mut outcome = CollectionOutcome::default();
        let id = ui.make_persistent_id(("grouped", self.id_salt));
        let header_height = 32.0;
        let total = self.len() + self.groups.len();
        if total == 0 {
            empty_state(ui, tokens, "Nothing here yet");
            return outcome;
        }
        // Rows are uniform only if headers match the row height; use a viewport-driven layout with
        // the flat index computed from the scroll offset.
        let row_h = self.row_height;
        let mut area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, self.max_height.is_none()]);
        if let Some(height) = self.max_height {
            area = area.max_height(height);
        }
        let groups = &self.groups;
        let (group_tops, total_height) = group_layout(groups, row_h, header_height);
        let mut sticky: Option<(usize, Rect)> = None;
        let output = area.show_viewport(ui, |ui, viewport| {
            let mut pinned: Option<usize> = None;
            ui.set_height(total_height);
            let top = ui.max_rect().top();
            // Find the first visible flat row.
            let mut cursor = 0usize;
            for (group, (header, count)) in groups.iter().enumerate() {
                let group_top = top + group_tops[group];
                let group_bottom = group_top + header_height + *count as f32 * row_h;
                if group_bottom <= top + viewport.min.y {
                    cursor += 1 + count;
                    continue;
                }
                if group_top > top + viewport.max.y {
                    break;
                }
                // Sticky header: only once this group's own header has scrolled completely past
                // the top edge (so the pinned copy never overlaps the real one) and items of the
                // group are still visible. The last such group wins.
                if group_top + header_height <= top + viewport.min.y {
                    pinned = Some(group);
                }
                // Header.
                let header_rect = Rect::from_min_size(
                    Pos2::new(ui.max_rect().left(), group_top),
                    Vec2::new(ui.max_rect().width(), header_height),
                );
                group_header(ui, id.with(("header", group)), &header_rect, header, tokens);
                // Items, clipped to the visible window.
                for item in 0..*count {
                    let y = group_top + header_height + item as f32 * row_h;
                    if y + row_h < top + viewport.min.y || y > top + viewport.max.y {
                        cursor += 1;
                        continue;
                    }
                    let row_rect = Rect::from_min_size(
                        Pos2::new(ui.max_rect().left(), y),
                        Vec2::new(ui.max_rect().width(), row_h),
                    );
                    let data = row(group, item);
                    let global = cursor;
                    let is_selected = selected.contains(&global);
                    let result =
                        list_row_at(ui, id.with(("row", global)), row_rect, &data, is_selected, tokens);
                    if result.hovered {
                        outcome.hovered = Some(global);
                    }
                    if result.clicked || result.activated_by_key {
                        outcome.activated = Some(global);
                    }
                    if result.secondary_clicked {
                        outcome.context = Some(global);
                    }
                    cursor += 1;
                }
                cursor += 1;
            }
            // Pin the header of the group the viewport is inside. The next group's header pushes
            // it out: once that header reaches the top edge the pinned band slides up by the same
            // amount, which is what WinUI's grouped list does.
            if let Some(group) = pinned {
                let viewport_top = top + viewport.min.y;
                let mut y = viewport_top;
                if let Some(next_top) = group_tops.get(group + 1) {
                    let distance = (top + next_top) - viewport_top;
                    if distance < header_height {
                        y = viewport_top - (header_height - distance);
                    }
                }
                let rect = Rect::from_min_size(
                    Pos2::new(ui.max_rect().left(), y),
                    Vec2::new(ui.max_rect().width(), header_height),
                )
                .intersect(ui.clip_rect());
                sticky = Some((group, rect));
            }
        });
        if let Some((group, rect)) = sticky
            && rect.height() > 0.0
        {
            // Paint the pinned header on top of the scrolled content. Fill and text go on the same
            // foreground layer, otherwise the base-layer text disappears under the foreground fill.
            let header = self.groups.get(group).map(|(header, _)| *header).unwrap_or("");
            let layer = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Foreground, id.with("sticky")))
                .with_clip_rect(rect);
            layer.rect_filled(rect, 0, tokens.palette.background.to_color32());
            let style = TextRole::BodyStrong.style();
            let _ = style::text_on(
                &layer,
                ui,
                id.with("sticky-text"),
                Pos2::new(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                header,
                &style,
                tokens.palette.text_secondary,
            );
        }
        let _ = output;
        outcome
    }
}

/// The top offset of each group's header, and the total content height.
fn group_layout(groups: &[(&str, usize)], row_height: f32, header_height: f32) -> (Vec<f32>, f32) {
    let mut tops = Vec::with_capacity(groups.len());
    let mut y = 0.0f32;
    for (_, count) in groups {
        tops.push(y);
        y += header_height + *count as f32 * row_height;
    }
    (tops, y)
}

fn group_header(ui: &Ui, id: Id, rect: &Rect, text: &str, tokens: &ThemeTokens) {
    let style = TextRole::BodyStrong.style();
    let _ = id;
    text_at(
        ui,
        id.with("text"),
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        &style,
        tokens.palette.text_secondary,
    );
}

/// The empty state shown by collections with no items (`ContentUnavailableView`).
fn empty_state(ui: &mut Ui, tokens: &ThemeTokens, text: &str) {
    let palette = tokens.palette;
    let height = 160.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.center().y - 20.0),
        Vec2::splat(tokens.layout.no_content_minimal_icon_size),
    );
    icon_in(
        ui,
        Id::unique(("empty-icon", text)).with("glyph"),
        icon_rect,
        Icon::RecentEmpty,
        palette.text_disabled,
    );
    let style = TextRole::Body.style();
    let _ = text_at(
        ui,
        Id::unique(("empty-text", text)).with("label"),
        Pos2::new(rect.center().x, rect.center().y + 48.0),
        Align2::CENTER_CENTER,
        text,
        &style,
        palette.text_secondary,
    );
}

/// A `SelectionBar`: the command strip that appears when items are selected.
///
/// Upstream: `Screenbox/Controls/SelectionBarControl.xaml` (3 uses) — it shows the selection count,
/// a select-all command, an optional play command and per-item commands, then leaves with an
/// implicit animation (`SelectionBarEntranceImplicitAnimation`).
#[derive(Clone, Debug)]
pub struct SelectionBar<'a> {
    count: usize,
    total: usize,
    commands: &'a [(&'a str, Icon)],
    visible: bool,
}

/// What the selection bar reported.
#[derive(Clone, Debug, Default)]
pub struct SelectionBarOutcome {
    /// Index into `commands` of the pressed command.
    pub command: Option<usize>,
    /// `true` when the close (clear selection) command was pressed.
    pub cleared: bool,
    /// `true` when select-all was pressed.
    pub select_all: bool,
}

impl<'a> SelectionBar<'a> {
    /// Creates a bar for `count` of `total` selected items.
    #[must_use]
    pub const fn new(count: usize, total: usize, commands: &'a [(&'a str, Icon)]) -> Self {
        Self {
            count,
            total,
            commands,
            visible: count > 0,
        }
    }

    /// Forces the bar visible (for the gallery's static preview).
    #[must_use]
    pub const fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Shows the bar; returns the pressed command.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> SelectionBarOutcome {
        let mut outcome = SelectionBarOutcome::default();
        let palette = tokens.palette;
        let height = tokens.layout.control_height_medium;
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        // Entrance/exit animation driven by the motion tokens.
        let t = animation::progress(
            ui,
            Id::unique("selection-bar").with("visible"),
            self.visible,
            Transition::Standard,
            tokens,
        );
        if t <= 0.0 {
            return outcome;
        }
        let offset = (1.0 - t) * 12.0;
        let bar = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + offset),
            Vec2::new(rect.width(), rect.height()),
        );
        let painter = ui.painter();
        painter.rect_filled(
            bar,
            CornerRadius::same(tokens.radii.medium),
            palette.card.composite_over(palette.background).to_color32(),
        );
        painter.rect_stroke(
            bar,
            CornerRadius::same(tokens.radii.medium),
            Stroke::new(1.0, palette.stroke.to_color32()),
            StrokeKind::Inside,
        );
        let style = TextRole::BodyStrong.style();
        let count_text = super::style::cached_label(
            ui,
            Id::unique("selection-bar").with("count-text"),
            self.count as i64,
            || format!("{} selected", self.count),
        );
        let _ = text_at(
            ui,
            Id::unique("selection-bar").with("count"),
            Pos2::new(bar.left() + 16.0, bar.center().y),
            Align2::LEFT_CENTER,
            &count_text,
            &style,
            palette.text_primary,
        );
        let mut x = bar.left() + 16.0 + text_size(ui, &count_text, &style, palette.text_primary).x + 16.0;
        let command_rect_size = tokens.layout.control_height_small;
        for (index, (label, icon)) in self.commands.iter().enumerate() {
            let command_rect = Rect::from_min_size(
                Pos2::new(x, bar.center().y - command_rect_size / 2.0),
                Vec2::new(command_rect_size + 8.0, command_rect_size),
            );
            let response = ui.interact(
                command_rect,
                Id::unique(("selection-command", index)).with("hit"),
                Sense::click(),
            );
            focus_on_click(&response);
            if response.hovered() {
                ui.painter().rect_filled(
                    command_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                Id::unique(("selection-command", index)).with("icon"),
                Rect::from_center_size(command_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                *icon,
                palette.text_primary,
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
            if response.clicked() {
                outcome.command = Some(index);
            }
            x += command_rect_size + 12.0;
        }
        // Select-all and clear at the trailing edge.
        let clear_rect = Rect::from_center_size(
            Pos2::new(bar.right() - 20.0, bar.center().y),
            Vec2::splat(command_rect_size),
        );
        let clear = ui.interact(clear_rect, Id::unique("selection-clear"), Sense::click());
        focus_on_click(&clear);
        if clear.hovered() {
            ui.painter().rect_filled(
                clear_rect,
                CornerRadius::same(tokens.radii.control),
                palette.control.to_color32(),
            );
        }
        icon_in(
            ui,
            Id::unique("selection-clear-icon"),
            Rect::from_center_size(clear_rect.center(), Vec2::splat(tokens.layout.icon_size)),
            Icon::Clear,
            palette.text_secondary,
        );
        clear.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Clear selection"));
        if clear.clicked() {
            outcome.cleared = true;
        }
        if self.count < self.total {
            let select_all_rect = Rect::from_center_size(
                Pos2::new(bar.right() - 20.0 - command_rect_size - 8.0, bar.center().y),
                Vec2::splat(command_rect_size),
            );
            let select_all = ui.interact(select_all_rect, Id::unique("selection-all"), Sense::click());
            focus_on_click(&select_all);
            if select_all.hovered() {
                ui.painter().rect_filled(
                    select_all_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                ui,
                Id::unique("selection-all-icon"),
                Rect::from_center_size(select_all_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::SingleSelect,
                palette.text_secondary,
            );
            select_all.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Select all"));
            if select_all.clicked() {
                outcome.select_all = true;
            }
        }
        outcome
    }
}

/// The item container's fill for a state (exposed for tests).
#[must_use]
pub fn item_fill(tokens: &ThemeTokens, selected: bool, hovered: bool) -> Rgba {
    let colors = control_colors(tokens, Variant::Subtle, State::Rest, false);
    if selected {
        tokens.palette.control_secondary
    } else if hovered {
        colors.fill
    } else {
        Rgba::new(0, 0, 0, 0)
    }
}

/// The caption style used under a grid card.
#[must_use]
pub fn card_caption_style() -> TextStyle {
    TextRole::Body.style()
}

/// `true` when a collection shows the accent selection bar (single or multiple selection).
#[must_use]
pub const fn shows_selection_bar(mode: SelectionMode) -> bool {
    !matches!(mode, SelectionMode::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_flat_index_round_trips() {
        let list = GroupedListView::new("test", vec![("A", 2), ("B", 3)]);
        assert_eq!(list.len(), 5);
        // Group 0 header is flat 0, items 1..=2; group 1 header is flat 3, items 4..=6.
        assert_eq!(list.flat_index(0, 0), Some(1));
        assert_eq!(list.flat_index(0, 1), Some(2));
        assert_eq!(list.flat_index(1, 0), Some(4));
        assert_eq!(list.flat_index(1, 2), Some(6));
        assert_eq!(list.flat_index(0, 2), None);
        assert_eq!(list.locate(0), None);
        assert_eq!(list.locate(1), Some((0, 0)));
        assert_eq!(list.locate(3), None);
        assert_eq!(list.locate(5), Some((1, 1)));
        assert_eq!(list.locate(7), None);
    }

    #[test]
    fn group_offsets_accumulate() {
        let (tops, total) = group_layout(&[("A", 2), ("B", 1)], 48.0, 32.0);
        assert_eq!(tops, vec![0.0, 32.0 + 96.0]);
        assert_eq!(total, 32.0 + 96.0 + 32.0 + 48.0);
    }
}
