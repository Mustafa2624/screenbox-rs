//! `CommandBar`/`CommandBarEx` and the `TitleBar` interface.
//!
//! Upstream: `Screenbox/Controls/SelectionBarControl.xaml` hosts AppBarButtons in a `CommandBar`
//! (68 pt `AppBarButtonDefaultWidth`, label margin 6,0,6,10), `Screenbox.UI/Controls/CommandBarEx`
//! preserves the overflow behaviour, and `Screenbox.UI/Controls/TitleBar` +
//! `TitleBar_themeresources.xaml` define the 32 pt `Standard` / 48 pt `Tall` title bar.

use egui::{Align2, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, WidgetInfo, accesskit::Role};

use crate::icons::Icon;
use crate::theme::ThemeTokens;
use crate::tokens::Rgba;
use crate::typography::TextRole;

use super::animation::{self, Transition};

use super::menu::{self, MenuEntry, MenuItem};
use super::style::{self, State, draw_focus_ring, focus_on_click, icon_in};

/// Width of an `AppBarButton` in a command bar (`AppBarButtonDefaultWidth`).
pub const APP_BAR_BUTTON_WIDTH: f32 = 68.0;
/// Height of a full (icon above label) command bar row: the WinUI `AppBarButton` default height.
pub const COMMAND_BAR_HEIGHT: f32 = 64.0;
/// Height of a compact (icon-only) command bar row.
pub const COMMAND_BAR_COMPACT_HEIGHT: f32 = 48.0;
/// Width of the overflow (ellipsis) button.
pub const OVERFLOW_BUTTON_WIDTH: f32 = 40.0;
/// Standard title bar height (`TitleBar_themeresources.xaml:70`).
pub const TITLEBAR_STANDARD_HEIGHT: f32 = 32.0;
/// Tall title bar height (`TitleBar_themeresources.xaml:71`).
pub const TITLEBAR_TALL_HEIGHT: f32 = 48.0;
/// Width of a caption button (`TitleBar` minimize/maximize/close).
pub const CAPTION_BUTTON_WIDTH: f32 = 46.0;
/// App icon edge (`TitleBar` `Icon`).
pub const TITLEBAR_ICON: f32 = 16.0;
/// Horizontal margin around the app icon (`TitleBarIconMargin` 16,0,16,0).
pub const TITLEBAR_ICON_MARGIN: f32 = 16.0;

/// One command in a [`CommandBar`].
#[derive(Clone, Debug)]
pub struct Command<'a> {
    /// Visible label; also the accessible name.
    pub label: &'a str,
    /// Leading glyph.
    pub icon: Option<Icon>,
    /// Whether the command is currently available.
    pub enabled: bool,
    /// Overflow priority: lower numbers stay in the bar longest (WinUI `CommandBar` priority order).
    pub priority: u8,
}

impl<'a> Command<'a> {
    /// Creates an enabled command.
    #[must_use]
    pub const fn new(label: &'a str, icon: Icon) -> Self {
        Self {
            label,
            icon: Some(icon),
            enabled: true,
            priority: 0,
        }
    }

    /// Disables the command.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sets the overflow priority (higher numbers overflow first).
    #[must_use]
    pub const fn priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }
}

/// What a [`CommandBar`] reported this frame.
#[derive(Clone, Debug)]
pub struct CommandBarOutcome {
    /// Index into the caller's command slice that was pressed (primary or overflow).
    pub command: Option<usize>,
    /// `true` when the bar overflowed at least one command this frame.
    pub overflowed: bool,
    /// The bar rect.
    pub rect: Rect,
}

/// A command bar: `AppBarButton`s with an overflow menu, WinUI `CommandBar` style.
///
/// Commands are laid out left to right with the 68 pt `AppBarButtonDefaultWidth`; those that do not
/// fit move into a trailing `…` (`E712`) overflow flyout, lowest priority first. Labels are hidden
/// in [`CommandBarMode::Compact`] (icon-only, tooltips carry the name).
#[derive(Clone, Debug)]
pub struct CommandBar<'a> {
    id_salt: &'a str,
    commands: &'a [Command<'a>],
    mode: CommandBarMode,
    overflow_label: &'a str,
}

/// How a [`CommandBar`] lays out its commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandBarMode {
    /// Icon above a label (`DefaultLabelPosition=Bottom`).
    Full,
    /// Icon-only with tooltips.
    Compact,
}

impl<'a> CommandBar<'a> {
    /// Creates a full command bar.
    #[must_use]
    pub const fn new(id_salt: &'a str, commands: &'a [Command<'a>]) -> Self {
        Self {
            id_salt,
            commands,
            mode: CommandBarMode::Full,
            overflow_label: "More",
        }
    }

    /// Uses the compact (icon-only) layout.
    #[must_use]
    pub const fn compact(mut self) -> Self {
        self.mode = CommandBarMode::Compact;
        self
    }

    /// Accessible name of the overflow button.
    #[must_use]
    pub const fn overflow_label(mut self, label: &'a str) -> Self {
        self.overflow_label = label;
        self
    }

    /// Shows the bar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> CommandBarOutcome {
        let mut outcome = CommandBarOutcome {
            command: None,
            overflowed: false,
            rect: Rect::NOTHING,
        };
        let id = ui.make_persistent_id(("command-bar", self.id_salt));
        let available = ui.available_width();
        let width = match self.mode {
            CommandBarMode::Full => APP_BAR_BUTTON_WIDTH,
            CommandBarMode::Compact => tokens.layout.control_height_small + 8.0,
        };
        // How many commands fit: if every command fits, show them all; only reserve room for the
        // overflow button when something must actually move.
        let all_fit = self.commands.len() as f32 * width <= available + 0.5;
        let max_visible = if all_fit {
            self.commands.len()
        } else {
            ((available - OVERFLOW_BUTTON_WIDTH) / width).floor().max(0.0) as usize
        };
        let mut overflow_indices: Vec<usize> = Vec::new();
        if self.commands.len() > max_visible {
            // Keep the highest-priority commands in the bar; the rest overflow in original order.
            let mut order: Vec<usize> = (0..self.commands.len()).collect();
            order.sort_by_key(|index| (self.commands[*index].priority, *index));
            let keep: Vec<usize> = order.into_iter().take(max_visible).collect();
            for index in 0..self.commands.len() {
                if !keep.contains(&index) {
                    overflow_indices.push(index);
                }
            }
            outcome.overflowed = true;
        }
        let row_height = match self.mode {
            CommandBarMode::Full => COMMAND_BAR_HEIGHT,
            CommandBarMode::Compact => COMMAND_BAR_COMPACT_HEIGHT,
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(available, row_height), Sense::hover());
        outcome.rect = rect;
        let mut x = rect.left();
        for (index, command) in self.commands.iter().enumerate() {
            if overflow_indices.contains(&index) {
                continue;
            }
            let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, row_height));
            if self.show_command(ui, id.with(("cmd", index)), cell, command, tokens) {
                outcome.command = Some(index);
            }
            x += width;
        }
        if outcome.overflowed {
            let cell = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(OVERFLOW_BUTTON_WIDTH, row_height),
            );
            let button = Rect::from_center_size(
                cell.center(),
                Vec2::new(OVERFLOW_BUTTON_WIDTH - 4.0, tokens.layout.control_height_small),
            );
            let response = ui.interact(button, id.with("overflow"), Sense::click());
            focus_on_click(&response);
            if response.hovered() {
                ui.painter().rect_filled(
                    button,
                    CornerRadius::same(tokens.radii.control),
                    style::subtle_fill(tokens).to_color32(),
                );
            }
            if response.has_focus() {
                draw_focus_ring(ui.painter(), button, tokens);
            }
            icon_in(
                ui,
                id.with("overflow-glyph"),
                Rect::from_center_size(button.center(), Vec2::splat(tokens.layout.icon_size)),
                Icon::More,
                tokens.palette.text_primary,
            );
            let label = self.overflow_label;
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
            // The overflow flyout lists the commands that did not fit, with their labels.
            let entries: Vec<MenuEntry<'_>> = overflow_indices
                .iter()
                .map(|index| {
                    let command = &self.commands[*index];
                    let item = MenuItem::new(command.label);
                    MenuEntry::Item(if command.enabled {
                        item
                    } else {
                        item.enabled(false)
                    })
                })
                .collect();
            if let Some(menu_outcome) = menu::menu_button(&response, tokens, &entries)
                && let Some(selected) = menu_outcome.activated
                && let Some(index) = overflow_indices.get(selected)
            {
                outcome.command = Some(*index);
            }
        }
        outcome
    }

    fn show_command(
        &self,
        ui: &mut Ui,
        id: Id,
        cell: Rect,
        command: &Command<'_>,
        tokens: &ThemeTokens,
    ) -> bool {
        let palette = tokens.palette;
        let compact = self.mode == CommandBarMode::Compact;
        // The hit target is the whole cell, as in a WinUI `AppBarButton` (the fill is inset 2 pt).
        let button = cell.shrink2(Vec2::new(2.0, 2.0));
        let response = if command.enabled {
            ui.interact(button, id, Sense::click())
        } else {
            ui.interact(button, id, Sense::hover())
        };
        focus_on_click(&response);
        let state = if command.enabled {
            State::of(&response)
        } else {
            State::Disabled
        };
        let t = animation::progress(
            ui,
            id.with("fill"),
            state.is_interacting(),
            Transition::Brush,
            tokens,
        );
        if t > 0.0 {
            ui.painter().rect_filled(
                button,
                CornerRadius::same(tokens.radii.control),
                style::subtle_fill(tokens).to_color32().gamma_multiply(t),
            );
        }
        if response.has_focus() {
            draw_focus_ring(ui.painter(), button, tokens);
        }
        let colour = if command.enabled {
            palette.text_primary
        } else {
            palette.text_disabled
        };
        let glyph = command.icon.unwrap_or(Icon::More);
        if compact || command.label.is_empty() {
            icon_in(
                ui,
                id.with("icon"),
                Rect::from_center_size(button.center(), Vec2::splat(tokens.layout.icon_size)),
                glyph,
                colour,
            );
        } else {
            // Full mode: the 16 pt icon sits in the upper half and the 12 pt label below it, with the
            // WinUI `AppBarButtonTextLabelMargin` (6,0,6,10) keeping the label off the bottom.
            let icon_center = Pos2::new(button.center().x, button.top() + 20.0);
            icon_in(
                ui,
                id.with("icon"),
                Rect::from_center_size(icon_center, Vec2::splat(tokens.layout.icon_size)),
                glyph,
                colour,
            );
            // A label wider than the 68 pt cell is clipped with an ellipsis rather than spilling
            // into the neighbouring command.
            let label_style = TextRole::Caption.style();
            let galley = style::clipped_galley(
                ui,
                id.with("label"),
                command.label,
                &label_style,
                colour,
                button.width() - 12.0,
            );
            let pos = Align2::CENTER_BOTTOM
                .anchor_size(Pos2::new(button.center().x, button.bottom() - 8.0), galley.size());
            ui.painter().galley(pos.min, galley, colour.to_color32());
        }
        let label = command.label;
        let enabled = command.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        if command.enabled && !command.label.is_empty() {
            // Icon-only commands rely on the tooltip for their name; labelled ones still get it in
            // compact mode where the label is hidden.
            if compact {
                super::menu::tooltip_if(true, &response, tokens, label);
            }
        }
        command.enabled && response.clicked()
    }
}

/// Height mode of a [`TitleBar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleBarHeight {
    /// 32 pt (`TitleBar` `HeightMode=Standard`).
    Standard,
    /// 48 pt (`HeightMode=Tall`).
    Tall,
}

impl TitleBarHeight {
    /// The pixel height of this mode.
    #[must_use]
    pub const fn height(self) -> f32 {
        match self {
            Self::Standard => TITLEBAR_STANDARD_HEIGHT,
            Self::Tall => TITLEBAR_TALL_HEIGHT,
        }
    }
}

/// Which caption button the user pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionButton {
    /// Minimize.
    Minimize,
    /// Maximize / restore.
    Maximize,
    /// Close.
    Close,
}

/// What a [`TitleBar`] reported this frame.
#[derive(Clone, Debug)]
pub struct TitleBarOutcome {
    /// Caption button pressed this frame.
    pub caption: Option<CaptionButton>,
    /// `true` when the drag region was double-clicked (maximize/restore).
    pub toggle_maximize: bool,
    /// `true` while a primary press is held on the drag region (the caller moves the window).
    pub dragging: bool,
    /// The bar rect.
    pub rect: Rect,
}

/// The application title bar (`TitleBar` interface for P6-B4).
///
/// Upstream `Screenbox.UI/Controls/TitleBar` + `TitleBar_themeresources.xaml`: a transparent strip
/// over the app backdrop, 32 pt (`Standard`) or 48 pt (`Tall`), an optional 16 pt app icon with a
/// 16 pt margin, a 12 pt Caption title trimmed to one line, and the minimize/maximize/close caption
/// buttons at 46 pt × height with Fluent hover fills. The drag region excludes interactive
/// children, and a double-click toggles maximize. Window dragging itself is P6-B4: this widget only
/// reports [`TitleBarOutcome::dragging`].
#[derive(Clone, Debug)]
pub struct TitleBar<'a> {
    id_salt: &'a str,
    title: &'a str,
    height: TitleBarHeight,
    icon: Option<Icon>,
    app_logo: bool,
    show_captions: bool,
    maximized: bool,
    active: bool,
    icon_leading_margin: f32,
    close_only: bool,
}

impl<'a> TitleBar<'a> {
    /// Creates a title bar showing `title`.
    #[must_use]
    pub const fn new(id_salt: &'a str, title: &'a str) -> Self {
        Self {
            id_salt,
            title,
            height: TitleBarHeight::Standard,
            icon: None,
            app_logo: false,
            show_captions: true,
            maximized: false,
            active: true,
            icon_leading_margin: TITLEBAR_ICON_MARGIN,
            close_only: false,
        }
    }

    /// Shows only the Close caption button (Linux shell titlebar; minimize/maximize are not
    /// exposed as custom caption buttons). The default keeps all three for the widget gallery.
    #[must_use]
    pub const fn close_only(mut self, close_only: bool) -> Self {
        self.close_only = close_only;
        self
    }

    /// Sets the icon's leading margin. The standalone widget default is the upstream
    /// `TitleBarIconMargin` 16 pt (`16,0,16,0`); the shell titlebar starts after `AppTitleBar.Margin`
    /// and overrides the leading margin to 0 (`0,0,16,0`), so the icon sits at the titlebar inset.
    #[must_use]
    pub const fn icon_leading_margin(mut self, margin: f32) -> Self {
        self.icon_leading_margin = margin;
        self
    }

    /// Whether the window is the active/focused window: inactive windows tint the caption glyphs
    /// with the upstream inactive foreground (#9B9B9B light / #717171 dark).
    #[must_use]
    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Sets the height mode.
    #[must_use]
    pub const fn height(mut self, height: TitleBarHeight) -> Self {
        self.height = height;
        self
    }

    /// Sets a single icon glyph as the title bar icon.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Draws the Screenbox app logo (the embedded upstream `Assets/Square44x44Logo.png` image)
    /// instead of a glyph icon. This is the app icon the shell title bar uses; the navigation
    /// pane's Videos item uses the Movies glyph.
    #[must_use]
    pub const fn app_logo(mut self) -> Self {
        self.app_logo = true;
        self
    }

    /// Shows or hides the caption buttons.
    #[must_use]
    pub const fn captions(mut self, show: bool) -> Self {
        self.show_captions = show;
        self
    }

    /// Tells the bar whether the window is maximized (the middle caption glyph switches).
    #[must_use]
    pub const fn maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    /// Shows the bar.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens) -> TitleBarOutcome {
        let mut outcome = TitleBarOutcome {
            caption: None,
            toggle_maximize: false,
            dragging: false,
            rect: Rect::NOTHING,
        };
        let palette = tokens.palette;
        let id = ui.make_persistent_id(("title-bar", self.id_salt));
        let height = self.height.height();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        outcome.rect = rect;
        // Upstream TitleBar: icon and title are vertically centred in the bar (Tall 48 → y=24),
        // the title margin 0,0,8,2 lifts its optical centre 1 pt.
        let content_center_y = rect.center().y;
        let caption_count = if self.close_only { 1.0 } else { 3.0 };
        let caption_width = if self.show_captions {
            CAPTION_BUTTON_WIDTH * caption_count
        } else {
            0.0
        };
        // The drag region stops before the caption buttons so they stay clickable.
        let drag = Rect::from_min_max(rect.min, Pos2::new(rect.right() - caption_width, rect.bottom()));
        let mut x = rect.left() + self.icon_leading_margin;
        if self.app_logo {
            let logo = Rect::from_center_size(
                Pos2::new(x + TITLEBAR_ICON / 2.0, content_center_y),
                Vec2::splat(TITLEBAR_ICON),
            );
            crate::app_icon::paint(ui.painter(), ui.ctx(), logo);
            x += TITLEBAR_ICON + TITLEBAR_ICON_MARGIN;
        } else if let Some(icon) = self.icon {
            icon_in(
                ui,
                id.with("icon"),
                Rect::from_center_size(
                    Pos2::new(x + TITLEBAR_ICON / 2.0, content_center_y),
                    Vec2::splat(TITLEBAR_ICON),
                ),
                icon,
                palette.text_primary,
            );
            x += TITLEBAR_ICON + TITLEBAR_ICON_MARGIN;
        }
        // Title: Caption 12 pt, trimmed to a single line inside the remaining drag region.
        let title_style = TextRole::Caption.style();
        let title_width = (drag.right() - x - 8.0).max(0.0);
        let inactive_tint = match tokens.theme {
            crate::theme::ResolvedTheme::Dark => egui::Color32::from_gray(0x71),
            crate::theme::ResolvedTheme::Light => egui::Color32::from_gray(0x9B),
        };
        let title_color = if self.active {
            palette.text_primary.to_color32()
        } else {
            inactive_tint
        };
        let galley = style::clipped_galley(
            ui,
            id.with("title"),
            self.title,
            &title_style,
            palette.text_primary,
            title_width,
        );
        // Upstream `TitleBarTitleMargin` is `0,0,8,2`: the 2 pt bottom margin lifts the caption 1 pt
        // for optical centring against the icon.
        let title_pos = Align2::LEFT_CENTER.anchor_size(Pos2::new(x, content_center_y - 1.0), galley.size());
        ui.painter().galley(title_pos.min, galley, title_color);

        // Drag region: starts the OS move only after the pointer passes the drag threshold (so a
        // click/double-click is never swallowed by a move grab), and double-click toggles maximize.
        let drag_response = ui.interact(drag, id.with("drag"), Sense::click_and_drag());
        outcome.dragging = drag_response.dragged() || drag_response.drag_started();
        if drag_response.double_clicked() {
            outcome.toggle_maximize = true;
        }

        if self.show_captions {
            // The caption glyphs are OS chrome, not upstream UI icons: on Windows the system draws
            // them (`ApplicationViewTitleBar` in `TitleBar.cs:416-430` only sets their colours), so
            // on Linux they are drawn here as 10 pt strokes instead of entering the icon register.
            let buttons: Vec<(CaptionButton, &str)> = if self.close_only {
                vec![(CaptionButton::Close, "Close")]
            } else {
                vec![
                    (CaptionButton::Minimize, "Minimize"),
                    (
                        CaptionButton::Maximize,
                        if self.maximized { "Restore" } else { "Maximize" },
                    ),
                    (CaptionButton::Close, "Close"),
                ]
            };
            let mut x = rect.right() - caption_width;
            for (action, label) in buttons {
                let cell =
                    Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(CAPTION_BUTTON_WIDTH, height));
                // P-031: caption buttons are window chrome — pointer-operable and in the AccessKit
                // tree, but not Tab stops (the OS does not put them in the client tab order).
                let response = ui.interact(cell, id.with(("caption", label)), Sense::CLICK);
                if response.hovered() || response.is_pointer_button_down_on() {
                    let fill = if response.is_pointer_button_down_on() {
                        style::subtle_fill_selected(tokens).to_color32()
                    } else {
                        style::subtle_fill(tokens).to_color32()
                    };
                    ui.painter().rect_filled(cell, CornerRadius::ZERO, fill);
                }
                let inactive = match tokens.theme {
                    crate::theme::ResolvedTheme::Dark => egui::Color32::from_gray(0x71),
                    crate::theme::ResolvedTheme::Light => egui::Color32::from_gray(0x9B),
                };
                let tint = if self.active {
                    if response.is_pointer_button_down_on() {
                        palette.text_secondary.to_color32()
                    } else {
                        palette.text_primary.to_color32()
                    }
                } else {
                    inactive
                };
                let glyph_rect =
                    Rect::from_center_size(Pos2::new(cell.center().x, content_center_y), Vec2::splat(10.0));
                draw_caption_glyph(ui.painter(), glyph_rect, action, self.maximized, tint);
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                if response.clicked() {
                    outcome.caption = Some(action);
                }
                x += CAPTION_BUTTON_WIDTH;
            }
        }
        outcome
    }
}

/// Paints a Windows caption glyph: minimize dash, maximize/restore squares, close cross.
fn draw_caption_glyph(
    painter: &egui::Painter,
    rect: Rect,
    action: CaptionButton,
    maximized: bool,
    colour: egui::Color32,
) {
    let stroke = Stroke::new(1.0, colour);
    match action {
        CaptionButton::Minimize => {
            let y = rect.center().y;
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], stroke);
        }
        CaptionButton::Maximize if maximized => {
            // Restore: two overlapping squares, the front one offset down-left.
            let back = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, rect.top()),
                Vec2::splat(rect.width() - 2.0),
            );
            let front = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + 2.0),
                Vec2::splat(rect.width() - 2.0),
            );
            painter.line_segment([back.left_top(), back.right_top()], stroke);
            painter.line_segment([back.right_top(), back.right_bottom()], stroke);
            painter.rect_stroke(front, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
        }
        CaptionButton::Maximize => {
            painter.rect_stroke(rect, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
        }
        CaptionButton::Close => {
            painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
            painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
        }
    }
}

/// The caption hover fill for a theme (exposed for tests).
#[must_use]
pub fn caption_hover(tokens: &ThemeTokens) -> Rgba {
    style::subtle_fill(tokens)
}

/// The title bar background: transparent over the app backdrop.
#[must_use]
pub const fn title_bar_fill() -> Rgba {
    Rgba::new(0, 0, 0, 0)
}
