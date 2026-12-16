//! Media-type and metadata-field enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// What kind of media a source holds (`Screenbox.Core.Enums.MediaPlaybackType`).
    ///
    /// Persisted in `media_records.media_type` and serialized into playlist JSON as a string, so both the integer
    /// value and the member name are contract. Upstream replaced a WinRT enum with this one (commit `1771d19a`) to
    /// gain the `Image` and `Playlist` members.
    pub enum MediaPlaybackType {
        /// The media type is unknown.
        Unknown = 0,
        /// The media type is audio music.
        Music = 1,
        /// The media type is video.
        Video = 2,
        /// The media type is an image.
        Image = 3,
        /// The media type is a playlist.
        Playlist = 4,
    }
}

impl MediaPlaybackType {
    /// True for the types that have music tags (`MusicInfo`).
    #[must_use]
    pub const fn is_music(self) -> bool {
        matches!(self, Self::Music)
    }

    /// True for the types that have video tags (`VideoInfo`).
    #[must_use]
    pub const fn is_video(self) -> bool {
        matches!(self, Self::Video)
    }

    /// True for the types a library scan indexes as playable media (`Music`, `Video`).
    ///
    /// `Image` and `Playlist` are known types but are not library entries.
    #[must_use]
    pub const fn is_media(self) -> bool {
        matches!(self, Self::Music | Self::Video)
    }
}

csharp_enum! {
    /// A metadata field shown in the properties panel (`Screenbox.Core.Enums.MediaProperty`).
    ///
    /// Only used for presentation: the integer value is never persisted, but the member order drives the order rows
    /// appear in, so it is kept exactly as declared.
    pub enum MediaProperty {
        /// Media title.
        Title = 0,
        /// Subtitle.
        Subtitle = 1,
        /// Release year.
        Year = 2,
        /// Producers.
        Producers = 3,
        /// Writers.
        Writers = 4,
        /// Duration.
        Length = 5,
        /// Frame size.
        Resolution = 6,
        /// Bit rate.
        BitRate = 7,
        /// Contributing artists.
        ContributingArtists = 8,
        /// Album name.
        Album = 9,
        /// Album artist.
        AlbumArtist = 10,
        /// Composers.
        Composers = 11,
        /// Genre.
        Genre = 12,
        /// Track number.
        Track = 13,
        /// Container file type.
        FileType = 14,
        /// MIME content type.
        ContentType = 15,
        /// File size.
        Size = 16,
        /// Last modified time.
        LastModified = 17,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_playback_type_json_uses_names() {
        // The playlist JSON contract: `JsonStringEnumConverter<MediaPlaybackType>` writes the member name.
        assert_eq!(
            serde_json::to_string(&MediaPlaybackType::Music).unwrap(),
            "\"Music\""
        );
        assert_eq!(
            serde_json::from_str::<MediaPlaybackType>("\"Video\"").unwrap(),
            MediaPlaybackType::Video
        );
        // The converter's default also accepts integers, which older Protobuf-era files may hold.
        assert_eq!(
            serde_json::from_str::<MediaPlaybackType>("2").unwrap(),
            MediaPlaybackType::Video
        );
        assert!(serde_json::from_str::<MediaPlaybackType>("\"Podcast\"").is_err());
        assert!(serde_json::from_str::<MediaPlaybackType>("9").is_err());
    }

    #[test]
    fn media_type_predicates_match_the_persistence_use() {
        assert!(MediaPlaybackType::Music.is_music() && MediaPlaybackType::Music.is_media());
        assert!(MediaPlaybackType::Video.is_video() && MediaPlaybackType::Video.is_media());
        assert!(!MediaPlaybackType::Image.is_media());
        assert!(!MediaPlaybackType::Playlist.is_media());
        assert!(!MediaPlaybackType::Unknown.is_media());
    }

    #[test]
    fn media_property_order_matches_the_properties_panel() {
        // `PropertyViewModel` appends rows in this order; the discriminants are the declaration order.
        assert_eq!(MediaProperty::Title.as_i32(), 0);
        assert_eq!(MediaProperty::Length.as_i32(), 5);
        assert_eq!(MediaProperty::LastModified.as_i32(), 17);
        assert_eq!(MediaProperty::COUNT, 18);
    }
}
