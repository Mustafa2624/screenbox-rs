//! VLC 3.x (`libvlc.so.5`) symbol table.
//!
//! Every prototype below was copied from `vlc/libvlc*.h` of the 3.0.24 headers and checked against the exports of
//! `libvlc.so.5.6.1`. All `libvlc_time_t` values are **milliseconds**.
//!
//! Symbols marked *3.x only* have no 4.x counterpart; symbols that exist in both but changed signature live in
//! [`super::v4`] with the other shape, so the two tables never share a field type by accident.

#![allow(missing_docs)] // field-level docs for C symbols would all read "libvlc_<name>"; the module doc + C names say it.

use core::ffi::{c_char, c_int, c_uint, c_void};

use super::types::*;
use crate::abi::api_table;

api_table! {
    /// Resolved `libvlc.so.5` symbols.
    pub struct V3Api {
        // ---- instance ----
        /// `libvlc_instance_t *libvlc_new(int argc, const char *const *argv)`
        pub libvlc_new: unsafe extern "C" fn(c_int, *const *const c_char) -> *mut LibvlcInstance,
        /// `void libvlc_release(libvlc_instance_t *)`
        pub libvlc_release: unsafe extern "C" fn(*mut LibvlcInstance),
        /// `void libvlc_retain(libvlc_instance_t *)` (3.x returns void)
        pub libvlc_retain: unsafe extern "C" fn(*mut LibvlcInstance),
        /// `const char *libvlc_get_version(void)`
        pub libvlc_get_version: unsafe extern "C" fn() -> *const c_char,
        /// `const char *libvlc_get_changeset(void)`
        pub libvlc_get_changeset: unsafe extern "C" fn() -> *const c_char,
        /// `void libvlc_free(void *)`
        pub libvlc_free: unsafe extern "C" fn(*mut c_void),
        /// `void libvlc_log_set(libvlc_instance_t *, libvlc_log_cb, void *)`
        pub libvlc_log_set: unsafe extern "C" fn(*mut LibvlcInstance, Option<LibvlcLogCb>, *mut c_void),
        /// `void libvlc_log_unset(libvlc_instance_t *)`
        pub libvlc_log_unset: unsafe extern "C" fn(*mut LibvlcInstance),

        // ---- media ----
        /// `libvlc_media_t *libvlc_media_new_path(libvlc_instance_t *, const char *path)`
        pub libvlc_media_new_path:
            unsafe extern "C" fn(*mut LibvlcInstance, *const c_char) -> *mut LibvlcMedia,
        /// `libvlc_media_t *libvlc_media_new_location(libvlc_instance_t *, const char *mrl)`
        pub libvlc_media_new_location:
            unsafe extern "C" fn(*mut LibvlcInstance, *const c_char) -> *mut LibvlcMedia,
        /// `void libvlc_media_add_option(libvlc_media_t *, const char *options)`
        pub libvlc_media_add_option: unsafe extern "C" fn(*mut LibvlcMedia, *const c_char),
        /// `void libvlc_media_release(libvlc_media_t *)`
        pub libvlc_media_release: unsafe extern "C" fn(*mut LibvlcMedia),
        /// `void libvlc_media_retain(libvlc_media_t *)` (3.x returns void)
        pub libvlc_media_retain: unsafe extern "C" fn(*mut LibvlcMedia),
        /// `char *libvlc_media_get_mrl(libvlc_media_t *)` — caller frees with `libvlc_free`.
        pub libvlc_media_get_mrl: unsafe extern "C" fn(*mut LibvlcMedia) -> *mut c_char,
        /// `char *libvlc_media_get_meta(libvlc_media_t *, libvlc_meta_t)` — caller frees with `libvlc_free`.
        pub libvlc_media_get_meta: unsafe extern "C" fn(*mut LibvlcMedia, c_int) -> *mut c_char,
        /// `libvlc_time_t libvlc_media_get_duration(libvlc_media_t *)` — milliseconds, -1 if unknown.
        pub libvlc_media_get_duration: unsafe extern "C" fn(*mut LibvlcMedia) -> i64,
        /// `libvlc_media_list_t *libvlc_media_subitems(libvlc_media_t *)` — retains; release with
        /// `libvlc_media_list_release`.
        pub libvlc_media_subitems: unsafe extern "C" fn(*mut LibvlcMedia) -> *mut LibvlcMediaList,
        /// `int libvlc_media_is_parsed(libvlc_media_t *)`
        pub libvlc_media_is_parsed: unsafe extern "C" fn(*mut LibvlcMedia) -> c_int,
        /// `libvlc_state_t libvlc_media_get_state(libvlc_media_t *)` — 3.x only.
        pub libvlc_media_get_state: unsafe extern "C" fn(*mut LibvlcMedia) -> c_int,
        /// `void libvlc_media_parse_async(libvlc_media_t *)` — 3.x only.
        pub libvlc_media_parse_async: unsafe extern "C" fn(*mut LibvlcMedia),
        /// `int libvlc_media_parse_with_options(libvlc_media_t *, int flags, int timeout_ms)` — 3.x only.
        pub libvlc_media_parse_with_options: unsafe extern "C" fn(*mut LibvlcMedia, c_int, c_int) -> c_int,
        /// `libvlc_media_parsed_status_t libvlc_media_get_parsed_status(libvlc_media_t *)` — 3.x only.
        pub libvlc_media_get_parsed_status: unsafe extern "C" fn(*mut LibvlcMedia) -> c_int,
        /// `unsigned libvlc_media_tracks_get(libvlc_media_t *, libvlc_media_track_t ***tracks)` — 3.x only.
        pub libvlc_media_tracks_get:
            unsafe extern "C" fn(*mut LibvlcMedia, *mut *mut *mut MediaTrackV3) -> c_uint,
        /// `void libvlc_media_tracks_release(libvlc_media_track_t **tracks, unsigned count)` — 3.x only.
        pub libvlc_media_tracks_release: unsafe extern "C" fn(*mut *mut MediaTrackV3, c_uint),

        // ---- media list (subitems) ----
        /// `libvlc_media_list_t *libvlc_media_list_new(libvlc_instance_t *)`
        pub libvlc_media_list_new:
            unsafe extern "C" fn(*mut LibvlcInstance) -> *mut LibvlcMediaList,
        /// `int libvlc_media_list_count(libvlc_media_list_t *)`
        pub libvlc_media_list_count: unsafe extern "C" fn(*mut LibvlcMediaList) -> c_int,
        /// `libvlc_media_t *libvlc_media_list_item_at_index(libvlc_media_list_t *, int pos)` — retains.
        pub libvlc_media_list_item_at_index:
            unsafe extern "C" fn(*mut LibvlcMediaList, c_int) -> *mut LibvlcMedia,
        /// `void libvlc_media_list_lock(libvlc_media_list_t *)`
        pub libvlc_media_list_lock: unsafe extern "C" fn(*mut LibvlcMediaList),
        /// `void libvlc_media_list_unlock(libvlc_media_list_t *)`
        pub libvlc_media_list_unlock: unsafe extern "C" fn(*mut LibvlcMediaList),
        /// `void libvlc_media_list_release(libvlc_media_list_t *)`
        pub libvlc_media_list_release: unsafe extern "C" fn(*mut LibvlcMediaList),

        // ---- player ----
        /// `libvlc_media_player_t *libvlc_media_player_new(libvlc_instance_t *)`
        pub libvlc_media_player_new:
            unsafe extern "C" fn(*mut LibvlcInstance) -> *mut LibvlcMediaPlayer,
        /// `libvlc_media_player_t *libvlc_media_player_new_from_media(libvlc_media_t *)` (3.x takes only media)
        pub libvlc_media_player_new_from_media:
            unsafe extern "C" fn(*mut LibvlcMedia) -> *mut LibvlcMediaPlayer,
        /// `void libvlc_media_player_release(libvlc_media_player_t *)`
        pub libvlc_media_player_release: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `void libvlc_media_player_retain(libvlc_media_player_t *)` (3.x returns void)
        pub libvlc_media_player_retain: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `void libvlc_media_player_set_media(libvlc_media_player_t *, libvlc_media_t *)`
        pub libvlc_media_player_set_media:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, *mut LibvlcMedia),
        /// `libvlc_media_t *libvlc_media_player_get_media(libvlc_media_player_t *)` — retains.
        pub libvlc_media_player_get_media:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut LibvlcMedia,
        /// `int libvlc_media_player_play(libvlc_media_player_t *)` — 0 on success.
        pub libvlc_media_player_play: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `void libvlc_media_player_pause(libvlc_media_player_t *)`
        pub libvlc_media_player_pause: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `void libvlc_media_player_set_pause(libvlc_media_player_t *, int do_pause)`
        pub libvlc_media_player_set_pause: unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int),
        /// `void libvlc_media_player_stop(libvlc_media_player_t *)` — synchronous, 3.x only.
        pub libvlc_media_player_stop: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `void libvlc_media_player_set_time(libvlc_media_player_t *, libvlc_time_t ms)`
        pub libvlc_media_player_set_time: unsafe extern "C" fn(*mut LibvlcMediaPlayer, i64),
        /// `libvlc_time_t libvlc_media_player_get_time(libvlc_media_player_t *)` — ms.
        pub libvlc_media_player_get_time: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> i64,
        /// `libvlc_time_t libvlc_media_player_get_length(libvlc_media_player_t *)` — ms.
        pub libvlc_media_player_get_length: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> i64,
        /// `float libvlc_media_player_get_position(libvlc_media_player_t *)`
        pub libvlc_media_player_get_position: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> f32,
        /// `void libvlc_media_player_set_position(libvlc_media_player_t *, float pos)`
        pub libvlc_media_player_set_position: unsafe extern "C" fn(*mut LibvlcMediaPlayer, f32),
        /// `int libvlc_media_player_set_rate(libvlc_media_player_t *, float rate)` — 0 on success.
        pub libvlc_media_player_set_rate: unsafe extern "C" fn(*mut LibvlcMediaPlayer, f32) -> c_int,
        /// `float libvlc_media_player_get_rate(libvlc_media_player_t *)`
        pub libvlc_media_player_get_rate: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> f32,
        /// `int libvlc_media_player_is_seekable(libvlc_media_player_t *)`
        pub libvlc_media_player_is_seekable: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_media_player_can_pause(libvlc_media_player_t *)`
        pub libvlc_media_player_can_pause: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `libvlc_state_t libvlc_media_player_get_state(libvlc_media_player_t *)`
        pub libvlc_media_player_get_state: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_media_player_will_play(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_media_player_will_play: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_media_player_get_chapter(libvlc_media_player_t *)`
        pub libvlc_media_player_get_chapter: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `void libvlc_media_player_set_chapter(libvlc_media_player_t *, int chapter)`
        pub libvlc_media_player_set_chapter: unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int),
        /// `int libvlc_media_player_get_chapter_count(libvlc_media_player_t *)`
        pub libvlc_media_player_get_chapter_count:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_media_player_get_chapter_count_for_title(libvlc_media_player_t *, int title)`
        pub libvlc_media_player_get_chapter_count_for_title:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int) -> c_int,
        /// `void libvlc_media_player_next_chapter(libvlc_media_player_t *)`
        pub libvlc_media_player_next_chapter: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `void libvlc_media_player_previous_chapter(libvlc_media_player_t *)`
        pub libvlc_media_player_previous_chapter: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `int libvlc_media_player_get_title(libvlc_media_player_t *)`
        pub libvlc_media_player_get_title: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `void libvlc_media_player_set_title(libvlc_media_player_t *, int title)`
        pub libvlc_media_player_set_title: unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int),
        /// `int libvlc_media_player_get_title_count(libvlc_media_player_t *)`
        pub libvlc_media_player_get_title_count: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_media_player_get_full_chapter_descriptions(libvlc_media_player_t *, int title,
        /// libvlc_chapter_description_t ***chapters)` — release with chapter_descriptions_release.
        pub libvlc_media_player_get_full_chapter_descriptions: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            c_int,
            *mut *mut *mut ChapterDescription,
        ) -> c_int,
        /// `void libvlc_chapter_descriptions_release(libvlc_chapter_description_t **, unsigned count)`
        pub libvlc_chapter_descriptions_release:
            unsafe extern "C" fn(*mut *mut ChapterDescription, c_uint),
        /// `int libvlc_media_player_get_full_title_descriptions(libvlc_media_player_t *,
        /// libvlc_title_description_t ***titles)`
        pub libvlc_media_player_get_full_title_descriptions: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            *mut *mut *mut TitleDescription,
        ) -> c_int,
        /// `void libvlc_title_descriptions_release(libvlc_title_description_t **, unsigned count)`
        pub libvlc_title_descriptions_release:
            unsafe extern "C" fn(*mut *mut TitleDescription, c_uint),
        /// `void libvlc_media_player_next_frame(libvlc_media_player_t *)`
        pub libvlc_media_player_next_frame: unsafe extern "C" fn(*mut LibvlcMediaPlayer),
        /// `unsigned libvlc_media_player_has_vout(libvlc_media_player_t *)`
        pub libvlc_media_player_has_vout: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_uint,
        /// `void libvlc_media_player_set_video_title_display(libvlc_media_player_t *, int position,
        /// unsigned timeout_ms)`
        pub libvlc_media_player_set_video_title_display:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int, c_uint),
        /// `int libvlc_media_player_add_slave(libvlc_media_player_t *, int type, const char *uri, bool select)`
        pub libvlc_media_player_add_slave:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int, *const c_char, bool) -> c_int,
        /// `int libvlc_media_player_set_renderer(libvlc_media_player_t *, libvlc_renderer_item_t *)`
        pub libvlc_media_player_set_renderer:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, *mut LibvlcRendererItem) -> c_int,
        /// `libvlc_event_manager_t *libvlc_media_player_event_manager(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_media_player_event_manager:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut LibvlcEventManager,

        // ---- audio ----
        /// `int libvlc_audio_get_volume(libvlc_media_player_t *)` — percent 0..200.
        pub libvlc_audio_get_volume: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_audio_set_volume(libvlc_media_player_t *, int volume)`
        pub libvlc_audio_set_volume:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int) -> c_int,
        /// `int libvlc_audio_get_mute(libvlc_media_player_t *)`
        pub libvlc_audio_get_mute: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `void libvlc_audio_set_mute(libvlc_media_player_t *, int mute)`
        pub libvlc_audio_set_mute: unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int),
        /// `int64_t libvlc_audio_get_delay(libvlc_media_player_t *)` — microseconds.
        pub libvlc_audio_get_delay: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> i64,
        /// `int libvlc_audio_set_delay(libvlc_media_player_t *, int64_t microseconds)`
        pub libvlc_audio_set_delay: unsafe extern "C" fn(*mut LibvlcMediaPlayer, i64) -> c_int,
        /// `libvlc_audio_output_t *libvlc_audio_output_list_get(libvlc_instance_t *)`
        pub libvlc_audio_output_list_get:
            unsafe extern "C" fn(*mut LibvlcInstance) -> *mut AudioOutput,
        /// `void libvlc_audio_output_list_release(libvlc_audio_output_t *)`
        pub libvlc_audio_output_list_release: unsafe extern "C" fn(*mut AudioOutput),
        /// `int libvlc_audio_output_set(libvlc_media_player_t *, const char *name)`
        pub libvlc_audio_output_set:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, *const c_char) -> c_int,
        /// `libvlc_audio_output_device_t *libvlc_audio_output_device_enum(libvlc_media_player_t *)`
        pub libvlc_audio_output_device_enum:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut AudioOutputDevice,
        /// `libvlc_audio_output_device_t *libvlc_audio_output_device_list_get(libvlc_instance_t *,
        /// const char *aout)` — 3.x only.
        pub libvlc_audio_output_device_list_get:
            unsafe extern "C" fn(*mut LibvlcInstance, *const c_char) -> *mut AudioOutputDevice,
        /// `void libvlc_audio_output_device_list_release(libvlc_audio_output_device_t *)`
        pub libvlc_audio_output_device_list_release: unsafe extern "C" fn(*mut AudioOutputDevice),
        /// `void libvlc_audio_output_device_set(libvlc_media_player_t *, const char *module,
        /// const char *device_id)` — 3.x takes the module and returns void.
        pub libvlc_audio_output_device_set: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            *const c_char,
            *const c_char,
        ),
        /// `char *libvlc_audio_output_device_get(libvlc_media_player_t *)` — caller frees with `free`/`libvlc_free`.
        pub libvlc_audio_output_device_get:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut c_char,
        /// `int libvlc_audio_get_track_count(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_audio_get_track_count: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_audio_get_track(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_audio_get_track: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `libvlc_track_description_t *libvlc_audio_get_track_description(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_audio_get_track_description:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut TrackDescription,
        /// `int libvlc_audio_set_track(libvlc_media_player_t *, int track_id)` — 3.x only.
        pub libvlc_audio_set_track:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int) -> c_int,

        // ---- video ----
        /// `int libvlc_video_get_size(libvlc_media_player_t *, unsigned num, unsigned *x, unsigned *y)`
        pub libvlc_video_get_size: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            c_uint,
            *mut c_uint,
            *mut c_uint,
        ) -> c_int,
        /// `void libvlc_video_set_callbacks(libvlc_media_player_t *, libvlc_video_lock_cb,
        /// libvlc_video_unlock_cb, libvlc_video_display_cb, void *opaque)`
        pub libvlc_video_set_callbacks: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            Option<LibvlcVideoLockCb>,
            Option<LibvlcVideoUnlockCb>,
            Option<LibvlcVideoDisplayCb>,
            *mut c_void,
        ),
        /// `void libvlc_video_set_format_callbacks(libvlc_media_player_t *, libvlc_video_format_cb,
        /// libvlc_video_cleanup_cb)`
        pub libvlc_video_set_format_callbacks: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            Option<LibvlcVideoFormatCb>,
            Option<LibvlcVideoCleanupCb>,
        ),
        /// `void libvlc_media_player_set_xwindow(libvlc_media_player_t *, uint32_t drawable)`
        pub libvlc_media_player_set_xwindow:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, u32),
        /// `uint32_t libvlc_media_player_get_xwindow(libvlc_media_player_t *)`
        pub libvlc_media_player_get_xwindow: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> u32,
        /// `int libvlc_video_get_width(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_width: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_video_get_height(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_height: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_video_take_snapshot(libvlc_media_player_t *, unsigned num, const char *path,
        /// unsigned width, unsigned height)`
        pub libvlc_video_take_snapshot: unsafe extern "C" fn(
            *mut LibvlcMediaPlayer,
            c_uint,
            *const c_char,
            c_uint,
            c_uint,
        ) -> c_int,
        /// `void libvlc_video_set_aspect_ratio(libvlc_media_player_t *, const char *aspect)`
        pub libvlc_video_set_aspect_ratio:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, *const c_char),
        /// `void libvlc_video_set_scale(libvlc_media_player_t *, float factor)`
        pub libvlc_video_set_scale: unsafe extern "C" fn(*mut LibvlcMediaPlayer, f32),
        /// `void libvlc_video_set_crop_geometry(libvlc_media_player_t *, const char *geometry)` — 3.x only.
        pub libvlc_video_set_crop_geometry:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, *const c_char),
        /// `void libvlc_video_set_deinterlace(libvlc_media_player_t *, const char *mode)` — 3.x only.
        pub libvlc_video_set_deinterlace: unsafe extern "C" fn(*mut LibvlcMediaPlayer, *const c_char),
        /// `int libvlc_video_get_spu(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_spu: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_video_set_spu(libvlc_media_player_t *, int spu)` — 3.x only.
        pub libvlc_video_set_spu:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int) -> c_int,
        /// `int libvlc_video_get_spu_count(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_spu_count: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `libvlc_track_description_t *libvlc_video_get_spu_description(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_spu_description:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut TrackDescription,
        /// `int64_t libvlc_video_get_spu_delay(libvlc_media_player_t *)` — microseconds.
        pub libvlc_video_get_spu_delay: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> i64,
        /// `int libvlc_video_set_spu_delay(libvlc_media_player_t *, int64_t microseconds)`
        pub libvlc_video_set_spu_delay:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, i64) -> c_int,
        /// `int libvlc_video_get_track_count(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_track_count: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `int libvlc_video_get_track(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_track: unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> c_int,
        /// `libvlc_track_description_t *libvlc_video_get_track_description(libvlc_media_player_t *)` — 3.x only.
        pub libvlc_video_get_track_description:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer) -> *mut TrackDescription,
        /// `int libvlc_video_set_track(libvlc_media_player_t *, int track_id)` — 3.x only.
        pub libvlc_video_set_track:
            unsafe extern "C" fn(*mut LibvlcMediaPlayer, c_int) -> c_int,
        /// `void libvlc_track_description_list_release(libvlc_track_description_t *)` — 3.x only.
        pub libvlc_track_description_list_release: unsafe extern "C" fn(*mut TrackDescription),

        // ---- dialogs ----
        /// `void libvlc_dialog_set_callbacks(libvlc_instance_t *, const libvlc_dialog_cbs *cbs, void *data)`
        pub libvlc_dialog_set_callbacks: unsafe extern "C" fn(
            *mut LibvlcInstance,
            *const DialogCbsV3,
            *mut c_void,
        ),
        /// `int libvlc_dialog_post_login(libvlc_dialog_id *, const char *user, const char *pass, bool store)`
        pub libvlc_dialog_post_login: unsafe extern "C" fn(
            *mut LibvlcDialogId,
            *const c_char,
            *const c_char,
            bool,
        ) -> c_int,
        /// `int libvlc_dialog_post_action(libvlc_dialog_id *, int action)`
        pub libvlc_dialog_post_action:
            unsafe extern "C" fn(*mut LibvlcDialogId, c_int) -> c_int,
        /// `int libvlc_dialog_dismiss(libvlc_dialog_id *)`
        pub libvlc_dialog_dismiss: unsafe extern "C" fn(*mut LibvlcDialogId) -> c_int,
        /// `void libvlc_dialog_set_context(libvlc_dialog_id *, void *context)`
        pub libvlc_dialog_set_context:
            unsafe extern "C" fn(*mut LibvlcDialogId, *mut c_void),
        /// `void *libvlc_dialog_get_context(libvlc_dialog_id *)`
        pub libvlc_dialog_get_context: unsafe extern "C" fn(*mut LibvlcDialogId) -> *mut c_void,

        // ---- events ----
        /// `int libvlc_event_attach(libvlc_event_manager_t *, int type, libvlc_callback_t cb, void *data)`
        pub libvlc_event_attach: unsafe extern "C" fn(
            *mut LibvlcEventManager,
            c_int,
            Option<LibvlcEventCb>,
            *mut c_void,
        ) -> c_int,
        /// `void libvlc_event_detach(libvlc_event_manager_t *, int type, libvlc_callback_t cb, void *data)`
        pub libvlc_event_detach: unsafe extern "C" fn(
            *mut LibvlcEventManager,
            c_int,
            Option<LibvlcEventCb>,
            *mut c_void,
        ),
        /// `const char *libvlc_event_type_name(int type)`
        pub libvlc_event_type_name: unsafe extern "C" fn(c_int) -> *const c_char,

        // ---- renderer discovery ----
        /// `size_t libvlc_renderer_discoverer_list_get(libvlc_instance_t *, libvlc_rd_description_t ***)`
        pub libvlc_renderer_discoverer_list_get: unsafe extern "C" fn(
            *mut LibvlcInstance,
            *mut *mut *mut LibvlcRdDescription,
        ) -> usize,
        /// `void libvlc_renderer_discoverer_list_release(libvlc_rd_description_t **, size_t)`
        pub libvlc_renderer_discoverer_list_release:
            unsafe extern "C" fn(*mut *mut LibvlcRdDescription, usize),
        /// `libvlc_renderer_discoverer_t *libvlc_renderer_discoverer_new(libvlc_instance_t *, const char *name)`
        pub libvlc_renderer_discoverer_new: unsafe extern "C" fn(
            *mut LibvlcInstance,
            *const c_char,
        ) -> *mut LibvlcRendererDiscoverer,
        /// `void libvlc_renderer_discoverer_release(libvlc_renderer_discoverer_t *)` — 3.x only.
        pub libvlc_renderer_discoverer_release:
            unsafe extern "C" fn(*mut LibvlcRendererDiscoverer),
        /// `int libvlc_renderer_discoverer_start(libvlc_renderer_discoverer_t *)`
        pub libvlc_renderer_discoverer_start:
            unsafe extern "C" fn(*mut LibvlcRendererDiscoverer) -> c_int,
        /// `void libvlc_renderer_discoverer_stop(libvlc_renderer_discoverer_t *)`
        pub libvlc_renderer_discoverer_stop: unsafe extern "C" fn(*mut LibvlcRendererDiscoverer),
        /// `libvlc_event_manager_t *libvlc_renderer_discoverer_event_manager(libvlc_renderer_discoverer_t *)` —
        /// 3.x only.
        pub libvlc_renderer_discoverer_event_manager:
            unsafe extern "C" fn(*mut LibvlcRendererDiscoverer) -> *mut LibvlcEventManager,
        /// `const char *libvlc_renderer_item_name(const libvlc_renderer_item_t *)`
        pub libvlc_renderer_item_name:
            unsafe extern "C" fn(*const LibvlcRendererItem) -> *const c_char,
        /// `const char *libvlc_renderer_item_type(const libvlc_renderer_item_t *)`
        pub libvlc_renderer_item_type:
            unsafe extern "C" fn(*const LibvlcRendererItem) -> *const c_char,
        /// `const char *libvlc_renderer_item_icon_uri(const libvlc_renderer_item_t *)`
        pub libvlc_renderer_item_icon_uri:
            unsafe extern "C" fn(*const LibvlcRendererItem) -> *const c_char,
        /// `int libvlc_renderer_item_flags(const libvlc_renderer_item_t *)`
        pub libvlc_renderer_item_flags:
            unsafe extern "C" fn(*const LibvlcRendererItem) -> c_int,
        /// `libvlc_renderer_item_t *libvlc_renderer_item_hold(libvlc_renderer_item_t *)` — 3.x only.
        pub libvlc_renderer_item_hold:
            unsafe extern "C" fn(*mut LibvlcRendererItem) -> *mut LibvlcRendererItem,
        /// `void libvlc_renderer_item_release(libvlc_renderer_item_t *)`
        pub libvlc_renderer_item_release: unsafe extern "C" fn(*mut LibvlcRendererItem),
    }
}

impl V3Api {
    /// The 3.x-only symbols that are present in 3.0.24 but have no 4.x counterpart.
    ///
    /// This mirrors the `v3-only` half of the availability matrix in `context/playback.md`; the test suite asserts
    /// that every one of them is **absent** from a loaded 4.x table, so an accidental cross-wiring fails loudly.
    pub const V3_ONLY: &'static [&'static str] = &[
        "libvlc_media_get_state",
        "libvlc_media_parse_async",
        "libvlc_media_parse_with_options",
        "libvlc_media_get_parsed_status",
        "libvlc_media_tracks_get",
        "libvlc_media_tracks_release",
        "libvlc_media_player_stop",
        "libvlc_media_player_will_play",
        "libvlc_media_player_event_manager",
        "libvlc_audio_output_device_list_get",
        "libvlc_audio_get_track_count",
        "libvlc_audio_get_track",
        "libvlc_audio_get_track_description",
        "libvlc_audio_set_track",
        "libvlc_video_get_width",
        "libvlc_video_get_height",
        "libvlc_video_set_crop_geometry",
        "libvlc_video_get_spu",
        "libvlc_video_set_spu",
        "libvlc_video_get_spu_count",
        "libvlc_video_get_spu_description",
        "libvlc_video_get_track_count",
        "libvlc_video_get_track",
        "libvlc_video_get_track_description",
        "libvlc_video_set_track",
        "libvlc_track_description_list_release",
        "libvlc_event_attach",
        "libvlc_event_detach",
        "libvlc_event_type_name",
        "libvlc_renderer_discoverer_release",
        "libvlc_renderer_discoverer_event_manager",
        "libvlc_renderer_item_hold",
    ];
}
