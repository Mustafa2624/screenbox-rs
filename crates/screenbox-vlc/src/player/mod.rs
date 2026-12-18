//! Safe player wrapper that normalises both ABIs onto the core playback contracts.
//!
//! | Module | Upstream counterpart | Responsibility |
//! |---|---|---|
//! | [`vlc_media`] | `VlcMediaExtensions` | parsing, track enumeration, sub-item MRLs |
//! | [`tracks`] | `VlcAudioTrackList`, `VlcVideoTrackList`, `VlcSubtitleTrackList` | track models and the subtitle pending-id dance |
//! | [`chapters`] | `VlcChapterList` | chapter descriptions to [`ChapterCue`](screenbox_core::models::ChapterCue) |
//! | [`item`] | `VlcPlaybackItem` | one media descriptor plus its track and chapter lists |
//! | [`vlc_player`] | `VlcMediaPlayer` | the [`MediaPlayer`](screenbox_core::playback::MediaPlayer) implementation |
//! | [`dialogs`] | `VlcDialogHandler` | the libvlc dialog callback bridge |
//!
//! # Threading
//!
//! libvlc objects are reference-counted and internally locked, so every handle here is `Send + Sync` and the whole
//! player can be shared across threads. The one rule that survives is ADR-0003's: `play` and `stop` must never be
//! called from inside a libvlc callback, because libvlc holds its own lock across the callback. The `EndReached`
//! handler therefore replays on a fresh thread, and `Close` is expected to run outside callbacks.

pub mod chapters;
pub mod dialogs;
pub mod item;
pub mod tracks;
pub mod vlc_media;
pub mod vlc_player;

pub use chapters::ChapterList;
pub use dialogs::{DialogRegistration, DialogRequest, DialogResponder, DialogSink};
pub use item::VlcPlaybackItem;
pub use tracks::VlcSubtitleTrackList;
pub use vlc_player::VlcMediaPlayer;
