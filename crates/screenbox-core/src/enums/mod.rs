//! Enumerations ported from `Screenbox.Core/Enums/`.
//!
//! Every enum keeps its C# numeric value, because two boundaries depend on it:
//!
//! - **SQLite columns** store enums as integers (`media_records.media_type`, `recent_entries.kind`), so
//!   [`MediaPlaybackType::as_i32`] and [`RecentItemKind::as_i32`] are the persisted values, verified against the
//!   `(int)` casts in `Screenbox.Core/Services/DatabaseService*.cs`.
//! - **Settings storage** stores enums as integers too (`SettingsContextBase.Set<TEnum>` casts to `int`).
//!
//! JSON is a separate story: `MediaPlaybackType` is the only enum with an upstream JSON contract, and it uses
//! `JsonStringEnumConverter` — so playlist files contain `"Music"`, not `1`. Every enum here therefore serializes as
//! its C# name and accepts both the name and the integer on the way back in (which is what
//! `JsonStringEnumConverter` does by default).
//!
//! Enums are grouped by the part of the app that owns them rather than one file each; the grouping mirrors how the
//! values are used together. The 15 upstream `Enums/*.cs` files declare 16 enums because `SettingsOptions.cs`
//! holds two.

mod int_enum;

mod media;
mod notification;
mod playback;
mod recent;
mod search;
mod sort;
mod ui;

pub use media::{MediaPlaybackType, MediaProperty};
pub use notification::{NotificationKind, NotificationLevel};
pub use playback::{
    PlaybackActionKind, PlaybackCommandKind, TrackNavigationDirection, TrackPickerDisplayMode,
};
pub use recent::RecentItemKind;
pub use search::SearchSuggestionType;
pub use sort::{AlbumSortOrder, SongSortOrder};
pub use ui::{PlayerAutoResizeOption, PlayerVisibilityState, VideoUpscaleOption, WindowViewMode};

#[cfg(test)]
mod tests {
    use super::*;

    /// Every enum must be contiguous from zero: the numeric value is persisted, and `Default` is variant `0`.
    ///
    /// This is the single check that catches a mis-numbered discriminant, which would otherwise only show up as
    /// wrongly-typed rows in a database months later.
    #[test]
    fn discriminants_are_contiguous_from_zero() {
        fn check<E>(all: &[E], as_i32: impl Fn(E) -> i32, from_i32: impl Fn(i32) -> Option<E>)
        where
            E: Copy + PartialEq + std::fmt::Debug,
        {
            for (index, value) in all.iter().enumerate() {
                let expected = i32::try_from(index).expect("enum fits in i32");
                assert_eq!(as_i32(*value), expected, "{value:?} should be {expected}");
                assert_eq!(
                    from_i32(expected),
                    Some(*value),
                    "{expected} should decode to {value:?}"
                );
            }
            assert_eq!(
                from_i32(i32::try_from(all.len()).expect("fits")),
                None,
                "one past the end must not decode"
            );
            assert_eq!(from_i32(-1), None, "negative values must not decode");
        }

        check(
            MediaPlaybackType::ALL,
            MediaPlaybackType::as_i32,
            MediaPlaybackType::from_i32,
        );
        check(MediaProperty::ALL, MediaProperty::as_i32, MediaProperty::from_i32);
        check(
            NotificationKind::ALL,
            NotificationKind::as_i32,
            NotificationKind::from_i32,
        );
        check(
            NotificationLevel::ALL,
            NotificationLevel::as_i32,
            NotificationLevel::from_i32,
        );
        check(
            PlaybackActionKind::ALL,
            PlaybackActionKind::as_i32,
            PlaybackActionKind::from_i32,
        );
        check(
            PlaybackCommandKind::ALL,
            PlaybackCommandKind::as_i32,
            PlaybackCommandKind::from_i32,
        );
        check(
            TrackNavigationDirection::ALL,
            TrackNavigationDirection::as_i32,
            TrackNavigationDirection::from_i32,
        );
        check(
            TrackPickerDisplayMode::ALL,
            TrackPickerDisplayMode::as_i32,
            TrackPickerDisplayMode::from_i32,
        );
        check(
            RecentItemKind::ALL,
            RecentItemKind::as_i32,
            RecentItemKind::from_i32,
        );
        check(
            SearchSuggestionType::ALL,
            SearchSuggestionType::as_i32,
            SearchSuggestionType::from_i32,
        );
        check(
            AlbumSortOrder::ALL,
            AlbumSortOrder::as_i32,
            AlbumSortOrder::from_i32,
        );
        check(SongSortOrder::ALL, SongSortOrder::as_i32, SongSortOrder::from_i32);
        check(
            PlayerAutoResizeOption::ALL,
            PlayerAutoResizeOption::as_i32,
            PlayerAutoResizeOption::from_i32,
        );
        check(
            PlayerVisibilityState::ALL,
            PlayerVisibilityState::as_i32,
            PlayerVisibilityState::from_i32,
        );
        check(
            VideoUpscaleOption::ALL,
            VideoUpscaleOption::as_i32,
            VideoUpscaleOption::from_i32,
        );
        check(
            WindowViewMode::ALL,
            WindowViewMode::as_i32,
            WindowViewMode::from_i32,
        );
    }

    #[test]
    fn default_is_the_zero_variant() {
        assert_eq!(MediaPlaybackType::default(), MediaPlaybackType::Unknown);
        assert_eq!(RecentItemKind::default(), RecentItemKind::SingleMedia);
        assert_eq!(NotificationLevel::default(), NotificationLevel::Info);
        assert_eq!(WindowViewMode::default(), WindowViewMode::Default);
    }

    #[test]
    fn names_and_integers_parse_both_ways() {
        assert_eq!(
            "Music".parse::<MediaPlaybackType>().unwrap(),
            MediaPlaybackType::Music
        );
        assert_eq!(
            "music".parse::<MediaPlaybackType>().unwrap(),
            MediaPlaybackType::Music
        );
        assert_eq!(
            "4".parse::<MediaPlaybackType>().unwrap(),
            MediaPlaybackType::Playlist
        );
        assert!("9".parse::<MediaPlaybackType>().is_err());
        assert!("Nope".parse::<MediaPlaybackType>().is_err());
        assert_eq!(MediaPlaybackType::Playlist.to_string(), "Playlist");
        assert_eq!(MediaPlaybackType::Playlist.as_str(), "Playlist");
    }
}
