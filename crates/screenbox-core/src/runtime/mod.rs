//! Runtime plumbing: service registry, lifecycle, diagnostics and boundary errors.
//!
//! - [`registry`] — the explicit [`AppServices`](registry::AppServices) container and the upstream
//!   [`CORE_REGISTRATIONS`](registry::CORE_REGISTRATIONS) compatibility graph.
//! - [`lifecycle`] — startup order, settings contexts, and the re-entrancy-safe suspend/shutdown drain.
//! - [`diagnostics`] — `tracing` setup, log file sink, panic hook and the opt-in telemetry contract.
//! - [`errors`] — `thiserror` enums at service/lifecycle boundaries and resource-key mapping.

pub mod diagnostics;
pub mod errors;
pub mod lifecycle;
pub mod registry;
