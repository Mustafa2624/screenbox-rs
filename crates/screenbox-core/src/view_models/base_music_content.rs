//! Shared music-page state (`BaseMusicContentViewModel`).
//!
//! Both the albums and the songs page show a list of songs, a loading flag, and a "shuffle and play" command that is
//! only available when there is something to shuffle. Upstream puts that in an abstract base class; the port uses a
//! struct the two pages embed.

use std::sync::Arc;

use crate::helpers::messenger_extensions;
use crate::messaging::MessageBus;
use crate::models::QueueOrigin;
use crate::view_models::MediaViewModel;

/// The song list and shuffle command shared by the music pages (`BaseMusicContentViewModel`).
#[derive(Default)]
pub struct BaseMusicContentViewModel {
    songs: Vec<Arc<MediaViewModel>>,
    is_loading: bool,
}

impl BaseMusicContentViewModel {
    /// Creates an empty base.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The songs shown (`Songs`).
    #[must_use]
    pub fn songs(&self) -> &[Arc<MediaViewModel>] {
        &self.songs
    }

    /// Replaces the song list (`Songs = value`).
    pub fn set_songs(&mut self, songs: Vec<Arc<MediaViewModel>>) {
        self.songs = songs;
    }

    /// Whether the library is still being fetched (`IsLoading`).
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.is_loading
    }

    /// Sets `IsLoading`.
    pub fn set_is_loading(&mut self, value: bool) {
        self.is_loading = value;
    }

    /// Whether the page has any song (`HasSongs`).
    #[must_use]
    pub fn has_songs(&self) -> bool {
        !self.songs.is_empty()
    }

    /// Whether "shuffle and play" can run (`ShuffleAndPlayCommand.CanExecute`).
    #[must_use]
    pub fn can_shuffle_and_play(&self) -> bool {
        self.has_songs()
    }

    /// Shuffles the song list and plays it (`ShuffleAndPlay`).
    ///
    /// The origin is a library queue: the items are recorded individually rather than as one container, which is
    /// what makes a later click on any of them behave like a standalone song.
    pub fn shuffle_and_play(&self, bus: &MessageBus) {
        if self.songs.is_empty() {
            return;
        }
        let origin = self
            .songs
            .first()
            .map(|song| QueueOrigin::library_queue(song.location(), song.name(), song.caption()));
        messenger_extensions::send_shuffle_and_play(bus, &self.songs, origin);
    }
}

impl std::fmt::Debug for BaseMusicContentViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BaseMusicContentViewModel")
            .field("songs", &self.songs.len())
            .field("is_loading", &self.is_loading)
            .finish()
    }
}
