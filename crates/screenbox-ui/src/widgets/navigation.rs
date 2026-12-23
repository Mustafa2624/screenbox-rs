//! Navigation: `NavigationView` (expanded / compact / minimal), `NavigationViewItem`, the settings
//! item, pane search and the title-bar strip.
//!
//! Upstream: `Screenbox/Pages/MainPage.xaml:70-140` (`NavigationView` with
//! `CompactModeThresholdWidth="701"` / `ExpandedModeThresholdWidth="1058"`),
//! `Screenbox/Styles/NavigationView.xaml` (pane background, `NavigationViewContentGridBorderThickness`
//! `1,0,0,0`, corner radius 0, 36 pt pane search button) and `Screenbox.UI/Controls/NavigationViewEx`
//! (extra pane commands). The pane mode follows [`crate::tokens::BreakpointTokens::main_pane_mode`].
//!
//! Sizing (WinUI 3 defaults): 40 pt rows, 16 pt icons, 320 pt expanded pane width, 48 pt compact pane
//! width, 4 pt item inset, 4 pt item radius. The pane header row is 40 pt with a 40x36 pane toggle
//! (`NavigationViewPaneHeaderRowMinHeight`, `PaneToggleButtonWidth` / `PaneToggleButtonHeight`), and
//! the pane search sits in a 40 pt `AutoSuggestArea` inset 16 pt on both sides with 8 pt below it
//! (`NavigationViewAutoSuggestAreaHeight`, `NavigationViewAutoSuggestBoxMargin` 16,0). Upstream keeps
//! the standard `NavigationView` chrome, so these are the Fluent reference values rather than
//! Screenbox overrides.

use egui::{Align2, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, WidgetInfo, accesskit::Role};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::{MainPaneMode, Rgba};
use crate::typography::TextRole;

use super::animation::{self, Transition};
use super::input::{AutoSuggestBox, AutoSuggestOutcome, Suggestion};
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
/// Horizontal inset of the item highlight (`NavigationViewItemButtonMargin` 4,2).
pub const ITEM_INSET: f32 = 4.0;
/// Vertical inset of the item highlight, so a 40 pt row holds a 36 pt highlight
/// (`NavigationViewItemButtonMargin` 4,2 / `NavigationViewItemOnLeftMinHeight` 36).
pub const ITEM_VERTICAL_INSET: f32 = 2.0;
/// Height of the pane header row (`NavigationViewPaneHeaderRowMinHeight`).
pub const PANE_HEADER_HEIGHT: f32 = 40.0;
/// Width of the pane toggle button (`PaneToggleButtonWidth`).
pub const TOGGLE_BUTTON_WIDTH: f32 = 40.0;
/// Height of the pane toggle button (`PaneToggleButtonHeight`).
pub const TOGGLE_BUTTON_HEIGHT: f32 = 36.0;
/// Height of the pane search area (`NavigationViewAutoSuggestAreaHeight`).
pub const AUTO_SUGGEST_AREA_HEIGHT: f32 = 40.0;
/// Horizontal inset of the pane search box (`NavigationViewAutoSuggestBoxMargin` 16,0).
pub const AUTO_SUGGEST_INSET: f32 = 16.0;
/// Margin below the pane search area (`AutoSuggestArea` margin `0,0,0,8`).
pub const AUTO_SUGGEST_AREA_MARGIN: f32 = 8.0;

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
    /// Whether the item accepts input (WinUI `NavigationViewItem.IsEnabled`).
    pub enabled: bool,
    /// Hover tooltip text (upstream `AcceleratorService.ToolTip` with the first accelerator, e.g.
    /// `Home (Ctrl+H)`); `None` shows no tooltip.
    pub tooltip: Option<&'a str>,
    /// Access-key string from upstream `KeyboardResources` (e.g. `NH` for Home), shown as a key
    /// tip when the shell is in key-tip mode.
    pub access_key: Option<&'a str>,
    /// Renders as a horizontal divider instead of an item (`NavigationViewItemSeparator`).
    pub separator: bool,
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
            enabled: true,
            tooltip: None,
            access_key: None,
            separator: false,
        }
    }

    /// A `NavigationViewItemSeparator` divider spanning the pane (`MainPage.xaml:149`).
    #[must_use]
    pub const fn separator() -> Self {
        Self {
            id: "",
            label: "",
            icon: Icon::Home,
            badge: None,
            enabled: false,
            tooltip: None,
            access_key: None,
            separator: true,
        }
    }

    /// Sets the hover tooltip (label + first accelerator, upstream `AcceleratorService`).
    #[must_use]
    pub const fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Sets the access-key string (`NH`, `NM`, ...).
    #[must_use]
    pub const fn access_key(mut self, key: &'a str) -> Self {
        self.access_key = Some(key);
        self
    }

    /// Adds a count badge.
    #[must_use]
    pub const fn badge(mut self, count: u32) -> Self {
        self.badge = Some(count);
        self
    }

    /// Disables the item (inert, dimmed, still announced).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A clickable control's on-screen rect, so the shell can drive it with injected input and
/// report it to the E2E harness (`control` markers).
#[derive(Clone, Debug)]
pub struct ControlRect {
    /// The control's accessible label (item label, `Toggle navigation pane`, `Search`, `Back`).
    pub label: String,
    /// The control rect in screen points.
    pub rect: Rect,
}

/// What happened in the pane this frame.
#[derive(Clone, Debug, Default)]
pub struct NavigationOutcome {
    /// The id of the item activated this frame, if any.
    pub activated: Option<String>,
    /// Every interactive control drawn this frame with its rect.
    pub controls: Vec<ControlRect>,
    /// `true` when the settings item was activated.
    pub settings_activated: bool,
    /// `true` when the pane toggle (hamburger) was pressed (or Ctrl+E).
    pub toggle_requested: bool,
    /// `true` when the back button was pressed (only shown when `.back_button(true)`).
    pub back_requested: bool,
    /// `true` when the search entry was activated (the placeholder, unbound form).
    pub search_requested: bool,
    /// The outcome of the pane's `AutoSuggestBox`, when the caller bound a query to it.
    pub search: Option<AutoSuggestOutcome>,
}

/// A `NavigationView` pane.
///
/// The caller supplies the mode (from [`crate::tokens::BreakpointTokens::main_pane_mode`]) and the
/// selected id; the widget reports activation. The pane is a vertical strip on the left; the caller
/// draws page content in the remaining space.
///
/// Not `Clone`: a pane bound to a query owns a `&mut String` for its `AutoSuggestBox`.
#[derive(Debug)]
pub struct NavigationView<'a> {
    id_salt: &'a str,
    items: &'a [NavItem<'a>],
    footer: &'a [NavItem<'a>],
    mode: MainPaneMode,
    selected: &'a str,
    show_search: bool,
    focus_search: bool,
    show_settings: bool,
    title: &'a str,
    pane_open: bool,
    search_query: Option<&'a mut String>,
    search_suggestions: &'a [Suggestion],
    /// Whether the back button is enabled (upstream `NavigationView.IsBackEnabled`).
    back_enabled: bool,
    /// Whether the back button is visible at all (upstream desktop `BackButtonVisible=Auto` shows
    /// a disabled arrow at the root).
    show_back: bool,
    /// Whether `Ctrl+E` / `Ctrl+F` are consumed by the widget itself (P6-B2 behaviour, default
    /// `true`). The P6-B4 shell dispatches those chords through the P6-B3 accelerator registry
    /// and sets this to `false` so both never fire.
    pane_keys: bool,
    /// Whether key tips are shown at all (Alt pressed into access-key mode).
    key_tips_active: bool,
    /// After the first access-key character was pressed, narrows the tips to keys starting with it;
    /// `None` is the outer layer showing each control's first access-key character.
    key_tip_prefix: Option<char>,
    /// Key-tip text for the pane toggle (`E` from `NE`) and the search box (`F` from `NF`).
    toggle_key_tip: Option<&'a str>,
    search_key_tip: Option<&'a str>,
    back_key_tip: Option<&'a str>,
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
            focus_search: false,
            show_settings: true,
            title: "Screenbox",
            pane_open: true,
            search_query: None,
            search_suggestions: &[],
            back_enabled: false,
            show_back: false,
            pane_keys: true,
            key_tips_active: false,
            key_tip_prefix: None,
            toggle_key_tip: None,
            search_key_tip: None,
            back_key_tip: None,
        }
    }

    /// Key-tip mode for access keys: shows each control's next access-key character. `prefix`
    /// narrows the tips to keys beginning with that character, like WinUI key tips.
    #[must_use]
    pub const fn key_tips(mut self, active: bool, prefix: Option<char>) -> Self {
        self.key_tips_active = active;
        self.key_tip_prefix = prefix;
        self
    }

    /// Overrides the key-tip text for the pane toggle/search/back buttons (the caller derives them
    /// from `NavigationTogglePaneButtonKey`=`NE`, `NavigationPaneAutoSuggestButtonKey`=`NF`,
    /// `NavigationBackButtonKey`=`B`).
    #[must_use]
    pub const fn button_key_tips(
        mut self,
        toggle: Option<&'a str>,
        search: Option<&'a str>,
        back: Option<&'a str>,
    ) -> Self {
        self.toggle_key_tip = toggle;
        self.search_key_tip = search;
        self.back_key_tip = back;
        self
    }

    /// Whether the widget consumes `Ctrl+E` / `Ctrl+F` itself. The shell turns this off because
    /// the accelerator registry owns the chords and emits `TogglePane` / `FocusSearch`.
    #[must_use]
    pub const fn pane_keys(mut self, enabled: bool) -> Self {
        self.pane_keys = enabled;
        self
    }

    /// Deprecated no-op: minimal overlays always use the upstream 320 pt pane + light-dismiss
    /// scrim; kept so existing callers/tests compile.
    #[must_use]
    pub const fn minimal_full_overlay(self, enabled: bool) -> Self {
        let _ = enabled;
        self
    }

    /// Shows the back button in the pane header (upstream `NavigationView.IsBackEnabled`); the
    /// caller enables it only while the content frame can go back and handles
    /// [`NavigationOutcome::back_requested`].
    #[must_use]
    pub const fn back_button(mut self, enabled: bool) -> Self {
        self.back_enabled = enabled;
        self.show_back = self.show_back || enabled;
        self
    }

    /// Shows the back/close arrow even when it is disabled (the upstream desktop
    /// `BackButtonVisible=Auto` behaviour: visible but inert at the root).
    #[must_use]
    pub const fn back_visible(mut self, visible: bool) -> Self {
        self.show_back = visible;
        self
    }

    /// Binds the pane search to an [`AutoSuggestBox`] (upstream `NavigationView.AutoSuggestBox`).
    ///
    /// Without a binding the search entry is a placeholder that only reports
    /// [`NavigationOutcome::search_requested`]; with one it is the real Fluent suggestion box,
    /// with IME-safe editing, keyboard navigation and the outcome in [`NavigationOutcome::search`].
    #[must_use]
    pub fn search_box(mut self, query: &'a mut String, suggestions: &'a [Suggestion]) -> Self {
        self.search_query = Some(query);
        self.search_suggestions = suggestions;
        self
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

    /// Focuses the pane's `AutoSuggestBox` on this frame (used when the caller opens the pane from
    /// the compact search button or Ctrl+F).
    #[must_use]
    pub const fn focus_search(mut self, focus: bool) -> Self {
        self.focus_search = focus;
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
    ///
    /// A closed pane is the compact strip in every mode, and 0 in minimal mode (the overlay is
    /// drawn over the content instead). An expanded pane that is closed therefore collapses to the
    /// icon strip rather than staying wide, matching the WinUI `DisplayMode` transition.
    #[must_use]
    pub fn width(&self) -> f32 {
        match self.mode {
            // Expanded collapses to the icon rail when the pane is closed and takes the full width
            // when open.
            MainPaneMode::Expanded if self.pane_open => OPEN_PANE_WIDTH,
            MainPaneMode::Expanded => COMPACT_PANE_WIDTH,
            // Compact always lays out the 48 pt rail: an open pane floats above the content as an
            // overlay with a scrim (P6-B2 / WinUI `DisplayMode=LeftCompact`), so the content width
            // must not change when it opens.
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
        // Minimal closed lays out nothing in the hidden pane; its back + toggle header is drawn
        // below without allocating items (no stray icons, focus targets or controls).
        if width <= 0.0 {
            let mut outcome = NavigationOutcome::default();
            if self.mode == MainPaneMode::Minimal && !self.pane_open && self.show_back {
                let back_rect = Rect::from_min_size(Pos2::new(0.0, 4.0), Vec2::new(40.0, 32.0));
                let toggle_rect = Rect::from_min_size(Pos2::new(40.0, 4.0), Vec2::new(40.0, 36.0));
                let back_label = screenbox_i18n::lookup(screenbox_i18n::Key::Back);
                let back = ui.interact(back_rect, id.with("min-back"), Sense::click());
                focus_on_click(&back);
                if self.back_enabled && State::of(&back).is_interacting() {
                    ui.painter().rect_filled(
                        back_rect,
                        CornerRadius::same(tokens.radii.control),
                        palette.control.to_color32(),
                    );
                }
                let back_color = if self.back_enabled {
                    palette.text_primary
                } else {
                    palette.text_disabled
                };
                icon_in(
                    ui,
                    id.with("min-back-icon"),
                    Rect::from_center_size(back_rect.center(), Vec2::splat(20.0)),
                    Icon::Back,
                    back_color,
                );
                back.widget_info(|| WidgetInfo::labeled(Role::Button, self.back_enabled, back_label));
                if back.has_focus() {
                    draw_focus_ring(ui.painter(), back_rect, tokens);
                }
                if back.clicked() && self.back_enabled {
                    outcome.back_requested = true;
                }
                outcome.controls.push(ControlRect {
                    label: back_label.to_owned(),
                    rect: back_rect,
                });
                let toggle = ui.interact(toggle_rect, id.with("pane-toggle"), Sense::click());
                focus_on_click(&toggle);
                if State::of(&toggle).is_interacting() {
                    ui.painter().rect_filled(
                        toggle_rect,
                        CornerRadius::same(tokens.radii.control),
                        palette.control.to_color32(),
                    );
                }
                icon_in(
                    ui,
                    id.with("pane-toggle-icon"),
                    Rect::from_center_size(toggle_rect.center(), Vec2::splat(ITEM_ICON)),
                    Icon::GlobalNavButton,
                    palette.text_primary,
                );
                toggle.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Toggle navigation pane"));
                if toggle.has_focus() {
                    draw_focus_ring(ui.painter(), toggle_rect, tokens);
                }
                if toggle.clicked() {
                    outcome.toggle_requested = true;
                }
                outcome.controls.push(ControlRect {
                    label: "Toggle navigation pane".to_owned(),
                    rect: toggle_rect,
                });
            }
            return outcome;
        }
        let expanded = width >= OPEN_PANE_WIDTH;
        // Global pane accelerators (upstream `MainPage.xaml:96-101`): Ctrl+E toggles the pane and
        // Ctrl+F focuses the pane search (or asks the caller to open the pane when it is collapsed).
        let (toggle_accel, search_accel) = if self.pane_keys {
            ui.input_mut(|input| {
                (
                    input.consume_key(egui::Modifiers::COMMAND, egui::Key::E),
                    input.consume_key(egui::Modifiers::COMMAND, egui::Key::F),
                )
            })
        } else {
            (false, false)
        };
        // Ctrl+F focuses the search box directly when it is on screen (expanded pane or the open
        // compact overlay); otherwise the caller is asked to open the pane and focus next frame.
        let overlay_open =
            self.pane_open && matches!(self.mode, MainPaneMode::Compact | MainPaneMode::Minimal);
        let has_search_query = self.search_query.is_some();
        let search_focus =
            (search_accel || self.focus_search) && has_search_query && (expanded || overlay_open);
        let (pane_rect, pane_response) =
            ui.allocate_exact_size(Vec2::new(width.max(1.0), height), Sense::hover());
        let mut outcome = NavigationOutcome::default();

        // Pane background: upstream expanded pane is transparent over Mica on Windows 11
        // (`NavigationViewDefaultPaneBackground`); overlays paint their own acrylic fill.
        if width > 0.0 && expanded && overlay_open {
            ui.painter()
                .rect_filled(pane_rect, 0, palette.acrylic_fallback.to_color32());
        }
        // The content grid's single 1 pt leading border (`NavigationViewContentGridBorderThickness`
        // 1,0,0,0) from the top of the window to the bottom in non-Minimal modes.
        if width > 0.0 && self.mode != MainPaneMode::Minimal {
            ui.painter().line_segment(
                [
                    Pos2::new(pane_rect.right(), pane_rect.top()),
                    Pos2::new(pane_rect.right(), pane_rect.bottom()),
                ],
                Stroke::new(1.0, palette.stroke.to_color32()),
            );
        }

        // Render the pane body into `ui` at `pane_rect`; `expanded` switches between labels and
        // the icon-only rail. Shared by the inline pane and the compact-overlay pane.
        let render = |ui: &mut Ui, pane_rect: Rect, expanded: bool| -> NavigationOutcome {
            let mut outcome = NavigationOutcome::default();
            let mut controls: Vec<ControlRect> = Vec::new();
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(pane_rect.shrink2(Vec2::new(0.0, 0.0)))
                    .id_salt(id),
            );
            // Rows are 40 pt tall with a 36 pt highlight inside them (`NavigationViewItemButtonMargin`
            // 4,2), so consecutive rows touch; the vertical margin lives in the highlight, not in the
            // layout spacing.
            child.spacing_mut().item_spacing.y = 0.0;

            // Upstream WinUI 2.8.7 layout (`NavigationView.xaml`/`NavigationView_rs1_themeresources.xaml`):
            // ButtonHolderGrid margin 0,4 holds Back at (4,4,40,40) and the toggle below at
            // (4,46,40,36); in Minimal open the close arrow sits at (0,4,40,36) and the toggle shifts
            // to x=40..88; the AutoSuggestArea is 40 pt plus an 8 pt bottom margin.
            let key_tips_active = self.key_tips_active;
            let key_tip_prefix = self.key_tip_prefix;
            let toggle_key_tip = self.toggle_key_tip;
            let minimal_overlay = self.mode == MainPaneMode::Minimal && self.pane_open;
            let draw_toggle = |child: &mut Ui,
                               toggle_rect: Rect,
                               outcome: &mut NavigationOutcome,
                               controls: &mut Vec<ControlRect>| {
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
                    child,
                    id.with("pane-toggle-icon"),
                    Rect::from_center_size(toggle_rect.center(), Vec2::splat(ITEM_ICON)),
                    Icon::GlobalNavButton,
                    palette.text_primary,
                );
                toggle.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Toggle navigation pane"));
                controls.push(ControlRect {
                    label: "Toggle navigation pane".to_owned(),
                    rect: toggle_rect,
                });
                if toggle.clicked() {
                    outcome.toggle_requested = true;
                }
                if toggle.has_focus() {
                    draw_focus_ring(child.painter(), toggle_rect, tokens);
                }
                if key_tips_active
                    && let Some(tip) = toggle_key_tip.and_then(|tip| key_tip_char(tip, key_tip_prefix))
                {
                    paint_key_tip(child, id.with("toggle-key-tip"), toggle_rect, tip, tokens);
                }
            };
            let draw_back = |child: &mut Ui,
                             back_rect: Rect,
                             close_role: bool,
                             enabled: bool,
                             outcome: &mut NavigationOutcome,
                             controls: &mut Vec<ControlRect>| {
                let label = if close_role {
                    "Close".to_owned()
                } else {
                    screenbox_i18n::lookup(screenbox_i18n::Key::Back).to_owned()
                };
                let back = child.interact(back_rect, id.with("back"), Sense::click());
                focus_on_click(&back);
                if enabled && State::of(&back).is_interacting() {
                    child.painter().rect_filled(
                        back_rect,
                        CornerRadius::same(tokens.radii.control),
                        palette.control.to_color32(),
                    );
                }
                icon_in(
                    child,
                    id.with("back-icon"),
                    Rect::from_center_size(back_rect.center(), Vec2::splat(ITEM_ICON)),
                    Icon::Back,
                    if enabled {
                        palette.text_primary
                    } else {
                        palette.text_disabled
                    },
                );
                back.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));
                controls.push(ControlRect {
                    label,
                    rect: back_rect,
                });
                if back.clicked() && enabled {
                    if close_role {
                        outcome.toggle_requested = true;
                    } else {
                        outcome.back_requested = true;
                    }
                }
                if back.has_focus() {
                    draw_focus_ring(child.painter(), back_rect, tokens);
                }
                if key_tips_active
                    && let Some(tip) = self
                        .back_key_tip
                        .and_then(|tip| key_tip_char(tip, key_tip_prefix))
                {
                    paint_key_tip(child, id.with("back-key-tip"), back_rect, tip, tokens);
                }
            };

            // The app mark + "Screenbox" are the expanded pane's header brand (visually part of
            // the navigation pane, drawn behind the transparent titlebar). They are present only
            // while the pane is expanded and disappear together when the pane compacts/closes.
            let brand_layout: Option<(Rect, f32)> = if minimal_overlay {
                let (row, _) = child
                    .allocate_exact_size(Vec2::new(pane_rect.width(), PANE_HEADER_HEIGHT), Sense::hover());
                let close_rect = Rect::from_min_size(Pos2::new(0.0, 4.0), Vec2::new(40.0, 36.0));
                draw_back(&mut child, close_rect, true, true, &mut outcome, &mut controls);
                let toggle_rect = Rect::from_min_size(Pos2::new(40.0, 4.0), Vec2::new(40.0, 36.0));
                draw_toggle(&mut child, toggle_rect, &mut outcome, &mut controls);
                Some((row, 88.0))
            } else if self.show_back {
                let (back_row, _) =
                    child.allocate_exact_size(Vec2::new(pane_rect.width(), 44.0), Sense::hover());
                let back_rect = Rect::from_min_size(
                    Pos2::new(back_row.left() + ITEM_INSET, 4.0),
                    Vec2::new(TOGGLE_BUTTON_WIDTH, 40.0),
                );
                draw_back(
                    &mut child,
                    back_rect,
                    false,
                    self.back_enabled,
                    &mut outcome,
                    &mut controls,
                );
                let (toggle_row, _) = child
                    .allocate_exact_size(Vec2::new(pane_rect.width(), PANE_HEADER_HEIGHT), Sense::hover());
                let toggle_rect = Rect::from_min_size(
                    Pos2::new(toggle_row.left() + ITEM_INSET, toggle_row.top() + 4.0),
                    Vec2::new(TOGGLE_BUTTON_WIDTH, TOGGLE_BUTTON_HEIGHT),
                );
                draw_toggle(&mut child, toggle_rect, &mut outcome, &mut controls);
                Some((back_row, 48.0))
            } else {
                let (row, _) = child
                    .allocate_exact_size(Vec2::new(pane_rect.width(), PANE_HEADER_HEIGHT), Sense::hover());
                let x = row.left() + ITEM_INSET;
                let toggle_rect = Rect::from_center_size(
                    Pos2::new(x + TOGGLE_BUTTON_WIDTH / 2.0, row.center().y),
                    Vec2::new(TOGGLE_BUTTON_WIDTH, TOGGLE_BUTTON_HEIGHT),
                );
                draw_toggle(&mut child, toggle_rect, &mut outcome, &mut controls);
                Some((row, 48.0))
            };
            if expanded
                && !self.title.is_empty()
                && let Some((row, brand_x)) = brand_layout
            {
                let center_y = if self.show_back && !minimal_overlay {
                    row.top() + 24.0
                } else {
                    row.center().y
                };
                let logo = Rect::from_center_size(
                    Pos2::new(row.left() + brand_x + 8.0, center_y),
                    Vec2::splat(16.0),
                );
                crate::app_icon::paint(child.painter(), child.ctx(), logo);
                let title_style = TextRole::Caption.style();
                text_at(
                    &child,
                    id.with("title"),
                    Pos2::new(logo.left() + 32.0, center_y - 1.0),
                    Align2::LEFT_CENTER,
                    self.title,
                    &title_style,
                    palette.text_primary,
                );
            }
            // Search entry: the real `AutoSuggestBox` when the caller bound a query (upstream
            // `NavigationView.AutoSuggestBox`), otherwise a placeholder entry that reports activation.
            if self.show_search && expanded {
                // The 40 pt `AutoSuggestArea` centres a 32 pt box, inset 16 pt on both sides, with an
                // 8 pt margin above the menu items.
                let (area_rect, _) = child.allocate_exact_size(
                    Vec2::new(pane_rect.width(), AUTO_SUGGEST_AREA_HEIGHT),
                    Sense::hover(),
                );
                let box_height = tokens.layout.control_height_small;
                let box_rect = Rect::from_min_max(
                    Pos2::new(
                        area_rect.left() + AUTO_SUGGEST_INSET,
                        area_rect.center().y - box_height / 2.0,
                    ),
                    Pos2::new(
                        area_rect.right() - AUTO_SUGGEST_INSET,
                        area_rect.center().y + box_height / 2.0,
                    ),
                );
                if let Some(query) = self.search_query {
                    let mut box_ui = child.new_child(
                        egui::UiBuilder::new()
                            .max_rect(box_rect)
                            .id_salt(id.with("pane-search")),
                    );
                    let search = AutoSuggestBox::new(self.id_salt)
                        .width(box_rect.width())
                        .focus(search_focus)
                        .label(screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxToolTip))
                        .empty_template(screenbox_i18n::lookup(screenbox_i18n::Key::SearchNoResults))
                        .show(&mut box_ui, tokens, query, self.search_suggestions);
                    outcome.search = Some(search);
                } else {
                    let (search_rect, search_response) = allocate_control(
                        &mut child,
                        Vec2::new(box_rect.width(), box_height),
                        Sense::click(),
                        true,
                    );
                    // `allocate_control` follows the child's cursor, which is at the pane edge; the
                    // placeholder form draws on the same rect as the bound `AutoSuggestBox`.
                    let search_rect = Rect::from_min_size(box_rect.min, search_rect.size());
                    focus_on_click(&search_response);
                    let colors = style::control_colors(
                        tokens,
                        style::Variant::Standard,
                        State::of(&search_response),
                        false,
                    );
                    child.painter().rect_filled(
                        search_rect,
                        CornerRadius::same(tokens.radii.control),
                        colors.fill.to_color32(),
                    );
                    child.painter().rect_stroke(
                        search_rect,
                        CornerRadius::same(tokens.radii.control),
                        egui::Stroke::new(1.0, colors.border.to_color32()),
                        egui::StrokeKind::Inside,
                    );
                    text_at(
                        &child,
                        id.with("search-hint"),
                        Pos2::new(search_rect.left() + 12.0, search_rect.center().y),
                        Align2::LEFT_CENTER,
                        screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
                        &TextRole::Body.style(),
                        palette.text_secondary,
                    );
                    icon_in(
                        &child,
                        id.with("search-icon"),
                        Rect::from_center_size(
                            Pos2::new(search_rect.right() - box_height / 2.0, search_rect.center().y),
                            Vec2::splat(ITEM_ICON),
                        ),
                        Icon::Search,
                        palette.text_secondary,
                    );
                    search_response.widget_info(|| {
                        WidgetInfo::labeled(
                            Role::SearchInput,
                            true,
                            screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText),
                        )
                    });
                    if search_response.clicked() {
                        outcome.search_requested = true;
                    }
                    if self.key_tips_active
                        && let Some(tip) = self
                            .search_key_tip
                            .and_then(|tip| key_tip_char(tip, self.key_tip_prefix))
                    {
                        paint_key_tip(&child, id.with("search-key-tip"), search_rect, tip, tokens);
                    }
                }
                controls.push(ControlRect {
                    label: screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText).to_owned(),
                    rect: box_rect,
                });
                if self.key_tips_active
                    && has_search_query
                    && let Some(tip) = self
                        .search_key_tip
                        .and_then(|tip| key_tip_char(tip, self.key_tip_prefix))
                {
                    paint_key_tip(&child, id.with("search-key-tip-bound"), box_rect, tip, tokens);
                }
                child.add_space(AUTO_SUGGEST_AREA_MARGIN);
            } else if self.show_search {
                // Closed compact rail: WinUI swaps the AutoSuggestBox for
                // `PaneAutoSuggestButton` (40x36, icon E721, name "Search"; a click opens the pane
                // and focuses the search box).
                let (area_rect, _) = child.allocate_exact_size(
                    Vec2::new(pane_rect.width(), AUTO_SUGGEST_AREA_HEIGHT),
                    Sense::hover(),
                );
                let search_rect = Rect::from_min_size(
                    Pos2::new(area_rect.left() + ITEM_INSET, area_rect.top() + 2.0),
                    Vec2::new(TOGGLE_BUTTON_WIDTH, TOGGLE_BUTTON_HEIGHT),
                );
                let search = child.interact(search_rect, id.with("pane-search-button"), Sense::click());
                focus_on_click(&search);
                if State::of(&search).is_interacting() {
                    child.painter().rect_filled(
                        search_rect,
                        CornerRadius::same(tokens.radii.control),
                        palette.control.to_color32(),
                    );
                }
                icon_in(
                    &child,
                    id.with("pane-search-icon"),
                    Rect::from_center_size(search_rect.center(), Vec2::splat(20.0)),
                    Icon::Search,
                    palette.text_primary,
                );
                let label = screenbox_i18n::lookup(screenbox_i18n::Key::SearchBoxPlaceholderText);
                search.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                controls.push(ControlRect {
                    label: label.to_owned(),
                    rect: search_rect,
                });
                if search.clicked() {
                    outcome.search_requested = true;
                }
                if search.has_focus() {
                    draw_focus_ring(child.painter(), search_rect, tokens);
                }
                if self.key_tips_active
                    && let Some(tip) = self
                        .search_key_tip
                        .and_then(|tip| key_tip_char(tip, self.key_tip_prefix))
                {
                    paint_key_tip(&child, id.with("search-key-tip-rail"), search_rect, tip, tokens);
                }
                child.add_space(AUTO_SUGGEST_AREA_MARGIN);
            } else {
                // No search area (`.search` off): keep the 4 pt gap under the header.
                child.add_space(4.0);
            }

            // Main items.
            for (index, item) in self.items.iter().enumerate() {
                if item.separator {
                    nav_separator(&mut child, id.with(("separator", index)), tokens);
                    continue;
                }
                let selected = item.id == self.selected;
                let key_tip = key_tip_for(item.access_key, self.key_tips_active, self.key_tip_prefix);
                if let Some(activated) = nav_row(
                    &mut child,
                    id.with(("item", index)),
                    item,
                    expanded,
                    selected,
                    tokens,
                    key_tip,
                    &mut controls,
                ) {
                    outcome.activated = Some(activated.to_owned());
                }
            }

            // Footer + settings pinned to the bottom.
            let footer_height =
                (self.footer.len() as f32 + u8::from(self.show_settings) as f32) * ITEM_HEIGHT + 8.0;
            let used = child.min_rect().height();
            if used + footer_height < pane_rect.height() {
                child.add_space(pane_rect.height() - used - footer_height);
            }
            for (index, item) in self.footer.iter().enumerate() {
                if item.separator {
                    nav_separator(&mut child, id.with(("footer-separator", index)), tokens);
                    continue;
                }
                let selected = item.id == self.selected;
                let key_tip = key_tip_for(item.access_key, self.key_tips_active, self.key_tip_prefix);
                if let Some(activated) = nav_row(
                    &mut child,
                    id.with(("footer", index)),
                    item,
                    expanded,
                    selected,
                    tokens,
                    key_tip,
                    &mut controls,
                ) {
                    outcome.activated = Some(activated.to_owned());
                }
            }
            if self.show_settings {
                // Upstream `MainPage.xaml:180-200`: the footer settings item is a real
                // `NavigationViewItem` with Tag="settings", label `Resources.Settings`, the gear
                // fallback icon and Ctrl+G; when the caller supplies its own footer item with id
                // "settings", that one is used instead (so it can carry the access key and tooltip).
                let has_settings = self.footer.iter().any(|item| item.id == "settings");
                if !has_settings {
                    let label = screenbox_i18n::lookup(screenbox_i18n::Key::Settings);
                    let settings = NavItem::new("settings", label, Icon::Settings);
                    let selected = self.selected == "settings";
                    if nav_row(
                        &mut child,
                        id.with("settings"),
                        &settings,
                        expanded,
                        selected,
                        tokens,
                        None,
                        &mut controls,
                    )
                    .is_some()
                    {
                        outcome.settings_activated = true;
                    }
                }
            }

            outcome.controls = controls;
            outcome
        };

        // P6-B2 / WinUI `DisplayMode=LeftCompact`: in compact mode an open pane floats above the
        // content as an overlay with a scrim (light dismiss) and does not change the content width.
        // Minimal mode draws the same overlay at the leading 320 pt (P6-B2 contract); the shell
        // passes `.pane_overlay(true)` when it already opened the pane from its own registry.
        if overlay_open {
            let screen = ui.ctx().content_rect();
            // Upstream SplitView overlay pane is 320 pt wide in Compact and Minimal; the
            // light-dismiss dim layer covers the rest of the window starting at the overlay's right
            // edge and top (never under the titlebar or the pane itself).
            let overlay_rect = Rect::from_min_size(pane_rect.min, Vec2::new(OPEN_PANE_WIDTH, height));
            let scrim_rect =
                Rect::from_min_max(Pos2::new(overlay_rect.right(), overlay_rect.top()), screen.max);
            let scrim = ui.interact(scrim_rect, id.with("pane-scrim"), Sense::click());
            ui.painter()
                .rect_filled(scrim_rect, 0, palette.background.to_color32().gamma_multiply(0.4));
            scrim.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close navigation pane"));
            if scrim.clicked() {
                outcome.toggle_requested = true;
            }
            let mut overlay_outcome: Option<NavigationOutcome> = None;
            egui::Area::new(id.with("pane-overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(overlay_rect.min)
                .show(ui.ctx(), |ui| {
                    ui.set_min_size(overlay_rect.size());
                    ui.set_max_size(overlay_rect.size());
                    ui.painter()
                        .rect_filled(overlay_rect, 0, palette.acrylic_fallback.to_color32());
                    ui.painter().line_segment(
                        [
                            Pos2::new(overlay_rect.right(), overlay_rect.top()),
                            Pos2::new(overlay_rect.right(), overlay_rect.bottom()),
                        ],
                        Stroke::new(1.0, palette.stroke.to_color32()),
                    );
                    // Block clicks on the pane's empty background from reaching the scrim below.
                    let blocker = ui.interact(overlay_rect, id.with("pane-overlay-block"), Sense::click());
                    blocker.widget_info(|| WidgetInfo::new(Role::Navigation));
                    overlay_outcome = Some(render(ui, overlay_rect, true));
                });
            if let Some(inner) = overlay_outcome {
                if inner.activated.is_some() {
                    outcome.activated = inner.activated;
                }
                if inner.settings_activated {
                    outcome.settings_activated = true;
                }
                if inner.toggle_requested {
                    outcome.toggle_requested = true;
                }
                if inner.back_requested {
                    outcome.back_requested = true;
                }
                if inner.search_requested {
                    outcome.search_requested = true;
                }
                if inner.search.is_some() {
                    outcome.search = inner.search;
                }
                outcome.controls = inner.controls;
            }
            pane_response.widget_info(|| WidgetInfo::new(Role::Navigation));
        } else {
            outcome = render(ui, pane_rect, expanded);
            pane_response.widget_info(|| WidgetInfo::new(Role::Navigation));
        }
        if toggle_accel {
            outcome.toggle_requested = true;
        }
        if search_accel && !search_focus {
            // The search is not on screen (collapsed pane or placeholder form): ask the caller to
            // open it rather than swallowing the shortcut.
            outcome.search_requested = true;
        }
        outcome
    }
}

/// Paints one pane row; returns its id when activated.
#[allow(clippy::too_many_arguments)]
fn nav_row<'a>(
    ui: &mut Ui,
    id: Id,
    item: &NavItem<'a>,
    expanded: bool,
    selected: bool,
    tokens: &ThemeTokens,
    key_tip: Option<char>,
    controls: &mut Vec<ControlRect>,
) -> Option<&'a str> {
    let palette = tokens.palette;
    let (rect, response) = allocate_control(
        ui,
        Vec2::new(ui.available_width(), ITEM_HEIGHT),
        Sense::click(),
        item.enabled,
    );
    focus_on_click(&response);
    controls.push(ControlRect {
        label: item.label.to_owned(),
        rect,
    });
    let highlight = Rect::from_min_max(
        Pos2::new(rect.left() + ITEM_INSET, rect.top() + ITEM_VERTICAL_INSET),
        Pos2::new(rect.right() - ITEM_INSET, rect.bottom() - ITEM_VERTICAL_INSET),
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
    // The selection indicator is a 3 pt × 16 pt accent pill at the highlight's leading edge
    // (`NavigationViewSelectionIndicatorWidth=3`, Height=16, Radius=2, x = pane x 4).
    let indicator_width = 3.0 * selected_t;
    if indicator_width > 0.0 {
        let bar = Rect::from_min_max(
            Pos2::new(highlight.left(), highlight.center().y - 8.0),
            Pos2::new(highlight.left() + indicator_width, highlight.center().y + 8.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), palette.accent.to_color32());
    }
    // WinUI `NavigationView_rs1_themeresources.xaml`: normal transparent, hover/selected
    // `SubtleFillColorSecondary`, pressed/selected+hover `SubtleFillColorTertiary`.
    let target_fill = match (selected, state) {
        (true, State::Hover | State::Pressed) => style::subtle_fill_selected(tokens),
        (true, _) => style::subtle_fill(tokens),
        (false, State::Pressed) => style::subtle_fill_selected(tokens),
        (false, State::Hover) => style::subtle_fill(tokens),
        (false, State::Disabled) => Rgba::new(0, 0, 0, 0),
        (false, State::Rest) => Rgba::new(0, 0, 0, 0),
    };
    let interacting = selected || state.is_interacting();
    let fill = style::mix(
        Rgba::new(0, 0, 0, 0),
        target_fill,
        if interacting { selected_t.max(hover_t) } else { 0.0 },
    );
    if fill.a != 0 {
        ui.painter().rect_filled(
            highlight,
            CornerRadius::same(tokens.radii.control),
            fill.to_color32(),
        );
    }
    let icon_center = Pos2::new(highlight.left() + 20.0, highlight.center().y);
    let text_color = if !item.enabled {
        palette.text_disabled
    } else if matches!(state, State::Pressed) {
        palette.text_secondary
    } else {
        palette.text_primary
    };
    icon_in(
        ui,
        id.with("icon"),
        Rect::from_center_size(icon_center, Vec2::splat(ITEM_ICON)),
        item.icon,
        text_color,
    );
    if expanded {
        let style = TextRole::Body.style();
        // Upstream `ContentPresenter Margin="4,-1,8,-1"` in the 40 pt icon column → label x=48.
        text_at(
            ui,
            id.with("label"),
            Pos2::new(highlight.left() + 44.0, highlight.center().y - 1.0),
            Align2::LEFT_CENTER,
            item.label,
            &style,
            text_color,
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
    let enabled = item.enabled;
    response.widget_info(|| {
        let mut info = WidgetInfo::selected(Role::Tab, enabled, selected, label);
        if badge > 0 {
            info.value = Some(f64::from(badge));
        }
        info
    });
    if let Some(tooltip) = item.tooltip {
        super::menu::tooltip(&response, tokens, tooltip);
    }
    if let Some(ch) = key_tip {
        let tip_rect = Rect::from_center_size(
            Pos2::new(
                if expanded {
                    highlight.right() - 20.0
                } else {
                    highlight.right() - 8.0
                },
                highlight.center().y,
            ),
            Vec2::splat(20.0),
        );
        paint_key_tip(ui, id.with("key-tip"), tip_rect, ch, tokens);
    }
    if response.clicked() && item.enabled {
        Some(item.id)
    } else {
        None
    }
}

/// Paints the \`NavigationViewItemSeparator\` divider: a 1 pt line inset inside the pane row area.
fn nav_separator(ui: &mut Ui, id: Id, tokens: &ThemeTokens) {
    // `NavigationViewItemSeparator`: 1 pt rectangle, Margin 0,3,0,4 (8 pt row), full pane width.
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    let y = rect.top() + 3.0;
    let _ = id;
    ui.painter().line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0, tokens.palette.stroke.to_color32()),
    );
}

/// The next access-key character for an item: the first character in the outer key-tip layer, or
/// the second character once the first was pressed (WinUI \`NH\` → outer \`N\`, then \`H\`).
fn key_tip_char(access_key: &str, prefix: Option<char>) -> Option<char> {
    let mut chars = access_key.chars();
    match prefix {
        None => chars.next(),
        Some(first) => {
            let a = chars.next()?;
            let b = chars.next()?;
            if a.eq_ignore_ascii_case(&first) {
                Some(b)
            } else {
                None
            }
        }
    }
}

fn key_tip_for(access_key: Option<&str>, active: bool, prefix: Option<char>) -> Option<char> {
    if !active {
        return None;
    }
    access_key.and_then(|key| key_tip_char(key, prefix))
}

/// Paints a WinUI key tip (the small bordered badge with the access-key character) centred on \`rect\`.
fn paint_key_tip(ui: &Ui, id: Id, rect: Rect, ch: char, tokens: &ThemeTokens) {
    let palette = tokens.palette;
    let badge = Rect::from_center_size(rect.center(), Vec2::new(24.0, 20.0));
    ui.painter()
        .rect_filled(badge, CornerRadius::same(4), palette.card.to_color32());
    ui.painter().rect_stroke(
        badge,
        CornerRadius::same(4),
        Stroke::new(1.5, palette.accent.to_color32()),
        egui::StrokeKind::Inside,
    );
    let text: String = ch.to_string();
    text_at(
        ui,
        id,
        badge.center(),
        Align2::CENTER_CENTER,
        &text,
        &TextRole::Caption.style(),
        palette.text_primary,
    );
}

// ---------------------------------------------------------------------------
// BreadcrumbBar
// ---------------------------------------------------------------------------

/// Height of the breadcrumb trail (plan § Design & icon contract: 32 pt chip/list row).
pub const BREADCRUMB_HEIGHT: f32 = 32.0;
/// Height of the `E76C` chevron separator box.
pub const BREADCRUMB_CHEVRON: f32 = 12.0;
/// Horizontal padding inside one crumb chip.
const CRUMB_PADDING_X: f32 = 8.0;
/// Width of the leading `…` overflow button.
const CRUMB_OVERFLOW_WIDTH: f32 = 32.0;

/// What the user chose in a [`BreadcrumbBar`] this frame.
#[derive(Clone, Debug, Default)]
pub struct BreadcrumbOutcome {
    /// Index into the full crumb slice that was clicked or activated (including a crumb picked
    /// from the `…` overflow flyout). The caller navigates up to this folder, like upstream
    /// `FolderViewPageViewModel.OnBreadcrumbBarItemClicked(index)`.
    pub clicked: Option<usize>,
    /// `true` when the `…` overflow button opened this frame.
    pub overflow_toggled: bool,
}

/// A horizontal breadcrumb trail (WinUI `BreadcrumbBar`).
///
/// Upstream uses it as the folder path header on `FolderViewPage`/`NetworkPage`/`VideosPage`
/// (`FolderViewPage.xaml:56-62`, `NetworkPage.xaml:31-36`, `VideosPage.xaml:95-97`). Clickable
/// crumbs are link-coloured and raise [`BreadcrumbOutcome::clicked`]; the last crumb is the current
/// folder (bold, primary colour, not clickable). When the available width cannot hold the whole
/// trail the last crumb is kept and the leading crumbs collapse into a `…` overflow button that
/// opens a flyout of the hidden crumbs. With no crumbs the control is hidden.
#[derive(Clone, Debug)]
pub struct BreadcrumbBar<'a> {
    id_salt: &'a str,
    crumbs: &'a [&'a str],
    enabled: bool,
    overflow_label: &'a str,
}

impl<'a> BreadcrumbBar<'a> {
    /// Creates a trail for `crumbs`, from the root (index 0) to the current folder (last index).
    #[must_use]
    pub const fn new(id_salt: &'a str, crumbs: &'a [&'a str]) -> Self {
        Self {
            id_salt,
            crumbs,
            enabled: true,
            overflow_label: "More",
        }
    }

    /// Disables the trail (inert and dimmed).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Accessible name of the `…` overflow button.
    #[must_use]
    pub const fn overflow_label(mut self, label: &'a str) -> Self {
        self.overflow_label = label;
        self
    }

    /// Shows the trail. Returns an empty outcome (and allocates nothing) while there is no path.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> BreadcrumbOutcome {
        let mut outcome = BreadcrumbOutcome::default();
        if self.crumbs.is_empty() {
            return outcome;
        }
        let palette = tokens.palette;
        let id = ui.make_persistent_id(("breadcrumb", self.id_salt));
        let body = TextRole::Body.style();
        let strong = TextRole::BodyStrong.style();
        let last = self.crumbs.len() - 1;

        // Measure every crumb: the text width plus the chip's 8 pt padding on both sides.
        let mut chip_widths: Vec<f32> = Vec::with_capacity(self.crumbs.len());
        for (index, crumb) in self.crumbs.iter().enumerate() {
            let style = if index == last { &strong } else { &body };
            chip_widths.push(text_size(ui, crumb, style, palette.text_primary).x + CRUMB_PADDING_X * 2.0);
        }
        let chevron_width = BREADCRUMB_CHEVRON + 2.0;
        let full_width: f32 =
            chip_widths.iter().sum::<f32>() + chevron_width * (self.crumbs.len().saturating_sub(1)) as f32;
        let available = ui.available_width();

        // Leading crumbs collapse into `…` only when the full trail does not fit. The last crumb is
        // always kept, and the longest suffix that fits next to the overflow button is shown.
        let (start, overflow) = if full_width <= available {
            (0usize, false)
        } else {
            let mut used = chip_widths[last] + CRUMB_OVERFLOW_WIDTH;
            let mut first = last;
            while first > 0 {
                let next = first - 1;
                let cost = chip_widths[next] + chevron_width;
                if used + cost > available {
                    break;
                }
                used += cost;
                first = next;
            }
            let hide = first > 0;
            (if hide { first } else { 0 }, hide)
        };

        let (row_rect, _row_response) =
            ui.allocate_exact_size(Vec2::new(available, BREADCRUMB_HEIGHT), Sense::hover());
        let mut x = row_rect.left();
        let text_y = row_rect.center().y;

        if overflow {
            let overflow_rect = Rect::from_min_size(
                row_rect.left_top(),
                Vec2::new(CRUMB_OVERFLOW_WIDTH, BREADCRUMB_HEIGHT),
            );
            let overflow_id = id.with("overflow");
            let sense = if self.enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(overflow_rect, overflow_id, sense);
            focus_on_click(&response);
            if response.hovered() && self.enabled {
                ui.painter().rect_filled(
                    overflow_rect,
                    CornerRadius::same(tokens.radii.control),
                    style::subtle_fill(tokens).to_color32(),
                );
            }
            if response.has_focus() {
                draw_focus_ring(ui.painter(), overflow_rect, tokens);
            }
            icon_in(
                ui,
                overflow_id.with("glyph"),
                Rect::from_center_size(overflow_rect.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::More,
                if self.enabled {
                    palette.text_primary
                } else {
                    palette.text_disabled
                },
            );
            let label = self.overflow_label;
            let enabled = self.enabled;
            response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
            if self.enabled {
                // Use the shared menu-button helper so the overflow flyout gets arrow-key focus
                // locking and restores focus to the overflow button on dismiss/choice.
                let popup_id = response.id.with("menu");
                let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
                let hidden: Vec<&str> = self.crumbs[..start].to_vec();
                let entries: Vec<super::menu::MenuEntry<'_>> = hidden
                    .iter()
                    .map(|crumb| super::menu::MenuEntry::Item(super::menu::MenuItem::new(crumb)))
                    .collect();
                if let Some(menu_outcome) = super::menu::menu_button(&response, tokens, &entries)
                    && let Some(chosen) = menu_outcome.activated
                {
                    outcome.clicked = Some(chosen);
                }
                if !was_open && egui::Popup::is_id_open(ui.ctx(), popup_id) {
                    outcome.overflow_toggled = true;
                }
            }
            x += CRUMB_OVERFLOW_WIDTH + chevron_width;
        }

        for index in start..self.crumbs.len() {
            let crumb = self.crumbs[index];
            let is_last = index == last;
            let style = if is_last { &strong } else { &body };
            let width = chip_widths[index];
            let chip_rect =
                Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(width, BREADCRUMB_HEIGHT));
            let colour = if !self.enabled {
                palette.text_disabled
            } else if is_last {
                palette.text_primary
            } else {
                palette.hyperlink
            };
            let link_id = id.with(("crumb-link", index));
            if is_last {
                // The current folder is announced as the current link but is not clickable.
                text_at(
                    ui,
                    id.with(("crumb", index)),
                    Pos2::new(chip_rect.left() + CRUMB_PADDING_X, text_y),
                    Align2::LEFT_CENTER,
                    crumb,
                    style,
                    colour,
                );
                let response = ui.interact(chip_rect, link_id, Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Link, self.enabled, crumb));
                // `aria-current="page"` lets a screen reader say which crumb is the current folder.
                response.ctx.accesskit_node_builder(response.id, |node| {
                    node.set_aria_current(egui::accesskit::AriaCurrent::Page);
                });
            } else {
                let sense = if self.enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let response = ui.interact(chip_rect, link_id, sense);
                focus_on_click(&response);
                if response.hovered() && self.enabled {
                    ui.painter().rect_filled(
                        chip_rect,
                        CornerRadius::same(tokens.radii.control),
                        style::subtle_fill(tokens).to_color32(),
                    );
                }
                text_at(
                    ui,
                    id.with(("crumb", index)),
                    Pos2::new(chip_rect.left() + CRUMB_PADDING_X, text_y),
                    Align2::LEFT_CENTER,
                    crumb,
                    style,
                    colour,
                );
                if response.has_focus() {
                    draw_focus_ring(ui.painter(), chip_rect, tokens);
                }
                let enabled = self.enabled;
                response.widget_info(|| WidgetInfo::labeled(Role::Link, enabled, crumb));
                if self.enabled && response.clicked() {
                    outcome.clicked = Some(index);
                }
            }
            x += width;
            if !is_last {
                let chevron_rect = Rect::from_center_size(
                    Pos2::new(x + chevron_width / 2.0, text_y),
                    Vec2::splat(BREADCRUMB_CHEVRON),
                );
                icon_in(
                    ui,
                    id.with(("chevron", index)),
                    chevron_rect,
                    Icon::ChevronRight,
                    if self.enabled {
                        palette.text_secondary
                    } else {
                        palette.text_disabled
                    },
                );
                x += chevron_width;
            }
        }
        outcome
    }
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
