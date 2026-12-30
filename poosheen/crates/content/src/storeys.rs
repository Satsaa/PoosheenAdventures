//! From floor to floor: where a way leads, seen from one of its ends, and what one climbs in the rooms of a house.

use crate::{Content, Ref, Thing};
use core_::{Point, World, rise};
use serde::Deserialize;
use std::collections::HashMap;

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

/// What a thing says by its tags of where one goes by it.
fn said(tag: &str) -> Option<Leads> {
    match tag {
        "stairs-up" | "ladder-up" | "hidden-ladder" => Some(Leads::Up),
        "stairs-down" | "hatch" | "hidden-hatch" | "way-down" => Some(Leads::Down),
        _ => [Leads::Up, Leads::Down]
            .into_iter()
            .find(|l| Climb::ALL.iter().any(|c| c.tag(*l) == Some(tag))),
    }
}

/// Where a thing says it leads, whatever it is joined to.
pub fn told(thing: &Thing) -> Option<Leads> {
    thing.tags.iter().find_map(|t| said(&t.0))
}

/// The tiles of what one goes by at a tile, from the north-west one to the south-east one: a wide stair is all of a stair.
pub fn spread(area: &core_::Area, content: &Content, p: Point) -> (Point, Point) {
    let far = |t: &core_::Placed| {
        let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
        Point::new(t.at.x + w - 1, t.at.y + h - 1)
    };
    let on = |t: &&core_::Placed| {
        let e = far(t);
        (t.at.x..=e.x).contains(&p.x) && (t.at.y..=e.y).contains(&p.y)
    };
    let leads = |t: &&core_::Placed| {
        let i = usize::from(t.thing);
        i < content.things.len() && told(&content.things[Ref::new(t.thing)]).is_some()
    };
    let stair = area.things.iter().filter(on).find(leads);
    stair.map_or((p, p), |t| (t.at, far(t)))
}

/// Where one gets from each tile of an area that a link begins or ends on.
pub fn ways(world: &World, content: &Content, area: usize) -> HashMap<Point, Leads> {
    let both = |l: &core_::Link| [(l.from, l.to), (l.to, l.from)];
    let ends = world.links.iter().flat_map(both);
    ends.filter(|(own, _)| own.0 as usize == area)
        .map(|(own, other)| (own.1, leads(world, content, own, other)))
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Area, AreaKind, Link};

    #[test]
    fn a_way_leads_back_to_where_it_came_from() {
        let content = Content::embedded().expect("content");
        let area = |floor: i8| Area {
            floor,
            ..Area::new("a room", AreaKind::Built, 4, 4)
        };
        let (here, there) = ((0, Point::new(1, 1)), (1, Point::new(2, 1)));
        for (from, to, leads_to) in [
            (1, 1, Leads::Level),
            (1, 2, Leads::Up),
            (-1, 1, Leads::Up),
            (1, -1, Leads::Down),
            (-1, -2, Leads::Down),
        ] {
            let world = World {
                areas: vec![area(from), area(to)],
                links: vec![Link {
                    from: here,
                    to: there,
                    back: true,
                }],
                ..World::default()
            };
            assert_eq!(leads(&world, &content, here, there), leads_to);
            assert_eq!(ways(&world, &content, 0)[&here.1], leads_to);
            assert_eq!(ways(&world, &content, 1)[&there.1], leads_to.back());
        }
    }

    /// What stands at either end of what one climbs says the same as the floors do.
    #[test]
    fn what_one_climbs_says_where_it_leads() {
        let content = Content::embedded().expect("content");
        for (climb, leads) in Climb::ALL
            .iter()
            .flat_map(|c| [(c, Leads::Up), (c, Leads::Down)])
        {
            let tag = climb.tag(leads).expect("a tag");
            let has = |t: &Thing| t.tags.iter().any(|x| x.0 == tag);
            let thing = content.things.iter().find(|t| has(t.2)).expect(tag);
            assert_eq!(told(thing.2), Some(leads), "{tag}");
        }
    }
}
