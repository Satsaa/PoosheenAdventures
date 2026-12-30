//! What every part of the world agrees on: geometry, randomness and the map format.
//! Nothing here knows any content, and nothing here draws.

pub mod area;
pub mod geom;
pub mod rng;
pub mod wire;

/// How many seeds a test tries: all of `most` in a full run, which `check.py --all` asks for, else a quarter.
pub fn trials(most: u64) -> u64 {
    if std::env::var_os("FULL").is_some() {
        most
    } else {
        most.div_ceil(4)
    }
}

pub use area::{
    Area, AreaKind, Building, Cell, FLOORS, Form, Gate, Grown, Link, Opening, Placed, Stand, Tile,
    World, feet, floor_above, join, rise,
};
pub use geom::{Dir8, Point, Tri};
pub use rng::Rng;
