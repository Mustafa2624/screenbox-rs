//! Factories that create and look up view-model entities (`Screenbox.Core/Factories`).
//!
//! | Upstream | Port |
//! |---|---|
//! | `MediaViewModelFactory` | [`MediaViewModelFactory`] (lookup + creation) and [`MediaEntityFactory`] (the `Send + Sync` `LibraryEntityFactory` seam) |
//! | `AlbumViewModelFactory` | [`AlbumViewModelFactory`] over [`AlbumGrouping`](crate::library::grouping::AlbumGrouping) |
//! | `ArtistViewModelFactory` | [`ArtistViewModelFactory`] over [`ArtistGrouping`](crate::library::grouping::ArtistGrouping) |
//! | `StorageItemViewModelFactory` | [`StorageItemViewModelFactory`] |
//!
//! The split of `MediaViewModelFactory` is forced by threading: the library scan runs on a worker thread and needs
//! a `Send + Sync` entity factory, while the lookup reads the UI-thread [`LibraryContext`](crate::state::LibraryContext)
//! and cannot be shared. The entity factory is the `Arc` the scan holds; the lookup factory owns one too and adds
//! the live snapshot.

pub mod album;
pub mod artist;
pub mod media;
pub mod storage_item;

pub use album::AlbumViewModelFactory;
pub use artist::ArtistViewModelFactory;
pub use media::{LibraryLookup, MediaEntityFactory, MediaViewModelFactory, SnapshotLookup};
pub use storage_item::StorageItemViewModelFactory;
