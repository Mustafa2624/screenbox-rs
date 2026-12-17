//! Startup, suspension and shutdown of the core runtime.
//!
//! The order mirrors upstream `Screenbox/App.xaml.cs`:
//!
//! **Startup** — database initialize (upstream `StartupInitAsync`, whose failure is logged and does not abort the
//! app) → settings load (construct the four settings contexts over storage and warm their caches) → playback
//! services → contexts → coordinators start → background library/playlist/recent loads. The steps after settings
//! are registered by the composition root in this order with [`Lifecycle::add_startup_step`]; each receives the
//! shared [`AppServices`] and the lifecycle's [`CancellationToken`], which a background step hands to its workers.
//!
//! **Suspension/shutdown** (upstream `OnSuspending`) —
//! 1. cancel the lifecycle token so background workers stop;
//! 2. run the composition root's suspend steps (join workers, stop coordinators);
//! 3. send [`SuspendingMessage`] on the bus and run every contributed [`SuspendingTask`](crate::messages::SuspendingTask) (flush playback
//!    progress, recents, playlists), recording a panic as a failure instead of aborting the drain;
//! 4. flush telemetry when a backend is enabled;
//! 5. checkpoint the database WAL.
//!
//! Both actions are re-entrancy safe: a second `suspend` returns the first report without re-running tasks, and a
//! second `start` or an early `suspend` returns [`LifecycleError::WrongPhase`].
//!
//! # Threading
//!
//! [`Lifecycle`] holds the thread-confined `Rc<MessageBus>` and the settings contexts, so it lives on the thread
//! that owns the bus (the UI thread). [`AppServices`] is `Send + Sync` and is shared with background steps.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::helpers::CancellationToken;
use crate::messages::SuspendingMessage;
use crate::messaging::MessageBus;
use crate::runtime::diagnostics::{TELEMETRY_FLUSH_TIMEOUT, panic_payload_message};
use crate::runtime::errors::{LifecycleError, RuntimeError};
use crate::runtime::registry::AppServices;
use crate::state::{
    GeneralSettingsContext, LibrarySettingsContext, PlaybackSettingsContext, PlayerSettingsContext,
    SettingsStorage,
};

// ---------------------------------------------------------------------------
// SettingsContexts: the UI-thread half of the settings load step
// ---------------------------------------------------------------------------

/// The four settings contexts, created on the UI thread over one shared storage handle.
///
/// The contexts are not `Send` (they hold the `Rc` bus and `FnMut` listeners), so they live beside the lifecycle
/// rather than inside [`AppServices`]. All four share the same storage through `Arc`, so a write through one
/// context is visible to any other reader of the same key immediately.
pub struct SettingsContexts {
    /// General app settings.
    pub general: GeneralSettingsContext,
    /// Library settings.
    pub library: LibrarySettingsContext,
    /// Playback settings.
    pub playback: PlaybackSettingsContext,
    /// Player settings.
    pub player: PlayerSettingsContext,
}

impl SettingsContexts {
    /// Creates the four contexts over `storage`, attached to `bus` when present.
    #[must_use]
    pub fn new(storage: Arc<dyn SettingsStorage + Send + Sync>, bus: Option<Rc<MessageBus>>) -> Self {
        Self {
            general: GeneralSettingsContext::new(Arc::clone(&storage), bus.clone()),
            library: LibrarySettingsContext::new(Arc::clone(&storage), bus.clone()),
            playback: PlaybackSettingsContext::new(Arc::clone(&storage), bus.clone()),
            player: PlayerSettingsContext::new(storage, bus),
        }
    }

    /// Reads every setting once so the write-through caches hold their stored values before the first frame.
    ///
    /// The contexts themselves read lazily on first access; warming moves that storage I/O into the settings load
    /// phase of startup, where a slow settings file cannot cause a hitch during the first layout pass. Reads never
    /// write, so defaults are not persisted.
    pub fn warm(&mut self) {
        macro_rules! read_all {
            ($context:expr, $($getter:ident),* $(,)?) => {
                $( let _ = $context.$getter(); )*
            };
        }
        read_all!(
            self.general,
            theme,
            language,
            show_recent,
            enqueue_all_files_in_folder,
            use_multiple_instances,
        );
        read_all!(
            self.library,
            use_indexer,
            search_removable_storage,
            songs_sort_order,
            albums_sort_order,
        );
        read_all!(
            self.playback,
            volume,
            max_volume,
            repeat_mode,
            subtitle_language,
            persist_playback_position,
            restore_playback_position,
        );
        read_all!(
            self.player,
            auto_resize,
            show_controls,
            controls_hide_delay,
            show_chapters,
            show_remaining_time,
            rewind_step,
            fast_forward_step,
            frame_capture_folder_token,
            gesture_tap,
            gesture_swipe_up,
            gesture_swipe_down,
            gesture_swipe_left,
            gesture_swipe_right,
            gesture_slide_vertical,
            gesture_slide_horizontal,
            gesture_press_and_hold,
            lively_active_path,
            advanced_mode,
            video_upscale,
            global_arguments,
        );
    }
}

impl std::fmt::Debug for SettingsContexts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsContexts")
            .field("general", &self.general)
            .field("library", &self.library)
            .field("playback", &self.playback)
            .field("player", &self.player)
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

/// The lifecycle's current phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Constructed; nothing has run.
    Created,
    /// `start` is running its steps.
    Starting,
    /// Startup finished; the app is live.
    Running,
    /// `suspend` is draining tasks.
    Suspending,
    /// Shutdown completed.
    Stopped,
}

impl Phase {
    /// Stable lower-case name used in errors and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Suspending => "suspending",
            Self::Stopped => "stopped",
        }
    }
}

/// Outcome of one startup step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    /// The step's name.
    pub name: &'static str,
    /// `Some` when the step returned an error (startup continued).
    pub error: Option<String>,
}

/// Result of [`Lifecycle::start`].
#[derive(Debug, Clone, Default)]
pub struct StartupReport {
    /// Every step in execution order.
    pub outcomes: Vec<StepOutcome>,
    /// Total startup time.
    pub elapsed: Duration,
}

impl StartupReport {
    /// The steps that failed.
    pub fn failures(&self) -> impl Iterator<Item = &StepOutcome> {
        self.outcomes.iter().filter(|outcome| outcome.error.is_some())
    }

    /// Whether any step failed.
    #[must_use]
    pub fn had_failures(&self) -> bool {
        self.failures().next().is_some()
    }
}

/// Result of [`Lifecycle::suspend`].
#[derive(Debug, Clone, Default)]
pub struct ShutdownReport {
    /// Number of `SuspendingMessage` tasks drained.
    pub suspended_tasks: usize,
    /// Failures from steps, panicking tasks and the database checkpoint.
    pub failures: Vec<String>,
    /// Total suspension time.
    pub elapsed: Duration,
}

impl ShutdownReport {
    /// Whether everything completed without a recorded failure.
    #[must_use]
    pub fn clean(&self) -> bool {
        self.failures.is_empty()
    }
}

type StartupFn = Box<dyn FnOnce(&AppServices, &CancellationToken) -> Result<(), RuntimeError>>;
type SuspendFn = Box<dyn FnOnce(&AppServices) -> Result<(), RuntimeError>>;

struct StartupStep {
    name: &'static str,
    run: StartupFn,
}

struct SuspendStep {
    name: &'static str,
    run: SuspendFn,
}

/// Owns the start/suspend sequence for one application run.
pub struct Lifecycle {
    services: Arc<AppServices>,
    bus: Rc<MessageBus>,
    settings: SettingsContexts,
    cancel: CancellationToken,
    phase: Phase,
    startup_steps: Vec<StartupStep>,
    suspend_steps: Vec<SuspendStep>,
    last_report: Option<ShutdownReport>,
}

impl Lifecycle {
    /// Creates the lifecycle in [`Phase::Created`], constructing the settings contexts over the shared storage.
    #[must_use]
    pub fn new(services: Arc<AppServices>, bus: Rc<MessageBus>) -> Self {
        let settings = SettingsContexts::new(Arc::clone(services.settings()), Some(Rc::clone(&bus)));
        Self {
            services,
            bus,
            settings,
            cancel: CancellationToken::new(),
            phase: Phase::Created,
            startup_steps: Vec::new(),
            suspend_steps: Vec::new(),
            last_report: None,
        }
    }

    /// The shared runtime services.
    #[must_use]
    pub fn services(&self) -> &Arc<AppServices> {
        &self.services
    }

    /// The message bus the lifecycle drains on suspend.
    #[must_use]
    pub fn bus(&self) -> &Rc<MessageBus> {
        &self.bus
    }

    /// The settings contexts.
    #[must_use]
    pub fn settings(&self) -> &SettingsContexts {
        &self.settings
    }

    /// The settings contexts for writes.
    #[must_use]
    pub fn settings_mut(&mut self) -> &mut SettingsContexts {
        &mut self.settings
    }

    /// The root cancellation token; every background job started by a startup step should hold a clone and stop
    /// when it flips.
    #[must_use]
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// The current phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Registers a startup step, run after the core steps (database, settings) in registration order.
    ///
    /// A step that returns an error is logged and recorded in the report; later steps still run, matching
    /// upstream's resilient startup. A panic is not caught here.
    pub fn add_startup_step(
        &mut self,
        name: &'static str,
        run: impl FnOnce(&AppServices, &CancellationToken) -> Result<(), RuntimeError> + 'static,
    ) -> &mut Self {
        self.startup_steps.push(StartupStep {
            name,
            run: Box::new(run),
        });
        self
    }

    /// Registers a suspend step, run *before* `SuspendingMessage` tasks so background workers are joined first.
    ///
    /// Errors and panics are recorded in the shutdown report and the sequence continues.
    pub fn add_suspend_step(
        &mut self,
        name: &'static str,
        run: impl FnOnce(&AppServices) -> Result<(), RuntimeError> + 'static,
    ) -> &mut Self {
        self.suspend_steps.push(SuspendStep {
            name,
            run: Box::new(run),
        });
        self
    }

    /// Runs the startup sequence: database initialize, settings load, then the registered steps.
    ///
    /// Returns an error only when called outside [`Phase::Created`]; individual step failures are recorded in the
    /// returned report.
    pub fn start(&mut self) -> Result<StartupReport, LifecycleError> {
        if self.phase != Phase::Created {
            return Err(LifecycleError::WrongPhase {
                action: "start",
                phase: self.phase.as_str(),
            });
        }
        self.phase = Phase::Starting;
        let started = Instant::now();
        let mut report = StartupReport::default();

        // Step 1: database initialize. Upstream's StartupInitAsync logs a failure and lets the app continue.
        let database_result = self.services.database().initialize().map_err(RuntimeError::from);
        record_startup(&mut report, "database.initialize", database_result);

        // Step 2: settings load — warm the four settings contexts' caches from storage.
        self.settings.warm();
        record_startup(&mut report, "settings.load", Ok(()));

        // Steps 3+: playback services, contexts, coordinators, background loads (registered by the app).
        let steps = std::mem::take(&mut self.startup_steps);
        for step in steps {
            let result = (step.run)(&self.services, &self.cancel);
            record_startup(&mut report, step.name, result);
        }

        report.elapsed = started.elapsed();
        self.phase = Phase::Running;
        tracing::info!(
            steps = report.outcomes.len(),
            failures = report.failures().count(),
            elapsed_ms = report.elapsed.as_secs_f64() * 1000.0,
            "core services started"
        );
        Ok(report)
    }

    /// Suspends/shuts down the runtime: cancel token, suspend steps, `SuspendingMessage` drain, telemetry flush,
    /// database checkpoint.
    ///
    /// Calling `suspend` again after the first returns the stored report without re-running anything, so a
    /// close-then-exit path (or a suspend followed by process exit) cannot drain the same tasks twice.
    pub fn suspend(&mut self) -> Result<ShutdownReport, LifecycleError> {
        match self.phase {
            Phase::Suspending | Phase::Stopped => {
                return Ok(self.last_report.clone().unwrap_or_default());
            }
            Phase::Created | Phase::Starting => {
                return Err(LifecycleError::WrongPhase {
                    action: "suspend",
                    phase: self.phase.as_str(),
                });
            }
            Phase::Running => {}
        }
        self.phase = Phase::Suspending;
        let started = Instant::now();
        let mut report = ShutdownReport::default();

        // 1. Stop background work first so it cannot race the save tasks.
        self.cancel.cancel();

        // 2. Composition-root suspend steps (join workers, stop coordinators).
        let steps = std::mem::take(&mut self.suspend_steps);
        for step in steps {
            let name = step.name;
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (step.run)(&self.services)));
            match result {
                Ok(Ok(())) => tracing::debug!(step = name, "suspend step ok"),
                Ok(Err(error)) => {
                    tracing::error!(step = name, error = %error, "suspend step failed");
                    report.failures.push(format!("{name}: {error}"));
                }
                Err(payload) => {
                    let message = panic_payload_message(payload.as_ref()).to_string();
                    tracing::error!(step = name, panic = %message, "suspend step panicked");
                    report.failures.push(format!("{name} panicked: {message}"));
                }
            }
        }

        // 3. Drain SuspendingMessage: each recipient contributes at most one save task.
        let tasks = self.bus.send_collection(SuspendingMessage::new());
        report.suspended_tasks = tasks.len();
        for (index, task) in tasks.into_iter().enumerate() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task.run()));
            if let Err(payload) = result {
                let message = panic_payload_message(payload.as_ref()).to_string();
                tracing::error!(task = index, panic = %message, "suspending task panicked");
                report
                    .failures
                    .push(format!("suspending task #{index} panicked: {message}"));
            }
        }

        // 4. Telemetry flush (only when an opt-in backend is enabled).
        let telemetry = self.services.telemetry();
        if telemetry.is_enabled() {
            telemetry.flush(TELEMETRY_FLUSH_TIMEOUT);
        }

        // 5. Checkpoint the WAL after the save tasks wrote progress, recents and playlists.
        if let Err(error) = self.services.database().checkpoint() {
            tracing::error!(error = %error, "database checkpoint failed on suspend");
            report.failures.push(format!("database.checkpoint: {error}"));
        }

        report.elapsed = started.elapsed();
        self.phase = Phase::Stopped;
        self.last_report = Some(report.clone());
        tracing::info!(
            tasks = report.suspended_tasks,
            failures = report.failures.len(),
            elapsed_ms = report.elapsed.as_secs_f64() * 1000.0,
            "application suspended"
        );
        Ok(report)
    }
}

fn record_startup(report: &mut StartupReport, name: &'static str, result: Result<(), RuntimeError>) {
    match result {
        Ok(()) => {
            tracing::debug!(step = name, "startup step ok");
            report.outcomes.push(StepOutcome { name, error: None });
        }
        Err(error) => {
            tracing::error!(step = name, error = %error, "startup step failed");
            report.outcomes.push(StepOutcome {
                name,
                error: Some(error.to_string()),
            });
        }
    }
}

impl std::fmt::Debug for Lifecycle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lifecycle")
            .field("phase", &self.phase)
            .field("startup_steps", &self.startup_steps.len())
            .field("suspend_steps", &self.suspend_steps.len())
            .finish_non_exhaustive()
    }
}
