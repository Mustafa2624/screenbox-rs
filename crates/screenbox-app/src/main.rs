//! Screenbox for Linux — application entry point.
//!
//! Composition root: parses arguments, sets up logging, resolves the data/config/cache directories, then hands control
//! to the UI shell. See `PLAN.md` for the startup order this must eventually follow.
//!
//! At this stage (P0-B4) the shell is a *probe window*: it exists so the end-to-end harness has a real, drivable
//! application to launch, inject input into, screenshot and measure. It emits the `SBX_E2E` log markers that the E2E
//! runner waits for, and it will be replaced by the real shell in P7-B1.

#![forbid(unsafe_code)]

use screenbox_core::runtime::diagnostics::{LogHandle, LoggingOptions, init_logging, install_panic_hook};

mod platform;
mod services;
mod shell;
mod winit_host;

use screenbox_app::{cli, e2e, manifest};

fn main() -> std::process::ExitCode {
    let args = match cli::Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("screenbox: {err}\n\n{}", cli::Args::USAGE);
            return std::process::ExitCode::from(2);
        }
    };

    if args.help {
        println!("{}", cli::Args::USAGE);
        return std::process::ExitCode::SUCCESS;
    }
    if args.version {
        println!("screenbox {}", env!("CARGO_PKG_VERSION"));
        return std::process::ExitCode::SUCCESS;
    }

    e2e::start_clock();
    e2e::set_markers_enabled(args.test_mode);

    let dirs = e2e::resolve_dirs(&args);
    if args.print_dirs {
        println!("{dirs}");
        return std::process::ExitCode::SUCCESS;
    }
    if args.print_manifest {
        print_manifest();
        return std::process::ExitCode::SUCCESS;
    }

    if let Err(err) = dirs.prepare() {
        eprintln!("screenbox: cannot create data directories: {err}");
        return std::process::ExitCode::FAILURE;
    }

    // Logging goes to stderr and the cache log file (rotated at 4 MiB). Telemetry is opt-in and off.
    let log_options = LoggingOptions::for_app(args.test_mode, Some(&dirs.logs()));
    let log = match init_logging(&log_options) {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("screenbox: {err}");
            LogHandle::default()
        }
    };
    install_panic_hook(&log, None);

    e2e::marker(
        "startup",
        &[
            ("version", env!("CARGO_PKG_VERSION")),
            ("dirs", &dirs.to_string()),
            ("db", &dirs.database().display().to_string()),
            ("logs", &dirs.logs().display().to_string()),
        ],
    );

    let result = if args.services_check {
        services::run_services_check(&args)
    } else {
        winit_host::run(&args, &dirs)
    };
    log.flush();
    match result {
        Ok(()) => {
            e2e::marker("shutdown", &[("reason", "clean")]);
            std::process::ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("screenbox: {err}");
            e2e::marker("shutdown", &[("reason", "error"), ("error", &err.to_string())]);
            std::process::ExitCode::FAILURE
        }
    }
}

/// Print the file-type associations extracted from the upstream manifest.
///
/// This is the human-readable form of `resources/manifest.json`; P8-B2 generates the `MimeType=` line of the desktop
/// entry from the same data.
fn print_manifest() {
    println!(
        "{} {} — {} associations, {} extensions",
        screenbox_i18n::lookup(
            screenbox_i18n::from_key_name(manifest::APP.short_name_key).expect("short name key")
        ),
        env!("CARGO_PKG_VERSION"),
        manifest::ASSOCIATION_COUNT,
        manifest::EXTENSION_COUNT,
    );
    println!();
    for association in manifest::associations() {
        let display = screenbox_i18n::from_key_name(association.display_name_key)
            .map_or(association.display_name_key, screenbox_i18n::lookup);
        let extensions: Vec<&str> = association
            .file_types
            .iter()
            .map(|(extension, _)| *extension)
            .collect();
        println!(
            "{:<20} {:<10} {:<34} {}",
            association.name,
            format!("{:?}", association.kind).to_lowercase(),
            display,
            extensions.join(" ")
        );
    }
    println!();
    println!("MimeType={};", manifest::mime_types().join(";"));
}
