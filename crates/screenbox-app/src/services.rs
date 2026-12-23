//! The `--services-check` composition: assembly and lifecycle over in-memory services.
//!
//! This is the headless smoke check of P1-B3. It builds [`AppServices`] with the same required/optional shape as the
//! real app (only the storage, database and telemetry implementations differ) and drives one full
//! [`Lifecycle`] run on the calling thread. In `--test-mode` it emits the `ready` marker between startup and
//! shutdown so a harness can observe both halves; `main` emits the closing `shutdown` marker.

use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::dispatch::InlineDispatcher;
use screenbox_core::messaging::MessageBus;
use screenbox_core::runtime::lifecycle::Lifecycle;
use screenbox_core::runtime::registry::AppServices;
use screenbox_core::services::DatabaseService;
use screenbox_core::state::SettingsStorage;
use screenbox_core::testing::{MemoryDatabase, MemorySettingsStorage};

use screenbox_app::cli::Args;
use screenbox_app::e2e;

/// Runs startup and suspension over in-memory settings and database.
pub fn run_services_check(_args: &Args) -> Result<(), String> {
    let database = Arc::new(MemoryDatabase::new());
    let settings = Arc::new(MemorySettingsStorage::new());
    let services = AppServices::builder()
        .dispatcher(Arc::new(InlineDispatcher))
        .settings(Arc::clone(&settings) as Arc<dyn SettingsStorage + Send + Sync>)
        .database(Arc::clone(&database) as Arc<dyn DatabaseService>)
        .build()
        .map_err(|error| error.to_string())?;

    let bus = Rc::new(MessageBus::new());
    let mut lifecycle = Lifecycle::new(Arc::new(services), bus);

    // The settings load step warms the four contexts over the shared storage.
    let startup = lifecycle.start().map_err(|error| error.to_string())?;
    for failure in startup.failures() {
        tracing::warn!(step = failure.name, error = ?failure.error, "startup step failed");
    }
    tracing::info!(
        steps = startup.outcomes.len(),
        elapsed_ms = startup.elapsed.as_secs_f64() * 1000.0,
        "services check started"
    );
    e2e::marker("ready", &[("steps", &startup.outcomes.len().to_string())]);

    let shutdown = lifecycle.suspend().map_err(|error| error.to_string())?;
    if !shutdown.clean() {
        return Err(format!(
            "shutdown reported failures: {}",
            shutdown.failures.join("; ")
        ));
    }
    if !database.is_initialized() {
        return Err("database was not initialized during startup".to_string());
    }
    tracing::info!(
        tasks = shutdown.suspended_tasks,
        elapsed_ms = shutdown.elapsed.as_secs_f64() * 1000.0,
        "services check suspended"
    );
    Ok(())
}
