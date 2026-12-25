//! How deep the liquids of an area are and how far each spot of them is from land, for the light to fade by.
//!
//! The map says a depth for each triangle of a tile. Drawn as it is, every step would be an edge along the tiles.
//! So it is spread here over points half a tile apart, where all lines of the map have their corners, and the
//! shader goes smoothly from point to point.

use content::{Content, Ref};
use core_::{Area, Form, Tri};
use std::collections::VecDeque;

/// Points to a tile.
pub const POINTS: i32 = 2;
/// Parts of a step of the ramp, and of a tile, in a byte.
const STEP: f32 = 80.0;
const TILE: f32 = 40.0;
/// Rounds of evening out. The slope between two depths gets about four times the root of it in points.
const ROUNDS: usize = 12;
/// Tiles from land at which drifts of mud begin, and at which they are as dark as they get.
const CLEAR: [f32; 2] = [0.4, 3.0];
/// Points over which one liquid turns into another, to each side.
const MIXES: u16 = 5;

/// What is known at each point, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shore {
    pub across: u32,
    /// Steps down the ramp in 1/80, tiles from land in 1/40, the ramp of another liquid close by and one more, or
    /// 0, and how much of it there is, of 255.
    pub points: Vec<[u8; 4]>,
}

#[derive(Clone, Copy, Default)]
struct Point {
    steps: f32,
    count: f32,
    ramp: Option<u16>,
    /// Drifts of mud in it: how wide, and how many steps dark.
    murk: Option<(f32, f32)>,
    /// Another liquid meets the first right here.
    other: Option<u16>,
    land: bool,
}

/// The points a triangle touches, from its tile's north-west corner.
const fn touches(t: Tri) -> [(usize, usize); 4] {
    match t {
        Tri::N => [(0, 0), (1, 0), (2, 0), (1, 1)],
        Tri::E => [(2, 0), (2, 1), (2, 2), (1, 1)],
        Tri::S => [(0, 2), (1, 2), (2, 2), (1, 1)],
        Tri::W => [(0, 0), (0, 1), (0, 2), (1, 1)],
    }
}

fn read(area: &Area, content: &Content, across: usize) -> Vec<Point> {
    let mut points = vec![Point::default(); across * (area.h * POINTS + 1) as usize];
    for (i, tile) in area.tiles.iter().enumerate() {
        let (x, y) = (i % area.w as usize, i / area.w as usize);
        for t in Tri::ALL {
            let c = tile.cells[t as usize];
            let found = match c.form {
                Form::Liquid { depth } if usize::from(c.material) < content.materials.len() => {
                    let m = &content.materials[Ref::new(c.material)];
                    let darkens = m.liquid.as_ref().map_or(0.0, |l| l.darkens);
                    let steps = f32::from(depth.max(1) - 1) * darkens;
                    Some((m.ramp.index, steps.min(3.0), m.liquid.and_then(|l| l.murk)))
                }
                // It goes on over the edge.
                Form::Fall { .. } => continue,
                _ => None,
            };
            for (dx, dy) in touches(t) {
                let p = &mut points[(y * 2 + dy) * across + x * 2 + dx];
                let Some((ramp, steps, murk)) = found else {
                    p.land = true;
                    continue;
                };
                p.steps += steps;
                p.count += 1.0;
                match p.ramp {
                    None => (p.ramp, p.murk) = (Some(ramp), murk),
                    Some(r) if r != ramp => p.other = Some(ramp),
                    _ => {}
                }
            }
        }
    }
    for p in &mut points {
        p.steps /= p.count.max(1.0);
    }
    points
}

/// Smooth chance, 0 to 1, with a value of its own at each whole place.
pub fn chance(x: f32, y: f32, seed: u32) -> f32 {
    let at = |i: i32, j: i32| {
        let mut h = seed ^ (i as u32).wrapping_mul(0x85eb_ca6b);
        h = (h ^ h >> 13)
            .wrapping_add(j as u32)
            .wrapping_mul(0xc2b2_ae35);
        h = (h ^ h >> 16).wrapping_mul(0x27d4_eb2f);
        ((h ^ h >> 15) >> 8) as f32 / (1u32 << 24) as f32
    };
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (ease(x - i), ease(y - j));
    let row = |j: i32| {
        let (a, b) = (at(i as i32, j), at(i as i32 + 1, j));
        a + (b - a) * fx
    };
    let (top, low) = (row(j as i32), row(j as i32 + 1));
    top + (low - top) * fy
}

/// How many steps mud darkens a liquid at a place in tiles, so far from land. Long drifts with finer ones in them.
fn mud([x, y]: [f32; 2], far: f32, (wide, dark): (f32, f32)) -> f32 {
    // They lie slantwise, as nothing else on a map does.
    let (u, v) = ((x * 0.9 + y * 0.45) / wide, (y * 1.5 - x * 0.55) / wide);
    let n = 0.8 * chance(u, v, 0x6d75) + 0.2 * chance(u * 2.3, v * 2.3, 0x6d76);
    let ease = |v: f32, from: f32, to: f32| {
        let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    dark * ease(n, 0.15, 0.85) * ease(far, CLEAR[0], CLEAR[1])
}

/// Tiles from land, by steps to the eight points around.
fn away(points: &[Point], across: usize) -> Vec<f32> {
    let mut far: Vec<f32> = points
        .iter()
        .map(|p| if p.land { 0.0 } else { 1e3 })
        .collect();
    let (side, slant) = (0.5, core::f32::consts::FRAC_1_SQRT_2);
    let down = far.len() / across;
    for y in 0..down {
        for x in 0..across {
            let i = y * across + x;
            let mut d = far[i];
            if x > 0 {
                d = d.min(far[i - 1] + side);
            }
            if y > 0 {
                d = d.min(far[i - across] + side);
                if x > 0 {
                    d = d.min(far[i - across - 1] + slant);
                }
                if x + 1 < across {
                    d = d.min(far[i - across + 1] + slant);
                }
            }
            far[i] = d;
        }
    }
    for y in (0..down).rev() {
        for x in (0..across).rev() {
            let i = y * across + x;
            let mut d = far[i];
            if x + 1 < across {
                d = d.min(far[i + 1] + side);
            }
            if y + 1 < down {
                d = d.min(far[i + across] + side);
                if x + 1 < across {
                    d = d.min(far[i + across + 1] + slant);
                }
                if x > 0 {
                    d = d.min(far[i + across - 1] + slant);
                }
            }
            far[i] = d;
        }
    }
    far
}

/// The points beside one.
fn beside(i: usize, across: usize, all: usize) -> impl Iterator<Item = usize> {
    let x = i % across;
    [
        (x > 0).then(|| i - 1),
        (x + 1 < across).then_some(i + 1),
        i.checked_sub(across),
        (i + across < all).then_some(i + across),
    ]
    .into_iter()
    .flatten()
}

/// Goes from some points over liquid to those at most so many steps away, and says how far each is.
fn spread(
    points: &[Point],
    across: usize,
    from: impl Fn(usize) -> bool,
    most: u16,
    mut found: impl FnMut(usize, Option<usize>, u16),
) {
    let mut known = vec![false; points.len()];
    let mut next = VecDeque::new();
    for i in 0..points.len() {
        if points[i].ramp.is_some() && from(i) {
            known[i] = true;
            found(i, None, 0);
            next.push_back((i, 0));
        }
    }
    while let Some((i, far)) = next.pop_front() {
        if far == most {
            continue;
        }
        for k in beside(i, across, points.len()) {
            if points[k].ramp.is_some() && !std::mem::replace(&mut known[k], true) {
                found(k, Some(i), far + 1);
                next.push_back((k, far + 1));
            }
        }
    }
}

/// Evens out the steps from one depth to the next. Most water is as deep as all around it and stays as it is.
fn even(points: &mut [Point], across: usize) {
    let all = points.len();
    let mut uneven = Vec::new();
    let differs = |i: usize| {
        beside(i, across, all)
            .any(|k| points[k].ramp.is_some() && points[k].steps != points[i].steps)
    };
    spread(points, across, differs, ROUNDS as u16, |i, _, _| {
        uneven.push(i)
    });
    let mut new = vec![0.0; uneven.len()];
    for _ in 0..ROUNDS {
        for (to, &i) in new.iter_mut().zip(&uneven) {
            let (mut sum, mut n) = (points[i].steps * 2.0, 2.0);
            for k in beside(i, across, all).filter(|k| points[*k].ramp.is_some()) {
                sum += points[k].steps;
                n += 1.0;
            }
            *to = sum / n;
        }
        for (v, &i) in new.iter().zip(&uneven) {
            points[i].steps = *v;
        }
    }
}

/// Which other liquid is close, and how much of it shows: half where they meet.
fn mixed(points: &[Point], across: usize) -> Vec<(u16, f32)> {
    let mut out = vec![(0, 0.0); points.len()];
    let all = points.len();
    let across_from = |i: usize| {
        let own = points[i].ramp;
        points[i].other.or_else(|| {
            beside(i, across, all).find_map(|k| points[k].ramp.filter(|r| Some(*r) != own))
        })
    };
    let meets = |i: usize| points[i].other.is_some();
    spread(points, across, meets, MIXES, |i, from, far| {
        let other = match from {
            None => across_from(i),
            // Where the way began there are two, and the other one is whichever this is not.
            Some(k) if points[k].other.is_some() => [points[k].ramp, points[k].other]
                .into_iter()
                .flatten()
                .find(|r| Some(*r) != points[i].ramp),
            Some(k) => (out[k].1 > 0.0).then_some(out[k].0),
        };
        if let Some(r) = other {
            let t = f32::from(far) / f32::from(MIXES);
            out[i] = (r, 0.5 * (1.0 - t * t * (3.0 - 2.0 * t)));
        }
    });
    out
}

impl Shore {
    /// `None` for an area without any liquid.
    pub fn of(area: &Area, content: &Content) -> Option<Self> {
        let liquid = |c: &core_::Cell| matches!(c.form, Form::Liquid { .. });
        if !area.tiles.iter().any(|t| t.cells.iter().any(liquid)) {
            return None;
        }
        let across = (area.w * POINTS + 1) as usize;
        let mut points = read(area, content, across);
        let far = away(&points, across);
        let others = mixed(&points, across);
        even(&mut points, across);
        for (i, (p, far)) in points.iter_mut().zip(&far).enumerate() {
            if let Some(murk) = p.murk {
                let at = [i % across, i / across].map(|v| v as f32 / POINTS as f32);
                p.steps += mud(at, *far, murk);
            }
        }
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        let mut out: Vec<[u8; 4]> = points
            .iter()
            .zip(&far)
            .zip(&others)
            .map(|((p, far), (other, share))| {
                // More ramps than a byte can tell do not mix.
                let other = u8::try_from(other + 1).ok().filter(|_| *share > 0.0);
                [
                    byte(p.steps * STEP),
                    byte(far * TILE),
                    other.unwrap_or(0),
                    other.map_or(0, |_| byte(share * 255.0)),
                ]
            })
            .collect();
        // A pixel of liquid may lie between points one of which is on land: that one says what those beside it do.
        for i in 0..points.len() {
            if points[i].ramp.is_none()
                && let Some(k) = beside(i, across, points.len()).find(|k| points[*k].ramp.is_some())
            {
                let there = out[k];
                out[i] = [there[0], out[i][1], there[2], there[3]];
            }
        }
        Some(Self {
            across: across as u32,
            points: out,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{AreaKind, Cell};
    use tiles::sketch::{cell, fill, octagon};

    fn liquids(content: &Content) -> Vec<u16> {
        let wet = content.materials.iter();
        wet.filter(|(_, _, m)| m.liquid.is_some_and(|l| l.darkens > 0.0))
            .map(|(r, _, _)| r.index)
            .collect()
    }

    fn lake(content: &Content, inner: Cell) -> (Shore, Area) {
        let m = liquids(content)[0];
        let mut a = Area::new("", AreaKind::Surface, 40, 40);
        let all = octagon(0, 0, 40, 40, 0);
        fill(&mut a, &all, cell(Form::Floor, 0, 0));
        let water = cell(Form::Liquid { depth: 1 }, 0, m);
        fill(&mut a, &octagon(4, 4, 32, 32, 6), water);
        fill(&mut a, &octagon(12, 12, 16, 16, 4), inner);
        (Shore::of(&a, content).expect("water"), a)
    }

    #[test]
    fn depth_grows_without_steps() {
        let content = Content::embedded().expect("content");
        let m = liquids(&content)[0];
        let (s, _) = lake(&content, cell(Form::Liquid { depth: 3 }, 0, m));
        let row = |y: usize| &s.points[y * s.across as usize..][..s.across as usize];
        let middle = row(40);
        let steps: Vec<i32> = middle.iter().map(|p| i32::from(p[0])).collect();
        let whole = steps[40];
        assert!(whole > 60, "deep in the middle: {steps:?}");
        for w in steps[8..72].windows(2) {
            assert!((w[0] - w[1]).abs() * 4 <= whole, "a step in {steps:?}");
        }
    }

    #[test]
    fn land_is_as_far_as_it_is() {
        let content = Content::embedded().expect("content");
        let m = liquids(&content)[0];
        let (s, _) = lake(&content, cell(Form::Liquid { depth: 1 }, 0, m));
        let far = |x: usize, y: usize| f32::from(s.points[y * s.across as usize + x][1]) / TILE;
        assert_eq!(far(8, 40), 0.0, "on the shore");
        assert!((far(12, 40) - 2.0).abs() < 0.05);
        // The cut corner of the lake runs through the middles of tiles, and is no less exact.
        assert_eq!(far(8 + 5, 8 + 7), 0.0, "on a slanting shore");
        assert!(far(8 + 7, 8 + 7) > 0.5);
    }

    #[test]
    fn two_liquids_share_the_way_between_them() {
        let content = Content::embedded().expect("content");
        let all = liquids(&content);
        let ramp = |m: u16| content.materials[Ref::new(m)].ramp.index;
        let other = *all.iter().find(|m| ramp(**m) != ramp(all[0])).expect("two");
        let (s, _) = lake(&content, cell(Form::Liquid { depth: 1 }, 0, other));
        let at = |x: usize| s.points[40 * s.across as usize + x];
        assert_eq!(at(24)[3], 128, "half and half where they meet");
        assert_eq!(u16::from(at(22)[2]), ramp(other) + 1);
        assert_eq!(u16::from(at(26)[2]), ramp(all[0]) + 1);
        assert_eq!(at(22)[3], at(26)[3], "as much on one side as on the other");
        assert_eq!(at(14)[3], 0, "and none farther off");
    }

    /// Mud darkens the open water of what is muddy, bit by bit, and never in the same way again.
    #[test]
    fn mud_drifts_and_does_not_come_back() {
        const N: i32 = 80;
        let content = Content::embedded().expect("content");
        let (murk, _, _) = (content.materials.iter())
            .find(|(_, _, m)| m.liquid.is_some_and(|l| l.murk.is_some()))
            .expect("a muddy liquid");
        let mut a = Area::new("", AreaKind::Surface, N, N);
        fill(&mut a, &octagon(0, 0, N, N, 0), cell(Form::Floor, 0, 0));
        let water = cell(Form::Liquid { depth: 1 }, 0, murk.index);
        fill(&mut a, &octagon(2, 2, N - 4, N - 4, 0), water);
        let s = Shore::of(&a, &content).expect("water");
        let at = |x: i32, y: i32| i32::from(s.points[(y * s.across as i32 + x) as usize][0]);
        let (from, to) = (12, 2 * N - 12);
        let (mut low, mut high) = (i32::MAX, 0);
        for y in from..to {
            assert!(at(4, y) < 3, "clear by the bank");
            for x in from..to {
                (low, high) = (low.min(at(x, y)), high.max(at(x, y)));
                for next in [at(x + 1, y), at(x, y + 1)] {
                    assert!((at(x, y) - next).abs() < 30, "an edge at {x}, {y}");
                }
            }
        }
        assert!(low < 16 && high > 60, "{low} to {high}");
        // Moved by any number of tiles within a view it is another picture.
        for by in 1..=40 {
            let mut off = 0;
            for k in from..to {
                off += (at(from + k % 40, k) - at(from + k % 40 + 2 * by, k)).abs();
                off += (at(k, from + k % 40) - at(k, from + k % 40 + 2 * by)).abs();
            }
            assert!(
                by < 3 || off / (2 * (to - from)) > 6,
                "comes back after {by} tiles"
            );
        }
    }

    #[test]
    fn dry_land_has_no_shore() {
        let content = Content::embedded().expect("content");
        let a = Area::new("", AreaKind::Surface, 5, 5);
        assert_eq!(Shore::of(&a, &content), None);
    }
}
