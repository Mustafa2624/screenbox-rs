//! Frame-time and virtualization benchmark for the P6-B2 widget library.
//!
//! Drives an eframe window that shows a virtualized collection (`ListView` by default) over a fixed
//! number of rows, measures every frame interval, and prints machine-readable markers:
//!
//!     P6B2_BENCH frame=<n> ms=<frame interval> built=<rows built this frame>
//!     P6B2_BENCH_SUMMARY page=list rows=10000 frames=600 p50_ms=.. p95_ms=.. p99_ms=.. fps=.. built_avg=..
//!
//! Run with:
//!
//!     cargo run --offline -p screenbox-ui --example widgets_bench --release -- --rows 10000 --frames 600
//!
//! Options: `--page list|grid|grouped|controls|empty` (default `list`), `--rows N` (default 10000),
//! `--frames N` (default 600), `--theme light|dark` (default dark), `--novsync` (present with
//! `AutoNoVsync` so frame rate measures render cost rather than the display refresh), `--headless`
//! (drive `egui::Context::run_ui` frame by frame with no window or renderer), `--headless-ms N`
//! (wall-clock duration in headless mode, default 5000).
//!
//! The frame time is wall-clock between consecutive `ui` calls, so with vsync it is capped by the
//! display. `cpu_ms` is the time spent inside `ui` (layout + paint commands, no tessellation or
//! present) and is the widget library's own cost. The `empty` page draws only the background and is
//! the baseline against which page allocations are attributed. The `built` column is the number of
//! row widgets the collection closure produced that frame; it must stay in the tens regardless of
//! `--rows`.
//!
//! Headless mode has no wgpu renderer, so its allocation count is egui + widgets only — that is how
//! the allocation gate separates per-widget allocations from the renderer's own per-frame buffers.
//!
//! Allocation counting is external: run this binary under `scripts/alloc_probe.so`
//! (see `scripts/widgets_bench.py`), which prints `ALLOC_PROBE` samples to stderr every 250 ms.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui;
use screenbox_ui::fonts;
use screenbox_ui::icons::Icon;
use screenbox_ui::theme::{Contrast, SystemAppearance, Theme, ThemeTokens};
use screenbox_ui::tokens::MotionPreferences;
use screenbox_ui::typography;
use screenbox_ui::widgets::button::Button;
use screenbox_ui::widgets::collections::{
    GridItem, GridLayout, GridView, GroupedListView, ListRow, ListView, SelectionMode,
};
use screenbox_ui::widgets::feedback::{InfoBar, InfoBarSeverity, ProgressBar};
use screenbox_ui::widgets::input::TextBox;
use screenbox_ui::widgets::selection::{CheckBox, ComboBox, Slider, ToggleSwitch};

fn main() -> eframe::Result {
    let options = Settings::from_args(std::env::args().skip(1));
    if options.headless {
        return run_headless(options);
    }
    let mut wgpu_options = eframe::WgpuConfiguration::default();
    if options.no_vsync {
        wgpu_options.surface = eframe::egui_wgpu::SurfaceConfig {
            present_mode: eframe::wgpu::PresentMode::AutoNoVsync,
            ..eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY
        };
    }
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Screenbox Widgets Bench - P6-B2")
            .with_app_id("screenbox-widgets-bench")
            .with_inner_size([1280.0, 720.0]),
        wgpu_options,
        ..Default::default()
    };
    eframe::run_native(
        "Screenbox Widgets Bench - P6-B2",
        native,
        Box::new(move |cc| Ok(Box::new(Bench::new(cc, options)))),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    List,
    Grid,
    Grouped,
    Controls,
    Empty,
    Raw,
    Boxes,
    TextOnly,
    Scroll,
    Anim,
    TextBoxOnly,
    RawEdit,
    EditLike,
    WidgetsOnly,
}

impl Page {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "list" => Some(Self::List),
            "grid" => Some(Self::Grid),
            "grouped" => Some(Self::Grouped),
            "controls" => Some(Self::Controls),
            "empty" => Some(Self::Empty),
            "raw" => Some(Self::Raw),
            "boxes" => Some(Self::Boxes),
            "textonly" => Some(Self::TextOnly),
            "scroll" => Some(Self::Scroll),
            "anim" => Some(Self::Anim),
            "textbox" => Some(Self::TextBoxOnly),
            "rawedit" => Some(Self::RawEdit),
            "editlike" => Some(Self::EditLike),
            "widgets" => Some(Self::WidgetsOnly),
            _ => None,
        }
    }

    const fn marker(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Grid => "grid",
            Self::Grouped => "grouped",
            Self::Controls => "controls",
            Self::Empty => "empty",
            Self::Raw => "raw",
            Self::Boxes => "boxes",
            Self::TextOnly => "textonly",
            Self::Scroll => "scroll",
            Self::Anim => "anim",
            Self::TextBoxOnly => "textbox",
            Self::RawEdit => "rawedit",
            Self::EditLike => "editlike",
            Self::WidgetsOnly => "widgets",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Settings {
    page: Page,
    rows: usize,
    frames: u32,
    theme: Theme,
    no_vsync: bool,
    headless: bool,
    headless_ms: u64,
    tessellate: bool,
}

impl Settings {
    fn from_args(args: impl Iterator<Item = String>) -> Self {
        let mut settings = Self {
            page: Page::List,
            rows: 10_000,
            frames: 600,
            theme: Theme::Dark,
            no_vsync: false,
            headless: false,
            headless_ms: 5_000,
            tessellate: false,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            let (key, inline) = match arg.split_once('=') {
                Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
                None => (arg, None),
            };
            // Boolean flags must not swallow the next argument as their value.
            let is_flag = matches!(key.as_str(), "--novsync" | "--headless" | "--tessellate");
            let value = inline.or_else(|| if is_flag { None } else { args.next() });
            let value = value.as_deref();
            match key.as_str() {
                "--page" => {
                    if let Some(page) = value.and_then(Page::from_name) {
                        settings.page = page;
                    }
                }
                "--rows" => {
                    if let Some(rows) = value.and_then(|v| v.parse().ok()) {
                        settings.rows = rows;
                    }
                }
                "--frames" => {
                    if let Some(frames) = value.and_then(|v| v.parse().ok()) {
                        settings.frames = frames;
                    }
                }
                "--theme" => {
                    if value == Some("light") {
                        settings.theme = Theme::Light;
                    } else if value == Some("dark") {
                        settings.theme = Theme::Dark;
                    }
                }
                "--novsync" => settings.no_vsync = true,
                "--headless" => settings.headless = true,
                "--tessellate" => settings.tessellate = true,
                "--headless-ms" => {
                    if let Some(ms) = value.and_then(|v| v.parse().ok()) {
                        settings.headless_ms = ms;
                    }
                }
                _ => {}
            }
        }
        settings
    }
}

struct Bench {
    settings: Settings,
    tokens: ThemeTokens,
    built: Rc<Cell<usize>>,
    selected: Vec<usize>,
    text: String,
    checked: bool,
    switch_on: bool,
    slider: f64,
    combo: usize,
    /// Frame start instants for every frame after the first.
    intervals: Vec<f64>,
    /// Time spent inside the page body (layout + paint commands), per frame.
    cpu_times: Vec<f64>,
    /// Time spent tessellating the frame's shapes (epaint), headless frames only.
    tess_times: Vec<f64>,
    last_frame: Option<Instant>,
    frame: u32,
    done: bool,
}

fn install(ctx: &egui::Context, settings: Settings) -> ThemeTokens {
    fonts::install(ctx);
    typography::apply_text_styles(ctx);
    let system = SystemAppearance {
        contrast: Contrast::Normal,
        motion: MotionPreferences {
            reduce_motion: true,
            animations_enabled: true,
        },
        ..SystemAppearance::default()
    };
    ThemeTokens::resolve(settings.theme, system)
}

/// The window-less runner: drives the same page states through `Context::run_ui` with no GPU, so
/// allocations under the probe are egui's and the widget library's only.
fn run_headless(settings: Settings) -> eframe::Result {
    let ctx = egui::Context::default();
    let tokens = install(&ctx, settings);
    let mut bench = Bench::with_tokens(settings, tokens);
    let start = Instant::now();
    let mut last_tick = start;
    let mut frame = 0u32;
    while frame < settings.frames && start.elapsed() < Duration::from_millis(settings.headless_ms) {
        frame += 1;
        bench.frame += 1;
        // A wall-clock tick lets the allocation harness divide the probe's allocation counts by the
        // number of frames in the very same interval: allocation *rate* is meaningless without it,
        // because a headless run executes thousands of frames per 250 ms probe sample.
        if last_tick.elapsed() >= Duration::from_millis(100) {
            println!(
                "P6B2_BENCH_TICK ms={} frames={}",
                start.elapsed().as_millis(),
                frame
            );
            last_tick = Instant::now();
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(1280.0, 720.0),
            )),
            time: Some(f64::from(frame) * 0.016),
            ..egui::RawInput::default()
        };
        let cpu_start = Instant::now();
        let mut output = ctx.run_ui(input, |ui| {
            let tokens = bench.tokens;
            ctx.set_theme(tokens.egui_theme());
            let palette = tokens.palette;
            egui::Frame::NONE
                .fill(palette.background.to_color32())
                .inner_margin(egui::Margin::same(0))
                .show(ui, |ui| bench.page(ui));
        });
        let cpu_ms = cpu_start.elapsed().as_secs_f64() * 1000.0;
        // Tessellation is epaint's job after `ui()` returns; it is opt-in so the allocation gate
        // measures the widget library's paint commands, not epaint's per-mesh buffers.
        if bench.settings.tessellate {
            let tess_start = Instant::now();
            let shapes = std::mem::take(&mut output.shapes);
            let primitives = ctx.tessellate(shapes, 1.0);
            let tess_ms = tess_start.elapsed().as_secs_f64() * 1000.0;
            drop(primitives);
            bench.tess_times.push(tess_ms);
        } else {
            output.drop_without_applying_deltas();
        }
        bench.cpu_times.push(cpu_ms);
    }
    bench.finish();
    Ok(())
}

impl Bench {
    fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        if let Some(state) = &cc.wgpu_render_state {
            let info = state.adapter.get_info();
            println!(
                "P6B2_BENCH_ADAPTER backend={:?} name={} driver={}",
                info.backend, info.name, info.driver
            );
        }
        let tokens = install(&cc.egui_ctx, settings);
        Self::with_tokens(settings, tokens)
    }

    fn with_tokens(settings: Settings, tokens: ThemeTokens) -> Self {
        Self {
            settings,
            tokens,
            built: Rc::new(Cell::new(0)),
            selected: vec![0],
            text: String::from("Sintel"),
            checked: true,
            switch_on: true,
            slider: 40.0,
            combo: 1,
            intervals: Vec::with_capacity(settings.frames as usize),
            cpu_times: Vec::with_capacity(settings.frames as usize),
            tess_times: Vec::new(),
            last_frame: None,
            frame: 0,
            done: false,
        }
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        let tokens = self.tokens;
        let built = self.built.clone();
        built.set(0);
        let rows = self.settings.rows;
        match self.settings.page {
            Page::List => {
                let selected = &self.selected;
                ListView::new("bench-list", rows)
                    .selection(SelectionMode::Single)
                    .max_height(ui.available_height())
                    .show(ui, &tokens, selected, |index| {
                        built.set(built.get() + 1);
                        ListRow::new(TITLES[index % TITLES.len()])
                            .subtitle(SUBTITLES[index % SUBTITLES.len()])
                            .trailing(TRAILING[index % TRAILING.len()])
                            .icon(Icon::Movies)
                            .playing(index == 2)
                    });
            }
            Page::Grid => {
                let selected = &self.selected;
                GridView::new("bench-grid", rows)
                    .layout(GridLayout::Standard)
                    .max_height(ui.available_height())
                    .show(ui, &tokens, selected, |index| {
                        built.set(built.get() + 1);
                        GridItem::new(TITLES[index % TITLES.len()])
                            .subtitle(SUBTITLES[index % SUBTITLES.len()])
                            .icon(Icon::Movies)
                    });
            }
            Page::Grouped => {
                let half = rows / 2;
                let groups = vec![("A", half), ("B", rows - half)];
                let selected = &self.selected;
                GroupedListView::new("bench-grouped", groups)
                    .max_height(ui.available_height())
                    .show(ui, &tokens, selected, |group, item| {
                        built.set(built.get() + 1);
                        ListRow::new(TITLES[(group * 7 + item) % TITLES.len()])
                            .trailing(TRAILING[item % TRAILING.len()])
                            .icon(Icon::MusicAlbum)
                    });
            }
            Page::Controls => {
                ui.set_max_width(560.0);
                Button::new("Standard").show(ui, &tokens);
                Button::new("Accent").accent().show(ui, &tokens);
                Button::new("Danger").danger().show(ui, &tokens);
                TextBox::new("bench-text", &mut self.text)
                    .header("Title")
                    .show(ui, &tokens);
                CheckBox::new("Remember me").show(ui, &tokens, &mut self.checked);
                ToggleSwitch::new("Hardware acceleration").show(ui, &tokens, &mut self.switch_on);
                Slider::new("Volume", 0.0, 100.0)
                    .show_value(true)
                    .show(ui, &tokens, &mut self.slider);
                let options = ["Name", "Date", "Duration", "Size"];
                ComboBox::new("Sort by").show(ui, &tokens, &mut self.combo, &options);
                ProgressBar::new(0.6).width(320.0).show(ui, &tokens);
                InfoBar::new("Playback failed", "The file could not be opened.")
                    .severity(InfoBarSeverity::Error)
                    .show(ui, &tokens);
            }
            Page::Empty => {}
            Page::EditLike => {
                // Every egui call TextBox makes for its inner edit, with none of our chrome,
                // painting or widget_info. Isolates whether the extra per-frame allocations are
                // egui's or ours.
                let outer = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(360.0, tokens.layout.control_height_small),
                );
                let rect = outer.shrink2(egui::vec2(10.0, 0.0));
                let id = egui::Id::unique("bench-editlike");
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(id));
                let output = egui::TextEdit::singleline(&mut self.text)
                    .id(id.with("edit"))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(0, 0))
                    .desired_width(rect.width())
                    .text_color(tokens.palette.text_primary.to_color32())
                    .hint_text(
                        egui::RichText::new("Placeholder").color(tokens.palette.text_secondary.to_color32()),
                    )
                    .char_limit(usize::MAX)
                    .password(false)
                    .show(&mut child);
                let _ = output.response.interact(egui::Sense::click());
            }
            Page::WidgetsOnly => {
                // The controls page without TextBox: our own widgets only.
                ui.set_max_width(560.0);
                Button::new("Standard").show(ui, &tokens);
                Button::new("Accent").accent().show(ui, &tokens);
                Button::new("Danger").danger().show(ui, &tokens);
                CheckBox::new("Remember me").show(ui, &tokens, &mut self.checked);
                ToggleSwitch::new("Hardware acceleration").show(ui, &tokens, &mut self.switch_on);
                Slider::new("Volume", 0.0, 100.0)
                    .show_value(true)
                    .show(ui, &tokens, &mut self.slider);
                let options = ["Name", "Date", "Duration", "Size"];
                ComboBox::new("Sort by").show(ui, &tokens, &mut self.combo, &options);
                ProgressBar::new(0.6).width(320.0).show(ui, &tokens);
                InfoBar::new("Playback failed", "The file could not be opened.")
                    .severity(InfoBarSeverity::Error)
                    .show(ui, &tokens);
            }
            Page::RawEdit => {
                // egui's own TextEdit, with no screenbox chrome: the baseline a TextBox must match.
                ui.add(egui::TextEdit::singleline(&mut self.text));
            }
            Page::TextBoxOnly => {
                TextBox::new("bench-text-only", &mut self.text)
                    .header("Title")
                    .show(ui, &tokens);
            }
            Page::Scroll => {
                // ScrollArea with 15 plain rows: isolates the scroll container's own per-frame cost.
                egui::ScrollArea::vertical().id_salt("bench-scroll").show_rows(
                    ui,
                    48.0,
                    10_000,
                    |ui, range| {
                        for _ in range {
                            let _ = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 48.0),
                                egui::Sense::click(),
                            );
                        }
                    },
                );
            }
            Page::Anim => {
                // 30 animated bools with the reduced-motion durations the bench uses: isolates the
                // animation manager from everything else.
                for index in 0..30u32 {
                    let id = egui::Id::unique(("bench-anim", index));
                    let _ = screenbox_ui::widgets::style::animate_bool(
                        ui,
                        id,
                        index % 3 == 0,
                        tokens.motion.item_ms,
                        tokens.motion.easing_enter,
                    );
                }
            }
            Page::TextOnly => {
                // The same text and icon runs the list page paints (15 rows: 1 icon + 2 text runs),
                // with no widgets, no animation state and no scroll area.
                use screenbox_ui::widgets::style::{icon_in, text_at, text_in};
                let body = screenbox_ui::typography::TextRole::Body.style();
                let caption = screenbox_ui::typography::TextRole::Caption.style();
                for index in 0..15 {
                    let y = index as f32 * 48.0;
                    let id = egui::Id::unique(("bench-textonly", index));
                    let icon_rect =
                        egui::Rect::from_min_size(egui::pos2(10.0, y + 12.0), egui::vec2(24.0, 24.0));
                    icon_in(
                        ui,
                        id.with("icon"),
                        icon_rect,
                        Icon::Movies,
                        tokens.palette.text_secondary,
                    );
                    text_in(
                        ui,
                        id.with("title"),
                        egui::Rect::from_min_size(egui::pos2(44.0, y + 6.0), egui::vec2(300.0, 20.0)),
                        egui::Align2::LEFT_TOP,
                        TITLES[index % TITLES.len()],
                        &body,
                        tokens.palette.text_primary,
                    );
                    text_at(
                        ui,
                        id.with("subtitle"),
                        egui::pos2(44.0, y + 30.0),
                        egui::Align2::LEFT_TOP,
                        SUBTITLES[index % SUBTITLES.len()],
                        &caption,
                        tokens.palette.text_secondary,
                    );
                }
            }
            Page::Boxes => {
                // 60 bare interactive widgets, painted with nothing: isolates egui's per-widget
                // bookkeeping (hit-test caches, focus bookkeeping) from any drawing at all.
                for index in 0..60 {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
                    let _ = index;
                    let _ = rect;
                }
            }
            Page::Raw => {
                // The same number of shapes the list page paints (15 rows x 5 primitives), drawn
                // with bare painter calls and no widget code. Comparing this with `list` isolates
                // egui's own per-shape cost from the widget library's.
                let width = ui.available_width();
                for index in 0..15 {
                    let y = index as f32 * 48.0;
                    let row = egui::Rect::from_min_size(egui::pos2(0.0, y), egui::vec2(width, 48.0));
                    let painter = ui.painter();
                    painter.rect_filled(row.shrink(4.0), 4.0, tokens.palette.control.to_color32());
                    painter.rect_stroke(
                        row.shrink(4.0),
                        4.0,
                        egui::Stroke::new(1.0, tokens.palette.stroke.to_color32()),
                        egui::StrokeKind::Inside,
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(10.0, y + 12.0), egui::vec2(24.0, 24.0)),
                        4.0,
                        tokens.palette.text_secondary.to_color32(),
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(44.0, y + 10.0), egui::vec2(160.0, 12.0)),
                        2.0,
                        tokens.palette.text_primary.to_color32(),
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(44.0, y + 26.0), egui::vec2(96.0, 10.0)),
                        2.0,
                        tokens.palette.text_secondary.to_color32(),
                    );
                }
            }
        }
    }

    fn finish(&mut self) {
        // In headless mode there are no frame intervals to wait on, so the per-frame CPU time is the
        // frame time (and is what the allocation harness converts its samples to frames with).
        let mut times = if self.settings.headless {
            self.cpu_times.clone()
        } else {
            std::mem::take(&mut self.intervals)
        };
        times.retain(|t| t.is_finite() && *t > 0.0);
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |p: f64| -> f64 {
            if times.is_empty() {
                return 0.0;
            }
            let idx = ((times.len() - 1) as f64 * p).round() as usize;
            times[idx.min(times.len() - 1)]
        };
        let avg = if times.is_empty() {
            0.0
        } else {
            times.iter().sum::<f64>() / times.len() as f64
        };
        let fps = if avg > 0.0 { 1000.0 / avg } else { 0.0 };
        // The steady-state window drops the warm-up frames where the atlas fills and caches build.
        let steady: Vec<f64> = times.iter().copied().skip(times.len() / 4).collect();
        let steady_p50 = if steady.is_empty() {
            0.0
        } else {
            steady[steady.len() / 2]
        };
        let steady_avg = if steady.is_empty() {
            0.0
        } else {
            steady.iter().sum::<f64>() / steady.len() as f64
        };
        let steady_fps = if steady_avg > 0.0 {
            1000.0 / steady_avg
        } else {
            0.0
        };

        let mut tess = std::mem::take(&mut self.tess_times);
        tess.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let tess_p95 = if tess.is_empty() {
            0.0
        } else {
            let idx = ((tess.len() - 1) as f64 * 0.95).round() as usize;
            tess[idx.min(tess.len() - 1)]
        };
        let tess_p50 = if tess.is_empty() {
            0.0
        } else {
            tess[tess.len() / 2]
        };
        let mut cpu = std::mem::take(&mut self.cpu_times);
        cpu.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let cpu_pct = |p: f64| -> f64 {
            if cpu.is_empty() {
                return 0.0;
            }
            let idx = ((cpu.len() - 1) as f64 * p).round() as usize;
            cpu[idx.min(cpu.len() - 1)]
        };
        let cpu_steady: Vec<f64> = cpu.iter().copied().skip(cpu.len() / 4).collect();
        let cpu_steady_p95 = if cpu_steady.is_empty() {
            0.0
        } else {
            let idx = ((cpu_steady.len() - 1) as f64 * 0.95).round() as usize;
            cpu_steady[idx.min(cpu_steady.len() - 1)]
        };
        println!(
            "P6B2_BENCH_SUMMARY page={} rows={} frames={} headless={} p50_ms={p50:.2} p95_ms={p95:.2} p99_ms={p99:.2} avg_ms={avg:.2} fps={fps:.1} steady_p50_ms={steady_p50:.2} steady_avg_ms={steady_avg:.2} steady_fps={steady_fps:.1} cpu_p50_ms={cpu_p50:.3} cpu_p95_ms={cpu_p95:.3} cpu_steady_p95_ms={cpu_steady_p95:.3} tess_p50_ms={tess_p50:.3} tess_p95_ms={tess_p95:.3}",
            self.settings.page.marker(),
            self.settings.rows,
            self.frame,
            u8::from(self.settings.headless),
            p50 = pct(0.50),
            p95 = pct(0.95),
            p99 = pct(0.99),
            cpu_p50 = cpu_pct(0.50),
            cpu_p95 = cpu_pct(0.95),
        );
    }
}

const TITLES: [&str; 8] = [
    "Sintel",
    "Big Buck Bunny",
    "Elephants Dream",
    "Tears of Steel",
    "Cosmos Laundromat",
    "Spring",
    "Agent 327",
    "Caminandes",
];
const SUBTITLES: [&str; 8] = [
    "Blender Foundation",
    "Blender Foundation",
    "Orange Open Movie",
    "Blender Institute",
    "Blender Animation Studio",
    "Blender Animation Studio",
    "Blender Animation Studio",
    "Blender Animation Studio",
];
const TRAILING: [&str; 8] = ["14:48", "9:56", "10:53", "12:14", "12:10", "7:44", "3:51", "2:30"];

impl eframe::App for Bench {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.tokens
            .palette
            .background
            .to_color32()
            .to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        if let Some(last) = self.last_frame {
            let ms = now.duration_since(last).as_secs_f64() * 1000.0;
            self.intervals.push(ms);
        }
        self.last_frame = Some(now);
        self.frame += 1;

        if self.done {
            return;
        }

        let tokens = self.tokens;
        ctx.set_theme(tokens.egui_theme());
        let palette = tokens.palette;
        let frame = egui::Frame::NONE
            .fill(palette.background.to_color32())
            .inner_margin(egui::Margin::same(0));
        let start = Instant::now();
        frame.show(ui, |ui| {
            self.page(ui);
        });
        self.cpu_times.push(start.elapsed().as_secs_f64() * 1000.0);

        if self.frame.is_multiple_of(60) {
            println!(
                "P6B2_BENCH frame={} ms={:.2} built={}",
                self.frame,
                self.intervals.last().copied().unwrap_or(0.0),
                self.built.get()
            );
            ctx.request_repaint();
        }
        if self.frame >= self.settings.frames {
            self.finish();
            self.done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(Duration::from_millis(1));
        }
    }
}
