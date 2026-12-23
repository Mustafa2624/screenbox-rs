//! Menus and tooltips: `MenuFlyout`, `MenuFlyoutItem`, `MenuFlyoutSeparator`, a one-level
//! `MenuFlyoutSubItem`, context menus and `ToolTip`.
//!
//! Upstream: `Screenbox/Flyouts/MediaMenuFlyout.xaml`, `Screenbox/Templates/MediaMenuFlyout.xaml`,
//! `Screenbox/Controls/PlayerControls.xaml` (playback-speed, repeat and cast menus) and the
//! context menus on list/grid items. Upstream sub-menus are one level deep, so one level is what
//! this module renders.
//!
//! The surface is the Fluent flyout: card fill over the window background, 1 pt stroke, 12 pt
//! radius, 4 pt inner margin and the `flyout` elevation shadow. Rows are 32 pt (`control_height_small`)
//! with a 16 pt icon column, a right-aligned accelerator label and a selection mark for toggle rows.

use egui::{
    Align2, CornerRadius, Frame, Id, Key, Margin, Order, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, accesskit::Role, pos2,
};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::{TextRole, TextStyle};

use super::style::{
    self, allocate_control, cancel_directional_focus, draw_focus_ring, focus_on_click, icon_in,
    lock_focus_arrows, lock_focus_arrows_for, subtle_fill, text_at, text_size,
};

/// Width of a row's leading icon column.
const ICON_COLUMN: f32 = 16.0;
/// Gap between the icon column and the label.
const LABEL_GAP: f32 = 8.0;
/// Horizontal padding inside the flyout.
const PADDING_X: f32 = 8.0;
/// Minimum flyout content width.
const MIN_WIDTH: f32 = 144.0;

/// A menu command.
#[derive(Clone, Debug)]
pub struct MenuItem<'a> {
    label: &'a str,
    icon: Option<Icon>,
    shortcut: Option<&'a str>,
    enabled: bool,
    toggle: Option<bool>,
    danger: bool,
    /// A radio choice (`RadioMenuFlyoutItem`): one of a group, so choosing it closes the menu.
    /// Plain toggles also close the menu on activation (WinUI `MenuFlyout` default).
    radio: bool,
}

impl<'a> MenuItem<'a> {
    /// Creates an enabled command.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            shortcut: None,
            enabled: true,
            toggle: None,
            danger: false,
            radio: false,
        }
    }

    /// Makes this item a radio choice: it closes the menu on activation.
    #[must_use]
    pub const fn radio(mut self) -> Self {
        self.radio = true;
        self
    }

    /// Whether activating this item keeps the menu open. Upstream/WinUI `MenuFlyout` closes on
    /// every activation (plain toggles included), so this is always `false` (kept for API/tests).
    #[must_use]
    pub const fn keeps_menu_open(&self) -> bool {
        let _ = (self.toggle, self.radio);
        false
    }

    /// Adds a leading icon.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows accelerator text on the right (`Ctrl+O`, `F11`).
    #[must_use]
    pub const fn shortcut(mut self, shortcut: &'a str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// Disables the item.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Makes the item a toggle (`ToggleMenuFlyoutItem`) showing `checked`.
    #[must_use]
    pub const fn toggle(mut self, checked: bool) -> Self {
        self.toggle = Some(checked);
        self
    }

    /// Styles the item as a destructive action in the error colour.
    #[must_use]
    pub const fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// The checked state of a toggle row, `None` for a command.
    #[must_use]
    pub const fn is_toggled(&self) -> Option<bool> {
        self.toggle
    }
}

/// The rows of one `RadioMenuFlyoutItem` group (`MenuFlyout` with `RadioMenuFlyoutItem` rows).
///
/// Exactly one row is checked: `selected` is clamped into the group, so a stale index from a
/// longer list still marks one row (DEF-033). Choosing a row reports its index in
/// [`MenuOutcome::activated`], the same as any other command.
pub fn radio_rows<'a>(labels: &'a [&'a str], selected: usize) -> Vec<MenuEntry<'a>> {
    let checked = if labels.is_empty() {
        None
    } else {
        Some(selected.min(labels.len() - 1))
    };
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| MenuEntry::Item(MenuItem::new(label).toggle(Some(index) == checked).radio()))
        .collect()
}

/// A one-level sub-menu (`MenuFlyoutSubItem`).
#[derive(Clone, Debug, Default)]
pub struct Submenu<'a> {
    label: &'a str,
    icon: Option<Icon>,
    enabled: bool,
    entries: Vec<MenuEntry<'a>>,
}

impl<'a> Submenu<'a> {
    /// Creates an enabled sub-menu.
    #[must_use]
    pub const fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            enabled: true,
            entries: Vec::new(),
        }
    }

    /// Adds a leading icon.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Disables the sub-menu.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Appends an entry.
    #[must_use]
    pub fn entry(mut self, entry: MenuEntry<'a>) -> Self {
        self.entries.push(entry);
        self
    }

    /// Appends a command.
    #[must_use]
    pub fn item(self, item: MenuItem<'a>) -> Self {
        self.entry(MenuEntry::Item(item))
    }

    /// Appends a separator.
    #[must_use]
    pub fn separator(self) -> Self {
        self.entry(MenuEntry::Separator)
    }
}

/// One row of a menu.
#[derive(Clone, Debug)]
pub enum MenuEntry<'a> {
    /// A command.
    Item(MenuItem<'a>),
    /// A separator line.
    Separator,
    /// A one-level sub-menu.
    Submenu(Submenu<'a>),
}

impl<'a> From<MenuItem<'a>> for MenuEntry<'a> {
    fn from(item: MenuItem<'a>) -> Self {
        Self::Item(item)
    }
}

impl<'a> From<Submenu<'a>> for MenuEntry<'a> {
    fn from(submenu: Submenu<'a>) -> Self {
        Self::Submenu(submenu)
    }
}

/// What the user did in a menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuOutcome {
    /// Index of the root entry activated this frame (a command; sub-menus are not activatable).
    pub activated: Option<usize>,
    /// Index of the root entry of an opened sub-menu next to an activated child, if any.
    pub opened_from: Option<usize>,
    /// Index of the child entry activated inside that sub-menu.
    pub child: Option<usize>,
    /// `true` when the menu asked to close (Esc, activation, click outside).
    pub closed: bool,
    /// `true` when a sub-menu closed but its parent menu stays open (Left arrow), as in a WinUI
    /// `MenuFlyoutSubItem` (DEF-032).
    pub sub_closed: bool,
}

impl MenuOutcome {
    /// The root entries were indexed by `activated`; `child` is relative to that sub-menu.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.activated.is_none() && self.child.is_none() && !self.closed && !self.sub_closed
    }
}

/// Persistent highlight state of one menu surface.
#[derive(Clone, Copy, Debug, Default)]
struct MenuState {
    highlight: Option<usize>,
    open_sub: Option<usize>,
    sub_highlight: Option<usize>,
    /// `true` when the open sub-menu was opened explicitly (click or keyboard). A pinned
    /// sub-menu stays open when the pointer leaves; a hover-opened one closes on leave.
    sub_pinned: bool,
}

/// Indices of the entries a keyboard can land on (enabled commands and sub-menus).
fn navigable(entries: &[MenuEntry<'_>]) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry {
            MenuEntry::Item(item) if item.enabled => Some(index),
            MenuEntry::Submenu(sub) if sub.enabled => Some(index),
            _ => None,
        })
        .collect()
}

/// Which way a keyboard step moves the highlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Next,
    Previous,
    First,
    Last,
}

/// Advances `current` over `indices`.
fn step(indices: &[usize], current: Option<usize>, movement: Move) -> Option<usize> {
    if indices.is_empty() {
        return None;
    }
    let position = current.and_then(|index| indices.iter().position(|entry| *entry == index));
    let next = match (movement, position) {
        (Move::First, _) => 0,
        (Move::Last, _) => indices.len() - 1,
        (Move::Next, Some(pos)) => (pos + 1) % indices.len(),
        (Move::Previous, Some(pos)) => (pos + indices.len() - 1) % indices.len(),
        (Move::Next, None) => 0,
        (Move::Previous, None) => indices.len() - 1,
    };
    Some(indices[next])
}

/// The shared styles of a menu surface.
struct Styles {
    item: TextStyle,
    caption: TextStyle,
}

impl Styles {
    fn new() -> Self {
        Self {
            item: TextRole::Body.style(),
            caption: TextRole::Caption.style(),
        }
    }
}

/// A fully resolved menu surface.
struct Surface<'a> {
    entries: &'a [MenuEntry<'a>],
    /// Keyboard highlight inherited from the parent menu's `sub_highlight` when this is a submenu
    /// surface (the root owns all keyboard handling while a submenu is open).
    inherited_highlight: Option<usize>,
}

impl<'a> Surface<'a> {
    /// Shows the surface at `anchor` and returns its outer rect and outcome.
    fn show(
        self,
        ctx: &egui::Context,
        id: Id,
        anchor: Pos2,
        tokens: &ThemeTokens,
        is_root: bool,
    ) -> (Rect, MenuOutcome) {
        let palette = tokens.palette;
        let row_height = tokens.layout.control_height_small;
        let styles = Styles::new();
        // Measured width, cached per surface id + content signature (P-032): re-laying out every
        // label on every frame allocated a String per label in the paint path.
        let width = measure_width_cached(ctx, id, self.entries, &styles, tokens);
        let mut state = if is_root {
            ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("state"), MenuState::default))
        } else {
            MenuState::default()
        };
        let mut outcome = MenuOutcome::default();

        // Keyboard navigation lives on the root surface only; while a submenu is open the root
        // steers the submenu's `sub_highlight` and passes it down as `inherited_highlight`. The
        // child surface only renders and handles pointer clicks, so the same key is never handled
        // twice (and a submenu never re-reads a stale highlight after reopening).
        let (down, up, home, end, enter, escape, right, left, tab) = if is_root {
            ctx.input(|input| {
                (
                    input.key_pressed(Key::ArrowDown),
                    input.key_pressed(Key::ArrowUp),
                    input.key_pressed(Key::Home),
                    input.key_pressed(Key::End),
                    input.key_pressed(Key::Enter) || input.key_pressed(Key::Space),
                    input.key_pressed(Key::Escape),
                    input.key_pressed(Key::ArrowRight),
                    input.key_pressed(Key::ArrowLeft),
                    input.key_pressed(Key::Tab),
                )
            })
        } else {
            (false, false, false, false, false, false, false, false, false)
        };

        let indices = navigable(self.entries);
        let sub_active = is_root && state.open_sub.is_some();

        // P-010: Tab closes the menu (`MenuFlyout` contract) instead of leaving a live popup behind
        // while focus moves elsewhere.
        if escape || tab {
            outcome.closed = true;
        }

        if sub_active {
            // Keys steer the open sub-menu.
            let sub_indices = state
                .open_sub
                .and_then(|index| match self.entries.get(index) {
                    Some(MenuEntry::Submenu(sub)) => Some(navigable(&sub.entries)),
                    _ => None,
                })
                .unwrap_or_default();
            if down {
                state.sub_highlight = step(&sub_indices, state.sub_highlight, Move::Next);
            }
            if up {
                state.sub_highlight = step(&sub_indices, state.sub_highlight, Move::Previous);
            }
            if home {
                state.sub_highlight = step(&sub_indices, state.sub_highlight, Move::First);
            }
            if end {
                state.sub_highlight = step(&sub_indices, state.sub_highlight, Move::Last);
            }
            if enter && let Some(child) = state.sub_highlight {
                outcome.opened_from = state.open_sub;
                outcome.child = Some(child);
                let keep = state
                    .open_sub
                    .and_then(|sub_index| match self.entries.get(sub_index) {
                        Some(MenuEntry::Submenu(sub)) => Some(keeps_menu_open(&sub.entries, child)),
                        _ => None,
                    })
                    .unwrap_or(false);
                if !keep {
                    outcome.closed = true;
                }
            }
            if left {
                // Left closes the sub-menu only; the parent menu stays open and keeps the focus.
                state.open_sub = None;
                state.sub_highlight = None;
                state.sub_pinned = false;
                outcome.sub_closed = true;
            }
        } else {
            if down {
                state.highlight = step(&indices, state.highlight, Move::Next);
            }
            if up {
                state.highlight = step(&indices, state.highlight, Move::Previous);
            }
            if home {
                state.highlight = step(&indices, state.highlight, Move::First);
            }
            if end {
                state.highlight = step(&indices, state.highlight, Move::Last);
            }
            if right
                && let Some(index) = state.highlight
                && matches!(self.entries.get(index), Some(MenuEntry::Submenu(_)))
            {
                state.open_sub = Some(index);
                state.sub_highlight = None;
                state.sub_pinned = true;
            }
            if enter && let Some(index) = state.highlight {
                match self.entries.get(index) {
                    Some(MenuEntry::Item(_)) => {
                        outcome.activated = Some(index);
                        // Multi-select toggles keep the menu open so several can be flipped.
                        if !keeps_menu_open(self.entries, index) {
                            outcome.closed = true;
                        }
                    }
                    Some(MenuEntry::Submenu(_)) => {
                        state.open_sub = Some(index);
                        state.sub_highlight = None;
                        state.sub_pinned = true;
                    }
                    _ => {}
                }
            }
        }

        if is_root && (down || up || home || end || left || right) {
            cancel_directional_focus(ctx);
        }

        let entries = self.entries;
        let mut row_rects: Vec<Rect> = Vec::with_capacity(entries.len());
        let frame = Frame::NONE
            .fill(palette.card.composite_over(palette.background).to_color32())
            .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
            .corner_radius(CornerRadius::same(tokens.radii.large))
            .inner_margin(Margin::same(4))
            .shadow(style::shadow(tokens, tokens.elevation.flyout));
        // The root surface is tied to egui's popup memory (opened by `menu_button`/`context_menu`,
        // kept alive each frame by `Popup::show`, closed on Escape or a click outside). A submenu
        // surface lives only while its parent renders it.
        let response = style::popup(ctx, id, anchor, 0.0, frame, is_root, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, entry) in entries.iter().enumerate() {
                let row_id = id.with(("row", index));
                match entry {
                    MenuEntry::Separator => {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 7.0), Sense::hover());
                        let y = rect.center().y;
                        ui.painter().line_segment(
                            [
                                pos2(rect.left() + PADDING_X, y),
                                pos2(rect.right() - PADDING_X, y),
                            ],
                            Stroke::new(1.0, palette.stroke.to_color32()),
                        );
                        row_rects.push(rect);
                    }
                    MenuEntry::Item(item) => {
                        let highlighted = if is_root {
                            !sub_active && state.highlight == Some(index)
                        } else {
                            self.inherited_highlight == Some(index)
                        };
                        let (rect, activated) =
                            menu_item_row(ui, row_id, item, width, row_height, highlighted, tokens, &styles);
                        row_rects.push(rect);
                        if activated {
                            outcome.activated = Some(index);
                            // Multi-select toggles keep the menu open.
                            if !keeps_menu_open(entries, index) {
                                outcome.closed = true;
                            }
                        }
                    }
                    MenuEntry::Submenu(sub) => {
                        let highlighted = state.highlight == Some(index) || state.open_sub == Some(index);
                        let row =
                            submenu_row(ui, row_id, sub, width, row_height, highlighted, tokens, &styles);
                        row_rects.push(row.rect);
                        if sub.enabled {
                            if row.clicked {
                                // Click toggles: an explicitly opened sub-menu closes on a second
                                // click; a hover-opened one is pinned open by the click.
                                if state.open_sub == Some(index) && state.sub_pinned {
                                    state.open_sub = None;
                                    state.sub_highlight = None;
                                    state.sub_pinned = false;
                                } else {
                                    state.open_sub = Some(index);
                                    state.sub_highlight = None;
                                    state.sub_pinned = true;
                                }
                            } else if row.hover_ready && state.open_sub != Some(index) {
                                // Hover opens after the dwell delay, but only for as long as the
                                // pointer stays over the row (or the sub-menu it opened).
                                state.open_sub = Some(index);
                                state.sub_highlight = None;
                                state.sub_pinned = false;
                            }
                        }
                    }
                }
            }
        });

        if is_root {
            ctx.data_mut(|d| d.insert_temp(id.with("state"), state));
        }

        let mut rect = response.map_or(Rect::NOTHING, |inner| inner.response.rect);
        let mut open_child_rect = Rect::NOTHING;

        if is_root
            && let Some(sub_index) = state.open_sub
            && let Some(MenuEntry::Submenu(sub)) = self.entries.get(sub_index)
            && let Some(row_rect) = row_rects.get(sub_index)
        {
            let anchor = pos2(rect.right() - 2.0, row_rect.top() - 4.0);
            let child_id = id.with(("sub", sub_index));
            let surface = Surface {
                entries: &sub.entries,
                inherited_highlight: state.sub_highlight,
            };
            let (child_rect, child) = surface.show(ctx, child_id, anchor, tokens, false);
            if child.activated.is_some() || child.child.is_some() {
                outcome.opened_from = Some(sub_index);
                outcome.child = child.activated.or(child.child);
                // A toggle inside the submenu keeps it (and the menu) open.
                let keep = child
                    .activated
                    .is_some_and(|child_index| keeps_menu_open(&sub.entries, child_index));
                if !keep {
                    outcome.closed = true;
                }
            }
            if child.sub_closed {
                state.open_sub = None;
                state.sub_highlight = None;
                outcome.sub_closed = true;
                ctx.data_mut(|d| d.insert_temp(id.with("state"), state));
            }
            if child.closed {
                outcome.closed = true;
            }
            if child_rect.is_positive() {
                open_child_rect = child_rect;
                rect = rect.union(child_rect);
            }
        }

        // A hover-opened sub-menu closes as soon as the pointer leaves both its parent row and the
        // sub-menu surface; a pinned (clicked / keyboard-opened) one stays until toggled or Left.
        if is_root
            && let Some(sub_index) = state.open_sub
            && !state.sub_pinned
            && let Some(pointer) = ctx.input(|input| input.pointer.hover_pos())
        {
            let over_row = row_rects
                .get(sub_index)
                .is_some_and(|rect| rect.contains(pointer));
            let over_child = open_child_rect.is_positive() && open_child_rect.contains(pointer);
            if !over_row && !over_child {
                state.open_sub = None;
                state.sub_highlight = None;
                ctx.data_mut(|d| d.insert_temp(id.with("state"), state));
            }
        }

        if outcome.closed && is_root {
            ctx.data_mut(|d| {
                d.remove_temp::<MenuState>(id.with("state"));
                for (index, entry) in self.entries.iter().enumerate() {
                    if matches!(entry, MenuEntry::Submenu(_)) {
                        d.remove_temp::<MenuState>(id.with(("sub", index)).with("state"));
                    }
                }
            });
        }
        (rect, outcome)
    }
}

/// Whether activating `entries[index]` should leave the menu open (always `false`: WinUI closes).
fn keeps_menu_open(entries: &[MenuEntry<'_>], index: usize) -> bool {
    matches!(entries.get(index), Some(MenuEntry::Item(item)) if item.keeps_menu_open())
}

#[allow(clippy::too_many_arguments)]
fn menu_item_row(
    ui: &mut Ui,
    id: Id,
    item: &MenuItem<'_>,
    width: f32,
    height: f32,
    highlighted: bool,
    tokens: &ThemeTokens,
    styles: &Styles,
) -> (Rect, bool) {
    let palette = tokens.palette;
    let (rect, response) = allocate_control(ui, Vec2::new(width, height), Sense::click(), item.enabled);
    focus_on_click(&response);
    lock_focus_arrows(ui, &response, true, true);
    let hovered = response.hovered() && item.enabled;
    let active = (hovered || highlighted) && item.enabled;
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.radii.control),
            subtle_fill(tokens).to_color32(),
        );
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), rect, tokens);
    }
    let text_color = if !item.enabled {
        palette.text_disabled
    } else if item.danger {
        palette.error
    } else {
        palette.text_primary
    };
    let icon_center = pos2(rect.left() + PADDING_X + ICON_COLUMN / 2.0, rect.center().y);
    match (item.icon, item.toggle) {
        (Some(icon), _) => {
            icon_in(
                ui,
                id.with("icon"),
                Rect::from_center_size(icon_center, Vec2::splat(ICON_COLUMN)),
                icon,
                text_color,
            );
        }
        (None, Some(checked)) => {
            let box_rect = Rect::from_center_size(icon_center, Vec2::splat(ICON_COLUMN));
            // WinUI `ToggleMenuFlyoutItem` rows show the check glyph only when checked; an
            // unchecked toggle row leaves the 16 pt icon column blank (no checkbox outline).
            if checked {
                // WinUI `ToggleMenuFlyoutItem` / `RadioMenuFlyoutItem` draw the 16 pt check glyph
                // in the item foreground (monochrome: white on dark menus), not the accent colour
                // and not shrunk like a 20 pt check box's tick.
                icon_in(
                    ui,
                    id.with("check"),
                    box_rect,
                    Icon::Check,
                    if item.enabled {
                        palette.text_primary
                    } else {
                        palette.text_disabled
                    },
                );
            }
        }
        (None, None) => {}
    }
    let label_x = rect.left() + PADDING_X + ICON_COLUMN + LABEL_GAP;
    text_at(
        ui,
        id.with("label"),
        pos2(label_x, rect.center().y),
        Align2::LEFT_CENTER,
        item.label,
        &styles.item,
        text_color,
    );
    if let Some(shortcut) = item.shortcut {
        text_at(
            ui,
            id.with("shortcut"),
            pos2(rect.right() - PADDING_X, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            &styles.caption,
            if item.enabled {
                palette.text_secondary
            } else {
                palette.text_disabled
            },
        );
    }
    let label = item.label;
    let enabled = item.enabled;
    response.widget_info(|| match item.toggle {
        Some(checked) => WidgetInfo::selected(Role::MenuItemCheckBox, enabled, checked, label),
        None => WidgetInfo::labeled(Role::MenuItem, enabled, label),
    });
    let activated = item.enabled && response.clicked();
    (rect, activated)
}

struct SubmenuRow {
    rect: Rect,
    clicked: bool,
    hover_ready: bool,
}

#[allow(clippy::too_many_arguments)]
fn submenu_row(
    ui: &mut Ui,
    id: Id,
    sub: &Submenu<'_>,
    width: f32,
    height: f32,
    highlighted: bool,
    tokens: &ThemeTokens,
    styles: &Styles,
) -> SubmenuRow {
    let palette = tokens.palette;
    let (rect, response) = allocate_control(ui, Vec2::new(width, height), Sense::click(), sub.enabled);
    focus_on_click(&response);
    lock_focus_arrows(ui, &response, true, true);
    let active = (response.hovered() || highlighted) && sub.enabled;
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.radii.control),
            subtle_fill(tokens).to_color32(),
        );
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), rect, tokens);
    }
    let text_color = if sub.enabled {
        palette.text_primary
    } else {
        palette.text_disabled
    };
    if let Some(icon) = sub.icon {
        let icon_center = pos2(rect.left() + PADDING_X + ICON_COLUMN / 2.0, rect.center().y);
        icon_in(
            ui,
            id.with("icon"),
            Rect::from_center_size(icon_center, Vec2::splat(ICON_COLUMN)),
            icon,
            text_color,
        );
    }
    text_at(
        ui,
        id.with("label"),
        pos2(rect.left() + PADDING_X + ICON_COLUMN + LABEL_GAP, rect.center().y),
        Align2::LEFT_CENTER,
        sub.label,
        &styles.item,
        text_color,
    );
    icon_in(
        ui,
        id.with("chevron"),
        Rect::from_center_size(
            pos2(rect.right() - PADDING_X - ICON_COLUMN / 2.0, rect.center().y),
            Vec2::splat(ICON_COLUMN),
        ),
        Icon::ChevronRightMed,
        if sub.enabled {
            palette.text_secondary
        } else {
            palette.text_disabled
        },
    );
    let label = sub.label;
    let enabled = sub.enabled;
    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, enabled, label));
    // P-026: hovering opens a submenu only after a short dwell (click / Right arrow open at once),
    // so diagonal pointer travel across the menu does not open submenus accidentally. While the
    // pointer dwells, ask for a repaint when the delay elapses so it opens without further motion.
    let now = ui.input(|input| input.time);
    let hover_key = id.with("submenu-hover-start");
    let hover_ready = if response.hovered() && sub.enabled {
        let start = ui
            .ctx()
            .data_mut(|data| *data.get_temp_mut_or_insert_with(hover_key, || now));
        let elapsed = now - start;
        if elapsed >= SUBMENU_HOVER_DELAY {
            true
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(SUBMENU_HOVER_DELAY - elapsed));
            false
        }
    } else {
        ui.ctx().data_mut(|data| data.remove_temp::<f64>(hover_key));
        false
    };
    SubmenuRow {
        rect,
        clicked: response.clicked() && sub.enabled,
        hover_ready,
    }
}

/// How long the pointer must dwell on a submenu row before the submenu opens (P-026).
const SUBMENU_HOVER_DELAY: f64 = 0.3;

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Shows a `MenuFlyout` at `anchor` (logical points) inside `ctx`.
///
/// The caller opens/closes it (see [`menu_button`]); this renders it for one frame and reports
/// what was activated. Dismiss with Esc, an activation or a click outside.
pub fn show_menu(
    ctx: &egui::Context,
    id: Id,
    anchor: Pos2,
    tokens: &ThemeTokens,
    entries: &[MenuEntry<'_>],
) -> MenuOutcome {
    let surface = Surface {
        entries,
        inherited_highlight: None,
    };
    let (_, outcome) = surface.show(ctx, id, anchor, tokens, true);
    outcome
}

/// Content hash of a menu's labels/shortcuts (no allocation), used as the width cache signature.
fn entries_signature(entries: &[MenuEntry<'_>]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    fn hash_entries(entries: &[MenuEntry<'_>], hasher: &mut std::collections::hash_map::DefaultHasher) {
        entries.len().hash(hasher);
        for entry in entries {
            match entry {
                MenuEntry::Separator => 0u8.hash(hasher),
                MenuEntry::Item(item) => {
                    1u8.hash(hasher);
                    item.label.hash(hasher);
                    item.shortcut.hash(hasher);
                    item.enabled.hash(hasher);
                }
                MenuEntry::Submenu(sub) => {
                    2u8.hash(hasher);
                    sub.label.hash(hasher);
                    hash_entries(&sub.entries, hasher);
                }
            }
        }
    }
    hash_entries(entries, &mut hasher);
    hasher.finish()
}

/// [`measure_width`] cached per surface id and content signature.
fn measure_width_cached(
    ctx: &egui::Context,
    id: Id,
    entries: &[MenuEntry<'_>],
    styles: &Styles,
    tokens: &ThemeTokens,
) -> f32 {
    let signature = entries_signature(entries);
    let key = id.with("measured-width");
    if let Some((cached_signature, width)) = ctx.data(|data| data.get_temp::<(u64, f32)>(key))
        && cached_signature == signature
    {
        return width;
    }
    let width = measure_width(ctx, entries, styles, tokens);
    ctx.data_mut(|data| data.insert_temp(key, (signature, width)));
    width
}

/// Content width of a menu, measured with the font engine (no `Ui` required).
fn measure_width(
    ctx: &egui::Context,
    entries: &[MenuEntry<'_>],
    styles: &Styles,
    tokens: &ThemeTokens,
) -> f32 {
    let palette = tokens.palette;
    let mut widest = MIN_WIDTH;
    for entry in entries {
        let content = match entry {
            MenuEntry::Separator => continue,
            MenuEntry::Item(item) => {
                let label = ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            item.label.to_owned(),
                            styles.item.font_id(),
                            palette.text_primary.to_color32(),
                        )
                        .size()
                        .x
                });
                let extra = item
                    .shortcut
                    .map(|text| {
                        24.0 + ctx.fonts_mut(|fonts| {
                            fonts
                                .layout_no_wrap(
                                    text.to_owned(),
                                    styles.caption.font_id(),
                                    palette.text_secondary.to_color32(),
                                )
                                .size()
                                .x
                        })
                    })
                    .unwrap_or(0.0);
                ICON_COLUMN + LABEL_GAP + label + extra
            }
            MenuEntry::Submenu(sub) => {
                let label = ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(
                            sub.label.to_owned(),
                            styles.item.font_id(),
                            palette.text_primary.to_color32(),
                        )
                        .size()
                        .x
                });
                ICON_COLUMN + LABEL_GAP + label + LABEL_GAP + ICON_COLUMN
            }
        };
        widest = widest.max(content);
    }
    widest + PADDING_X * 2.0
}

/// Closes any menu state stored under `id` (call when the caller dismisses a flyout).
pub fn close_menu(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| {
        d.remove_temp::<MenuState>(id.with("state"));
    });
}

/// A `MenuFlyout` attached to a button response.
///
/// Clicking the button (or Enter/Space/ArrowDown while focused) toggles the menu. Returns `None`
/// while closed, or the frame's outcome. The caller closes it by calling
/// `egui::Popup::close_id(ctx, popup_id)` where `popup_id = response.id.with("menu")` when
/// `outcome.closed` is true — [`menu_button`] already closes the popup and its stored state in that
/// case, so a caller that only reacts to selections needs no extra step.
pub fn menu_button(
    response: &Response,
    tokens: &ThemeTokens,
    entries: &[MenuEntry<'_>],
) -> Option<MenuOutcome> {
    if !response.enabled() {
        return None;
    }
    let id = response.id.with("menu");
    let ctx = &response.ctx;
    let was_open = egui::Popup::is_id_open(ctx, id);
    // Enter/Space on a focused button counts as a click in egui, so only a pointer click toggles an
    // already-open menu: while it is open those keys belong to the menu's own keyboard handling
    // (movement and activation), as in a WinUI `MenuFlyout`.
    let keyboard_activation =
        ctx.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space));
    let pointer_toggle = response.clicked() && !keyboard_activation;
    let keyboard_open = !was_open
        && response.has_focus()
        && ctx.input(|input| {
            input.key_pressed(Key::Enter)
                || input.key_pressed(Key::Space)
                || input.key_pressed(Key::ArrowDown)
        });
    if pointer_toggle || keyboard_open {
        if was_open {
            egui::Popup::close_id(ctx, id);
        } else {
            egui::Popup::open_id(ctx, id);
        }
    }
    if !egui::Popup::is_id_open(ctx, id) {
        return None;
    }
    // The anchor still has focus, so it must claim the arrows or egui walks focus out of the menu.
    lock_focus_arrows_for(ctx, response.id, true, true);
    let anchor = pos2(response.rect.left(), response.rect.bottom() + 2.0);
    let outcome = show_menu(ctx, id, anchor, tokens, entries);
    // `Popup::show` closes the memory popup itself on Escape and on a click outside; in that case
    // the stored highlight state has to go too.
    if outcome.closed
        || !egui::Popup::is_id_open(ctx, id)
        || ctx.input(|input| input.key_pressed(Key::Escape))
    {
        egui::Popup::close_id(ctx, id);
        close_menu(ctx, id);
        // P-002: focus returns to the invoker on dismissal.
        response.request_focus();
    }
    Some(outcome)
}

/// A context menu opened by secondary click on `response` at the pointer.
///
/// Returns `None` while closed. Closes on Esc, activation or a primary click elsewhere.
pub fn context_menu(
    response: &Response,
    tokens: &ThemeTokens,
    entries: &[MenuEntry<'_>],
) -> Option<MenuOutcome> {
    if !response.enabled() {
        return None;
    }
    let id = response.id.with("context-menu");
    let ctx = &response.ctx;
    // P-006: the context menu also opens from the keyboard: Shift+F10 or the Menu/Apps key on the
    // focused (or hovered) item, anchored at the item's lower-left rather than the pointer.
    let keyboard_request = (response.has_focus() || response.hovered())
        && ctx.input(|input| {
            // The F10 key event carries its own modifiers; `input.modifiers` is the end-of-frame
            // state and is back to NONE after a Shift+F10 press+release in one frame.
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: Key::F10,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.shift
                )
            }) || input.key_pressed(Key::Menu)
        });
    if keyboard_request {
        ctx.data_mut(|d| {
            d.insert_temp(
                id.with("anchor"),
                pos2(response.rect.left(), response.rect.bottom() + 2.0),
            );
        });
        egui::Popup::open_id(ctx, id);
    }
    if response.secondary_clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        ctx.data_mut(|d| d.insert_temp(id.with("anchor"), pointer));
        egui::Popup::open_id(ctx, id);
    }
    let pointer_click =
        ctx.input(|input| input.pointer.primary_clicked() || input.pointer.secondary_clicked());
    if !egui::Popup::is_id_open(ctx, id) {
        return None;
    }
    let anchor = ctx
        .data(|d| d.get_temp::<Pos2>(id.with("anchor")))
        .unwrap_or(response.rect.left_top());
    lock_focus_arrows_for(ctx, response.id, true, true);
    let outcome = show_menu(ctx, id, anchor, tokens, entries);
    // A click inside the menu popup (e.g. a multi-select toggle that keeps the menu open) is not an
    // outside click even though the pointer is not over the invoking widget.
    let click_inside_menu = ctx
        .read_response(id)
        .zip(ctx.input(|input| input.pointer.interact_pos()))
        .is_some_and(|(popup, pointer)| popup.rect.contains(pointer));
    let outside_click =
        pointer_click && !response.secondary_clicked() && !keyboard_request && !click_inside_menu;
    if outcome.closed
        || !egui::Popup::is_id_open(ctx, id)
        || ctx.input(|input| input.key_pressed(Key::Escape))
        || (outside_click && !response.hovered())
    {
        egui::Popup::close_id(ctx, id);
        close_menu(ctx, id);
        // P-002: focus returns to the right-clicked item.
        response.request_focus();
    }
    Some(outcome)
}

// ---------------------------------------------------------------------------
// Tooltip
// ---------------------------------------------------------------------------

/// Paints a Fluent tooltip bubble at `pos` in the tooltip layer and returns its rect.
///
/// Used by [`tooltip`] and by the component gallery. The bubble uses the card fill, 1 pt stroke,
/// 4 pt radius, 8/5 padding and the Caption role.
pub fn tooltip_bubble(ui: &Ui, id: Id, pos: Pos2, tokens: &ThemeTokens, text: &str) -> Rect {
    let palette = tokens.palette;
    let style = TextRole::Caption.style();
    let size = text_size(ui, text, &style, palette.text_primary);
    let pad = Vec2::new(8.0, 5.0);
    let rect = Rect::from_min_size(pos, size + pad * 2.0);
    let layer = ui.ctx().layer_painter(egui::LayerId::new(Order::Tooltip, id));
    layer.rect_filled(
        rect,
        CornerRadius::same(tokens.radii.control),
        palette.card.composite_over(palette.background).to_color32(),
    );
    layer.rect_stroke(
        rect,
        CornerRadius::same(tokens.radii.control),
        Stroke::new(1.0, palette.stroke.to_color32()),
        StrokeKind::Inside,
    );
    let _ = text_at(
        ui,
        id.with("text"),
        rect.min + pad,
        Align2::LEFT_TOP,
        text,
        &style,
        palette.text_primary,
    );
    rect
}

/// Shows a tooltip for a widget after egui's hover delay, styled with the Fluent tokens.
pub fn tooltip(response: &Response, tokens: &ThemeTokens, text: &str) {
    tooltip_if(response.enabled(), response, tokens, text);
}

/// Same as [`tooltip`], but suppressed when `enabled` is false.
///
/// A Fluent control paints its disabled state itself instead of disabling its egui `Ui`, so
/// `Response::enabled()` stays true for a disabled button. WinUI shows no tooltip on a disabled
/// control, so the owning widget passes its own flag here (DEF-031).
pub fn tooltip_if(enabled: bool, response: &Response, tokens: &ThemeTokens, text: &str) {
    let palette = tokens.palette;
    let style = TextRole::Caption.style();
    let frame = Frame::NONE
        .fill(palette.card.composite_over(palette.background).to_color32())
        .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
        .corner_radius(CornerRadius::same(tokens.radii.control))
        .inner_margin(Margin::symmetric(8, 5))
        .shadow(style::shadow(tokens, tokens.elevation.flyout));
    // `should_show_tooltip` waits for the hover delay and requires the pointer to actually be over
    // the widget; `for_widget` alone is open whenever it is called, which painted a tooltip in the
    // corner of every gallery capture. The owner's enabled flag gates it as well (DEF-031).
    let open = enabled && egui::Tooltip::should_show_tooltip(response, true);
    let mut tip = egui::Tooltip::for_widget(response);
    tip.popup = tip.popup.open(open);
    tip.show(|ui| {
        frame.show(ui, |ui| {
            // Allocate the text's size so the frame wraps it. Painting at `ui.cursor().min`
            // without allocating leaves the frame with no content, so it collapses to a tiny box
            // with the text dangling outside it (DEF-017).
            let size = text_size(ui, text, &style, palette.text_primary);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let _ = text_at(
                ui,
                response.id.with("tooltip-text"),
                rect.min,
                Align2::LEFT_TOP,
                text,
                &style,
                palette.text_primary,
            );
        });
    });
}

/// A `ToolTip` as a standalone widget shown under a hovered target region.
#[derive(Clone, Debug)]
pub struct ToolTip<'a> {
    text: &'a str,
}

impl<'a> ToolTip<'a> {
    /// Creates a tooltip with the given text.
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self { text }
    }

    /// Attaches the tooltip to a widget response.
    pub fn attach(self, response: &Response, tokens: &ThemeTokens) {
        tooltip(response, tokens, self.text);
    }

    /// Attaches the tooltip, suppressed when the owning control is disabled (DEF-031).
    pub fn attach_enabled(self, response: &Response, tokens: &ThemeTokens, enable: bool) {
        tooltip_if(enable, response, tokens, self.text);
    }

    /// Shows a tooltip bubble at an absolute position for one frame (gallery / tests).
    pub fn show_at(self, ui: &Ui, id: Id, pos: Pos2, tokens: &ThemeTokens) -> Rect {
        tooltip_bubble(ui, id, pos, tokens, self.text)
    }
}

/// Resolve a tooltip style colour for tests.
#[must_use]
pub fn tooltip_fill(tokens: &ThemeTokens) -> Rgba {
    tokens.palette.card.composite_over(tokens.palette.background)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_skips_separators_and_disabled() {
        let entries = vec![
            MenuEntry::Item(MenuItem::new("one")),
            MenuEntry::Separator,
            MenuEntry::Item(MenuItem::new("disabled").enabled(false)),
            MenuEntry::Item(MenuItem::new("two")),
        ];
        let indices = navigable(&entries);
        assert_eq!(indices, vec![0, 3]);
        assert_eq!(step(&indices, None, Move::Next), Some(0));
        assert_eq!(step(&indices, Some(0), Move::Next), Some(3));
        assert_eq!(step(&indices, Some(3), Move::Next), Some(0));
        assert_eq!(step(&indices, Some(0), Move::Previous), Some(3));
        assert_eq!(step(&indices, None, Move::Last), Some(3));
    }

    #[test]
    fn separators_only_has_no_keyboard_target() {
        let entries = vec![MenuEntry::Separator];
        assert!(navigable(&entries).is_empty());
        assert_eq!(step(&[], None, Move::Next), None);
    }

    #[test]
    fn submenu_counts_as_navigable() {
        let entries = vec![
            MenuEntry::Item(MenuItem::new("open")),
            MenuEntry::Submenu(Submenu::new("Play with").item(MenuItem::new("VLC"))),
        ];
        assert_eq!(navigable(&entries), vec![0, 1]);
    }
}
