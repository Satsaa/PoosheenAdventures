//! Which countries have magic in the ground, the lines it runs along from one of its places to the next, and what it
//! does to those who live near it.

use crate::build::apart;
use crate::dress::{parts, place};
use crate::field::{Field, NONE};
use crate::plan::Plan;
use crate::scenes::Staged;
use content::creature::Variant;
use content::{Content, Magic, Ref, weigh};
use core_::{Area, Point, Rng};
use life::Species;
use pact::Use;
use std::collections::{BTreeMap, BTreeSet};

/// Gives some countries a magic, one at most: the more of them the more there is to be, 1 being usual. Their ground carries its word from then on, for all that asks where it is.
pub fn settle(fields: &mut [Field], content: &Content, rng: &Rng, much: f32) {
    let rng = rng.fork("magic");
    for (k, f) in fields.iter_mut().enumerate() {
        let of = |i: usize| {
            let r = &f.area.regions[i];
            // Parts of a country are of one mind.
            if r.parent.is_some() {
                return None;
            }
            let tags = &content.biomes[Ref::new(r.biome)].tags;
            let has = |w: &str| tags.iter().any(|t| t.0 == w) || f.sky && w == "sky";
            let likely = content
                .magics
                .iter()
                .map(|(.., m)| f64::from(m.often * much) * weigh(&m.at, has));
            let mut r = rng.nth(k as u64).nth(i as u64);
            // The last one is none.
            let n = r.weighted(likely.chain([1.0]).collect::<Vec<_>>())?;
            (n < content.magics.len()).then(|| Ref::new(n as u16))
        };
        f.magic = (0..f.area.regions.len()).map(of).collect();
    }
}

/// Lays the lines of scenes that have one: to the nearest other with the same, each pair of groups once, or else to
/// a way close by. So whoever finds a line finds what is at its end.
pub fn lines(plan: &mut Plan, staged: &[Staged]) {
    let content = plan.content;
    let rng = plan.rng.fork("lines");
    let ends: Vec<(usize, content::Line, Point)> = staged
        .iter()
        .filter_map(|s| Some((s.field, content.scenes[s.scene].line?, s.at)))
        .collect();
    let mut group: Vec<usize> = (0..ends.len()).collect();
    let mut taken: BTreeMap<usize, BTreeSet<Point>> = BTreeMap::new();
    for i in 0..ends.len() {
        let (field, line, from) = ends[i];
        let near = (0..ends.len())
            .filter(|j| ends[*j].0 == field && ends[*j].1.of == line.of && group[*j] != group[i])
            .map(|j| (apart(from, ends[j].2), j))
            .filter(|(far, _)| *far <= i32::from(line.far))
            .min();
        let f = &mut plan.fields[field];
        let to = if let Some((_, j)) = near {
            let (old, new) = (group[j], group[i]);
            group
                .iter_mut()
                .filter(|g| **g == old)
                .for_each(|g| *g = new);
            ends[j].2
        } else if (0..ends.len()).any(|j| j != i && group[j] == group[i]) {
            continue;
        } else {
            let Some(p) = passing(f, from, i32::from(line.far)) else {
                continue;
            };
            p
        };
        let known = taken
            .entry(field)
            .or_insert_with(|| f.area.things.iter().map(|t| t.at).collect());
        let behind = f.behind(content);
        let mut r = rng.nth(i as u64);
        let slant_first = r.chance(0.5);
        for (n, p) in between(from, to, slant_first).into_iter().enumerate() {
            let due = n % usize::from(line.every.max(1)) == 0;
            // Over water, walls and doorsteps it goes unseen, and behind houses.
            let open = f.zone_at(p) != NONE
                && !behind.contains(&p)
                && match f.use_at(p) {
                    Use::Free => true,
                    Use::Keep => !parts(f, p, 1, 1),
                    Use::Taken => false,
                };
            if due && open && apart(p, from) > 2 && known.insert(p) {
                place(f, content, line.of, p, r.next_u64());
            }
        }
    }
}

/// The nearest tile people walk by, but not one of the place itself.
fn passing(f: &Field, from: Point, far: i32) -> Option<Point> {
    const OWN: i32 = 7;
    let mut best: Option<(i32, Point)> = None;
    for y in from.y - far..=from.y + far {
        for x in from.x - far..=from.x + far {
            let p = Point::new(x, y);
            let d = apart(from, p);
            if d > OWN && f.use_at(p) == Use::Keep && best.is_none_or(|b| d < b.0) {
                best = Some((d, p));
            }
        }
    }
    best.map(|b| b.1)
}

/// Tiles from one to another, with one bend: straight along the tiles and along their diagonals.
fn between(a: Point, b: Point, slant_first: bool) -> Vec<Point> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (slant, all) = (dx.abs().min(dy.abs()), dx.abs().max(dy.abs()));
    let mut p = a;
    let mut out = vec![p];
    for i in 0..all {
        let on_slant = if slant_first {
            i < slant
        } else {
            i >= all - slant
        };
        if on_slant || dx.abs() >= dy.abs() {
            p.x += dx.signum();
        }
        if on_slant || dy.abs() > dx.abs() {
            p.y += dy.signum();
        }
        out.push(p);
    }
    out
}

/// The magic on the ground of an area, and what becomes of those who live on it.
pub struct Touch {
    across: i32,
    much: Vec<(u8, u8)>,
    /// By magic.
    makes: Vec<Vec<Ref<Variant>>>,
}

impl Touch {
    pub fn of(area: &Area, content: &Content) -> Self {
        let makes = |m: Ref<Magic>| {
            let own = content
                .variants
                .iter()
                .filter(move |(.., v)| v.of == Some(m));
            own.map(|v| v.0).collect()
        };
        Self {
            across: area.w,
            much: content::magic::auras(area, &content.things),
            makes: content.magics.iter().map(|m| makes(m.0)).collect(),
        }
    }

    /// Somebody as they are after having lived at a tile. The stronger it is there, the likelier they have changed.
    pub fn on(
        &self,
        who: &Species,
        at: Point,
        rng: &mut Rng,
        content: &Content,
    ) -> Option<Species> {
        let (much, of) = *self.much.get((at.y * self.across + at.x) as usize)?;
        if who.variant.is_some() || !rng.chance(f64::from(much) / 255.0 * 1.6) {
            return None;
        }
        let v = rng.pick(self.makes.get(usize::from(of))?)?;
        Some(who.varied(*v, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_gets_there_without_a_gap() {
        for (x, y) in [(9, 0), (0, -7), (5, 5), (-8, 3), (2, 11), (-4, -9)] {
            for slant in [false, true] {
                let to = Point::new(x, y);
                let way = between(Point::new(0, 0), to, slant);
                assert_eq!(way.last(), Some(&to));
                assert!(way.windows(2).all(|w| apart(w[0], w[1]) == 1), "{way:?}");
            }
        }
    }
}
