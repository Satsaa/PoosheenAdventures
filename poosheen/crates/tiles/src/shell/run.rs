//! Walls that go on for long over land and water: pieces that join without an end between them, feet that follow the
//! ground, a walk on top that rises by steps, and arches with bars where water runs through.

use super::form::{Block, E, N, S, W};
use super::{Hit, House, Kind, Slab};
use crate::noise::{hash, unit};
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

/// A ruin uses a different seed for the damage to each piece. Its builders still
/// belong to one family, so their work meets where the pieces join.
pub(super) fn style(b: &Building) -> u32 {
    let seed = if b.ruin > 0 { 0 } else { b.seed };
    hash(b.family as i32, seed as i32, 0x7ee7)
}

/// An integral number of merlons per tile keeps corners and adjoining pieces in phase.
pub(super) struct Battlement {
    pitch: f32,
    width: f32,
    high: f32,
    low: f32,
    pub coping: bool,
}

impl Battlement {
    pub fn of(b: &Building, px: f32) -> Self {
        if b.stands.is_empty() {
            return Self {
                pitch: px / 2.0,
                width: 0.5,
                high: 1.0,
                low: 0.45,
                coping: false,
            };
        }
        let dice = style(b);
        Self {
            pitch: px / if unit(dice, 0) < 0.32 { 3.0 } else { 2.0 },
            width: 0.4 + 0.25 * unit(dice, 1),
            high: 0.82 + 0.18 * unit(dice, 2),
            low: 0.26 + 0.23 * unit(dice, 3),
            coping: unit(dice, 4) < 0.45,
        }
    }

    pub fn rise(&self, gap: bool) -> f32 {
        if gap { self.low } else { self.high }
    }

    /// Even numbers are merlons, odd numbers the gaps between them.
    pub fn tooth(&self, x: f32) -> i32 {
        let at = x / self.pitch;
        let part = at - at.floor();
        let half = 0.5 * self.width;
        2 * at.floor() as i32 + i32::from(part >= half) + i32::from(part >= 1.0 - half)
    }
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
                // Extending a solid wall into the other half of a side gate would hide the doors before
                // the overlap is cropped. The arch ribs themselves meet at the edge.
                let split = |g: core_::Gate| {
                    !g.row && (t == Tri::N && g.at > 0 || t == Tri::S && g.at + 1 < g.wide)
                };
                if b.stand(x, y).gate.is_some_and(split) {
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
    pub fn runs(&self) -> bool {
        thin(self.b)
            && (self.blocks.first()).is_some_and(|k| matches!(k.roof, RoofForm::Flat { .. }))
    }

    /// The tile of a pixel of ground.
    fn tile(&self, x: f32, y: f32) -> (i32, i32) {
        let at = |v: f32| (v / self.px).floor() as i32;
        (at(x), at(y))
    }

    /// The tile of the wall that a point belongs to, or the one it goes on from there.
    pub fn stand_at(&self, x: f32, y: f32) -> (Stand, (i32, i32), Option<Tri>) {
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

    /// Pixels its foot is up there: less than 0 where the land falls away before it. Whatever lies over it there has no
    /// straight edge.
    pub fn base(&self, x: f32, y: f32) -> i32 {
        if self.b.stands.is_empty() {
            return 0;
        }
        let (s, (tx, _), _) = self.stand_at(x, y);
        // Beyond a piece it goes on as it ends there.
        let at = ((x / self.px - tx as f32) * 8.0).clamp(0.0, 8.0);
        let k = (at as usize).min(7);
        let [a, b] = [s.foot[k], s.foot[k + 1]].map(f32::from);
        let part = self.px / Stand::PARTS as f32;
        let up = (a + (b - a) * (at - k as f32)) * part;
        if a == b {
            return up.round() as i32;
        }
        // Lumps of rock, each a few pixels wide, that lie over it by more or less.
        let lump = ((x - tx as f32 * self.px) / (0.09 * self.px)) as i32;
        // The same in both rows of a wall that goes on in the next one.
        let more = unit(hash(lump, i32::from(b > a), 0xf007), 0) - 0.4;
        (up + more * 0.12 * self.px).round() as i32
    }

    /// Whether a hit is seen only where the wall goes on in the row before it, which draws that itself. What is
    /// left inside of a ruin lies in both.
    pub fn twice(&self, h: &Hit) -> bool {
        h.z <= 0 && h.kind != Kind::Floor && !self.b.stands.is_empty() && {
            let (s, _, beyond) = self.stand_at(f32::from(h.x) + 0.5, f32::from(h.y) + 0.5);
            beyond.is_none() && s.jog < 0
        }
    }

    /// For what is left inside of a wall that goes on over a slope: how far the land may come up through it, which it
    /// has to lie over. None where that lies before the wall as well, over its foot.
    pub fn filling(&self, h: &Hit) -> Option<i32> {
        if h.kind != Kind::Floor || self.b.stands.is_empty() {
            return Some(0);
        }
        let (x, y) = (f32::from(h.x) + 0.5, f32::from(h.y) + 0.5);
        let (s, (_, ty), _) = self.stand_at(x, y);
        let front = ((ty + 1) as f32 * self.px) as i32 - self.base(x, y).max(0);
        if s.joins & bit(Tri::S) == 0 && i32::from(h.y) - i32::from(h.z) >= front {
            return None;
        }
        let level = s.jog == 0 && s.ground == [0; 2] && s.foot == [0; 9];
        Some(if level { 0 } else { self.px as i32 })
    }

    /// How high the course it stands on comes there, which rises by whole stones.
    pub fn ledge(&self, x: f32, y: f32) -> i32 {
        let high = self.shell.plinth.map_or(0.13, |p| p.1) * self.px;
        let high = high.round().max(1.0) as i32;
        // Each stone of it lies over the highest rock there is below it.
        let wide = (0.25 * self.px).round().max(1.0);
        let from = (x / wide).floor() * wide;
        let base = (0..wide as i32).map(|i| self.base(from + i as f32 + 0.5, y));
        let base = base.max().unwrap_or(0);
        ((base + high - 1).div_euclid(high) + 1) * high
    }

    /// Whether the wall goes on over a point that is not over the building.
    pub fn goes_on(&self, x: f32, y: f32) -> bool {
        self.stand_at(x, y).2.is_some()
    }

    /// Whether a tile of the wall runs along a row.
    pub fn lengthwise(&self, s: &Stand) -> bool {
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

    /// Pixels the walk is above the building's level where the wall runs along a row. There it rises by steps as wide as
    /// a crenel and a gap, so that each crenel stands level on its own.
    fn tread(&self, x: f32, y: f32) -> f32 {
        let part = self.px / Stand::PARTS as f32;
        let usual = self.storey / self.px * Stand::PARTS as f32;
        let of = |tooth: i32| {
            let middle = tooth as f32 * self.battlement.pitch / 2.0;
            self.storey.round() + ((self.heights(middle, y).1 - usual) * part).round()
        };
        let own = self.battlement.tooth(x);
        if own.rem_euclid(2) == 0 {
            of(own)
        } else {
            of(own - 1).min(of(own + 1))
        }
    }

    /// Pixels the walk is above the ground of a point, for a wall that goes on.
    pub fn walk_over(&self, x: f32, y: f32) -> Option<f32> {
        self.runs().then(|| {
            let part = self.px / Stand::PARTS as f32;
            if self.lengthwise(&self.stand_at(x, y).0) {
                return self.tread(x, y) - (self.heights(x, y).0 * part).round();
            }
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
        if !aside && self.lengthwise(&self.stand_at(x, y).0) {
            let gap = self.battlement.tooth(x).rem_euclid(2) != 0;
            return Some((gap, self.tread(x, y) - ground.round()));
        }
        // Measure along the land where the wall runs up or down a cliff.
        let of = |x: f32, y: f32| {
            let v = if aside {
                y + self.heights(x, y).0 * part
            } else {
                x
            };
            self.battlement.tooth(v)
        };
        let own = of(x, y);
        // The height at its middle, as told by its two ends.
        let end = |way: f32| {
            let far = (1..=self.battlement.pitch as i32).take_while(|k| {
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
        if row {
            // The front of a step looks along the row, so all there is of it is a line, and its edge in the light.
            let own = self.tread(x, y);
            let up = |d: i32| self.tread(x + d as f32, y) - own;
            let dark = (self.px / 16.0) as i32;
            return if under > 0 {
                None
            } else if (1..=dark).any(|d| up(d) > 0.0 || up(-d) > 0.0) {
                Some((MIDDLE - 5.0, false))
            } else if up(1) < 0.0 || up(-1) < 0.0 {
                Some((MIDDLE + 3.0, false))
            } else if [-1, 1]
                .iter()
                .any(|d| up(d * self.battlement.pitch.round() as i32) != 0.0)
            {
                Some((MIDDLE + 1.0, false))
            } else {
                None
            };
        }
        let own = self.step(x, y);
        let to = |d: i32| self.step(x, y + d as f32) - own;
        let high = (STEP as f32 * self.px / Stand::PARTS as f32).round() as i32;
        // Level ground before the first step and behind the last is no stair.
        let deep = (self.px / 4.0) as i32;
        let near = |k: i32| to(-k) != 0 || to(k) != 0;
        if !(1..=deep).any(near) {
            return None;
        }
        if under > 0 && to(1) < 0 {
            return Some((MIDDLE - if under >= high { 6.0 } else { 5.0 }, true));
        }
        let light = if to(1) < 0 || to(-1) < 0 {
            // The edge one steps on.
            2.0
        } else if to(-1) > 0 {
            -2.0
        } else if (1..=high + 1).any(|k| to(k) > 0) {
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

    #[test]
    fn an_opening_crosses_pieces_without_blocking_the_street() {
        let c = Content::embedded().unwrap();
        let set = crate::Tileset::new(&c, 16);
        for r in walls(&c) {
            let stand = Stand {
                walk: [(c.shells[r].storey * Stand::PARTS as f32).round() as i16; 2],
                ..Stand::default()
            };
            for row in [true, false] {
                let piece = |at, k| {
                    let pos = if row {
                        Point::new(at, 0)
                    } else {
                        Point::new(0, at)
                    };
                    let size = if row { (2, 1) } else { (1, 2) };
                    let mut b = wall(r.index, pos, size, vec![stand; 2]);
                    b.cells[k] = 0;
                    b.stands[k].gate = Some(core_::Gate {
                        row,
                        kind: core_::Opening::Doors,
                        ..core_::Gate::default()
                    });
                    b
                };
                let mut pieces = [piece(0, 1usize), piece(2, 0usize)];
                core_::join(&mut pieces);
                for (i, b) in pieces.iter().enumerate() {
                    let g = b.stands[1 - i].gate.unwrap();
                    assert_eq!((g.at, g.wide), (i as u8, 2));
                    assert_eq!(b.cells[1 - i], 0);
                    let plan = Plan::of(b);
                    assert_eq!(plan.cells, [15, 15]);
                    let house = House::new(&set.stock, &plan, House::masses(&set.stock, &plan));
                    let hits = raster(&house, &Frame::of(&house, 0));
                    // On the side the southern leaf is behind its own jamb.
                    if row || i == 0 {
                        assert!(hits.iter().flatten().any(|h| h.kind == Kind::Leaf));
                    }
                    assert!(
                        !hits
                            .iter()
                            .flatten()
                            .any(|h| matches!(h.kind, Kind::Bars | Kind::Gloom))
                    );
                }
            }
        }
    }

    #[test]
    fn a_breach_keeps_masonry_over_walkable_ground_even_in_ruins() {
        let c = Content::embedded().unwrap();
        for px in [16u16, 32] {
            let set = crate::Tileset::new(&c, px);
            let p = i32::from(px);
            for r in walls(&c) {
                let stand = Stand {
                    walk: [(c.shells[r].storey * Stand::PARTS as f32).round() as i16; 2],
                    ..Stand::default()
                };
                let mut wall = wall(r.index, Point::default(), (3, 1), vec![stand; 3]);
                wall.cells[1] = 0;
                wall.stands[1].gate = Some(core_::Gate {
                    row: true,
                    kind: core_::Opening::Breach,
                    ..core_::Gate::default()
                });
                core_::join(std::slice::from_mut(&mut wall));
                for ruin in [0, 65] {
                    wall.ruin = ruin;
                    let plan = Plan::of(&wall);
                    assert_eq!(wall.cell(1, 0), 0);
                    let house = House::new(&set.stock, &plan, House::masses(&set.stock, &plan));
                    let mut slabs = Vec::new();
                    for y in 0..p + 2 {
                        house.slabs(p + p / 2, y, &mut slabs);
                    }
                    assert!(slabs.iter().all(|s| s.low > 0));
                    let lintel = slabs.iter().find(|s| s.kind == Kind::Wall).unwrap();
                    assert!(lintel.high > lintel.low);
                    assert!((0.4..=0.65).contains(&(lintel.low as f32 / p as f32)));
                    if ruin == 0 {
                        // Both parapets repeat the full profile of the unbroken tile.
                        let mut top = |x, y| {
                            slabs.clear();
                            house.slabs(x, y, &mut slabs);
                            slabs.iter().find(|s| s.kind == Kind::Parapet).unwrap().high
                        };
                        for y in [0, p - 1] {
                            for x in 0..p {
                                assert_eq!(
                                    top(x, y),
                                    top(x + p, y),
                                    "{} at {x},{y}",
                                    c.shells.name(r)
                                );
                            }
                        }
                    }
                }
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
                    // Along a row a step is as wide as from one crenel to the next, half a tile, and else a small one.
                    let step = if row { (p / 6.0).ceil() } else { p / 16.0 };
                    assert!(most <= step + 0.01, "{name} at {px} leaps by {most}");
                    let rise = (all[0] - all[all.len() - 1]).abs();
                    assert_eq!(rise, p, "{name} at {px}");
                }
            }
        }
    }
}
