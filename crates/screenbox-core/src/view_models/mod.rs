//! View-model state that the queue and pages bind to.
//!
//! The port keeps view models in the core crate while they are pure state (no widget, no platform handle). A page
//! that draws them lives in `screenbox-ui` / `screenbox-app` and only reads them.
//!
//! # The entity trio
//!
//! [`MediaViewModel`], [`AlbumViewModel`] and [`ArtistViewModel`] are the canonical library entities: shared as
//! `Arc`, never cloned, `Send + Sync`, and mutated through interior mutability so the library pipeline can fill them
//! on a worker thread while the UI reads them. They implement the [`LibraryMediaEntity`](crate::library::LibraryMediaEntity),
//! [`LibraryAlbum`](crate::library::LibraryAlbum) and [`LibraryArtist`](crate::library::LibraryArtist) seams.
//!
//! # The container types
//!
//! [`QueueItemViewModel`] is a play-queue slot (generic over its media), [`PlaylistItemViewModel`] is a durable
//! playlist entry (wrapper identity, so one song can appear twice), [`RecentMediaItemViewModel`] is a recent
//! single-media card, [`MediaCollectionViewModel`] is a recent folder/playlist-file card and [`PlaylistViewModel`] is
//! a durable user playlist.
//!
//! # The pages
//!
//! [`HomePageViewModel`], [`AlbumsPageViewModel`], [`SongsPageViewModel`], [`MusicPageViewModel`] and
//! [`PropertyViewModel`] are page state: the recent grid, the two music views, the music shell and the properties
//! pane. They own selection, grouping and filtering, and they drive the queue through the message bus.
//!
//! # Messaging
//!
//! The message bus is `Rc`-based and UI-thread confined. `Send + Sync` entities therefore do not store a bus:
//! playback badges are bound with an external RAII helper (`bind_playback`) and commands take `&MessageBus`.
//! UI-thread containers ([`PlaylistViewModel`]) and pages may hold the bus directly.

pub mod album;
pub mod albums_page;
pub mod artist;
pub mod base_music_content;
pub mod common;
pub mod home_page;
pub mod media;
pub mod media_collection;
pub mod music_page;
pub mod page_grouping;
pub mod playlist;
pub mod playlist_details_page;
pub mod playlist_item;
pub mod property;
pub mod queue_item;
pub mod recent_media_item;
pub mod selection;
pub mod songs_page;
pub mod storage_item;

pub use album::AlbumViewModel;
pub use albums_page::{AlbumsPageViewModel, MusicLibraryContext};
pub use artist::ArtistViewModel;
pub use base_music_content::BaseMusicContentViewModel;
pub use common::{CommonNavigation, CommonViewModel};
pub use home_page::{HomePageViewModel, RecentActions};
pub use media::MediaViewModel;
pub use media_collection::MediaCollectionViewModel;
pub use music_page::{MusicFolderActions, MusicPageViewModel};
pub use page_grouping::PageGrouping;
pub use playlist::{PlaylistThumbnailBackend, PlaylistViewModel, Step};
pub use playlist_details_page::PlaylistDetailsPageViewModel;
pub use playlist_item::PlaylistItemViewModel;
pub use property::{MediaBufferManager, MetadataItemRef, PropertyViewModel};
pub use queue_item::QueueItemViewModel;
pub use recent_media_item::RecentMediaItemViewModel;
pub use selection::{ItemIndexRange, SelectionSource, SelectionViewModel};
pub use songs_page::SongsPageViewModel;
pub use storage_item::StorageItemViewModel;
