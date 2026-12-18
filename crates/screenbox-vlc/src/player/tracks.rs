//! Track lists built from a parsed media (`VlcAudioTrackList`, `VlcVideoTrackList`,
//! `VlcSubtitleTrackList`).
//!
//! Upstream's lists subscribe to `Media.ParsedChanged` and fill themselves when parsing finishes. The port fills them
//! from the media at construction and again when a parse completes or playback starts (see
//! [`super::VlcPlaybackItem::refresh_tracks`]), which is the same end state without a media event subscription.
//!
//! The one list with behaviour of its own is the subtitle list: an external subtitle is added as a placeholder track
//! with id `"-1"`, and the id is rewritten once libvlc reports the real SPU id.

use std::sync::{Mutex, MutexGuard, PoisonError, Weak};

use screenbox_core::models::MediaFile;
use screenbox_core::playback::{
    AudioTrack, DefaultSubtitleTrackList, MediaPlayer, PendingSubtitle, SingleSelectTrackList, SubtitleTrack,
    SubtitleTrackList, VideoTrack,
};

use crate::abi::types::track_type;
use crate::handle::{Media, VlcTrackInfo};

use super::vlc_player::VlcMediaPlayer;

/// Maps one libvlc track onto the audio-track model.
///
/// Upstream (`VlcAudioTrackList.AddVlcMediaTracks`): `id = track.Id.ToString()`,
/// `name = Description ?? Language ?? Id`, `label = Description`, `language = Language ?? ""`.
#[must_use]
pub fn audio_track(track: &VlcTrackInfo) -> AudioTrack {
    AudioTrack::new(
        track.id(),
        track.display_name(),
        track.description.as_deref(),
        &track.language_or_empty(),
    )
}

/// Maps one libvlc track onto the video-track model, with the same fallbacks as [`audio_track`].
#[must_use]
pub fn video_track(track: &VlcTrackInfo) -> VideoTrack {
    VideoTrack::new(
        track.id(),
        track.display_name(),
        track.description.as_deref(),
        &track.language_or_empty(),
    )
}

/// Maps one libvlc track onto the subtitle-track model.
///
/// Upstream (`VlcSubtitleTrackList.AddVlcMediaTracks`): `label = Description` (null becomes the empty string, which
/// the model then replaces with the language), `language = Language ?? ""`.
#[must_use]
pub fn subtitle_track(track: &VlcTrackInfo) -> SubtitleTrack {
    SubtitleTrack::new(
        track.id(),
        track.description.as_deref().unwrap_or(""),
        &track.language_or_empty(),
    )
}

/// Every audio track of `media`.
#[must_use]
pub fn audio_tracks(media: &Media) -> Vec<AudioTrack> {
    super::vlc_media::tracks(media, track_type::AUDIO)
        .iter()
        .map(audio_track)
        .collect()
}

/// Every video track of `media`.
#[must_use]
pub fn video_tracks(media: &Media) -> Vec<VideoTrack> {
    super::vlc_media::tracks(media, track_type::VIDEO)
        .iter()
        .map(video_track)
        .collect()
}

/// Every subtitle track of `media`.
#[must_use]
pub fn subtitle_tracks(media: &Media) -> Vec<SubtitleTrack> {
    super::vlc_media::tracks(media, track_type::TEXT)
        .iter()
        .map(subtitle_track)
        .collect()
}

/// The subtitle list the player drives (`VlcSubtitleTrackList`).
///
/// The engine-neutral half — pending entries, id rewriting, case-insensitive duplicate detection — is
/// [`DefaultSubtitleTrackList`]; this type adds the two things only libvlc needs:
///
/// - the owning player, so selecting a pending external subtitle can hand the file to libvlc;
/// - the `_delaySpu` slot, which remembers an SPU id that libvlc selected before the track list was populated.
///
/// Selection is observed through the core list's listener, which the player installs when an item is attached. That
/// replaces upstream's private `OnSelectedIndexChanged` handler: the list cannot subscribe to itself, and the two
/// handlers only ever run together.
pub struct VlcSubtitleTrackList {
    inner: DefaultSubtitleTrackList,
    player: Mutex<Option<Weak<VlcMediaPlayer>>>,
    /// The SPU id libvlc selected before the track list was populated (`_delaySpu`); `None` is upstream's `-1`.
    delay_spu: Mutex<Option<String>>,
}

impl std::fmt::Debug for VlcSubtitleTrackList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VlcSubtitleTrackList")
            .field("tracks", &self.inner.tracks().len())
            .field("pending", &self.inner.pending().len())
            .field("delay_spu", &self.delay_spu())
            .finish()
    }
}

impl VlcSubtitleTrackList {
    /// Creates an empty list with no player attached.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            inner: DefaultSubtitleTrackList::new(),
            player: Mutex::new(None),
            delay_spu: Mutex::new(None),
        }
    }

    /// Creates the list from a media, filling it when the media is already parsed.
    #[must_use]
    pub fn new(media: &Media) -> Self {
        let list = Self::empty();
        let tracks = subtitle_tracks(media);
        if !tracks.is_empty() {
            list.inner.tracks().replace_tracks(tracks);
        }
        list
    }

    fn player_lock(&self) -> MutexGuard<'_, Option<Weak<VlcMediaPlayer>>> {
        self.player.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn delay_lock(&self) -> MutexGuard<'_, Option<String>> {
        self.delay_spu.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The stored `_delaySpu`, if one is waiting for the track list.
    #[must_use]
    pub fn delay_spu(&self) -> Option<String> {
        self.delay_lock().clone()
    }

    /// Attaches the owning player (`Player = value`); `None` detaches it during teardown.
    pub fn set_player(&self, player: Option<Weak<VlcMediaPlayer>>) {
        *self.player_lock() = player;
    }

    /// The attached player, if it is still alive.
    #[must_use]
    pub fn player(&self) -> Option<std::sync::Arc<VlcMediaPlayer>> {
        self.player_lock().as_ref().and_then(Weak::upgrade)
    }

    /// Re-reads the tracks from a newly parsed media and applies a delayed selection
    /// (`Media_ParsedChanged`).
    pub fn reload(&self, media: &Media) {
        if self.inner.tracks().is_empty() {
            let tracks = subtitle_tracks(media);
            if !tracks.is_empty() {
                self.inner.tracks().replace_tracks(tracks);
            }
        }
        if let Some(delay) = self.delay_spu() {
            self.select_vlc_spu(&delay);
        }
    }

    /// Selects the track whose id is `spu` (`SelectVlcSpu`).
    ///
    /// A negative id turns subtitles off. When no track is known yet the id is remembered in `_delaySpu` and applied
    /// by [`reload`](Self::reload), because libvlc reports the SPU selection before the media is parsed.
    pub fn select_vlc_spu(&self, spu: &str) {
        if spu.is_empty() || spu == "-1" {
            self.inner.tracks().set_selected_index(-1);
            return;
        }
        if self.inner.tracks().is_empty() {
            *self.delay_lock() = Some(spu.to_owned());
            return;
        }
        let wanted = spu;
        let tracks = self.inner.tracks();
        for index in 0..tracks.len() {
            let Some(track) = tracks.get(index) else {
                continue;
            };
            if track.track.id == *wanted {
                tracks.set_selected_index(i32::try_from(index).unwrap_or(-1));
                return;
            }
        }
    }

    /// The behaviour upstream's private `OnSelectedIndexChanged` has for pending external subtitles.
    ///
    /// When the newly selected track is a placeholder (id `"-1"`) and the player has no such SPU yet, the placeholder
    /// id is kept and the file is handed to libvlc, which then reports the real id through `ESAdded` and
    /// [`SubtitleTrackList::notify_track_added`].
    ///
    /// Called by the player before it applies the selection to libvlc, which is the order upstream's two handlers run
    /// in.
    pub fn handle_selected_index_changed(&self, index: i32) {
        let Ok(position) = usize::try_from(index) else {
            return;
        };
        let Some(player) = self.player() else {
            return;
        };
        let tracks = self.inner.tracks();
        let Some(track) = tracks.get(position) else {
            return;
        };
        let pending = self.inner.pending();
        let Some(entry) = pending.iter().find(|entry| entry.index == position) else {
            return;
        };
        // 3.x ids are numeric and can be compared against `SpuCount`; 4.x ids are opaque, so only the placeholder
        // can be recognized there — which is upstream's outcome for a freshly added external subtitle.
        let numeric = track.track.id.parse::<i32>().ok();
        let missing = track.track.id == "-1"
            || numeric.is_some_and(|spu| player.spu_count().is_some_and(|count| count < spu));
        if !missing {
            return;
        }

        let mut all = tracks.to_vec();
        if let Some(track) = all.get_mut(position) {
            track.track.id = "-1".to_owned();
            tracks.replace_tracks(all);
        }
        player.add_subtitle(&entry.file, true);
    }
}

impl SubtitleTrackList for VlcSubtitleTrackList {
    fn tracks(&self) -> &SingleSelectTrackList<SubtitleTrack> {
        self.inner.tracks()
    }

    fn add_external_subtitle(&self, file: &MediaFile, select: bool) {
        self.inner.add_external_subtitle(file, select);
    }

    fn notify_track_added(&self, track_id: &str) {
        self.inner.notify_track_added(track_id);
    }

    fn pending(&self) -> Vec<PendingSubtitle> {
        self.inner.pending()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(kind: i32, id: i32, description: Option<&str>, language: Option<&str>) -> VlcTrackInfo {
        VlcTrackInfo {
            kind,
            numeric_id: id,
            string_id: None,
            description: description.map(str::to_owned),
            language: language.map(str::to_owned),
            ..VlcTrackInfo::default()
        }
    }

    #[test]
    fn an_audio_track_prefers_its_description_and_falls_back_to_its_language() {
        let described = audio_track(&info(track_type::AUDIO, 1, Some("English 5.1"), Some("eng")));
        assert_eq!(described.track.id, "1");
        assert_eq!(described.name, "English 5.1");
        assert_eq!(described.track.label, "English 5.1 (English)");

        // Only the ISO-639-2 codes the core's table lists convert ("fre" is there, "fra" is not).
        let bare = audio_track(&info(track_type::AUDIO, 2, None, Some("fre")));
        // The label falls back to the raw language string and then gains the language name, exactly as
        // "new AudioTrack(id, description ?? language ?? id, description, language)" does upstream.
        assert_eq!(bare.name, "fre");
        assert_eq!(bare.track.label, "fre (French)");

        let unconverted = audio_track(&info(track_type::AUDIO, 2, None, Some("fra")));
        assert_eq!(unconverted.name, "fra");
        assert_eq!(unconverted.track.label, "fra");

        let anonymous = audio_track(&info(track_type::AUDIO, 3, None, None));
        assert_eq!(anonymous.name, "3");
        assert_eq!(anonymous.track.label, "3");
    }

    #[test]
    fn a_video_track_uses_the_same_fallbacks() {
        let track = video_track(&info(track_type::VIDEO, 0, Some("Main"), Some("eng")));
        assert_eq!(track.track.id, "0");
        assert_eq!(track.name, "Main");
        assert_eq!(track.track.label, "Main (English)");

        // No language and no description: the id is all that is left to show.
        let anonymous = video_track(&info(track_type::VIDEO, 1, None, None));
        assert_eq!(anonymous.name, "1");
        assert_eq!(anonymous.track.label, "1");
    }

    #[test]
    fn a_subtitle_track_without_a_description_is_labelled_by_its_language() {
        let track = subtitle_track(&info(track_type::TEXT, 4, None, Some("spa")));
        assert_eq!(track.track.id, "4");
        // The core's language table names "es" the way the .NET culture does.
        assert_eq!(track.track.label, "Spanish; Castilian");

        let described = subtitle_track(&info(track_type::TEXT, 5, Some("Commentary"), None));
        assert_eq!(described.track.label, "Commentary");
    }

    #[test]
    fn a_delayed_spu_is_remembered_until_the_tracks_arrive() {
        let list = VlcSubtitleTrackList::empty();
        list.select_vlc_spu("3");
        assert_eq!(list.delay_spu().as_deref(), Some("3"));
        assert!(list.tracks().is_empty());
    }

    #[test]
    fn selecting_a_negative_spu_turns_subtitles_off() {
        let list = VlcSubtitleTrackList::empty();
        list.tracks()
            .replace_tracks(vec![SubtitleTrack::new("1", "English", "eng")]);
        list.tracks().set_selected_index(0);
        list.select_vlc_spu("-1");
        assert_eq!(list.tracks().selected_index(), -1);
    }

    #[test]
    fn selecting_a_known_spu_selects_the_matching_track() {
        let list = VlcSubtitleTrackList::empty();
        list.tracks().replace_tracks(vec![
            SubtitleTrack::new("2", "English", "eng"),
            SubtitleTrack::new("3", "French", "fra"),
        ]);
        list.select_vlc_spu("3");
        assert_eq!(list.tracks().selected_index(), 1);
    }

    #[test]
    fn an_unknown_spu_leaves_the_selection_alone() {
        let list = VlcSubtitleTrackList::empty();
        list.tracks()
            .replace_tracks(vec![SubtitleTrack::new("2", "English", "eng")]);
        list.select_vlc_spu("9");
        assert_eq!(list.tracks().selected_index(), -1);
    }

    #[test]
    fn a_pending_selection_without_a_player_does_nothing() {
        let list = VlcSubtitleTrackList::empty();
        list.add_external_subtitle(&MediaFile::new("/tmp/sub.srt"), true);
        assert_eq!(list.tracks().len(), 1);
        assert_eq!(list.tracks().selected_index(), 0);
        assert_eq!(list.pending().len(), 1);
        list.handle_selected_index_changed(0);
        assert_eq!(list.tracks().get(0).unwrap().track.id, "-1");
    }

    #[test]
    fn an_external_subtitle_already_in_the_list_is_selected_not_duplicated() {
        let list = VlcSubtitleTrackList::empty();
        list.add_external_subtitle(&MediaFile::new("/tmp/sub.srt"), false);
        list.add_external_subtitle(&MediaFile::new("/TMP/SUB.SRT"), true);
        assert_eq!(list.tracks().len(), 1);
        assert_eq!(list.tracks().selected_index(), 0);
    }

    #[test]
    fn a_reported_track_id_replaces_the_placeholder_only_when_selected() {
        let list = VlcSubtitleTrackList::empty();
        list.add_external_subtitle(&MediaFile::new("/tmp/sub.srt"), true);
        list.notify_track_added("7");
        assert_eq!(list.tracks().get(0).unwrap().track.id, "7");
    }
}
