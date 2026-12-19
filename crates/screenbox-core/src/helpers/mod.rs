//! Cross-cutting helpers.
//!
//! Upstream `Screenbox.Core/Helpers/` holds converters, extension methods and small utilities. The pieces the domain
//! layer needs live here; the rest arrive with the batch that owns them (`CollectionExtensions` in
//! [`crate::collections`], `RendererWatcher` in P8, `VlcMediaExtensions` in P4-B3).
//!
//! | Upstream | Port |
//! |---|---|
//! | `Humanizer` | [`humanizer`] |
//! | `ChapterHelper` | [`chapter`] |
//! | `GenreHelpers` | [`genre`] |
//! | `MediaInfoExtensions` | [`media_info_ext`] (also [`crate::models::MediaInfo::merge_selective`]) |
//! | `VlcArgumentHelper` | [`args`] |
//! | `TouchpadHelper` | [`touchpad`] |
//! | `ListGrouping`, `ObservableGroup`, `SyncObservableGroups` | [`grouping`] |
//! | `MediaGroupingHelpers` | [`media_grouping`] |
//! | `SystemInformation` | [`system_info`] |
//! | `LanguageHelper`, `LanguageCodes.resw` | [`language`] (P2-B4) |
//! | `FilesHelpers` | [`files`] |
//! | `IStringKey` | [`StringKey`] |

pub mod args;
mod cancellation;
pub mod chapter;
pub mod files;
pub mod genre;
pub mod grouping;
pub mod humanizer;
pub mod language;
pub mod media_grouping;
pub mod media_info_ext;
pub mod messenger_extensions;
mod stable_text;
mod string_key;
pub mod system_info;
pub mod touchpad;

pub use cancellation::CancellationToken;
pub use grouping::{
    AlbumMediaGroup, KeyedGroup, ObservableAlbumGroup, ObservableArtistGroup, ObservableMediaGroup,
};
pub use stable_text::StableText;
pub use string_key::StringKey;
