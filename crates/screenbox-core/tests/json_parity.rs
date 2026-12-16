//! Golden-JSON parity tests for the models that cross a JSON boundary.
//!
//! The contract is `System.Text.Json`'s default for `CoreJsonContext`: PascalCase property names, every
//! property written, enums as member names, `TimeSpan` in the `"c"` format and `DateTimeOffset` as ISO 8601.
//! The fixtures in `tests/fixtures/json/` are the payloads upstream's own `JsonSerializationTests` and
//! `LegacyMigrationTests` build, so a legacy `Playlists/*.json` file produced by the Windows app must import
//! unchanged and one written here must be readable by it.
//!
//! These fixtures live under `crates/` on purpose: the repository-root `tests/fixtures/` is git-ignored
//! because `scripts/make_fixtures.py` regenerates it, and a JSON contract that only exists on the machine that
//! generated it is not a contract.

use screenbox_core::enums::{MediaPlaybackType, RecentItemKind};
use screenbox_core::models::{PlaylistRecordDto, RawMediaRecordDto, RecentEntryDto};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/json")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The playlist from upstream `JsonSerializationTests.PlaylistRecordDto_SerializationAndDeserialization…`.
fn synthwave_playlist() -> PlaylistRecordDto {
    let mut item = RawMediaRecordDto {
        path: r"C:\Music\Synth\track1.flac".to_string(),
        title: "Midnight City".to_string(),
        media_type: MediaPlaybackType::Music,
        duration: TimeSpan::from_minutes(4),
        artist: "M83".to_string(),
        album: "Hurry Up, We're Dreaming".to_string(),
        track_number: 1,
        bitrate: 960_000,
        ..RawMediaRecordDto::default()
    };
    // Upstream leaves `DateAdded` at its default; be explicit so the intent survives a refactor.
    item.date_added = DateTimeOffset::MIN;

    PlaylistRecordDto {
        id: "pl_json_test_01".to_string(),
        display_name: "Synthwave Beats".to_string(),
        last_updated: DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 0).expect("valid date"),
        items: vec![item],
    }
}

#[test]
fn playlist_fixture_matches_the_upstream_payload() {
    let parsed: PlaylistRecordDto =
        serde_json::from_str(&fixture("playlist-record.json")).expect("parse fixture");
    assert_eq!(parsed, synthwave_playlist());
}

#[test]
fn playlist_serializes_with_exact_pascal_case_keys_and_value_formats() {
    let value = serde_json::to_value(synthwave_playlist()).expect("serialize");
    let object = value.as_object().expect("object");

    // Property names are the C# names; `to_value` sorts its map, so declaration order is checked on `to_string`.
    let text = serde_json::to_string(&synthwave_playlist()).expect("serialize");
    let positions: Vec<usize> = ["\"Id\"", "\"DisplayName\"", "\"LastUpdated\"", "\"Items\""]
        .iter()
        .map(|key| {
            text.find(key)
                .unwrap_or_else(|| panic!("{key} missing from {text}"))
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "properties are written in declaration order: {text}"
    );
    assert_eq!(object.len(), 4);

    assert_eq!(value["Id"], serde_json::json!("pl_json_test_01"));
    assert_eq!(value["DisplayName"], serde_json::json!("Synthwave Beats"));
    // `System.Text.Json` writes the offset, and trims the trailing fractional zeroes of a whole second.
    assert_eq!(
        value["LastUpdated"],
        serde_json::json!("2025-06-15T12:00:00+00:00")
    );

    let item = &value["Items"][0];
    assert_eq!(item["Path"], serde_json::json!(r"C:\Music\Synth\track1.flac"));
    assert_eq!(
        item["MediaType"],
        serde_json::json!("Music"),
        "enums are member names"
    );
    assert_eq!(
        item["Duration"],
        serde_json::json!("00:04:00"),
        "TimeSpan uses the \"c\" format"
    );
    assert_eq!(item["DateAdded"], serde_json::json!("0001-01-01T00:00:00+00:00"));
    assert_eq!(item["Bitrate"], serde_json::json!(960_000));
    assert_eq!(item["TrackNumber"], serde_json::json!(1));
}

#[test]
fn every_raw_media_property_is_written_even_at_its_default() {
    let value = serde_json::to_value(RawMediaRecordDto::default()).expect("serialize");
    let object = value.as_object().expect("object");
    assert_eq!(
        object.len(),
        19,
        "all 19 properties are written, like System.Text.Json does: {object:?}"
    );
    // The fields a music-only reader might be tempted to skip.
    assert_eq!(value["Subtitle"], serde_json::json!(""));
    assert_eq!(value["VideoBitrate"], serde_json::json!(0));
    assert_eq!(value["MediaType"], serde_json::json!("Unknown"));
}

#[test]
fn all_properties_fixture_round_trips() {
    let parsed: RawMediaRecordDto =
        serde_json::from_str(&fixture("raw-media-record-all-properties.json")).expect("parse fixture");
    assert_eq!(parsed.path, r"C:\Videos\demo.mp4");
    assert_eq!(parsed.media_type, MediaPlaybackType::Video);
    assert_eq!(parsed.duration, TimeSpan::from_minutes(10));
    assert_eq!(
        parsed.date_added,
        DateTimeOffset::from_ymd_hms(2024, 3, 1, 8, 30, 0, 0).expect("valid")
    );
    assert_eq!(parsed.width, 3840);
    assert_eq!(parsed.height, 2160);
    assert_eq!(parsed.video_bitrate, 15_000_000);
    assert_eq!(parsed.composers, "Composer C");
    assert_eq!(parsed.album_artist, "Studio B");

    let again: RawMediaRecordDto =
        serde_json::from_str(&serde_json::to_string(&parsed).expect("serialize")).expect("reparse");
    assert_eq!(again, parsed);
}

#[test]
fn legacy_playlist_fixture_imports_with_unknown_media_types() {
    // Upstream's `LegacyMigrationTests` writes playlists whose items only set `Path` and `Title`, so every
    // other column is its default and `MediaType` is `Unknown` (written as the member name).
    let playlist: PlaylistRecordDto =
        serde_json::from_str(&fixture("legacy-playlist.json")).expect("parse fixture");
    assert_eq!(playlist.id, "legacy_pl_123");
    assert_eq!(playlist.display_name, "Classic Rock");
    assert_eq!(playlist.items.len(), 2);
    assert_eq!(playlist.items[0].path, r"C:\Music\Rock\stairway.flac");
    assert_eq!(playlist.items[0].title, "Stairway to Heaven");
    assert_eq!(playlist.items[0].media_type, MediaPlaybackType::Unknown);
    assert_eq!(playlist.items[1].path, r"C:\Music\Rock\hotel_california.flac");
}

#[test]
fn fractional_seconds_and_non_utc_offsets_survive_a_round_trip() {
    let record: RawMediaRecordDto =
        serde_json::from_str(&fixture("raw-media-record-fractional.json")).expect("parse fixture");
    // The same instant as 2021-11-30T18:29:59.1234567Z, still written with its +05:30 offset.
    assert_eq!(record.date_added.offset_minutes(), 330);
    assert_eq!(
        record.date_added.to_iso8601(),
        "2021-11-30T23:59:59.1234567+05:30"
    );
    assert_eq!(
        record.date_added,
        DateTimeOffset::from_ymd_hms(2021, 11, 30, 18, 29, 59, 1_234_567).expect("valid")
    );
    assert_eq!(record.duration, TimeSpan::from_millis(1_500));

    // Re-serializing reproduces the fixture byte for byte: seven fraction digits, offset preserved.
    let text = serde_json::to_string(&record).expect("serialize");
    let value: serde_json::Value = serde_json::from_str(&text).expect("reparse");
    assert_eq!(
        value["DateAdded"],
        serde_json::json!("2021-11-30T23:59:59.1234567+05:30")
    );
    assert_eq!(value["Duration"], serde_json::json!("00:00:01.5000000"));
}

#[test]
fn missing_properties_deserialize_to_defaults_like_system_text_json() {
    // A hand-written or older playlist may omit everything but the path.
    let record: RawMediaRecordDto =
        serde_json::from_str(r#"{"Path":"C:\\Music\\a.flac","Title":"A"}"#).expect("parse sparse record");
    assert_eq!(record.path, r"C:\Music\a.flac");
    assert_eq!(record.title, "A");
    assert_eq!(record.media_type, MediaPlaybackType::Unknown);
    assert_eq!(record.duration, TimeSpan::ZERO);
    assert_eq!(record.date_added, DateTimeOffset::MIN);
    assert_eq!(record.bitrate, 0);

    let playlist: PlaylistRecordDto = serde_json::from_str(r#"{"Id":"x"}"#).expect("parse sparse playlist");
    assert_eq!(playlist.id, "x");
    assert_eq!(playlist.display_name, "");
    assert!(playlist.items.is_empty());
}

#[test]
fn enums_accept_their_integer_form_on_read() {
    // `JsonStringEnumConverter` accepts numbers too, and older files may carry them.
    let record: RawMediaRecordDto =
        serde_json::from_str(r#"{"Path":"p","Title":"t","MediaType":1}"#).expect("parse integer enum");
    assert_eq!(record.media_type, MediaPlaybackType::Music);

    let bad = serde_json::from_str::<RawMediaRecordDto>(r#"{"Path":"p","Title":"t","MediaType":9}"#);
    assert!(
        bad.is_err(),
        "an out-of-range integer is rejected rather than clamped"
    );
}

#[test]
fn recent_entry_keeps_null_subtitle_and_token_and_nests_the_media_record() {
    // `recent_entries` is not JSON in upstream, but the shape is what the recent coordinator exchanges and the
    // nullable columns are the part that is easy to get wrong.
    let entry = RecentEntryDto {
        id: "0|https://example.com/SavedTrack.mp3".to_string(),
        kind: RecentItemKind::SingleMedia,
        source_id: "https://example.com/SavedTrack.mp3".to_string(),
        title: "SavedTrack".to_string(),
        subtitle: None,
        token: None,
        last_played: DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 0).expect("valid"),
        media_record: Some(RawMediaRecordDto {
            path: "https://example.com/SavedTrack.mp3".to_string(),
            title: "SavedTrack".to_string(),
            ..RawMediaRecordDto::default()
        }),
    };

    let value = serde_json::to_value(&entry).expect("serialize");
    assert_eq!(value["Kind"], serde_json::json!("SingleMedia"));
    assert_eq!(
        value["Subtitle"],
        serde_json::Value::Null,
        "nulls are written, not omitted"
    );
    assert_eq!(value["Token"], serde_json::Value::Null);
    assert_eq!(
        value["MediaRecord"]["Path"],
        serde_json::json!("https://example.com/SavedTrack.mp3")
    );
    assert_eq!(
        value["LastPlayed"],
        serde_json::json!("2025-06-15T12:00:00+00:00")
    );

    let round_trip: RecentEntryDto = serde_json::from_value(value).expect("reparse");
    assert_eq!(round_trip, entry);
}
