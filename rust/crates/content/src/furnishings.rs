//! Room-use recipes. Furniture occupies surveyed free-floor slots, never authored coordinates.
use crate::D;
use canon::Canon;

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub enum RoomUse {
    Chamber,
    Natural,
    Hall,
    Boss,
    Home,
    Shop,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FurnitureSlot {
    Wall,
    Corner,
    Center,
    BackRow { widths: &'static [usize], depth: usize },
    Pair,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FurniturePool {
    Theme,
    Ceremonial,
    Props(&'static [(u8, f64)]),
}
#[derive(Clone, Copy, Debug)]
pub struct Furnishing {
    pub slot: FurnitureSlot,
    pub pool: FurniturePool,
    /// Number of individual pieces (or pairs) at scenery = 1.
    pub count: usize,
}
use FurniturePool::*;
use FurnitureSlot::*;
const CLUTTER: Furnishing = Furnishing {
    slot: Wall,
    pool: Theme,
    count: 4,
};
const PAIR: Furnishing = Furnishing {
    slot: Pair,
    pool: Ceremonial,
    count: 2,
};
pub fn furnishings(kind: RoomUse) -> &'static [Furnishing] {
    match kind {
        RoomUse::Chamber | RoomUse::Natural => &[CLUTTER],
        RoomUse::Hall => &[PAIR, Furnishing { count: 2, ..CLUTTER }],
        RoomUse::Boss => &[PAIR, Furnishing { count: 2, ..CLUTTER }],
        RoomUse::Home => &[
            Furnishing {
                slot: Corner,
                pool: Props(&[(D::BED, 1.0)]),
                count: 1,
            },
            Furnishing {
                slot: Wall,
                pool: Props(&[(D::SHELF, 1.0)]),
                count: 2,
            },
            Furnishing {
                slot: Wall,
                pool: Props(&[(D::TABLE, 1.0)]),
                count: 1,
            },
            Furnishing {
                slot: Center,
                pool: Props(&[(D::RUG, 1.0)]),
                count: 1,
            },
            Furnishing { count: 2, ..CLUTTER },
        ],
        RoomUse::Shop => &[
            Furnishing {
                slot: BackRow { widths: &[3, 2, 1], depth: 3 },
                pool: Props(&[(D::COUNTER, 1.0)]),
                count: 1,
            },
            // Fill the scarce corner slots before shelves use the rest of the perimeter.
            Furnishing {
                slot: Corner,
                pool: Props(&[(D::CRATE, 1.0)]),
                count: 2,
            },
            Furnishing {
                slot: Wall,
                pool: Props(&[(D::SHELF, 1.0)]),
                count: 3,
            },
            Furnishing {
                slot: Center,
                pool: Props(&[(D::RUG, 1.0)]),
                count: 1,
            },
        ],
    }
}
