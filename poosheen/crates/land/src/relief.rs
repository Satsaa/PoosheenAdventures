//! Tiers and their walls.
//!
//! Every tier has a crest, the edge of its ground, and a toe, the crest grown by [`WALL`]. The wall is
//! what lies between. A crest that is open and closed for the octagons below has outlines that turn
//! 45° at most, and so has its toe, with every mitre where it belongs. The next tier's toe is kept
//! inside this crest, so walls may touch and never overlap.

use crate::{
    bits::{Bits, Oct, WALL},
    contour,
    noise::{Field, Noise},
    settings::Settings,
};
use core_::{Dir8, Point, Rng, Tri};

/// The smallest ground: three tiles across, corners cut, one whole tile in the middle.
const LEAST: Oct = Oct { h: 1, v: 1, d: 1 };
/// The smallest gap between two crests that leaves room for both walls and as much ground. These are the
/// corners strictly inside it: the gap itself is one wider all around.
const GAP: Oct = Oct { h: 1, v: 2, d: 1 };
/// The same for straits. Made of [`GAP`]s, so that what is closed for it is closed for them.
const STRAIT: Oct = Oct { h: 2, v: 2, d: 1 };

/// A crest and its toe. For a hollow it is the other way round: the floor and the ground's edge.
#[derive(Clone)]
pub(crate) struct Tier {
    pub inner: Bits,
    pub outer: Bits,
}

pub(crate) struct Relief {
    /// Land including its edge.
    pub land: Bits,
    /// Level -1: floors of hollows, and the edge of the ground around them.
    pub hollow: Tier,
    /// Tier 1 and up.
    pub tiers: Vec<Tier>,
    pub runs: Vec<Run>,
}

/// A straight stretch of wall. Going from `from` to `to` along the toe the wall is on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub face: Dir8,
    /// Of the lower ground.
    pub level: i8,
    pub from: Point,
    pub to: Point,
    /// The corners of the crest that belong to `from` and `to`.
    pub crest: [Point; 2],
}

/// From toe to crest where walls of two facings meet, or along a wall of one.
pub(crate) fn mitre(a: Dir8, b: Dir8) -> (i32, i32) {
    // The corner lies between the facings; for one facing any corner of it will do.
    let (a, b) = (a as u8, b as u8);
    let has = |d: Dir8| a == d as u8 || b == d as u8;
    if has(Dir8::S) || has(Dir8::SE) && !has(Dir8::E) || has(Dir8::SW) && !has(Dir8::W) {
        (0, -2)
    } else if has(Dir8::SE) {
        (-1, -1)
    } else if has(Dir8::SW) {
        (1, -1)
    } else if has(Dir8::E) {
        (-1, 0)
    } else if has(Dir8::W) {
        (1, 0)
    } else {
        (0, 1)
    }
}

impl Run {
    /// Tiles along the toe.
    pub fn len(&self) -> i32 {
        (self.to.x - self.from.x).abs().max((self.to.y - self.from.y).abs())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Which wall goes around a shape.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wall {
    None,
    /// Down from the shape.
    Hill,
    /// Up from it.
    Hollow,
}

/// Corners of toe or crest without their partner on the other line. Toes can run into each other where
/// their crests do not, and then the wall between has no crest.
fn apart(toe: &Bits, crest: &Bits, around: bool) -> Bits {
    let (t, c) = (toe.outline(), crest.outline());
    let mut bad = Bits::new(toe.w, toe.h);
    for e in 0..8 {
        let come = Dir8::ALL[e];
        for turn in [1, 7] {
            let go = come.turn(turn);
            let side = if around { 2 } else { -2 };
            let (x, y) = mitre(come.turn(side), go.turn(side));
            let corner = |o: &[Bits; 8]| {
                let mut out = o[go as usize].clone();
                let (dx, dy) = come.delta();
                let mut before = Bits::new(toe.w, toe.h);
                before.or_moved(&o[e], dx, dy);
                out.and(&before);
                out
            };
            let (t, c) = (corner(&t), corner(&c));
            let mut lone = t.clone();
            let mut back = Bits::new(toe.w, toe.h);
            back.or_moved(&c, -x, -y);
            lone.minus(&back);
            bad.or(&lone);
            let mut up = Bits::new(toe.w, toe.h);
            up.or_moved(&t, x, y);
            let mut lone = c;
            lone.minus(&up);
            bad.or(&lone);
        }
    }
    bad
}

/// The largest part of `wanted` found that is a valid shape, whose walls make a valid
/// shape too. Never leaves `room`, which must itself be closed for `gap`. Where outlines pinch, the
/// place is widened until they do not: what is given up only grows, so this ends.
pub(crate) fn settle(wanted: &Bits, room: &Bits, wall: Wall, gap: Oct) -> Tier {
    let mirror = mirrored(WALL);
    let offsets: &[(i32, i32)] = match wall {
        Wall::None => &[],
        Wall::Hill => &WALL,
        Wall::Hollow => &mirror,
    };
    let mut seed = wanted.clone();
    seed.and(room);
    let mut lost = Bits::new(seed.w, seed.h);
    for round in 0.. {
        let mut kept = seed.clone();
        kept.minus(&lost);
        let mut inner = kept.open(LEAST).close(gap);
        inner.and(room);
        let outer = inner.plus(offsets);
        let mut bad = inner.sharp();
        bad.or(&outer.sharp());
        let mut filled = outer.less(offsets);
        filled.minus(&inner);
        bad.or(&filled);
        if !bad.any() {
            bad = match wall {
                Wall::None => bad,
                Wall::Hill => apart(&outer, &inner, false),
                Wall::Hollow => apart(&inner, &outer, true),
            };
        }
        if !bad.any() {
            return Tier { inner, outer };
        }
        lost.or(&bad.grow(1 + round));
    }
    unreachable!()
}

const fn mirrored(o: [(i32, i32); 7]) -> [(i32, i32); 7] {
    let mut out = o;
    let mut i = 0;
    while i < 7 {
        out[i] = (-o[i].0, -o[i].1);
        i += 1;
    }
    out
}

fn above(f: &Field, w: usize, h: usize, level: f32) -> Bits {
    // Rows that stay below are skipped by looking at the samples only.
    let p = f.pitch as usize;
    Bits::from_rows(w, h, |y, row| {
        let j = y / p;
        let samples = &f.data[j * f.w..((j + 2) * f.w).min(f.data.len())];
        if samples.iter().all(|v| *v < level) {
            return;
        }
        for x in 0..w {
            let i = x / p;
            let near = |k: usize| samples[k] >= level || samples.get(k + f.w).is_some_and(|v| *v >= level);
            if (near(i) || near((i + 1).min(f.w - 1))) && f.at(x as f32, y as f32) >= level {
                row[x / 64] |= 1 << (x % 64);
            }
        }
    })
}

pub(crate) fn make(
    rng: &Rng,
    s: &Settings,
    shore: &Field,
    height: &Field,
    say: &mut dyn FnMut(f32) -> bool,
) -> Option<Relief> {
    let (w, h) = (s.w as usize + 1, s.h as usize + 1);
    let tolerance = 0.8 + 6.0 * s.straightness * s.straightness;
    let everywhere = Bits::from_fn(w, h, |x, y| x > 1 && y > 1 && x + 2 < w && y + 2 < h);
    let rough = above(shore, w, h, 1e-6);
    let land = settle(&contour::redraw(&rough, tolerance, 0), &everywhere, Wall::None, STRAIT).inner;
    if !say(0.1) {
        return None;
    }

    // Hollows are cut like hills upside down, well inside the land.
    let low = {
        let mut low = above(&height.like(|i, _, _| -height.data[i]), w, h, 0.0);
        low.and(&land);
        low
    };
    let hollow = settle(
        &contour::redraw(&low.open(LEAST), tolerance, 0),
        &land.shrink(5).open(LEAST).close(GAP),
        Wall::Hollow,
        GAP,
    );
    let mut ground = land.clone();
    // A corner on the rim belongs to both, so the ground gives up only what lies inside it.
    ground.minus(&hollow.outer.interior());

    let top = height.data.iter().fold(0f32, |a, b| a.max(*b));
    let ledge = Noise::new(rng.fork("ledge"));
    let mut tiers: Vec<Tier> = Vec::new();
    let mut under = ground;
    for t in 1..=(top as i32).min(100) {
        let wanted = above(height, w, h, t as f32);
        if !wanted.any() || !under.any() {
            break;
        }
        let room = under.less(&WALL);
        // Along some stretches the next wall may stand right on this crest. Elsewhere a ledge stays.
        let inside = under.shrink(3);
        let mut band = room.clone();
        band.minus(&inside);
        let keep = Bits::from_rows(w, h, |y, row| {
            row.copy_from_slice(band.row(y));
            band.each_in_row(y, |x| {
                if ledge.fbm(x as f32 / 31.0, y as f32 / 31.0, 2) < 0.53 {
                    row[x as usize / 64] &= !(1 << (x % 64));
                }
            });
        });
        let mut core = room.clone();
        core.and(&inside);
        core.or(&keep);
        let mut wanted = contour::redraw(&wanted.open(LEAST), tolerance, 0);
        wanted.and(&core);
        let tier = settle(&wanted, &room, Wall::Hill, GAP);
        if !tier.inner.any() {
            break;
        }
        under = tier.inner.clone();
        tiers.push(tier);
        if !say(0.1 + 0.8 * t as f32 / top.max(1.0)) {
            return None;
        }
    }
    let mut runs = Vec::new();
    // Seen from the hollow's floor the wall is outside, so its toe is walked the other way.
    runs.extend(self::runs(&hollow.inner, -1, true));
    for (t, tier) in tiers.iter().enumerate() {
        runs.extend(self::runs(&tier.outer, t as i8, false));
    }
    Some(Relief {
        land,
        hollow,
        tiers,
        runs,
    })
}

/// The straight stretches of a toe line. `around` when the shape is the lower ground.
fn runs(shape: &Bits, level: i8, around: bool) -> Vec<Run> {
    let edges = shape.outline();
    let mut out = Vec::new();
    for e in 0..8 {
        let dir = Dir8::ALL[e];
        let back = dir.opposite();
        for p in edges[e].points() {
            if edges[e].at(p.step(back)) {
                continue;
            }
            let mut q = p;
            while edges[e].at(q) {
                q = q.step(dir);
            }
            // The outline goes on one eighth left or right of here.
            let bend = |at: Point, ahead: bool| {
                [7, 1].into_iter().map(|t| dir.turn(t)).find(|d| {
                    edges[*d as usize].at(if ahead { at } else { at.step(d.opposite()) })
                })
            };
            let side = if around { 2 } else { -2 };
            let face = dir.turn(side);
            let crest = |at: Point, ahead: bool| {
                let other = bend(at, ahead).map_or(face, |d| d.turn(side));
                let (x, y) = mitre(face, other);
                Point::new(at.x + x, at.y + y)
            };
            let (a, b) = (crest(p, false), crest(q, true));
            out.push(if around {
                Run { face, level, from: q, to: p, crest: [b, a] }
            } else {
                Run { face, level, from: p, to: q, crest: [a, b] }
            });
        }
    }
    out.sort_by_key(|r| (r.from.y, r.from.x, r.face, r.to));
    out
}

/// The triangles a run's wall covers: tile, triangle and row from the toe.
pub(crate) fn covered(run: &Run) -> Vec<(Point, Tri, u8)> {
    let corners = [run.from, run.to, run.crest[1], run.crest[0]];
    let inside = |x: i32, y: i32| {
        // In sixths of a tile. The wall is on the right of the toe, y pointing down.
        (0..4).all(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            a == b || (b.x - a.x) * (y - 6 * a.y) - (b.y - a.y) * (x - 6 * a.x) > 0
        })
    };
    let (dx, dy) = ((run.to.x - run.from.x).signum(), (run.to.y - run.from.y).signum());
    let (fx, fy) = run.face.delta();
    let level = fx * run.from.x + fy * run.from.y;
    let mut out = Vec::new();
    let mut seen = Point::new(i32::MIN, 0);
    for k in -2..run.len() + 2 {
        let b = Point::new(run.from.x + dx * k, run.from.y + dy * k);
        // Tiles between the toe and as deep as a wall gets, once each.
        for i in 0..3i32 {
            for side in 0..2 {
                let (tx, ty) = if run.face.diagonal() {
                    (b.x + dx.min(0) - fx * (i + side).div_euclid(2), b.y + dy.min(0) - fy * (i + 1 - side).div_euclid(2))
                } else if side == 0 {
                    (b.x + dx.min(0) - fx * i - fx.max(0), b.y + dy.min(0) - fy * i - fy.max(0))
                } else {
                    continue;
                };
                if (tx, ty) == (seen.x, seen.y) {
                    continue;
                }
                seen = Point::new(tx, ty);
                for (t, (cx, cy)) in Tri::ALL.into_iter().zip([(3, 1), (5, 3), (3, 5), (1, 3)]) {
                    let (x, y) = (6 * tx + cx, 6 * ty + cy);
                    if inside(x, y) {
                        let deep = (6 * level - fx * x - fy * y).div_euclid(6);
                        out.push((seen, t, if run.face.southward() { deep as u8 } else { 0 }));
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hill_is_covered_by_its_runs() {
        let crest = Bits::from_fn(60, 60, |x, y| {
            let (dx, dy) = (x as i32 - 30, y as i32 - 28);
            dx * dx + dy * dy < 160 && (dx < 3 || dy < 0)
        });
        let all = Bits::from_fn(60, 60, |_, _| true);
        for around in [false, true] {
            let t = settle(&crest, &all, if around { Wall::Hollow } else { Wall::Hill }, GAP);
            let toe = if around { &t.inner } else { &t.outer };
            let mut count = vec![0; 60 * 60 * 4];
            for r in runs(toe, 0, around) {
                for (p, k, _) in covered(&r) {
                    count[(p.y * 60 + p.x) as usize * 4 + k as usize] += 1;
                }
            }
            for y in 0..59 {
                for x in 0..59 {
                    let wall = t.outer.tile(x, y) & !t.inner.tile(x, y);
                    for k in 0..4 {
                        assert_eq!(
                            count[(y * 60 + x) as usize * 4 + k],
                            i32::from(wall >> k & 1),
                            "{x} {y} {k} {around}"
                        );
                    }
                }
            }
        }
    }
}
