//! THE MOTIF REGISTRY: one entry per room feature or puzzle a room can be given. An entry says what
//! the motif is for (its intent), what it needs from a room (its size, what comes into it, what the
//! player is sure to carry there), how often each kind of place picks it, and what its liquids and
//! gaps are made of. `gen::motifs` holds each entry's fit test and paint, and picks among the
//! entries that fit; adding a feature is an entry here and its paint there.
//!
//! How a room is given its motif: first every `Roll` motif that fits is tried in registry order,
//! each with its chance (the first one that paints ends the choice); then one `Weight` motif that
//! fits is drawn by weight. A motif whose paint finds no room, or no motif at all, leaves the room
//! plain.

use crate::moves::MoveId;
use crate::ids::T;
use pcore::types::PlaceStyle;

/// What a motif does for the room.
///
/// A future intent, not built: `CauseEffect`, a switch, torch or block in one place that opens or
/// changes something in another (a flag item for the solver, so it needs no change).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    /// looks only: the room stays one walk
    Decor,
    /// splits the room into sides joined only by a move
    Barrier,
    /// makes the room's treasure take a move to reach
    Reward,
}

/// The kind of place a weight is for: a style of interior (any, when `None`), and whether the room
/// is alone on its map (`Some(false)`: one of several rooms; any, when `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub style: Option<PlaceStyle>,
    pub lone: Option<bool>,
}

impl Kind {
    pub const ANY: Kind = Kind { style: None, lone: None };
    pub const fn style(s: PlaceStyle) -> Kind {
        Kind { style: Some(s), lone: None }
    }
    pub fn holds(self, style: PlaceStyle, lone: bool) -> bool {
        self.style.is_none_or(|s| s == style) && self.lone.is_none_or(|l| l == lone)
    }
}

/// How often a kind of place picks a motif: the first row whose kind holds gives it; none, 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// tried before the weighted draw, with this chance
    Roll(&'static [(Kind, f64)]),
    /// drawn by weight among the weighted motifs that fit
    Weight(&'static [(Kind, f64)]),
}

impl Pick {
    pub fn rows(self) -> &'static [(Kind, f64)] {
        match self {
            Pick::Roll(rows) | Pick::Weight(rows) => rows,
        }
    }
    /// The chance or weight for a room of this style, alone on its map or not.
    pub fn weight(self, style: PlaceStyle, lone: bool) -> f64 {
        self.rows().iter().find(|(k, _)| k.holds(style, lone)).map_or(0.0, |&(_, w)| w)
    }
}

/// What a motif needs from a room. (Where its doors must be is geometry: its fit test asks.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// the least inner size, in tiles
    pub w: i64,
    pub h: i64,
    /// no stairs come into the room
    pub no_stairs: bool,
    /// the interior allows raised floors
    pub heights: bool,
    /// the room is a dead end costly enough to hold the best treasure: a heart piece, behind a key
    /// or a tool (`gen::slots`); a puzzle guards nothing cheaper
    pub treasure: bool,
    /// the room holds a chest, and the motif says where it stands: ground the motif sets apart (a
    /// ledge) is somewhere to go only with something on it
    pub reward: bool,
    /// it crosses by one of these moves, the first the player can use there (free, or sure to be
    /// carried there); empty: no move
    pub moves: &'static [MoveId],
}

impl Fit {
    const SOME: Fit = Fit { w: 0, h: 0, no_stairs: false, heights: false, treasure: false, reward: false, moves: &[] };
    /// a roomy room: space for a feature in its middle, and no stairs in its way
    const ROOMY: Fit = Fit { w: 7, h: 6, no_stairs: true, ..Fit::SOME };
}

/// What a motif's liquid or gap is made of, and the ground of the land it leaves in it (the room's
/// floor, when `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub tile: u8,
    pub island: Option<u8>,
}

/// The fills a motif chooses from, and the one it takes in an interior entered from a magma cave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fills {
    pub plain: &'static [Fill],
    pub molten: Option<Fill>,
}

/// A motif of the registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motif {
    pub id: MotifId,
    pub name: &'static str,
    pub intent: Intent,
    pub fit: Fit,
    pub pick: Pick,
    pub fills: Fills,
}

impl Motif {
    /// The fill for an interior, molten or not, choosing among the plain ones by `pick`.
    pub fn fill(&self, molten: bool, pick: impl FnOnce(usize) -> usize) -> Option<Fill> {
        match (molten, self.fills.molten) {
            (true, Some(f)) => Some(f),
            _ if self.fills.plain.len() > 1 => Some(self.fills.plain[pick(self.fills.plain.len())]),
            _ => self.fills.plain.first().copied(),
        }
    }
}

const NONE: Fills = Fills { plain: &[], molten: None };
const LAVA: Fill = Fill { tile: T::LAVA, island: None };
const CHASM: Fill = Fill { tile: T::CHASM, island: Some(T::FLOATSTONE) };
const WATER: Fill = Fill { tile: T::WATER, island: None };
const DUNGEON: Kind = Kind::style(PlaceStyle::Dungeon);
const CAVE: Kind = Kind::style(PlaceStyle::Cave);
/// a grotto is a simple natural hollow: rounded, with stalagmites at most (its middle is the pedestal)
const GROTTO: Kind = Kind::style(PlaceStyle::Grotto);
/// one of several rooms on its map
const SHARED: Kind = Kind { style: None, lone: Some(false) };
/// a puzzle's crossing: the hookshot where the player is sure to carry it, else launch flowers
const CROSSINGS: &[MoveId] = &[MoveId::Hookshot, MoveId::LaunchFlower];

pcore::registry! {
    /// A motif of the registry, by its name.
    MotifId;
    /// Every motif. (The weighted ones are drawn in this order: keep it, or worlds change.)
    MOTIFS: [Motif] {
        IslandChest = "island-chest" {
            name: "Island chest",
            intent: Intent::Reward,
            fit: Fit { treasure: true, moves: CROSSINGS, ..Fit::ROOMY },
            pick: Pick::Roll(&[(DUNGEON, 0.6)]),
            fills: Fills { plain: &[CHASM, WATER], molten: Some(LAVA) },
        },
        SplitRoom = "split-room" {
            name: "Split room",
            intent: Intent::Barrier,
            fit: Fit { moves: CROSSINGS, ..Fit::ROOMY },
            pick: Pick::Roll(&[(DUNGEON, 0.25)]),
            fills: Fills { plain: &[CHASM, WATER], molten: Some(LAVA) },
        },
        FlowerChasm = "flower-chasm" {
            name: "Launch flower chasm",
            intent: Intent::Decor,
            fit: Fit { moves: &[MoveId::LaunchFlower], ..Fit::ROOMY },
            pick: Pick::Roll(&[(CAVE, 0.40), (DUNGEON, 0.40)]),
            fills: Fills { plain: &[CHASM], molten: None },
        },
        Notch = "notch" {
            name: "Notched corners",
            intent: Intent::Decor,
            fit: Fit { w: 6, h: 5, ..Fit::SOME },
            pick: Pick::Weight(&[(DUNGEON, 5.0)]),
            fills: NONE,
        },
        Plain = "plain" {
            name: "Plain",
            intent: Intent::Decor,
            fit: Fit::SOME,
            pick: Pick::Weight(&[(GROTTO, 1.0), (Kind::ANY, 2.0)]),
            fills: NONE,
        },
        Pillars = "pillars" {
            name: "Pillars",
            intent: Intent::Decor,
            fit: Fit::SOME,
            pick: Pick::Weight(&[(Kind::ANY, 3.0)]),
            fills: NONE,
        },
        Pool = "pool" {
            name: "Pool",
            intent: Intent::Decor,
            fit: Fit::ROOMY,
            pick: Pick::Weight(&[(CAVE, 2.5), (GROTTO, 0.0), (SHARED, 1.5)]),
            fills: Fills { plain: &[WATER], molten: Some(LAVA) },
        },
        Pit = "pit" {
            name: "Pit",
            intent: Intent::Decor,
            fit: Fit::ROOMY,
            pick: Pick::Weight(&[(CAVE, 0.0), (GROTTO, 0.0), (SHARED, 1.5)]),
            fills: Fills { plain: &[Fill { tile: T::DEEP, island: None }], molten: Some(LAVA) },
        },
        Corners = "corners" {
            name: "Cut corners",
            intent: Intent::Decor,
            fit: Fit::SOME,
            pick: Pick::Weight(&[(GROTTO, 3.0), (Kind::ANY, 2.0)]),
            fills: NONE,
        },
        Rows = "rows" {
            name: "Rows of pillars",
            intent: Intent::Decor,
            fit: Fit { w: 8, ..Fit::SOME },
            pick: Pick::Weight(&[(GROTTO, 0.0), (Kind::ANY, 2.0)]),
            fills: NONE,
        },
        Ledge = "ledge" {
            name: "Raised ledge",
            intent: Intent::Decor,
            fit: Fit { heights: true, reward: true, ..Fit::ROOMY },
            pick: Pick::Weight(&[(CAVE, 3.0), (GROTTO, 0.0), (Kind::ANY, 1.5)]),
            fills: NONE,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::{tile, TileIs};

    #[test]
    fn motifs_are_indexed_and_their_moves_cross_their_fills() {
        for (k, m) in MOTIFS.iter().enumerate() {
            assert_eq!(m.id as usize, k);
            assert!(!m.name.is_empty() && !m.pick.rows().is_empty());
            // a motif that crosses by a move fills its gap with what every one of its moves passes over
            let fills = m.fills.plain.iter().chain(m.fills.molten.iter());
            for f in fills {
                assert!(matches!(tile(f.tile).is, TileIs::Liquid | TileIs::Gap), "{}: {} is no gap", m.name, tile(f.tile).name);
                for mv in m.fit.moves {
                    assert!(mv.def().over.contains(&tile(f.tile).is), "{} cannot cross {}", mv.def().name, tile(f.tile).name);
                }
                assert!(f.island.is_none_or(|g| tile(g).is == TileIs::Floor));
            }
            // a puzzle crosses by a move; the free one comes last, so it is the fallback
            if m.intent != Intent::Decor {
                assert!(m.fit.moves.last().is_some_and(|mv| mv.def().needs.is_none()), "{}", m.name);
            }
        }
        assert_eq!(MotifId::Plain.def().pick.weight(PlaceStyle::Sanctum, true), 2.0);
        assert_eq!(MotifId::Pool.def().pick.weight(PlaceStyle::Dungeon, true), 0.0);
        assert_eq!(MotifId::Pool.def().pick.weight(PlaceStyle::Cave, true), 2.5);
        assert_eq!(MotifId::Pit.def().pick.weight(PlaceStyle::Cave, false), 0.0);
        assert_eq!(MotifId::Pit.def().pick.weight(PlaceStyle::Dungeon, false), 1.5);
        // a grotto is a simple hollow: no chasm of launch flowers, no rows of columns, no pit or pool under the pedestal
        for m in MOTIFS.iter().filter(|m| m.pick.weight(PlaceStyle::Grotto, true) > 0.0 || m.pick.weight(PlaceStyle::Grotto, false) > 0.0) {
            assert!(matches!(m.id, MotifId::Plain | MotifId::Pillars | MotifId::Corners), "a grotto may get {}", m.name);
        }
        assert_eq!(MotifId::Pool.def().fill(true, |_| 0), Some(LAVA));
        assert_eq!(MotifId::FlowerChasm.def().fill(true, |_| 0), Some(CHASM));
        assert_eq!(MotifId::IslandChest.def().fill(false, |n| n - 1), Some(WATER));
        assert_eq!(MotifId::SplitRoom.def().fill(true, |_| 0), Some(LAVA));
    }
}
