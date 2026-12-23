//! Component gallery for the P6-B2 Fluent widget library.
//!
//! One page per control family, so every widget can be seen, clicked and keyboard-driven in light and
//! dark, at normal and high contrast, and at 100 % and 200 % scale. The pages are deterministic: no
//! page animates on its own except the indeterminate progress surfaces, and the theme/motion
//! switches are explicit, so a screenshot of a page is reproducible.
//!
//! Run with:
//!
//!     cargo run --offline -p screenbox-ui --example widgets_gallery -- --page buttons --theme dark
//!
//! Arguments: `--theme light|dark|system`, `--contrast normal|high`, `--motion normal|reduce|disabled`,
//! `--page buttons|inputs|selection|navigation|overlays|collections|feedback|all`.
//! Keys: `1` light, `2` dark, `3` system, `h` high contrast, `m` motion, `i` next page.
//!
//! Each state change prints one machine-readable line:
//! `P6B2_GALLERY page=buttons theme=dark contrast=normal motion=normal scale=1.000 resolved=dark high_contrast=false`.
//! A scale change prints `P6B2_GALLERY_SCALE scale=2.000`.

use eframe::egui;
use egui::{Align, CornerRadius, Layout, Margin, RichText};
use screenbox_ui::fonts;
use screenbox_ui::icons::Icon;
use screenbox_ui::scale::ScaleTracker;
use screenbox_ui::theme::{
    Contrast, PortalAppearanceWatcher, ResolvedTheme, SystemAppearance, Theme, ThemeState, ThemeTokens,
};
use screenbox_ui::tokens::{MainPaneMode, MotionPreferences, Rgba};
use screenbox_ui::typography::{self, TextRole};
use screenbox_ui::widgets::animation::{self, SlideIn};
use screenbox_ui::widgets::button::{
    Button, ButtonContent, DropDownButton, HyperlinkButton, IconButton, RepeatButton, SplitButton,
    ToggleButton,
};
use screenbox_ui::widgets::collections::{
    ContentUnavailableView, GridItem, GridLayout, GridView, GroupedListView, ListRow, ListView, SelectionBar,
    SelectionMode,
};
use screenbox_ui::widgets::command_bar::{Command, CommandBar, TitleBar, TitleBarHeight};
use screenbox_ui::widgets::dialog::{ContentDialog, DialogAction, Flyout, FlyoutPlacement};
use screenbox_ui::widgets::feedback::{
    AsyncImage, Image, ImageDecoder, ImageFit, InfoBar, InfoBarSeverity, ProgressBar, ProgressRing,
    TeachingTip,
};
use screenbox_ui::widgets::input::{
    AutoSuggestBox, PasswordBox, SearchBox, Suggestion, TextBox, matching_suggestions,
};
use screenbox_ui::widgets::menu::{self, MenuEntry, MenuItem, Submenu, ToolTip};
use screenbox_ui::widgets::navigation::{BreadcrumbBar, NavItem, NavigationView};
use screenbox_ui::widgets::scroll::ScrollView;
use screenbox_ui::widgets::selection::{CheckBox, CheckState, ComboBox, RadioButton, Slider, ToggleSwitch};
use screenbox_ui::widgets::style::{self as widget_style, ControlSize, Variant};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Screenbox Components - P6-B2")
            .with_app_id("screenbox-widgets-gallery")
            .with_inner_size([1280.0, 720.0]),
        ..Default::default()
    };
    let settings = Settings::from_args(std::env::args().skip(1));
    eframe::run_native(
        "Screenbox Components - P6-B2",
        options,
        Box::new(move |cc| Ok(Box::new(Gallery::new(cc, settings)))),
    )
}

/// Which page of the gallery is visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Buttons,
    Inputs,
    Selection,
    Navigation,
    Overlays,
    Collections,
    Feedback,
    All,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Buttons,
        Self::Inputs,
        Self::Selection,
        Self::Navigation,
        Self::Overlays,
        Self::Collections,
        Self::Feedback,
    ];

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "buttons" => Some(Self::Buttons),
            "inputs" => Some(Self::Inputs),
            "selection" => Some(Self::Selection),
            "navigation" => Some(Self::Navigation),
            "overlays" => Some(Self::Overlays),
            "collections" => Some(Self::Collections),
            "feedback" => Some(Self::Feedback),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Buttons => "Buttons",
            Self::Inputs => "Inputs",
            Self::Selection => "Selection",
            Self::Navigation => "Navigation",
            Self::Overlays => "Overlays",
            Self::Collections => "Collections",
            Self::Feedback => "Feedback",
            Self::All => "All",
        }
    }

    const fn marker(self) -> &'static str {
        match self {
            Self::Buttons => "buttons",
            Self::Inputs => "inputs",
            Self::Selection => "selection",
            Self::Navigation => "navigation",
            Self::Overlays => "overlays",
            Self::Collections => "collections",
            Self::Feedback => "feedback",
            Self::All => "all",
        }
    }

    /// The page after this one in the `i` cycle (individual pages, then `All`).
    const fn next(self) -> Self {
        match self {
            Self::Buttons => Self::Inputs,
            Self::Inputs => Self::Selection,
            Self::Selection => Self::Navigation,
            Self::Navigation => Self::Overlays,
            Self::Overlays => Self::Collections,
            Self::Collections => Self::Feedback,
            Self::Feedback => Self::All,
            Self::All => Self::Buttons,
        }
    }

    fn shows(self, page: Self) -> bool {
        matches!(self, Self::All) || self.marker() == page.marker()
    }
}

/// Command-line switches.
#[derive(Clone, Copy, Debug)]
struct Settings {
    theme: Theme,
    contrast: Contrast,
    motion: MotionPreferences,
    page: Page,
}

fn parse_motion(value: &str) -> MotionPreferences {
    match value {
        "reduce" => MotionPreferences {
            reduce_motion: true,
            animations_enabled: true,
        },
        "disabled" => MotionPreferences {
            reduce_motion: false,
            animations_enabled: false,
        },
        _ => MotionPreferences::DEFAULT,
    }
}

impl Settings {
    fn from_args(args: impl Iterator<Item = String>) -> Self {
        let mut settings = Self {
            theme: Theme::System,
            contrast: Contrast::Normal,
            motion: MotionPreferences::detect(),
            page: Page::All,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let (key, inline) = match arg.split_once('=') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (arg, None),
            };
            let value = inline.or_else(|| args.next());
            match key.as_str() {
                "--theme" => {
                    if let Some(theme) = value.as_deref().and_then(Theme::from_setting_name) {
                        settings.theme = theme;
                    }
                }
                "--contrast" => {
                    settings.contrast = if value
                        .as_deref()
                        .is_some_and(|value| value.eq_ignore_ascii_case("high"))
                    {
                        Contrast::High
                    } else {
                        Contrast::Normal
                    };
                }
                "--motion" => {
                    if let Some(value) = value.as_deref() {
                        settings.motion = parse_motion(value);
                    }
                }
                "--page" => {
                    if let Some(page) = value.as_deref().and_then(Page::from_name) {
                        settings.page = page;
                    }
                }
                _ => {}
            }
        }
        settings
    }
}

/// The gallery application state.
///
/// Every widget keeps its value here rather than in egui memory, so a page renders the same state
/// on every frame and a screenshot is reproducible.
struct Gallery {
    state: ThemeState,
    watcher: PortalAppearanceWatcher,
    scale: ScaleTracker,
    last_logged: Option<String>,
    last_scale: Option<f32>,
    page: Page,

    checked: bool,
    tri_state: CheckState,
    repeat_state: CheckState,
    radio: usize,
    switch_on: bool,
    slider: f64,
    zoom: f64,
    fader: f64,
    combo: usize,
    text: String,
    /// The invalid field's own value: the boxes must not share one `String`.
    text_error: String,
    /// The disabled field's own value.
    text_disabled: String,
    password: String,
    suggest_query: String,
    search_query: String,
    playback_speed: f64,
    /// The checked index of the "Sort by" radio menu group.
    sort_by: usize,
    speed_index: usize,

    playing: bool,
    fullscreen: bool,
    shuffle: bool,
    queue_len: usize,
    volume_step: usize,
    scroll_steps: usize,
    toggle_on: bool,
    repeat_on: bool,
    subtle_toggle_on: bool,
    variant_presses: [usize; 4],
    size_presses: [usize; 3],
    settings_open: bool,
    playlist_open: bool,
    playlist_choice: Option<usize>,
    reveal_rows: bool,
    list_selected: Vec<usize>,
    grid_selected: Vec<usize>,
    grouped_selected: Vec<usize>,
    selection_bar: bool,
    extended_selected: Vec<usize>,
    extended_rows: Vec<String>,
    extended_playing: Option<usize>,

    nav_selected: String,
    nav_open: bool,
    breadcrumb_index: usize,
    command_bar_command: Option<usize>,
    titlebar_maximized: bool,
    dropdown_count: usize,
    genre_index: usize,
    nav_search: String,
    nav_focus_search: bool,

    dialog_open: bool,
    flyout_open: bool,
    dismissed_bars: Vec<usize>,
    last_action: String,
    tip_target: Option<egui::Id>,
}

impl Gallery {
    fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        fonts::install(&cc.egui_ctx);
        typography::apply_text_styles(&cc.egui_ctx);
        let watcher = PortalAppearanceWatcher::start();
        let mut system: SystemAppearance = watcher.initial();
        system.contrast = settings.contrast;
        system.motion = settings.motion;
        let state = ThemeState::new(settings.theme, system);
        let pixels_per_point = cc.egui_ctx.pixels_per_point();
        Self {
            state,
            watcher,
            scale: ScaleTracker::new(pixels_per_point),
            last_logged: None,
            last_scale: None,
            page: settings.page,
            checked: true,
            tri_state: CheckState::Indeterminate,
            repeat_state: CheckState::Unchecked,
            radio: 0,
            switch_on: true,
            slider: 60.0,
            zoom: 50.0,
            fader: 70.0,
            combo: 1,
            text: String::from("Sintel"),
            text_error: String::from("Sintel"),
            text_disabled: String::from("Sintel"),
            password: String::from("correct horse"),
            suggest_query: String::new(),
            search_query: String::new(),
            playback_speed: 1.0,
            sort_by: 0,
            speed_index: 1,
            playing: false,
            fullscreen: false,
            shuffle: false,
            queue_len: 0,
            volume_step: 3,
            scroll_steps: 0,
            toggle_on: true,
            repeat_on: false,
            subtle_toggle_on: false,
            variant_presses: [0; 4],
            size_presses: [0; 3],
            settings_open: false,
            playlist_open: false,
            playlist_choice: None,
            reveal_rows: true,
            list_selected: vec![1],
            grid_selected: vec![0],
            grouped_selected: Vec::new(),
            selection_bar: true,
            extended_selected: Vec::new(),
            extended_rows: (0..12)
                .map(|index| ROW_TITLES[index % ROW_TITLES.len()].to_owned())
                .collect(),
            extended_playing: None,
            nav_selected: String::from("home"),
            breadcrumb_index: 2,
            command_bar_command: None,
            titlebar_maximized: false,
            dropdown_count: 0,
            genre_index: 0,
            nav_open: true,
            nav_search: String::new(),
            nav_focus_search: false,
            dialog_open: false,
            flyout_open: false,
            dismissed_bars: Vec::new(),
            last_action: String::from("nothing yet"),
            tip_target: None,
        }
    }

    fn tokens(&self) -> ThemeTokens {
        self.state.tokens()
    }

    fn cycle_motion(&mut self) {
        let next = if self.state.system.motion.reduce_motion {
            MotionPreferences {
                reduce_motion: false,
                animations_enabled: false,
            }
        } else if !self.state.system.motion.animations_enabled {
            MotionPreferences::DEFAULT
        } else {
            MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            }
        };
        self.state.system.motion = next;
    }

    fn log_state(&mut self, tokens: &ThemeTokens, scale: f32) {
        if self.last_scale != Some(scale) {
            println!("P6B2_GALLERY_SCALE scale={scale:.3}");
            self.last_scale = Some(scale);
        }
        let line = format!(
            "P6B2_GALLERY page={} theme={} contrast={} motion={} scale={scale:.3} resolved={} high_contrast={}",
            self.page.marker(),
            match self.state.theme {
                Theme::Light => "light",
                Theme::Dark => "dark",
                Theme::System => "system",
            },
            match self.state.system.contrast {
                Contrast::Normal => "normal",
                Contrast::High => "high",
            },
            if self.state.system.motion.reduce_motion {
                "reduce"
            } else if !self.state.system.motion.animations_enabled {
                "disabled"
            } else {
                "normal"
            },
            match tokens.theme {
                ResolvedTheme::Light => "light",
                ResolvedTheme::Dark => "dark",
            },
            tokens.is_high_contrast(),
        );
        if self.last_logged.as_deref() != Some(line.as_str()) {
            println!("{line}");
            self.last_logged = Some(line);
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        // The gallery's own accelerators must not steal keys from a focused text field: `I`
        // is a page shortcut and also a letter the user types into the AutoSuggestBox.
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (one, two, three, high, motion, page) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Num1),
                input.key_pressed(egui::Key::Num2),
                input.key_pressed(egui::Key::Num3),
                input.key_pressed(egui::Key::H),
                input.key_pressed(egui::Key::M),
                input.key_pressed(egui::Key::I),
            )
        });
        if one {
            self.state.theme = Theme::Light;
        }
        if two {
            self.state.theme = Theme::Dark;
        }
        if three {
            self.state.theme = Theme::System;
        }
        if high {
            self.state.system.contrast = if self.state.system.contrast == Contrast::High {
                Contrast::Normal
            } else {
                Contrast::High
            };
        }
        if motion {
            self.cycle_motion();
        }
        if page {
            self.page = self.page.next();
        }
        if one || two || three || high || motion || page {
            ctx.request_repaint();
        }
    }

    fn control_strip(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let palette = tokens.palette;
        let mut requested_theme = None;
        let mut toggle_contrast = false;
        let mut toggle_motion = false;
        let mut requested_page = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                TextRole::BodyStrong
                    .style()
                    .rich_text("Theme")
                    .color(palette.text_primary.to_color32()),
            );
            for (label, theme) in [
                ("Light", Theme::Light),
                ("Dark", Theme::Dark),
                ("System", Theme::System),
            ] {
                let selected = self.state.theme == theme;
                let (fill, text) = if selected {
                    (palette.accent.to_color32(), palette.on_accent.to_color32())
                } else {
                    (palette.control.to_color32(), palette.text_primary.to_color32())
                };
                let button = egui::Button::new(RichText::new(label).color(text))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(tokens.radii.control))
                    .min_size(egui::vec2(72.0, tokens.layout.control_height_small));
                if ui.add(button).clicked() {
                    requested_theme = Some(theme);
                }
            }

            ui.add_space(12.0);
            let contrast_label = match self.state.system.contrast {
                Contrast::Normal => "Contrast: normal",
                Contrast::High => "Contrast: high",
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(contrast_label).color(palette.text_primary.to_color32()))
                        .fill(palette.control.to_color32())
                        .corner_radius(CornerRadius::same(tokens.radii.control))
                        .min_size(egui::vec2(150.0, tokens.layout.control_height_small)),
                )
                .clicked()
            {
                toggle_contrast = true;
            }

            ui.add_space(6.0);
            let motion_label = if self.state.system.motion.reduce_motion {
                "Motion: reduced"
            } else if !self.state.system.motion.animations_enabled {
                "Motion: disabled"
            } else {
                "Motion: normal"
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(motion_label).color(palette.text_primary.to_color32()))
                        .fill(palette.control.to_color32())
                        .corner_radius(CornerRadius::same(tokens.radii.control))
                        .min_size(egui::vec2(150.0, tokens.layout.control_height_small)),
                )
                .clicked()
            {
                toggle_motion = true;
            }

            ui.add_space(6.0);
            for page in Page::ALL {
                let selected = self.page == page;
                let (fill, text) = if selected {
                    (palette.accent.to_color32(), palette.on_accent.to_color32())
                } else {
                    (palette.control.to_color32(), palette.text_primary.to_color32())
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(page.label()).color(text))
                            .fill(fill)
                            .corner_radius(CornerRadius::same(tokens.radii.control))
                            .min_size(egui::vec2(96.0, tokens.layout.control_height_small)),
                    )
                    .clicked()
                {
                    requested_page = Some(page);
                }
            }
        });
        if let Some(theme) = requested_theme {
            self.state.theme = theme;
            ui.ctx().request_repaint();
        }
        if toggle_contrast {
            self.state.system.contrast = if self.state.system.contrast == Contrast::High {
                Contrast::Normal
            } else {
                Contrast::High
            };
            ui.ctx().request_repaint();
        }
        if toggle_motion {
            self.cycle_motion();
            ui.ctx().request_repaint();
        }
        if let Some(page) = requested_page {
            self.page = page;
            ui.ctx().request_repaint();
        }
    }

    fn header(&self, ui: &mut egui::Ui, tokens: &ThemeTokens, scale: f32) {
        let palette = tokens.palette;
        let resolved = match tokens.theme {
            ResolvedTheme::Light => "Light",
            ResolvedTheme::Dark => "Dark",
        };
        ui.horizontal(|ui| {
            ui.label(
                TextRole::TitleLarge
                    .style()
                    .rich_text("Screenbox components")
                    .color(palette.text_primary.to_color32()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    TextRole::Caption
                        .style()
                        .rich_text(format!(
                            "resolved {resolved}  |  scale {scale:.2}x  |  page {}  |  last action: {}",
                            self.page.marker(),
                            self.last_action
                        ))
                        .color(palette.text_secondary.to_color32()),
                );
            });
        });
        ui.label(
            TextRole::Body
                .style()
                .rich_text(
                    "The Fluent control set, built from the P6-B1 tokens. Keys: 1 light, 2 dark, 3 \
                     system, H high contrast, M motion, I next page.",
                )
                .color(palette.text_secondary.to_color32()),
        );
    }

    /// A page section: heading plus a hairline rule.
    fn section(&self, ui: &mut egui::Ui, tokens: &ThemeTokens, title: &str) {
        let palette = tokens.palette;
        ui.add_space(8.0);
        ui.label(
            TextRole::Subtitle
                .style()
                .rich_text(title)
                .color(palette.text_primary.to_color32()),
        );
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, palette.stroke.to_color32());
        ui.add_space(6.0);
    }

    // -----------------------------------------------------------------------
    // Pages
    // -----------------------------------------------------------------------

    fn buttons_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "Button variants");
        ui.horizontal_wrapped(|ui| {
            // Every push button shows its own outcome: the label gains a press count, so a click is
            // visible on the control itself and not only in the window caption.
            for (index, label) in ["Standard", "Accent", "Subtle", "Danger"].into_iter().enumerate() {
                let presses = self.variant_presses[index];
                let text = if presses == 0 {
                    label.to_owned()
                } else {
                    format!("{label} ({presses})")
                };
                let button = match index {
                    1 => Button::new(&text).accent(),
                    2 => Button::new(&text).subtle(),
                    3 => Button::new(&text).danger(),
                    _ => Button::new(&text),
                };
                if button.show(ui, tokens).clicked() {
                    self.variant_presses[index] += 1;
                    self.last_action = format!("{label} pressed");
                }
            }
            Button::new("Disabled").enabled(false).show(ui, tokens);
        });

        self.section(ui, tokens, "Sizes");
        ui.horizontal_wrapped(|ui| {
            for (index, (label, size)) in [
                ("Small", ControlSize::Small),
                ("Medium", ControlSize::Medium),
                ("Large", ControlSize::Large),
            ]
            .into_iter()
            .enumerate()
            {
                let presses = self.size_presses[index];
                let text = if presses == 0 {
                    label.to_owned()
                } else {
                    format!("{label} ({presses})")
                };
                if Button::new(&text).size(size).show(ui, tokens).clicked() {
                    self.size_presses[index] += 1;
                    self.last_action = format!("{label} size pressed");
                }
            }
        });

        self.section(ui, tokens, "Icons");
        ui.horizontal_wrapped(|ui| {
            // Upstream `PlayerControls.xaml:359-371` PlayPauseButton is a `Button` with
            // `PlayerButtonStyle` (`BasedOn SubtleButtonStyle`): a subtle transport button, never
            // accent. Clicking changes only the glyph and the accessible name (Play <-> Pause);
            // the fill stays subtle (no accent -> standard flip).
            let (label, icon) = if self.playing {
                ("Pause", Icon::Pause)
            } else {
                ("Play", Icon::Play)
            };
            if IconButton::new(icon, label)
                .variant(Variant::Subtle)
                .size(ControlSize::Medium)
                .show(ui, tokens)
                .clicked()
            {
                self.playing = !self.playing;
                self.last_action = if self.playing {
                    "Playing".to_owned()
                } else {
                    "Paused".to_owned()
                };
            }
            let queue_label = if self.queue_len == 0 {
                "Add to queue".to_owned()
            } else {
                format!("Add to queue ({})", self.queue_len)
            };
            if Button::new(&queue_label)
                .with_icon(Icon::Add)
                .show(ui, tokens)
                .clicked()
            {
                self.queue_len += 1;
                self.last_action = format!("Queue: {} items", self.queue_len);
            }
            // Settings opens a real flyout: an icon command with an observable surface.
            let settings = IconButton::new(Icon::Settings, "Settings").show(ui, tokens);
            if settings.clicked() {
                self.settings_open = !self.settings_open;
                self.last_action = "Settings".to_owned();
            }
            if let Some(result) = Flyout::new("gallery-settings")
                .placement(FlyoutPlacement::BottomStart)
                .width(240.0)
                .show(ui.ctx(), tokens, &settings, self.settings_open, |ui| {
                    ui.label(
                        TextRole::BodyStrong
                            .style()
                            .rich_text("Playback settings")
                            .color(tokens.palette.text_primary.to_color32()),
                    );
                    ui.label(
                        TextRole::Caption
                            .style()
                            .rich_text("A light-dismiss panel opened from the Settings command.")
                            .color(tokens.palette.text_secondary.to_color32()),
                    );
                    Button::new("Apply").accent().show(ui, tokens).clicked()
                })
            {
                if result.inner {
                    self.last_action = "Settings applied".to_owned();
                }
                if result.inner || result.dismissed {
                    self.settings_open = false;
                }
            }
            // Upstream `PlayerControls.xaml:521-534` ShuffleButton is a `ToggleButton` with
            // `PlayerToggleButtonStyle` (`BasedOn SubtleToggleButtonStyle`). Its checked state
            // keeps the subtle background (`Button.xaml:290-350`: Checked uses SubtleButtonBackground,
            // transparent at rest) — the visible change is the glyph (Shuffle <-> ShuffleOff) and
            // the AccessKit checked state, never an accent fill.
            let shuffle_icon = if self.shuffle {
                Icon::Shuffle
            } else {
                Icon::ShuffleOff
            };
            let shuffle_tip = if self.shuffle {
                "Shuffle: On"
            } else {
                "Shuffle: Off"
            };
            if ToggleButton::new("")
                .with_icon(shuffle_icon)
                .label(shuffle_tip)
                .tooltip(shuffle_tip)
                .subtle()
                .size(ControlSize::Medium)
                .show(ui, tokens, self.shuffle)
                .clicked()
            {
                self.shuffle = !self.shuffle;
                self.last_action = format!("Shuffle {}", if self.shuffle { "on" } else { "off" });
            }
            IconButton::new(Icon::Delete, "Delete")
                .enabled(false)
                .show(ui, tokens);
        });

        self.section(ui, tokens, "Icon register");
        // P6-B2 design verification: expose each icon's name and upstream codepoint so a reviewer
        // can diff the rendered glyph against the upstream register.
        ui.label(
            TextRole::Caption
                .style()
                .rich_text(format!("{} icons in screenbox-ui::icons", Icon::COUNT))
                .color(tokens.palette.text_secondary.to_color32()),
        );
        egui::ScrollArea::vertical()
            .id_salt("gallery-icon-register")
            .max_height(180.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for icon in Icon::ALL {
                        let entry = format!("{:?} U+{:04X}", icon, icon.upstream() as u32);
                        ui.allocate_ui(egui::vec2(150.0, 28.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    TextRole::Body
                                        .style()
                                        .rich_text(icon.glyph().to_string())
                                        .color(tokens.palette.text_primary.to_color32()),
                                );
                                ui.label(
                                    TextRole::Caption
                                        .style()
                                        .rich_text(entry)
                                        .color(tokens.palette.text_secondary.to_color32()),
                                );
                            });
                        });
                    }
                });
            });
        self.section(ui, tokens, "Toggle, split and repeat");
        ui.horizontal_wrapped(|ui| {
            if ToggleButton::new("Shuffle")
                .show(ui, tokens, self.toggle_on)
                .clicked()
            {
                self.toggle_on = !self.toggle_on;
                self.last_action = format!("Shuffle {}", if self.toggle_on { "on" } else { "off" });
            }
            if ToggleButton::new("Subtle")
                .subtle()
                .show(ui, tokens, self.subtle_toggle_on)
                .clicked()
            {
                self.subtle_toggle_on = !self.subtle_toggle_on;
                self.last_action = format!("Subtle {}", if self.subtle_toggle_on { "on" } else { "off" });
            }
            // Upstream `PlayerControls.xaml:536-550` RepeatButton is a three-state ToggleButton
            // (`IsThreeState=True`): Off -> Repeat One -> Repeat All. The subtle style keeps the
            // transparent fill in every state; the glyph and tooltip carry the state.
            let (repeat_icon, repeat_tip) = match self.repeat_state {
                CheckState::Unchecked => (Icon::RepeatOff, "Repeat: Off"),
                CheckState::Indeterminate => (Icon::RepeatOne, "Repeat: One"),
                CheckState::Checked => (Icon::RepeatAll, "Repeat: All"),
            };
            let mut repeat_state = self.repeat_state;
            if ToggleButton::new("Repeat")
                .with_icon(repeat_icon)
                .tooltip(repeat_tip)
                .subtle()
                .show_three_state(ui, tokens, &mut repeat_state)
                .clicked()
            {
                self.repeat_state = repeat_state;
                self.last_action = format!("{repeat_tip} -> {:?}", self.repeat_state);
            }
            let split = SplitButton::new("Play next").accent().show(ui, tokens);
            if split.clicked {
                self.last_action = "Play next".to_owned();
            }
            let menu_id = split.response.id.with("menu");
            if split.opened_menu {
                egui::Popup::open_id(ui.ctx(), menu_id);
            }
            if egui::Popup::is_id_open(ui.ctx(), menu_id) {
                let entries = [
                    MenuEntry::Item(MenuItem::new("Play next")),
                    MenuEntry::Item(MenuItem::new("Add to queue").icon(Icon::Add)),
                    MenuEntry::Item(MenuItem::new("Replace queue")),
                ];
                let anchor = split.rect.left_bottom() + egui::vec2(0.0, 2.0);
                let outcome = menu::show_menu(ui.ctx(), menu_id, anchor, tokens, &entries);
                if let Some(index) = outcome.activated {
                    self.last_action = format!("Split menu entry {index}");
                }
                if outcome.closed
                    || !egui::Popup::is_id_open(ui.ctx(), menu_id)
                    || ui.ctx().input(|input| input.key_pressed(egui::Key::Escape))
                {
                    egui::Popup::close_id(ui.ctx(), menu_id);
                    menu::close_menu(ui.ctx(), menu_id);
                }
            }
            let repeat =
                RepeatButton::new(ButtonContent::icon_text(Icon::ChevronUp, "Scroll")).show(ui, tokens);
            if repeat.activated {
                self.scroll_steps += 1;
                self.last_action = format!("Scrolled {} steps", self.scroll_steps);
            }
            // Holding the repeat button moves this list one row per repeat tick; releasing stops it.
            // The fixed box keeps the viewport at full height inside the horizontal row.
            ui.allocate_ui(egui::vec2(200.0, 74.0), |ui| {
                ScrollView::vertical("gallery-repeat-scroll")
                    .max_height(74.0)
                    .margin(Margin::same(4))
                    .show(ui, tokens, |ui| {
                        let target = self.scroll_steps % 20;
                        ui.vertical(|ui| {
                            for index in 0..20 {
                                let row = ui.label(
                                    TextRole::Body
                                        .style()
                                        .rich_text(format!("Queue row {index}"))
                                        .color(tokens.palette.text_primary.to_color32()),
                                );
                                if index == target {
                                    ui.scroll_to_rect(row.rect, Some(Align::Center));
                                }
                            }
                        });
                    });
            });
        });

        self.section(ui, tokens, "Drop-down button");
        ui.horizontal_wrapped(|ui| {
            // Upstream `SongsPage.xaml:96-162`: transparent sort (`E8CB`) and genre filter (`E71C`)
            // drop-downs with `Label: <accent current value>` content and a chevron; clicking
            // anywhere opens the flyout.
            let sort_names = ["Name", "Date added", "Duration"];
            let sort = DropDownButton::new("Sort by")
                .value(sort_names[self.dropdown_count.min(sort_names.len() - 1)])
                .with_icon(Icon::Sort)
                .show(ui, tokens);
            let menu_id = sort.response.id.with("menu");
            if sort.opened {
                egui::Popup::open_id(ui.ctx(), menu_id);
            }
            if egui::Popup::is_id_open(ui.ctx(), menu_id) {
                let entries: Vec<MenuEntry<'_>> = sort_names
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        MenuEntry::Item(MenuItem::new(name).toggle(index == self.dropdown_count))
                    })
                    .collect();
                let anchor = sort.response.rect.left_bottom() + egui::vec2(0.0, 2.0);
                let outcome = menu::show_menu(ui.ctx(), menu_id, anchor, tokens, &entries);
                if let Some(index) = outcome.activated {
                    self.dropdown_count = index;
                    self.last_action = format!("Sort: {}", sort_names[index]);
                }
                if outcome.closed
                    || !egui::Popup::is_id_open(ui.ctx(), menu_id)
                    || ui.ctx().input(|input| input.key_pressed(egui::Key::Escape))
                {
                    egui::Popup::close_id(ui.ctx(), menu_id);
                    menu::close_menu(ui.ctx(), menu_id);
                }
            }
            let genres = ["All genres", "Action", "Comedy", "Drama"];
            let filter = DropDownButton::new("Genre")
                .value(genres[self.genre_index.min(genres.len() - 1)])
                .with_icon(Icon::Filter)
                .show(ui, tokens);
            let filter_menu = filter.response.id.with("menu");
            if filter.opened {
                egui::Popup::open_id(ui.ctx(), filter_menu);
            }
            if egui::Popup::is_id_open(ui.ctx(), filter_menu) {
                let entries: Vec<MenuEntry<'_>> = genres
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        MenuEntry::Item(MenuItem::new(name).toggle(index == self.genre_index))
                    })
                    .collect();
                let anchor = filter.response.rect.left_bottom() + egui::vec2(0.0, 2.0);
                let outcome = menu::show_menu(ui.ctx(), filter_menu, anchor, tokens, &entries);
                if let Some(index) = outcome.activated {
                    self.genre_index = index;
                    self.last_action = format!("Genre: {}", genres[index]);
                }
                if outcome.closed
                    || !egui::Popup::is_id_open(ui.ctx(), filter_menu)
                    || ui.ctx().input(|input| input.key_pressed(egui::Key::Escape))
                {
                    egui::Popup::close_id(ui.ctx(), filter_menu);
                    menu::close_menu(ui.ctx(), filter_menu);
                }
            }
        });

        self.section(ui, tokens, "Command bar");
        let commands = [
            Command::new("Play", Icon::Play).priority(0),
            Command::new("Play next", Icon::PlayAdd).priority(1),
            Command::new("Queue", Icon::PlaylistMusicAdd).priority(2),
            Command::new("Add to playlist", Icon::PlaylistAdd).priority(3),
            Command::new("Remove", Icon::Delete).priority(9),
        ];
        let bar = CommandBar::new("gallery-command-bar", &commands).show(ui, tokens);
        if let Some(index) = bar.command {
            self.command_bar_command = Some(index);
            self.last_action = format!("Command bar: {}", commands[index].label);
        }
        ui.add_space(4.0);
        // A narrow bar overflows its lowest-priority commands into the `…` flyout.
        let narrow = ui.allocate_ui(egui::vec2(260.0, 64.0), |ui| {
            CommandBar::new("gallery-command-bar-narrow", &commands).show(ui, tokens)
        });
        if let Some(index) = narrow.inner.command {
            self.last_action = format!("Overflow command: {}", commands[index].label);
        }
        ui.add_space(4.0);
        let compact = CommandBar::new("gallery-command-bar-compact", &commands)
            .compact()
            .show(ui, tokens);
        if let Some(index) = compact.command {
            self.last_action = format!("Compact command: {}", commands[index].label);
        }

        self.section(ui, tokens, "Title bar");
        let title = TitleBar::new("gallery-titlebar", "Screenbox")
            .app_logo()
            .maximized(self.titlebar_maximized)
            .show(ui, tokens);
        if let Some(caption) = title.caption {
            self.last_action = format!("Caption: {caption:?}");
            if caption == screenbox_ui::widgets::command_bar::CaptionButton::Maximize {
                self.titlebar_maximized = !self.titlebar_maximized;
            }
        }
        if title.toggle_maximize {
            self.titlebar_maximized = !self.titlebar_maximized;
            self.last_action = format!(
                "Title bar {}",
                if self.titlebar_maximized {
                    "maximized"
                } else {
                    "restored"
                }
            );
        }
        ui.add_space(4.0);
        let tall = TitleBar::new("gallery-titlebar-tall", "Screenbox")
            .height(TitleBarHeight::Tall)
            .app_logo()
            .captions(false)
            .show(ui, tokens);
        let _ = tall;
        self.section(ui, tokens, "App bar and hyperlink");
        ui.horizontal_wrapped(|ui| {
            // One transport command that reflects the playing state, plus discrete commands.
            let (transport_icon, transport_label) = if self.playing {
                (Icon::Pause, "Pause")
            } else {
                (Icon::Play, "Play")
            };
            let transport = Button::new("")
                .content(ButtonContent::icon(transport_icon))
                .app_bar()
                .tooltip(transport_label);
            if transport.show(ui, tokens).clicked() {
                self.playing = !self.playing;
                self.last_action = if self.playing {
                    "Playing".to_owned()
                } else {
                    "Paused".to_owned()
                };
            }
            // Five volume steps: mute, then the four speaker glyphs upstream uses.
            let volume_icon = match self.volume_step {
                0 => Icon::Mute,
                1 => Icon::Volume0,
                2 => Icon::Volume1,
                3 => Icon::Volume2,
                _ => Icon::Volume3,
            };
            let volume = Button::new("")
                .content(ButtonContent::icon(volume_icon))
                .app_bar()
                .tooltip("Volume");
            if volume.show(ui, tokens).clicked() {
                self.volume_step = (self.volume_step + 1) % 5;
                self.last_action = format!("Volume {}", self.volume_step * 25);
            }
            let fullscreen = Button::new("")
                .content(ButtonContent::icon(if self.fullscreen {
                    Icon::FullScreenExit
                } else {
                    Icon::FullScreen
                }))
                .app_bar()
                .tooltip("Full screen");
            if fullscreen.show(ui, tokens).clicked() {
                self.fullscreen = !self.fullscreen;
                self.last_action = format!("Full screen {}", if self.fullscreen { "on" } else { "off" });
            }
            // The hyperlink opens the page-layer playlist picker, as upstream does, and the link
            // label keeps the chosen playlist so the outcome stays visible.
            const PLAYLISTS: [&str; 3] = ["Favorites", "Watch later", "Music"];
            let link_label = match self.playlist_choice {
                Some(index) => format!("Open {}", PLAYLISTS[index]),
                None => "Open the playlist".to_owned(),
            };
            let link = HyperlinkButton::new(&link_label).show(ui, tokens);
            if link.clicked() {
                self.playlist_open = !self.playlist_open;
            }
            if let Some(result) = Flyout::new("gallery-playlist-picker")
                .placement(FlyoutPlacement::BottomStart)
                .width(240.0)
                .show(ui.ctx(), tokens, &link, self.playlist_open, |ui| {
                    ui.label(
                        TextRole::BodyStrong
                            .style()
                            .rich_text("Open playlist")
                            .color(tokens.palette.text_primary.to_color32()),
                    );
                    let mut chosen = None;
                    for (index, name) in PLAYLISTS.into_iter().enumerate() {
                        if Button::new(name).show(ui, tokens).clicked() {
                            chosen = Some(index);
                        }
                    }
                    chosen
                })
            {
                if let Some(index) = result.inner {
                    self.playlist_choice = Some(index);
                    self.last_action = format!("Playlist: {}", PLAYLISTS[index]);
                }
                if result.inner.is_some() || result.dismissed {
                    self.playlist_open = false;
                }
            }
        });
    }

    fn inputs_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "Text box");
        let mut text = std::mem::take(&mut self.text);
        let response = TextBox::new("gallery-title", &mut text)
            .header("Title")
            .placeholder("Enter a title")
            .description("Shown in the playlist and the now-playing bar.")
            .show(ui, tokens);
        if response.changed {
            self.last_action = format!("Title: {text}");
        }
        self.text = text;
        ui.add_space(8.0);
        let mut text = std::mem::take(&mut self.text_error);
        TextBox::new("gallery-error", &mut text)
            .header("File name")
            .error("A file with that name already exists.")
            .show(ui, tokens);
        self.text_error = text;
        ui.add_space(8.0);
        let mut text = std::mem::take(&mut self.text_disabled);
        TextBox::new("gallery-disabled", &mut text)
            .header("Disabled")
            .enabled(false)
            .show(ui, tokens);
        self.text_disabled = text;

        self.section(ui, tokens, "Password and search");
        let mut password = std::mem::take(&mut self.password);
        PasswordBox::new("gallery-password", &mut password)
            .header("Password")
            .placeholder("Password")
            .show(ui, tokens);
        self.password = password;
        ui.add_space(8.0);
        let mut query = std::mem::take(&mut self.search_query);
        let search = SearchBox::new("gallery-search").show(ui, tokens, &mut query);
        if search.cleared {
            self.last_action = "Search cleared".to_owned();
        }
        self.search_query = query;

        self.section(ui, tokens, "Auto suggest");
        let all_suggestions = vec![
            Suggestion::new("Interstellar").detail("2014 - 2h 49m"),
            Suggestion::new("Inception").detail("2010 - 2h 28m"),
            Suggestion::new("Insomnia").detail("2002 - 1h 58m"),
            Suggestion::new("The Prestige").detail("2006 - 2h 10m"),
        ];
        let mut query = std::mem::take(&mut self.suggest_query);
        // The caller owns the suggestion source and filters it by the query (upstream
        // `SearchService.GetSuggestions`), so non-matching keywords do not show stale rows.
        let matching = matching_suggestions(&query, &all_suggestions);
        let suggestions: Vec<Suggestion> = matching
            .iter()
            .map(|index| all_suggestions[*index].clone())
            .collect();
        let outcome = AutoSuggestBox::new("gallery-suggest")
            .placeholder("Search the library")
            .empty_template(r#"No results for "{0}""#)
            .show(ui, tokens, &mut query, &suggestions);
        if let Some(index) = outcome.chosen {
            let original = matching.get(index).copied().unwrap_or(index);
            self.last_action = format!("Chose {}", all_suggestions[original].text);
        }
        self.suggest_query = query;
    }

    fn selection_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "Check boxes");
        CheckBox::new("Remember the last folder")
            .description("Reopens the folder you played from last time.")
            .show(ui, tokens, &mut self.checked);
        CheckBox::new("Disabled option")
            .enabled(false)
            .show(ui, tokens, &mut true);
        // Tri-state (WinUI `IsThreeState=True`): Unchecked -> Indeterminate -> Checked.
        let mut tri = self.tri_state;
        if CheckBox::new("Select all")
            .description("Indeterminate while only some items are selected.")
            .show_three_state(ui, tokens, &mut tri)
            .changed()
        {
            self.last_action = format!("Select all: {tri:?}");
        }
        self.tri_state = tri;

        self.section(ui, tokens, "Radio buttons");
        for (index, label) in ["Single click to play", "Double click to play", "Ask each time"]
            .into_iter()
            .enumerate()
        {
            if RadioButton::new(label)
                .show(ui, tokens, self.radio == index)
                .clicked()
            {
                self.radio = index;
            }
        }

        self.section(ui, tokens, "Toggle switches");
        ToggleSwitch::new("Hardware acceleration")
            .description("Uses the GPU for video output.")
            .show(ui, tokens, &mut self.switch_on);
        let mut disabled = false;
        ToggleSwitch::new("Disabled switch")
            .enabled(false)
            .show(ui, tokens, &mut disabled);

        self.section(ui, tokens, "Slider");
        ui.set_max_width(420.0);
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show_value(true)
            .show(ui, tokens, &mut self.slider);
        ui.add_space(6.0);
        Slider::new("Playback speed", 0.25, 4.0)
            .step(0.25)
            .show_value(true)
            .show(ui, tokens, &mut self.playback_speed);
        ui.add_space(6.0);
        // A tick-frequency slider snaps while dragging (`TickFrequency`).
        Slider::new("Zoom", 0.0, 100.0)
            .step(5.0)
            .tick_frequency(25.0)
            .show_value(true)
            .show(ui, tokens, &mut self.zoom);
        ui.add_space(6.0);
        // A vertical fader (`Orientation=Vertical`): bottom is the minimum, top the maximum.
        ui.horizontal(|ui| {
            Slider::new("", 0.0, 100.0)
                .vertical()
                .width(160.0)
                .show(ui, tokens, &mut self.fader);
            ui.label(
                TextRole::Caption
                    .style()
                    .rich_text(format!("fader {:.0}", self.fader))
                    .color(tokens.palette.text_secondary.to_color32()),
            );
        });

        self.section(ui, tokens, "Combo box");
        let options = ["Name", "Date added", "Duration", "File size"];
        let outcome = ComboBox::new("Sort by").header("Sort by").width(240.0).show(
            ui,
            tokens,
            &mut self.combo,
            &options,
        );
        if outcome.changed {
            self.last_action = format!("Sorted by {}", options[self.combo]);
        }
    }

    fn navigation_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "Navigation pane");
        let items = [
            // Upstream `MainPage.xaml:105-197`: Home `E80F`, Music `Audio` E8D6, Videos
            // `MoviesGlyph` E8B2, Network `MapDrive` E8CE, Queue `PlaylistMusicGlyph` E93F,
            // Playlists `PlaylistGlyph` F00A8.
            NavItem::new("home", "Home", Icon::Home),
            NavItem::new("music", "Music", Icon::Audio),
            NavItem::new("videos", "Videos", Icon::Movies),
            NavItem::new("queue", "Queue", Icon::PlaylistMusic).badge(3),
            NavItem::new("playlists", "Playlists", Icon::Playlist),
        ];
        let footer = [NavItem::new("network", "Network", Icon::MapDrive)];
        let all_suggestions = vec![
            Suggestion::new("Big Buck Bunny").detail("Blender Foundation"),
            Suggestion::new("Sintel").detail("Blender Foundation"),
            Suggestion::new("Tears of Steel").detail("Blender Institute"),
        ];
        let mut query = std::mem::take(&mut self.nav_search);
        // Filter the pane's suggestions by the typed query like the standalone suggestion box
        // (upstream `SearchService.GetSuggestions`), so non-matching text shows the empty template.
        let matching = matching_suggestions(&query, &all_suggestions);
        let suggestions: Vec<Suggestion> = matching
            .iter()
            .map(|index| all_suggestions[*index].clone())
            .collect();
        let focus_search = std::mem::take(&mut self.nav_focus_search);
        let outcome = NavigationView::new(
            "gallery-nav",
            &items,
            MainPaneMode::Expanded,
            self.nav_selected.as_str(),
        )
        .footer(&footer)
        .title("Screenbox")
        .pane_open(self.nav_open)
        .focus_search(focus_search)
        .search_box(&mut query, &suggestions)
        .show(ui, tokens, 360.0);
        if let Some(id) = outcome.activated {
            self.nav_selected = id.clone();
            self.last_action = format!("Navigated to {id}");
        }
        if outcome.toggle_requested {
            self.nav_open = !self.nav_open;
            self.last_action = format!("Pane {}", if self.nav_open { "open" } else { "closed" });
        }
        if outcome.settings_activated {
            self.last_action = "Settings".to_owned();
        }
        if let Some(search) = &outcome.search {
            if let Some(chosen) = search.chosen {
                let original = matching.get(chosen).copied().unwrap_or(chosen);
                self.last_action = format!("Search chose {}", all_suggestions[original].text);
            } else if search.submitted {
                self.last_action = format!("Search submitted: {query}");
            }
        }
        if outcome.search_requested {
            // Clicking the compact pane search button opens the pane and focuses the search box
            // (WinUI `PaneSearchButton`); the focus request is honoured on the next frame.
            self.nav_open = true;
            self.nav_focus_search = true;
            self.last_action = "Pane search".to_owned();
        }
        self.nav_search = query;

        self.section(ui, tokens, "Breadcrumb trail");
        // Upstream `FolderViewPage.xaml:56-62` / `NetworkPage.xaml:31-36` / `VideosPage.xaml:95-97`:
        // a clickable folder path whose crumbs raise an index so the page can navigate up.
        // Linux parity: the root of a path on Linux is the user's home, not Windows' "This PC".
        let home = std::env::var("USER")
            .ok()
            .filter(|user| !user.is_empty())
            .unwrap_or_else(|| "Home".to_owned());
        let home = home.as_str();
        // A slice per trail keeps the sets ragged (a two-crumb path is legal).
        let crumb_sets: [&[&str]; 3] = [
            &[home, "Videos", "Movies", "Action"],
            &[home, "Music", "Albums", "Discovery"],
            &[home, "Downloads"],
        ];
        let crumbs = crumb_sets[self.breadcrumb_index.min(crumb_sets.len() - 1)];
        let trail = BreadcrumbBar::new("gallery-crumbs", crumbs).show(ui, tokens);
        if let Some(index) = trail.clicked {
            self.breadcrumb_index = (self.breadcrumb_index + 1) % crumb_sets.len();
            self.last_action = format!("Breadcrumb {index}: {}", crumbs[index]);
        }
        ui.add_space(4.0);
        // A narrow trail collapses its leading crumbs into a `…` overflow flyout.
        ui.allocate_ui(egui::vec2(190.0, 32.0), |ui| {
            let narrow = BreadcrumbBar::new("gallery-crumbs-narrow", crumbs).show(ui, tokens);
            if let Some(index) = narrow.clicked {
                self.last_action = format!("Overflow crumb {index}: {}", crumbs[index]);
            }
        });
        ui.add_space(4.0);
        let empty: [&str; 0] = [];
        let _ = BreadcrumbBar::new("gallery-crumbs-empty", &empty).show(ui, tokens);
        self.section(ui, tokens, "Scroll view");
        ScrollView::vertical("gallery-scroll")
            .max_height(160.0)
            .edge_fade(true)
            .show(ui, tokens, |ui| {
                for index in 0..24 {
                    ui.label(
                        TextRole::Body
                            .style()
                            .rich_text(format!("Scrollable row {index}"))
                            .color(tokens.palette.text_primary.to_color32()),
                    );
                }
            });
    }

    fn overlays_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "Menus");
        ui.horizontal_wrapped(|ui| {
            // A `RadioMenuFlyoutItem` group: exactly one row is checked, and picking one
            // updates this demo's own state (DEF-033).
            const SORT_LABELS: [&str; 3] = ["Name", "Date", "Size"];
            let mut entries = vec![
                MenuEntry::Item(MenuItem::new("Play").icon(Icon::Play).shortcut("Ctrl+P")),
                MenuEntry::Item(MenuItem::new("Add to queue").icon(Icon::Add)),
                MenuEntry::Separator,
                MenuEntry::Item(MenuItem::new("Shuffle").toggle(self.toggle_on)),
                MenuEntry::Item(MenuItem::new("Repeat").toggle(self.repeat_on)),
                MenuEntry::Separator,
                MenuEntry::Submenu({
                    // Upstream `PlayerControls.xaml:113-182`: the playback speed list is a
                    // `RadioMenuFlyoutItem` group (one checked speed).
                    const SPEEDS: [&str; 5] = ["0.5x", "1.0x", "1.5x", "1.75x", "2.0x"];
                    let mut speed = Submenu::new("Playback speed").icon(Icon::SpeedMedium);
                    for row in menu::radio_rows(&SPEEDS, self.speed_index) {
                        speed = speed.entry(row);
                    }
                    speed.item(MenuItem::new("Custom").toggle(false).radio())
                }),
                MenuEntry::Item(MenuItem::new("Unavailable").enabled(false)),
                MenuEntry::Item(MenuItem::new("Remove").danger().icon(Icon::Delete)),
            ];
            let speed_index = 6usize;
            let sort_index = entries.len();
            let mut sort = Submenu::new("Sort by");
            for row in menu::radio_rows(&SORT_LABELS, self.sort_by) {
                sort = sort.entry(row);
            }
            entries.push(MenuEntry::Submenu(sort));
            let anchor = Button::new("Menu").with_icon(Icon::ChevronDown).show(ui, tokens);
            if let Some(outcome) = menu::menu_button(&anchor, tokens, &entries) {
                if let Some(index) = outcome.opened_from {
                    if let Some(child) = outcome.child {
                        if index == sort_index {
                            self.sort_by = child;
                            self.last_action = format!("Sort by {}", SORT_LABELS[child]);
                        } else if index == speed_index {
                            const SPEEDS: [&str; 5] = ["0.5x", "1.0x", "1.5x", "1.75x", "2.0x"];
                            if child < SPEEDS.len() {
                                self.speed_index = child;
                                self.last_action = format!("Playback speed {}", SPEEDS[self.speed_index]);
                            } else {
                                self.last_action = "Playback speed Custom".to_owned();
                            }
                        } else {
                            self.last_action = format!("Submenu {index} entry {child}");
                        }
                    }
                } else if let Some(index) = outcome.activated {
                    // Shuffle and Repeat are showcase toggle rows; WinUI closes the menu on
                    // activation, so each click toggles and closes.
                    match index {
                        3 => {
                            self.toggle_on = !self.toggle_on;
                            self.last_action =
                                format!("Shuffle {}", if self.toggle_on { "on" } else { "off" });
                        }
                        4 => {
                            self.repeat_on = !self.repeat_on;
                            self.last_action =
                                format!("Repeat {}", if self.repeat_on { "on" } else { "off" });
                        }
                        _ => self.last_action = format!("Menu entry {index}"),
                    }
                }
            }
            // A context menu on secondary click, at the pointer.
            let context_target = Button::new("Right-click me").show(ui, tokens);
            let context_entries = vec![
                MenuEntry::Item(MenuItem::new("Play").icon(Icon::Play)),
                MenuEntry::Item(MenuItem::new("Add to queue").icon(Icon::Add)),
                MenuEntry::Separator,
                MenuEntry::Item(MenuItem::new("Remove").danger().icon(Icon::Delete)),
            ];
            if let Some(outcome) = menu::context_menu(&context_target, tokens, &context_entries)
                && let Some(index) = outcome.activated
            {
                self.last_action = format!("Context menu entry {index}");
            }
            let tooltip_target = Button::new("Hover for a tooltip").show(ui, tokens);
            ToolTip::new("Tooltips use the flyout surface and the caption type role.")
                .attach(&tooltip_target, tokens);
            if Button::new("Open dialog").show(ui, tokens).clicked() {
                self.dialog_open = true;
            }
        });

        self.section(ui, tokens, "Flyout");
        let flyout_target = Button::new("Show flyout").show(ui, tokens);
        if flyout_target.clicked() {
            self.flyout_open = !self.flyout_open;
        }
        let applied = Flyout::new("gallery-flyout")
            .placement(FlyoutPlacement::BottomStart)
            .width(260.0)
            .show(ui.ctx(), tokens, &flyout_target, self.flyout_open, |ui| {
                ui.label(
                    TextRole::BodyStrong
                        .style()
                        .rich_text("Playback options")
                        .color(tokens.palette.text_primary.to_color32()),
                );
                ui.label(
                    TextRole::Caption
                        .style()
                        .rich_text("A light-dismiss panel anchored to its target.")
                        .color(tokens.palette.text_secondary.to_color32()),
                );
                Button::new("Apply").accent().show(ui, tokens).clicked()
            });
        // Choosing a command inside the flyout closes it, like a WinUI `Flyout`; so do Esc and a
        // click outside. The target's own click toggles instead, and `dismissed` ignores it.
        if let Some(outcome) = applied {
            if outcome.inner {
                self.last_action = "Flyout applied".to_owned();
            }
            if outcome.inner || outcome.dismissed {
                self.flyout_open = false;
            }
        }

        self.section(ui, tokens, "Teaching tip");
        let tip_target = Button::new("What is this?").show(ui, tokens);
        if tip_target.clicked() {
            self.tip_target = Some(tip_target.id);
        }
        if self.tip_target == Some(tip_target.id) {
            let tip = TeachingTip::new(
                "Queue",
                "Add a video here and it plays after the current one finishes.",
            )
            .primary("Show queue")
            .close("Got it")
            .show(ui.ctx(), tokens, &tip_target);
            if tip.closed || tip.primary {
                self.tip_target = None;
                self.last_action = "Tip dismissed".to_owned();
            }
        }

        self.section(ui, tokens, "Dialog");
        if Button::new("Delete playlist").danger().show(ui, tokens).clicked() {
            self.dialog_open = true;
        }
        if self.dialog_open {
            let outcome = ContentDialog::new(
                "Delete this playlist?",
                "The playlist is removed from the library. The media files stay on disk.",
            )
            .primary("Delete")
            .secondary("Keep")
            .destructive(true)
            .default_action(DialogAction::Secondary)
            .show(ui.ctx(), tokens);
            if let Some(action) = outcome.action {
                self.dialog_open = false;
                self.last_action = match action {
                    DialogAction::Primary => "Dialog: Delete".to_owned(),
                    DialogAction::Secondary => "Dialog: Keep".to_owned(),
                    DialogAction::Close => "Dialog: closed".to_owned(),
                };
            }
        }
    }

    fn collections_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        self.section(ui, tokens, "List view");
        let selected = self.list_selected.clone();
        let outcome = ListView::new("gallery-list", 8)
            .selection(SelectionMode::Single)
            .show(ui, tokens, &selected, |index| {
                ListRow::new(ROW_TITLES[index % ROW_TITLES.len()])
                    .subtitle(ROW_SUBTITLES[index % ROW_SUBTITLES.len()])
                    .trailing(ROW_DURATIONS[index % ROW_DURATIONS.len()])
                    .icon(Icon::Movies)
                    .playing(index == 2)
            });
        if let Some(index) = outcome.activated.or(outcome.toggled) {
            self.list_selected = vec![index];
            self.last_action = format!("List row {index}");
        }

        self.section(ui, tokens, "Grid view");
        let selected = self.grid_selected.clone();
        let outcome = GridView::new("gallery-grid", 10)
            .layout(GridLayout::Standard)
            .max_height(340.0)
            .show(ui, tokens, &selected, |index| {
                GridItem::new(GRID_TITLES[index % GRID_TITLES.len()])
                    .subtitle(GRID_SUBTITLES[index % GRID_SUBTITLES.len()])
                    .icon(Icon::Movies)
                    .badge(if index == 0 { "Playing" } else { "" })
            });
        if let Some(index) = outcome.activated.or(outcome.toggled) {
            self.grid_selected = vec![index];
            self.last_action = format!("Grid card {index}");
        }

        self.section(ui, tokens, "Grouped list");
        let groups = vec![("A", 3usize), ("B", 2), ("C", 4)];
        let selected = self.grouped_selected.clone();
        let outcome = GroupedListView::new("gallery-grouped", groups)
            .max_height(240.0)
            .show(ui, tokens, &selected, |group, item| {
                ListRow::new(TRACK_TITLES[(group * 3 + item) % TRACK_TITLES.len()])
                    .trailing(ROW_DURATIONS[(group + item) % ROW_DURATIONS.len()])
                    .icon(Icon::MusicAlbum)
            });
        if let Some(index) = outcome.activated.or(outcome.toggled) {
            self.grouped_selected = vec![index];
            self.last_action = format!("Grouped row {index}");
        }

        self.section(ui, tokens, "Content unavailable");
        // Upstream `Screenbox.UI/Controls/ContentUnavailableView`: icon column + title + message +
        // action, at most 680 pt wide; each child collapses when it is absent.
        let unavailable = ContentUnavailableView::new("gallery-unavailable", Icon::Movies)
            .title("No videos here")
            .message("This folder has no videos yet. Add media to your library to see it here.")
            .action("Add folder")
            .show(ui, tokens);
        if unavailable.action {
            self.last_action = "Add folder".to_owned();
        }
        ui.add_space(8.0);
        let minimal = ContentUnavailableView::new("gallery-unavailable-minimal", Icon::RecentEmpty)
            .title("Nothing to play")
            .minimal(true)
            .show(ui, tokens);
        let _ = minimal;

        self.section(ui, tokens, "Extended selection list");
        // Extended mode: click selects, Ctrl+click toggles, Shift+click ranges, Ctrl+A selects all.
        let rows = self.extended_rows.clone();
        let selected = self.extended_selected.clone();
        let playing = self.extended_playing;
        let outcome = ListView::new("gallery-extended", rows.len())
            .selection(SelectionMode::Extended)
            .max_height(280.0)
            .show(ui, tokens, &selected, |index| {
                ListRow::new(rows[index].as_str())
                    .subtitle(ROW_SUBTITLES[index % ROW_SUBTITLES.len()])
                    .icon(Icon::Movies)
                    .playing(playing == Some(index))
                    .enabled(index != 4)
            });
        if let Some(selection) = outcome.selection {
            self.extended_selected = selection;
            self.last_action = format!("{} rows selected", self.extended_selected.len());
        }
        if outcome.select_all {
            self.last_action = "Select all".to_owned();
        }
        if let Some(index) = outcome.activated {
            self.last_action = format!("Activated row {index}");
        }
        if !self.extended_selected.is_empty() {
            let commands = [
                ("Play", Icon::Play),
                ("Add to queue", Icon::Add),
                ("Remove", Icon::Delete),
            ];
            let total = self.extended_rows.len();
            // A distinct salt: the static "Selection bar" preview below is a second bar on this
            // page, and two bars must not share widget ids.
            let bar = SelectionBar::new(self.extended_selected.len(), total, &commands)
                .id_salt("gallery-extended-selection-bar")
                .show(ui, tokens);
            if bar.cleared {
                self.extended_selected.clear();
                self.last_action = "Selection cleared".to_owned();
            }
            if bar.select_all {
                self.extended_selected = (0..self.extended_rows.len()).collect();
                self.last_action = "Select all".to_owned();
            }
            if let Some(command) = bar.command {
                let chosen: Vec<usize> = self.extended_selected.clone();
                match command {
                    0 => {
                        // Play the first selected row; the selection clears like the shell does.
                        if let Some(&first) = chosen.first() {
                            self.extended_playing = Some(first);
                            self.last_action = format!("Playing {}", self.extended_rows[first]);
                        }
                        self.extended_selected.clear();
                    }
                    1 => {
                        self.queue_len += chosen.len();
                        self.last_action = format!(
                            "Added {} item(s) to the queue ({} queued)",
                            chosen.len(),
                            self.queue_len
                        );
                        self.extended_selected.clear();
                    }
                    2 => {
                        let mut removed = 0usize;
                        for index in chosen.iter().rev() {
                            if *index < self.extended_rows.len() {
                                self.extended_rows.remove(*index);
                                removed += 1;
                            }
                        }
                        self.extended_playing = None;
                        self.extended_selected.clear();
                        self.last_action = format!("Removed {removed} item(s)");
                    }
                    _ => {}
                }
            }
        }
        self.section(ui, tokens, "Selection bar");
        let commands = [
            ("Play", Icon::Play),
            ("Add to queue", Icon::Add),
            ("Share", Icon::ExportPlaylist),
        ];
        let outcome = SelectionBar::new(3, 24, &commands)
            .visible(self.selection_bar)
            .show(ui, tokens);
        if outcome.cleared {
            self.selection_bar = false;
            self.last_action = "Selection cleared".to_owned();
        }
        if let Some(index) = outcome.command {
            self.last_action = format!("Selection command {index}");
        }
    }

    fn feedback_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let palette = tokens.palette;
        self.section(ui, tokens, "Progress");
        ProgressBar::new(0.62).width(320.0).show(ui, tokens);
        ui.add_space(6.0);
        ProgressBar::indeterminate().width(320.0).show(ui, tokens);
        ui.add_space(6.0);
        ProgressBar::new(0.35).error(true).width(320.0).show(ui, tokens);
        ui.horizontal(|ui| {
            ProgressRing::new(32.0).value(0.7).show(ui, tokens);
            ProgressRing::new(32.0).show(ui, tokens);
        });

        self.section(ui, tokens, "Animation");
        ui.horizontal(|ui| {
            if ToggleButton::new("Reveal rows")
                .show(ui, tokens, self.reveal_rows)
                .clicked()
            {
                self.reveal_rows = !self.reveal_rows;
                self.last_action = format!("Reveal {}", if self.reveal_rows { "on" } else { "off" });
            }
            ui.label(
                TextRole::Caption
                    .style()
                    .rich_text(format!(
                        "staggered SlideIn, item_ms {} ms, brush_ms {} ms",
                        tokens.motion.item_ms, tokens.motion.brush_ms
                    ))
                    .color(palette.text_secondary.to_color32()),
            );
        });
        for (index, title) in ["Arrival", "Aurora", "Basalt", "Cirrus"].into_iter().enumerate() {
            let id = ui.make_persistent_id(("gallery-reveal", index));
            let t = animation::stagger_progress(ui, id, index, self.reveal_rows, tokens);
            let slide = SlideIn::down(8.0).translate(t).y;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().min(420.0), 34.0),
                egui::Sense::hover(),
            );
            let row = rect
                .shrink2(egui::vec2(0.0, 2.0))
                .translate(egui::vec2(0.0, slide));
            let fade = |color: Rgba| {
                Rgba::new(
                    color.r,
                    color.g,
                    color.b,
                    (f32::from(color.a) * t).round().clamp(0.0, 255.0) as u8,
                )
            };
            ui.painter().rect_filled(
                row,
                CornerRadius::same(tokens.radii.control),
                fade(palette.control).to_color32(),
            );
            let _ = widget_style::text_at(
                ui,
                id.with("label"),
                egui::pos2(row.left() + 12.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                &TextRole::Body.style(),
                fade(palette.text_primary),
            );
        }

        self.section(ui, tokens, "Info bars");
        // Dismissible info bars: close or act on one and it disappears from the gallery.
        if !self.dismissed_bars.contains(&0) {
            let outcome = InfoBar::new(
                "Playback failed",
                "The file could not be opened. It may have moved.",
            )
            .severity(InfoBarSeverity::Error)
            .action("Locate")
            .show(ui, tokens);
            if outcome.action {
                self.last_action = "Locate".to_owned();
            }
            if outcome.closed {
                self.dismissed_bars.push(0);
                self.last_action = "Info bar closed".to_owned();
            }
            ui.add_space(6.0);
        }
        if !self.dismissed_bars.contains(&1) {
            let outcome = InfoBar::new("Copied to the clipboard", "3 items were copied.")
                .severity(InfoBarSeverity::Success)
                .show(ui, tokens);
            if outcome.closed {
                self.dismissed_bars.push(1);
                self.last_action = "Info bar closed".to_owned();
            }
            ui.add_space(6.0);
        }
        if !self.dismissed_bars.contains(&2) {
            let outcome = InfoBar::new("Update available", "Version 2.4 is ready to install.")
                .severity(InfoBarSeverity::Informational)
                .action("Install")
                .show(ui, tokens);
            if outcome.action {
                self.last_action = "Install".to_owned();
            }
            if outcome.closed {
                self.dismissed_bars.push(2);
                self.last_action = "Info bar closed".to_owned();
            }
            ui.add_space(6.0);
        }
        if !self.dismissed_bars.contains(&3) {
            let outcome = InfoBar::new("Low disk space", "Less than 1 GB remains on the library drive.")
                .severity(InfoBarSeverity::Warning)
                .show(ui, tokens);
            if outcome.closed {
                self.dismissed_bars.push(3);
                self.last_action = "Info bar closed".to_owned();
            }
            ui.add_space(6.0);
        }

        self.section(ui, tokens, "Avatars and images");
        ui.horizontal(|ui| {
            // Upstream has no standalone `PersonPicture`: artist art is a circular-clipped `Image`,
            // so the avatar is the `Image::avatar` helper (initials until a texture is decoded).
            Image::new(egui::vec2(40.0, 40.0))
                .avatar("Ada Lovelace")
                .show(ui, tokens);
            Image::new(egui::vec2(48.0, 48.0))
                .avatar("Grace Hopper")
                .show(ui, tokens);
            Image::new(egui::vec2(160.0, 90.0))
                .fit(ImageFit::Cover)
                .placeholder(Icon::Movies)
                .show(ui, tokens);
            Image::new(egui::vec2(120.0, 120.0))
                .radius(tokens.radii.circular)
                .placeholder(Icon::MusicAlbum)
                .show(ui, tokens);
        });
        ui.add_space(6.0);
        // Async image pipeline: the decoder runs on a worker thread, the placeholder/dominant
        // colour card shows while it runs, the decoded texture fades in, and a failed decode shows
        // the broken-image fallback. The gallery's decoder is a deterministic procedural thumbnail
        // (no image codec dependency in screenbox-ui); P7 plugs a real decoder into this seam.
        let decoder: ImageDecoder = std::sync::Arc::new(|source: &str| -> Result<egui::ColorImage, String> {
            if source.starts_with("broken://") {
                return Err("cannot decode".to_owned());
            }
            let (width, height) = (96usize, 64usize);
            let mut pixels = Vec::with_capacity(width * height);
            for y in 0..height {
                for x in 0..width {
                    let r = (x * 255 / (width - 1)) as u8;
                    let g = (y * 255 / (height - 1)) as u8;
                    pixels.push(egui::Color32::from_rgb(r, g, 200));
                }
            }
            Ok(egui::ColorImage::new([width, height], pixels))
        });
        ui.horizontal(|ui| {
            let _ = AsyncImage::new(
                "gallery-async-cover",
                "library://cover-1",
                egui::vec2(160.0, 90.0),
            )
            .decoder(decoder.clone())
            .name("Library cover")
            .dominant(tokens.palette.accent)
            .placeholder(Icon::Movies)
            .show(ui, tokens);
            let _ = AsyncImage::new("gallery-async-broken", "broken://cover", egui::vec2(160.0, 90.0))
                .decoder(decoder.clone())
                .name("Broken cover")
                .show(ui, tokens);
        });
    }

    fn render_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        // egui 0.38 gives a ScrollArea's content ui the viewport height as its max height, so a
        // nested scroll area (GridView / GroupedListView) would be squeezed into whatever space is
        // left at the current scroll offset. Lift the cap; the outer scroll area still measures the
        // real content height from what the widgets use.
        ui.set_max_height(100_000.0);
        let page = self.page;
        if page.shows(Page::Buttons) {
            self.buttons_page(ui, tokens);
        }
        if page.shows(Page::Inputs) {
            self.inputs_page(ui, tokens);
        }
        if page.shows(Page::Selection) {
            self.selection_page(ui, tokens);
        }
        if page.shows(Page::Navigation) {
            self.navigation_page(ui, tokens);
        }
        if page.shows(Page::Overlays) {
            self.overlays_page(ui, tokens);
        }
        if page.shows(Page::Collections) {
            self.collections_page(ui, tokens);
        }
        if page.shows(Page::Feedback) {
            self.feedback_page(ui, tokens);
        }
        ui.add_space(24.0);
    }
}

const ROW_TITLES: [&str; 8] = [
    "Sintel",
    "Big Buck Bunny",
    "Elephants Dream",
    "Tears of Steel",
    "Cosmos Laundromat",
    "Spring",
    "Agent 327",
    "Caminandes",
];
const ROW_SUBTITLES: [&str; 8] = [
    "Blender Foundation",
    "Blender Foundation",
    "Orange Open Movie",
    "Blender Institute",
    "Blender Animation Studio",
    "Blender Animation Studio",
    "Blender Animation Studio",
    "Blender Animation Studio",
];
const ROW_DURATIONS: [&str; 8] = ["14:48", "9:56", "10:53", "12:14", "12:10", "7:44", "3:51", "2:30"];
const GRID_TITLES: [&str; 5] = [
    "Blender open movies",
    "Music videos",
    "Recordings",
    "Downloads",
    "Watch later",
];
const GRID_SUBTITLES: [&str; 5] = ["24 videos", "18 tracks", "6 videos", "9 videos", "4 videos"];
const TRACK_TITLES: [&str; 9] = [
    "Arrival", "Aurora", "Basalt", "Cirrus", "Delta", "Ember", "Fathom", "Glacier", "Harbour",
];

impl eframe::App for Gallery {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.tokens()
            .palette
            .background
            .to_color32()
            .to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let pixels_per_point = ctx.pixels_per_point();
        if let Some(change) = self.scale.observe(pixels_per_point) {
            println!(
                "P6B2_GALLERY_SCALE previous={:.3} current={:.3} dpi={:.1}",
                change.previous.factor(),
                change.current.factor(),
                change.dpi
            );
        }
        if let Some(appearance) = self.watcher.try_latest() {
            let contrast = self.state.system.contrast;
            let motion = self.state.system.motion;
            self.state.system = SystemAppearance {
                contrast,
                motion,
                ..appearance
            };
        }
        self.handle_keys(&ctx);
        let tokens = self.tokens();
        self.log_state(&tokens, pixels_per_point);

        ctx.set_theme(tokens.egui_theme());
        let palette = tokens.palette;
        let frame = egui::Frame::NONE
            .fill(palette.background.to_color32())
            .inner_margin(Margin::symmetric(24, 16));
        frame.show(ui, |ui| {
            self.header(ui, &tokens, pixels_per_point);
            ui.add_space(8.0);
            self.control_strip(ui, &tokens);
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .id_salt("gallery-scroll-page")
                .show(ui, |ui| {
                    self.render_page(ui, &tokens);
                });
        });
    }
}
