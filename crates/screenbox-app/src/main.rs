//! Screenbox for Linux — application entry point.
//!
//! Composition root: initialises logging, loads settings, opens the database, builds the service graph, then hands
//! control to the UI shell. See `PLAN.md` for the startup order this must follow.

#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    println!("screenbox {} (not yet wired up)", env!("CARGO_PKG_VERSION"));
    std::process::ExitCode::SUCCESS
}
