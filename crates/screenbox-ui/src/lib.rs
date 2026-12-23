//! Fluent-style UI layer for the Screenbox Linux port.
//!
//! Built on `egui` + `wgpu` + `winit` with a hand-written Fluent design layer: design tokens, typography, icons,
//! theme resolution, widgets, input/accelerator handling and the navigation shell. No business logic lives here;
//! pages in `screenbox-app` compose these widgets.

#![forbid(unsafe_code)]

pub mod app_icon;
pub mod fonts;
pub mod icons;
pub mod input;
pub mod scale;
pub mod shell;
pub mod theme;
pub mod tokens;
pub mod typography;
pub mod video;
pub mod widgets;
