//! The WebGL2 lit renderer (renderer.ts, gl.ts) over web-sys, with the TS renderer's shaders.
//!
//! - [`renderer::LitRenderer`]: the port. It takes what the rest of the engine provides through
//!   [`sources::FrameSources`], and each frame's inputs as a [`frame::LitFrame`].
//! - [`golden`] / [`replay`]: the TS engine's recorded inputs replayed on it, for the GL parity gate
//!   (`parity/gl.mjs`).

pub mod checked;
pub mod chunk;
pub mod engine;
pub mod frame;
pub mod gl;
pub mod golden;
pub mod renderer;
pub mod replay;
pub mod shaders;
pub mod sources;
