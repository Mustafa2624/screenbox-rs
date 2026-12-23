//! P6-B3 input system: typed actions, accelerator registry/dispatch, Linux key mapping, pointer /
//! wheel / drag-and-drop decisions and touchpad/gesture state machines.
//!
//! The modules are pure and deterministic (no winit/egui context needed for dispatch, gestures or
//! DnD decisions) so tests and the app bindings share exactly one implementation. Backend events
//! (winit keyboard/pointer/gamepad/DnD) are translated in `screenbox-app/src/input_bindings.rs`.

pub mod accelerators;
pub mod actions;
pub mod gestures;
pub mod keyboard;
pub mod pointer;

pub use accelerators::{
    AcceleratorSpec, Dispatched, HoldOutcome, PLAY_PAUSE_HOLD_DELAY_MS, PlayPauseHold, REGISTRY, dispatch,
    spec_by_id, spec_display_text,
};
pub use actions::{
    EnabledCondition, InputAction, InputContext, InputDevice, InputEvent, InputScope, OsdKind, OsdMessage,
    PlaybackActionKind, RepeatPolicy,
};
pub use gestures::{
    ClickOutcome, GestureEffect, GestureSettings, HoldingOutcome, HoldingState, ManipulationEnd,
    PlaybackEffect, PlayerGestures, SlideEffect, SlideOrientation, SlideOutput,
};
pub use keyboard::{KeyCode, KeyModifiers, format_chord, format_tooltip};
pub use pointer::{
    CursorMode, DndAction, DndContext, DndHover, DndItemKind, DndOperation, DndOutcome, DndTarget,
    MouseButton, PointerMoveOutcome, TitleBarDoubleClick, WheelEvent, WheelOutcome, WheelSeekResult,
    WheelSeekState, WheelSurface,
};
