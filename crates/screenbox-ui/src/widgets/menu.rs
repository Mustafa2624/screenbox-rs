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

use super::selection::draw_check;
use super::style::{self, allocate_control, draw_focus_ring, focus_on_click, icon_in, text_at, text_size};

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
        }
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
}

impl MenuOutcome {
    /// The root entries were indexed by `activated`; `child` is relative to that sub-menu.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.activated.is_none() && self.child.is_none() && !self.closed
    }
}

/// Persistent highlight state of one menu surface.
#[derive(Clone, Copy, Debug, Default)]
struct MenuState {
    highlight: Option<usize>,
    open_sub: Option<usize>,
    sub_highlight: Option<usize>,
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
    width: f32,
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
        let mut state =
            ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("state"), MenuState::default));
        let mut outcome = MenuOutcome::default();

        // Keyboard navigation on the focused surface (the sub-menu surface when it is open).
        let keys = ctx.input(|input| {
            (
                input.key_pressed(Key::ArrowDown),
                input.key_pressed(Key::ArrowUp),
                input.key_pressed(Key::Home),
                input.key_pressed(Key::End),
                input.key_pressed(Key::Enter) || input.key_pressed(Key::Space),
                input.key_pressed(Key::Escape),
                input.key_pressed(Key::ArrowRight),
                input.key_pressed(Key::ArrowLeft),
            )
        });
        let (down, up, home, end, enter, escape, right, left) = keys;

        let indices = navigable(self.entries);
        let sub_active = is_root && state.open_sub.is_some();

        if escape {
            outcome.closed = true;
        }
        if !is_root && left {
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
                outcome.closed = true;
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
            }
            if enter && let Some(index) = state.highlight {
                match self.entries.get(index) {
                    Some(MenuEntry::Item(_)) => {
                        outcome.activated = Some(index);
                        outcome.closed = true;
                    }
                    Some(MenuEntry::Submenu(_)) => {
                        state.open_sub = Some(index);
                        state.sub_highlight = None;
                    }
                    _ => {}
                }
            }
        }

        let entries = self.entries;
        let width = self.width;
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
                        let highlighted = !sub_active && state.highlight == Some(index);
                        let (rect, activated) =
                            menu_item_row(ui, row_id, item, width, row_height, highlighted, tokens, &styles);
                        row_rects.push(rect);
                        if activated {
                            outcome.activated = Some(index);
                            outcome.closed = true;
                        }
                    }
                    MenuEntry::Submenu(sub) => {
                        let highlighted = state.highlight == Some(index) || state.open_sub == Some(index);
                        let (rect, opened) =
                            submenu_row(ui, row_id, sub, width, row_height, highlighted, tokens, &styles);
                        row_rects.push(rect);
                        if opened && sub.enabled {
                            state.open_sub = Some(index);
                            state.sub_highlight = None;
                        }
                    }
                }
            }
        });

        ctx.data_mut(|d| d.insert_temp(id.with("state"), state));

        let mut rect = response.map_or(Rect::NOTHING, |inner| inner.response.rect);

        if is_root
            && let Some(sub_index) = state.open_sub
            && let Some(MenuEntry::Submenu(sub)) = self.entries.get(sub_index)
            && let Some(row_rect) = row_rects.get(sub_index)
        {
            let anchor = pos2(rect.right() - 2.0, row_rect.top() - 4.0);
            let child_id = id.with(("sub", sub_index));
            let surface = Surface {
                entries: &sub.entries,
                width: measure_width(ctx, &sub.entries, &Styles::new(), tokens),
            };
            let (child_rect, child) = surface.show(ctx, child_id, anchor, tokens, false);
            if child.activated.is_some() || child.child.is_some() {
                outcome.opened_from = Some(sub_index);
                outcome.child = child.activated.or(child.child);
                outcome.closed = true;
            }
            if child.closed {
                outcome.closed = true;
            }
            if child_rect.is_positive() {
                rect = rect.union(child_rect);
            }
        }

        if outcome.closed {
            ctx.data_mut(|d| {
                d.remove_temp::<MenuState>(id.with("state"));
                d.remove_temp::<MenuState>(id.with(("sub-state", 0)));
            });
            let _ = &row_rects;
        }
        (rect, outcome)
    }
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
    let hovered = response.hovered() && item.enabled;
    let active = (hovered || highlighted) && item.enabled;
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.radii.control),
            palette.control_secondary.to_color32(),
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
            if checked {
                draw_check(
                    ui.painter(),
                    box_rect,
                    if item.enabled {
                        palette.accent
                    } else {
                        palette.text_disabled
                    },
                );
            } else if item.enabled {
                ui.painter().rect_stroke(
                    box_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0, palette.text_secondary.to_color32()),
                    StrokeKind::Inside,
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
) -> (Rect, bool) {
    let palette = tokens.palette;
    let (rect, response) = allocate_control(ui, Vec2::new(width, height), Sense::click(), sub.enabled);
    focus_on_click(&response);
    let active = (response.hovered() || highlighted) && sub.enabled;
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens.radii.control),
            palette.control_secondary.to_color32(),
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
    let opened = sub.enabled && (response.hovered() || response.clicked());
    (rect, opened)
}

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
    let styles = Styles::new();
    let surface = Surface {
        entries,
        width: measure_width(ctx, entries, &styles, tokens),
    };
    let (_, outcome) = surface.show(ctx, id, anchor, tokens, true);
    outcome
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
    let toggle = response.clicked()
        || (response.has_focus()
            && ctx.input(|input| {
                input.key_pressed(Key::Enter)
                    || input.key_pressed(Key::Space)
                    || input.key_pressed(Key::ArrowDown)
            }));
    if toggle {
        if egui::Popup::is_id_open(ctx, id) {
            egui::Popup::close_id(ctx, id);
        } else {
            egui::Popup::open_id(ctx, id);
        }
    }
    if !egui::Popup::is_id_open(ctx, id) {
        return None;
    }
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
    if response.secondary_clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        ctx.data_mut(|d| d.insert_temp(id.with("anchor"), pointer));
        egui::Popup::open_id(ctx, id);
    }
    let outside_click = ctx
        .input(|input| input.pointer.primary_clicked() || input.pointer.secondary_clicked())
        && !response.secondary_clicked();
    if !egui::Popup::is_id_open(ctx, id) {
        return None;
    }
    let anchor = ctx
        .data(|d| d.get_temp::<Pos2>(id.with("anchor")))
        .unwrap_or(response.rect.left_top());
    let outcome = show_menu(ctx, id, anchor, tokens, entries);
    if outcome.closed
        || !egui::Popup::is_id_open(ctx, id)
        || ctx.input(|input| input.key_pressed(Key::Escape))
        || (outside_click && !response.hovered())
    {
        egui::Popup::close_id(ctx, id);
        close_menu(ctx, id);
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
    let palette = tokens.palette;
    let style = TextRole::Caption.style();
    let frame = Frame::NONE
        .fill(palette.card.composite_over(palette.background).to_color32())
        .stroke(Stroke::new(1.0, palette.stroke.to_color32()))
        .corner_radius(CornerRadius::same(tokens.radii.control))
        .inner_margin(Margin::symmetric(8, 5))
        .shadow(style::shadow(tokens, tokens.elevation.flyout));
    // `for_enabled` waits for the hover delay and requires the pointer to actually be over the
    // widget; `for_widget` is open whenever it is called, which painted a tooltip in the corner of
    // every gallery capture.
    egui::Tooltip::for_enabled(response).show(|ui| {
        frame.show(ui, |ui| {
            let _ = text_at(
                ui,
                response.id.with("tooltip-text"),
                ui.cursor().min,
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
