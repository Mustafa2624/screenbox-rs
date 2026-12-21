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
    Button, ButtonContent, HyperlinkButton, IconButton, RepeatButton, SplitButton, ToggleButton,
};
use screenbox_ui::widgets::collections::{
    GridItem, GridLayout, GridView, GroupedListView, ListRow, ListView, SelectionBar, SelectionMode,
};
use screenbox_ui::widgets::dialog::{ContentDialog, DialogAction, Flyout, FlyoutPlacement};
use screenbox_ui::widgets::feedback::{
    Image, ImageFit, InfoBar, InfoBarSeverity, PersonPicture, ProgressBar, ProgressRing, TeachingTip,
};
use screenbox_ui::widgets::input::{AutoSuggestBox, PasswordBox, SearchBox, Suggestion, TextBox};
use screenbox_ui::widgets::menu::{self, MenuEntry, MenuItem, Submenu, ToolTip};
use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
use screenbox_ui::widgets::scroll::ScrollView;
use screenbox_ui::widgets::selection::{CheckBox, ComboBox, RadioButton, Slider, ToggleSwitch};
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
    radio: usize,
    switch_on: bool,
    slider: f64,
    combo: usize,
    text: String,
    password: String,
    suggest_query: String,
    search_query: String,
    playback_speed: f64,

    toggle_on: bool,
    reveal_rows: bool,
    list_selected: Vec<usize>,
    grid_selected: Vec<usize>,
    grouped_selected: Vec<usize>,
    selection_bar: bool,

    nav_selected: String,
    nav_open: bool,

    dialog_open: bool,
    flyout_open: bool,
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
            radio: 0,
            switch_on: true,
            slider: 60.0,
            combo: 1,
            text: String::from("Sintel"),
            password: String::from("correct horse"),
            suggest_query: String::new(),
            search_query: String::new(),
            playback_speed: 1.0,
            toggle_on: true,
            reveal_rows: true,
            list_selected: vec![1],
            grid_selected: vec![0],
            grouped_selected: Vec::new(),
            selection_bar: true,
            nav_selected: String::from("home"),
            nav_open: true,
            dialog_open: false,
            flyout_open: false,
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
            if Button::new("Standard").show(ui, tokens).clicked() {
                self.last_action = "Standard".to_owned();
            }
            if Button::new("Accent").accent().show(ui, tokens).clicked() {
                self.last_action = "Accent".to_owned();
            }
            if Button::new("Subtle").subtle().show(ui, tokens).clicked() {
                self.last_action = "Subtle".to_owned();
            }
            if Button::new("Danger").danger().show(ui, tokens).clicked() {
                self.last_action = "Danger".to_owned();
            }
            Button::new("Disabled").enabled(false).show(ui, tokens);
        });

        self.section(ui, tokens, "Sizes");
        ui.horizontal_wrapped(|ui| {
            for (label, size) in [
                ("Small", ControlSize::Small),
                ("Medium", ControlSize::Medium),
                ("Large", ControlSize::Large),
            ] {
                Button::new(label).size(size).show(ui, tokens);
            }
        });

        self.section(ui, tokens, "Icons");
        ui.horizontal_wrapped(|ui| {
            Button::new("Play")
                .with_icon(Icon::Play)
                .accent()
                .show(ui, tokens);
            Button::new("Add to queue").with_icon(Icon::Add).show(ui, tokens);
            IconButton::new(Icon::Settings, "Settings").show(ui, tokens);
            IconButton::new(Icon::Shuffle, "Shuffle")
                .variant(Variant::AppBar)
                .show(ui, tokens);
            IconButton::new(Icon::Delete, "Delete")
                .enabled(false)
                .show(ui, tokens);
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
            ToggleButton::new("Subtle").subtle().show(ui, tokens, false);
            let split = SplitButton::new("Play next").accent().show(ui, tokens);
            if split.clicked {
                self.last_action = "Play next".to_owned();
            }
            if split.opened_menu {
                self.last_action = "Play next menu".to_owned();
            }
            let repeat =
                RepeatButton::new(ButtonContent::icon_text(Icon::ChevronUp, "Scroll")).show(ui, tokens);
            if repeat.activated {
                self.last_action = "Scroll".to_owned();
            }
        });

        self.section(ui, tokens, "App bar and hyperlink");
        ui.horizontal_wrapped(|ui| {
            for (icon, label) in [
                (Icon::Play, "Play"),
                (Icon::Pause, "Pause"),
                (Icon::Volume2, "Volume"),
                (Icon::FullScreen, "Full screen"),
            ] {
                let button = Button::new("")
                    .content(ButtonContent::icon(icon))
                    .app_bar()
                    .tooltip(label);
                if button.show(ui, tokens).clicked() {
                    self.last_action = label.to_owned();
                }
            }
            if HyperlinkButton::new("Open the playlist")
                .show(ui, tokens)
                .clicked()
            {
                self.last_action = "Hyperlink".to_owned();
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
        let mut text = std::mem::take(&mut self.text);
        TextBox::new("gallery-error", &mut text)
            .header("File name")
            .error("A file with that name already exists.")
            .show(ui, tokens);
        self.text = text;
        ui.add_space(8.0);
        let mut text = std::mem::take(&mut self.text);
        TextBox::new("gallery-disabled", &mut text)
            .header("Read only")
            .enabled(false)
            .show(ui, tokens);
        self.text = text;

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
        let suggestions = vec![
            Suggestion::new("Interstellar").detail("2014 - 2h 49m"),
            Suggestion::new("Inception").detail("2010 - 2h 28m"),
            Suggestion::new("Insomnia").detail("2002 - 1h 58m"),
            Suggestion::new("The Prestige").detail("2006 - 2h 10m"),
        ];
        let mut query = std::mem::take(&mut self.suggest_query);
        let outcome = AutoSuggestBox::new("gallery-suggest")
            .placeholder("Search the library")
            .show(ui, tokens, &mut query, &suggestions);
        if let Some(index) = outcome.chosen {
            self.last_action = format!("Chose {}", suggestions[index].text);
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
            NavItem::new("home", "Home", Icon::Recent),
            NavItem::new("videos", "Videos", Icon::Movies),
            NavItem::new("music", "Music", Icon::MusicLibrary),
            NavItem::new("queue", "Queue", Icon::Playlist).badge(3),
        ];
        let footer = [NavItem::new("network", "Network", Icon::Network)];
        let outcome = NavigationView::new(
            "gallery-nav",
            &items,
            MainPaneMode::Expanded,
            self.nav_selected.as_str(),
        )
        .footer(&footer)
        .title("Screenbox")
        .pane_open(self.nav_open)
        .show(ui, tokens, 360.0);
        if let Some(id) = outcome.activated {
            self.nav_selected = id.clone();
            self.last_action = format!("Navigated to {id}");
        }
        if outcome.toggle_requested {
            self.nav_open = !self.nav_open;
        }
        if outcome.settings_activated {
            self.last_action = "Settings".to_owned();
        }

        self.section(ui, tokens, "Compact pane");
        let compact = [
            NavItem::new("home", "Home", Icon::Recent),
            NavItem::new("music", "Music", Icon::MusicLibrary),
        ];
        NavigationView::new("gallery-nav-compact", &compact, MainPaneMode::Compact, "music")
            .search(false)
            .show(ui, tokens, 200.0);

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
            let entries = vec![
                MenuEntry::Item(MenuItem::new("Play").icon(Icon::Play).shortcut("Ctrl+P")),
                MenuEntry::Item(MenuItem::new("Add to queue").icon(Icon::Add)),
                MenuEntry::Separator,
                MenuEntry::Item(MenuItem::new("Shuffle").toggle(self.toggle_on)),
                MenuEntry::Item(MenuItem::new("Repeat").toggle(false)),
                MenuEntry::Separator,
                MenuEntry::Submenu(
                    Submenu::new("Playback speed")
                        .item(MenuItem::new("0.5x"))
                        .item(MenuItem::new("1.0x"))
                        .item(MenuItem::new("2.0x")),
                ),
                MenuEntry::Item(MenuItem::new("Unavailable").enabled(false)),
                MenuEntry::Item(MenuItem::new("Remove").danger().icon(Icon::Delete)),
            ];
            let anchor = Button::new("Menu").with_icon(Icon::ChevronDown).show(ui, tokens);
            if let Some(outcome) = menu::menu_button(&anchor, tokens, &entries)
                && let Some(index) = outcome.activated
            {
                self.last_action = format!("Menu entry {index}");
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
            .primary("Got it")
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
        InfoBar::new(
            "Playback failed",
            "The file could not be opened. It may have moved.",
        )
        .severity(InfoBarSeverity::Error)
        .action("Locate")
        .show(ui, tokens);
        ui.add_space(6.0);
        InfoBar::new("Copied to the clipboard", "3 items were copied.")
            .severity(InfoBarSeverity::Success)
            .show(ui, tokens);
        ui.add_space(6.0);
        InfoBar::new("Update available", "Version 2.4 is ready to install.")
            .severity(InfoBarSeverity::Informational)
            .action("Install")
            .show(ui, tokens);
        ui.add_space(6.0);
        InfoBar::new("Low disk space", "Less than 1 GB remains on the library drive.")
            .severity(InfoBarSeverity::Warning)
            .show(ui, tokens);

        self.section(ui, tokens, "Avatars and images");
        ui.horizontal(|ui| {
            PersonPicture::new("Ada Lovelace").show(ui, tokens);
            PersonPicture::new("Grace Hopper").size(48.0).show(ui, tokens);
            PersonPicture::new("Unknown artist")
                .icon(Icon::MusicAlbum)
                .size(56.0)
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
