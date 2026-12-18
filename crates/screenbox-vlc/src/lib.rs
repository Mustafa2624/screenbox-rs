//! Dynamic libvlc bindings for the Screenbox Linux port.
//!
//! This is the **only** crate permitted to use `unsafe` and the only crate that knows libvlc exists. Two
//! incompatible ABIs must be supported:
//!
//! * **VLC 3.x** (`libvlc.so.5`) — event-manager based, pull-oriented, millisecond timestamps.
//! * **VLC 4.x** (`libvlc.so.12`) — versioned callback structs passed to the constructor, push-oriented,
//!   microsecond timestamps.
//!
//! The backend is selected at load time by probing for `libvlc_media_player_event_manager`, which exists in 3.x and
//! was removed in 4.x. See ADR-R2 in `context/architecture.md` for the full symbol diff.
//!
//! Every `unsafe` block in this crate must carry a `// SAFETY:` comment explaining why the call is sound.

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod abi;
pub mod handle;
pub mod loader;
pub mod player;
pub mod services;
