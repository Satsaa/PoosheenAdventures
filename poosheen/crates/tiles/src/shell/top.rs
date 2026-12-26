//! What stands on level roofs: ways up, cloths on posts, crates and jars. They are matter like the rest of the
//! building, so they hide each other and are hidden as they should.

use super::form::{Block, E, N, S, W};
use super::look::At;
use super::wall::Built;
use super::{House, Kind, Slab, index, pick};
use crate::bake::{FLAT, Frame, Stock, facing};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE};
use content::{Fixture, RoofForm};
use core_::Dir8;

/// A thing on a roof, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub what: Fixture,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub d: i32,
    /// Height of the roof it stands on.
    pub base: i32,
    cloth: u16,
    dice: u32,
}

/// Its width, depth and height, in tiles.
const fn size(f: Fixture) -> (f32, f32, f32) {
    match f {
        Fixture::StairHead => (1.4, 1.1, 1.0),
        Fixture::Trapdoor => (0.85, 0.75, 0.07),
        Fixture::Canopy => (2.2, 1.4, 0.95),
        Fixture::Crates => (1.1, 0.8, 0.8),
        Fixture::Jars => (1.15, 0.6, 0.34),
        Fixture::Rug => (1.3, 0.9, 0.04),
        Fixture::Planter => (1.1, 0.45, 0.5),
    }
}

impl Item {
    /// Its height, in pixels.
    pub fn tall(&self, px: f32) -> f32 {
        size(self.what).2 * px
    }
}

/// Tiles the low wall takes from a roof.
const RING: f32 = 0.2;

impl House<'_> {
    /// Pixels inward from the outer walls of all blocks together.
    fn within(&self, x: f32, y: f32) -> f32 {
        self.blocks
            .iter()
            .filter(|k| !k.tower)
            .map(|k| k.nearest(x, y).1)
            .fold(f32::MIN, f32::max)
    }

    /// Whether the walk along the low wall lies here.
    pub fn walk(&self, k: &Block, x: f32, y: f32) -> bool {
        self.walk_wide > 0.0 && !k.tower && self.within(x, y) < self.walk_wide
    }

    /// Pixels from the walls in to where the walk ends. 0 without one.
    pub fn place_walk(&self) -> f32 {
        let Some((_, wide)) = self.shell.roof.top.as_ref().and_then(|t| t.walk) else {
            return 0.0;
        };
        // It goes around something, or there is no point in it.
        let room = self
            .blocks
            .iter()
            .filter(|k| !k.tower && matches!(k.roof, RoofForm::Flat { .. }))
            .map(|k| (k.sides[E] + k.sides[W]).min(k.sides[N] + k.sides[S]))
            .fold(0.0, f32::max);
        let wide = RING + wide;
        if room < (2.0 * wide + 1.4) * self.px {
            return 0.0;
        }
        (wide * self.px).round()
    }

    /// Furnishes the level roofs. The same share of any size, so large ones have more.
    pub fn furnish(&self) -> Vec<Item> {
        let mut out = Vec::new();
        let Some(top) = self.shell.roof.top.as_ref().filter(|_| self.b.ruin < 15) else {
            return out;
        };
        let p = self.px;
        for (i, k) in self.blocks.iter().enumerate() {
            if k.tower && matches!(k.roof, RoofForm::Flat { .. }) {
                let (w, d, _) = size(Fixture::Trapdoor);
                let middle = |a: f32, b: f32| (a - b) / 2.0;
                let (x, y) = (
                    middle(k.sides[E], k.sides[W]),
                    middle(k.sides[S], k.sides[N]),
                );
                out.push(self.item(
                    Fixture::Trapdoor,
                    (x - w * p / 2.0, y - d * p / 2.0),
                    k.walls,
                    hash(i as i32, 1, self.b.seed),
                ));
            }
        }
        let Some(base) = self
            .blocks
            .iter()
            .find(|k| !k.tower && matches!(k.roof, RoofForm::Flat { .. }))
            .map(|k| k.walls)
        else {
            return out;
        };
        // All tiles in an order of their own, so that no side fills up first.
        let mut spots: Vec<(u32, i32, i32)> = (0..i32::from(self.b.h))
            .flat_map(|y| (0..i32::from(self.b.w)).map(move |x| (x, y)))
            .map(|(x, y)| (hash(x, y, self.b.seed ^ 0x70b), x, y))
            .collect();
        spots.sort_unstable();
        let mut up = pick(&top.ways, self.dice(20));
        // First the way up, wherever there is room, then the rest by likelihood.
        for (dice, x, y) in &spots {
            let Some(way) = up else { break };
            if let Some(i) = self.fit(way, (*x, *y), base, *dice, &out) {
                out.push(i);
                up = None;
            }
        }
        for (dice, x, y) in &spots {
            if unit(*dice, 2) < top.share
                && let Some(what) = pick(&top.things, hash(*x, *y, *dice))
                && let Some(i) = self.fit(what, (*x, *y), base, *dice, &out)
            {
                out.push(i);
            }
        }
        out
    }

    fn item(&self, what: Fixture, (x, y): (f32, f32), base: f32, dice: u32) -> Item {
        let (w, d, _) = size(what);
        let top = self.shell.roof.top.as_ref();
        Item {
            what,
            x: x.round() as i32,
            y: y.round() as i32,
            w: (w * self.px).round() as i32,
            d: (d * self.px).round() as i32,
            base: base as i32,
            cloth: top.map_or(0, |t| index(pick(&t.cloths, dice))),
            dice,
        }
    }

    /// The thing about the middle of a tile, if it has room there.
    fn fit(
        &self,
        what: Fixture,
        (x, y): (i32, i32),
        base: f32,
        dice: u32,
        others: &[Item],
    ) -> Option<Item> {
        let p = self.px;
        let (w, d, high) = size(what);
        let off = |n: u32| 0.5 + 0.5 * (unit(dice, n) - 0.5);
        let corner = (
            (x as f32 + off(5) - w / 2.0) * p,
            (y as f32 + off(6) - d / 2.0) * p,
        );
        let i = self.item(what, corner, base, dice);
        let (x0, y0) = (i.x as f32, i.y as f32);
        let (x1, y1) = (x0 + w * p, y0 + d * p);
        let gap = (0.22 * p).round();
        // A walk is kept free.
        let edge = self.walk_wide.max(RING * p) + gap;
        let points = [
            (x0, y0),
            (x1, y0),
            (x0, y1),
            (x1, y1),
            ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
        ];
        if points.iter().any(|(x, y)| self.within(*x, *y) < edge) {
            return None;
        }
        // Whatever is north of something high would be hidden by it.
        let clear = |[a0, b0, a1, b1]: [f32; 4], tall: f32| {
            x1 + gap < a0 || x0 - gap > a1 || y1 + gap + tall < b0 || y0 - gap - high * p > b1
        };
        let towers = self.blocks.iter().filter(|k| k.tower).all(|k| {
            clear(
                [-k.sides[W], -k.sides[N], k.sides[E], k.sides[S]],
                k.walls - base,
            )
        });
        let apart = others.iter().all(|o| {
            let tall = size(o.what).2 * p;
            clear([o.x, o.y, o.x + o.w, o.y + o.d].map(|v| v as f32), tall)
        });
        let chimney = self
            .chimney
            .is_none_or(|c| clear(c.map(|v| v as f32), 0.5 * p));
        (towers && apart && chimney).then_some(i)
    }

    /// The matter of a thing over a pixel of ground.
    pub fn thing_slabs(&self, n: usize, x: i32, y: i32, out: &mut Vec<Slab>) {
        let i = &self.items[n];
        let (lx, ly) = (x - i.x, y - i.y);
        if lx < 0 || ly < 0 || lx >= i.w || ly >= i.d {
            return;
        }
        let p = self.px;
        let tall = size(i.what).2 * p;
        let mut add = |low: f32, high: f32| {
            out.push(Slab {
                kind: Kind::Thing,
                block: n as u8,
                low: i.base + low.round() as i32,
                high: i.base + high.round() as i32,
            });
        };
        match i.what {
            Fixture::StairHead | Fixture::Trapdoor | Fixture::Rug => add(0.0, tall.max(1.0)),
            Fixture::Canopy => {
                let post = (p / 12.0).round().max(1.0) as i32;
                let side = |v: i32, long: i32| {
                    (1..=post).contains(&v) || (1..=post).contains(&(long - 1 - v))
                };
                // It slopes to the south.
                let high = tall - 0.22 * tall * ly as f32 / i.d as f32;
                if side(lx, i.w) && side(ly, i.d) {
                    add(0.0, high - 2.0);
                }
                add(high - 2.0, high);
            }
            Fixture::Crates => {
                if let Some(c) = self.crate_at(i, lx, ly) {
                    add(0.0, c.4 * p);
                }
            }
            Fixture::Jars => {
                if let Some((_, _, r, d)) = self.jar_at(i, lx, ly) {
                    // Round shoulders, and a neck.
                    let t = d / r;
                    add(0.0, tall * if t < 0.5 { 1.0 } else { 0.96 - 0.4 * t * t });
                }
            }
            Fixture::Planter => {
                let rim = tall * 0.42;
                let n = noise(x as f32 / p, y as f32 / p, 0.16, [64.0; 2], i.dice);
                let inner = lx > 0 && lx < i.w - 1 && ly > 0 && ly < i.d - 1;
                add(0.0, if inner { rim + (tall - rim) * n } else { rim });
            }
        }
    }

    /// The box at a point: its west and north side, width, depth and height in tiles.
    fn crate_at(&self, i: &Item, lx: i32, ly: i32) -> Option<(f32, f32, f32, f32, f32)> {
        const BOXES: [(f32, f32, f32, f32, f32); 3] = [
            (0.0, 0.0, 0.55, 0.45, 0.72),
            (0.6, 0.05, 0.48, 0.42, 0.42),
            (0.22, 0.42, 0.42, 0.36, 0.3),
        ];
        let (x, y) = (lx as f32 / self.px, ly as f32 / self.px);
        // Not every heap has all three.
        BOXES
            .into_iter()
            .enumerate()
            .filter(|(k, _)| *k == 0 || unit(i.dice, 9 + *k as u32) < 0.75)
            .map(|(_, b)| b)
            .find(|(a, b, w, d, _)| (*a..a + w).contains(&x) && (*b..b + d).contains(&y))
    }

    /// The jar at a point: its middle, its radius and how far from the middle the point is, in pixels.
    fn jar_at(&self, i: &Item, lx: i32, ly: i32) -> Option<(f32, f32, f32, f32)> {
        let p = self.px;
        (0..3)
            .filter(|k| *k == 0 || unit(i.dice, 12 + *k) < 0.7)
            .map(|k| {
                let r = (0.16 + 0.04 * unit(i.dice, 15 + k)) * p;
                let x = (0.21 + 0.36 * k as f32) * p;
                let y = (0.21 + 0.18 * unit(i.dice, 18 + k)) * p;
                let (dx, dy) = (lx as f32 + 0.5 - x, ly as f32 + 0.5 - y);
                (x, y, r, (dx * dx + dy * dy).sqrt())
            })
            .find(|(_, _, r, d)| d < r)
    }

    pub fn thing(&self, stock: &Stock, h: &At, built: Option<Built>) -> (Ink, Frame, u16) {
        let i = &self.items[h.block as usize];
        let walls = self.choice.walls;
        let Some(top) = &self.shell.roof.top else {
            return (super::look::plain(0, 0.0), FLAT, walls);
        };
        let p = self.px;
        let (lx, ly, z) = (h.x - i.x, h.y - i.y, h.z - i.base);
        let (east, south) = (i.w - 1 - lx, i.d - 1 - ly);
        let level = h.under == 0 || !h.edge;
        let front = facing(Dir8::S);
        let ink = super::look::plain;
        let wood = top.wood.index;
        let rim = lx == 0 || ly == 0 || east == 0 || south == 0;
        // Boards of a hand's width along x.
        let boards = |v: i32| {
            let wide = (p * 0.17).round().max(3.0) as i32;
            match v.rem_euclid(wide) {
                0 => MIDDLE - 1.5,
                1 => MIDDLE + 1.0,
                _ => MIDDLE,
            }
        };
        match i.what {
            Fixture::StairHead => {
                if level {
                    let far = lx.min(ly).min(east).min(south);
                    let step = match far {
                        0 => MIDDLE + 2.0,
                        1 => MIDDLE - 2.0,
                        _ => MIDDLE + 1.0,
                    };
                    return (ink(stock.wall_ramp(walls), step), FLAT, walls);
                }
                let half = (0.27 * p).round();
                let x = lx as f32 + 0.5 - i.w as f32 / 2.0;
                let tall = (0.74 * p).round();
                if x.abs() < half && (z as f32) < tall {
                    // Open, with the first steps to see.
                    let tread = (z as f32) < tall * 0.45 && z % 3 == 0;
                    let step = if tread { 1.0 } else { 0.0 };
                    return (ink(top.wood.index, step), front, walls);
                }
                if x.abs() < half + 2.0 && (z as f32) < tall + 2.0 {
                    return (ink(self.choice.trim, MIDDLE + 1.0), front, walls);
                }
                self.made(stock, built, walls)
            }
            Fixture::Trapdoor => {
                if !level {
                    return (ink(wood, 0.0), front, walls);
                }
                let ring = (lx - i.w / 2).abs() <= 1 && (south - i.d / 5).abs() <= 1;
                let step = if rim { MIDDLE - 2.0 } else { boards(lx) };
                if ring {
                    return (ink(self.shell.door.knob.index, MIDDLE + 1.0), FLAT, walls);
                }
                // Two straps across it.
                let strap = [i.d / 4, i.d * 3 / 4].contains(&ly);
                (ink(wood, if strap { 0.5 } else { step }), FLAT, walls)
            }
            Fixture::Canopy => {
                // Only the cloth is ever at this height over a pixel.
                let high = 0.95 * p * (1.0 - 0.22 * ly as f32 / i.d as f32);
                if (z as f32) < high - 2.5 {
                    return (ink(wood, MIDDLE - 1.0), front, walls);
                }
                let stripe = ((lx as f32 / (p * 0.22)) as i32) % 2 == 0;
                let ramp = if stripe { i.cloth } else { self.choice.trim };
                let step = if south < (p * 0.1) as i32 || !level {
                    MIDDLE - 1.0
                } else if ly < 2 {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + 1.0
                };
                (ink(ramp, step), if level { FLAT } else { front }, walls)
            }
            Fixture::Rug => {
                let far = lx.min(east).min(ly).min(south);
                let fringe = (lx == 0 || east == 0) && ly % 2 == 0;
                let diamond = {
                    let c = (p * 0.36).max(4.0);
                    let (u, v) = (
                        (lx as f32 - i.w as f32 / 2.0).rem_euclid(c) - c / 2.0,
                        ly as f32 - i.d as f32 / 2.0,
                    );
                    u.abs() + v.abs() < c * 0.42
                };
                let (ramp, step) = if fringe || far == (p * 0.09) as i32 {
                    (self.choice.trim, MIDDLE + 1.0)
                } else if diamond {
                    (self.choice.trim, MIDDLE)
                } else {
                    (i.cloth, if far < 2 { MIDDLE - 1.0 } else { MIDDLE })
                };
                (ink(ramp, step), FLAT, walls)
            }
            Fixture::Crates => {
                let (a, b, w, d, high) = self
                    .crate_at(i, lx, ly)
                    .unwrap_or((0.0, 0.0, 1.0, 1.0, 1.0));
                let (u, v) = (lx - (a * p).ceil() as i32, ly - (b * p).ceil() as i32);
                let wide = (w * p) as i32;
                let edge = |v: i32, long: i32| v < 1 || v >= long - 1;
                if level {
                    let rim = edge(u, wide) || edge(v, (d * p) as i32);
                    let step = if rim { MIDDLE + 2.0 } else { boards(v) + 0.6 };
                    return (ink(wood, step), FLAT, walls);
                }
                let tall = (high * p) as i32;
                let frame = edge(u, wide) || edge(z, tall);
                let brace = (u * tall - z * wide).abs() < tall.max(wide);
                let step = if frame {
                    MIDDLE + 1.0
                } else if brace {
                    MIDDLE
                } else {
                    MIDDLE - 1.0
                };
                (ink(wood, step), front, walls)
            }
            Fixture::Jars => {
                let (x, y, r, d) = self.jar_at(i, lx, ly).unwrap_or((0.0, 0.0, 1.0, 0.0));
                let side = (lx as f32 + 0.5 - x) / r;
                let ramp = top.clay.index;
                if level && d < 0.34 * r {
                    return (ink(ramp, 0.0), FLAT, walls);
                }
                let band = !level && z == (0.16 * p) as i32;
                let step = MIDDLE - (side * 2.0 + 0.3).round()
                    + if d < 0.62 * r && level { 2.0 } else { 0.0 }
                    - if band { 1.0 } else { 0.0 };
                let round = Frame {
                    out: [side * 0.7, ((ly as f32 - y) / r).max(0.2) * 0.7, 0.5],
                    ..front
                };
                (ink(ramp, step), round, walls)
            }
            Fixture::Planter => {
                if !level && (z as f32) < 0.21 * p {
                    return (ink(wood, boards(z)), front, walls);
                }
                if rim {
                    return (ink(wood, MIDDLE + 1.0), FLAT, walls);
                }
                let n = unit(hash(h.x, h.y - h.z, i.dice), 3);
                if n > 0.88 {
                    return (ink(i.cloth, MIDDLE + 1.0), FLAT, walls);
                }
                (
                    ink(top.leaf.index, MIDDLE + (n * 3.4).floor() - 1.0),
                    FLAT,
                    walls,
                )
            }
        }
    }
}
