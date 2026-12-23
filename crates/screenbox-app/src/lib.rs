//! Screenbox application library surface shared by the binary and the input-binding tests.
//!
//! Pure state machines and their tables live here so integration tests can exercise them without
//! opening a window: window modes, the route table, the content frame, shell search binding and
//! the P6-B3 input bindings. The winit host and egui shell are binary modules.

pub mod cli;
pub mod e2e;
pub mod input_bindings;
pub mod manifest;
pub mod page_stack;
pub mod routes;
pub mod search_binding;
pub mod window;
