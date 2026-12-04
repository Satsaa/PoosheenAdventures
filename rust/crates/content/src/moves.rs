//! THE MOVE REGISTRY: one entry per way of getting from one tile to another that is not walking.
//! An entry says where the move starts, the shape of what it reaches, what it may pass over, what
//! it must land on, and what it asks of the player. `gen::reach` turns an entry into landing tiles;
//! play, zone building and the route check all use that one function, so adding a range-based move
//! is an entry here (and, for a new shape, one arm there).
//!
//! What stops a move: a solid tile it may not pass over, ground more than `step` levels above or
//! below its origin, another region of the map, and the gates the caller marks as blocked.

use crate::tiles::TileIs;
use pcore::items::ItemId;
use pcore::types::{GateKind, PlaceStyle, Req};

/// Where a move starts or lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// any free floor: on foot, or a landing anywhere in reach
    Floor,
    /// on an object of this style (an anchor), such as a launch flower
    Anchor(PlaceStyle),
}

/// The tiles a move reaches from its origin, on a clear line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveShape {
    /// every tile within this distance (Euclidean, centre to centre): free aim
    Disc(i32),
    /// straight lines out from the origin, four (`cardinal`) or eight of them. A ray that must
    /// land on an anchor ends at the first one it meets.
    Rays { range: i32, cardinal: bool },
}

impl MoveShape {
    /// No tile further than this along either axis is ever reached.
    pub const fn range(self) -> i32 {
        match self {
            MoveShape::Disc(range) | MoveShape::Rays { range, .. } => range,
        }
    }
}

/// How the player travels along a move on the map: seconds, height of the arc in tiles, and
/// whether the player fades out at the end (pulled into the anchor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub secs: f64,
    pub arc: f64,
    pub fades: bool,
}

/// A move of the registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub id: MoveId,
    pub name: &'static str,
    pub from: Spot,
    pub shape: MoveShape,
    /// grounds a move passes over (no higher than its origin) besides floor within `step` levels
    pub over: &'static [TileIs],
    /// how far floor it passes over or lands on may lie above or below its origin, in levels
    pub step: u8,
    pub lands: Spot,
    /// the item it needs, if any (the requirement of a logic edge it makes)
    pub needs: Option<ItemId>,
    pub flight: Flight,
    /// the button that starts aiming it
    pub start: &'static str,
    /// shown while aiming; `{range}` is the shape's range
    pub hint: &'static str,
}

impl Move {
    /// What the player needs to use it.
    pub fn req(&self) -> Req {
        self.needs.map_or(Req::None, |item| pcore::req::has(item, None))
    }
    /// The gate kind of a logic edge it makes: the gate its item opens, else open ground.
    pub fn gate(&self) -> GateKind {
        self.needs.and_then(|item| item.def().gate).map_or(GateKind::Open, |g| g.kind)
    }
    /// The aiming hint with its range filled in.
    pub fn aim_hint(&self) -> String {
        self.hint.replace("{range}", &self.shape.range().to_string())
    }
}

const GAPS: &[TileIs] = &[TileIs::Liquid, TileIs::Gap];

pcore::registry! {
    /// A move of the registry, by its name.
    MoveId;
    /// Every move.
    MOVES: [Move] {
        LaunchFlower = "launch-flower" {
            name: "Launch flower",
            from: Spot::Anchor(PlaceStyle::LaunchFlower),
            shape: MoveShape::Disc(4),
            over: GAPS,
            step: 1,
            lands: Spot::Floor,
            needs: None,
            flight: Flight { secs: 0.75, arc: 1.0, fades: false },
            start: "Burrow into flower",
            hint: "Inside the flower. Choose a landing within {range} tiles.",
        },
        Hookshot = "hookshot" {
            name: "Hookshot",
            from: Spot::Floor,
            shape: MoveShape::Rays { range: 5, cardinal: true },
            over: GAPS,
            step: 1,
            lands: Spot::Anchor(PlaceStyle::LaunchFlower),
            needs: Some(ItemId::Hookshot),
            flight: Flight { secs: 0.35, arc: 0.0, fades: true },
            start: "Aim Hookshot from here",
            hint: "Choose a highlighted flower in a straight line within {range} tiles. It will pull you inside.",
        },
    }
}

/// The moves that start on an object of `style`.
pub fn moves_from(style: PlaceStyle) -> impl Iterator<Item = &'static Move> {
    MOVES.iter().filter(move |m| m.from == Spot::Anchor(style))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_are_indexed_and_their_requirements_follow_their_items() {
        for (k, m) in MOVES.iter().enumerate() {
            assert_eq!(m.id as usize, k);
            assert!(m.shape.range() > 0 && !m.name.is_empty());
        }
        assert_eq!(MoveId::LaunchFlower.def().req(), Req::None);
        assert_eq!(MoveId::Hookshot.def().req(), pcore::req::has(ItemId::Hookshot, None));
        assert_eq!(MoveId::Hookshot.def().gate(), GateKind::Chasm);
        assert_eq!(MoveId::LaunchFlower.def().gate(), GateKind::Open);
        assert_eq!(moves_from(PlaceStyle::LaunchFlower).map(|m| m.id).collect::<Vec<_>>(), [MoveId::LaunchFlower]);
        assert!(MoveId::Hookshot.def().aim_hint().contains("within 5 tiles"));
    }
}
