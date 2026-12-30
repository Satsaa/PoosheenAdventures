//! Counts what there is in a world, and where.

use crate::guide::Mark;
use core_::{Area, Building, Form, Point, World};
use std::collections::BTreeMap;

/// Somewhere to go to: an area, a tile, and the number of the thing there.
pub type Spot = (u32, Point, Option<u32>);

/// Places told of each entry at most. More are left out evenly.
const SPOTS: usize = 64;
/// Of the places told of an entry, about so many that follow each other are far apart.
const APART: usize = 8;
/// Ground is found again and again, so one spot of it in a square of so many tiles is enough.
const PATCH: i32 = 24;

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub count: u32,
    pub spots: Vec<Spot>,
    /// Entries of the countries and places it is in, with how many are there.
    pub homes: BTreeMap<usize, u32>,
}

/// Which entries the numbers of a world stand for.
pub struct Numbers<'a> {
    /// By `Placed::thing`.
    pub things: Vec<Option<usize>>,
    pub materials: Vec<usize>,
    pub shells: Vec<usize>,
    pub biomes: Vec<usize>,
    /// The entry of the country a tile is in, by area and region.
    pub region: &'a dyn Fn(u32, u16) -> Option<usize>,
    /// The place a spot belongs to.
    pub inside: &'a dyn Fn(u32, Point) -> Option<usize>,
}

/// The country a region belongs to: the outermost it is a part of that has a name.
pub fn country(area: &Area, region: u16) -> Option<u16> {
    let mut at = region;
    // A part of a part of a part is as deep as it goes.
    for _ in 0..4 {
        let r = area.regions.get(usize::from(at))?;
        match r.parent {
            Some(p)
                if area
                    .regions
                    .get(usize::from(p))
                    .is_some_and(|p| !p.name.is_empty()) =>
            {
                at = p
            }
            _ => break,
        }
    }
    Some(at)
}

pub fn region_at(area: &Area, p: Point) -> Option<u16> {
    let own = area
        .has(p)
        .then(|| area.owner.get(area.index(p)))
        .flatten()?;
    country(area, own[2])
}

pub fn count(world: &World, numbers: &Numbers, entries: usize) -> Vec<Found> {
    let mut out = vec![Found::default(); entries];
    for (a, area) in world.areas.iter().enumerate() {
        let a = a as u32;
        // A part can have its own biome while still belonging to its country.
        let homes: Vec<[Option<usize>; 2]> = (0..area.regions.len() as u16)
            .map(|r| {
                let part = &area.regions[usize::from(r)];
                let biome = numbers.biomes.get(usize::from(part.biome)).copied();
                if let Some(b) = biome
                    && let Some(parent) = part.parent.and_then(|p| area.regions.get(usize::from(p)))
                    && parent.biome != part.biome
                {
                    // Country pages count the ordinary biomes separately.
                    out[b].count += 1;
                    out[b].spots.push((a, part.label, None));
                }
                [country(area, r).and_then(|r| (numbers.region)(a, r)), biome]
            })
            .collect();
        let mut add = |entry: usize, at: Point, thing: Option<u32>| {
            let f = &mut out[entry];
            f.count += 1;
            f.spots.push((a, at, thing));
            let own = area
                .has(at)
                .then(|| area.owner.get(area.index(at)))
                .flatten();
            let own = own.and_then(|o| homes.get(usize::from(o[2])));
            let inside = (numbers.inside)(a, at);
            for h in own.into_iter().flatten().flatten().chain(&inside) {
                *f.homes.entry(*h).or_default() += 1;
            }
        };
        for (i, t) in area.things.iter().enumerate() {
            if let Some(Some(e)) = numbers.things.get(usize::from(t.thing)) {
                add(*e, t.at, Some(i as u32));
            }
        }
        for b in &area.buildings {
            if let Some(e) = numbers.shells.get(usize::from(b.shell)) {
                // Its door says best where it is.
                let door = b.doors.first().map_or((0, b.h), |d| (d.0, d.1));
                let at = Point::new(b.at.x + i32::from(door.0), b.at.y + i32::from(door.1));
                add(*e, at, None);
            }
        }
        let mut met = vec![Point::new(i32::MIN, 0); numbers.materials.len()];
        for (i, tile) in area.tiles.iter().enumerate() {
            let c = tile.cells[2];
            let known = numbers.materials.get(usize::from(c.material));
            let Some(e) = known.filter(|_| c.form != Form::Void) else {
                continue;
            };
            out[*e].count += 1;
            let at = Point::new(i as i32 % area.w, i as i32 / area.w);
            let patch = Point::new(at.x / PATCH, at.y / PATCH);
            let before = &mut met[usize::from(c.material)];
            if *before != patch && tile.whole().is_some() {
                *before = patch;
                out[*e].spots.push((a, at, None));
            }
        }
    }
    out
}

/// Which place each spot belongs to: the areas inside of one, the grounds of a town, and the houses on them.
#[derive(Default)]
pub struct Grounds {
    areas: Vec<Option<usize>>,
    /// Area, the north-west and the south-east corner, and the number of the mark.
    towns: Vec<(u32, Point, Point, usize)>,
}

/// Tiles around the houses of a town that still are the town.
const EDGE: i32 = 4;
/// A town's mark stands this near to one of its houses.
const NEAR: i32 = 24;

impl Grounds {
    pub fn new(world: &World, marks: &[Mark]) -> Self {
        let mut out = Self {
            areas: vec![None; world.areas.len()],
            towns: Vec::new(),
        };
        for (i, m) in marks.iter().enumerate() {
            let (first, many) = m.inside;
            for a in first..first + many {
                if let Some(o) = out.areas.get_mut(a as usize) {
                    o.get_or_insert(i);
                }
            }
            if many > 0 || !m.sort.settlement() {
                continue;
            }
            let houses = &world.areas[m.at.0 as usize].buildings;
            let far = |b: &Building| {
                let middle = (
                    b.at.x + i32::from(b.w) / 2 - m.at.1.x,
                    b.at.y + i32::from(b.h) / 2 - m.at.1.y,
                );
                middle.0.abs().max(middle.1.abs())
            };
            let nearest = houses
                .iter()
                .filter(|b| far(b) <= NEAR)
                .min_by_key(|b| far(b));
            let Some(family) = nearest.map(|b| b.family) else {
                continue;
            };
            let own = houses.iter().filter(|b| b.family == family);
            let (mut low, mut high) = (m.at.1, m.at.1);
            for b in own {
                low = Point::new(low.x.min(b.at.x), low.y.min(b.at.y));
                let (x, y) = (b.at.x + i32::from(b.w), b.at.y + i32::from(b.h));
                high = Point::new(high.x.max(x), high.y.max(y));
            }
            let low = Point::new(low.x - EDGE, low.y - EDGE);
            let high = Point::new(high.x + EDGE, high.y + EDGE);
            out.towns.push((m.at.0, low, high, i));
        }
        // Whatever a door in a town leads to is in the town, and so on up its stairs.
        let open: Vec<bool> = world.areas.iter().map(|a| a.dim.is_none()).collect();
        for _ in 0..3 {
            for l in &world.links {
                for (from, to) in [(&l.from, &l.to), (&l.to, &l.from)] {
                    let to = to.0 as usize;
                    if out.areas[to].is_none() && !open[to] {
                        out.areas[to] = out.of(from.0, from.1);
                    }
                }
            }
        }
        out
    }

    /// The number of the mark a spot belongs to.
    pub fn of(&self, area: u32, at: Point) -> Option<usize> {
        let whole = self.areas.get(area as usize).copied().flatten();
        whole.or_else(|| {
            let own = self.towns.iter().find(|(a, low, high, _)| {
                *a == area && (low.x..=high.x).contains(&at.x) && (low.y..=high.y).contains(&at.y)
            });
            own.map(|t| t.3)
        })
    }
}

/// Leaves so many spots that a page can hold them, but for entries that need them all, and puts them in an order in
/// which the next is not beside the last.
pub fn thin(found: &mut [Found], whole: impl Fn(usize) -> bool) {
    for (i, f) in found.iter_mut().enumerate() {
        let n = f.spots.len();
        if n > SPOTS && !whole(i) {
            f.spots = (0..SPOTS).map(|i| f.spots[i * n / SPOTS]).collect();
        }
        let spots = std::mem::take(&mut f.spots);
        let step = spots.len().div_ceil(APART).max(1);
        let turns = (0..step).flat_map(|from| spots[from..].iter().step_by(step));
        f.spots = turns.copied().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_place_is_not_beside_the_last() {
        let of = |n: i32| Found {
            spots: (0..n).map(|x| (0, Point::new(x, 0), None)).collect(),
            ..Found::default()
        };
        let mut found = [of(0), of(1), of(40), of(100), of(100)];
        thin(&mut found, |i| i == 4);
        let many: Vec<usize> = found.iter().map(|f| f.spots.len()).collect();
        assert_eq!(many, [0, 1, 40, SPOTS, 100]);
        for f in &found {
            let mut all: Vec<i32> = f.spots.iter().map(|s| s.1.x).collect();
            let mut first = all.iter().take(5).zip(all.iter().skip(1).take(4));
            assert!(first.all(|(a, b)| b - a > 4), "{all:?}");
            all.sort_unstable();
            all.dedup();
            assert_eq!(all.len(), f.spots.len(), "one is there twice");
        }
    }
}
