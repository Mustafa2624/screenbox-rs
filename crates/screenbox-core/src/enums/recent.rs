//! Recent-media enum.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// What a recent entry or queue origin points at (`Screenbox.Core.Enums.RecentItemKind`).
    ///
    /// These values are **persisted**: `recent_entries.kind` stores the integer, and `QueueOrigin.GetEntryId()`
    /// embeds it as `"{(int)kind}|{normalized}"` — the primary key of a recent entry. The explicit values upstream
    /// are written out because the key would change if the declaration order ever moved.
    pub enum RecentItemKind {
        /// One playable media item.
        SingleMedia = 0,
        /// A folder or playlist file (an expandable container).
        MediaCollection = 1,
        /// A durable user playlist.
        Playlist = 2,
        /// An album.
        Album = 3,
        /// An artist.
        Artist = 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_item_kind_integers_are_persisted() {
        // `recent_entries.kind` and the `QueueOrigin.GetEntryId()` prefix both use these.
        assert_eq!(RecentItemKind::SingleMedia.as_i32(), 0);
        assert_eq!(RecentItemKind::MediaCollection.as_i32(), 1);
        assert_eq!(RecentItemKind::Playlist.as_i32(), 2);
        assert_eq!(RecentItemKind::Album.as_i32(), 3);
        assert_eq!(RecentItemKind::Artist.as_i32(), 4);
        assert_eq!(RecentItemKind::COUNT, 5);
    }
}
