//! What walls are built of and what hangs on them. Every stone, board, beam, window, door and leaf is a solid model
//! ([`super::joinery`]), baked for the side of the house it is on and laid at whole pixels, courses from the ground up.
//! A slanting wall is built of the same things as one that looks south, turned with it: nothing is looked up in a flat
//! pattern and pulled aslant.
//!
//! Round and arched windows are only for walls that look south. Seen aslant even a true circle is a leaning egg, so
//! there they have square heads.

use super::form::{Block, E, N, S, SE, SIDES, SW, W};
use super::joinery::{Bit, TUFTS, What, falls, frame_beside, frame_wide, role, slant};
use super::look::{At, plain};
use super::{Frame as Room, Hit, House, Kind, Pane, index};
use crate::bake::{Frame, Stock};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE};
use content::{Fixture, Head, Pattern};
use std::collections::BTreeMap;

/// A pixel of a wall as it was built.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Built {
    ramp: u16,
    step: i8,
    /// See [`Pane::code`].
    glow: u8,
    /// The way it faces, in 127ths.
    out: [i8; 3],
    pub material: u16,
    /// Whether it is the wall itself, and nothing that is in it or on it.
    pub bare: bool,
}

impl Built {
    pub fn seen(&self) -> (Ink, Frame) {
        let ink = Ink {
            glow: f32::from(self.glow) / 255.0,
            ..plain(self.ramp, f32::from(self.step))
        };
        let frame = Frame {
            out: self.out.map(|v| f32::from(v) / 127.0),
            along: [1.0, 0.0, 0.0],
            down: [0.0, 1.0, 0.0],
        };
        (ink, frame)
    }
}

/// How a surface takes the light. What stands upright takes some of it from above, as all walls of the world do.
fn lit(n: [f32; 3]) -> [i8; 3] {
    let n = [
        0.8 * n[0],
        0.8 * n[1],
        0.8 * n[2] + 0.6 * n[0].hypot(n[1]).min(1.0),
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-3);
    n.map(|v| (v / len * 127.0).round() as i8)
}

/// An upright plane of a building that is seen, and which part of its height is meant.
#[derive(Clone, Copy, Debug)]
struct Face {
    /// Its number in [`Site::own`].
    own: u16,
    side: usize,
    /// The row of the picture where it meets the ground, were it to go on to the column 0.
    lead: i32,
    /// Pixels above the ground: above the first and up to the second.
    low: i32,
    high: i32,
    /// How far below its foot the first course of all lies.
    sunk: i32,
    /// Whether it is seen in water, where heights go down the picture.
    under: bool,
}

impl Face {
    /// The point of the picture for a point of the wall, by its column and its height.
    fn spot(&self, x: i32, z: i32) -> (i32, i32) {
        let foot = self.lead + falls(self.side) * x;
        (x, if self.under { foot + z } else { foot - z })
    }

    /// The height of the wall at a point of the picture.
    fn height(&self, x: i32, y: i32) -> i32 {
        let up = self.lead + falls(self.side) * x - y;
        if self.under { -up } else { up }
    }

    fn between(self, low: i32, high: i32) -> Self {
        Self {
            low: self.low.max(low),
            high: self.high.min(high),
            ..self
        }
    }
}

/// What the parts of a piece come out as.
#[derive(Clone, Copy)]
struct Cast {
    ramps: [u16; role::ALL],
    /// Steps by which this one is lighter.
    own: i8,
    /// Ramp and step of the line around it.
    line: Option<(u16, i8)>,
    /// For panes that may be lit: the ramp, when they are, and up to what height they are brightest.
    lamp: Option<(u16, u8, i32)>,
    material: u16,
    bare: bool,
}

/// Where walls are built: the picture of a strip, with one more pixel to each side.
struct Site<'a> {
    raster: art::Raster,
    stock: &'a Stock,
    x0: i32,
    y0: i32,
    w: i32,
    /// Stone courses continue in world coordinates across pieces of a town wall.
    west: i32,
    stone_size: [f32; 2],
    /// The face at each pixel. 0 is none.
    own: Vec<u16>,
    built: Vec<Option<Built>>,
}

/// The first numbers of the sorts of faces. Those of blocks have eight for each.
const WALL: u16 = 1;
const FOOT: u16 = 2049;
const LOW: u16 = 4097;
/// The inner sides of walls and of low walls at the back, seen over what stands before them.
const INNER: u16 = 6145;
const FAR: u16 = 8193;
const DORMER: u16 = 10241;
const HEAD: u16 = 10497;
const STACK: u16 = 10753;

/// How a material is laid. In pixels of the picture and of height.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Courses {
    wide: i32,
    high: i32,
    sort: Sort,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sort {
    Cut,
    Rough,
    Board,
    Log,
}

impl Courses {
    /// Whatever the size of a stone, there is room for a joint and for enough of it to be told on any side.
    fn of(
        pattern: Pattern,
        relief: f32,
        px: f32,
        side: usize,
        stone_size: [f32; 2],
    ) -> Option<Self> {
        let (w, h, sort) = match pattern {
            Pattern::Slabs { w, h, .. } => (w, h, Sort::Cut),
            Pattern::Pebbles { size } => (1.3 * size, 0.9 * size, Sort::Rough),
            Pattern::Crags { w, h } => (w, h, Sort::Rough),
            Pattern::Planks { w, length } => {
                let log = relief > 0.05;
                (length, w, if log { Sort::Log } else { Sort::Board })
            }
            _ => return None,
        };
        let [w, h] = match sort {
            Sort::Cut | Sort::Rough => [w * stone_size[0], h * stone_size[1]],
            Sort::Board | Sort::Log => [w, h],
        };
        let [wide, high] = match (sort, px < 24.0) {
            (Sort::Rough, true) => [5.0, 5.0],
            (Sort::Rough, false) => [6.0, 6.0],
            (_, true) => [4.0, 3.0],
            (_, false) => [5.0, 4.0],
        };
        Some(Self {
            wide: (w * px / slant(side)).round().clamp(wide, 200.0) as i32,
            high: (h * px).round().clamp(high, 200.0) as i32,
            sort,
        })
    }
}

/// Columns, and pixels of height, of a length of a beam.
const LENGTH: i32 = 16;

impl Site<'_> {
    fn px(&self) -> f32 {
        self.stock.px as f32
    }

    /// West, east, lowest and highest of the pixels of a face. The first and the third are not among them.
    fn bounds(&self, f: &Face) -> Option<[i32; 4]> {
        let mut out: Option<[i32; 4]> = None;
        for (i, _) in self.own.iter().enumerate().filter(|(_, o)| **o == f.own) {
            let (x, y) = (i as i32 % self.w + self.x0, i as i32 / self.w + self.y0);
            let z = f.height(x, y);
            if z <= f.low || z > f.high {
                continue;
            }
            let [a, b, c, d] = out.unwrap_or([x - 1, x, z - 1, z]);
            out = Some([a.min(x - 1), b.max(x), c.min(z - 1), d.max(z)]);
        }
        out
    }

    /// Puts a piece on a face, with its spot in this column and at this height.
    fn put(&mut self, f: &Face, what: What, (x, z): (i32, i32), cast: &Cast) {
        let works = &self.stock.pieces.walls;
        let piece = works.get(f.side, what, self.stock.px, f.under, self.raster);
        let (x, y) = f.spot(x, z);
        for (i, bit) in piece.bits.iter().enumerate() {
            let (px, py) = (
                x + piece.x0 + i as i32 % piece.w,
                y + piece.y0 + i as i32 / piece.w,
            );
            let (col, row) = (px - self.x0, py - self.y0);
            if col < 0 || row < 0 || col >= self.w {
                continue;
            }
            let at = (row * self.w + col) as usize;
            let z = f.height(px, py);
            if self.own.get(at) != Some(&f.own) || z <= f.low || z > f.high {
                continue;
            }
            let built = match *bit {
                Bit::None => continue,
                Bit::Line => {
                    let Some((ramp, step)) = cast.line else {
                        continue;
                    };
                    Built {
                        ramp,
                        step,
                        glow: 0,
                        out: self.plain_out(f.side),
                        material: cast.material,
                        bare: false,
                    }
                }
                Bit::Full { role, step, normal } => {
                    let step = (step + cast.own).clamp(0, 6);
                    let out = lit(normal);
                    let (ramp, step, glow) = match cast.lamp {
                        Some((ramp, wakes, bright)) if role == role::GLASS => {
                            // Brighter toward the lamp in the room, and less so under the lintel.
                            let lit =
                                MIDDLE as i8 - 1 + i8::from(z <= bright) - i8::from(step == 0);
                            let dark = step as u8;
                            (ramp, lit, Pane { wakes, dark }.code())
                        }
                        _ => (cast.ramps[usize::from(role)], step, 0),
                    };
                    Built {
                        ramp,
                        step,
                        glow,
                        out,
                        material: cast.material,
                        bare: cast.bare,
                    }
                }
            };
            self.built[at] = Some(built);
        }
    }

    /// The light on a bare wall of this side.
    fn plain_out(&self, side: usize) -> [i8; 3] {
        let (dx, dy) = SIDES[side];
        lit([dx, dy, 0.0])
    }

    /// Lays a wall of a material over a face.
    fn lay(&mut self, f: &Face, material: u16, seed: u32) {
        let Some(bounds) = self.bounds(f) else {
            return;
        };
        let stock = self.stock;
        let look = stock.wall_look(material);
        let main = stock.wall_ramp(material);
        let p = self.px();
        let laid = look.layers.iter().find_map(|l| {
            let whole = l.cover >= 1.0;
            let c =
                Courses::of(l.pattern, l.relief, p, f.side, self.stone_size).filter(|_| whole)?;
            Some((c, l.ramp.map_or(main, |r| r.index), l.shade))
        });
        let ground = Built {
            ramp: main,
            step: match laid {
                // The joints.
                Some(_) => MIDDLE as i8 - 2,
                None => {
                    let shade = look.layers.first().map_or(0.0, |l| l.shade);
                    (MIDDLE + shade) as i8
                }
            },
            glow: 0,
            out: self.plain_out(f.side),
            material,
            bare: true,
        };
        for i in 0..self.own.len() {
            let (x, y) = (i as i32 % self.w + self.x0, i as i32 / self.w + self.y0);
            let z = f.height(x, y);
            if self.own[i] == f.own && z > f.low && z <= f.high {
                self.built[i] = Some(ground);
            }
        }
        let cast = Cast {
            ramps: [main; role::ALL],
            own: 0,
            line: None,
            lamp: None,
            material,
            bare: true,
        };
        if let Some((c, ramp, shade)) = laid {
            let cast = Cast {
                ramps: [ramp; role::ALL],
                own: shade.round() as i8,
                ..cast
            };
            self.courses(f, &c, bounds, &cast, seed);
        }
        for (n, l) in look.layers.iter().enumerate() {
            let cast = Cast {
                ramps: [l.ramp.map_or(main, |r| r.index); role::ALL],
                own: l.shade.round() as i8,
                ..cast
            };
            let seed = seed ^ (0x5b1 * (n as u32 + 1));
            match l.pattern {
                // On a smooth wall that is a stain. What is found on stones or boards grows there.
                Pattern::Mottle { size } if l.cover < 1.0 => match laid {
                    None => self.patches(f, size, l.cover, bounds, &cast, seed),
                    Some((c, ..)) => self.tufts(f, size, l.cover, c.high, bounds, &cast, seed),
                },
                Pattern::Cracks { size } => {
                    let own = ground.step - MIDDLE as i8 - 1;
                    // Between stones there are cracks enough.
                    if laid.is_none() {
                        self.cracks(f, size, l.cover, bounds, &Cast { own, ..cast }, seed);
                    }
                }
                _ => {}
            }
        }
    }

    fn courses(
        &mut self,
        f: &Face,
        c: &Courses,
        [west, east, low, top]: [i32; 4],
        cast: &Cast,
        seed: u32,
    ) {
        // Above a plinth or the floor below a new course begins.
        let base = f.low.max(0) - f.sunk;
        for n in (low - base).div_euclid(c.high)..=(top - base).div_euclid(c.high) {
            let dice = hash(n, 0, seed);
            let shift = match c.sort {
                Sort::Cut => n.rem_euclid(2) * (c.wide / 2),
                _ => (unit(dice, 0) * c.wide as f32) as i32,
            } - self.west;
            // Stones come in pairs, of which one may be the longer.
            let pair = 2 * c.wide;
            for k in (west - shift).div_euclid(pair)..=(east - shift).div_euclid(pair) {
                let most = if c.sort == Sort::Rough { c.wide / 5 } else { 0 };
                let off = (unit(hash(k, n, seed), 1) * (2 * most + 1) as f32) as i32 - most;
                let first = c.wide + off;
                let from = k * pair + shift;
                for (i, x, wide) in [(0, from, first), (1, from + first, pair - first)] {
                    if x > east || x + wide <= west {
                        continue;
                    }
                    let id = hash(2 * k + i, n, seed ^ 0x3d);
                    let sort = |n: f32| (unit(id, 2) * n) as u8;
                    let (wide, high) = (wide as u8, c.high as u8);
                    let what = match c.sort {
                        Sort::Cut => What::Stone {
                            wide,
                            high,
                            rough: false,
                            // One in ten is worn.
                            kind: match sort(20.0) {
                                0 => 2,
                                1 => 3,
                                _ => 0,
                            },
                        },
                        Sort::Rough => What::Stone {
                            wide,
                            high,
                            rough: true,
                            kind: sort(4.0),
                        },
                        Sort::Board | Sort::Log => What::Board {
                            wide,
                            high,
                            log: c.sort == Sort::Log,
                            kind: sort(4.0),
                        },
                    };
                    let own = match (unit(id, 3) * 100.0) as u32 {
                        0..12 => -1,
                        12..20 => 1,
                        _ => 0,
                    };
                    let own = cast.own + own;
                    self.put(f, what, (x, base + n * c.high), &Cast { own, ..*cast });
                }
            }
        }
    }

    /// Cells of a wall about so large that hold something, with a number for each.
    fn cells(
        &self,
        f: &Face,
        [w, h]: [i32; 2],
        share: f32,
        [west, east, low, top]: [i32; 4],
        seed: u32,
    ) -> Vec<(i32, i32, u32)> {
        let seed = seed ^ f.side as u32;
        let rows = low.div_euclid(h) - 1..=top.div_euclid(h);
        rows.flat_map(|n| {
            (west.div_euclid(w) - 1..=east.div_euclid(w)).filter_map(move |k| {
                let id = hash(k, n, seed);
                let aside = (unit(id, 0) * w as f32) as i32;
                let up = (unit(id, 1) * h as f32) as i32;
                (unit(id, 2) < share).then_some((k * w + aside, n * h + up, id))
            })
        })
        .collect()
    }

    fn patches(&mut self, f: &Face, size: f32, share: f32, b: [i32; 4], cast: &Cast, seed: u32) {
        let p = self.px();
        let cell = [size * p / slant(f.side), 0.7 * size * p].map(|v| v.round().max(4.0));
        let (wide, high) = (cell[0] as u8, cell[1] as u8);
        // A patch fills about half of its cell.
        for (x, z, id) in self.cells(f, cell.map(|v| v as i32), 1.6 * share, b, seed) {
            let kind = (unit(id, 3) * 4.0) as u8;
            self.put(f, What::Patch { wide, high, kind }, (x, z), cast);
        }
    }

    /// Lays tufts where something grows on courses so many pixels high: most gladly along the joints between them, and
    /// larger the farther within its patch.
    fn tufts(
        &mut self,
        f: &Face,
        size: f32,
        share: f32,
        high: i32,
        [west, east, low, top]: [i32; 4],
        cast: &Cast,
        seed: u32,
    ) {
        let p = self.px();
        let seed = seed ^ f.side as u32;
        let each = if p < 24.0 { 2 } else { 3 };
        for n in low.div_euclid(each)..=top.div_euclid(each) {
            for k in west.div_euclid(each)..=east.div_euclid(each) {
                let id = hash(k, n, seed);
                let [aside, up] = [0, 1].map(|i| (unit(id, i) * each as f32) as i32);
                let (x, z) = (k * each + aside, n * each + up);
                let (u, v) = (x as f32 * slant(f.side) / p, z as f32 / p);
                let at = |size, dice| noise(u, v, size, [64.0; 2], dice);
                let joint = (z - f.low.max(0) + f.sunk).rem_euclid(high) >= high - 2;
                let more = if joint { 0.06 } else { -0.04 };
                let within =
                    at(size, seed) + 0.2 * at(0.12, seed ^ 0x55) + more - (0.95 - 0.9 * share);
                if within <= 0.0 {
                    continue;
                }
                let what = What::Tuft {
                    size: (within / 0.06).min(TUFTS.len() as f32 - 1.0) as u8,
                    kind: (unit(id, 2) * 4.0) as u8,
                };
                let own = cast.own - i8::from(unit(id, 3) < 0.3);
                self.put(f, what, (x, z), &Cast { own, ..*cast });
            }
        }
    }

    fn cracks(&mut self, f: &Face, size: f32, share: f32, b: [i32; 4], cast: &Cast, seed: u32) {
        let p = self.px();
        let cell = [size * p / slant(f.side), size * p].map(|v| v.round().max(4.0) as i32);
        for (x, z, id) in self.cells(f, cell, 2.0 * share, b, seed) {
            let kind = (unit(id, 3) * 6.0) as u8;
            self.put(f, What::Crack { kind }, (x, z), cast);
        }
    }

    /// A beam along the wall whose lower edge is so high.
    fn level(&mut self, f: &Face, z: i32, high: i32, cast: &Cast) {
        let Some([west, east, ..]) = self.bounds(&f.between(z, z + high)) else {
            return;
        };
        let what = What::Beam {
            wide: LENGTH as u8,
            high: high as u8,
        };
        for k in west.div_euclid(LENGTH)..=east.div_euclid(LENGTH) {
            self.put(f, what, (k * LENGTH, z), cast);
        }
    }

    /// A post whose west side is in this column.
    fn post(&mut self, f: &Face, x: i32, wide: i32, cast: &Cast) {
        let Some([_, _, low, top]) = self.bounds(f) else {
            return;
        };
        let what = What::Post {
            wide: wide as u8,
            high: LENGTH as u8,
        };
        for k in low.div_euclid(LENGTH)..=top.div_euclid(LENGTH) {
            self.put(f, what, (x, k * LENGTH), cast);
        }
    }
}

/// The side of a block that looks toward the viewer at a point.
pub fn front(k: &Block, x: f32, y: f32) -> usize {
    [S, SE, SW]
        .into_iter()
        .filter(|s| k.real[*s])
        .min_by(|a, b| k.depth(*a, x, y).total_cmp(&k.depth(*b, x, y)))
        .unwrap_or(S)
}

/// The same for the inner sides of its walls: those at the back look toward the viewer.
fn inner(k: &Block, x: f32, y: f32) -> usize {
    let back = [N, 1, 7]
        .into_iter()
        .filter(|s| k.real[*s])
        .min_by(|a, b| k.depth(*a, x, y).total_cmp(&k.depth(*b, x, y)))
        .unwrap_or(N);
    (back + 4) % 8
}

/// Whether a wall is seen from within at a point, over what stands before it.
pub fn is_inner(k: &Block, x: f32, y: f32) -> bool {
    k.depth(front(k, x, y), x, y) > 2.0
}

impl House<'_> {
    /// The number of the face a pixel is on.
    fn face_at(&self, h: &Hit) -> u16 {
        let h = At::from(h);
        let (x, y) = (h.x as f32 + 0.5, h.y as f32 + 0.5);
        let of = |first: u16, side: usize| first + u16::from(h.block) * 8 + side as u16;
        match h.kind {
            Kind::Wall => {
                let k = &self.blocks[usize::from(h.block)];
                if self.broken_top(&h) {
                    0
                } else if is_inner(k, x, y) {
                    of(INNER, inner(k, x, y))
                } else {
                    of(WALL, front(k, x, y))
                }
            }
            Kind::Foot if h.under > 0 => of(FOOT, front(&self.blocks[usize::from(h.block)], x, y)),
            Kind::Parapet if h.under > 0 && h.edge => {
                let k = &self.blocks[usize::from(h.block)];
                if is_inner(k, x, y) {
                    of(FAR, inner(k, x, y))
                } else {
                    of(LOW, front(k, x, y))
                }
            }
            Kind::Dormer => DORMER + u16::from(h.block),
            Kind::Thing if h.under > 0 && h.edge => match self.items[usize::from(h.block)].what {
                Fixture::StairHead => HEAD + u16::from(h.block),
                _ => 0,
            },
            Kind::Chimney if h.under > 0 && self.chimney.is_some_and(|c| h.y + 1 >= c[3]) => STACK,
            _ => 0,
        }
    }

    /// Where the plane of a block's side meets the ground, see [`Face::lead`]. `out` is how far before the side it is, and
    /// for the inner side of a wall at the back that is less than 0.
    fn lead(k: &Block, side: usize, out: f32) -> i32 {
        let (dx, dy) = SIDES[side];
        // On either side of a wall one of the two is known.
        let far = if out < 0.0 {
            -k.sides[(side + 4) % 8] - out
        } else {
            k.sides[side] + out
        };
        // All that is nearer to the house is of the same matter, and the last row of that is what is seen.
        let x = 0.5 * (k.sides[E] - k.sides[W]);
        let x = x.floor();
        let within = |y: i32| {
            let d = (x + 0.5) * dx + (y as f32 + 0.5) * dy;
            // As the matter itself is reckoned: a wall ends where nothing of it is left, a ledge a pixel later.
            if out > 0.0 {
                d <= far + 1e-3
            } else {
                d < far - 1e-3
            }
        };
        let near = ((far - (x + 0.5) * dx) / dy).round() as i32;
        let y = (near - 3..=near + 3).rev().find(|y| within(*y));
        y.unwrap_or(near) - falls(side) * x as i32
    }

    /// Builds all walls that are seen in a strip.
    pub fn build(&self, stock: &Stock, hits: &[Option<Hit>], room: &Room) -> Vec<Option<Built>> {
        let own: Vec<u16> = hits
            .iter()
            .map(|h| h.as_ref().map_or(0, |h| self.face_at(h)))
            .collect();
        let mut faces: BTreeMap<u16, Hit> = BTreeMap::new();
        for (o, h) in own.iter().zip(hits) {
            if let (1.., Some(h)) = (*o, h) {
                // Of what looks south the foremost row is its front.
                let first = faces.entry(*o).or_insert(*h);
                if h.y > first.y {
                    *first = *h;
                }
            }
        }
        // Quantised sizes let the baker reuse the same cut stones elsewhere.
        let stone_size = if self.b.stands.is_empty() {
            [1.0; 2]
        } else {
            let dice = super::run::style(self.b);
            [5, 6].map(|n| 0.8 + (unit(dice, n) * 3.0).floor() * 0.2)
        };
        let mut site = Site {
            raster: self.raster,
            stock,
            stone_size,
            west: self.b.at.x * stock.px,
            x0: room.x0 - 1,
            y0: room.y0,
            w: room.w + 2,
            built: vec![None; own.len()],
            own,
        };
        let seed = self.b.seed;
        for (own, h) in faces {
            // Those that look south are where they are met.
            let mut f = Face {
                own,
                side: S,
                lead: i32::from(h.y),
                low: i32::MIN / 2,
                high: i32::MAX / 2,
                sunk: 0,
                under: room.under,
            };
            let walls = self.choice.walls;
            if own >= DORMER {
                let material = if own == STACK {
                    index(self.shell.chimney.map(|c| c.0))
                } else {
                    walls
                };
                site.lay(&f, material, seed);
                if own < HEAD {
                    self.dormer_window(&mut site, &f, usize::from(h.block));
                }
                continue;
            }
            let k = &self.blocks[usize::from(h.block)];
            f.side = usize::from((own - 1) % 8);
            let ring = 0.2 * self.px;
            f.sunk = self.courses_below(&h);
            f.lead = match own {
                ..FOOT => Self::lead(k, f.side, 0.0),
                FOOT..LOW => Self::lead(k, f.side, (0.05 * self.px).round()),
                LOW..INNER => Self::lead(k, f.side, 0.0),
                INNER..FAR => Self::lead(k, f.side, -ring),
                _ => Self::lead(k, f.side, -ring.round()),
            };
            match own {
                ..FOOT => self.dress(&mut site, &f, usize::from(h.block)),
                FOOT..LOW => site.lay(&Face { sunk: 0, ..f }, self.rubble(), seed),
                _ => site.lay(&f, walls, seed),
            }
        }
        site.built
    }

    /// A cast of one ramp for all.
    fn cast(&self, ramp: u16) -> Cast {
        Cast {
            ramps: [ramp; role::ALL],
            own: 0,
            line: None,
            lamp: None,
            material: self.choice.walls,
            bare: false,
        }
    }

    /// Everything about one outer wall, from what lies deepest to what hangs before it.
    fn dress(&self, site: &mut Site, f: &Face, block: usize) {
        let Some([_, _, _, top]) = site.bounds(f) else {
            return;
        };
        let (stock, p, k) = (site.stock, self.px, &self.blocks[block]);
        let seed = self.b.seed;
        // What a wall that goes on stands on follows the land, and is a course of its own before it.
        let plinth = self
            .shell
            .plinth
            .filter(|_| self.b.stands.is_empty())
            .map(|(m, high)| (m, (high * p).round() as i32));
        let foot = plinth.map_or(0, |p| p.1);
        let floors = i32::from(if k.tower { 1 } else { self.b.floors.max(1) });
        let floor_at = |n: i32| (n as f32 * self.storey).round() as i32;
        for n in 0..floors {
            let low = if n > 0 {
                floor_at(n)
            } else if foot > 0 {
                foot
            } else {
                f.low
            };
            let high = if n + 1 == floors {
                f.high
            } else {
                floor_at(n + 1)
            };
            let material = if n == 0 {
                self.choice.walls
            } else {
                self.choice.upper()
            };
            site.lay(&f.between(low, high), material, seed ^ n as u32);
        }
        if let Some((m, high)) = plinth {
            let f = &Face { sunk: 0, ..*f };
            site.lay(&f.between(f.low, high), m.index, seed ^ 0x71);
            let edge = Cast {
                own: 2,
                material: m.index,
                ..self.cast(stock.wall_ramp(m.index))
            };
            site.level(f, high - 1, 1, &edge);
        }
        let run = k.run(f.side);
        if !k.tower {
            self.beams(site, f, run, foot, floors);
        }
        self.climb(site, f);
        self.openings(site, f, block, run, top);
    }

    /// The beams between the panels of a wall, or a board where a floor begins.
    fn beams(&self, site: &mut Site, f: &Face, run: (f32, f32), foot: i32, floors: i32) {
        let p = self.px;
        let floor_at = |n: i32| (n as f32 * self.storey).round() as i32;
        let Some(frame) = self.shell.frame else {
            let high = (0.09 * p).round().max(1.0) as i32;
            for n in 1..floors {
                site.level(f, floor_at(n), high, &self.cast(self.choice.trim));
            }
            return;
        };
        let first = i32::from(!frame.ground_too);
        if first >= floors {
            return;
        }
        let cast = self.cast(self.beams);
        let wide = (p * 0.1).round().max(2.0) as i32;
        let low = if first == 0 { foot } else { floor_at(first) };
        let f = &f.between(low, f.high);
        let bays = (run.0 / p).ceil() as i32..(run.1 / p).floor() as i32;
        if f.side == S {
            for (n, bay) in (first..floors).flat_map(|n| bays.clone().map(move |b| (n, b))) {
                let floor = n as u8;
                if self.has_window(bay, floor, run) || self.door_at(f.lead, bay, floor) {
                    continue;
                }
                let id = hash(self.mirrored(bay, run), n, self.b.seed ^ 0xb7);
                if unit(id, 1) >= frame.braces {
                    continue;
                }
                let from = floor_at(n) + wide;
                let brace = What::Brace {
                    wide: p as u8,
                    high: (floor_at(n + 1) - from) as u8,
                    thick: wide as u8,
                    rises: (bay as f32 + 0.5) * p < (run.0 + run.1) / 2.0,
                };
                site.put(f, brace, (bay * p as i32, from), &cast);
            }
        }
        // As thick on all sides, and so narrower where it is seen aslant.
        let thick = (wide as f32 / slant(f.side)).round().max(2.0) as i32;
        let (west, east) = (run.0.round() as i32, run.1.round() as i32);
        for bay in bays.start..=bays.end {
            let x = bay * p as i32 - thick / 2;
            if x >= west + thick && x + thick <= east - thick {
                site.post(f, x, thick, &cast);
            }
        }
        site.post(f, west, thick, &cast);
        site.post(f, east - thick, thick, &cast);
        for n in first.max(1)..floors {
            site.level(f, floor_at(n), wide, &cast);
        }
        // What the eaves lie on. A gable goes on above it.
        site.level(f, floor_at(floors) - wide, wide, &cast);
    }

    /// Leaves on a wall: thick at the ground, thinner the higher they got.
    fn climb(&self, site: &mut Site, f: &Face) {
        let (Some(green), Some([west, east, low, top])) = (self.choice.climber(), site.bounds(f))
        else {
            return;
        };
        let (p, seed) = (self.px, self.b.seed);
        let each = if p < 24.0 { 2 } else { 3 };
        for n in low.div_euclid(each)..=top.div_euclid(each) {
            for k in west.div_euclid(each) - 1..=east.div_euclid(each) + 1 {
                let id = hash(k, n, seed);
                let up = (unit(hash(k, 5, seed), 1) * each as f32) as i32;
                let (x, z) = (k * each, n * each + up);
                let (u, v) = (x as f32 * slant(f.side) / p, z as f32 / (2.0 * p));
                let dense = noise(u, v, 0.9, [64.0; 2], seed ^ 0x1f7 ^ f.side as u32);
                if dense + 0.18 * unit(id, 2) <= 0.5 + 0.32 * v {
                    continue;
                }
                let cast = Cast {
                    own: (unit(id, 3) * 3.0) as i8 - 1,
                    line: Some((green, MIDDLE as i8 - 2)),
                    ..self.cast(green)
                };
                let kind = (unit(id, 4) * 4.0) as u8;
                site.put(f, What::Leaf { kind }, (x, z), &cast);
            }
        }
    }

    /// Doors and windows, with all that hangs about them.
    fn openings(&self, site: &mut Site, f: &Face, block: usize, run: (f32, f32), top: i32) {
        let p = self.px;
        let floor_at = |n: i32| (n as f32 * self.storey).round() as i32;
        if self.blocks[block].tower {
            // One above the other, high up. One window is one, though it lies between two bays.
            let x = ((run.0 + run.1) / 2.0).round() as i32;
            for n in 1.. {
                if floor_at(n) >= top {
                    break;
                }
                let pane = self.pane(-1 - block as i32, n as u8);
                self.window(site, f, (x, floor_at(n) + self.sill(1)), pane, false);
            }
            return;
        }
        let bays = (run.0 / p).floor() as i32..(run.1 / p).ceil() as i32;
        let middle = |bay: i32| ((bay as f32 + 0.5) * p).round() as i32;
        for bay in bays.clone() {
            for floor in 0..self.b.floors.max(1) {
                let door = f.side == S && self.door_at(f.lead, bay, floor);
                if self.has_window(bay, floor, run) && !door {
                    let at = (middle(bay), floor_at(i32::from(floor)) + self.sill(floor));
                    self.window(site, f, at, self.pane(bay, floor), true);
                }
            }
        }
        if f.side != S {
            return;
        }
        for bay in bays.filter(|b| self.door_at(f.lead, *b, 0)) {
            self.door(site, f, (middle(bay), 0));
        }
        for bay in 0..i32::from(self.b.w) {
            if let Some(z) = self.gangway(bay) {
                self.door(site, f, (middle(bay), z));
            }
        }
        self.sign(site, f, run);
    }

    /// Pixels from a floor to the lower edge of its windows.
    fn sill(&self, floor: u8) -> i32 {
        let tall = self.shell.windows.as_ref().map_or(0.0, |w| w.size.1);
        let left = self.storey - (tall * self.px).round();
        (left * if floor == 0 { 0.52 } else { 0.55 }).round() as i32
    }

    /// A window with its lower edge there. `hangs` is whether shutters and flowers may hang about it.
    fn window(&self, site: &mut Site, f: &Face, at: (i32, i32), pane: u32, hangs: bool) {
        let Some(w) = &self.shell.windows else {
            return;
        };
        let (p, k) = (self.px, slant(f.side));
        let (x, mut z) = at;
        // Whole pixels, and even across so it has a middle.
        let mut half = (w.size.0 * p / 2.0).round();
        let mut tall = (w.size.1 * p).round();
        let mut head = w.head;
        if head == Head::Round {
            half = (tall / 2.0).round();
            tall = 2.0 * half;
        }
        if f.side != S && head != Head::Square {
            // As much light through a square as through a circle.
            if head == Head::Round {
                let less = (0.88 * tall).round();
                z += ((tall - less) / 2.0) as i32;
                (half, tall) = (0.88 * half, less);
            }
            head = Head::Square;
        }
        // As many columns on every side, or little would be left of the panes where one looks along the wall.
        let half = half.round().max(2.0);
        let trim = self.choice.trim;
        let broken = self.b.ruin > 0;
        let mut ramps = [trim; role::ALL];
        ramps[usize::from(role::GLASS)] = w.glass.index;
        ramps[usize::from(role::WOOD)] = self.beam();
        let lamp = w.lit.zip(self.wakes(pane)).filter(|_| !broken);
        let cast = Cast {
            ramps,
            line: Some((trim, 0)),
            lamp: lamp.map(|(l, wakes)| (l.ramp.index, wakes, z + (0.6 * tall) as i32)),
            ..self.cast(trim)
        };
        let what = What::Window {
            half: half as u8,
            tall: tall as u8,
            head,
            bars: w.bars,
            gleam: (unit(pane, 2) * 4.0) as u8,
            broken,
        };
        site.put(f, what, (x, z), &cast);
        if broken || !hangs {
            return;
        }
        let (frame, beside) = (frame_wide(p), frame_beside(p, f.side));
        if let Some(green) = self.choice.boxes() {
            let mut ramps = [green; role::ALL];
            ramps[usize::from(role::WOOD)] = self.beam();
            ramps[usize::from(role::LEAF)] = index(w.leaf);
            let planter = What::Planter {
                half: (half + beside) as u8,
                high: (0.16 * p).round().max(4.0) as u8,
                kind: (unit(pane, 4) * 3.0) as u8,
            };
            let cast = Cast {
                ramps,
                line: Some((self.beam(), 0)),
                ..self.cast(green)
            };
            site.put(f, planter, (x, z - frame as i32 - 1), &cast);
        }
        if let Some(ramp) = self.choice.shutters() {
            let wide = (0.14 * p / k).round().max(2.0);
            let shutter = What::Shutter {
                wide: wide as u8,
                high: tall as u8,
            };
            let off = (half + beside) as i32;
            for x in [x - off - wide as i32, x + off] {
                site.put(f, shutter, (x, z), &self.cast(ramp));
            }
        }
    }

    fn dormer_window(&self, site: &mut Site, f: &Face, n: usize) {
        let d = &self.dormers[n];
        let at = (d.x.round() as i32, (d.base + 0.12 * self.px).round() as i32);
        self.window(site, f, at, self.pane(d.id, 1), false);
    }

    fn door(&self, site: &mut Site, f: &Face, at: (i32, i32)) {
        let d = &self.shell.door;
        let p = self.px;
        let mut half = (d.size.0 * p / 2.0).round();
        let mut tall = (d.size.1 * p).round();
        if d.head == Head::Round {
            // A little above the ground, which cuts it off, it is as wide as it gets.
            half = (0.56 * tall).min(1.1 * half).round();
            tall = (half / 0.56).round();
        }
        let trim = self.choice.trim;
        let mut ramps = [trim; role::ALL];
        ramps[usize::from(role::DOOR)] = d.ramp.index;
        ramps[usize::from(role::KNOB)] = d.knob.index;
        ramps[usize::from(role::WOOD)] = self.beam();
        let what = What::Door {
            half: half as u8,
            tall: tall as u8,
            head: d.head,
            broken: self.b.ruin > 0,
        };
        let cast = Cast {
            ramps,
            line: Some((trim, 0)),
            ..self.cast(trim)
        };
        site.put(f, what, at, &cast);
    }

    /// A board that hangs beside the first door.
    fn sign(&self, site: &mut Site, f: &Face, (from, to): (f32, f32)) {
        let p = self.px;
        let Some((bay, _)) = self.b.doors.first().filter(|_| self.choice.sign()) else {
            return;
        };
        let bay = i32::from(*bay);
        let middle = (bay as f32 + 0.5) * p;
        if !self.door_at(f.lead, bay, 0) || middle < from || middle > to {
            return;
        }
        let away = (self.shell.door.size.0 / 2.0 + 0.34) * p;
        // On the side with more wall.
        let at = if to - middle > middle - from {
            middle + away
        } else {
            middle - away
        };
        let (half, high) = ((0.2 * p).round(), (0.17 * p).round());
        let mut ramps = [self.beam(); role::ALL];
        ramps[usize::from(role::CLOTH)] = self.choice.cloth();
        let cast = Cast {
            ramps,
            line: Some((self.beam(), 0)),
            ..self.cast(self.beam())
        };
        let what = What::Sign {
            half: half as u8,
            high: high as u8,
        };
        let z = (0.92 * p).round() - high;
        site.put(f, what, (at.round() as i32, z as i32), &cast);
    }
}

#[cfg(test)]
mod tests {
    use super::super::raster;
    use super::*;
    use content::Content;
    use core_::{Building, Point};

    /// A house whose corners are cut, so that it has walls on all sides.
    fn house(shell: u16, seed: u32) -> Building {
        let (w, h) = (6usize, 5usize);
        let mut cells = vec![15; w * h];
        cells[0] = 0b0110;
        cells[w - 1] = 0b1100;
        cells[w * (h - 1)] = 0b0011;
        cells[w * h - 1] = 0b1001;
        Building {
            shell,
            at: Point::default(),
            w: w as u8,
            h: h as u8,
            cells,
            floors: 2,
            doors: vec![(2, h as u8 - 1)],
            level: 0,
            family: seed ^ 3,
            seed,
            ruin: 0,
            stands: Vec::new(),
        }
    }

    /// Every pixel of a wall is built, and each wall stands where its pixels are, or its courses would not begin at the
    /// ground.
    #[test]
    fn walls_are_built_where_they_stand() {
        let c = Content::embedded().unwrap();
        for px in [16u16, 32] {
            let stock = crate::Tileset::new(&c, px).stock;
            let mut slanted = 0;
            for shell in 0..stock.shells.len() as u16 {
                let b = house(shell, 7);
                let house = House::new(&stock, &b, House::masses(&stock, &b));
                for part in 0..super::super::Plan::parts(&b) {
                    let room = Room::of(&house, i32::from(part));
                    let hits = raster(&house, &room);
                    let built = house.build(&stock, &hits, &room);
                    for (h, b) in hits.iter().zip(&built) {
                        let Some(h) = h else {
                            continue;
                        };
                        let own = house.face_at(h);
                        assert_eq!(own != 0, b.is_some(), "shell {shell} at {px}: {own}");
                        if !(WALL..FOOT).contains(&own) {
                            continue;
                        }
                        let side = usize::from((own - 1) % 8);
                        slanted += usize::from(side != S);
                        let lead = House::lead(&house.blocks[usize::from(h.block)], side, 0.0);
                        assert_eq!(
                            lead + falls(side) * i32::from(h.x),
                            i32::from(h.y),
                            "shell {shell} at {px}, side {side}"
                        );
                    }
                }
            }
            assert!(slanted > 1000, "{slanted}");
        }
    }

    /// The same in water: every wall is built there too, as far below its foot as it is high, and nothing under the
    /// ground is seen. And no slanting wall is the upright one with its pixels moved.
    #[test]
    fn water_shows_no_house_sheared() {
        let c = Content::embedded().unwrap();
        for px in [16u16, 32] {
            let stock = crate::Tileset::new(&c, px).stock;
            // Pixels of slanting walls that both show at one place, and those that are alike.
            let (mut both, mut alike) = (0, 0);
            for shell in 0..stock.shells.len() as u16 {
                let b = house(shell, 7);
                let house = House::new(&stock, &b, House::masses(&stock, &b));
                for part in 0..super::super::Plan::parts(&b) {
                    let mut walls = [BTreeMap::new(), BTreeMap::new()];
                    for (under, seen) in walls.iter_mut().enumerate() {
                        let room = if under == 1 {
                            Room::below(&house, i32::from(part))
                        } else {
                            Room::of(&house, i32::from(part))
                        };
                        let hits = raster(&house, &room);
                        let built = house.build(&stock, &hits, &room);
                        for (i, (h, b)) in hits.iter().zip(&built).enumerate() {
                            let Some(h) = h else {
                                continue;
                            };
                            let own = house.face_at(h);
                            assert_eq!(own != 0, b.is_some(), "shell {shell} at {px}: {own}");
                            let (x, y, z) = (i32::from(h.x), i32::from(h.y), i32::from(h.z));
                            if under == 1 {
                                let row = i as i32 / (room.w + 2) + room.y0;
                                assert_eq!(row, y + z, "shell {shell} at {px}");
                                assert!(z > 0, "shell {shell} at {px}: {z} is under the ground");
                            }
                            let side = usize::from(own.saturating_sub(1) % 8);
                            let Some(b) = b.filter(|_| (WALL..FOOT).contains(&own)) else {
                                continue;
                            };
                            let lead = House::lead(&house.blocks[usize::from(h.block)], side, 0.0);
                            assert_eq!(lead + falls(side) * x, y, "shell {shell} at {px}");
                            if side != S {
                                seen.insert((own, x, z), (b.ramp, b.step));
                            }
                        }
                    }
                    let [above, below] = walls;
                    for (at, b) in &below {
                        if let Some(a) = above.get(at) {
                            both += 1;
                            alike += usize::from(a == b);
                        }
                    }
                }
            }
            assert!(both > 1000, "{both} at {px}");
            assert!(alike * 100 < both * 99, "{alike} of {both} at {px}");
        }
    }

    /// A house is built of pieces that are used again and again.
    #[test]
    fn walls_need_few_pieces() {
        let c = Content::embedded().unwrap();
        for shell in 0..c.shells.iter().count() as u16 {
            let stock = crate::Tileset::new(&c, 32).stock;
            let b = house(shell, 5);
            let house = House::new(&stock, &b, House::masses(&stock, &b));
            for part in 0..super::super::Plan::parts(&b) {
                let room = Room::of(&house, i32::from(part));
                house.build(&stock, &raster(&house, &room), &room);
            }
            let n = stock.pieces.walls.count();
            assert!(n < 400, "shell {shell}: {n}");
        }
    }
}
