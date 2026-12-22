//! What every part of the world agrees on: geometry, randomness and the map format.
//! Nothing here knows any content, and nothing here draws.

pub mod area;
pub mod geom;
pub mod rng;
pub mod wire;

pub use area::{Area, AreaKind, Building, Cell, Form, Grown, Link, Placed, Tile, World};
pub use geom::{Dir8, Point, Tri};
pub use rng::Rng;
