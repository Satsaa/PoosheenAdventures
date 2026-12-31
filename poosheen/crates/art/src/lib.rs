//! Models to pixels.
//!
//! A drawing is made in four steps. The clip poses the bones ([`pose`]); the parts are gathered into solids,
//! each seen by itself ([`solid`], [`trace`]); the rims of the solids become lines ([`line`]); and the
//! surface is painted, with what must stay readable stamped on last ([`bake`], [`face`]). No light is
//! baked. [`preview`] lights a drawing the way the game is meant to look.
//!
//! The same shapes, poses and paint make a body to be seen from all around ([`form`]), whose skin [`net`]
//! and [`web`] spin.

mod bake;
pub mod cast;
mod depth;
mod face;
pub mod form;
mod grain;
pub mod limb;
mod line;
mod look;
mod net;
pub mod pose;
pub mod preview;
pub mod shape;
pub mod sheet;
mod solid;
mod solve;
mod trace;
pub mod vec;
mod web;
mod whole;

pub use bake::{
    Baker, Drawing, Fire, Measured, PreviewLayers, PreviewPixel, Raster, Room, TextureQuad,
    measure, measure_way,
};
pub use cast::Part;
pub use line::Line;
pub use pose::drawings;
pub use sheet::{Bitmap, Cover, Palette, Texel};
pub use whole::{Baked, Baking, bake_model};

use content::Model;
use core_::geom::Dir8;

/// One drawing. For several of the same model, a [`Baker`] prepares it only once.
pub fn bake(model: &Model, clip: &str, frame: u16, view: Dir8, px: u16) -> Bitmap {
    Baker::new(model, px).bake(clip, frame, view)
}
