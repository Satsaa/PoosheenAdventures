//! Shared native and WebAssembly kernels for the World Builder.
//! Coordinates are native tiles except in explicit atlas operations.
#![deny(unsafe_op_in_unsafe_fn)]
pub mod atlas;
pub mod expansion;
pub mod geometry;
pub mod inventory;
pub mod territory;
pub mod travel;
pub mod walls;
#[cfg(target_arch = "wasm32")]
mod wasm;
