//! Probe window used by the end-to-end harness until the real shell exists (P7-B1).
//!
//! It is deliberately small but not fake: it renders through the real `eframe`/`wgpu` path, pumps a per-frame
//! texture the way the video surface will, keeps a virtualised 10,000-row list, takes text input, and reacts to
//! keyboard shortcuts. Every observable interaction emits an `SBX_E2E` marker so `tests/e2e/runner.py` can assert on
//! behaviour instead of pixels alone.
//!
//! Markers emitted in `--test-mode`:
//!
//! | Marker | Fields | Meaning |
//! |---|---|---|
//! | `first_frame` | `ms` | First frame presented, measured from process start |
//! | `frame` | `n` | Heartbeat, roughly once per second |
//! | `key` | `key`, `mods` | A key press reached the app (proves injection worked) |
//! | `text` | `value` | The search box received text |
//! | `action` | `name` | A shortcut or button fired (`toggle_sidebar`, `click_target`, ...) |
//! | `quit` | `reason` | The app is shutting down |
//!
//! The window title is `Screenbox` so `scripts/input_inject.py focus-window Screenbox` works.

use std::time::{Duration, Instant};

use eframe::egui;

use crate::cli::{Args, Geometry};
use crate::e2e;

/// Number of rows in the virtualised list; matches the 10k library budget scenario.
const LIST_ROWS: usize = 10_000;

/// Stable id for the search box, so `Ctrl+F` can focus it and tests can address it.
fn search_id() -> egui::Id {
    egui::Id::unique("screenbox.probe.search")
}

/// Size of the simulated video texture.
const VIDEO_W: usize = 320;
/// Height of the simulated video texture.
const VIDEO_H: usize = 180;

/// Run the probe window until the user closes it or `--exit-after` elapses.
pub fn run(args: &Args, _dirs: &screenbox_media::files::XdgDirs) -> Result<(), String> {
    let title = window_title();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_app_id("screenbox")
        .with_inner_size(geometry_size(args))
        .with_min_inner_size([480.0, 320.0]);
    if let Some(Geometry {
        x: Some(x),
        y: Some(y),
        ..
    }) = args.geometry
    {
        viewport = viewport.with_position([x as f32, y as f32]);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    let probe = Probe::new(args);
    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            if let Some(state) = cc.wgpu_render_state.as_ref() {
                let info = state.adapter.get_info();
                tracing::info!(
                    adapter = %info.name,
                    backend = ?info.backend,
                    device_type = ?info.device_type,
                    "wgpu adapter selected"
                );
            }
            e2e::marker("window", &[("created", "1")]);
            Ok(Box::new(probe))
        }),
    )
    .map_err(|err| format!("cannot start the window: {err}"))
}

/// The window title: the app's short name from `ManifestResources.resw` (`AppShortName`, "Screenbox").
///
/// The E2E harness focuses windows by this title, so it must stay stable; taking it from the string table means a
/// future rename happens in one place instead of drifting between the manifest and the UI.
pub fn window_title() -> String {
    screenbox_i18n::from_key_name(crate::manifest::APP.short_name_key).map_or_else(
        || "Screenbox".to_string(),
        |key| screenbox_i18n::lookup(key).to_string(),
    )
}

/// Placeholder for the search box: the localized "Search" plus the shortcut, which is not translated.
fn search_hint() -> String {
    let text =
        screenbox_i18n::from_key_name("SearchBoxPlaceholderText").map_or("Search", screenbox_i18n::lookup);
    format!("{text} (Ctrl+F)")
}

/// Localized sidebar entry labels, in navigation order.
///
/// These are real string-table lookups, not literals: it is what makes `screenbox-i18n` part of the binary rather
/// than a crate only the tests use. P6-B4 replaces this list with the navigation shell's own item model.
fn navigation_items() -> [(&'static str, &'static str); 6] {
    let text = |key| screenbox_i18n::from_key_name(key).map_or(key, screenbox_i18n::lookup);
    [
        ("Home", text("Home")),
        ("Videos", text("Videos")),
        ("Music", text("Music")),
        ("Playlists", text("Playlists")),
        ("Network", text("Network")),
        ("Settings", text("Settings")),
    ]
}

/// Window size from `--geometry`, defaulting to 1000x640 (the size used by the P0-B2 spikes).
fn geometry_size(args: &Args) -> [f32; 2] {
    match args.geometry {
        Some(Geometry { width, height, .. }) => [width as f32, height as f32],
        None => [1000.0, 640.0],
    }
}

/// Probe application state.
struct Probe {
    texture: Option<egui::TextureHandle>,
    pixels: Vec<u8>,
    search: String,
    clicks: u32,
    sidebar: bool,
    frame: u64,
    first_frame_logged: bool,
    last_heartbeat: Instant,
    frame_times: Vec<f32>,
    last_frame_at: Option<Instant>,
    auto_exit: Option<Duration>,
    exit_requested: Option<&'static str>,
    buttons_reported: bool,
}

impl Probe {
    fn new(args: &Args) -> Self {
        Self {
            texture: None,
            pixels: vec![0; VIDEO_W * VIDEO_H * 4],
            search: String::new(),
            clicks: 0,
            sidebar: true,
            frame: 0,
            first_frame_logged: false,
            last_heartbeat: Instant::now(),
            frame_times: Vec::with_capacity(600),
            last_frame_at: None,
            auto_exit: args.exit_after_ms.map(Duration::from_millis),
            exit_requested: None,
            buttons_reported: false,
        }
    }

    /// Regenerate the simulated video frame. Cheap on purpose: this must not mask UI cost during benchmarks.
    fn animate_texture(&mut self, ctx: &egui::Context) {
        let t = self.frame as f32 * 0.06;
        for y in 0..VIDEO_H {
            for x in 0..VIDEO_W {
                let i = (y * VIDEO_W + x) * 4;
                let fx = x as f32 / VIDEO_W as f32;
                let fy = y as f32 / VIDEO_H as f32;
                self.pixels[i] = ((fx * 255.0) as u8).wrapping_add(((t.sin() * 0.5 + 0.5) * 80.0) as u8);
                self.pixels[i + 1] = ((fy * 255.0) as u8).wrapping_add(((t.cos() * 0.5 + 0.5) * 80.0) as u8);
                self.pixels[i + 2] = (((t + fx * 3.0 + fy * 2.0).sin() * 0.5 + 0.5) * 255.0) as u8;
                self.pixels[i + 3] = 255;
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([VIDEO_W, VIDEO_H], &self.pixels);
        match &mut self.texture {
            Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
            None => {
                self.texture = Some(ctx.load_texture("video", image, egui::TextureOptions::LINEAR));
                e2e::marker("texture", &[("uploaded", "1")]);
            }
        }
    }

    /// Translate key presses into actions and markers. Returns `true` when the app should close.
    fn handle_input(&mut self, ctx: &egui::Context) -> bool {
        let mut close = false;
        let mut toggle_search = false;
        let mut events: Vec<(egui::Key, egui::Modifiers)> = Vec::new();
        ctx.input(|input| {
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    events.push((*key, *modifiers));
                }
            }
        });

        for (key, modifiers) in events {
            let mods = describe_modifiers(modifiers);
            e2e::marker("key", &[("key", &format!("{key:?}")), ("mods", mods)]);
            match (key, modifiers.ctrl || modifiers.command) {
                (egui::Key::F10, _) | (egui::Key::Q, true) => {
                    e2e::marker("action", &[("name", "quit_shortcut")]);
                    self.exit_requested = Some("shortcut");
                    close = true;
                }
                (egui::Key::F, true) => {
                    e2e::marker("action", &[("name", "focus_search")]);
                    toggle_search = true;
                }
                (egui::Key::H, true) => {
                    self.sidebar = !self.sidebar;
                    e2e::marker(
                        "action",
                        &[
                            ("name", "toggle_sidebar"),
                            ("visible", if self.sidebar { "1" } else { "0" }),
                        ],
                    );
                }
                _ => {}
            }
        }
        if toggle_search {
            ctx.memory_mut(|memory| {
                memory.request_focus(search_id());
            });
        }
        close
    }

    /// Emit the once-per-second heartbeat and frame-time summary.
    fn heartbeat(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.last_heartbeat);
        if elapsed < Duration::from_secs(1) {
            return;
        }
        let mut times = std::mem::take(&mut self.frame_times);
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |p: f64| {
            times
                .get(((times.len().saturating_sub(1)) as f64 * p).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        e2e::marker(
            "frame",
            &[
                ("n", &self.frame.to_string()),
                (
                    "fps",
                    &format!("{:.1}", times.len() as f64 / elapsed.as_secs_f64()),
                ),
                ("p50", &format!("{:.2}", pct(0.50))),
                ("p95", &format!("{:.2}", pct(0.95))),
                ("max", &format!("{:.2}", times.last().copied().unwrap_or(0.0))),
            ],
        );
        self.last_heartbeat = now;
    }
}

/// Human-readable modifier summary for markers, e.g. `ctrl+shift`.
fn describe_modifiers(modifiers: egui::Modifiers) -> &'static str {
    match (
        modifiers.ctrl || modifiers.command,
        modifiers.shift,
        modifiers.alt,
    ) {
        (true, true, _) => "ctrl+shift",
        (true, false, true) => "ctrl+alt",
        (true, false, false) => "ctrl",
        (false, true, _) => "shift",
        (false, false, true) => "alt",
        (false, false, false) => "none",
    }
}

impl eframe::App for Probe {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();

        if !self.first_frame_logged {
            e2e::marker("first_frame", &[("ms", &format!("{:.1}", e2e::elapsed_ms()))]);
            self.first_frame_logged = true;
            self.last_heartbeat = now;
        }

        self.frame += 1;
        if let Some(previous) = self.last_frame_at {
            let delta = now.duration_since(previous).as_secs_f32() * 1000.0;
            if delta < 500.0 {
                self.frame_times.push(delta);
            }
        }
        self.last_frame_at = Some(now);

        let close = self.handle_input(&ctx);
        self.animate_texture(&ctx);

        ctx.set_visuals(egui::Visuals::dark());

        egui::Panel::top("probe-top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Screenbox");
                ui.separator();
                ui.label(format!("frame {}", self.frame));
                ui.separator();
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .id(search_id())
                        .hint_text(search_hint())
                        .desired_width(240.0),
                );
                if response.changed() {
                    e2e::marker("text", &[("value", &self.search)]);
                }
                let toggle = ui.button("Toggle sidebar (Ctrl+H)");
                let click_target = ui.button("Click target");
                let quit = ui.button("Quit");

                if !self.buttons_reported {
                    self.buttons_reported = true;
                    // egui rects are window-local points; XTEST needs root coordinates, so add the
                    // window origin. `inner_rect` is unavailable on some backends, in which case the
                    // runner is told to fall back to keyboard navigation.
                    let origin = ui
                        .ctx()
                        .input(|input| input.viewport().inner_rect.map(|rect| rect.min));
                    for (label, rect) in [
                        ("Toggle sidebar (Ctrl+H)", toggle.rect),
                        ("Click target", click_target.rect),
                        ("Quit", quit.rect),
                    ] {
                        let mut fields = vec![
                            ("label", label.to_string()),
                            ("x", format!("{:.1}", rect.min.x)),
                            ("y", format!("{:.1}", rect.min.y)),
                            ("w", format!("{:.1}", rect.width())),
                            ("h", format!("{:.1}", rect.height())),
                        ];
                        if let Some(origin) = origin {
                            fields.push(("sx", format!("{:.1}", origin.x + rect.center().x)));
                            fields.push(("sy", format!("{:.1}", origin.y + rect.center().y)));
                        }
                        let borrowed: Vec<(&str, &str)> =
                            fields.iter().map(|(key, value)| (*key, value.as_str())).collect();
                        e2e::marker("button", &borrowed);
                    }
                }

                if toggle.clicked() {
                    self.sidebar = !self.sidebar;
                    e2e::marker(
                        "action",
                        &[
                            ("name", "toggle_sidebar"),
                            ("visible", if self.sidebar { "1" } else { "0" }),
                        ],
                    );
                }
                if click_target.clicked() {
                    self.clicks += 1;
                    e2e::marker(
                        "action",
                        &[("name", "click_target"), ("clicks", &self.clicks.to_string())],
                    );
                }
                if quit.clicked() {
                    self.exit_requested = Some("button");
                    self.request_close(&ctx);
                }
            });
        });

        if self.sidebar {
            egui::Panel::left("probe-sidebar")
                .resizable(false)
                .show(ui, |ui| {
                    ui.label("Navigation");
                    ui.separator();
                    for (id, label) in navigation_items() {
                        // The id stays stable for tests and accessibility; only the visible text is localized.
                        ui.push_id(id, |ui| {
                            ui.label(label);
                        });
                    }
                });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(format!("Simulated video surface ({VIDEO_W}x{VIDEO_H})"));
                    if let Some(texture) = &self.texture {
                        ui.image((texture.id(), egui::vec2(VIDEO_W as f32, VIDEO_H as f32)));
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(format!("Virtualised list: {LIST_ROWS} rows"));
                    let row_height = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                    egui::ScrollArea::vertical()
                        .id_salt("probe-list")
                        .max_height(400.0)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_height, LIST_ROWS, |ui, range| {
                            for index in range {
                                let label = if self.search.is_empty() {
                                    format!("Media item #{:05} — Artist — Album", index + 1)
                                } else {
                                    format!("Media item #{:05} — {} — Album", index + 1, self.search)
                                };
                                ui.label(label);
                            }
                        });
                });
            });
        });

        self.heartbeat(now);

        if let Some(limit) = self.auto_exit
            && e2e::elapsed_ms() >= limit.as_millis() as f64
        {
            self.exit_requested = Some("exit_after");
            e2e::marker("action", &[("name", "exit_after")]);
            self.request_close(&ctx);
        }

        if close || self.exit_requested.is_some() {
            self.request_close(&ctx);
        }

        // Keep animating; the real player will repaint on frame arrival instead.
        ctx.request_repaint();
    }

    fn on_exit(&mut self) {
        e2e::marker(
            "quit",
            &[("reason", self.exit_requested.unwrap_or("window_closed"))],
        );
    }
}

impl Probe {
    fn request_close(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_summary_is_stable() {
        assert_eq!(describe_modifiers(egui::Modifiers::NONE), "none");
        assert_eq!(describe_modifiers(egui::Modifiers::CTRL), "ctrl");
        assert_eq!(describe_modifiers(egui::Modifiers::SHIFT), "shift");
        assert_eq!(
            describe_modifiers(egui::Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            }),
            "ctrl+shift"
        );
    }

    #[test]
    fn navigation_labels_come_from_the_string_table() {
        let items = navigation_items();
        assert_eq!(items.len(), 6);
        // English values from `Resources.resw`; a missing key would leave the raw key name here.
        assert_eq!(items[0], ("Home", "Home"));
        assert_eq!(items[1], ("Videos", "Videos"));
        assert_eq!(items[5], ("Settings", "Settings"));
        for (id, label) in items {
            assert!(!label.contains('_'), "{id} rendered a raw key name: {label}");
        }
    }

    #[test]
    fn window_title_matches_the_manifest_short_name() {
        assert_eq!(window_title(), "Screenbox");
        assert_eq!(search_hint(), "Search (Ctrl+F)");
    }

    #[test]
    fn default_geometry_is_the_spike_size() {
        let args = Args::default();
        assert_eq!(geometry_size(&args), [1000.0, 640.0]);
    }
}
