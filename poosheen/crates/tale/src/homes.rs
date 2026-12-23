//! Who is up in which house, for the windows of a town.

use crate::people::{Person, Whereabouts};
use crate::{Facts, Tale};
use content::{Content, Ref};
use core_::{Building, Point, Rng, World};
use std::collections::BTreeMap;

/// Share of the sleeping houses where a small light is left on.
const NIGHT_LIGHT: f64 = 0.6;

/// What burns for those who are still out.
const LEFT_ON: f32 = 0.14;

/// Share of the houses that nobody knows anything of where nobody lives.
const EMPTY: f64 = 0.12;

/// Which building of which area leads to an area.
pub struct Homes {
    /// By the area inside: the area it stands in, and its number there.
    of: BTreeMap<u32, (u32, u32)>,
    /// By the area inside, how many live there or work there at once.
    room: BTreeMap<u32, u32>,
}

impl Homes {
    pub fn new(world: &World, facts: &Facts, people: &[Person]) -> Self {
        let mut of = BTreeMap::new();
        for l in &world.links {
            for (from, to) in [(l.from, l.to), (l.to, l.from)] {
                let all = world.areas[from.0 as usize].buildings.iter();
                let door = |b: &Building| {
                    let at = |(x, y): &(_, _)| {
                        Point::new(b.at.x + i32::from(*x), b.at.y + i32::from(*y))
                    };
                    // One goes in before the door or in it.
                    b.doors
                        .iter()
                        .map(at)
                        .any(|d| d.x == from.1.x && (d.y - from.1.y).abs() <= 1)
                };
                if let Some(i) = all.into_iter().position(door) {
                    of.entry(to.0).or_insert((from.0, i as u32));
                }
            }
        }
        let mut room: BTreeMap<u32, u32> = BTreeMap::new();
        for p in people {
            if let Some(s) = facts.places[p.home as usize].spots.first() {
                *room.entry(s.area).or_default() += 1;
            }
        }
        Self { of, room }
    }

    /// How much of each building of an area is awake at an hour of the day, with everybody where they are.
    pub fn awake(
        &self,
        area: u32,
        world: &World,
        tale: &Tale,
        folk: &[Whereabouts],
        hour: f32,
    ) -> Vec<f32> {
        let (facts, content) = (&tale.facts, tale.content);
        let mut known: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
        for w in folk.iter().filter(|w| w.walks.is_none()) {
            if let Some(s) = facts.spot(w.place, w.stand) {
                let (up, asleep) = known.entry(s.area).or_default();
                *(if w.asleep { asleep } else { up }) += 1;
            }
        }
        let all = &world.areas[area as usize].buildings;
        let mut out: Vec<f32> = all.iter().map(|b| stranger(b, hour, content)).collect();
        for (inside, (_, i)) in self.of.iter().filter(|h| h.1.0 == area) {
            let (up, asleep) = known.get(inside).copied().unwrap_or_default();
            let room = self.room.get(inside).copied().unwrap_or(0);
            // Nobody knows who sweeps a shop when it is shut, only that somebody does.
            if room + up + asleep == 0 {
                continue;
            }
            let b = &all[*i as usize];
            out[*i as usize] = if up > 0 {
                0.4 + 0.6 * (up as f32 / room.max(2) as f32).min(1.0)
            } else if asleep > 0 {
                night_light(b, content)
            } else {
                night_light(b, content).max(LEFT_ON)
            };
        }
        out
    }
}

/// What burns in a house where all sleep: as much as is usual for its sort, or in some a small light.
fn night_light(b: &Building, content: &Content) -> f32 {
    let known = usize::from(b.shell) < content.shells.len();
    let usual = if known {
        content.shells[Ref::new(b.shell)].night
    } else {
        0.0
    };
    let on = Rng::new(u64::from(b.seed))
        .fork("night-light")
        .chance(NIGHT_LIGHT);
    usual.max(if on { 0.09 } else { 0.0 })
}

/// A house of which nothing is known keeps hours of its own, in halves.
fn stranger(b: &Building, hour: f32, content: &Content) -> f32 {
    let mut r = Rng::new(u64::from(b.seed)).fork("hours");
    if b.ruin > 0 || r.chance(EMPTY) {
        return 0.0;
    }
    let mut halves = |from: f64, to: f64| (r.range(from, to) * 2.0).round() as f32 / 2.0;
    let (up, bed) = (halves(5.0, 7.5), halves(21.0, 25.0));
    if hour >= up && hour < bed || hour + 24.0 < bed {
        0.4 + 0.6 * r.unit() as f32
    } else {
        night_light(b, content)
    }
}
