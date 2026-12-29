//! From floor to floor: where a way leads, seen from one of its ends, and what one climbs in the rooms of a house.

use crate::{Content, Ref, Thing};
use core_::{Point, World};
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
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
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

/// Where one gets from each tile of an area that a link begins or ends on.
pub fn ways(world: &World, content: &Content, area: usize) -> HashMap<Point, Leads> {
    let both = |l: &core_::Link| [(l.from, l.to), (l.to, l.from)];
    let ends = world.links.iter().flat_map(both);
    ends.filter(|(own, _)| own.0 as usize == area)
        .map(|(own, other)| (own.1, leads(world, content, own, other)))
        .collect()
}

/// Where one gets from one end of a link to the other. This alone decides what is seen in every door, gate and mouth,
/// and which way the map points. Floors have no numbers of their own yet: what stands at the ends tells.
pub fn leads(world: &World, content: &Content, from: (u32, Point), to: (u32, Point)) -> Leads {
    let at = |end: (u32, Point)| {
        let things = &world.areas.get(end.0 as usize)?.things;
        things
            .iter()
            .filter(|t| t.at == end.1 && usize::from(t.thing) < content.things.len())
            .find_map(|t| told(&content.things[Ref::new(t.thing)]))
    };
    at(from)
        .or_else(|| at(to).map(Leads::back))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Area, AreaKind, Dir8, Link, Placed};

    #[test]
    fn a_way_leads_back_to_where_it_came_from() {
        let content = Content::embedded().expect("content");
        let area = |tag: Option<&str>| {
            let mut area = Area::new("a room", AreaKind::Built, 4, 4);
            let thing = tag.map(|tag| {
                content
                    .things
                    .iter()
                    .find(|t| t.2.tags.iter().any(|x| x.0 == tag))
                    .expect(tag)
            });
            area.things.extend(thing.map(|t| Placed {
                thing: t.0.index,
                at: Point::new(1, 1),
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                seed: 1,
                role: None,
            }));
            area
        };
        let (here, there) = ((0, Point::new(1, 1)), (1, Point::new(1, 1)));
        let climbs = |l| Climb::ALL.into_iter().filter_map(move |c| c.tag(l));
        let up = climbs(Leads::Up)
            .chain(["stairs-up"])
            .map(|t| (t, Leads::Up));
        let down = climbs(Leads::Down)
            .chain(["stairs-down"])
            .map(|t| (t, Leads::Down));
        let level = [("archway", Leads::Level)];
        for (tag, leads_to) in up.chain(down).chain(level) {
            let world = World {
                areas: vec![area(Some(tag)), area(None)],
                links: vec![Link {
                    from: here,
                    to: there,
                    back: true,
                }],
                ..World::default()
            };
            assert_eq!(leads(&world, &content, here, there), leads_to, "{tag}");
            assert_eq!(
                leads(&world, &content, there, here),
                leads_to.back(),
                "{tag}"
            );
            assert_eq!(ways(&world, &content, 1)[&there.1], leads_to.back());
        }
    }
}
