//! Domain models, ported from `Screenbox.Core/Models/`.
//!
//! These types are the vocabulary every later batch shares. Three rules shaped the port:
//!
//! - **No view-model types.** Upstream models reference `MediaViewModel`, `AlbumViewModel`,
//!   `PlaylistViewModel` and `QueueItemViewModel`, which do not exist until P5-B3. Where a model only
//!   needs a few strings from such an object, the Rust type takes those strings as parameters (see
//!   [`QueueOrigin`]); where a model holds entities, it is generic over them (see [`MusicLibrary`],
//!   [`QueueSession`], [`SearchResult`]) so P5-B3 instantiates it with the real view models without
//!   touching the logic here.
//! - **No engine types.** `Renderer` in upstream wraps a LibVLC `RendererItem`; here it is a plain
//!   description and `screenbox-vlc` owns the item.
//! - **No platform types.** The WinRT storage handles upstream stores are replaced by traits
//!   ([`NeighboringFilesQuery`]) or plain strings, so the domain layer stays platform-free.
//!
//! Module map:
//!
//! | Module | Types |
//! |---|---|
//! | [`media`] | [`MediaInfo`], [`MusicInfo`], [`VideoInfo`], [`MediaMetadata`], [`ChapterInfo`], [`ChapterCue`], [`ChapterDescription`], [`LanguageInfo`] |
//! | [`library`] | [`MusicLibrary`], [`VideosLibrary`], [`Located`], [`Named`] |
//! | [`queue`] | [`QueueOrigin`], [`QueueSession`], [`MediaSlot`], [`QueueSlot`], [`ShuffleBackup`], [`PlaybackNavigationResult`], [`SessionId`], [`normalize_location`] |
//! | [`dto`] | [`RawMediaRecordDto`], [`PlaylistRecordDto`], [`RecentEntryDto`], cache records, [`MediaPlaybackProgress`], [`SqlParameter`] |
//! | [`search`] | [`SearchResult`], [`SearchSuggestion`], [`SearchSuggestionData`] |
//! | [`misc`] | [`PositionChangedResult`], [`Renderer`], [`PlaylistThumbnailItem`] |

pub mod dto;
pub mod library;
pub mod media;
pub mod misc;
pub mod queue;
pub mod search;
pub mod storage;

pub use dto::{
    MediaPlaybackProgress, MediaRecordSource, MusicCacheRecordDto, PlaylistRecordDto, RawCacheLoadResultDto,
    RawMediaRecordDto, RecentEntryDto, SqlParameter, SqlValue, VideoCacheRecordDto,
};
pub use library::{Located, MusicLibrary, Named, VideosLibrary};
pub use media::{
    ChapterCue, ChapterDescription, ChapterInfo, LanguageInfo, MediaInfo, MediaMetadata, MediaProperties,
    MusicInfo, VideoInfo,
};
pub use misc::{PlaylistThumbnailItem, PositionChangedResult, Renderer, Size};
pub use queue::{
    MediaSlot, NeighboringFilesQuery, PlaybackNavigationResult, QueueOrigin, QueueSession, QueueSlot,
    SessionId, ShuffleBackup, normalize_location,
};
pub use search::{SearchResult, SearchSuggestion, SearchSuggestionData};
pub use storage::{MediaFile, MediaFolder, StorageItem};
