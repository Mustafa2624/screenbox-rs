//! Library cache load throughput and peak-RSS benchmark (T3.2.4).
//!
//! Fills a real `screenbox.db` with `--records` music rows through the same `SaveMusicCacheAsync` path the
//! library scan uses, then times `LoadLibraryCacheAsync` on a fresh connection (cold) and again on the same
//! process (warm). Prints throughput and the process's peak RSS for `context/performance.md`.
//!
//! ```text
//! cargo run --release -p screenbox-db --example cache_bench -- 10000
//! cargo run --release -p screenbox-db --example cache_bench -- 10000 /tmp/cache-bench
//! ```
//!
//! The second argument is optional: without it the example builds its database under
//! `std::env::temp_dir()/screenbox-cache-bench-<pid>` and removes it afterwards, so a run leaves nothing behind.

use std::path::PathBuf;
use std::time::Instant;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::models::MusicCacheRecordDto;
use screenbox_core::services::DatabaseService;
use screenbox_core::time::{DateTimeOffset, TimeSpan};
use screenbox_db::SqliteDatabase;

fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args().skip(1);
    let Some(count) = arguments.next().and_then(|value| value.parse::<usize>().ok()) else {
        eprintln!("usage: cache_bench <records> [database-folder]");
        return std::process::ExitCode::from(2);
    };
    let (folder, remove_after) = match arguments.next() {
        Some(folder) => (PathBuf::from(folder), false),
        None => (
            std::env::temp_dir().join(format!("screenbox-cache-bench-{}", std::process::id())),
            true,
        ),
    };
    if remove_after {
        let _ = std::fs::remove_dir_all(&folder);
    }

    let database = SqliteDatabase::new(&folder);
    database.initialize().expect("initialize database");

    // One folder per 1,000 rows, the shape a real library has (a few folders, many files).
    let folders: Vec<String> = (0..count.div_ceil(1_000).max(1))
        .map(|index| format!("/music/library-{index}"))
        .collect();
    let records: Vec<MusicCacheRecordDto> = (0..count)
        .map(|index| MusicCacheRecordDto {
            path: format!("/music/library-{}/track_{index:06}.flac", index / 1_000),
            title: format!("Track {index}"),
            date_added: DateTimeOffset::from_ymd_hms(2024, 1, 1, 0, 0, 0, 0).expect("valid date"),
            duration: TimeSpan::from_millis(180_000 + (index as i64 % 60_000)),
            year: 2000 + (index % 25) as u32,
            artist: format!("Artist {}", index % 500),
            album: format!("Album {}", index % 2_000),
            album_artist: format!("Artist {}", index % 500),
            composers: String::new(),
            genre: ["Rock", "Jazz", "Synthpop", "Classical"][index % 4].to_owned(),
            track_number: (index % 20) as u32 + 1,
            bitrate: 960_000,
        })
        .collect();

    let save_start = Instant::now();
    database
        .save_music_cache(&folders, &records)
        .expect("save music cache");
    let save_elapsed = save_start.elapsed();

    // Cold: a new connection, so no page cache from the write is reused for the read path.
    let cold_start = Instant::now();
    let cold = database
        .load_library_cache(MediaPlaybackType::Music)
        .expect("cold load");
    let cold_elapsed = cold_start.elapsed();

    let warm_start = Instant::now();
    let warm = database
        .load_library_cache(MediaPlaybackType::Music)
        .expect("warm load");
    let warm_elapsed = warm_start.elapsed();

    assert_eq!(cold.records.len(), count, "cold load returned every row");
    assert_eq!(warm.records.len(), count, "warm load returned every row");
    assert_eq!(cold.folder_paths, folders);
    std::hint::black_box((&cold, &warm));

    println!("records: {count}");
    println!("folders: {}", folders.len());
    println!(
        "save: {:.1} ms ({:.0} rows/s)",
        save_elapsed.as_secs_f64() * 1000.0,
        count as f64 / save_elapsed.as_secs_f64()
    );
    println!(
        "cold load: {:.1} ms ({:.0} rows/s)",
        cold_elapsed.as_secs_f64() * 1000.0,
        count as f64 / cold_elapsed.as_secs_f64()
    );
    println!(
        "warm load: {:.1} ms ({:.0} rows/s)",
        warm_elapsed.as_secs_f64() * 1000.0,
        count as f64 / warm_elapsed.as_secs_f64()
    );
    println!(
        "peak RSS: {}",
        peak_rss_kb().map_or_else(|| "unknown".to_string(), |kb| format!("{kb} kB"))
    );

    if remove_after {
        let _ = std::fs::remove_dir_all(&folder);
    }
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
