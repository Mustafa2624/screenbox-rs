//! Screenbox for Linux — application entry point.
//!
//! Composition root: parses arguments, sets up logging, resolves the data/config/cache directories, then hands control
//! to the UI shell. See `PLAN.md` for the startup order this must eventually follow.
//!
//! At this stage (P0-B4) the shell is a *probe window*: it exists so the end-to-end harness has a real, drivable
//! application to launch, inject input into, screenshot and measure. It emits the `SBX_E2E` log markers that the E2E
//! runner waits for, and it will be replaced by the real shell in P7-B1.

#![forbid(unsafe_code)]

mod cli;
mod e2e;
mod probe;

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
    e2e::init_logging(&args);

    let dirs = e2e::Dirs::resolve(&args);
    if args.print_dirs {
        println!("{dirs}");
        return std::process::ExitCode::SUCCESS;
    }

    if let Err(err) = dirs.prepare() {
        eprintln!("screenbox: cannot create data directories: {err}");
        return std::process::ExitCode::FAILURE;
    }

    e2e::marker(
        "startup",
        &[
            ("version", env!("CARGO_PKG_VERSION")),
            ("dirs", &dirs.to_string()),
            ("db", &dirs.database().display().to_string()),
            ("logs", &dirs.logs().display().to_string()),
        ],
    );

    match probe::run(&args, &dirs) {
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
