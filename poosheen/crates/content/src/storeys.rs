//! From floor to floor: where a way leads, seen from one of its ends, and what one climbs in the rooms of a house.

use crate::Content;
use core_::{Point, World, rise};
use serde::Deserialize;

/// Where a way leads, against the floor one stands on.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub enum Leads {
    /// To the next room, or into a house or a cave at the height of its door.
    #[default]
    Level,
    Up,
    Down,
}

core_::wire_choices! {
    Leads {
        0 Level,
        1 Up,
        2 Down,
    }
}

impl Leads {
    /// As it is from the other end.
    pub const fn back(self) -> Self {
        match self {
            Self::Level => Self::Level,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
}

/// What joins two floors of a house within its rooms. At either end stands the thing that is tagged with
/// [`Climb::tag`]: how much room that takes is its `size` in the content.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deserialize)]
pub enum Climb {
    /// A straight flight along the north wall.
    Flight,
    Spiral,
    /// Rough wood and rope, for those who have no better.
    Ladder,
}

impl Climb {
    pub const ALL: [Self; 3] = [Self::Flight, Self::Spiral, Self::Ladder];

    /// What the thing is tagged with that stands where one goes this way. Nothing leads level.
    pub const fn tag(self, leads: Leads) -> Option<&'static str> {
        match (self, leads) {
            (_, Leads::Level) => None,
            (Self::Flight, Leads::Up) => Some("flight-up"),
            (Self::Flight, Leads::Down) => Some("flight-down"),
            (Self::Spiral, Leads::Up) => Some("spiral-up"),
            (Self::Spiral, Leads::Down) => Some("spiral-down"),
            (Self::Ladder, Leads::Up) => Some("house-ladder-up"),
            (Self::Ladder, Leads::Down) => Some("house-ladder-down"),
        }
    }
}

/// Where one gets from one end of a link to the other. This alone decides what is seen in every door, gate and mouth,
/// and which way the map points.
pub fn leads(world: &World, _: &Content, from: (u32, Point), to: (u32, Point)) -> Leads {
    let floor = |end: (u32, Point)| world.areas.get(end.0 as usize).map_or(1, |a| a.floor);
    match rise(floor(from), floor(to)) {
        0 => Leads::Level,
        up if up > 0 => Leads::Up,
        _ => Leads::Down,
    }
}
