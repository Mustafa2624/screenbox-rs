//! Custom winit 0.30 + egui-winit + egui-wgpu host for the application binary.
//!
//! Decision D4 (P6-B4 T6.4.6): eframe 0.38's `raw_input_hook` only exposes `egui::RawInput`, where
//! `Key::Num5`/`Key::Num5` has already collapsed top-row and numpad digits and `MouseWheel` has lost
//! its touchpad phase, so exact numpad `0..9` → `SeekPercent`, X11/Wayland mouse `Back` →
//! `XButton1`, winit drop events and `ModifiersChanged` cannot be recovered. This host owns the
//! winit event loop and feeds raw `WindowEvent`s to [`Shell::on_window_event`] before egui-winit
//! sees them; dispatched chords are consumed so widgets never double-handle them.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::ViewportId;
use egui_wgpu::winit::Painter;
use egui_wgpu::{RendererOptions, WgpuConfiguration};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Fullscreen, Icon, Window, WindowLevel};

use screenbox_app::window::{Size, WindowBounds, WindowCommand};
use screenbox_media::files::XdgDirs;
use screenbox_ui::{fonts, typography};

use crate::cli::Args;
use crate::e2e;
use crate::shell::{HostCommand, Shell, ShellOptions};

/// Events delivered through the winit event loop proxy.
enum UserEvent {
    AccessKit(egui_winit::accesskit_winit::Event),
    Repaint { after: Duration },
}

impl From<egui_winit::accesskit_winit::Event> for UserEvent {
    fn from(event: egui_winit::accesskit_winit::Event) -> Self {
        Self::AccessKit(event)
    }
}

/// Runs the shell until the window closes or `--exit-after` elapses.
pub fn run(args: &Args, _dirs: &XdgDirs) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|err| format!("cannot create the event loop: {err}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut host = Host::new(args, proxy);
    event_loop
        .run_app(&mut host)
        .map_err(|err| format!("window host error: {err}"))?;
    if let Some(err) = host.fatal.take() {
        return Err(err);
    }
    Ok(())
}

struct Host {
    args: Args,
    ctx: egui::Context,
    shell: Shell,
    proxy: EventLoopProxy<UserEvent>,
    window: Option<Arc<Window>>,
    state: Option<egui_winit::State>,
    painter: Option<Painter>,
    exit_deadline: Option<Instant>,
    repaint_at: Option<Instant>,
    quit_emitted: bool,
    fatal: Option<String>,
}

impl Host {
    fn new(args: &Args, proxy: EventLoopProxy<UserEvent>) -> Self {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        typography::apply_text_styles(&ctx);
        let repaint_proxy = proxy.clone();
        ctx.set_request_repaint_callback(move |info| {
            let _ = repaint_proxy.send_event(UserEvent::Repaint { after: info.delay });
        });
        let options = ShellOptions::from_args(args);
        let shell = Shell::new(options);
        let exit_deadline = args
            .exit_after_ms
            .map(|ms| Instant::now() + Duration::from_millis(ms));
        Self {
            args: args.clone(),
            ctx,
            shell,
            proxy,
            window: None,
            state: None,
            painter: None,
            exit_deadline,
            repaint_at: None,
            quit_emitted: false,
            fatal: None,
        }
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn sync_window_state(&mut self, window: &Window) {
        let scale = window.scale_factor();
        let inner = window.inner_size();
        let position = window
            .outer_position()
            .or_else(|_| window.inner_position())
            .unwrap_or(PhysicalPosition::new(0, 0));
        let bounds = WindowBounds {
            x: position.x,
            y: position.y,
            width: (f64::from(inner.width) / scale).round() as u32,
            height: (f64::from(inner.height) / scale).round() as u32,
        };
        self.shell.set_bounds(bounds);
        self.shell.set_window_size(
            inner.width as f32 / scale as f32,
            inner.height as f32 / scale as f32,
        );
        if let Some(monitor) = window.current_monitor() {
            let size = monitor.size();
            let monitor_scale = monitor.scale_factor();
            self.shell
                .set_max_window_size(screenbox_app::window::get_max_window_size(
                    None,
                    Size::new(f64::from(size.width), f64::from(size.height)),
                    monitor_scale,
                ));
        }
        self.shell
            .set_window_state(window.is_maximized(), window.has_focus());
    }

    fn drain_commands(&mut self, event_loop: &ActiveEventLoop, window: &Window) {
        let commands = self.shell.take_host_commands();
        for command in commands {
            match command {
                HostCommand::Window(WindowCommand::SetFullscreen(on)) => {
                    if on {
                        window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                    } else {
                        window.set_fullscreen(None);
                    }
                }
                HostCommand::Window(WindowCommand::SetAlwaysOnTop(on)) => {
                    window.set_window_level(if on {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    });
                    tracing::info!(always_on_top = on, "window level requested");
                }
                HostCommand::Window(WindowCommand::SetInnerSize(size)) => {
                    let _ = window.request_inner_size(LogicalSize::new(size.width, size.height));
                }
                HostCommand::Window(WindowCommand::SetOuterPosition { x, y }) => {
                    window.set_outer_position(PhysicalPosition::new(x, y));
                }
                HostCommand::Window(WindowCommand::SetMaximized(on)) => {
                    window.set_maximized(on);
                    self.shell.set_window_state(on, window.has_focus());
                }
                HostCommand::Window(WindowCommand::Minimize) => {
                    window.set_minimized(true);
                }
                HostCommand::Window(WindowCommand::SetCursorVisible(visible)) => {
                    window.set_cursor_visible(visible);
                }
                HostCommand::DragWindow => {
                    let _ = window.drag_window();
                }
                HostCommand::Close => {
                    if self.shell.exit_reason().is_none() {
                        self.shell.request_close("window_closed");
                    }
                    event_loop.exit();
                }
            }
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop, window: &Arc<Window>) {
        let scale = window.scale_factor() as f32;
        let origin = window.inner_position().map(|p| (p.x, p.y)).unwrap_or((0, 0));
        self.shell.set_window_metrics(origin, scale);
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let raw_input = state.take_egui_input(window);
        let full_output = self.ctx.run_ui(raw_input, |ui| self.shell.ui(ui));
        state.handle_platform_output_with_event_loop(window, event_loop, full_output.platform_output);
        let clipped_primitives = self
            .ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        if let Some(painter) = self.painter.as_mut() {
            window.pre_present_notify();
            let mut textures_delta = full_output.textures_delta;
            let _vsync = painter.paint_and_update_textures(
                ViewportId::ROOT,
                full_output.pixels_per_point,
                [0.0, 0.0, 0.0, 1.0],
                &clipped_primitives,
                &mut textures_delta,
                Vec::new(),
                window,
            );
        }
        self.drain_commands(event_loop, window);
    }
}

fn app_icon() -> Option<Icon> {
    let size = screenbox_ui::app_icon::WINDOW_ICON_SIZE;
    Icon::from_rgba(screenbox_ui::app_icon::window_icon_rgba().to_vec(), size, size).ok()
}

impl ApplicationHandler<UserEvent> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (width, height) = match self.args.geometry {
            Some(g) => (f64::from(g.width), f64::from(g.height)),
            None => (1280.0, 720.0),
        };
        let mut attributes = Window::default_attributes()
            .with_title(screenbox_app::manifest::window_title())
            .with_inner_size(LogicalSize::new(width, height))
            .with_window_icon(app_icon());
        #[cfg(target_os = "linux")]
        {
            use winit::platform::x11::WindowAttributesExtX11 as _;
            attributes = attributes.with_name("screenbox", "screenbox");
        }
        if let Some(geometry) = self.args.geometry
            && let (Some(x), Some(y)) = (geometry.x, geometry.y)
        {
            attributes = attributes.with_position(PhysicalPosition::new(x, y));
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                self.fatal = Some(format!("cannot create the window: {err}"));
                event_loop.exit();
                return;
            }
        };
        let wgpu_options = WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::from_display_handle(event_loop.owned_display_handle()),
            ..WgpuConfiguration::default()
        };
        let mut painter = pollster::block_on(Painter::new(
            self.ctx.clone(),
            wgpu_options,
            false,
            RendererOptions::default(),
        ));
        if let Err(err) = pollster::block_on(painter.set_window(ViewportId::ROOT, Some(Arc::clone(&window))))
        {
            self.fatal = Some(format!("cannot create the wgpu surface: {err}"));
            event_loop.exit();
            return;
        }
        if let Some(render_state) = painter.render_state() {
            let info = render_state.adapter.get_info();
            tracing::info!(
                adapter = %info.name,
                backend = ?info.backend,
                device_type = ?info.device_type,
                "wgpu adapter selected"
            );
        }
        let mut state = egui_winit::State::new(
            self.ctx.clone(),
            ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            painter.max_texture_side(),
        );
        state.init_accesskit::<UserEvent>(event_loop, &window, self.proxy.clone());
        state.set_clipboard_shortcuts(true);
        self.window = Some(window.clone());
        self.state = Some(state);
        self.painter = Some(painter);
        // Wayland compositors generally cannot negotiate always-on-top; record the graceful
        // fallback so the compact overlay still changes mode without hiding the failure.
        let wayland_only = cfg!(target_os = "linux")
            && std::env::var("WAYLAND_DISPLAY").is_ok()
            && std::env::var("DISPLAY").is_err();
        self.shell.set_always_on_top_supported(!wayland_only);
        if wayland_only {
            tracing::info!(
                always_on_top = false,
                "wayland: always-on-top unavailable; compact overlay continues without it"
            );
        }
        self.sync_window_state(&window);
        if e2e::enabled() {
            e2e::marker("window", &[("created", "1")]);
        }
        window.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if window.id() != window_id {
            return;
        }
        match &event {
            WindowEvent::CloseRequested => {
                self.shell.request_close("window_closed");
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                self.redraw(event_loop, &window);
                return;
            }
            WindowEvent::Resized(size) => {
                if let (Some(width), Some(height)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                    && let Some(painter) = self.painter.as_mut()
                {
                    painter.on_window_resized(ViewportId::ROOT, width, height);
                }
                self.sync_window_state(&window);
                self.shell
                    .on_host_fullscreen_changed(window.fullscreen().is_some());
            }
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.sync_window_state(&window);
            }
            WindowEvent::Focused(focused) => {
                self.shell.set_window_state(window.is_maximized(), *focused);
                self.shell
                    .on_host_fullscreen_changed(window.fullscreen().is_some());
            }
            _ => {}
        }
        let consumed = self.shell.on_window_event(&event);
        let mut repaint = consumed;
        if !consumed && let Some(state) = self.state.as_mut() {
            repaint |= state.on_window_event(&window, &event).repaint;
        }
        if consumed {
            self.drain_commands(event_loop, &window);
        }
        if repaint {
            window.request_redraw();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::AccessKit(event) => match event.window_event {
                egui_winit::accesskit_winit::WindowEvent::InitialTreeRequested => {
                    self.ctx.enable_accesskit();
                    self.request_redraw();
                }
                egui_winit::accesskit_winit::WindowEvent::ActionRequested(request) => {
                    if let Some(state) = self.state.as_mut() {
                        state.on_accesskit_action_request(request);
                    }
                    self.request_redraw();
                }
                egui_winit::accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                    self.ctx.disable_accesskit();
                }
            },
            UserEvent::Repaint { after } => {
                if after.is_zero() {
                    self.request_redraw();
                } else {
                    let at = Instant::now() + after;
                    self.repaint_at = Some(self.repaint_at.map_or(at, |current| current.min(at)));
                    event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                }
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            let now = Instant::now();
            if self.repaint_at.is_some_and(|at| at <= now) {
                self.repaint_at = None;
                self.request_redraw();
            }
            if self.exit_deadline.is_some_and(|at| at <= now) {
                self.request_redraw();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        if let Some(at) = self.repaint_at {
            if at <= now {
                self.repaint_at = None;
                self.request_redraw();
            } else {
                next = Some(at);
            }
        }
        if let Some(exit) = self.exit_deadline {
            if exit <= now {
                self.request_redraw();
            } else {
                next = Some(next.map_or(exit, |current| current.min(exit)));
            }
        }
        match next {
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if !self.quit_emitted {
            self.quit_emitted = true;
            let reason = self.shell.exit_reason().unwrap_or("window_closed");
            e2e::marker("quit", &[("reason", reason)]);
        }
        if let Some(mut painter) = self.painter.take() {
            painter.destroy();
        }
    }
}
