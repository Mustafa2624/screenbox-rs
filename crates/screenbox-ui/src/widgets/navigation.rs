//! Navigation: `NavigationView` (expanded / compact / minimal), `NavigationViewItem`, the settings
//! item, pane search and the title-bar strip.
//!
//! Upstream: `Screenbox/Pages/MainPage.xaml:70-140` (`NavigationView` with
//! `CompactModeThresholdWidth="701"` / `ExpandedModeThresholdWidth="1058"`),
//! `Screenbox/Styles/NavigationView.xaml` (pane background, `NavigationViewContentGridBorderThickness`
//! `1,0,0,0`, corner radius 0, 36 pt pane search button) and `Screenbox.UI/Controls/NavigationViewEx`
//! (extra pane commands). The pane mode follows [`crate::tokens::BreakpointTokens::main_pane_mode`].
//!
//! Sizing (WinUI 3 defaults): 48 pt items, 40 pt icons, 320 pt expanded pane width, 48 pt compact pane
//! width, 8 pt item inset, 4 pt item radius. Upstream keeps the standard `NavigationView` chrome, so
//! these are the Fluent reference values rather than Screenbox overrides.

use egui::{Align2, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, WidgetInfo, accesskit::Role};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::{MainPaneMode, Rgba};
use crate::typography::TextRole;

use super::animation::{self, Transition};
use super::style::{
    self, State, allocate_control, draw_focus_ring, focus_on_click, icon_in, text_at, text_size,
};

/// Width of the pane in expanded mode (WinUI `NavigationViewOpenPaneLength`).
pub const OPEN_PANE_WIDTH: f32 = 320.0;
/// Width of the pane in compact mode (WinUI `NavigationViewCompactPaneLength`).
pub const COMPACT_PANE_WIDTH: f32 = 48.0;
/// Height of one pane item.
pub const ITEM_HEIGHT: f32 = 40.0;
/// Icon edge length inside a pane item.
pub const ITEM_ICON: f32 = 16.0;
/// Horizontal inset of the item highlight.
pub const ITEM_INSET: f32 = 4.0;

/// One entry in the navigation pane.
#[derive(Clone, Debug)]
pub struct NavItem<'a> {
    /// Stable identity for selection and focus (`"home"`, `"videos"`).
    pub id: &'a str,
    /// Visible label.
    pub label: &'a str,
    /// Leading icon.
    pub icon: Icon,
    /// Optional count badge (queue length, unread notifications).
    pub badge: Option<u32>,
}

impl<'a> NavItem<'a> {
    /// Creates a pane entry.
    #[must_use]
    pub const fn new(id: &'a str, label: &'a str, icon: Icon) -> Self {
        Self {
            id,
            label,
            icon,
            badge: None,
        }
    }

    /// Adds a count badge.
    #[must_use]
    pub const fn badge(mut self, count: u32) -> Self {
        self.badge = Some(count);
        self
    }
}

/// What happened in the pane this frame.
#[derive(Clone, Debug, Default)]
pub struct NavigationOutcome {
    /// The id of the item activated this frame, if any.
    pub activated: Option<String>,
    /// `true` when the settings item was activated.
    pub settings_activated: bool,
    /// `true` when the pane toggle (hamburger) was pressed.
    pub toggle_requested: bool,
    /// `true` when the search entry was activated.
    pub search_requested: bool,
}

/// A `NavigationView` pane.
///
/// The caller supplies the mode (from [`crate::tokens::BreakpointTokens::main_pane_mode`]) and the
/// selected id; the widget reports activation. The pane is a vertical strip on the left; the caller
/// draws page content in the remaining space.
#[derive(Clone, Debug)]
pub struct NavigationView<'a> {
    id_salt: &'a str,
    items: &'a [NavItem<'a>],
    footer: &'a [NavItem<'a>],
    mode: MainPaneMode,
    selected: &'a str,
    show_search: bool,
    show_settings: bool,
    title: &'a str,
    pane_open: bool,
}

impl<'a> NavigationView<'a> {
    /// Creates a pane with the given items.
    #[must_use]
    pub const fn new(
        id_salt: &'a str,
        items: &'a [NavItem<'a>],
        mode: MainPaneMode,
        selected: &'a str,
    ) -> Self {
        Self {
            id_salt,
            items,
            footer: &[],
            mode,
            selected,
            show_search: true,
            show_settings: true,
            title: "Screenbox",
            pane_open: true,
        }
    }

    /// Sets the footer items (shown above the settings item).
    #[must_use]
    pub const fn footer(mut self, footer: &'a [NavItem<'a>]) -> Self {
        self.footer = footer;
        self
    }

    /// Shows or hides the search entry.
    #[must_use]
    pub const fn search(mut self, show: bool) -> Self {
        self.show_search = show;
        self
    }

    /// Shows or hides the settings item at the bottom.
    #[must_use]
    pub const fn settings(mut self, show: bool) -> Self {
        self.show_settings = show;
        self
    }

    /// Sets the window title shown in the title-bar strip.
    #[must_use]
    pub const fn title(mut self, title: &'a str) -> Self {
        self.title = title;
        self
    }

    /// In minimal mode, whether the overlay pane is currently open.
    #[must_use]
    pub const fn pane_open(mut self, open: bool) -> Self {
        self.pane_open = open;
        self
    }

    /// The width the pane will occupy in the current mode.
    #[must_use]
    pub fn width(&self) -> f32 {
        match self.mode {
            MainPaneMode::Expanded => OPEN_PANE_WIDTH,
            MainPaneMode::Compact => COMPACT_PANE_WIDTH,
            MainPaneMode::Minimal => {
                if self.pane_open {
                    OPEN_PANE_WIDTH
                } else {
                    0.0
                }
            }
        }
    }

    /// Shows the pane and the title-bar strip; returns what was activated.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, height: f32) -> NavigationOutcome {
        let palette = tokens.palette;
        let id = ui.make_persistent_id(("navigation", self.id_salt));
        let width = self.width();
        let expanded = matches!(self.mode, MainPaneMode::Expanded)
            || (matches!(self.mode, MainPaneMode::Minimal) && self.pane_open);
        let (pane_rect, pane_response) =
            ui.allocate_exact_size(Vec2::new(width.max(1.0), height), Sense::hover());
        let mut outcome = NavigationOutcome::default();

        // Pane background: acrylic in expanded mode, transparent when collapsed.
        if width > 0.0 {
            let fill = if expanded {
                palette.acrylic_fallback
            } else {
                Rgba::new(0, 0, 0, 0)
            };
            if fill.a != 0 {
                ui.painter().rect_filled(pane_rect, 0, fill.to_color32());
            }
        }
        // The content grid's 1 pt leading border (`NavigationViewContentGridBorderThickness` 1,0,0,0).
        if width > 0.0 && expanded {
            ui.painter().line_segment(
                [
                    Pos2::new(pane_rect.right(), pane_rect.top()),
                    Pos2::new(pane_rect.right(), pane_rect.bottom()),
                ],
                Stroke::new(1.0, palette.stroke.to_color32()),
            );
        }

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(pane_rect.shrink2(Vec2::new(0.0, 0.0)))
                .id_salt(id),
        );
        child.spacing_mut().item_spacing.y = 2.0;

        // Title bar strip: hamburger, title, search.
        let titlebar_height = tokens.layout.titlebar_standard_height;
        let (bar_rect, _) =
            child.allocate_exact_size(Vec2::new(pane_rect.width(), titlebar_height), Sense::hover());
        let mut x = bar_rect.left() + 4.0;
        let toggle_rect = Rect::from_center_size(
            Pos2::new(x + titlebar_height / 2.0, bar_rect.center().y),
            Vec2::splat(titlebar_height),
        );
        let toggle = child.interact(toggle_rect, id.with("pane-toggle"), Sense::click());
        focus_on_click(&toggle);
        let toggle_state = State::of(&toggle);
        if toggle_state.is_interacting() {
            child.painter().rect_filled(
                toggle_rect,
                CornerRadius::same(tokens.radii.control),
                palette.control.to_color32(),
            );
        }
        icon_in(
            &child,
            id.with("pane-toggle-icon"),
            Rect::from_center_size(toggle_rect.center(), Vec2::splat(ITEM_ICON)),
            Icon::Back,
            palette.text_primary,
        );
        toggle.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Toggle navigation pane"));
        if toggle.clicked() {
            outcome.toggle_requested = true;
        }
        if toggle.has_focus() {
            draw_focus_ring(child.painter(), toggle_rect, tokens);
        }
        x += titlebar_height + 4.0;
        if expanded {
            let title_style = TextRole::Body.style();
            let title_rect = Rect::from_min_max(
                Pos2::new(x, bar_rect.top()),
                Pos2::new(bar_rect.right() - 8.0, bar_rect.bottom()),
            );
            text_at(
                &child,
                id.with("title"),
                title_rect.left_center(),
                Align2::LEFT_CENTER,
                self.title,
                &title_style,
                palette.text_secondary,
            );
        }

        // Search entry.
        if self.show_search && expanded {
            child.add_space(4.0);
            let (search_rect, search_response) = allocate_control(
                &mut child,
                Vec2::new(pane_rect.width() - ITEM_INSET * 2.0, ITEM_HEIGHT),
                Sense::click(),
                true,
            );
            focus_on_click(&search_response);
            let search_state = State::of(&search_response);
            if search_state.is_interacting() {
                child.painter().rect_filled(
                    search_rect,
                    CornerRadius::same(tokens.radii.control),
                    palette.control.to_color32(),
                );
            }
            icon_in(
                &child,
                id.with("search-icon"),
                Rect::from_center_size(
                    Pos2::new(search_rect.left() + 16.0, search_rect.center().y),
                    Vec2::splat(ITEM_ICON),
                ),
                Icon::Search,
                palette.text_secondary,
            );
            text_at(
                &child,
                id.with("search-hint"),
                Pos2::new(search_rect.left() + 36.0, search_rect.center().y),
                Align2::LEFT_CENTER,
                "Search",
                &TextRole::Body.style(),
                palette.text_secondary,
            );
            search_response.widget_info(|| WidgetInfo::labeled(Role::SearchInput, true, "Search"));
            if search_response.clicked() {
                outcome.search_requested = true;
            }
        }

        // Main items.
        child.add_space(4.0);
        for (index, item) in self.items.iter().enumerate() {
            let selected = item.id == self.selected;
            if let Some(activated) = nav_row(
                &mut child,
                id.with(("item", index)),
                item,
                expanded,
                selected,
                tokens,
            ) {
                outcome.activated = Some(activated.to_owned());
            }
        }

        // Footer + settings pinned to the bottom.
        let footer_height =
            (self.footer.len() as f32 + u8::from(self.show_settings) as f32) * (ITEM_HEIGHT + 2.0) + 8.0;
        let used = child.min_rect().height();
        if used + footer_height < pane_rect.height() {
            child.add_space(pane_rect.height() - used - footer_height);
        }
        for (index, item) in self.footer.iter().enumerate() {
            let selected = item.id == self.selected;
            if let Some(activated) = nav_row(
                &mut child,
                id.with(("footer", index)),
                item,
                expanded,
                selected,
                tokens,
            ) {
                outcome.activated = Some(activated.to_owned());
            }
        }
        if self.show_settings {
            let settings = NavItem::new("settings", "Settings", Icon::Settings);
            let selected = self.selected == "settings";
            if nav_row(
                &mut child,
                id.with("settings"),
                &settings,
                expanded,
                selected,
                tokens,
            )
            .is_some()
            {
                outcome.settings_activated = true;
            }
        }

        pane_response.widget_info(|| WidgetInfo::new(Role::Navigation));
        outcome
    }
}

/// Paints one pane row; returns its id when activated.
fn nav_row<'a>(
    ui: &mut Ui,
    id: Id,
    item: &NavItem<'a>,
    expanded: bool,
    selected: bool,
    tokens: &ThemeTokens,
) -> Option<&'a str> {
    let palette = tokens.palette;
    let (rect, response) = allocate_control(
        ui,
        Vec2::new(ui.available_width(), ITEM_HEIGHT),
        Sense::click(),
        true,
    );
    focus_on_click(&response);
    let highlight = Rect::from_min_max(
        Pos2::new(rect.left() + ITEM_INSET, rect.top()),
        Pos2::new(rect.right() - ITEM_INSET, rect.bottom()),
    );
    let state = State::of(&response);
    let hover_t = animation::progress(
        ui,
        id.with("hover"),
        state.is_interacting(),
        Transition::Brush,
        tokens,
    );
    let selected_t = animation::progress(ui, id.with("selected"), selected, Transition::Standard, tokens);
    // The selection indicator is a 3 pt accent bar on the leading edge.
    let indicator_width = 3.0 * selected_t;
    if indicator_width > 0.0 {
        let bar = Rect::from_min_max(
            Pos2::new(highlight.left() + 2.0, highlight.top() + 10.0),
            Pos2::new(
                highlight.left() + 2.0 + indicator_width,
                highlight.bottom() - 10.0,
            ),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), palette.accent.to_color32());
    }
    let fill = if selected {
        palette.control
    } else if state.is_interacting() {
        style::mix(Rgba::new(0, 0, 0, 0), palette.control, hover_t)
    } else {
        Rgba::new(0, 0, 0, 0)
    };
    if fill.a != 0 {
        ui.painter().rect_filled(
            highlight,
            CornerRadius::same(tokens.radii.control),
            fill.to_color32(),
        );
    }
    let icon_center = Pos2::new(highlight.left() + 20.0, highlight.center().y);
    icon_in(
        ui,
        id.with("icon"),
        Rect::from_center_size(icon_center, Vec2::splat(ITEM_ICON)),
        item.icon,
        if selected {
            palette.text_primary
        } else {
            palette.text_secondary
        },
    );
    if expanded {
        let style = TextRole::Body.style();
        text_at(
            ui,
            id.with("label"),
            Pos2::new(icon_center.x + 20.0, highlight.center().y),
            Align2::LEFT_CENTER,
            item.label,
            &style,
            if selected {
                palette.text_primary
            } else {
                palette.text_secondary
            },
        );
        if let Some(badge) = item.badge.filter(|badge| *badge > 0) {
            let text =
                super::style::cached_label(ui, id.with("badge-text"), i64::from(badge), || badge.to_string());
            let style = TextRole::Caption.style();
            let size = text_size(ui, &text, &style, palette.on_accent);
            let pill = Rect::from_center_size(
                Pos2::new(highlight.right() - 12.0 - size.x / 2.0, highlight.center().y),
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
                &text,
                &style,
                palette.on_accent,
            );
        }
    }
    if response.has_focus() {
        draw_focus_ring(ui.painter(), highlight, tokens);
    }
    let label = item.label;
    let badge = item.badge.unwrap_or(0);
    response.widget_info(|| {
        let mut info = WidgetInfo::selected(Role::Tab, true, selected, label);
        if badge > 0 {
            info.value = Some(f64::from(badge));
        }
        info
    });
    if response.clicked() { Some(item.id) } else { None }
}

/// The keyboard shortcut hint shown in the expanded pane footer (WinUI shows `Ctrl+…` accelerators).
#[must_use]
pub fn accelerator_hint(shortcut: &str) -> String {
    shortcut.to_owned()
}

/// The pane fill colour for a token set (exposed for tests).
#[must_use]
pub fn pane_fill(tokens: &ThemeTokens, expanded: bool) -> Rgba {
    if expanded {
        tokens.palette.acrylic_fallback
    } else {
        Rgba::new(0, 0, 0, 0)
    }
}

/// Item text colour for a token set (exposed for tests).
#[must_use]
pub fn item_text(tokens: &ThemeTokens, selected: bool) -> Rgba {
    if selected {
        tokens.palette.text_primary
    } else {
        tokens.palette.text_secondary
    }
}
