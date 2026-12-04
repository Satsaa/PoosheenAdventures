//! Port of `demo/src/core/shape.ts` (the terrain model) and `demo/src/core/tileset.ts` (the tile
//! table's checker). See rust/PLAN.md and rust/PORTING.md.
//!
//! Tile coordinates are `i32` (they go negative while a neighbourhood is walked), tile indices are
//! `usize`; a TS function that returns a tile index or -1 returns an `isize`. Heights, positions in
//! px and everything else the TS keeps in a `number` are `f64`.
pub mod boundary;
pub mod cloud_body;
pub mod cloud_edge;
pub mod shape;
pub mod tileset;
