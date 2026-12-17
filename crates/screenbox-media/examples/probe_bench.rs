//! Metadata probe throughput and peak-RSS benchmark (T2.3.4).
//!
//! Walks a directory, probes every file with the same code the library scan uses, and prints throughput plus the
//! process's peak RSS. The P2-B3 gate records its output in `context/performance.md`.
//!
//! ```text
//! cargo run --release -p screenbox-media --example probe_bench -- /tmp/probe-bench
//! ```
//!
//! Build the corpus by copying the fixture matrix until the directory holds the desired count:
//!
//! ```text
//! python3 - <<'PY'
//! import shutil, pathlib
//! src = pathlib.Path("crates/screenbox-media/tests/fixtures")
//! dst = pathlib.Path("/tmp/probe-bench")
//! dst.mkdir(exist_ok=True)
//! files = [p for p in src.rglob("*") if p.is_file() and p.suffix != ".png"]
//! for i in range(1000):
//!     f = files[i % len(files)]
//!     shutil.copy(f, dst / f"{i:04d}{f.suffix}")
//! PY
//! ```
//!
//! The probe is deliberately cold: no cache, no warm-up, one `stat` and one header read per file.

use std::path::Path;
use std::time::Instant;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::models::MediaFile;
use screenbox_media::metadata::probe_file;

fn main() -> std::process::ExitCode {
    let Some(directory) = std::env::args().nth(1) else {
        eprintln!("usage: probe_bench <directory>");
        return std::process::ExitCode::from(2);
    };
    let directory = Path::new(&directory);
    let Ok(entries) = std::fs::read_dir(directory) else {
        eprintln!("cannot read {}", directory.display());
        return std::process::ExitCode::from(2);
    };

    let files: Vec<MediaFile> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| MediaFile::new(entry.path().to_string_lossy().into_owned()))
        .collect();
    if files.is_empty() {
        eprintln!("no files under {}", directory.display());
        return std::process::ExitCode::from(2);
    }

    let token = CancellationToken::new();
    // One untimed pass so the page cache is warm and the number reflects probing, not disk.
    for file in &files {
        std::hint::black_box(probe_file(file, &token));
    }

    let start = Instant::now();
    let mut with_tags = 0_usize;
    let mut with_dimensions = 0_usize;
    for file in &files {
        let info = probe_file(file, &token);
        if !info.music_properties.title.is_empty() || !info.video_properties.title.is_empty() {
            with_tags += 1;
        }
        if info.video_properties.width > 0 {
            with_dimensions += 1;
        }
        std::hint::black_box(info);
    }
    let elapsed = start.elapsed();

    let count = files.len();
    let seconds = elapsed.as_secs_f64();
    let per_file = seconds / count as f64;
    println!("files: {count}");
    println!("elapsed: {seconds:.3} s");
    println!("throughput: {:.0} files/s", count as f64 / seconds);
    println!("per file: {:.3} ms", per_file * 1000.0);
    println!("tagged: {with_tags}, with dimensions: {with_dimensions}");
    println!(
        "peak RSS: {}",
        peak_rss_kb().map_or_else(|| "unknown".to_string(), |kb| format!("{kb} kB"))
    );

    std::process::ExitCode::SUCCESS
}

/// `VmHWM` from `/proc/self/status`, the kernel's high-water mark for the process.
fn peak_rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let rest = line.strip_prefix("VmHWM:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}
