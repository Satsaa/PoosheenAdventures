//! Port of `demo/src/render/bake`. See rust/PLAN.md and rust/PORTING.md.
//!
//! One module per TS module (`models.ts` is split by responsibility into models, objects, entrances
//! and fixtures; `ground.ts` into ground and ground_pieces). `parity` holds the canonical values the
//! parity stages dump.

pub mod char_atlas;
pub mod creatures;
mod entrances;
mod fixtures;
pub mod ground;
pub mod ground_pieces;
pub mod index;
pub mod models;
pub mod objects;
pub mod parity;
pub mod parity_walls;
pub mod sdf;
pub mod sheet;
pub mod walls;

pub use index::{bake_atlas, SpriteSheet, SPRITE_SCALES};
pub use parity::parity_bake;
pub use sheet::{AssetSheet, Frame, Sprite};
