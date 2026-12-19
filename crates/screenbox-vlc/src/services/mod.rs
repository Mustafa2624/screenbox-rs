//! Service implementations over libvlc (`screenbox-vlc`).
//!
//! | Module | Upstream | Contents |
//! |---|---|---|
//! | [`player`] | `PlayerService.cs` | [`PlayerService`]: instance arguments, player/item creation, teardown |
//! | [`metadata`] | `VlcMetadataService.cs`, `VlcMediaExtensions.GetMediaInfo` | [`VlcMetadataService`] |
//! | [`renderer`] | `RendererWatcher.cs`, `Models/Renderer.cs`, `CastService.cs` | [`Renderer`], [`RendererWatcher`], [`CastService`] |
//! | [`audio_device`] | `VlcMediaPlayer.AudioDevice` | [`output_devices`], [`output_device`], [`set_output_device`] |
//!
//! `screenbox-core` owns the contracts these implement (`PlayerService`, `PlaybackMetadataService`,
//! `MediaPlayer`); no libvlc type leaks through them. The renderer and audio-device helpers expose concrete types
//! from this crate because upstream's cast/audio wiring needs the live handles, while the engine-neutral
//! descriptions live in `screenbox_core::models`/`playback` (`Renderer::snapshot`, `AudioDevice`).

pub mod audio_device;
pub mod metadata;
pub mod player;
pub mod renderer;

pub use audio_device::{
    AudioDeviceDelta, AudioDeviceSnapshot, AudioDeviceWatcher, output_device, output_devices,
    set_output_device,
};
pub use metadata::VlcMetadataService;
pub use player::PlayerService;
pub use renderer::{CastService, Renderer, RendererEventHandler, RendererSubscription, RendererWatcher};
