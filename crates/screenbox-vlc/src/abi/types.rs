//! Raw C types shared by the VLC 3.x and 4.x ABIs.
//!
//! Everything here mirrors a declaration in `vlc/libvlc*.h`. The layout is what libvlc writes, so a wrong field
//! order is silent memory corruption rather than a compile error — each item names the header it came from and, where
//! the two ABIs disagree, the difference is spelled out. Structures that differ between 3.x and 4.x get separate
//! types (`MediaTrackV3` / `MediaTrackV4`, `DialogCbsV3` / `DialogCbsV4`); nothing is shared by guesswork.
//!
//! **Units.** The two ABIs disagree on the unit of every `libvlc_time_t` field: 3.x uses **milliseconds**, 4.x uses
//! **microseconds**. Each field documents its own unit. Normalising onto one unit is the job of the safe layer
//! (P4-B3); this module only records the truth.

use core::ffi::{c_char, c_int, c_uint, c_void};

/// `libvlc_instance_t` — opaque. Created by `libvlc_new`, released by `libvlc_release`.
#[repr(C)]
pub struct LibvlcInstance {
    _private: [u8; 0],
}

/// `libvlc_media_t` — opaque media descriptor.
#[repr(C)]
pub struct LibvlcMedia {
    _private: [u8; 0],
}

/// `libvlc_media_player_t` — opaque player.
#[repr(C)]
pub struct LibvlcMediaPlayer {
    _private: [u8; 0],
}

/// `libvlc_media_list_t` — opaque list of media (used for `libvlc_media_subitems`).
#[repr(C)]
pub struct LibvlcMediaList {
    _private: [u8; 0],
}

/// `libvlc_event_manager_t` — opaque, 3.x only.
#[repr(C)]
pub struct LibvlcEventManager {
    _private: [u8; 0],
}

/// `libvlc_dialog_id` — opaque handle for an open dialog.
#[repr(C)]
pub struct LibvlcDialogId {
    _private: [u8; 0],
}

/// `libvlc_renderer_discoverer_t` — opaque renderer (cast target) discoverer.
#[repr(C)]
pub struct LibvlcRendererDiscoverer {
    _private: [u8; 0],
}

/// `libvlc_renderer_item_t` — opaque discovered renderer.
#[repr(C)]
pub struct LibvlcRendererItem {
    _private: [u8; 0],
}

/// `libvlc_rd_description_t` — one renderer discoverer service as listed by
/// `libvlc_renderer_discoverer_list_get`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LibvlcRdDescription {
    /// Service name to pass to `libvlc_renderer_discoverer_new`.
    pub psz_name: *mut c_char,
    /// Human-readable service name.
    pub psz_longname: *mut c_char,
}

/// `libvlc_media_tracklist_t` — opaque track list, 4.x only.
#[repr(C)]
pub struct LibvlcMediaTrackList {
    _private: [u8; 0],
}

// ---------------------------------------------------------------------------------------------------------------
// Video output callbacks (vmem) — identical signatures on 3.x and 4.x
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_video_lock_cb`: reserve a picture buffer and write its plane address into `planes[0]`.
///
/// The returned pointer is the caller-defined picture identifier passed to the unlock and display callbacks; libvlc
/// never dereferences it as memory.
pub type LibvlcVideoLockCb =
    unsafe extern "C" fn(opaque: *mut c_void, planes: *mut *mut c_void) -> *mut c_void;

/// `libvlc_video_unlock_cb`: decoding into the reserved picture buffer finished.
pub type LibvlcVideoUnlockCb =
    unsafe extern "C" fn(opaque: *mut c_void, picture: *mut c_void, planes: *const *mut c_void);

/// `libvlc_video_display_cb`: present the decoded picture at the playback clock time.
pub type LibvlcVideoDisplayCb = unsafe extern "C" fn(opaque: *mut c_void, picture: *mut c_void);

/// `libvlc_video_format_cb`: negotiate the pixel format and return the picture-buffer count (`0` = failure).
///
/// `chroma` is four bytes in/out; `width`, `height`, `pitches[4]` and `lines[4]` are in/out. The `opaque` parameter
/// is `void **` because libvlc allows the callback to replace the private pointer (this port leaves it unchanged).
pub type LibvlcVideoFormatCb = unsafe extern "C" fn(
    opaque: *mut *mut c_void,
    chroma: *mut c_char,
    width: *mut c_uint,
    height: *mut c_uint,
    pitches: *mut c_uint,
    lines: *mut c_uint,
) -> c_uint;

/// `libvlc_video_cleanup_cb`: the video output was destroyed; release format-scoped resources.
pub type LibvlcVideoCleanupCb = unsafe extern "C" fn(opaque: *mut c_void);

// ---------------------------------------------------------------------------------------------------------------
// Track descriptions
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_audio_track_t`: `{ unsigned i_channels; unsigned i_rate; }`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AudioTrackInfo {
    /// Channel count.
    pub i_channels: c_uint,
    /// Sample rate in Hz.
    pub i_rate: c_uint,
}

/// `libvlc_video_track_t` as declared by **VLC 3.x** (`vlc/libvlc_media.h`).
///
/// 4.x appends a trailing `i_multiview` member ([`VideoTrackInfoV4`]); the common prefix is identical.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VideoTrackInfo {
    /// Height in pixels.
    pub i_height: c_uint,
    /// Width in pixels.
    pub i_width: c_uint,
    /// Sample aspect ratio numerator.
    pub i_sar_num: c_uint,
    /// Sample aspect ratio denominator.
    pub i_sar_den: c_uint,
    /// Frame rate numerator.
    pub i_frame_rate_num: c_uint,
    /// Frame rate denominator.
    pub i_frame_rate_den: c_uint,
    /// `libvlc_video_orient_t`.
    pub i_orientation: c_int,
    /// `libvlc_video_projection_t`.
    pub i_projection: c_int,
    /// `libvlc_video_viewpoint_t` (four floats: yaw, pitch, roll, field of view).
    pub pose: [f32; 4],
}

/// `libvlc_video_track_t` as declared by **VLC 4.x** (`vlc/libvlc_media_track.h`).
///
/// Same layout as [`VideoTrackInfo`] plus a trailing `i_multiview` (`libvlc_video_multiview_t`: `0` = 2D,
/// `1..=6` = stereo layouts).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VideoTrackInfoV4 {
    /// Height in pixels.
    pub i_height: c_uint,
    /// Width in pixels.
    pub i_width: c_uint,
    /// Sample aspect ratio numerator.
    pub i_sar_num: c_uint,
    /// Sample aspect ratio denominator.
    pub i_sar_den: c_uint,
    /// Frame rate numerator.
    pub i_frame_rate_num: c_uint,
    /// Frame rate denominator.
    pub i_frame_rate_den: c_uint,
    /// `libvlc_video_orient_t`.
    pub i_orientation: c_int,
    /// `libvlc_video_projection_t`.
    pub i_projection: c_int,
    /// `libvlc_video_viewpoint_t` (four floats: yaw, pitch, roll, field of view).
    pub pose: [f32; 4],
    /// `libvlc_video_multiview_t`.
    pub i_multiview: c_int,
}

/// `libvlc_subtitle_track_t`: `{ char *psz_encoding; }`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SubtitleTrackInfo {
    /// Text encoding name, or NULL.
    pub psz_encoding: *mut c_char,
}

/// The anonymous union inside `libvlc_media_track_t`, selected by `i_type`.
#[repr(C)]
#[derive(Clone, Copy)]
pub union MediaTrackData {
    /// Valid when `i_type == 0` (`libvlc_track_audio`).
    pub audio: *mut AudioTrackInfo,
    /// Valid when `i_type == 1` (`libvlc_track_video`). In 4.x cast to `*mut VideoTrackInfoV4`
    /// (`VideoTrackInfo` is a prefix of it).
    pub video: *mut VideoTrackInfo,
    /// Valid when `i_type == 2` (`libvlc_track_text`).
    pub subtitle: *mut SubtitleTrackInfo,
}

/// `libvlc_media_track_t` as declared by **VLC 3.x** (`vlc/libvlc_media.h`).
///
/// 4.x replaces this with [`MediaTrackV4`]: the union becomes the named `u` member and three fields are appended
/// (`psz_id`, `id_stable`, `psz_name`, `selected`), so the two are **not** interchangeable.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MediaTrackV3 {
    /// Codec FourCC.
    pub i_codec: u32,
    /// FourCC before any conversion.
    pub i_original_fourcc: u32,
    /// Track id, as used by `libvlc_audio_set_track` / `libvlc_video_set_track`.
    pub i_id: c_int,
    /// `libvlc_track_type_t`: -1 unknown, 0 audio, 1 video, 2 text.
    pub i_type: c_int,
    /// Codec profile.
    pub i_profile: c_int,
    /// Codec level.
    pub i_level: c_int,
    /// Codec-specific data, selected by `i_type`.
    pub u: MediaTrackData,
    /// Bitrate in bits/s, 0 if unknown.
    pub i_bitrate: c_uint,
    /// ISO-639 language code, or NULL.
    pub psz_language: *mut c_char,
    /// Human-readable description, or NULL.
    pub psz_description: *mut c_char,
}

/// `libvlc_media_track_t` as declared by **VLC 4.x** (`vlc/libvlc_media_track.h`).
///
/// Differences from [`MediaTrackV3`]: the union is named `u`; `psz_id` (string id), `id_stable`, `psz_name` and
/// `selected` are appended. `i_id` is marked deprecated in 4.x but still populated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MediaTrackV4 {
    /// Codec FourCC.
    pub i_codec: u32,
    /// FourCC before any conversion.
    pub i_original_fourcc: u32,
    /// Deprecated track id (4.x prefers `psz_id`).
    pub i_id: c_int,
    /// `libvlc_track_type_t`: -1 unknown, 0 audio, 1 video, 2 text.
    pub i_type: c_int,
    /// Codec profile.
    pub i_profile: c_int,
    /// Codec level.
    pub i_level: c_int,
    /// Codec-specific data, selected by `i_type`.
    pub u: MediaTrackData,
    /// Bitrate in bits/s, 0 if unknown.
    pub i_bitrate: c_uint,
    /// ISO-639 language code, or NULL.
    pub psz_language: *mut c_char,
    /// Human-readable description, or NULL.
    pub psz_description: *mut c_char,
    /// Stable string identifier; may be NULL.
    pub psz_id: *const c_char,
    /// True when `psz_id` is certified stable across playback instances.
    pub id_stable: bool,
    /// Track name; only valid for tracks fetched from a media player.
    pub psz_name: *mut c_char,
    /// True when the track is selected; only valid for tracks fetched from a media player.
    pub selected: bool,
}

// ---------------------------------------------------------------------------------------------------------------
// Chapter / title descriptions
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_chapter_description_t`.
///
/// The field *names* are identical in both ABIs; the **units are not** — 3.x documents milliseconds, 4.x
/// microseconds. Callers must go through [`crate::abi::Backend`] to know which.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ChapterDescription {
    /// Offset of the chapter from the start of the title (ms in 3.x, µs in 4.x).
    pub i_time_offset: i64,
    /// Duration of the chapter (ms in 3.x, µs in 4.x); 0 when unknown.
    pub i_duration: i64,
    /// Chapter name, or NULL.
    pub psz_name: *mut c_char,
}

/// `libvlc_title_description_t`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TitleDescription {
    /// Title duration (ms in 3.x, µs in 4.x).
    pub i_duration: i64,
    /// Title name, or NULL.
    pub psz_name: *mut c_char,
    /// `libvlc_title_menu` / `libvlc_title_interactive` flags.
    pub i_flags: c_uint,
}

/// `libvlc_track_description_t` — the singly linked list returned by the 3.x `*_get_track_description` family.
///
/// 4.x removed this type in favour of `libvlc_media_tracklist_t`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TrackDescription {
    /// Track id to pass to the matching `*_set_track` call.
    pub i_id: c_int,
    /// Display name, or NULL.
    pub psz_name: *mut c_char,
    /// Next entry, or NULL.
    pub p_next: *mut TrackDescription,
}

// ---------------------------------------------------------------------------------------------------------------
// Audio output descriptions
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_audio_output_t` — one audio output module.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AudioOutput {
    /// Module name (`"pulse"`, `"alsa"`, `"pipewire"`, …).
    pub psz_name: *mut c_char,
    /// Human-readable description.
    pub psz_description: *mut c_char,
    /// Next module, or NULL.
    pub p_next: *mut AudioOutput,
}

/// `libvlc_audio_output_device_t` — one device of the current audio output.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AudioOutputDevice {
    /// Next device, or NULL.
    pub p_next: *mut AudioOutputDevice,
    /// Device identifier to pass to `libvlc_audio_output_device_set`.
    pub psz_device: *mut c_char,
    /// Human-readable description.
    pub psz_description: *mut c_char,
}

// ---------------------------------------------------------------------------------------------------------------
// Events (3.x only)
// ---------------------------------------------------------------------------------------------------------------

/// `media_meta_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaMetaChanged {
    /// `libvlc_meta_t`.
    pub meta_type: c_int,
}

/// `media_subitem_added` / `media_freed` / `media_subitemtree_added` / `media_list_player_next_item_set`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPtrEvent {
    /// The media the event refers to.
    pub media: *mut LibvlcMedia,
}

/// `media_duration_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaDurationChanged {
    /// New duration, in milliseconds.
    pub new_duration: i64,
}

/// `media_parsed_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaParsedChanged {
    /// `libvlc_media_parsed_status_t`.
    pub new_status: c_int,
}

/// `media_state_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaStateChanged {
    /// `libvlc_state_t`.
    pub new_state: c_int,
}

/// `media_player_buffering`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerBuffering {
    /// Cache fill between 0.0 and 1.0.
    pub new_cache: f32,
}

/// `media_player_chapter_changed` / `media_player_title_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerIndexChanged {
    /// New chapter or title index.
    pub new_index: c_int,
}

/// `media_player_position_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerPositionChanged {
    /// Position between 0.0 and 1.0.
    pub new_position: f32,
}

/// `media_player_time_changed` / `media_player_length_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerTimeChanged {
    /// Time or length, in milliseconds.
    pub new_time: i64,
}

/// `media_player_seekable_changed` / `media_player_pausable_changed` / `media_player_scrambled_changed` /
/// `media_player_vout`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerFlagChanged {
    /// Non-zero for "yes" (seekable, pausable, scrambled) or the vout count.
    pub new_value: c_int,
}

/// `media_list_item_added` and friends.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaListItemEvent {
    /// The item.
    pub item: *mut LibvlcMedia,
    /// Its index in the list.
    pub index: c_int,
}

/// `media_player_snapshot_taken`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerSnapshotTaken {
    /// Path the snapshot was written to.
    pub psz_filename: *mut c_char,
}

/// `vlm_media_event`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VlmMediaEvent {
    /// Media name.
    pub psz_media_name: *const c_char,
    /// Instance name.
    pub psz_instance_name: *const c_char,
}

/// `media_player_media_changed`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerMediaChanged {
    /// The newly selected media.
    pub new_media: *mut LibvlcMedia,
}

/// `media_player_es_changed` — emitted for `ESAdded`, `ESDeleted` and `ESSelected`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerEsChanged {
    /// `libvlc_track_type_t`.
    pub i_type: c_int,
    /// Elementary-stream id.
    pub i_id: c_int,
}

/// `media_player_audio_volume`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerAudioVolume {
    /// Volume as a fraction (1.0 = 100 %).
    pub volume: f32,
}

/// `media_player_audio_device`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayerAudioDevice {
    /// Device identifier.
    pub device: *const c_char,
}

/// `renderer_discoverer_item_added` / `renderer_discoverer_item_deleted`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RendererDiscovererItemEvent {
    /// The renderer item.
    pub item: *mut LibvlcRendererItem,
}

/// The union inside [`LibvlcEvent`].
///
/// Which member is valid is decided by [`LibvlcEvent::type_`]. The union is as large as its largest member, which is
/// what libvlc allocates.
#[repr(C)]
#[derive(Clone, Copy)]
pub union LibvlcEventUnion {
    /// `libvlc_MediaMetaChanged`.
    pub media_meta_changed: MediaMetaChanged,
    /// `libvlc_MediaSubItemAdded`.
    pub media_subitem_added: MediaPtrEvent,
    /// `libvlc_MediaDurationChanged`.
    pub media_duration_changed: MediaDurationChanged,
    /// `libvlc_MediaParsedChanged`.
    pub media_parsed_changed: MediaParsedChanged,
    /// `libvlc_MediaFreed`.
    pub media_freed: MediaPtrEvent,
    /// `libvlc_MediaStateChanged`.
    pub media_state_changed: MediaStateChanged,
    /// `libvlc_MediaSubItemTreeAdded`.
    pub media_subitemtree_added: MediaPtrEvent,
    /// `libvlc_MediaPlayerBuffering`.
    pub media_player_buffering: MediaPlayerBuffering,
    /// `libvlc_MediaPlayerChapterChanged`.
    pub media_player_chapter_changed: MediaPlayerIndexChanged,
    /// `libvlc_MediaPlayerPositionChanged`.
    pub media_player_position_changed: MediaPlayerPositionChanged,
    /// `libvlc_MediaPlayerTimeChanged`.
    pub media_player_time_changed: MediaPlayerTimeChanged,
    /// `libvlc_MediaPlayerTitleChanged`.
    pub media_player_title_changed: MediaPlayerIndexChanged,
    /// `libvlc_MediaPlayerSeekableChanged`.
    pub media_player_seekable_changed: MediaPlayerFlagChanged,
    /// `libvlc_MediaPlayerPausableChanged`.
    pub media_player_pausable_changed: MediaPlayerFlagChanged,
    /// `libvlc_MediaPlayerScrambledChanged`.
    pub media_player_scrambled_changed: MediaPlayerFlagChanged,
    /// `libvlc_MediaPlayerVout`.
    pub media_player_vout: MediaPlayerFlagChanged,
    /// `libvlc_MediaListItemAdded`.
    pub media_list_item_added: MediaListItemEvent,
    /// `libvlc_MediaListWillAddItem`.
    pub media_list_will_add_item: MediaListItemEvent,
    /// `libvlc_MediaListItemDeleted`.
    pub media_list_item_deleted: MediaListItemEvent,
    /// `libvlc_MediaListWillDeleteItem`.
    pub media_list_will_delete_item: MediaListItemEvent,
    /// `libvlc_MediaListPlayerNextItemSet`.
    pub media_list_player_next_item_set: MediaPtrEvent,
    /// `libvlc_MediaPlayerSnapshotTaken`.
    pub media_player_snapshot_taken: MediaPlayerSnapshotTaken,
    /// `libvlc_MediaPlayerLengthChanged`.
    pub media_player_length_changed: MediaPlayerTimeChanged,
    /// `libvlc_VlmMedia*`.
    pub vlm_media_event: VlmMediaEvent,
    /// `libvlc_MediaPlayerMediaChanged`.
    pub media_player_media_changed: MediaPlayerMediaChanged,
    /// `libvlc_MediaPlayerESAdded` / `ESDeleted` / `ESSelected`.
    pub media_player_es_changed: MediaPlayerEsChanged,
    /// `libvlc_MediaPlayerAudioVolume`.
    pub media_player_audio_volume: MediaPlayerAudioVolume,
    /// `libvlc_MediaPlayerAudioDevice`.
    pub media_player_audio_device: MediaPlayerAudioDevice,
    /// `libvlc_RendererDiscovererItemAdded`.
    pub renderer_discoverer_item_added: RendererDiscovererItemEvent,
    /// `libvlc_RendererDiscovererItemDeleted`.
    pub renderer_discoverer_item_deleted: RendererDiscovererItemEvent,
}

/// `libvlc_event_t` — the 3.x event envelope handed to `libvlc_callback_t`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibvlcEvent {
    /// `libvlc_event_e`.
    pub type_: c_int,
    /// The object that emitted the event (instance, media, player, …).
    pub p_obj: *mut c_void,
    /// Type-dependent payload; read the member selected by `type_`.
    pub u: LibvlcEventUnion,
}

// ---------------------------------------------------------------------------------------------------------------
// Callback signatures shared by both ABIs
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_log_t` — opaque logging context.
#[repr(C)]
pub struct LibvlcLog {
    _private: [u8; 0],
}

/// `libvlc_log_cb`: `void (*)(void *data, int level, const libvlc_log_t *ctx, const char *fmt, va_list args)`.
///
/// **The last parameter is a `va_list`, which cannot be expressed in stable Rust.** On the platforms this port
/// targets (x86-64 and aarch64 System V), `va_list` is an array type, so C adjusts the parameter to a pointer and
/// the ABI-correct Rust type is `*mut c_void`. Formatting the message additionally requires `vsnprintf`, which the
/// workspace does not link; forwarding libvlc's log stream is therefore deferred to P4-B4, where the instance
/// arguments (`--verbose`) are configured.
pub type LibvlcLogCb = unsafe extern "C" fn(*mut c_void, c_int, *const LibvlcLog, *const c_char, *mut c_void);

/// `libvlc_callback_t`: `void (*)(const libvlc_event_t *event, void *user_data)` (3.x only).
pub type LibvlcEventCb = unsafe extern "C" fn(*const LibvlcEvent, *mut c_void);

/// `libvlc_dialog_error_cbs`: `void (*)(void *data, const char *title, const char *text)` (4.x only).
pub type LibvlcDialogErrorCb = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char);

/// `struct libvlc_renderer_discoverer_cbs` (VLC 4.x).
///
/// Passed by pointer to `libvlc_renderer_discoverer_new` and kept alive by the caller until the discoverer is
/// destroyed. `on_item_added` is **mandatory**; `on_item_removed` may be NULL.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RendererDiscovererCbsV4 {
    /// Struct revision; 0.
    pub version: u32,
    /// A renderer appeared. Must not be NULL.
    pub on_item_added: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcRendererItem)>,
    /// A renderer disappeared.
    pub on_item_removed: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcRendererItem)>,
}

impl RendererDiscovererCbsV4 {
    /// An all-`None` table, ready to have callbacks filled in.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            version: 0,
            on_item_added: None,
            on_item_removed: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Dialog callbacks
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_dialog_cbs` as declared by **VLC 3.x**.
///
/// Six function pointers, no version field. `pf_display_error` was moved out of this struct in 4.x.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DialogCbsV3 {
    /// Show an error message.
    pub pf_display_error: Option<unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    /// Show a login form.
    pub pf_display_login: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            *const c_char,
            bool,
        ),
    >,
    /// Show a question with up to two actions.
    pub pf_display_question: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            c_int,
            *const c_char,
            *const c_char,
            *const c_char,
        ),
    >,
    /// Show a progress dialog.
    pub pf_display_progress: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            bool,
            f32,
            *const c_char,
        ),
    >,
    /// The dialog was cancelled by libvlc.
    pub pf_cancel: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcDialogId)>,
    /// Update a progress dialog.
    pub pf_update_progress:
        Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcDialogId, f32, *const c_char)>,
}

/// `libvlc_dialog_cbs` as declared by **VLC 4.x**.
///
/// Adds a leading `version` field and drops `pf_display_error` (4.x routes errors through
/// `libvlc_dialog_set_error_callback` instead). Field order after `version` is identical to 3.x.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DialogCbsV4 {
    /// Must be 0 for the fields declared here.
    pub version: u32,
    /// Show a login form.
    pub pf_display_login: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            *const c_char,
            bool,
        ),
    >,
    /// Show a question with up to two actions.
    pub pf_display_question: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            c_int,
            *const c_char,
            *const c_char,
            *const c_char,
        ),
    >,
    /// Show a progress dialog.
    pub pf_display_progress: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            bool,
            f32,
            *const c_char,
        ),
    >,
    /// The dialog was cancelled by libvlc.
    pub pf_cancel: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcDialogId)>,
    /// Update a progress dialog.
    pub pf_update_progress:
        Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcDialogId, f32, *const c_char)>,
}

// ---------------------------------------------------------------------------------------------------------------
// 4.x media player callbacks
// ---------------------------------------------------------------------------------------------------------------

/// `struct libvlc_media_player_cbs` (VLC 4.x).
///
/// Passed **by pointer** to `libvlc_media_player_new` and kept alive by the caller until the player is released.
/// `version` must be 0: that is the only revision these field types were verified against.
///
/// 3.x has no equivalent — it uses an event manager plus `libvlc_event_attach`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MediaPlayerCbsV4 {
    /// Struct revision; 0.
    pub version: u32,
    /// A different media became current.
    pub on_media_changed: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia)>,
    /// The current media is about to stop.
    pub on_media_stopping: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia, c_int)>,
    /// `libvlc_state_t` changed (unit: none).
    pub on_state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    /// Buffering fill, 0.0–1.0.
    pub on_buffering_changed: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    /// Playback rate changed.
    pub on_rate_changed: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    /// Player capabilities changed (`libvlc_capability_t` bit flags).
    pub on_capabilities_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
    /// Position and time changed. **Time is in microseconds.**
    pub on_position_changed: Option<unsafe extern "C" fn(*mut c_void, i64, f64)>,
    /// Length changed. **Length is in microseconds.**
    pub on_length_changed: Option<unsafe extern "C" fn(*mut c_void, i64)>,
    /// A track was added, removed or updated.
    pub on_track_list_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    /// A track was selected or unselected.
    pub on_track_selection_changed:
        Option<unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *const c_char)>,
    /// A program was added, removed or updated.
    pub on_program_list_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
    /// The selected program changed.
    pub on_program_selection_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int)>,
    /// The title list changed.
    pub on_titles_changed: Option<unsafe extern "C" fn(*mut c_void)>,
    /// A different title was selected.
    pub on_title_selection_changed:
        Option<unsafe extern "C" fn(*mut c_void, *const TitleDescription, c_uint)>,
    /// A different chapter was selected.
    pub on_chapter_selection_changed: Option<
        unsafe extern "C" fn(*mut c_void, *const TitleDescription, c_uint, *const ChapterDescription, c_uint),
    >,
    /// Recording started or stopped.
    pub on_recording_changed: Option<unsafe extern "C" fn(*mut c_void, bool, *const c_char)>,
    /// A screenshot was written.
    pub on_screenshot_taken: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    /// The current media finished parsing.
    pub on_media_parsed: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia)>,
    /// Metadata of the current media changed.
    pub on_media_meta_changed: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia)>,
    /// The current media gained sub-items.
    pub on_media_subitems_changed: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia)>,
    /// The current media gained attachments.
    pub on_media_attachments_added: Option<unsafe extern "C" fn(*mut c_void, *mut LibvlcMedia, *mut c_void)>,
    /// Result of `libvlc_media_player_next_frame`.
    pub on_next_frame_status: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    /// Result of `libvlc_media_player_previous_frame`.
    pub on_prev_frame_status: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    /// A video output was added or removed; the argument is the active vout count.
    pub on_vout_changed: Option<unsafe extern "C" fn(*mut c_void, c_uint)>,
    /// The player was corked or uncorked.
    pub on_cork_changed: Option<unsafe extern "C" fn(*mut c_void, bool)>,
    /// Audio volume changed, as a fraction (1.0 = 100 %).
    pub on_audio_volume_changed: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    /// Mute state changed.
    pub on_audio_mute_changed: Option<unsafe extern "C" fn(*mut c_void, bool)>,
    /// The audio device changed.
    pub on_audio_device_changed: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
}

impl MediaPlayerCbsV4 {
    /// An all-`None` table: every callback is optional in libvlc.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            version: 0,
            on_media_changed: None,
            on_media_stopping: None,
            on_state_changed: None,
            on_buffering_changed: None,
            on_rate_changed: None,
            on_capabilities_changed: None,
            on_position_changed: None,
            on_length_changed: None,
            on_track_list_changed: None,
            on_track_selection_changed: None,
            on_program_list_changed: None,
            on_program_selection_changed: None,
            on_titles_changed: None,
            on_title_selection_changed: None,
            on_chapter_selection_changed: None,
            on_recording_changed: None,
            on_screenshot_taken: None,
            on_media_parsed: None,
            on_media_meta_changed: None,
            on_media_subitems_changed: None,
            on_media_attachments_added: None,
            on_next_frame_status: None,
            on_prev_frame_status: None,
            on_vout_changed: None,
            on_cork_changed: None,
            on_audio_volume_changed: None,
            on_audio_mute_changed: None,
            on_audio_device_changed: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Enumerations (as plain `c_int` constants — never as Rust enums)
// ---------------------------------------------------------------------------------------------------------------

/// `libvlc_capability_t` — 4.x's replacement for 3.x's `seekable`/`pausable`/rate events.
pub mod capability {
    use core::ffi::c_int;

    /// The player can seek.
    pub const SEEK: c_int = 0x01;
    /// The player can pause.
    pub const PAUSE: c_int = 0x02;
    /// The player can change its rate.
    pub const CHANGE_RATE: c_int = 0x04;
    /// The player can seek backwards.
    pub const REWIND: c_int = 0x08;
}

/// `libvlc_list_action_t` — the change a 4.x track/program list callback reports.
pub mod list_action {
    use core::ffi::c_int;

    /// An entry was added.
    pub const ADDED: c_int = 0;
    /// An entry was removed.
    pub const REMOVED: c_int = 1;
    /// An entry was updated in place.
    pub const UPDATED: c_int = 2;
}

/// `libvlc_track_type_t` — identical in 3.x and 4.x.
pub mod track_type {
    use core::ffi::c_int;

    /// Unknown track type.
    pub const UNKNOWN: c_int = -1;
    /// Audio track.
    pub const AUDIO: c_int = 0;
    /// Video track.
    pub const VIDEO: c_int = 1;
    /// Text (subtitle) track.
    pub const TEXT: c_int = 2;
}

/// `libvlc_meta_t` — identical ordering in 3.x and 4.x; 4.x appends `Compilation`.
pub mod meta {
    use core::ffi::c_int;

    /// `libvlc_meta_Title`.
    pub const TITLE: c_int = 0;
    /// `libvlc_meta_Artist`.
    pub const ARTIST: c_int = 1;
    /// `libvlc_meta_Genre`.
    pub const GENRE: c_int = 2;
    /// `libvlc_meta_Copyright`.
    pub const COPYRIGHT: c_int = 3;
    /// `libvlc_meta_Album`.
    pub const ALBUM: c_int = 4;
    /// `libvlc_meta_TrackNumber`.
    pub const TRACK_NUMBER: c_int = 5;
    /// `libvlc_meta_Description`.
    pub const DESCRIPTION: c_int = 6;
    /// `libvlc_meta_Rating`.
    pub const RATING: c_int = 7;
    /// `libvlc_meta_Date`.
    pub const DATE: c_int = 8;
    /// `libvlc_meta_Setting`.
    pub const SETTING: c_int = 9;
    /// `libvlc_meta_URL`.
    pub const URL: c_int = 10;
    /// `libvlc_meta_Language`.
    pub const LANGUAGE: c_int = 11;
    /// `libvlc_meta_NowPlaying`.
    pub const NOW_PLAYING: c_int = 12;
    /// `libvlc_meta_Publisher`.
    pub const PUBLISHER: c_int = 13;
    /// `libvlc_meta_EncodedBy`.
    pub const ENCODED_BY: c_int = 14;
    /// `libvlc_meta_ArtworkURL`.
    pub const ARTWORK_URL: c_int = 15;
    /// `libvlc_meta_TrackID`.
    pub const TRACK_ID: c_int = 16;
    /// `libvlc_meta_TrackTotal`.
    pub const TRACK_TOTAL: c_int = 17;
    /// `libvlc_meta_Director`.
    pub const DIRECTOR: c_int = 18;
    /// `libvlc_meta_Season`.
    pub const SEASON: c_int = 19;
    /// `libvlc_meta_Episode`.
    pub const EPISODE: c_int = 20;
    /// `libvlc_meta_ShowName`.
    pub const SHOW_NAME: c_int = 21;
    /// `libvlc_meta_Actors`.
    pub const ACTORS: c_int = 22;
    /// `libvlc_meta_AlbumArtist`.
    pub const ALBUM_ARTIST: c_int = 23;
    /// `libvlc_meta_DiscNumber`.
    pub const DISC_NUMBER: c_int = 24;
    /// `libvlc_meta_DiscTotal`.
    pub const DISC_TOTAL: c_int = 25;
}

/// `libvlc_state_t`.
///
/// **The values differ between ABIs.** 3.x has `Buffering = 2` (deprecated but still reported) and `Ended = 6`;
/// 4.x removed `Buffering` from the enum and inserted `Stopping = 5`, so `Ended` is 6 in neither — it is 6 in 3.x
/// and absent in 4.x, where natural end is reported as `Stopped` plus `on_media_stopping(eos)`.
pub mod state {
    use core::ffi::c_int;

    /// VLC 3.x: `libvlc_NothingSpecial`.
    pub const V3_NOTHING_SPECIAL: c_int = 0;
    /// VLC 3.x: `libvlc_Opening`.
    pub const V3_OPENING: c_int = 1;
    /// VLC 3.x: `libvlc_Buffering` (deprecated).
    pub const V3_BUFFERING: c_int = 2;
    /// VLC 3.x: `libvlc_Playing`.
    pub const V3_PLAYING: c_int = 3;
    /// VLC 3.x: `libvlc_Paused`.
    pub const V3_PAUSED: c_int = 4;
    /// VLC 3.x: `libvlc_Stopped`.
    pub const V3_STOPPED: c_int = 5;
    /// VLC 3.x: `libvlc_Ended`.
    pub const V3_ENDED: c_int = 6;
    /// VLC 3.x: `libvlc_Error`.
    pub const V3_ERROR: c_int = 7;

    /// VLC 4.x: `libvlc_NothingSpecial`.
    pub const V4_NOTHING_SPECIAL: c_int = 0;
    /// VLC 4.x: `libvlc_Opening`.
    pub const V4_OPENING: c_int = 1;
    /// VLC 4.x: `libvlc_Playing`.
    pub const V4_PLAYING: c_int = 2;
    /// VLC 4.x: `libvlc_Paused`.
    pub const V4_PAUSED: c_int = 3;
    /// VLC 4.x: `libvlc_Stopped`.
    pub const V4_STOPPED: c_int = 4;
    /// VLC 4.x: `libvlc_Stopping`.
    pub const V4_STOPPING: c_int = 5;
    /// VLC 4.x: `libvlc_Error`.
    pub const V4_ERROR: c_int = 6;
}

/// `libvlc_media_parsed_status_t` (3.x; 4.x reports parsing through `on_media_parsed`).
pub mod parsed_status {
    use core::ffi::c_int;

    /// Nothing known yet.
    pub const UNKNOWN: c_int = 0;
    /// Parsing was skipped.
    pub const SKIPPED: c_int = 1;
    /// Parsing failed.
    pub const FAILED: c_int = 2;
    /// Parsing timed out.
    pub const TIMEOUT: c_int = 3;
    /// Parsing finished.
    pub const DONE: c_int = 4;
}

/// `libvlc_media_slave_type_t`.
pub mod slave_type {
    use core::ffi::c_int;

    /// Subtitle file.
    pub const SUBTITLE: c_int = 0;
    /// Audio file.
    pub const AUDIO: c_int = 1;
}

/// `libvlc_media_parse_flag_t`.
pub mod parse_flag {
    use core::ffi::c_int;

    /// Parse a local file.
    pub const LOCAL: c_int = 0x00;
    /// Parse a network resource too.
    pub const NETWORK: c_int = 0x01;
    /// Fetch art and metadata from local resources.
    pub const FETCH_LOCAL: c_int = 0x02;
    /// Fetch art and metadata from the network.
    pub const FETCH_NETWORK: c_int = 0x04;
    /// Do not run the art/thumbnail fetcher.
    pub const DO_INTERACT: c_int = 0x08;
    /// Force parsing even if the media was already parsed.
    pub const FORCE: c_int = 0x10;
}

/// `libvlc_dialog_question_type`.
pub mod dialog_question {
    use core::ffi::c_int;

    /// Plain question.
    pub const NORMAL: c_int = 0;
    /// Warning.
    pub const WARNING: c_int = 1;
    /// Critical.
    pub const CRITICAL: c_int = 2;
}

/// `libvlc_event_e` (3.x only) — the event types the port attaches.
pub mod event {
    use core::ffi::c_int;

    /// `libvlc_MediaMetaChanged`.
    pub const MEDIA_META_CHANGED: c_int = 0;
    /// `libvlc_MediaSubItemAdded`.
    pub const MEDIA_SUB_ITEM_ADDED: c_int = 1;
    /// `libvlc_MediaDurationChanged`.
    pub const MEDIA_DURATION_CHANGED: c_int = 2;
    /// `libvlc_MediaParsedChanged`.
    pub const MEDIA_PARSED_CHANGED: c_int = 3;
    /// `libvlc_MediaFreed`.
    pub const MEDIA_FREED: c_int = 4;
    /// `libvlc_MediaStateChanged`.
    pub const MEDIA_STATE_CHANGED: c_int = 5;
    /// `libvlc_MediaSubItemTreeAdded`.
    pub const MEDIA_SUB_ITEM_TREE_ADDED: c_int = 6;

    /// `libvlc_MediaPlayerMediaChanged`.
    pub const MEDIA_PLAYER_MEDIA_CHANGED: c_int = 0x100;
    /// `libvlc_MediaPlayerNothingSpecial`.
    pub const MEDIA_PLAYER_NOTHING_SPECIAL: c_int = 0x101;
    /// `libvlc_MediaPlayerOpening`.
    pub const MEDIA_PLAYER_OPENING: c_int = 0x102;
    /// `libvlc_MediaPlayerBuffering`.
    pub const MEDIA_PLAYER_BUFFERING: c_int = 0x103;
    /// `libvlc_MediaPlayerPlaying`.
    pub const MEDIA_PLAYER_PLAYING: c_int = 0x104;
    /// `libvlc_MediaPlayerPaused`.
    pub const MEDIA_PLAYER_PAUSED: c_int = 0x105;
    /// `libvlc_MediaPlayerStopped`.
    pub const MEDIA_PLAYER_STOPPED: c_int = 0x106;
    /// `libvlc_MediaPlayerForward`.
    pub const MEDIA_PLAYER_FORWARD: c_int = 0x107;
    /// `libvlc_MediaPlayerBackward`.
    pub const MEDIA_PLAYER_BACKWARD: c_int = 0x108;
    /// `libvlc_MediaPlayerEndReached`.
    pub const MEDIA_PLAYER_END_REACHED: c_int = 0x109;
    /// `libvlc_MediaPlayerEncounteredError`.
    pub const MEDIA_PLAYER_ENCOUNTERED_ERROR: c_int = 0x10a;
    /// `libvlc_MediaPlayerTimeChanged`.
    pub const MEDIA_PLAYER_TIME_CHANGED: c_int = 0x10b;
    /// `libvlc_MediaPlayerPositionChanged`.
    pub const MEDIA_PLAYER_POSITION_CHANGED: c_int = 0x10c;
    /// `libvlc_MediaPlayerSeekableChanged`.
    pub const MEDIA_PLAYER_SEEKABLE_CHANGED: c_int = 0x10d;
    /// `libvlc_MediaPlayerPausableChanged`.
    pub const MEDIA_PLAYER_PAUSABLE_CHANGED: c_int = 0x10e;
    /// `libvlc_MediaPlayerTitleChanged`.
    pub const MEDIA_PLAYER_TITLE_CHANGED: c_int = 0x10f;
    /// `libvlc_MediaPlayerSnapshotTaken`.
    pub const MEDIA_PLAYER_SNAPSHOT_TAKEN: c_int = 0x110;
    /// `libvlc_MediaPlayerLengthChanged`.
    pub const MEDIA_PLAYER_LENGTH_CHANGED: c_int = 0x111;
    /// `libvlc_MediaPlayerVout`.
    pub const MEDIA_PLAYER_VOUT: c_int = 0x112;
    /// `libvlc_MediaPlayerScrambledChanged`.
    pub const MEDIA_PLAYER_SCRAMBLED_CHANGED: c_int = 0x113;
    /// `libvlc_MediaPlayerESAdded`.
    pub const MEDIA_PLAYER_ES_ADDED: c_int = 0x114;
    /// `libvlc_MediaPlayerESDeleted`.
    pub const MEDIA_PLAYER_ES_DELETED: c_int = 0x115;
    /// `libvlc_MediaPlayerESSelected`.
    pub const MEDIA_PLAYER_ES_SELECTED: c_int = 0x116;
    /// `libvlc_MediaPlayerCorked`.
    pub const MEDIA_PLAYER_CORKED: c_int = 0x117;
    /// `libvlc_MediaPlayerUncorked`.
    pub const MEDIA_PLAYER_UNCORKED: c_int = 0x118;
    /// `libvlc_MediaPlayerMuted`.
    pub const MEDIA_PLAYER_MUTED: c_int = 0x119;
    /// `libvlc_MediaPlayerUnmuted`.
    pub const MEDIA_PLAYER_UNMUTED: c_int = 0x11a;
    /// `libvlc_MediaPlayerAudioVolume`.
    pub const MEDIA_PLAYER_AUDIO_VOLUME: c_int = 0x11b;
    /// `libvlc_MediaPlayerAudioDevice`.
    pub const MEDIA_PLAYER_AUDIO_DEVICE: c_int = 0x11c;
    /// `libvlc_MediaPlayerChapterChanged`.
    pub const MEDIA_PLAYER_CHAPTER_CHANGED: c_int = 0x11d;

    /// `libvlc_RendererDiscovererItemAdded`.
    pub const RENDERER_DISCOVERER_ITEM_ADDED: c_int = 0x502;
    /// `libvlc_RendererDiscovererItemDeleted`.
    pub const RENDERER_DISCOVERER_ITEM_DELETED: c_int = 0x503;
}
