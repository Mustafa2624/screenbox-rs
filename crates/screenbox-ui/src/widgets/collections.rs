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
    WidgetInfo,
    accesskit::Role,
    scroll_area::{DragScroll, ScrollSource},
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::{TextRole, TextStyle};

use super::animation::{self, Transition};
use super::style::{
    self, State, Variant, control_colors, draw_focus_ring, focus_on_click, icon_in, text_at, text_in,
    text_size,
};

/// Row height of the compact media list (`MediaListViewItemStyle` MinHeight 44 plus spacing).
pub const LIST_ROW_HEIGHT: f32 = 48.0;

/// Builds a collection scroll area: vertical, optional max height, and drag-to-scroll enabled for
/// touch/finger and pointer drags (egui defaults drag scrolling to touch-screen detection only,
/// which leaves it off on desktops).
fn collection_scroll(id: Id, max_height: Option<f32>, offset: Option<f32>) -> ScrollArea {
    let mut area = ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .auto_shrink([false, max_height.is_none()])
        .scroll_source(ScrollSource {
            drag: DragScroll::Always,
            ..ScrollSource::default()
        });
    if let Some(height) = max_height {
        area = area.max_height(height);
    }
    if let Some(offset) = offset {
        area = area.vertical_scroll_offset(offset);
    }
    area
}

/// Takes the pending keyboard-scroll offset, if any. The offset is applied for one frame and
/// egui's scroll state keeps it afterwards, so wheel/drag scrolling keeps working.
fn take_scroll_offset(ui: &Ui, id: Id) -> Option<f32> {
    ui.ctx()
        .data_mut(|data| data.remove_temp::<f32>(id.with("scroll-offset")))
}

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
    /// Multiple items; clicking toggles membership (WinUI `Multiple`).
    Multiple,
    /// WinUI `Extended`: click selects, Ctrl+click toggles, Shift+click extends a range,
    /// Shift+arrow extends, Space toggles and Ctrl+A selects the page.
    Extended,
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
    /// The complete selection after an `Extended`-mode gesture (Ctrl+click, Shift+click,
    /// Shift+arrow, Space, Ctrl+A). `None` when the gesture did not change the set; the caller
    /// stores it verbatim, which is what keeps a range selection coherent across virtual scrolling.
    pub selection: Option<Vec<usize>>,
    /// Index right-clicked this frame (context-menu anchor).
    pub context: Option<usize>,
    /// `true` when the item under the pointer was hovered this frame (for the gallery's hover demo).
    pub hovered: Option<usize>,
    /// `true` when Ctrl+A asked for the whole page to be selected.
    pub select_all: bool,
    /// The row the keyboard cursor is on after this frame's key handling, if any. A virtualized
    /// list has no widget for an off-screen row, so the cursor is widget state rather than focus.
    pub focused: Option<usize>,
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
    /// `false` for an inert row (WinUI `ListViewItem.IsEnabled = false`): no hover, no press, no
    /// focus, no activation, and it is announced as disabled.
    pub enabled: bool,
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
            enabled: true,
        }
    }

    /// Disables the row (inert, dimmed, still announced).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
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
    ///
    /// Keyboard: Up/Down move the focused row, Home/End jump to the ends, PageUp/PageDown move by a
    /// viewport and every move scrolls the row into view. In [`SelectionMode::Extended`] a plain
    /// click replaces the selection, Ctrl+click toggles, Shift+click and Shift+arrow extend a range,
    /// Space toggles the focused row and Ctrl+A reports [`CollectionOutcome::select_all`].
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
        let row_height = self.row_height;
        let count = self.count;
        let extended = self.selection == SelectionMode::Extended;
        // The keyboard cursor and the range anchor live in temp memory, not in egui's widget focus,
        // because a row that scrolls out of the virtualized window has no widget at all.
        let mut state = ui
            .ctx()
            .data(|data| data.get_temp::<ListState>(id.with("state")))
            .unwrap_or_default();
        state.active = state.active.min(count - 1);
        state.anchor = state.anchor.min(count - 1);
        if state.pending_focus.is_some_and(|target| target >= count) {
            state.pending_focus = None;
        }

        let area = collection_scroll(id, self.max_height, take_scroll_offset(ui, id));

        // The list owns the keyboard while one of its rows has egui focus. Keys are consumed
        // before the scroll area sees them, otherwise `Home`/`End`/arrows also drive the scroller
        // and the cursor never moves.
        let focused_id = ui.memory(|memory| memory.focused());
        let row_id = |index: usize| id.with(("row", index));
        // Focus only ever sits on the active row (click) or a pending target (arrow move), so this
        // stays O(1) for a 10,000-row list instead of scanning every row each frame.
        let list_focused = state.pending_focus.is_some() || focused_id == Some(row_id(state.active));
        let mut key_move: Option<usize> = None;
        let mut space = false;
        let mut activate = false;
        let mut select_all = false;
        let mut shift = false;
        if list_focused {
            let viewport_rows = ui
                .ctx()
                .data(|data| data.get_temp::<usize>(id.with("viewport")))
                .unwrap_or(8)
                .max(1);
            // `input.modifiers` is the state at the end of the frame, but a key event carries its
            // own modifiers; with a Shift+Down press-and-release in one frame the end state is
            // already back to NONE, so the press's own modifiers are what matter.
            shift = ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            pressed: true,
                            modifiers,
                            ..
                        } if modifiers.shift
                    )
                })
            });
            // `consume_key` matches the modifier set exactly, so Shift+arrow needs its own consume
            // call; without it the unclaimed key also walks egui's focus out of the list.
            let arrows = if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            let (down, up, home, end, page_down, page_up, space_key, enter_key, select_a) =
                ui.input_mut(|input| {
                    (
                        input.consume_key(arrows, egui::Key::ArrowDown),
                        input.consume_key(arrows, egui::Key::ArrowUp),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Home),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::End),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                        extended && input.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                    )
                });
            if down {
                key_move = Some((state.active + 1).min(count - 1));
            }
            if up {
                key_move = Some(state.active.saturating_sub(1));
            }
            if home {
                key_move = Some(0);
            }
            if end {
                key_move = Some(count - 1);
            }
            if page_down {
                key_move = Some((state.active + viewport_rows).min(count - 1));
            }
            if page_up {
                key_move = Some(state.active.saturating_sub(viewport_rows));
            }
            if down || up || home || end || page_down || page_up {
                style::cancel_directional_focus(ui.ctx());
            }
            space = space_key;
            // Enter activates the cursor row. The key is consumed above so the rows do not treat it
            // as a click and egui keeps giving it to the list.
            activate = enter_key && !extended;
            select_all = select_a;
            if extended && enter_key {
                activate = true;
            }
            // The rows must keep the arrows rather than letting egui walk focus out of the list.
            style::lock_focus_arrows_for(ui.ctx(), focused_id.unwrap_or(id), true, true);
        }

        let mut clicked_row: Option<usize> = None;
        let mut clicked_checkbox: Option<usize> = None;
        let mut secondary_row: Option<usize> = None;
        let focus_target = state.pending_focus;
        let mut focused_target = false;
        let output = area.show_rows(ui, row_height, count, |ui, range| {
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("viewport"), range.len()));
            for index in range {
                let row = row(index);
                let is_selected = selected.contains(&index);
                let result = list_row(
                    ui,
                    id.with(("row", index)),
                    &row,
                    row_height,
                    is_selected,
                    matches!(self.selection, SelectionMode::Multiple | SelectionMode::Extended),
                    tokens,
                );
                if result.hovered {
                    outcome.hovered = Some(index);
                }
                if result.secondary_clicked {
                    secondary_row = Some(index);
                }
                if !row.enabled {
                    continue;
                }
                if result.clicked {
                    clicked_row = Some(index);
                }
                if result.checkbox_clicked {
                    clicked_checkbox = Some(index);
                }
                // Move egui focus onto the keyboard cursor row as soon as it is rendered, so the
                // focus ring follows the arrows and `response.has_focus()` matches the cursor.
                if focus_target == Some(index) {
                    ui.ctx()
                        .memory_mut(|memory| memory.request_focus(id.with(("row", index))));
                    focused_target = true;
                }
            }
        });

        if let Some(index) = clicked_row {
            state.active = index;
            if extended {
                let modifiers = ui.input(|input| input.modifiers);
                let ctrl = modifiers.command;
                let shift = modifiers.shift;
                if clicked_checkbox == Some(index) {
                    // Clicking the selection checkbox toggles membership instead of replacing the
                    // selection (WinUI Extended selection checkbox behaviour).
                    outcome.selection = Some(toggle_member(selected, index));
                    state.anchor = index;
                } else if shift {
                    let (low, high) = ordered(state.anchor, index);
                    outcome.selection = Some((low..=high).collect());
                } else if ctrl {
                    outcome.selection = Some(toggle_member(selected, index));
                    state.anchor = index;
                } else {
                    outcome.selection = Some(vec![index]);
                    state.anchor = index;
                }
            } else if self.selection == SelectionMode::Multiple {
                outcome.toggled = Some(index);
            } else {
                outcome.activated = Some(index);
            }
        }
        if let Some(index) = secondary_row {
            outcome.context = Some(index);
        }
        if focused_target {
            state.pending_focus = None;
        }
        if activate {
            outcome.activated = Some(state.active);
        }

        // A keyboard move updates the cursor, extends a range while Shift is held, and queues the
        // scroll offset that brings the new row into the virtualized window next frame.
        if let Some(target) = key_move {
            let anchor = state.anchor;
            state.active = target;
            state.pending_focus = Some(target);
            // Move egui focus immediately so the old row's focus ring is gone on the next frame
            // (no two rows lit at once while navigating).
            ui.ctx().memory_mut(|memory| memory.request_focus(row_id(target)));
            if extended && shift {
                let (low, high) = ordered(anchor, target);
                outcome.selection = Some((low..=high).collect());
            } else if extended {
                outcome.selection = Some(vec![target]);
                state.anchor = target;
            }
            // `show_rows` lays rows out at `row_height + item_spacing.y`; the scroll math must use
            // the same stride or the focused row lands below the viewport (defect 4).
            let stride = row_height + ui.spacing().item_spacing.y;
            let viewport = output.inner_rect.height().max(row_height);
            let top = target as f32 * stride;
            let bottom = top + row_height;
            let mut offset = output.state.clamped_offset().y;
            if top < offset {
                offset = top;
            } else if bottom > offset + viewport {
                offset = bottom - viewport;
            }
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("scroll-offset"), offset));
        }
        if space {
            if extended || self.selection == SelectionMode::Multiple {
                outcome.selection = Some(toggle_member(selected, state.active));
                state.anchor = state.active;
            } else if self.selection != SelectionMode::None {
                // Single-select: WinUI's Space selects (and activates) the focused item.
                outcome.activated = Some(state.active);
            }
        }
        if select_all {
            outcome.select_all = true;
            outcome.selection = Some((0..count).collect());
        }
        outcome.focused = if list_focused
            || state.pending_focus.is_some()
            || clicked_row.is_some()
            || outcome.selection.is_some()
            || outcome.activated.is_some()
            || key_move.is_some()
        {
            Some(state.active)
        } else {
            None
        };
        ui.ctx()
            .data_mut(|data| data.insert_temp(id.with("state"), state));
        outcome
    }
}

/// The keyboard cursor and range anchor of a collection.
#[derive(Clone, Copy, Debug, Default)]
struct ListState {
    active: usize,
    anchor: usize,
    /// A row that should receive egui focus once it is in the visible window (arrow keys move the
    /// cursor; focus must follow so Enter activates the cursor row, not the last clicked one).
    pending_focus: Option<usize>,
}

/// The pair in ascending order, so a Shift+click range works in both directions.
fn ordered(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

/// `selected` with `index` removed if present, appended otherwise (Ctrl+click / Space).
fn toggle_member(selected: &[usize], index: usize) -> Vec<usize> {
    let mut out: Vec<usize> = selected.to_vec();
    if let Some(position) = out.iter().position(|item| *item == index) {
        out.remove(position);
    } else {
        out.push(index);
        out.sort_unstable();
    }
    out
}

/// One list row's interaction result.
#[derive(Clone, Copy, Debug, Default)]
struct RowResult {
    clicked: bool,
    checkbox_clicked: bool,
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
    checkbox: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    list_row_response(ui, id, rect, response, row, selected, checkbox, tokens)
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
    checkbox: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    list_row_response(ui, id, rect, response, row, selected, checkbox, tokens)
}

#[allow(clippy::too_many_arguments)]
fn list_row_response(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    response: Response,
    row: &ListRow<'_>,
    selected: bool,
    checkbox: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let palette = tokens.palette;
    focus_on_click(&response);
    let state = State::of(&response);
    // Pointer-over fill uses the 83 ms brush transition, like the WinUI ListViewItem visual
    // states; the 333 ms item-reveal token made the hover highlight linger across two rows.
    let hover_t = animation::progress(
        ui,
        id.with("hover"),
        state.is_interacting() && !selected,
        Transition::Brush,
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
    // Multi/extended select shows the WinUI selection checkbox overlay at the trailing edge.
    let checkbox_width = if checkbox { 30.0 } else { 0.0 };
    let mut trailing_width = row
        .trailing
        .map(|text| text_size(ui, text, &TextRole::Caption.style(), palette.text_secondary).x + 16.0)
        .unwrap_or(8.0);
    trailing_width += checkbox_width;
    let mut checkbox_clicked = false;
    if checkbox {
        let box_rect = Rect::from_center_size(
            Pos2::new(highlight.right() - 8.0 - 9.0, highlight.center().y),
            Vec2::splat(18.0),
        );
        checkbox_clicked = response.clicked()
            && response
                .interact_pointer_pos()
                .is_some_and(|pointer| box_rect.expand(4.0).contains(pointer));
        let corner = CornerRadius::same(3);
        if selected {
            ui.painter()
                .rect_filled(box_rect, corner, palette.accent.to_color32());
            super::selection::draw_check(ui, box_rect, palette.on_accent);
        } else {
            ui.painter().rect_stroke(
                box_rect,
                corner,
                Stroke::new(1.0, palette.text_secondary.to_color32()),
                StrokeKind::Inside,
            );
        }
    }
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
            Pos2::new(highlight.right() - 8.0 - checkbox_width, highlight.center().y),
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
    let enabled = row.enabled;
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, enabled, selected, title));
    RowResult {
        clicked: response.clicked() && enabled,
        checkbox_clicked: checkbox_clicked && enabled,
        secondary_clicked: response.secondary_clicked() && enabled,
        activated_by_key: enabled
            && response.has_focus()
            && ui.input(|input| input.key_pressed(egui::Key::Enter)),
        hovered: response.hovered() && enabled,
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
    ///
    /// Keyboard: Left/Right/Up/Down move the focused card in the 2-D grid, Home/End jump to the
    /// ends and PageUp/PageDown move by a viewport; every move requests focus on the target card
    /// and scrolls it into view. Selection modes match [`ListView`]: in [`SelectionMode::Extended`]
    /// a plain click replaces, Ctrl+click toggles, Shift+click / Shift+arrow extend a range, Space
    /// toggles the focused card and Ctrl+A reports [`CollectionOutcome::select_all`].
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
        let count = self.count;
        let extended = self.selection == SelectionMode::Extended;
        let mut state = ui
            .ctx()
            .data(|data| data.get_temp::<ListState>(id.with("state")))
            .unwrap_or_default();
        state.active = state.active.min(count - 1);
        state.anchor = state.anchor.min(count - 1);
        if state.pending_focus.is_some_and(|target| target >= count) {
            state.pending_focus = None;
        }

        let area = collection_scroll(id, self.max_height, take_scroll_offset(ui, id));

        // Keyboard cursor: read the keys before the scroll area, like ListView, so Home/End/arrows
        // move the cursor instead of only driving the scroller. Focus follows the cursor.
        let focused_id = ui.memory(|memory| memory.focused());
        let card_id = |index: usize| id.with(("card", index));
        let list_focused = state.pending_focus.is_some() || focused_id == Some(card_id(state.active));
        let mut key_move: Option<usize> = None;
        let mut space = false;
        let mut activate = false;
        let mut select_all = false;
        let mut shift = false;
        if list_focused {
            let visible_rows = ui
                .ctx()
                .data(|data| data.get_temp::<usize>(id.with("visible-rows")))
                .unwrap_or(3)
                .max(1);
            shift = ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key { pressed: true, modifiers, .. } if modifiers.shift
                    )
                })
            });
            let arrows = if shift {
                egui::Modifiers::SHIFT
            } else {
                egui::Modifiers::NONE
            };
            let (left, right, up, down, home, end, page_down, page_up, space_key, enter_key, select_a) = ui
                .input_mut(|input| {
                    (
                        input.consume_key(arrows, egui::Key::ArrowLeft),
                        input.consume_key(arrows, egui::Key::ArrowRight),
                        input.consume_key(arrows, egui::Key::ArrowUp),
                        input.consume_key(arrows, egui::Key::ArrowDown),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Home),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::End),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                        extended && input.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                    )
                });
            let active = state.active;
            let column = active % columns;
            if left && column > 0 {
                key_move = Some(active - 1);
            }
            if right && column + 1 < columns && active + 1 < count {
                key_move = Some(active + 1);
            }
            if up {
                key_move = Some(active.saturating_sub(columns));
            }
            if down && active + columns < count {
                key_move = Some(active + columns);
            }
            if home {
                key_move = Some(0);
            }
            if end {
                key_move = Some(count - 1);
            }
            if page_down {
                key_move = Some((active + columns * visible_rows).min(count - 1));
            }
            if page_up {
                key_move = Some(active.saturating_sub(columns * visible_rows));
            }
            if left || right || up || down || home || end || page_down || page_up {
                style::cancel_directional_focus(ui.ctx());
            }
            space = space_key;
            activate = enter_key;
            select_all = select_a;
            style::lock_focus_arrows_for(ui.ctx(), focused_id.unwrap_or(id), true, true);
        }

        let card = self.layout.size(tokens);
        let gap = 12.0;
        let checkbox = matches!(self.selection, SelectionMode::Multiple | SelectionMode::Extended);
        let mut clicked_card: Option<usize> = None;
        let mut clicked_checkbox: Option<usize> = None;
        let mut secondary_card: Option<usize> = None;
        let focus_target = state.pending_focus;
        let mut focused_target = false;
        let output = area.show_rows(ui, row_height, rows, |ui, range| {
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("visible-rows"), range.len()));
            for row_index in range {
                // One allocation per row for the row band; each card is placed at its computed x.
                // (An `ui.horizontal` + `spacing_mut` per row boxed a closure and deep-cloned the
                // style per row, which the allocation bench attributed to the grid.)
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height), Sense::hover());
                for column in 0..columns {
                    let index = row_index * columns + column;
                    if index >= count {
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
                        checkbox,
                        tokens,
                    );
                    if result.hovered {
                        outcome.hovered = Some(index);
                    }
                    if result.secondary_clicked {
                        secondary_card = Some(index);
                    }
                    if result.clicked {
                        clicked_card = Some(index);
                    }
                    if result.checkbox_clicked {
                        clicked_checkbox = Some(index);
                    }
                    if focus_target == Some(index) {
                        ui.ctx()
                            .memory_mut(|memory| memory.request_focus(id.with(("card", index))));
                        focused_target = true;
                    }
                }
            }
        });

        if let Some(index) = clicked_card {
            state.active = index;
            if extended {
                let modifiers = ui.input(|input| input.modifiers);
                if clicked_checkbox == Some(index) {
                    outcome.selection = Some(toggle_member(selected, index));
                    state.anchor = index;
                } else if modifiers.shift {
                    let (low, high) = ordered(state.anchor, index);
                    outcome.selection = Some((low..=high).collect());
                } else if modifiers.command {
                    outcome.selection = Some(toggle_member(selected, index));
                    state.anchor = index;
                } else {
                    outcome.selection = Some(vec![index]);
                    state.anchor = index;
                }
            } else if self.selection == SelectionMode::Multiple {
                outcome.toggled = Some(index);
            } else if self.selection != SelectionMode::None {
                outcome.activated = Some(index);
            }
        }
        if let Some(index) = secondary_card {
            outcome.context = Some(index);
        }
        if focused_target {
            state.pending_focus = None;
        }
        if activate && self.selection != SelectionMode::None {
            outcome.activated = Some(state.active);
        }
        if let Some(target) = key_move {
            let anchor = state.anchor;
            state.active = target;
            state.pending_focus = Some(target);
            ui.ctx()
                .memory_mut(|memory| memory.request_focus(card_id(target)));
            if extended && shift {
                let (low, high) = ordered(anchor, target);
                outcome.selection = Some((low..=high).collect());
            } else if extended {
                outcome.selection = Some(vec![target]);
                state.anchor = target;
            }
            // `show_rows` strides rows by `row_height + item_spacing.y`.
            let stride = row_height + ui.spacing().item_spacing.y;
            let viewport = output.inner_rect.height().max(row_height);
            let row = target / columns;
            let top = row as f32 * stride;
            let bottom = top + row_height;
            let mut offset = output.state.clamped_offset().y;
            if top < offset {
                offset = top;
            } else if bottom > offset + viewport {
                offset = bottom - viewport;
            }
            ui.ctx()
                .data_mut(|data| data.insert_temp(id.with("scroll-offset"), offset));
        }
        if space {
            if extended || self.selection == SelectionMode::Multiple {
                outcome.selection = Some(toggle_member(selected, state.active));
                state.anchor = state.active;
            } else if self.selection != SelectionMode::None {
                outcome.activated = Some(state.active);
            }
        }
        if select_all {
            outcome.select_all = true;
            outcome.selection = Some((0..count).collect());
        }
        outcome.focused = if list_focused
            || state.pending_focus.is_some()
            || clicked_card.is_some()
            || outcome.selection.is_some()
            || outcome.activated.is_some()
            || key_move.is_some()
        {
            Some(state.active)
        } else {
            None
        };
        ui.ctx()
            .data_mut(|data| data.insert_temp(id.with("state"), state));
        outcome
    }
}

#[allow(clippy::too_many_arguments)]
fn grid_card(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    item: &GridItem<'_>,
    size: Vec2,
    selected: bool,
    checkbox: bool,
    tokens: &ThemeTokens,
) -> RowResult {
    let palette = tokens.palette;
    let response = ui.interact(rect, id, Sense::click());
    focus_on_click(&response);
    let state = State::of(&response);
    // 83 ms brush transition, like the WinUI GridViewItem pointer-over state.
    let hover_t = animation::progress(
        ui,
        id.with("hover"),
        state.is_interacting(),
        Transition::Brush,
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
    let mut checkbox_clicked = false;
    if checkbox {
        // Multi/extended select: the same 18 pt selection checkbox overlay as the list rows, at
        // the card's top-right corner.
        let box_rect = Rect::from_center_size(
            Pos2::new(card_rect.right() - 16.0, card_rect.top() + 16.0),
            Vec2::splat(18.0),
        );
        checkbox_clicked = response.clicked()
            && response
                .interact_pointer_pos()
                .is_some_and(|pointer| box_rect.expand(4.0).contains(pointer));
        let corner = CornerRadius::same(3);
        if selected {
            ui.painter()
                .rect_filled(box_rect, corner, palette.accent.to_color32());
            super::selection::draw_check(ui, box_rect, palette.on_accent);
        } else {
            ui.painter().rect_stroke(
                box_rect,
                corner,
                Stroke::new(1.0, palette.text_secondary.to_color32()),
                StrokeKind::Inside,
            );
        }
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), card_rect, tokens);
    }
    let title = item.title;
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, title));
    RowResult {
        clicked: response.clicked(),
        checkbox_clicked,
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

    /// Flat row index of the `position`-th item (0-based, headers excluded), in display order.
    #[must_use]
    pub fn item_flat_at(&self, position: usize) -> Option<usize> {
        let mut cursor = 0usize;
        let mut seen = 0usize;
        for (_, count) in &self.groups {
            if position < seen + *count {
                return Some(cursor + 1 + (position - seen));
            }
            seen += *count;
            cursor += 1 + *count;
        }
        None
    }

    /// Position (0-based, headers excluded) of an item's flat row index.
    #[must_use]
    pub fn item_position(&self, flat: usize) -> Option<usize> {
        let mut cursor = 0usize;
        let mut seen = 0usize;
        for (_, count) in &self.groups {
            if flat > cursor && flat < cursor + 1 + *count {
                return Some(seen + (flat - cursor - 1));
            }
            seen += *count;
            cursor += 1 + *count;
        }
        None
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
        let area = collection_scroll(id, self.max_height, take_scroll_offset(ui, id));
        let groups = &self.groups;
        let (group_tops, total_height) = group_layout(groups, row_h, header_height);
        let total_items = self.len();
        let mut state = ui
            .ctx()
            .data(|data| data.get_temp::<ListState>(id.with("state")))
            .unwrap_or_default();
        // Position in the item-only sequence (0..total_items), mapped to/from the flat row index
        // by walking the group list (O(groups), never O(items): the 10,000-item bench must not
        // build an item index per frame).
        let active_pos = self
            .item_position(state.active)
            .unwrap_or(0)
            .min(total_items.saturating_sub(1));
        state.active = self.item_flat_at(active_pos).unwrap_or(0);
        if self.item_position(state.anchor).is_none() {
            state.anchor = state.active;
        }
        if state
            .pending_focus
            .is_some_and(|target| self.item_position(target).is_none())
        {
            state.pending_focus = None;
        }
        // Keyboard cursor: read keys before the scroll area, like ListView, so arrows move the
        // cursor and scroll the target row into view instead of letting egui walk focus out of
        // the list at the viewport edge.
        let focused_id = ui.memory(|memory| memory.focused());
        let row_id = |flat: usize| id.with(("row", flat));
        let list_focused = state.pending_focus.is_some() || focused_id == Some(row_id(state.active));
        let mut key_move: Option<usize> = None;
        let mut activate = false;
        if list_focused {
            let visible_rows = ui
                .ctx()
                .data(|data| data.get_temp::<usize>(id.with("viewport-rows")))
                .unwrap_or(4)
                .max(1);
            let (down, up, home, end, page_down, page_up, enter_key, space_key) = ui.input_mut(|input| {
                (
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Home),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::End),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                )
            });
            let last = total_items.saturating_sub(1);
            let next_pos = if down {
                Some((active_pos + 1).min(last))
            } else if up {
                Some(active_pos.saturating_sub(1))
            } else if home {
                Some(0)
            } else if end {
                Some(last)
            } else if page_down {
                Some((active_pos + visible_rows).min(last))
            } else if page_up {
                Some(active_pos.saturating_sub(visible_rows))
            } else {
                None
            };
            if let Some(next) = next_pos {
                key_move = self.item_flat_at(next);
            }
            if down || up || home || end || page_down || page_up {
                style::cancel_directional_focus(ui.ctx());
            }
            activate = enter_key || space_key;
            style::lock_focus_arrows_for(ui.ctx(), focused_id.unwrap_or(id), true, true);
        }
        let focus_target = state.pending_focus;
        let mut focused_target = false;
        let mut clicked_flat: Option<usize> = None;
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
                // Header (flat index `cursor`, matching `flat_index` / `locate`).
                let header_rect = Rect::from_min_size(
                    Pos2::new(ui.max_rect().left(), group_top),
                    Vec2::new(ui.max_rect().width(), header_height),
                );
                group_header(ui, id.with(("header", group)), &header_rect, header, tokens);
                let first_flat = cursor + 1;
                // Items, clipped to the visible window: compute the visible item range arithmetically
                // instead of walking every item in a large group (O(visible), not O(group size)).
                let items_top = group_top + header_height;
                let view_top = top + viewport.min.y;
                let view_bottom = top + viewport.max.y;
                if *count > 0 && view_bottom >= items_top {
                    let first_item = if view_top <= items_top + row_h {
                        0
                    } else {
                        ((view_top - items_top - row_h) / row_h).ceil().max(0.0) as usize
                    };
                    let last_item = (((view_bottom - items_top) / row_h).floor().max(0.0) as usize)
                        .min(count.saturating_sub(1));
                    if first_item <= last_item {
                        for item in first_item..=last_item {
                            let y = items_top + item as f32 * row_h;
                            let row_rect = Rect::from_min_size(
                                Pos2::new(ui.max_rect().left(), y),
                                Vec2::new(ui.max_rect().width(), row_h),
                            );
                            let data = row(group, item);
                            let global = first_flat + item;
                            let is_selected = selected.contains(&global);
                            let result =
                                list_row_at(ui, row_id(global), row_rect, &data, is_selected, false, tokens);
                            if result.hovered {
                                outcome.hovered = Some(global);
                            }
                            if result.clicked {
                                clicked_flat = Some(global);
                            }
                            if result.clicked || result.activated_by_key {
                                outcome.activated = Some(global);
                            }
                            if result.secondary_clicked {
                                outcome.context = Some(global);
                            }
                            if focus_target == Some(global) {
                                ui.ctx().memory_mut(|memory| memory.request_focus(row_id(global)));
                                focused_target = true;
                            }
                        }
                    }
                }
                cursor = first_flat + *count;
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
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                id.with("viewport-rows"),
                (output.inner_rect.height() / row_h).floor().max(1.0) as usize,
            );
        });
        if let Some(index) = clicked_flat {
            state.active = index;
            state.anchor = index;
        }
        if focused_target {
            state.pending_focus = None;
        }
        if let Some(target) = key_move {
            state.active = target;
            state.anchor = target;
            // Focus is requested when the target row is rendered (after the scroll offset is
            // applied); `pending_focus` keeps the list owning the keyboard meanwhile.
            state.pending_focus = Some(target);
            if let Some((group, item)) = self.locate(target) {
                let top_y = group_tops[group] + header_height + item as f32 * row_h;
                let bottom_y = top_y + row_h;
                let viewport_h = output.inner_rect.height().max(row_h);
                let mut offset = output.state.clamped_offset().y;
                if top_y < offset {
                    offset = top_y;
                } else if bottom_y > offset + viewport_h {
                    offset = bottom_y - viewport_h;
                }
                ui.ctx()
                    .data_mut(|data| data.insert_temp(id.with("scroll-offset"), offset));
            }
        }
        if activate && self.locate(state.active).is_some() {
            outcome.activated = Some(state.active);
        }
        outcome.focused = if list_focused
            || state.pending_focus.is_some()
            || clicked_flat.is_some()
            || key_move.is_some()
            || activate
        {
            Some(state.active)
        } else {
            None
        };
        ui.ctx()
            .data_mut(|data| data.insert_temp(id.with("state"), state));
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
    // The header is a focusable, non-interactive node (Role::Heading) so keyboard/screen-reader
    // users can reach it, like the group headers of a WinUI grouped list.
    let response = ui.interact(*rect, id.with("hit"), Sense::focusable_noninteractive());
    text_at(
        ui,
        id.with("text"),
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        &style,
        tokens.palette.text_secondary,
    );
    if response.has_focus() {
        draw_focus_ring(ui.painter(), rect.shrink2(Vec2::new(2.0, 2.0)), tokens);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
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

/// A `ContentUnavailableView`: the empty/no-content panel used by library pages.
///
/// Upstream `Screenbox.UI/Controls/ContentUnavailableView`: a horizontal icon column (margin
/// 0,0,16,0) beside a title (`TitleTextBlockStyle` 28/36, 8 pt below) and a message (Body,
/// secondary, 12 pt below), then an optional action. The panel is at most 680 pt wide, and each
/// child collapses when it is `None`. Icon sizes are 128 pt standard and 96 pt in minimal mode
/// (`Styles/Icon.xaml`).
#[derive(Clone, Debug)]
pub struct ContentUnavailableView<'a> {
    id_salt: &'a str,
    icon: Icon,
    title: Option<&'a str>,
    message: Option<&'a str>,
    action: Option<&'a str>,
    minimal: bool,
    open: bool,
}

/// What a [`ContentUnavailableView`] reported.
#[derive(Clone, Debug)]
pub struct UnavailableOutcome {
    /// `true` when the action button was pressed.
    pub action: bool,
    /// The whole panel rect (for goldens and tests).
    pub rect: Rect,
}

impl<'a> ContentUnavailableView<'a> {
    /// Creates the panel with an icon.
    #[must_use]
    pub const fn new(id_salt: &'a str, icon: Icon) -> Self {
        Self {
            id_salt,
            icon,
            title: None,
            message: None,
            action: None,
            minimal: false,
            open: true,
        }
    }

    /// Sets the 28 pt title.
    #[must_use]
    pub const fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    /// Sets the body message.
    #[must_use]
    pub const fn message(mut self, message: &'a str) -> Self {
        self.message = Some(message);
        self
    }

    /// Adds a trailing action command.
    #[must_use]
    pub const fn action(mut self, label: &'a str) -> Self {
        self.action = Some(label);
        self
    }

    /// Uses the 96 pt minimal-mode icon instead of the 128 pt one.
    #[must_use]
    pub const fn minimal(mut self, minimal: bool) -> Self {
        self.minimal = minimal;
        self
    }

    /// `IsOpen`: hides the panel entirely when `false`.
    #[must_use]
    pub const fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Shows the panel.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> UnavailableOutcome {
        let mut outcome = UnavailableOutcome {
            action: false,
            rect: Rect::NOTHING,
        };
        let palette = tokens.palette;
        let id = ui.make_persistent_id(("content-unavailable", self.id_salt));
        // IsOpen entrance/exit transition (167 ms Flyout token; reduced motion jumps to the end).
        // egui starts an unseen animation at its target, so the first open seeds the value at 0
        // (the panel appears on the following frame and fades/slides in).
        let seen_key = id.with("seen");
        let seen = ui
            .ctx()
            .data(|data| data.get_temp::<bool>(seen_key).unwrap_or(false));
        if !seen && self.open && !Transition::Flyout.is_instant(&tokens.motion) {
            ui.ctx().data_mut(|data| data.insert_temp(seen_key, true));
            let _ = animation::progress(ui, id.with("open"), false, Transition::Flyout, tokens);
            ui.ctx().request_repaint();
            return outcome;
        }
        let t = animation::progress(ui, id.with("open"), self.open, Transition::Flyout, tokens);
        if t <= 0.0 {
            if !self.open {
                ui.ctx().data_mut(|data| data.remove_temp::<bool>(seen_key));
            }
            return outcome;
        }
        let icon_size = if self.minimal {
            tokens.layout.no_content_minimal_icon_size
        } else {
            tokens.layout.no_content_icon_size
        };
        let title_style = TextRole::Title.style();
        let body_style = TextRole::Body.style();
        let width = ui.available_width().min(680.0);
        let text_width = (width - icon_size - 16.0).max(120.0);
        let title_h = self.title.map_or(0.0, |title| {
            text_size(ui, title, &title_style, palette.text_primary).y
        });
        let message_h = self.message.map_or(0.0, |message| {
            style::wrapped_height(
                ui,
                id.with("message-size"),
                message,
                &body_style,
                palette.text_secondary,
                text_width,
            )
        });
        let title_gap = if self.title.is_some() { 8.0 } else { 0.0 };
        let message_gap = if self.message.is_some() { 12.0 } else { 0.0 };
        let action_h = if self.action.is_some() {
            tokens.layout.control_height_small
        } else {
            0.0
        };
        let text_h = title_h + title_gap + message_h + message_gap + action_h;
        let height = icon_size.max(text_h).max(tokens.layout.control_height_medium);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        outcome.rect = rect;
        let previous_opacity = ui.opacity();
        ui.set_opacity(previous_opacity * t);
        // Icon column: 128/96 pt icon, 16 pt to the text block.
        icon_in(
            ui,
            id.with("icon"),
            Rect::from_min_size(rect.min, Vec2::splat(icon_size)),
            self.icon,
            palette.text_disabled,
        );
        let text_left = rect.left() + icon_size + 16.0;
        let mut y = rect.top();
        if let Some(title) = self.title {
            let title_rect = Rect::from_min_size(Pos2::new(text_left, y), Vec2::new(text_width, title_h));
            text_in(
                ui,
                id.with("title"),
                title_rect,
                Align2::LEFT_TOP,
                title,
                &title_style,
                palette.text_primary,
            );
            y += title_h + title_gap;
        }
        if let Some(message) = self.message {
            let message_rect = Rect::from_min_size(Pos2::new(text_left, y), Vec2::new(text_width, message_h));
            let _ = style::wrapped_text_in(
                ui,
                id.with("message"),
                message_rect,
                Align2::LEFT_TOP,
                message,
                &body_style,
                palette.text_secondary,
            );
            y += message_h + message_gap;
        }
        if let Some(label) = self.action {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        Pos2::new(text_left, y),
                        Vec2::new(text_width, tokens.layout.control_height_small),
                    ))
                    .id_salt(id.with("action")),
            );
            if super::button::Button::new(label)
                .show(&mut child, tokens)
                .clicked()
            {
                outcome.action = true;
            }
        }
        ui.set_opacity(previous_opacity);
        outcome
    }
}
/// A `SelectionBar`: the command strip that appears when items are selected.
///
/// Upstream: `Screenbox/Controls/SelectionBarControl.xaml` (3 uses) — it shows the selection count,
/// a select-all command, an optional play command and per-item commands, then leaves with an
/// implicit animation (`SelectionBarEntranceImplicitAnimation`).
#[derive(Clone, Debug)]
pub struct SelectionBar<'a> {
    id_salt: &'a str,
    count: usize,
    total: usize,
    commands: &'a [(&'a str, Icon)],
    /// Optional accelerator text per command (parallel to `commands`), e.g. `Some("Del")` for
    /// the Remove command (upstream `SelectionBarControl.xaml:44-49`: Delete accelerator enabled
    /// only while Remove is shown).
    accelerators: &'a [Option<&'a str>],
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
            id_salt: "selection-bar",
            count,
            total,
            commands,
            accelerators: &[],
            visible: count > 0,
        }
    }

    /// Sets the accelerator text per command (parallel to the command slice), e.g.
    /// `&[None, None, Some("Del")]`. A `Del`/`Delete` accelerator also invokes that command.
    #[must_use]
    pub const fn accelerators(mut self, accelerators: &'a [Option<&'a str>]) -> Self {
        self.accelerators = accelerators;
        self
    }

    /// Keys the bar's widget ids; two bars on one page need distinct salts.
    #[must_use]
    pub const fn id_salt(mut self, id_salt: &'a str) -> Self {
        self.id_salt = id_salt;
        self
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
        let id = ui.make_persistent_id(("selection-bar", self.id_salt));
        // The bar enters/leaves with the 167 ms Flyout token (plan: SelectionBar entrance 167 ms).
        let t = animation::progress(ui, id.with("visible"), self.visible, Transition::Flyout, tokens);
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
        // Upstream `SelectionBarControl.xaml` binds `ItemsSelected(n)` ("1 item selected" /
        // "N items selected") from the i18n tables.
        let count_text = super::style::cached_label(ui, id.with("count-text"), self.count as i64, || {
            screenbox_i18n::format_count(screenbox_i18n::Plural::ItemsSelected, self.count as u64)
        });
        let count_rect = text_at(
            ui,
            id.with("count"),
            Pos2::new(bar.left() + 16.0, bar.center().y),
            Align2::LEFT_CENTER,
            &count_text,
            &style,
            palette.text_primary,
        );
        // P-009: the selection count is announced as a status label.
        let count_label = count_text.clone();
        let count_response = ui.interact(count_rect, id.with("count-label"), Sense::hover());
        count_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, count_label.as_ref()));
        let mut x = bar.left() + 16.0 + text_size(ui, &count_text, &style, palette.text_primary).x + 16.0;
        let command_rect_size = tokens.layout.control_height_small;
        for (index, (label, icon)) in self.commands.iter().enumerate() {
            let command_rect = Rect::from_min_size(
                Pos2::new(x, bar.center().y - command_rect_size / 2.0),
                Vec2::new(command_rect_size + 8.0, command_rect_size),
            );
            let response = ui.interact(command_rect, id.with(("command", index)), Sense::click());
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
                id.with(("command-icon", index)),
                Rect::from_center_size(command_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                *icon,
                palette.text_primary,
            );
            let accelerator = self.accelerators.get(index).copied().flatten();
            response.widget_info(|| {
                let mut info = WidgetInfo::labeled(Role::Button, true, label);
                if let Some(accelerator) = accelerator {
                    info.hint_text = Some(accelerator.to_owned());
                }
                info
            });
            // P-023: command tooltips (with the accelerator text when there is one).
            let tip = match accelerator {
                Some(accelerator) => super::style::cached_label(
                    ui,
                    id.with(("command-tip", index)),
                    super::style::text_hash(&[label, accelerator]),
                    || format!("{label} ({accelerator})"),
                ),
                None => super::style::cached_label(
                    ui,
                    id.with(("command-tip", index)),
                    super::style::text_hash(&[label]),
                    || (*label).to_owned(),
                ),
            };
            super::menu::tooltip_if(true, &response, tokens, &tip);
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
        let clear = ui.interact(clear_rect, id.with("clear"), Sense::click());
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
            id.with("clear-icon"),
            Rect::from_center_size(clear_rect.center(), Vec2::splat(tokens.layout.icon_size)),
            Icon::Clear,
            palette.text_secondary,
        );
        let clear_label = screenbox_i18n::lookup(screenbox_i18n::Key::ClearSelection);
        clear.widget_info(|| WidgetInfo::labeled(Role::Button, true, clear_label));
        super::menu::tooltip_if(true, &clear, tokens, clear_label);
        if clear.clicked() {
            outcome.cleared = true;
        }
        if self.count < self.total {
            let select_all_rect = Rect::from_center_size(
                Pos2::new(bar.right() - 20.0 - command_rect_size - 8.0, bar.center().y),
                Vec2::splat(command_rect_size),
            );
            let select_all = ui.interact(select_all_rect, id.with("select-all"), Sense::click());
            focus_on_click(&select_all);
            if select_all.hovered() {
                ui.painter().rect_filled(
                    select_all_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            // Upstream `SelectionBarControl.xaml:17-38` uses `IsThreeState=True`: the select-all
            // command shows the indeterminate dash while only part of the page is selected.
            super::selection::draw_indeterminate(
                ui,
                Rect::from_center_size(select_all_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                palette.text_secondary,
            );
            let select_all_label = screenbox_i18n::lookup(screenbox_i18n::Key::SelectAll);
            select_all.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, false, select_all_label));
            select_all.ctx.accesskit_node_builder(select_all.id, |node| {
                node.set_toggled(egui::accesskit::Toggled::Mixed);
            });
            super::menu::tooltip_if(
                true,
                &select_all,
                tokens,
                screenbox_i18n::lookup(screenbox_i18n::Key::SelectAllToolTip),
            );
            if select_all.clicked() {
                outcome.select_all = true;
            }
        }
        // Delete accelerator: invokes the command whose accelerator is `Del`/`Delete` (upstream
        // enables it only while the Remove command is visible, i.e. only when it is supplied).
        // Global accelerators only while no text field owns the keyboard and no popup/modal is
        // open: Delete typed in a TextBox must not remove items, and Escape closing a menu/dialog
        // must not also clear the selection.
        let now = ui.input(|input| input.time);
        let text_escape = ui
            .ctx()
            .data(|data| data.get_temp::<f64>(egui::Id::unique("text-input-escape")))
            .is_some_and(|time| time == now);
        let keyboard_free = self.visible
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.ctx().memory(|memory| memory.top_modal_layer().is_none());
        if keyboard_free
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
            && let Some(index) = self.accelerators.iter().position(|accelerator| {
                accelerator.is_some_and(|text| {
                    text.eq_ignore_ascii_case("del") || text.eq_ignore_ascii_case("delete")
                })
            })
        {
            outcome.command = Some(index);
        }
        // Escape cancels the selection while the bar is showing (upstream's clear accelerator).
        if keyboard_free
            && !text_escape
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            outcome.cleared = true;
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
