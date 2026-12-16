//! Library sort-order enums.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// How the albums page groups its albums (`Screenbox.Core.Enums.AlbumSortOrder`).
    ///
    /// Persisted as an integer settings value (`LibrarySettingsContext.AlbumsSortOrder`). `Title` is the default
    /// because the context's default parameter is `AlbumSortOrder.Title`, which is 0.
    pub enum AlbumSortOrder {
        /// Grouped by title.
        Title = 0,
        /// Grouped by artist.
        Artist = 1,
        /// Grouped by year.
        Year = 2,
        /// Grouped by the date the album was added.
        DateAdded = 3,
    }
}

csharp_enum! {
    /// How the songs page groups its songs (`Screenbox.Core.Enums.SongSortOrder`).
    ///
    /// Persisted as an integer settings value (`LibrarySettingsContext.SongsSortOrder`).
    pub enum SongSortOrder {
        /// Grouped by title.
        Title = 0,
        /// Grouped by album.
        Album = 1,
        /// Grouped by artist.
        Artist = 2,
        /// Grouped by year.
        Year = 3,
        /// Grouped by the date added.
        DateAdded = 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_orders_persist_as_declared() {
        assert_eq!(AlbumSortOrder::DateAdded.as_i32(), 3);
        assert_eq!(AlbumSortOrder::COUNT, 4);
        assert_eq!(SongSortOrder::DateAdded.as_i32(), 4);
        assert_eq!(SongSortOrder::COUNT, 5);
        // Defaults in `LibrarySettingsContext` are the `Title` member, which is value 0.
        assert_eq!(AlbumSortOrder::default(), AlbumSortOrder::Title);
        assert_eq!(SongSortOrder::default(), SongSortOrder::Title);
    }
}
