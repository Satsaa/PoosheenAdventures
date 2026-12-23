//! Where within their tiles things of the wild stand. A thing's place follows from its seed, so a place is chosen by
//! choosing a seed: the best of a few, which is the one farthest from what stands around. That spreads them the way
//! plants do that share light and water: no rows, no two on one spot, and no even distance either.

use crate::field::Field;
use content::{Ref, Thing};
use core_::{Point, Rng};
use pact::Use;
use std::collections::BTreeMap;

/// Where things stand on the ground, in tiles, by the tile that is theirs.
#[derive(Default)]
pub struct Feet(BTreeMap<Point, [f32; 2]>);

/// How many places are looked at for each.
const TRIES: u64 = 7;
/// Farther than this apart they do not mind each other.
const APART: f32 = 1.3;
/// So far to its sides ground belongs to a tile alone. Beyond it a thing leans over the next.
const OWN: f32 = 0.22;

impl Feet {
    /// Of all that stands on a field already.
    pub fn of(f: &Field, things: &content::Set<Thing>) -> Self {
        let mut out = Self::default();
        for t in &f.area.things {
            if usize::from(t.thing) < things.len() {
                out.stand(t.at, &things[Ref::new(t.thing)], t.seed);
            }
        }
        out
    }

    fn stand(&mut self, at: Point, thing: &Thing, seed: u64) {
        self.0.insert(at, foot(at, thing, seed));
    }

    /// The seed for a thing put here. It stands off walls, water and ways, and clear of others where it can.
    pub fn seed(&mut self, f: &Field, thing: &Thing, at: Point, rng: &Rng) -> u64 {
        let first = rng.clone().next_u64();
        if thing.strays <= 0.0 {
            return first;
        }
        let near: Vec<[f32; 2]> = (-2..=2)
            .flat_map(|y| (-2..=2).map(move |x| Point::new(at.x + x, at.y + y)))
            .filter_map(|p| self.0.get(&p).copied())
            .collect();
        let zone = f.zone_at(at);
        let open = |p: Point| f.zone_at(p) == zone && (f.use_at(p) != Use::Keep || p == at);
        let worth = |seed: u64| {
            let [x, y] = thing.astray(seed);
            let side = |v: f32, size: u8| {
                if v > OWN {
                    i32::from(size)
                } else {
                    -i32::from(v < -OWN)
                }
            };
            let (dx, dy) = (side(x, thing.size.0), side(y, thing.size.1));
            let leans = [(dx, 0), (0, dy), (dx, dy)]
                .iter()
                .filter(|(x, y)| !open(Point::new(at.x + x, at.y + y)))
                .count();
            let [x, y] = foot(at, thing, seed);
            let clear = near
                .iter()
                .map(|n| libm::hypotf(n[0] - x, n[1] - y))
                .fold(APART, f32::min);
            clear - 2.0 * leans as f32
        };
        // Things that need little room take what comes sooner.
        let tries = rng.fork("spread");
        let best = (0..TRIES)
            .map(|k| {
                if k == 0 {
                    first
                } else {
                    tries.nth(k).next_u64()
                }
            })
            .map(|s| (worth(s), s))
            .fold((f32::MIN, first), |a, b| if b.0 > a.0 { b } else { a });
        self.stand(at, thing, best.1);
        best.1
    }
}

fn foot(at: Point, thing: &Thing, seed: u64) -> [f32; 2] {
    let [x, y] = thing.astray(seed);
    [
        at.x as f32 + f32::from(thing.size.0) / 2.0 + x,
        at.y as f32 + f32::from(thing.size.1) / 2.0 + y,
    ]
}

/// Leaves gaps in a stand, and lets it be the thicker between them: `gaps` of the ground, a few tiles across each,
/// with loose rims. `n` is noise that has every value equally often. On average it changes nothing.
pub fn clumped(n: f32, gaps: f32) -> f32 {
    const RIM: f32 = 0.3;
    // What of the ground is covered: all beyond the rim, and half of that.
    let covered = (1.0 - gaps - RIM / 2.0).max(0.1);
    ((n - gaps) / RIM).clamp(0.0, 1.0) / covered
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field with something on every tile shows no rows, and nothing stands on something else.
    #[test]
    fn nothing_stands_in_rows() {
        let content = content::Content::embedded().unwrap();
        let (w, h) = (24, 24);
        let area = core_::Area::new("", core_::AreaKind::Surface, w, h);
        let f = Field::new(area, false);
        let known = content.growths.iter().flat_map(|(_, _, g)| &g.of);
        let mut wild: Vec<_> = known.map(|o| o.0).collect();
        wild.sort_unstable_by_key(|t| t.index);
        wild.dedup();
        for t in wild {
            let thing = &content.things[t];
            if thing.solid || thing.strays <= 0.0 {
                continue;
            }
            let (mut feet, rng) = (Feet::default(), Rng::new(7));
            let mut middle = 0;
            for p in (0..w * h).map(|i| Point::new(i % w, i / w)) {
                let seed = feet.seed(&f, thing, p, &rng.at(p.x, p.y));
                let y = thing.astray(seed)[1];
                middle += i32::from(y.abs() < 0.125);
            }
            // A quarter would by chance.
            assert!(middle * 3 < w * h, "{}: {middle} in line", thing.name);
            let all: Vec<_> = feet.0.values().collect();
            let near = |a: &[f32; 2]| {
                let apart = |b: &&[f32; 2]| libm::hypotf(a[0] - b[0], a[1] - b[1]);
                all.iter()
                    .map(|b| apart(b))
                    .filter(|d| *d > 0.0)
                    .fold(9.0, f32::min)
            };
            let close = all.iter().filter(|a| near(a) < 0.3).count();
            assert!(
                close * 20 < all.len(),
                "{}: {close} on each other",
                thing.name
            );
        }
    }

    #[test]
    fn gaps_take_nothing_away() {
        for gaps in [0.0, 0.2, 0.35, 0.5] {
            let n = 1000;
            let sum: f32 = (0..n)
                .map(|i| clumped((i as f32 + 0.5) / n as f32, gaps))
                .sum();
            assert!((sum / n as f32 - 1.0).abs() < 0.01, "{gaps}: {sum}");
        }
    }
}
