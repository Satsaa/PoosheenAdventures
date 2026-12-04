//! Port of the CPU side of `demo/src/render` (see rust/PLAN.md and rust/PORTING.md): one module per
//! TS file (`lit/lights.ts` is `lights`, `lit/compose.ts` is `compose` + `compose_static`).
pub mod art_faces;
pub mod compose;
pub mod depth;
pub mod edges;
mod compose_static;
mod flat_material;
mod wall_tiles;
mod wall_material;
mod wall_contacts;
pub mod graphics;
pub mod lights;
pub mod objects;
pub mod overview;
pub mod palette;
pub mod particles;
pub mod props;
pub mod terrain;
pub mod terrain_art;
pub mod util;
pub mod water;
