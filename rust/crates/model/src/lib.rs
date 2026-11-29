//! The model-building toolkit (from `demo/src/render/bake/sdf.ts` and `creatures.ts`).
//!
//! A [`Model`] is a tiny 3D shape: a signed distance function and a material per surface point,
//! built from the primitives in [`sdf`] and drawn with the material ramps of [`Mat`]. `bake`
//! ray-marches models into sprites; `content` holds the models of the things it defines (each
//! creature's model sits next to its registry entry), which is why this sits below both.
//!
//! [`creature`] is what an articulated creature model is made with: its facing, its pose in a clip,
//! and the shared frame its parts are placed in.

pub mod creature;
pub mod sdf;

pub use creature::{bob, build, leg_swing, CreatureFn, Dir, Pose, CX, CY, DIRS};
pub use sdf::*;
