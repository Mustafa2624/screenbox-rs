//! Visual verification gallery for the P6-B1 design tokens.
//!
//! Shows the palette swatches, the full type ramp and every bundled icon, and lets the theme,
//! contrast and motion settings be switched from the UI or the keyboard so screenshots can be
//! captured in light/dark and at 100 %/200 % scale.
//!
//! Run with:
//!
//!     cargo run --offline -p screenbox-ui --example tokens_gallery -- --theme dark
//!
//! Arguments: `--theme light|dark|system`, `--contrast normal|high`, `--motion normal|reduce|disabled`,
//! `--page tokens|icons|all`.
//! Keys: `1` light, `2` dark, `3` system, `h` toggle high contrast, `m` cycle motion, `i` cycle page.
//!
//! Each state change prints a machine-readable line to stdout:
//! `P6B1_GALLERY theme=dark contrast=normal motion=normal page=icons scale=1.000 resolved=dark high_contrast=false`.

use eframe::egui;
use egui::{Align, CornerRadius, FontId, Layout, Margin, RichText, Stroke};
use screenbox_ui::fonts::{self, FontWeight, IconFont};
use screenbox_ui::icons::Icon;
use screenbox_ui::scale::ScaleTracker;
use screenbox_ui::theme::{
    Contrast, PortalAppearanceWatcher, ResolvedTheme, SystemAppearance, Theme, ThemeState, ThemeTokens,
};
use screenbox_ui::tokens::{MotionPreferences, Rgba};
use screenbox_ui::typography::{self, TextRole};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Screenbox Design System - P6-B1")
            .with_app_id("screenbox-tokens-gallery")
            .with_inner_size([1280.0, 720.0]),
        ..Default::default()
    };
    let settings = Settings::from_args(std::env::args().skip(1));
    eframe::run_native(
        "Screenbox Design System - P6-B1",
        options,
        Box::new(move |cc| Ok(Box::new(Gallery::new(cc, settings)))),
    )
}

/// Which section of the gallery is visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Palette swatches and the type ramp.
    Tokens,
    /// Every bundled icon.
    Icons,
    /// Both sections in one scrollable view.
    All,
}

impl Page {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "tokens" => Some(Self::Tokens),
            "icons" => Some(Self::Icons),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Tokens => "Tokens & type",
            Self::Icons => "Icons",
            Self::All => "All",
        }
    }

    const fn marker(self) -> &'static str {
        match self {
            Self::Tokens => "tokens",
            Self::Icons => "icons",
            Self::All => "all",
        }
    }

    const fn next(self) -> Self {
        match self {
            Self::Tokens => Self::Icons,
            Self::Icons => Self::All,
            Self::All => Self::Tokens,
        }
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
            page: Page::Tokens,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let (key, inline) = match arg.split_once('=') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (arg.clone(), None),
            };
            let mut take = |settings: &mut Self| {
                let value = inline.clone().or_else(|| args.next());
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
            };
            take(&mut settings);
        }
        settings
    }
}

/// The gallery application state.
struct Gallery {
    state: ThemeState,
    watcher: PortalAppearanceWatcher,
    scale: ScaleTracker,
    last_logged: Option<String>,
    page: Page,
}

impl Gallery {
    fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        fonts::install(&cc.egui_ctx);
        typography::apply_text_styles(&cc.egui_ctx);
        let watcher = PortalAppearanceWatcher::start();
        let mut system = watcher.initial();
        system.contrast = settings.contrast;
        system.motion = settings.motion;
        let state = ThemeState::new(settings.theme, system);
        let pixels_per_point = cc.egui_ctx.pixels_per_point();
        Self {
            state,
            watcher,
            scale: ScaleTracker::new(pixels_per_point),
            last_logged: None,
            page: settings.page,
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
        let line = format!(
            "P6B1_GALLERY theme={} contrast={} motion={} page={} scale={scale:.3} resolved={} high_contrast={}",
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
            self.page.marker(),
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
        ui.horizontal(|ui| {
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

            ui.add_space(16.0);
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

            ui.add_space(8.0);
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

            ui.add_space(8.0);
            for page in [Page::Tokens, Page::Icons, Page::All] {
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
                    .rich_text("Screenbox design tokens")
                    .color(palette.text_primary.to_color32()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    TextRole::Caption
                        .style()
                        .rich_text(format!(
                            "resolved {resolved}  |  scale {scale:.2}x  |  {} icons  |  {} type roles",
                            Icon::ALL.len(),
                            TextRole::ALL.len()
                        ))
                        .color(palette.text_secondary.to_color32()),
                );
            });
        });
        ui.label(
            TextRole::Body
                .style()
                .rich_text(
                    "Palette, type ramp and icon set extracted from the WinUI 3 Fluent resources the \
                     upstream application uses. Keys: 1 light, 2 dark, 3 system, H high contrast, M motion.",
                )
                .color(palette.text_secondary.to_color32()),
        );
    }

    fn palette_section(&self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let palette = tokens.palette;
        ui.label(
            TextRole::Subtitle
                .style()
                .rich_text("Palette")
                .color(palette.text_primary.to_color32()),
        );
        let swatches: [(&str, Rgba); 12] = [
            ("background", palette.background),
            ("mica", palette.mica),
            ("acrylic", palette.acrylic),
            ("card", palette.card),
            ("stroke", palette.stroke),
            ("text primary", palette.text_primary),
            ("text secondary", palette.text_secondary),
            ("accent", palette.accent),
            ("hyperlink", palette.hyperlink),
            ("error", palette.error),
            ("warning", palette.warning),
            ("success", palette.success),
        ];
        for chunk in swatches.chunks(4) {
            ui.horizontal(|ui| {
                for (name, colour) in chunk {
                    swatch(ui, tokens, name, *colour);
                }
            });
        }
    }

    fn typography_section(&self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let palette = tokens.palette;
        ui.label(
            TextRole::Subtitle
                .style()
                .rich_text("Type ramp")
                .color(palette.text_primary.to_color32()),
        );
        for role in TextRole::ALL {
            let style = role.style();
            ui.horizontal(|ui| {
                ui.label(
                    TextRole::Caption
                        .style()
                        .rich_text(format!(
                            "{:<12} {:>4.0}/{:>3.0}  {}",
                            format!("{role:?}"),
                            style.size_px,
                            style.line_height_px,
                            format!("{:?}", style.weight).to_lowercase()
                        ))
                        .color(palette.text_secondary.to_color32()),
                );
                let sample = if style.size_px >= 28.0 {
                    "The quick brown fox"
                } else {
                    "The quick brown fox jumps over the lazy dog 0123"
                };
                ui.label(style.rich_text(sample).color(palette.text_primary.to_color32()));
            });
        }
    }

    fn icon_section(&self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let palette = tokens.palette;
        ui.label(
            TextRole::Subtitle
                .style()
                .rich_text(format!("Icons ({})", Icon::ALL.len()))
                .color(palette.text_primary.to_color32()),
        );
        let mut counts = [0usize; 3];
        for icon in Icon::ALL {
            match icon.font() {
                IconFont::FluentIcons => counts[0] += 1,
                IconFont::Mdl2Assets => counts[1] += 1,
                IconFont::FluentSystemIcons => counts[2] += 1,
            }
        }
        ui.label(
            TextRole::Caption
                .style()
                .rich_text(format!(
                    "Screenbox Fluent Icons {}  |  Screenbox MDL2 Assets {}  |  Fluent System Icons {}",
                    counts[0], counts[1], counts[2]
                ))
                .color(palette.text_secondary.to_color32()),
        );

        let glyph_size = tokens.layout.icon_size + 8.0;
        let cell = egui::vec2(glyph_size * 3.6, glyph_size * 2.2);
        let per_row = (((ui.available_width() + 2.0) / (cell.x + 2.0)).floor() as usize).max(4);
        for row in Icon::ALL.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for icon in row {
                    let (rect, response) = ui.allocate_exact_size(cell, egui::Sense::hover());
                    let painter = ui.painter_at(rect.shrink(1.0));
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(tokens.radii.small),
                        palette.card.to_color32(),
                    );
                    painter.text(
                        rect.center() - egui::vec2(0.0, 6.0),
                        egui::Align2::CENTER_CENTER,
                        icon.glyph(),
                        FontId::new(glyph_size, icon.family()),
                        palette.text_primary.to_color32(),
                    );
                    let name = format!("{icon:?}");
                    let label = if name.len() > 15 {
                        format!("{}…", &name[..14])
                    } else {
                        name
                    };
                    painter.text(
                        rect.center_bottom() - egui::vec2(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::new(8.5, fonts::ui_family(FontWeight::Regular)),
                        palette.text_secondary.to_color32(),
                    );
                    response.on_hover_text(format!(
                        "{:?}\nglyph U+{:04X} from {:?}\nupstream U+{:04X}",
                        icon,
                        icon.glyph() as u32,
                        icon.font(),
                        icon.upstream() as u32
                    ));
                }
            });
        }
    }
}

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
                "P6B1_GALLERY_SCALE previous={:.3} current={:.3} dpi={:.1}",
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
            egui::ScrollArea::vertical().show(ui, |ui| {
                if matches!(self.page, Page::Tokens | Page::All) {
                    self.palette_section(ui, &tokens);
                    ui.add_space(12.0);
                    self.typography_section(ui, &tokens);
                    ui.add_space(12.0);
                }
                if matches!(self.page, Page::Icons | Page::All) {
                    self.icon_section(ui, &tokens);
                    ui.add_space(24.0);
                }
            });
        });
    }
}

fn swatch(ui: &mut egui::Ui, tokens: &ThemeTokens, name: &str, colour: Rgba) {
    let palette = tokens.palette;
    let size = egui::vec2(180.0, 64.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(tokens.radii.medium),
        palette.background.to_color32(),
    );
    let inner = rect.shrink(8.0);
    let chip = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width() * 0.34, inner.height()));
    painter.rect_filled(
        chip,
        CornerRadius::same(tokens.radii.control),
        colour.to_color32(),
    );
    painter.rect_stroke(
        chip,
        CornerRadius::same(tokens.radii.control),
        Stroke::new(1.0, palette.stroke.to_color32()),
        egui::StrokeKind::Inside,
    );
    let text_x = chip.right() + 8.0;
    painter.text(
        egui::pos2(text_x, inner.top()),
        egui::Align2::LEFT_TOP,
        name,
        FontId::new(12.0, fonts::ui_family(FontWeight::SemiBold)),
        palette.text_primary.to_color32(),
    );
    painter.text(
        egui::pos2(text_x, inner.top() + 16.0),
        egui::Align2::LEFT_TOP,
        colour.to_hex(),
        FontId::new(11.0, fonts::ui_family(FontWeight::Regular)),
        palette.text_secondary.to_color32(),
    );
    response.on_hover_text(format!(
        "{name}: {}\nalpha {:.0}%",
        colour.to_hex(),
        colour.alpha_f32() * 100.0
    ));
}
