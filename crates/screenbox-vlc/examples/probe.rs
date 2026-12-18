//! Smoke test for the libvlc bindings: load a runtime, play a fixture, log every event.
//!
//! ```text
//! # with the bundled VLC 3 runtime
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
//!     cargo run -p screenbox-vlc --example probe
//!
//! # with the bundled VLC 4 runtime
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
//!     cargo run -p screenbox-vlc --example probe
//!
//! # 100 create/play/destroy cycles, printing the RSS after each ten
//! cargo run -p screenbox-vlc --example probe -- --cycles 100
//!
//! # the same, stopping each cycle after 2 s instead of playing to the end (the leak gate)
//! cargo run --release -p screenbox-vlc --example probe -- --cycles 100 --seconds 2
//! ```
//!
//! Exit status is 0 only when the event sequence reached `Opening` → `Playing` (and `EndReached`, unless
//! `--seconds` stopped the cycle early). Anything else (no runtime, no fixture, a decoder failure) exits non-zero
//! with a message on stderr, so the example doubles as a gate in `scripts/ci.sh` and in the batch handoff.

use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use screenbox_vlc::handle::{Instance, PlayerEvent};
use screenbox_vlc::loader;

/// Timeout for the whole playback, generously above the fixture's twelve seconds.
const PLAYBACK_TIMEOUT: Duration = Duration::from_secs(30);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = Options {
        cycles: parse_number(&args, "--cycles").unwrap_or(1),
        seconds: parse_number(&args, "--seconds"),
    };

    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("probe failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Command-line options.
struct Options {
    /// How many create/play/destroy cycles to run.
    cycles: u32,
    /// Stop each cycle after this many seconds instead of playing to the end, for the leak gate.
    seconds: Option<u64>,
}

/// Read `--name N` or `--name=N` from the command line.
fn parse_number<T: std::str::FromStr>(args: &[String], name: &str) -> Option<T> {
    let prefix = format!("{name}=");
    for (index, arg) in args.iter().enumerate() {
        let value = if let Some(rest) = arg.strip_prefix(&prefix) {
            Some(rest)
        } else if arg == name {
            args.get(index + 1).map(String::as_str)
        } else {
            None
        };
        if let Some(value) = value
            && let Ok(parsed) = value.parse()
        {
            return Some(parsed);
        }
    }
    None
}

fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let cycles = options.cycles;
    let lib = loader::load()?;
    println!("backend:   {}", lib.backend().label());
    println!("version:   {}", lib.version());
    println!("changeset: {}", lib.changeset());
    println!("library:   {}", lib.library_path().display());
    println!(
        "plugins:   {}",
        lib.plugin_path()
            .map_or_else(|| "<system default>".to_owned(), |p| p.display().to_string())
    );

    let fixture = fixture_path()?;
    println!("fixture:   {}\n", fixture.display());

    for cycle in 1..=cycles {
        let started = Instant::now();
        play_once(lib, &fixture, options.seconds)?;
        if cycles > 1 && (cycle % 10 == 0 || cycle == cycles) {
            println!(
                "cycle {cycle:>3}/{cycles}: ok in {:>6.2}s  rss {} MB",
                started.elapsed().as_secs_f64(),
                resident_mb().map_or_else(|| "?".to_owned(), |mb| format!("{mb:.1}"))
            );
        }
    }

    Ok(())
}

/// One full create → play → destroy cycle.
///
/// `stop_after` bounds the playback for the leak gate: the cycle stops the player after that many seconds instead of
/// waiting for `EndReached`, which is what makes 100 cycles take 200 s rather than 20 min.
fn play_once(
    lib: &'static loader::Libvlc,
    fixture: &std::path::Path,
    stop_after: Option<u64>,
) -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let instance = Instance::new(lib, &dummy_args())?;

    let (sender, receiver) = channel();
    let player = instance.player_with_handler(std::sync::Arc::new(move |event: PlayerEvent| {
        // The channel only carries the events the probe asserts on plus the ones worth logging; a closed receiver
        // means the probe already finished, so the send failure is ignored.
        let _ = sender.send(event);
    }))?;

    let media = instance.media_from_path(fixture)?;
    player.set_media(&media);
    player.play()?;

    let outcome = drive(&receiver, started, stop_after.map(Duration::from_secs));

    // With a stop limit the cycle is *supposed* to end early, and the explicit `stop` is what the leak gate needs to
    // exercise. Without one, `EndReached` must have arrived.
    let result: Result<(), String> = match (outcome, stop_after) {
        (Ok(()), None) => Ok(()),
        (Ok(()), Some(_)) | (Err(_), Some(_)) => player.stop().map_err(|err| err.to_string()),
        (Err(err), None) => Err(err.to_string()),
    };

    // Drop order matters: the player releases its event manager before the instance is released.
    drop(player);
    drop(media);
    drop(instance);

    result.map_err(Into::into)
}

/// Options that keep the probe headless and deterministic.
///
/// `--no-video-title-show` mirrors upstream `PlayerService`; the dummy outputs are what make the probe runnable on a
/// machine with no display and no sound card.
fn dummy_args() -> Vec<String> {
    vec![
        "--no-video-title-show".to_owned(),
        "--vout=dummy".to_owned(),
        "--aout=dummy".to_owned(),
    ]
}

/// Consume events until the media ends, fails, the timeout expires, or `stop_after` elapses.
fn drive(
    receiver: &Receiver<PlayerEvent>,
    started: Instant,
    stop_after: Option<Duration>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut saw_opening = false;
    let mut saw_playing = false;

    loop {
        let elapsed = started.elapsed();
        if elapsed > PLAYBACK_TIMEOUT {
            return Err(format!(
                "timed out after {:.0}s (opening={saw_opening}, playing={saw_playing})",
                elapsed.as_secs_f64()
            )
            .into());
        }
        if let Some(limit) = stop_after
            && elapsed >= limit
        {
            if !(saw_opening && saw_playing) {
                return Err(format!(
                    "stopped at {:.1}s before the anchors (opening={saw_opening}, playing={saw_playing})",
                    elapsed.as_secs_f64()
                )
                .into());
            }
            return Ok(());
        }

        let deadline = stop_after.map_or(PLAYBACK_TIMEOUT, |limit| limit.min(PLAYBACK_TIMEOUT));
        let remaining = deadline.saturating_sub(elapsed).max(Duration::from_millis(50));
        match receiver.recv_timeout(remaining) {
            Ok(event) => {
                log_event(&event, started);
                match event {
                    PlayerEvent::Opening => saw_opening = true,
                    PlayerEvent::Playing => saw_playing = true,
                    PlayerEvent::EndReached => {
                        if !(saw_opening && saw_playing) {
                            return Err(format!(
                                "EndReached before the anchors (opening={saw_opening}, playing={saw_playing})"
                            )
                            .into());
                        }
                        // 3.x emits `Stopped` after `EndReached`; 4.x has no `Ended` state at all. Both are fine.
                        return Ok(());
                    }
                    PlayerEvent::EncounteredError => {
                        return Err("libvlc reported an error (missing decoder or unreadable fixture)".into());
                    }
                    _ => {}
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                // With a stop limit this is expected: loop round, the elapsed check above ends the cycle.
                if stop_after.is_some() {
                    continue;
                }
                return Err(format!(
                    "no event for {:.0}s (opening={saw_opening}, playing={saw_playing})",
                    PLAYBACK_TIMEOUT.as_secs_f64()
                )
                .into());
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err("event channel closed before the media ended".into());
            }
        }
    }
}

/// Print one event with its offset from the start of the cycle.
fn log_event(event: &PlayerEvent, started: Instant) {
    let offset = started.elapsed().as_secs_f64();
    match event {
        PlayerEvent::TimeChanged { time_us } => println!(
            "  {offset:>6.2}s  time      {:>8.2}s",
            *time_us as f64 / 1_000_000.0
        ),
        PlayerEvent::PositionChanged { position } => {
            println!("  {offset:>6.2}s  position  {position:.3}");
        }
        PlayerEvent::LengthChanged { length_us } => {
            println!(
                "  {offset:>6.2}s  length    {:>8.2}s",
                *length_us as f64 / 1_000_000.0
            );
        }
        PlayerEvent::Buffering(value) => println!("  {offset:>6.2}s  buffering {value:.2}"),
        PlayerEvent::VolumeChanged(value) => println!("  {offset:>6.2}s  volume    {value:.2}"),
        PlayerEvent::Vout(count) => println!("  {offset:>6.2}s  vout      {count}"),
        PlayerEvent::EsAdded { kind, id }
        | PlayerEvent::EsDeleted { kind, id }
        | PlayerEvent::EsSelected { kind, id } => {
            println!("  {offset:>6.2}s  {event:?}  kind={kind} id={id:?}");
        }
        other => println!("  {offset:>6.2}s  {other:?}"),
    }
}

/// The generated playback fixture.
///
/// `tests/fixtures/media/` is git-ignored and rebuilt by `scripts/make_fixtures.py`; the example therefore reports a
/// clear error instead of panicking when it has not been generated yet.
fn fixture_path() -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/media/clip-h264-aac.mp4");
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "fixture missing: {} (run scripts/make_fixtures.py)",
            path.display()
        )
        .into())
    }
}

/// Current resident set size in MiB, read from `/proc/self/status`.
///
/// Used by the leak check: 100 create/play/destroy cycles must leave the RSS flat. Returns `None` off Linux.
fn resident_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}
