//! LibVLC-backed [`PlayerService`](screenbox_core::playback::PlayerService).
//!
//! Upstream's `PlayerService` (219 lines) owns the `LibVLC` instance, creates and disposes `VlcMediaPlayer`
//! handles, and turns sources plus per-media options into `VlcPlaybackItem`s. Most of its body is WinRT token
//! bookkeeping for `StorageFile` (`FutureAccessList` / `SharedStorageAccessManager`, the `winrt://` MRL scheme),
//! which has no Linux counterpart: file sources already carry a plain path.
//!
//! # Instance arguments
//!
//! `InitializeLibVlc(swapChainOptions)` builds the argument list upstream passes to `new LibVLC(...)`:
//!
//! | Upstream argument | Port | Why |
//! |---|---|---|
//! | `#if DEBUG "--verbose=3" #else "--verbose=0" #endif` | kept, keyed on `cfg!(debug_assertions)` | same log verbosity |
//! | `"--aout=winstore"` | **dropped** | Windows-only WinRT audio module; libvlc auto-selects pulse/PipeWire/ALSA |
//! | `"--no-osd"` | kept | upstream passes it on every platform (disables libvlc's on-video OSD) |
//! | `"--d3d11-upscale-mode"` (WinUI) | **dropped** | Direct3D 11 only; Linux video output arrives in P4-B5 |
//! | `"--sout-chromecast-conversion-quality=0"` | stayed commented out | upstream itself comments this line out |
//! | `swapChainOptions` | appended verbatim | P4-B5 supplies Linux vout options through this argument |
//!
//! Upstream does **not** pass `--no-video-title-show`; neither does the port. In this release's upstream source
//! the log line is forwarded to `ILogger<LibVLC>` through `Log += OnLibVlcLog`; the port does not install a
//! `libvlc_log_set` callback (see `context/playback.md` for the `va_list` reasoning), so `--verbose` configures
//! libvlc's own stderr output only. Likewise the dialog handler (`_vlcDialogHandler.Attach`) is registered by the
//! app layer once it owns a `DialogSink`; `player::dialogs` is the bridge and the tests install an inline sink.
//!
//! # What is deliberately not owned here
//!
//! - **`UpdateMediaOptionsMessage`** is received by `PlayQueueCoordinator` upstream (P4-B6 in the port). Options
//!   handed to [`PlayerService::create_playback_item`] are applied to the media descriptor at creation time,
//!   which is when upstream's `new Media(..., options)` applies them.
//! - **`IMediaSourceFactory`**: `VlcPlaybackItem` only needs it to expand sub-items. The port passes `None`
//!   until the playlist reader is wired (P4-B6); expansion then returns an empty list like upstream's
//!   `_sourceFactory == null` case.
//! - **The player context**: publishing the created player is the app/coordinator's job (P4-B6).

use std::path::Path;
use std::sync::Arc;

use screenbox_core::media_source::MediaSource;
use screenbox_core::playback::{
    MediaPlayer, PlaybackItem, PlaybackItemError, PlayerService as PlayerServiceTrait,
};

use crate::handle::Instance;
use crate::loader;
use crate::player::{VlcMediaPlayer, VlcPlaybackItem};

/// Creates libvlc instances, players and playback items (`PlayerService`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerService;

impl PlayerService {
    /// Creates the service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// Builds the libvlc instance arguments for `swap_chain_options`.
///
/// See the module docs for the upstream table this mirrors. The returned vector is passed to
/// [`Instance::new`] unchanged.
#[must_use]
pub fn instance_arguments(swap_chain_options: &[String]) -> Vec<String> {
    let mut args = Vec::with_capacity(2 + swap_chain_options.len());
    args.push(
        if cfg!(debug_assertions) {
            "--verbose=3"
        } else {
            "--verbose=0"
        }
        .to_owned(),
    );
    args.push("--no-osd".to_owned());
    args.extend(swap_chain_options.iter().cloned());
    args
}

impl PlayerServiceTrait for PlayerService {
    fn initialize(&self, swap_chain_options: &[String]) -> Option<Arc<dyn MediaPlayer>> {
        let args = instance_arguments(swap_chain_options);
        let lib = match loader::load() {
            Ok(lib) => lib,
            Err(error) => {
                tracing::error!(
                    target: "screenbox_vlc::services",
                    %error,
                    "could not load libvlc; the player cannot be created"
                );
                return None;
            }
        };
        let instance = match Instance::new(lib, &args) {
            Ok(instance) => instance,
            Err(error) => {
                tracing::error!(
                    target: "screenbox_vlc::services",
                    %error,
                    "libvlc refused the instance arguments"
                );
                return None;
            }
        };
        match VlcMediaPlayer::new(&instance) {
            Ok(player) => Some(player as Arc<dyn MediaPlayer>),
            Err(error) => {
                tracing::error!(
                    target: "screenbox_vlc::services",
                    %error,
                    "libvlc could not create a media player"
                );
                None
            }
        }
    }

    fn create_playback_item(
        &self,
        player: &dyn MediaPlayer,
        source: &Arc<dyn MediaSource>,
        options: &[String],
    ) -> Result<Arc<dyn PlaybackItem>, PlaybackItemError> {
        // `if (player is not VlcMediaPlayer) throw new NotSupportedException`.
        let Some(player) = player.as_any().downcast_ref::<VlcMediaPlayer>() else {
            return Err(PlaybackItemError::UnsupportedSource);
        };

        // `CreateMedia`: file sources go through `FromType.FromPath`, URI sources through the location
        // constructor (upstream checks `Uri.TryCreate(Absolute)` first for string inputs; the port's sources are
        // already classified by the media-source layer).
        let media = if let Some(file) = source.as_file() {
            player.instance().media_from_path(Path::new(file.path()))
        } else if let Some(uri) = source.as_uri() {
            player.instance().media_from_location(uri.uri())
        } else {
            return Err(PlaybackItemError::UnsupportedSource);
        }
        .map_err(|error| PlaybackItemError::Engine(error.to_string()))?;

        for option in options {
            media.add_option(option);
        }

        let item = VlcPlaybackItem::new(Arc::clone(source), media, None);
        Ok(Arc::new(item))
    }

    fn dispose_player(&self, player: Arc<dyn MediaPlayer>) {
        if let Some(player) = player.as_any().downcast_ref::<VlcMediaPlayer>() {
            // `vlcMediaPlayer.VlcPlayer.Dispose(); vlcMediaPlayer.LibVlc.Dispose();`: closing stops playback and
            // waits for a 4.x asynchronous stop; dropping the Arc releases the instance once no item holds it.
            player.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use screenbox_core::media_source::FileMediaSource;
    use screenbox_core::testing::TestMediaPlayer;

    #[test]
    fn instance_arguments_follow_the_upstream_table() {
        let args = instance_arguments(&["--vout=xcb".to_string(), "--avcodec-hw=none".to_string()]);
        let verbose = if cfg!(debug_assertions) {
            "--verbose=3"
        } else {
            "--verbose=0"
        };
        assert_eq!(
            args,
            vec![
                verbose.to_string(),
                "--no-osd".to_string(),
                "--vout=xcb".to_string(),
                "--avcodec-hw=none".to_string(),
            ]
        );
        assert!(!args.iter().any(|arg| arg.contains("winstore")));
        assert!(!args.iter().any(|arg| arg == "--no-video-title-show"));
        assert!(!args.iter().any(|arg| arg.contains("chromecast")));
    }

    #[test]
    fn empty_swap_chain_options_still_produce_the_defaults() {
        let args = instance_arguments(&[]);
        assert_eq!(args.len(), 2);
        assert_eq!(args[1], "--no-osd");
    }

    #[test]
    fn a_foreign_player_is_rejected_for_item_creation() {
        let service = PlayerService::new();
        let player = TestMediaPlayer::new();
        let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new("/tmp/clip.mp4"));
        let error = service
            .create_playback_item(&player, &source, &[])
            .err()
            .expect("only VlcMediaPlayer is supported");
        assert_eq!(error, PlaybackItemError::UnsupportedSource);
    }
}
