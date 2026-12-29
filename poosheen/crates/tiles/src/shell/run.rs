//! Walls that go on for long over land and water: pieces that join without an end between them, feet that follow the
//! ground, steps where the top leads up, and arches with bars where water runs through.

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
/// Steps to a tile.
const STEPS: i32 = 4;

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

    /// How the ground stands there, for the foot of it. What is right outside goes with the tile it is beside.
    fn stand_at(&self, x: f32, y: f32) -> Stand {
        let (tx, ty) = self.tile(x, y);
        let (w, h) = (i32::from(self.b.w), i32::from(self.b.h));
        self.b.stand(tx.clamp(0, w - 1), ty.clamp(0, h - 1))
    }

    /// Pixels its foot is up there.
    pub fn base(&self, x: f32, y: f32) -> i32 {
        if self.b.stands.is_empty() {
            return 0;
        }
        let foot = f32::from(self.stand_at(x, y).foot);
        (foot * self.px / 16.0).round() as i32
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

    /// Steps by which the top of a wall is lighter or darker for the stair on it.
    pub fn tread(&self, x: f32, y: f32) -> f32 {
        let (tx, ty) = self.tile(x, y);
        let stand = self.b.stand(tx, ty);
        let along = bit(Tri::E) | bit(Tri::W);
        if stand.steps == 0 || stand.joins & along == along || !self.runs() {
            return 0.0;
        }
        let deep = self.px as i32 / STEPS;
        let at = (y.floor() as i32).rem_euclid(deep);
        match (stand.steps > 0, deep - 1 - at) {
            // The front of the step above is seen where they go up away from the viewer.
            (true, 0) => -3.0,
            (true, 1) => -2.0,
            (true, 2) => 2.0,
            (false, 0) => -2.0,
            (false, 1) => 1.0,
            _ => 0.0,
        }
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
    use core_::{Building, Point, Stand, Tri};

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
                let still = |n: usize| vec![Stand::default(); n];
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
            let mut stands = vec![Stand::default(); 3];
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

    /// A foot that is up or down leaves the top where it is, and nothing of the wall is lower than it.
    #[test]
    fn a_foot_moves_without_the_top() {
        let c = Content::embedded().unwrap();
        let set = crate::Tileset::new(&c, 32);
        for r in walls(&c) {
            let of = |foot: i8| {
                let stand = Stand {
                    foot,
                    joins: 1 << Tri::E as u8 | 1 << Tri::W as u8,
                    ..Stand::default()
                };
                let b = wall(r.index, Point::default(), (1, 1), vec![stand]);
                let house = House::new(&set.stock, &b, House::masses(&set.stock, &b));
                let frame = Frame::of(&house, 0);
                let hits = raster(&house, &frame);
                let own = |h: &&super::Hit| !house.beyond(h);
                let z = || hits.iter().flatten().filter(own).map(|h| h.z);
                let all = (z().min().unwrap(), z().max().unwrap());
                let parts = Plan::parts(&b);
                assert_eq!(parts, 1);
                all
            };
            let (low, high) = of(0);
            assert_eq!(of(8), (low + 16, high));
            assert_eq!(of(-8), (low - 16, high));
        }
    }
}
