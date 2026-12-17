//! Grouping-key contract (`IStringKey`).
//!
//! Upstream's `Screenbox.Core/Common/IStringKey.cs` is a one-property interface implemented by the observable
//! media groups (`ObservableAlbumGroup`, `ObservableArtistGroup`, `ObservableMediaGroup`) so the list header can
//! read the group's key. Those types land in P2-B5; the trait lives here so they and the view-model layer
//! (`screenbox-app`) can share it without depending on each other.

/// An object that belongs to a named group (`IStringKey.Key`).
pub trait StringKey {
    /// The group key (album name, artist name, first-letter bucket, ...).
    fn key(&self) -> &str;
}
