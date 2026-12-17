//! Command-line parsing for the application binary.
//!
//! Hand-rolled on purpose: the argument surface is tiny, and keeping it dependency-free means `--help` works even if
//! the UI stack fails to initialise (useful when diagnosing a broken GPU/driver on a user's machine).

/// Parsed command-line arguments.
#[derive(Debug, Default, Clone)]
pub struct Args {
    /// Print usage and exit.
    pub help: bool,
    /// Print version and exit.
    pub version: bool,
    /// Print the resolved data/config/cache directories and exit.
    pub print_dirs: bool,
    /// Print the file-type associations extracted from the manifest and exit.
    pub print_manifest: bool,
    /// Build the runtime services, run the lifecycle startup/shutdown and exit (headless check).
    pub services_check: bool,
    /// Paths/URIs to open on startup (file association activation).
    pub open: Vec<String>,
    /// Window geometry as `WxH` or `WxH+X+Y`.
    pub geometry: Option<Geometry>,
    /// Prefix every log line with a machine-readable marker level.
    pub trace_markers: bool,
    /// Disable animations; set by E2E runs for deterministic screenshots.
    pub test_fast_animations: bool,
    /// Enable E2E mode (markers, screenshot hooks, deterministic ids).
    pub test_mode: bool,
    /// Override the XDG data directory (tests use a temp dir).
    pub data_dir: Option<std::path::PathBuf>,
    /// Override the XDG config directory.
    pub config_dir: Option<std::path::PathBuf>,
    /// Override the XDG cache directory.
    pub cache_dir: Option<std::path::PathBuf>,
    /// Exit automatically after N milliseconds (harness convenience).
    pub exit_after_ms: Option<u64>,
}

/// Parsed window geometry, e.g. `1280x720+60+60`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    /// Client area width in logical pixels.
    pub width: u32,
    /// Client area height in logical pixels.
    pub height: u32,
    /// Optional X offset.
    pub x: Option<i32>,
    /// Optional Y offset.
    pub y: Option<i32>,
}

impl Geometry {
    /// Parse `WxH` or `WxH+X+Y` (offsets may be negative).
    pub fn parse(text: &str) -> Result<Self, String> {
        let (size, pos) = match text.split_once('+') {
            Some((size, pos)) => (size, Some(pos)),
            None => (text, None),
        };
        let (w, h) = size
            .split_once(['x', 'X'])
            .ok_or_else(|| format!("geometry {text:?} must look like WxH or WxH+X+Y"))?;
        let width = w.parse::<u32>().map_err(|_| format!("bad width in {text:?}"))?;
        let height = h.parse::<u32>().map_err(|_| format!("bad height in {text:?}"))?;
        if width == 0 || height == 0 {
            return Err(format!("geometry {text:?} has a zero dimension"));
        }
        let (x, y) = match pos {
            Some(pos) => {
                let (x, y) = pos
                    .split_once('+')
                    .ok_or_else(|| format!("geometry {text:?} needs both X and Y offsets"))?;
                (
                    Some(x.parse::<i32>().map_err(|_| format!("bad X in {text:?}"))?),
                    Some(y.parse::<i32>().map_err(|_| format!("bad Y in {text:?}"))?),
                )
            }
            None => (None, None),
        };
        Ok(Self { width, height, x, y })
    }
}

impl Args {
    /// Usage text shown by `--help` and on a parse error.
    pub const USAGE: &'static str = "\
Usage: screenbox [OPTIONS] [FILE_OR_URI...]

Options:
  --geometry WxH[+X+Y]   Initial window size and position (e.g. 1280x720+60+60)
  --data-dir PATH        Override XDG data directory (tests)
  --config-dir PATH      Override XDG config directory (tests)
  --cache-dir PATH       Override XDG cache directory (tests)
  --test-mode            Enable E2E hooks: SBX_E2E markers, deterministic behaviour
  --test-fast-animations Disable animations (implies --test-mode)
  --trace-markers        Prefix log lines with markers suitable for the bench harness
  --exit-after MS        Quit automatically after MS milliseconds
  --print-dirs           Print resolved directories and exit
  --print-manifest       Print file-type associations and MIME types, then exit
  --services-check       Run the headless runtime services/lifecycle check and exit
  -h, --help             Show this help
  -V, --version          Show version

The trailing positional arguments are files or URIs to open, mirroring the desktop
file-association activation upstream gets from the Windows manifest.";

    /// Parse arguments, returning a human-readable error for bad input.
    pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Result<Self, String> {
        let mut args = Self::default();
        let mut iter = argv.into_iter();
        let mut positional_only = false;

        while let Some(arg) = iter.next() {
            if positional_only {
                args.open.push(arg);
                continue;
            }
            match arg.as_str() {
                "--" => positional_only = true,
                "-h" | "--help" => args.help = true,
                "-V" | "--version" => args.version = true,
                "--print-dirs" => args.print_dirs = true,
                "--print-manifest" => args.print_manifest = true,
                "--services-check" => args.services_check = true,
                "--test-mode" => args.test_mode = true,
                "--trace-markers" => args.trace_markers = true,
                "--test-fast-animations" => {
                    args.test_fast_animations = true;
                    args.test_mode = true;
                }
                "--geometry" => {
                    let value = iter.next().ok_or("--geometry needs a value")?;
                    args.geometry = Some(Geometry::parse(&value)?);
                }
                "--data-dir" => args.data_dir = Some(iter.next().ok_or("--data-dir needs a value")?.into()),
                "--config-dir" => {
                    args.config_dir = Some(iter.next().ok_or("--config-dir needs a value")?.into())
                }
                "--cache-dir" => {
                    args.cache_dir = Some(iter.next().ok_or("--cache-dir needs a value")?.into())
                }
                "--exit-after" => {
                    let value = iter.next().ok_or("--exit-after needs a value")?;
                    args.exit_after_ms = Some(
                        value
                            .parse()
                            .map_err(|_| format!("--exit-after needs a number, got {value:?}"))?,
                    );
                }
                other if other.starts_with("--") => {
                    // Support --flag=value for the options that take one.
                    match other.split_once('=') {
                        Some((flag, value)) => {
                            Self::apply_value(&mut args, flag, value)?;
                        }
                        None => return Err(format!("unknown option {other:?}")),
                    }
                }
                other if other.starts_with('-') && other.len() > 1 => {
                    return Err(format!("unknown option {other:?}"));
                }
                file => args.open.push(file.to_string()),
            }
        }
        Ok(args)
    }

    /// Apply a `--flag=value` pair to `args`.
    fn apply_value(args: &mut Self, flag: &str, value: &str) -> Result<(), String> {
        match flag {
            "--geometry" => args.geometry = Some(Geometry::parse(value)?),
            "--data-dir" => args.data_dir = Some(value.into()),
            "--config-dir" => args.config_dir = Some(value.into()),
            "--cache-dir" => args.cache_dir = Some(value.into()),
            "--exit-after" => {
                args.exit_after_ms = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--exit-after needs a number, got {value:?}"))?,
                );
            }
            other => return Err(format!("unknown option {other:?}")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        Args::parse(args.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn defaults_are_empty() {
        let args = parse(&[]).expect("empty args parse");
        assert!(!args.test_mode);
        assert_eq!(args.geometry, None);
        assert!(args.open.is_empty());
    }

    #[test]
    fn geometry_variants() {
        assert_eq!(
            Geometry::parse("1280x720").unwrap(),
            Geometry {
                width: 1280,
                height: 720,
                x: None,
                y: None
            }
        );
        assert_eq!(
            Geometry::parse("1000x640+60+60").unwrap(),
            Geometry {
                width: 1000,
                height: 640,
                x: Some(60),
                y: Some(60)
            }
        );
        assert_eq!(
            Geometry::parse("800x600+0+0").unwrap(),
            Geometry {
                width: 800,
                height: 600,
                x: Some(0),
                y: Some(0)
            }
        );
        assert!(Geometry::parse("1280").is_err());
        assert!(Geometry::parse("0x720").is_err());
        assert!(Geometry::parse("1280x720+1").is_err());
    }

    #[test]
    fn test_fast_animations_implies_test_mode() {
        let args = parse(&["--test-fast-animations"]).unwrap();
        assert!(args.test_mode);
        assert!(args.test_fast_animations);
    }

    #[test]
    fn positional_files_are_collected() {
        let args = parse(&["/tmp/a.mp4", "https://example.com/b.mkv"]).unwrap();
        assert_eq!(args.open, vec!["/tmp/a.mp4", "https://example.com/b.mkv"]);
    }

    #[test]
    fn double_dash_stops_option_parsing() {
        let args = parse(&["--", "--not-an-option.mp4"]).unwrap();
        assert_eq!(args.open, vec!["--not-an-option.mp4"]);
    }

    #[test]
    fn unknown_option_is_an_error() {
        assert!(parse(&["--nope"]).is_err());
        assert!(parse(&["-z"]).is_err());
    }

    #[test]
    fn equals_form_is_accepted() {
        let args = parse(&["--geometry=1280x720+60+60"]).unwrap();
        assert_eq!(args.geometry.unwrap().width, 1280);
        let args = parse(&["--exit-after=1500"]).unwrap();
        assert_eq!(args.exit_after_ms, Some(1500));
    }

    #[test]
    fn missing_value_is_an_error() {
        assert!(parse(&["--geometry"]).is_err());
        assert!(parse(&["--exit-after"]).is_err());
    }

    #[test]
    fn services_check_flag_parses() {
        assert!(!parse(&[]).unwrap().services_check);
        assert!(parse(&["--services-check"]).unwrap().services_check);
    }
}
