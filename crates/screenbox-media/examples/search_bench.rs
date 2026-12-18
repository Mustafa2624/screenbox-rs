//! Search throughput benchmark (P3-B5 gate: 50k songs, < 16 ms per query).
//!
//! Builds a synthetic 50,000-song library in memory with realistic names (a shuffle of a small set of words so
//! matches are scattered), plus smaller video/artist/album/playlist sets, then times `search_local_library` and
//! `get_suggestions` over a set of queries. Reports p50/p95 per query and allocation-free facts.
//!
//! ```text
//! cargo run --release -p screenbox-media --example search_bench
//! ```
//!
//! The benchmark shapes mirror `context/performance.md` §1 ("Search 50k songs < 16 ms") and §4's note that the
//! scan path must not allocate per item.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use screenbox_core::models::library::{MusicLibrary, Named, VideosLibrary};
use screenbox_media::search::{get_suggestions, search_local_library};

#[derive(Debug)]
struct Item {
    name: String,
}

impl Item {
    fn new(name: String) -> Arc<Self> {
        Arc::new(Self { name })
    }
}

impl Named for Item {
    fn name(&self) -> &str {
        &self.name
    }
}

const SONG_COUNT: usize = 50_000;
const VIDEO_COUNT: usize = 2_000;
const ARTIST_COUNT: usize = 1_000;
const ALBUM_COUNT: usize = 3_000;

/// Deterministic xorshift so the corpus is identical across runs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a, T>(&mut self, values: &'a [T]) -> &'a T {
        &values[(self.next() % values.len() as u64) as usize]
    }
}

fn build_names(count: usize, rng: &mut Rng, prefix: &str) -> Vec<Arc<Item>> {
    let adjectives = [
        "Midnight",
        "Golden",
        "Silent",
        "Broken",
        "Electric",
        "Crimson",
        "Paper",
        "Velvet",
        "Neon",
        "Distant",
        "Hollow",
        "Lucid",
        "Northern",
        "Amber",
        "Wandering",
    ];
    let nouns = [
        "City", "Rivers", "Dreams", "Echo", "Waves", "Garden", "Highway", "Mirage", "Symphony", "Horizon",
        "Machine", "Paradise", "Lanterns", "Tide", "Fire",
    ];
    let words = [
        "love", "night", "sky", "rain", "heart", "road", "song", "sun", "ocean", "fire", "stone", "glass",
        "light", "shadow", "memory",
    ];
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let name = format!(
            "{} {} — {} {} {} ({})",
            rng.pick(&adjectives),
            rng.pick(&nouns),
            rng.pick(&words),
            rng.pick(&words),
            rng.pick(&words),
            if prefix.is_empty() {
                format!("{index}")
            } else {
                format!("{prefix} {index}")
            },
        );
        items.push(Item::new(name));
    }
    items
}

fn main() {
    let mut rng = Rng(0x5eed_1234_abcd_ef01);
    let songs = build_names(SONG_COUNT, &mut rng, "");
    let videos = build_names(VIDEO_COUNT, &mut rng, "");
    let artist_items = build_names(ARTIST_COUNT, &mut rng, "artist");
    let album_items = build_names(ALBUM_COUNT, &mut rng, "album");
    let playlist_items = build_names(500, &mut rng, "playlist");

    let mut artists = BTreeMap::new();
    for (index, item) in artist_items.into_iter().enumerate() {
        artists.insert(format!("artist-{index}"), item);
    }
    let mut albums = BTreeMap::new();
    for (index, item) in album_items.into_iter().enumerate() {
        albums.insert(format!("album-{index}"), item);
    }

    // The same library shape the service will search (P5-B3 passes the real views' snapshots).
    let music_songs: Vec<Arc<Item>> = songs.clone();
    let artists_for_music = artists.clone();
    let albums_for_music = albums.clone();
    let music = MusicLibrary::new(
        music_songs,
        albums_for_music,
        artists_for_music,
        Vec::new(),
        Item::new("unknown album".into()),
        Item::new("unknown artist".into()),
    );
    let videos_library = VideosLibrary::new(videos);
    let playlists = playlist_items;
    let _ = &songs;

    let queries = [
        "midnight",
        "MIDNIGHT",
        "night",
        "golden city",
        "zzz-no-match",
        "electric",
        "ocean",
        "memory",
        "a",
    ];

    // Correctness sanity: the 50k library really is visible to the search.
    let total_matches = queries
        .iter()
        .filter(|query| {
            !search_local_library(
                query,
                music.songs(),
                videos_library.videos(),
                music.artists(),
                music.albums(),
                &playlists,
            )
            .songs
            .is_empty()
        })
        .count();
    assert!(total_matches > 0, "corpus matched nothing");

    println!("songs: {}", music.songs().len());
    println!("videos: {}", videos_library.videos().len());
    println!(
        "artists: {}, albums: {}, playlists: {}",
        artists.len(),
        albums.len(),
        playlists.len()
    );

    // One warm-up pass over every query so the first measurement is not the allocator's cold start.
    for query in &queries {
        std::hint::black_box(search_local_library(
            query,
            music.songs(),
            videos_library.videos(),
            music.artists(),
            music.albums(),
            &playlists,
        ));
        std::hint::black_box(get_suggestions(
            query,
            music.songs(),
            videos_library.videos(),
            music.artists(),
            music.albums(),
            &playlists,
        ));
    }

    let iterations = 200;
    let mut search_times = Vec::with_capacity(iterations);
    let mut suggestion_times = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        for query in &queries {
            let start = Instant::now();
            std::hint::black_box(search_local_library(
                query,
                music.songs(),
                videos_library.videos(),
                music.artists(),
                music.albums(),
                &playlists,
            ));
            search_times.push(start.elapsed().as_secs_f64() * 1000.0);

            let start = Instant::now();
            std::hint::black_box(get_suggestions(
                query,
                music.songs(),
                videos_library.videos(),
                music.artists(),
                music.albums(),
                &playlists,
            ));
            suggestion_times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    search_times.sort_by(|a, b| a.total_cmp(b));
    suggestion_times.sort_by(|a, b| a.total_cmp(b));

    let p50 = |values: &[f64]| values[values.len() / 2];
    let p95 = |values: &[f64]| values[values.len() * 95 / 100];
    println!(
        "search_local_library: p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms ({} runs)",
        p50(&search_times),
        p95(&search_times),
        search_times[search_times.len() - 1],
        search_times.len()
    );
    println!(
        "get_suggestions:      p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms ({} runs)",
        p50(&suggestion_times),
        p95(&suggestion_times),
        suggestion_times[suggestion_times.len() - 1],
        suggestion_times.len()
    );

    if let Some(kb) = peak_rss_kb() {
        println!("peak RSS: {kb} kB");
    }

    // A non-ASCII query takes the per-name char buffer path; report it separately so the ASCII number above is
    // not the only one on record.
    let unicode_queries = ["über", "café", "タワー"];
    let unicode_songs = build_unicode_names(SONG_COUNT);
    let mut unicode_times = Vec::with_capacity(unicode_queries.len() * iterations);
    for _ in 0..iterations {
        for query in &unicode_queries {
            let start = Instant::now();
            std::hint::black_box(search_local_library(
                query,
                &unicode_songs,
                &[] as &[Arc<Item>],
                &BTreeMap::<String, Arc<Item>>::new(),
                &BTreeMap::<String, Arc<Item>>::new(),
                &[] as &[Arc<Item>],
            ));
            unicode_times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    unicode_times.sort_by(|a, b| a.total_cmp(b));
    println!(
        "non-ASCII query over 50k names: p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms ({} runs)",
        p50(&unicode_times),
        p95(&unicode_times),
        unicode_times[unicode_times.len() - 1],
        unicode_times.len()
    );
}

/// 50k names that are not ASCII, so the non-ASCII query path is measured on a realistic corpus.
fn build_unicode_names(count: usize) -> Vec<Arc<Item>> {
    let adjectives = ["Über", "Café", "Étoile", "東京", "München", "Sølv", "Rêve"];
    let nouns = ["Alles", "del Mar", "タワー", "Nacht", "Straße", "Été"];
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        items.push(Item::new(format!(
            "{} {} {} ({index})",
            adjectives[index % adjectives.len()],
            nouns[(index / adjectives.len()) % nouns.len()],
            nouns[(index / 7) % nouns.len()],
        )));
    }
    items
}

/// `VmHWM` from `/proc/self/status`, the kernel's high-water mark for the process.
fn peak_rss_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let rest = line.strip_prefix("VmHWM:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}
