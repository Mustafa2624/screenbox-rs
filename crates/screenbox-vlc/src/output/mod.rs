//! Video output bridges between libvlc and the application's `wgpu` surface.
//!
//! Two bridges exist, matching ADR-R2b:
//!
//! * [`vmem`] — libvlc renders decoded frames into a bounded CPU picture ring
//!   (`libvlc_video_set_callbacks` + `libvlc_video_set_format_callbacks`), and the UI uploads the latest frame to a
//!   `wgpu` texture. This is the primary bridge: it composites inside the Fluent/egui shell, works under Wayland
//!   and X11 alike, and keeps fullscreen/overlay/resize behaviour in the UI layer.
//! * [`xwindow`] — libvlc's native video output draws directly into an X11 window
//!   (`libvlc_media_player_set_xwindow`). Kept as the X11 fallback/benchmark path; it cannot be embedded into a
//!   Wayland surface or an egui panel.
//!
//! Both bridges are thin wrappers over [`crate::handle::MediaPlayer`]; all `unsafe` stays inside this crate.

pub mod vmem;
pub mod xwindow;

pub use vmem::{VmemError, VmemFormat, VmemOutput, VmemStats};
pub use xwindow::{XWindowError, XWindowOutput};
