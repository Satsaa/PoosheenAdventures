//! Walls that go on for long over land and water: pieces that join without an end between them, feet that follow the
//! ground, a walk on top that rises by steps, and arches with bars where water runs through.

use super::form::{Block, E, N, S, W};
use super::{Hit, House, Kind, Slab};
use crate::paint::{Ink, MIDDLE};
use content::RoofForm;
use core_::{Building, Stand, Tri};

/// How wide an arch is, and how high its sides are up to where it bends, in tiles.
const WIDE: f32 = 0.62;
const SIDES: f32 = 0.34;
/// How far one sees in below it before it gets dark.
const DEEP: f32 = 0.22;
/// How far apart its bars are.
const BARS: f32 = 0.16;
/// Height of a step of the walk, in [`Stand::PARTS`].
const STEP: i32 = Stand::PARTS / 16;

const fn bit(t: Tri) -> u8 {
    1 << t as u8
}

/// Whether it is a piece of a wall, and not a tower in one. A tower ends on all sides.
fn thin(b: &Building) -> bool {
    !b.stands.is_empty() && b.w.min(b.h) == 1
}

/// Lets blocks go on under their neighbours, so that nothing ends where a wall does not.
pub fn extend(b: &Building, px: f32, blocks: &mut Vec<Block>) {
    if !thin(b) {
        return;
    }
    let level = |k: &Block| !k.tower && matches!(k.roof, RoofForm::Flat { .. });
    let mut more = Vec::new();
    for y in 0..i32::from(b.h) {
        for x in 0..i32::from(b.w) {
            let joins = b.stand(x, y).joins;
            let (fx, fy) = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
            for t in Tri::ALL.into_iter().filter(|t| joins & bit(*t) != 0) {
                let (dx, dy) = t.side().delta();
                // Into the tile beside it within the footprint it goes on anyway.
                if b.cell(x + dx, y + dy) != 0 {
                    continue;
                }
                let Some(k) = (blocks.iter()).position(|k| level(k) && k.nearest(fx, fy).1 > 0.0)
                else {
                    continue;
                };
                let mut next = blocks[k];
                let (west, north) = ((x + dx) as f32 * px, (y + dy) as f32 * px);
                next.sides[N] = -north;
                next.sides[E] = west + px;
                next.sides[S] = north + px;
                next.sides[W] = -west;
                more.push((k, t, next));
            }
        }
    }
    for (k, t, next) in more {
        let own = &mut blocks[k];
        let side = 2 * t as usize;
        // At the end of a row or column the block itself is longer, and a bend has another beside it.
        let across = (side + 2) % 8;
        let fits = [across, (across + 4) % 8]
            .iter()
            .all(|s| (own.sides[*s] - next.sides[*s]).abs() < 0.5);
        if fits {
            own.sides[side] = own.sides[side].max(next.sides[side]);
        } else {
            blocks.push(next);
        }
    }
}

impl House<'_> {
    /// Whether it is a wall that goes on, and its top a walk.
    fn runs(&self) -> bool {
        thin(self.b)
            && (self.blocks.first()).is_some_and(|k| matches!(k.roof, RoofForm::Flat { .. }))
    }

    /// The tile of a pixel of ground.
    fn tile(&self, x: f32, y: f32) -> (i32, i32) {
        let at = |v: f32| (v / self.px).floor() as i32;
        (at(x), at(y))
    }

    /// The tile of the wall that a point belongs to, or the one it goes on from there.
    fn stand_at(&self, x: f32, y: f32) -> (Stand, (i32, i32), Option<Tri>) {
        let (tx, ty) = self.tile(x, y);
        let on = |x: i32, y: i32| self.b.cell(x, y) != 0;
        if !on(tx, ty) {
            for t in Tri::ALL {
                let (dx, dy) = t.side().delta();
                let s = self.b.stand(tx - dx, ty - dy);
                if on(tx - dx, ty - dy) && s.joins & bit(t) != 0 {
                    return (s, (tx - dx, ty - dy), Some(t));
                }
            }
        }
        let (w, h) = (i32::from(self.b.w), i32::from(self.b.h));
        let (tx, ty) = (tx.clamp(0, w - 1), ty.clamp(0, h - 1));
        (self.b.stand(tx, ty), (tx, ty), None)
    }

    /// Pixels its foot is up there: beside a cliff the higher ground buries it.
    pub fn base(&self, x: f32, y: f32) -> i32 {
        if self.b.stands.is_empty() {
            return 0;
        }
        let (s, _, beyond) = self.stand_at(x, y);
        let rises = beyond.is_some() && s.turns().is_some_and(|t| Some(t.0) == beyond && t.1 < 0);
        if rises { self.px as i32 } else { 0 }
    }

    /// Whether a tile of the wall runs along a row.
    fn lengthwise(&self, s: &Stand) -> bool {
        let ends = s.joins & (bit(Tri::N) | bit(Tri::S));
        s.joins & (bit(Tri::E) | bit(Tri::W)) != 0 || ends == 0 && self.b.w >= self.b.h
    }

    /// Heights of the ground and of the walk over a point, in [`Stand::PARTS`] above the building's level.
    fn heights(&self, x: f32, y: f32) -> (f32, f32) {
        let (s, (tx, ty), beyond) = self.stand_at(x, y);
        let (lx, ly) = (x / self.px - tx as f32, y / self.px - ty as f32);
        let way = |[a, b]: [i16; 2], t: f32| f32::from(a) + (f32::from(b) - f32::from(a)) * t;
        let own = |t: Tri| match t {
            Tri::N => (s.walk[0], s.ground[0], -ly),
            Tri::S => (s.walk[1], s.ground[1], ly - 1.0),
            Tri::W => (s.walk[0], s.ground[0], -lx),
            Tri::E => (s.walk[1], s.ground[0], lx - 1.0),
        };
        let up = f32::from(s.up) * Stand::PARTS as f32;
        let (ground, walk) = if let Some(t) = beyond {
            let (walk, ground, far) = own(t);
            let [next, below] = s.next[t as usize];
            let aside = matches!(t, Tri::E | Tri::W);
            let below = if aside { ground } else { below };
            (way([ground, below], far), way([walk, next], far))
        } else {
            let along = if self.lengthwise(&s) { lx } else { ly };
            let within = |t: f32| t.clamp(0.0, 1.0);
            (way(s.ground, within(ly)), way(s.walk, within(along)))
        };
        (up + ground, up + walk)
    }

    /// Pixels the ground of a point is above the building's level.
    pub fn ground(&self, x: f32, y: f32) -> i32 {
        if !self.runs() {
            return 0;
        }
        (self.heights(x, y).0 * self.px / Stand::PARTS as f32).round() as i32
    }

    /// Pixels the ground of a hit is above the lowest of all, for the courses of a wall that goes on over many tiers.
    pub fn courses_below(&self, h: &Hit) -> i32 {
        if !self.runs() {
            return 0;
        }
        let (s, ..) = self.stand_at(f32::from(h.x), f32::from(h.y));
        (i32::from(self.b.level) + i32::from(s.up)) * self.px as i32
    }

    /// The step of the walk over a point, counted from tier to tier.
    fn step(&self, x: f32, y: f32) -> i32 {
        let usual = self.storey / self.px * Stand::PARTS as f32;
        ((self.heights(x, y).1 - usual) / STEP as f32 + 0.5).floor() as i32
    }

    /// Pixels the walk is above the ground of a point, for a wall that goes on.
    pub fn walk_over(&self, x: f32, y: f32) -> Option<f32> {
        self.runs().then(|| {
            let part = self.px / Stand::PARTS as f32;
            let step = (self.step(x, y) * STEP) as f32;
            (self.storey + step * part).round() - (self.heights(x, y).0 * part).round()
        })
    }

    /// What stands on the edge of the walk over a point: whether it is a gap between two crenels, and pixels from the
    /// ground to where a crenel begins. Each stands upright, and the next one higher where the walk rises.
    pub fn crenel(&self, x: f32, y: f32, aside: bool) -> Option<(bool, f32)> {
        if !self.runs() {
            return None;
        }
        let part = self.px / Stand::PARTS as f32;
        let ground = self.heights(x, y).0 * part;
        let quarter = self.px / 4.0;
        // Half a tile from one to the next, counted so that corners are high. Where the wall runs up the picture that is
        // a length of the wall, of which the picture shows less or more over a cliff.
        let of = |x: f32, y: f32| {
            let v = if aside {
                y + self.heights(x, y).0 * part
            } else {
                x
            };
            ((v - 0.5 + quarter / 2.0) / quarter).floor() as i32
        };
        let own = of(x, y);
        // The height at its middle, as told by its two ends.
        let end = |way: f32| {
            let far = (1..=quarter as i32).take_while(|k| {
                let d = way * *k as f32;
                own == if aside { of(x, y + d) } else { of(x + d, y) }
            });
            let d = way * far.count() as f32;
            let (x, y) = if aside { (x, y + d) } else { (x + d, y) };
            self.heights(x, y).1
        };
        let middle = (end(-1.0) + end(1.0)) / 2.0;
        Some((
            own.rem_euclid(2) != 0,
            (middle * part).round() - ground.round(),
        ))
    }

    /// Whether a hit is on what the next piece draws.
    pub fn beyond(&self, h: &Hit) -> bool {
        if !self.runs() {
            return false;
        }
        let p = self.px as i32;
        let (x, y) = (i32::from(h.x).div_euclid(p), i32::from(h.y).div_euclid(p));
        if self.b.cell(x, y) != 0 {
            return false;
        }
        Tri::ALL.into_iter().any(|t| {
            let (dx, dy) = t.side().delta();
            let of = self.b.cell(x - dx, y - dy) != 0;
            of && self.b.stand(x - dx, y - dy).joins & bit(t) != 0
        })
    }

    /// How far a point is in from the nearest side where the wall ends, for a wall that goes on, and whether that side
    /// looks east or west.
    pub fn rim(&self, x: f32, y: f32) -> Option<(f32, bool)> {
        if !self.runs() {
            return None;
        }
        let (tx, ty) = self.tile(x, y);
        let on = |x: i32, y: i32| {
            self.b.cell(x, y) != 0
                || Tri::ALL.into_iter().any(|t| {
                    let (dx, dy) = t.side().delta();
                    let of = self.b.cell(x - dx, y - dy) != 0;
                    of && self.b.stand(x - dx, y - dy).joins & bit(t) != 0
                })
        };
        let own = self.b.cell(tx, ty) != 0;
        let (lx, ly) = (x - tx as f32 * self.px, y - ty as f32 * self.px);
        let far = |t: Tri| match t {
            Tri::N => ly,
            Tri::E => self.px - lx,
            Tri::S => self.px - ly,
            Tri::W => lx,
        };
        let goes = |t: Tri| {
            let (dx, dy) = t.side().delta();
            if own {
                return self.b.stand(tx, ty).joins & bit(t) != 0;
            }
            // How the next piece goes on is not known, and most go straight.
            on(tx + dx, ty + dy) || on(tx - dx, ty - dy)
        };
        let mut least = (f32::MAX, false);
        for t in Tri::ALL {
            let aside = matches!(t, Tri::E | Tri::W);
            if !goes(t) {
                if far(t) < least.0 {
                    least = (far(t), aside);
                }
                continue;
            }
            // In the nook of a bend there is a post.
            for u in Tri::ALL.into_iter().filter(|u| goes(*u)) {
                if aside != matches!(u, Tri::E | Tri::W) {
                    let d = far(t).max(far(u));
                    if d < least.0 {
                        least = (d, aside);
                    }
                }
            }
        }
        Some(least)
    }

    /// Below an arch: how high that is over a point, and how far in from the front the point is.
    pub fn arch(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (tx, ty) = self.tile(x, y);
        let stand = self.b.stand(tx, ty);
        let shut = self.b.cell(tx, ty) == 0 || stand.joins & bit(Tri::S) != 0;
        if !stand.arch || shut || !self.runs() {
            return None;
        }
        let half = (WIDE * self.px / 2.0).round();
        let off = x - (tx as f32 + 0.5) * self.px;
        if off.abs() >= half {
            return None;
        }
        let bend = (half * half - off * off).sqrt();
        Some((
            (SIDES * self.px + bend).round(),
            (ty + 1) as f32 * self.px - y,
        ))
    }

    /// What stands in an arch: bars in front, and the dark behind.
    pub fn arch_slabs(&self, (high, deep): (f32, f32), x: f32, out: &mut Vec<Slab>) {
        let high = high as i32;
        let mut put = |kind, low, high| {
            out.push(Slab {
                kind,
                block: 0,
                low,
                high,
            });
        };
        if deep >= DEEP * self.px {
            put(Kind::Gloom, 0, high);
        } else if (2.0..3.0).contains(&deep) {
            let each = (BARS * self.px).round().max(3.0) as i32;
            // Counted from the middle, so that both sides are alike.
            let off = (x - (x / self.px).floor() * self.px - self.px / 2.0).floor() as i32;
            if (off + 1).rem_euclid(each) < 2 {
                put(Kind::Bars, 0, high);
            } else {
                let z = (0.3 * self.px) as i32;
                put(Kind::Bars, z, z + 1);
            }
        }
    }

    /// The ink of a stone around an arch, if one is there.
    pub fn arch_stone(&self, x: f32, y: f32, z: f32) -> Option<f32> {
        let (tx, ty) = self.tile(x, y);
        let stand = self.b.stand(tx, ty);
        if !stand.arch || stand.joins & bit(Tri::S) != 0 || !self.runs() {
            return None;
        }
        let half = (WIDE * self.px / 2.0).round();
        let (off, up) = (x - (tx as f32 + 0.5) * self.px, z - SIDES * self.px);
        let thick = (0.12 * self.px).round();
        let (d, along) = if up > 0.0 {
            (off.hypot(up) - half, off.atan2(up) * half)
        } else {
            (off.abs() - half, off.signum() * (half * 1.57 - up))
        };
        if !(0.0..thick).contains(&d) {
            return None;
        }
        // The one in the middle at the top is the largest.
        let joint = (along + 2.5).rem_euclid(5.0) < 1.0;
        Some(if joint { MIDDLE - 2.0 } else { MIDDLE + 1.0 })
    }

    /// The walk where it rises: step and light of a stone of its stair, and whether that is the front of one. None where it
    /// is level.
    pub fn stair(&self, x: f32, y: f32, under: i32) -> Option<(f32, bool)> {
        if !self.runs() {
            return None;
        }
        let row = self.lengthwise(&self.stand_at(x, y).0);
        let own = self.step(x, y);
        let to = |d: i32| {
            let d = d as f32;
            let at = if row {
                self.step(x + d, y)
            } else {
                self.step(x, y + d)
            };
            at - own
        };
        let high = (STEP as f32 * self.px / Stand::PARTS as f32).round() as i32;
        // Level ground before the first step and behind the last is no stair.
        let deep = (self.px / 4.0) as i32;
        let near = |k: i32| to(-k) != 0 || to(k) != 0;
        if !(1..=deep).any(near) {
            return None;
        }
        if !row && under > 0 && to(1) < 0 {
            return Some((MIDDLE - if under >= high { 6.0 } else { 5.0 }, true));
        }
        let light = if to(1) < 0 || to(-1) < 0 {
            // The edge one steps on.
            2.0
        } else if to(-1) > 0 || row && to(1) > 0 {
            -2.0
        } else if !row && (1..=high + 1).any(|k| to(k) > 0) {
            // Behind a step that leads down away from the viewer.
            -5.0
        } else {
            1.0
        };
        Some((MIDDLE + light, false))
    }

    /// Bars and the dark behind them.
    pub fn arch_look(&self, h: &Hit) -> Ink {
        let (ramp, step) = if h.kind == Kind::Bars {
            let off = i32::from(h.x) - self.px as i32 / 2;
            let each = (BARS * self.px).round().max(3.0) as i32;
            let off = off.rem_euclid(self.px as i32);
            let off = if off * 2 < self.px as i32 {
                off
            } else {
                off - self.px as i32
            };
            let light = (off + 1).rem_euclid(each) == 0;
            (self.shell.door.knob.index, if light { 2.0 } else { 1.0 })
        } else {
            (self.shell.door.knob.index, 0.0)
        };
        super::look::plain(ramp, step)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Frame, House, Kind, Plan, raster};
    use content::{Content, Ref};
    use core_::{Building, Point, Stand};

    fn wall(shell: u16, at: Point, (w, h): (u8, u8), stands: Vec<Stand>) -> Building {
        Building {
            shell,
            at,
            w,
            h,
            cells: vec![15; usize::from(w) * usize::from(h)],
            floors: 1,
            doors: Vec::new(),
            level: 0,
            family: 1,
            seed: 7,
            ruin: 0,
            stands,
        }
    }

    fn walls(c: &Content) -> Vec<Ref<content::Shell>> {
        let mut out: Vec<_> = c
            .settlements
            .iter()
            .filter_map(|s| Some(s.2.walls?.wall))
            .collect();
        out.sort_unstable_by_key(|r| r.index);
        out.dedup_by_key(|r| r.index);
        out
    }

    /// Two pieces of one wall, put side by side, look like one piece that is as long.
    #[test]
    fn pieces_join_without_a_seam() {
        let c = Content::embedded().unwrap();
        for px in [16u16, 32] {
            let set = crate::Tileset::new(&c, px);
            for r in walls(&c) {
                let high = (c.shells[r].storey * 120.0).round() as i16;
                let still = |n: usize| {
                    let level = Stand {
                        walk: [high; 2],
                        ..Stand::default()
                    };
                    vec![level; n]
                };
                let mut one = [wall(r.index, Point::default(), (4, 1), still(4))];
                core_::join(&mut one);
                let mut two = [
                    wall(r.index, Point::default(), (2, 1), still(2)),
                    wall(r.index, Point::new(2, 0), (2, 1), still(2)),
                ];
                core_::join(&mut two);
                let look = |b: &Building| {
                    let house = House::new(&set.stock, b, House::masses(&set.stock, b));
                    let mut out = std::collections::BTreeMap::new();
                    for part in 0..i32::from(Plan::parts(b)) {
                        let f = Frame::of(&house, part);
                        let hits = raster(&house, &f);
                        for (x, y) in (0..f.h).flat_map(|y| (0..f.w).map(move |x| (x, y))) {
                            let hit = hits[(y * (f.w + 2) + x + 1) as usize];
                            if let Some(h) = hit.filter(|h| !house.beyond(h)) {
                                let at = (x + f.x0 + b.at.x * i32::from(px), y + f.y0);
                                out.insert(at, (h.kind as u8, h.z));
                            }
                        }
                    }
                    out
                };
                let mut both = look(&two[0]);
                both.extend(look(&two[1]));
                let one = look(&one[0]);
                let odd: Vec<_> = (one.keys().chain(both.keys()))
                    .filter(|k| one.get(k) != both.get(k))
                    .map(|k| (k, one.get(k), both.get(k)))
                    .collect();
                let some = &odd[..odd.len().min(12)];
                let name = c.shells.name(r);
                assert!(odd.is_empty(), "{name} at {px}: {} {some:?}", odd.len());
            }
        }
    }

    /// Where water runs through there are bars and the dark, and no foot in its way.
    #[test]
    fn water_runs_through_an_arch() {
        let c = Content::embedded().unwrap();
        let set = crate::Tileset::new(&c, 32);
        for r in walls(&c) {
            let high = (c.shells[r].storey * 120.0).round() as i16;
            let level = Stand {
                walk: [high; 2],
                ..Stand::default()
            };
            let mut stands = vec![level; 3];
            stands[1].arch = true;
            let b = wall(r.index, Point::default(), (3, 1), stands);
            let house = House::new(&set.stock, &b, House::masses(&set.stock, &b));
            for frame in [Frame::of(&house, 0), Frame::below(&house, 0)] {
                let hits = raster(&house, &frame);
                let count = |k: Kind| hits.iter().flatten().filter(|h| h.kind == k).count();
                assert!(count(Kind::Bars) > 40, "{}", c.shells.name(r));
                let middle = |h: &&super::Hit| (44..52).contains(&h.x);
                let foot = hits.iter().flatten().filter(middle);
                assert_eq!(foot.filter(|h| h.kind == Kind::Foot).count(), 0);
            }
        }
    }

    /// Whichever way a wall runs, its walk goes up by a tile over three of its length, without a leap, and the same wall
    /// cut in two has the same.
    #[test]
    fn a_walk_rises_by_steps_without_a_leap() {
        let c = Content::embedded().unwrap();
        for px in [16u16, 32] {
            let set = crate::Tileset::new(&c, px);
            for r in walls(&c) {
                let high = (c.shells[r].storey * 120.0).round() as i16;
                for (row, turned) in [(true, false), (true, true), (false, false), (false, true)] {
                    let stands: Vec<Stand> = (0..5i16)
                        .map(|k| {
                            let of = |k: i16| high + 40 * (k - 1).clamp(0, 3);
                            let walk = [of(k), of(k + 1)];
                            let back = [of(5 - k), of(4 - k)];
                            Stand {
                                walk: if turned { back } else { walk },
                                ..Stand::default()
                            }
                        })
                        .collect();
                    let size = if row { (5, 1) } else { (1, 5) };
                    let mut one = [wall(r.index, Point::default(), size, stands.clone())];
                    core_::join(&mut one);
                    let [b] = &one;
                    let house = House::new(&set.stock, b, House::masses(&set.stock, b));
                    let p = f32::from(px);
                    let over = |k: i32| {
                        let at = (k as f32 + 0.5, p / 2.0);
                        let (x, y) = if row { at } else { (at.1, at.0) };
                        house.walk_over(x, y).unwrap()
                    };
                    let all: Vec<f32> = (0..5 * i32::from(px)).map(over).collect();
                    let most = all
                        .windows(2)
                        .map(|w| (w[0] - w[1]).abs())
                        .fold(0.0, f32::max);
                    let name = c.shells.name(r);
                    assert!(most <= p / 16.0 + 0.01, "{name} at {px} leaps by {most}");
                    let rise = (all[0] - all[all.len() - 1]).abs();
                    assert_eq!(rise, p, "{name} at {px}");
                }
            }
        }
    }
}
