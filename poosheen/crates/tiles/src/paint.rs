//! Looks to ink: what a surface has at one point. Every pattern is a function of the place in the world
//! that wraps after a few tiles, so two pieces that show neighbouring places agree at their edge. On grounds the map
//! throws [`Dice`] besides, so that nothing ever comes back.

use crate::afloat;
use crate::key::GROUND_PERIOD;
use crate::lines;
use crate::noise::{between, cells, hash, noise, unit, wave};
use content::{Inlay, Layer, Look, Material, Pattern};
use core::f32::consts::TAU;
use core_::Dir8;

/// A place on a surface, and how it is seen.
#[derive(Clone, Copy)]
pub struct Spot {
    /// In tiles. `v` grows down the screen or down the wall.
    pub u: f32,
    pub v: f32,
    /// Pixels to a tile along `u` and `v`. A wall seen from above has fewer along `v`; lines keep their width.
    pub px: [f32; 2],
    /// Tiles after which it repeats.
    pub period: [f32; 2],
    /// Time in the loop, 0 to 1.
    pub time: f32,
    /// What chance says about it. Without it all wraps.
    pub dice: Option<Dice>,
}

/// What laying needs to know of a material's ground.
#[derive(Clone, Copy)]
pub struct Trait {
    /// Tiles after which it wraps where no dice are thrown, at the edges of a ground.
    pub period: u8,
    /// Tiles eastward and southward after which the joints of what is fitted together lie alike.
    pub grid: [u8; 2],
    /// The most the dice say at a corner of the map's tiles. 0 for ground that has nothing to choose.
    pub dice: u8,
    /// Size and share of its broad patches, which lie where the dice do.
    pub patch: Option<(f32, f32)>,
}

impl Trait {
    pub fn of(m: &Material) -> Self {
        let wet = m.liquid.is_some();
        // What is strewn about is not part of the surface.
        let own = || m.ground.layers.iter().filter(move |l| !l.loose(wet));
        let patch = own().find_map(|l| match l.pattern {
            Pattern::Mottle { size } => Some((size, l.cover)),
            _ => None,
        });
        let mut grid = [1, 1];
        let (mut fitted, mut thrown) = (false, true);
        for l in own() {
            let lies = match l.pattern {
                Pattern::Flat | Pattern::Mottle { .. } => continue,
                Pattern::Strata { .. } | Pattern::Thatch { .. } => {
                    thrown = false;
                    [1, 1]
                }
                // Rows that are set off need another one beside them.
                Pattern::Slabs { w, h, stagger, .. } | Pattern::Inlay { w, h, stagger, .. }
                    if stagger > 0.0 && cells(1.0, h) == 1 =>
                {
                    [whole(w), 2]
                }
                Pattern::Slabs { w, h, .. }
                | Pattern::Inlay { w, h, .. }
                | Pattern::Scales { w, h } => [whole(w), whole(h)],
                _ => [1, 1],
            };
            fitted = true;
            grid = [grid[0].max(lies[0]), grid[1].max(lies[1])];
        }
        Self {
            period: if fitted { GROUND_PERIOD } else { 1 },
            grid,
            dice: match grid {
                _ if !thrown || !fitted && patch.is_none() => 0,
                [1, 1] => 3,
                // It has more pieces already.
                _ => 2,
            },
            patch,
        }
    }
}

/// Tiles, one or two, in which things of about this size fit without a rest.
fn whole(size: f32) -> u8 {
    if (cells(1.0, size) as f32 * size - 1.0).abs() < 0.16 {
        1
    } else {
        2
    }
}

/// Chance on a ground. The map throws a die for each corner of its tiles, and what lies nearest to a corner is chosen by
/// it, so all four tiles about it show the same and no ground ever comes back. Nothing may reach past two corners.
#[derive(Clone, Copy)]
pub struct Dice {
    tile: [f32; 2],
    grid: [f32; 2],
    /// A number for each corner of the tile, clockwise from north-west.
    own: [u32; 4],
    /// Whether a broad patch lies over it.
    patch: [bool; 4],
}

impl Dice {
    /// `corners` is 0 at the edge of a ground, where it must go on as the bands there do, and where no patch lies.
    pub fn at(tile: [i32; 2], corners: [u8; 4], kind: &Trait) -> Self {
        let period = i32::from(kind.period);
        let own = |i: usize| {
            let (x, y) = [(0, 0), (1, 0), (1, 1), (0, 1)][i];
            match corners[i] {
                0 => hash(
                    (tile[0] + x).rem_euclid(period),
                    (tile[1] + y).rem_euclid(period),
                    0xba5e,
                ),
                die => hash(i32::from(die), 0, 0xd1ce),
            }
        };
        Self {
            tile: tile.map(|v| v as f32),
            grid: kind.grid.map(f32::from),
            own: core::array::from_fn(own),
            patch: corners.map(|c| c > 0),
        }
    }

    /// The number of the corner nearest to a place. A hair more than half, so that all agree on what is halfway.
    fn near(&self, at: [f32; 2]) -> u32 {
        let past = |i: usize| at[i] - self.tile[i] + 0.501 >= 1.0;
        self.own[match (past(0), past(1)) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        }]
    }

    /// A number for a slab that begins at a place, from all the corners that every tile it lies on has. It is no larger
    /// than a tile.
    fn under(&self, from: [f32; 2], size: [f32; 2]) -> u32 {
        const HAIR: f32 = 0.01;
        let lies = |i: usize, far: bool| {
            let start = from[i] - self.tile[i];
            if far {
                start > -HAIR
            } else {
                start + size[i] < 1.0 + HAIR
            }
        };
        [
            (0, false, false),
            (1, true, false),
            (3, false, true),
            (2, true, true),
        ]
        .into_iter()
        .filter(|(_, east, south)| lies(0, *east) && lies(1, *south))
        .fold(0, |all, (i, _, _)| hash(self.own[i] as i32, 0, all))
    }
}

/// What is at a point: the ramp, the step on it, and which way the surface leans there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub ramp: u16,
    pub step: f32,
    /// Lean along `u` and `v`, about -1 to 1.
    pub lean: [f32; 2],
    /// Pixels it stands out.
    pub rise: f32,
    /// How much it shines by itself, if more than its material.
    pub glow: f32,
}

#[derive(Default)]
pub struct Mark {
    pub shade: f32,
    pub lean: [f32; 2],
    pub rise: f32,
    /// Hides what is below instead of shading it.
    pub solid: bool,
    pub foam: bool,
    /// Has the ground's own color rather than the layer's.
    pub stalk: bool,
}

pub const MIDDLE: f32 = 3.0;

pub fn look(look: &Look, material: &Material, spot: &Spot, seed: u32) -> Ink {
    look_with(look, material, spot, seed, |_, _| None)
}

/// The same, where a layer may have a mark from elsewhere instead of its pattern's: from the layer and its seed.
pub fn look_with(
    look: &Look,
    material: &Material,
    spot: &Spot,
    seed: u32,
    own: impl Fn(&Layer, u32) -> Option<Mark>,
) -> Ink {
    let mut ink = Ink {
        ramp: material.ramp.index,
        step: MIDDLE,
        lean: [0.0; 2],
        rise: 0.0,
        glow: 0.0,
    };
    for (i, layer) in look.layers.iter().enumerate() {
        let seed = hash(i as i32, 7, seed);
        let Some(m) = own(layer, seed).or_else(|| mark(layer, spot, seed)) else {
            continue;
        };
        if m.solid || layer.ramp.is_some() || i == 0 {
            ink.ramp = layer.ramp.unwrap_or(material.ramp).index;
            ink.step = MIDDLE + layer.shade + m.shade;
        } else {
            ink.step += layer.shade + m.shade;
        }
        if m.solid {
            ink.lean = [0.0; 2];
        }
        if m.solid || layer.ramp.is_some() {
            ink.glow = layer.glow;
        }
        let relief = (layer.relief * 8.0).min(1.5);
        ink.lean[0] += m.lean[0] * relief;
        ink.lean[1] += m.lean[1] * relief;
        ink.rise = ink.rise.max(m.rise * layer.relief * spot.px[0]);
    }
    ink
}

/// The first ramp of a look, for things that need a plain tone of it.
pub fn main_ramp(look: &Look, material: &Material) -> u16 {
    look.layers
        .first()
        .and_then(|l| l.ramp)
        .unwrap_or(material.ramp)
        .index
}

impl Spot {
    /// How many cells of about this size a grid has, at least so many to a tile where dice are thrown, and how large they
    /// are.
    fn grid(&self, size: [f32; 2], least: i32) -> ([i32; 2], [f32; 2]) {
        let over = self.dice.map_or(self.period, |d| d.grid);
        let n: [i32; 2] = core::array::from_fn(|i| {
            let n = cells(over[i], size[i]);
            if self.dice.is_some() {
                n.max(least * over[i] as i32)
            } else {
                n
            }
        });
        (n, core::array::from_fn(|i| over[i] / n[i] as f32))
    }

    /// Hash of a cell of a grid of `n`, whose middle is `at`.
    fn chance(&self, [i, j]: [i32; 2], n: [i32; 2], at: [f32; 2], seed: u32) -> u32 {
        let own = self.dice.map_or(0, |d| d.near(at));
        hash(i.rem_euclid(n[0]), j.rem_euclid(n[1]), seed ^ own)
    }

    /// Noise that is chosen by the dice as well, at another place than this one.
    fn rough(&self, u: f32, v: f32, size: [f32; 2], seed: u32) -> f32 {
        let (n, c) = self.grid(size, 1);
        between([u / c[0], v / c[1]], |i, j| {
            self.chance([i, j], n, [i as f32 * c[0], j as f32 * c[1]], seed)
        })
    }

    /// Places strewn about this one, `spread` apart, nearer ones to the viewer first. The tile's own hash
    /// decides about each, so no two tiles need look alike.
    fn scatter(&self, spread: f32, seed: u32) -> impl Iterator<Item = (u32, [f32; 2])> + use<> {
        let tile = [self.u.floor(), self.v.floor()];
        let n = cells(1.0, spread);
        let c = 1.0 / n as f32;
        let wrap = |v: f32, period: f32| (v as i32).rem_euclid(period as i32);
        let home = hash(
            wrap(tile[0], self.period[0]) * 64 + wrap(tile[1], self.period[1]),
            0,
            seed,
        );
        // Only cells of this tile: things are kept inside it.
        (0..n * n).rev().map(move |k| {
            let id = hash(k, 0, home);
            let at = [
                tile[0] + ((k % n) as f32 + 0.1 + 0.8 * unit(id, 1)) * c,
                tile[1] + ((k / n) as f32 + 0.1 + 0.8 * unit(id, 2)) * c,
            ];
            (id, at)
        })
    }

    /// Moves a thing so that it lies within the tile, given its reach to the north-west and south-east.
    fn keep(&self, at: [f32; 2], less: [f32; 2], more: [f32; 2]) -> [f32; 2] {
        let tile = [self.u.floor(), self.v.floor()];
        core::array::from_fn(|i| {
            let (lo, hi) = (tile[i] + less[i], tile[i] + 1.0 - more[i]);
            // Drawn together rather than stopped at the sides, where things would gather in rows.
            if lo < hi {
                lo + (at[i] - tile[i]).clamp(0.0, 1.0) * (hi - lo)
            } else {
                tile[i] + 0.5
            }
        })
    }

    fn up(&self, pixels: f32) -> Self {
        Self {
            v: self.v - pixels / self.px[1],
            ..*self
        }
    }
}

struct Stone {
    id: u32,
    /// From its middle, in pixels.
    d: [f32; 2],
    /// Pixels to the nearest neighbour's border, and the way there.
    edge: f32,
    toward: [f32; 2],
    size: [f32; 2],
}

/// The stone of an irregular fitted grid that covers a point.
fn stone(s: &Spot, su: f32, sv: f32, jitter: [f32; 2], seed: u32) -> Stone {
    let (n, c) = s.grid([su, sv], 2);
    // With dice no stone may reach so far that the next tile but one would decide about it.
    let jitter = jitter.map(|j| if s.dice.is_some() { j.min(0.5) } else { j });
    let g = [s.u / c[0], s.v / c[1]];
    let base = [g[0].floor() as i32, g[1].floor() as i32];
    let stagger = if n[1] % 2 == 0 { 0.5 } else { 0.0 };
    let mut sites = [([0.0f32; 2], 0u32); 25];
    let (mut best, mut near) = (0, f32::MAX);
    for k in 0..25 {
        let (i, j) = (base[0] + k as i32 % 5 - 2, base[1] + k as i32 / 5 - 2);
        let shift = if j.rem_euclid(2) == 1 { stagger } else { 0.0 };
        let middle = [(i as f32 + 0.5 + shift) * c[0], (j as f32 + 0.5) * c[1]];
        let id = s.chance([i, j], n, middle, seed);
        let p = [
            i as f32 + 0.5 + shift + (unit(id, 1) - 0.5) * jitter[0],
            j as f32 + 0.5 + (unit(id, 2) - 0.5) * jitter[1],
        ];
        sites[k] = (p, id);
        let d = (p[0] - g[0]).powi(2) + (p[1] - g[1]).powi(2);
        if d < near {
            (best, near) = (k, d);
        }
    }
    let (a, id) = sites[best];
    let scale = [c[0] * s.px[0], c[1] * s.px[1]];
    let (mut edge, mut toward) = (f32::MAX, [0.0, 0.0]);
    for (k, (b, _)) in sites.iter().enumerate() {
        if k == best {
            continue;
        }
        // Distance to the line halfway between the two, measured in pixels rather than cells.
        let w = [b[0] - a[0], b[1] - a[1]];
        let past = (g[0] - (a[0] + b[0]) / 2.0) * w[0] + (g[1] - (a[1] + b[1]) / 2.0) * w[1];
        let slope = [w[0] / scale[0], w[1] / scale[1]];
        let len = (slope[0] * slope[0] + slope[1] * slope[1]).sqrt();
        let d = -past / len;
        if d < edge {
            edge = d;
            toward = [slope[0] / len, slope[1] / len];
        }
    }
    Stone {
        id,
        d: [(g[0] - a[0]) * scale[0], (g[1] - a[1]) * scale[1]],
        edge,
        toward,
        size: scale,
    }
}

fn mark(layer: &Layer, s: &Spot, seed: u32) -> Option<Mark> {
    let plain = |shade: f32| Mark {
        shade,
        ..Mark::default()
    };
    match layer.pattern {
        Pattern::Flat => Some(Mark {
            solid: true,
            ..Mark::default()
        }),
        Pattern::Mottle { size } if s.dice.is_some() => {
            let (tile, patch) = s.dice.map_or(([0.0; 2], [false; 4]), |d| (d.tile, d.patch));
            let on = patch.map(|b| f32::from(u8::from(b)));
            let ease = |x: f32| {
                let t = x.clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            let (x, y) = (ease(s.u - tile[0]), ease(s.v - tile[1]));
            let top = on[0] + (on[1] - on[0]) * x;
            let low = on[3] + (on[2] - on[3]) * x;
            // The wobble alone never reaches the threshold, so a side between two bare corners is bare.
            let fine = (size * 0.2).max(0.14);
            let n = s.rough(s.u, s.v, [0.5; 2], seed) * 0.65
                + s.rough(s.u, s.v, [fine; 2], seed ^ 5) * 0.35;
            let away = ((n - 0.5) * 1.9).clamp(-0.49, 0.49);
            (top + (low - top) * y + away > 0.5).then(|| plain(0.0))
        }
        Pattern::Mottle { size } => {
            let n = noise(s.u, s.v, size, s.period, seed) * 0.66
                + noise(s.u, s.v, size * 0.45, s.period, seed ^ 5) * 0.34;
            (n > 0.5 + (0.5 - layer.cover) * 0.85).then(|| plain(0.0))
        }
        // These are only ever strewn.
        Pattern::Tufts { .. }
        | Pattern::Flowers { .. }
        | Pattern::Leaves { .. }
        | Pattern::Bubbles { .. } => None,
        Pattern::Pebbles { size } => {
            if layer.cover >= 1.0 {
                return Some(fitted(&stone(s, size, size, [0.5; 2], seed), 0.9, 0.35));
            }
            s.scatter(size, seed).find_map(|(id, at)| {
                if unit(id, 5) >= layer.cover {
                    return None;
                }
                let r = size * (0.26 + 0.16 * unit(id, 6));
                let edge = 0.6 / s.px[0];
                let at = s.keep(at, [r + edge; 2], [r + edge, r + 1.5 / s.px[1]]);
                let d = [(s.u - at[0]) * s.px[0], (s.v - at[1]) * s.px[1]];
                round(d, r * s.px[0])
            })
        }
        Pattern::Boulders { size } => s.scatter(size, seed).find_map(|(id, at)| {
            if unit(id, 5) >= layer.cover {
                return None;
            }
            let r = size * (0.24 + 0.12 * unit(id, 6));
            let room = r * 1.1 + 1.2 / s.px[0];
            let at = s.keep(at, [room; 2], [room; 2]);
            let d = [(s.u - at[0]) * s.px[0], (s.v - at[1]) * s.px[1]];
            boulder(d, r * s.px[0], id, s.px[0], s.time, false)
        }),
        Pattern::Slabs { w, h, gap, stagger } => Some(slab(s, w, h, gap, stagger, seed)),
        Pattern::Inlay {
            w,
            h,
            stagger,
            what,
        } => {
            let slab = Slab::at(s, w, h, stagger, seed);
            (unit(slab.id, 5) < layer.cover)
                .then(|| slab.inlay(what, s.px))
                .flatten()
        }
        Pattern::Planks { w, length } => Some(plank(s, w, length, seed)),
        Pattern::Furrows { w } => Some(furrow(s, w, seed)),
        Pattern::Strata { size, wobble } => {
            let v = s.v
                + wave(s.u, 0.55, s.period[0], seed) * wobble * size
                + wave(s.u, 0.17, s.period[0], seed ^ 9) * wobble * size * 0.3;
            let n = cells(s.period[1], size) as f32;
            let g = v * n / s.period[1];
            let id = hash((g.floor() as i32).rem_euclid(n as i32), 0, seed);
            let down = (g - g.floor()) * s.period[1] / n * s.px[1];
            let left = (g.ceil() - g) * s.period[1] / n * s.px[1];
            let shade = [0.0, -1.0, 0.0, 0.0, 1.0][(unit(id, 1) * 5.0) as usize % 5];
            let (shade, lean) = if left < 1.0 {
                (-2.0, 0.6)
            } else if down < 1.5 {
                (shade + 1.0, -0.6)
            } else {
                (shade, 0.0)
            };
            Some(Mark {
                shade,
                lean: [0.0, lean],
                rise: 0.5,
                solid: true,
                ..Mark::default()
            })
        }
        Pattern::Cracks { size } => {
            let there = |s: &Spot| {
                let t = stone(s, size, size, [0.9; 2], seed);
                let broken = noise(s.u, s.v, size * 0.8, s.period, seed ^ 3);
                t.edge < 0.75 && broken < layer.cover
            };
            if there(s) {
                Some(plain(-1.5))
            } else if there(&s.up(1.0)) {
                Some(plain(1.0))
            } else {
                None
            }
        }
        // Strokes that come and go are strewn.
        Pattern::Ripples { .. } if layer.stirs > 0 => None,
        Pattern::Ripples { size } => {
            let n = cells(s.period[1], size) as f32;
            let line = |s: &Spot| {
                let v = s.v + wave(s.u, size * 1.6, s.period[0], seed) * size * 0.45;
                let g = v * n / s.period[1];
                let row = (g.floor() as i32).rem_euclid(n as i32);
                let at = (g - g.floor()) * s.period[1] / n * s.px[1];
                at < 1.0
                    && noise(
                        s.u,
                        row as f32 + 0.5,
                        size * 1.8,
                        [s.period[0], n],
                        seed ^ 2,
                    ) < layer.cover
            };
            if line(s) {
                Some(plain(-1.0))
            } else if line(&s.up(1.0)) {
                Some(plain(1.0))
            } else {
                None
            }
        }
        Pattern::Crystals { size } => {
            let t = stone(s, size, size * 1.3, [0.8; 2], seed);
            let tilt = [unit(t.id, 1) * 2.0 - 1.0, unit(t.id, 2) * 2.0 - 1.0];
            let ridge = t.d[0] * tilt[1] - t.d[1] * tilt[0].abs().max(0.3);
            let lit = t.toward[0] + t.toward[1] < -0.2;
            let shade = if t.edge < 0.8 {
                if lit { 2.0 } else { -2.0 }
            } else if t.edge < 2.0 && lit {
                1.0
            } else if ridge > 0.0 {
                0.0
            } else {
                -1.0
            };
            (unit(t.id, 5) < layer.cover).then(|| Mark {
                shade,
                lean: [tilt[0] * 0.6, tilt[1] * 0.6],
                rise: 1.0,
                solid: true,
                ..Mark::default()
            })
        }
        Pattern::Scales { w, h } => Some(scale(s, w, h, seed)),
        Pattern::Thatch { h } => Some(thatch(s, h, seed)),
        Pattern::Crags { w, h } => {
            let t = stone(s, w, h, [0.6, 0.36], seed);
            Some(crag(&t))
        }
    }
}

/// A stone among stones that touch it.
fn fitted(t: &Stone, gap: f32, varied: f32) -> Mark {
    let lit = -(t.toward[0] * 0.6 + t.toward[1] * 0.8);
    let own = if unit(t.id, 4) < varied { -1.0 } else { 0.0 };
    let shade = if t.edge < gap && lit < 0.2 {
        -2.0
    } else if t.edge < gap + 0.8 && lit > 0.35 {
        1.0
    } else if t.edge < gap || (t.edge < gap + 1.2 && lit < -0.45) {
        -1.0
    } else {
        own
    };
    let k = if t.edge < gap + 1.5 { 1.0 } else { 0.0 };
    Mark {
        shade,
        lean: [t.toward[0] * k, t.toward[1] * k],
        rise: if t.edge < gap { 0.0 } else { 1.0 },
        solid: true,
        ..Mark::default()
    }
}

/// A block of a cliff: a lit top edge, a broad face, a side in shade.
fn crag(t: &Stone) -> Mark {
    let [x, y] = [t.d[0] / t.size[0], t.d[1] / t.size[1]];
    let turn = 0.12 + 0.2 * unit(t.id, 3);
    // Each joint is dark on one of its two sides only, or it would be twice as wide as any other line.
    let below = t.toward[1] > 0.25 || (t.toward[1] > -0.25 && t.toward[0] > 0.0);
    let own = if unit(t.id, 4) < 0.18 { -1.0 } else { 0.0 };
    let shade = if t.edge < 1.0 && below {
        -3.0
    } else if t.edge < 2.0 && t.toward[1] < -0.5 {
        2.0
    } else if t.edge < 3.4 && t.toward[1] < -0.5 {
        1.0
    } else if x + y * 0.35 > turn {
        own - 1.0
    } else if t.edge < 1.4 && !below {
        1.0
    } else {
        own
    };
    Mark {
        shade,
        lean: [0.0; 2],
        rise: if t.edge < 1.0 && below { 0.0 } else { 1.0 },
        solid: true,
        ..Mark::default()
    }
}

/// A single small stone with its own dark underside.
fn round(d: [f32; 2], r: f32) -> Option<Mark> {
    let q = [d[0], d[1] * 1.25];
    let far = (q[0] * q[0] + q[1] * q[1]).sqrt();
    if far > r {
        let below = (q[0] * q[0] + (q[1] - 1.25).powi(2)).sqrt();
        return (below <= r && r > 1.6).then(|| Mark {
            shade: -2.0,
            solid: true,
            ..Mark::default()
        });
    }
    let lit = -(d[0] * 0.6 + d[1] * 0.8) / r.max(1.0);
    Some(Mark {
        shade: if lit > 0.3 {
            1.0
        } else if lit < -0.45 {
            -1.0
        } else {
            0.0
        },
        lean: [d[0] / r.max(1.0) * 0.6, d[1] / r.max(1.0) * 0.6],
        rise: 1.0,
        solid: true,
        ..Mark::default()
    })
}

fn boulder(d: [f32; 2], r: f32, id: u32, px: f32, time: f32, liquid: bool) -> Option<Mark> {
    // An angular outline: the farthest of a few flat sides.
    let far = (0..7)
        .map(|k| {
            let a = TAU * (k as f32 + 0.6 * unit(id, 20 + k)) / 7.0;
            (d[0] * libm::cosf(a) + d[1] * 1.2 * libm::sinf(a)) * (1.0 + 0.25 * unit(id, 30 + k))
        })
        .fold(f32::MIN, f32::max);
    if far > r {
        let swell = libm::sinf(TAU * (time + unit(id, 8))) * 0.9;
        let ring = far - r;
        return if liquid && ring < 1.0 + px / 23.0 + swell {
            Some(Mark {
                shade: if ring < 1.2 { 1.0 } else { 0.0 },
                foam: true,
                ..Mark::default()
            })
        } else if !liquid && ring < 1.2 && d[1] > 0.0 {
            Some(Mark {
                shade: -2.0,
                ..Mark::default()
            })
        } else {
            None
        };
    }
    let (x, y) = (d[0] / r, d[1] / r);
    let top = y < -0.12 + 0.25 * x.abs() - 0.2 * unit(id, 9);
    Some(Mark {
        shade: if far > r - 1.0 {
            if y < 0.0 { 0.0 } else { -3.0 }
        } else if top {
            if x < 0.25 { 2.0 } else { 1.0 }
        } else if x > 0.15 {
            -2.0
        } else {
            -1.0
        },
        lean: if top { [0.0, 0.0] } else { [x * 0.5, 0.7] },
        rise: if top { 1.0 } else { 0.5 },
        solid: true,
        ..Mark::default()
    })
}

/// One slab of a floor or wall, and where on it a point lies.
struct Slab {
    id: u32,
    /// Pixels from its left, right, upper and lower side.
    left: f32,
    right: f32,
    top: f32,
    low: f32,
}

impl Slab {
    fn at(s: &Spot, w: f32, h: f32, stagger: f32, seed: u32) -> Self {
        let (n, c) = s.grid([w, h], 1);
        let y = s.v / c[1];
        let row = y.floor() as i32;
        let set_off = stagger * row.rem_euclid(n[1]) as f32;
        let x = s.u / c[0] - set_off;
        let col = x.floor() as i32;
        let from = [(col as f32 + set_off) * c[0], row as f32 * c[1]];
        let own = s.dice.map_or(0, |d| d.under(from, c));
        let (fx, fy) = (x - x.floor(), y - y.floor());
        Self {
            id: hash(col.rem_euclid(n[0]), row.rem_euclid(n[1]), seed ^ own),
            left: fx * c[0] * s.px[0],
            right: (1.0 - fx) * c[0] * s.px[0],
            top: fy * c[1] * s.px[1],
            low: (1.0 - fy) * c[1] * s.px[1],
        }
    }

    fn inlay(&self, what: Inlay, px: [f32; 2]) -> Option<Mark> {
        // Joints lie right and below, and count as the slab's.
        let (right, low) = (self.right - 1.0, self.low - 1.0);
        let px = px[0].min(px[1]);
        let middle = [(self.left - right) / 2.0, (self.top - low) / 2.0];
        match what {
            Inlay::Studs { size, from } => {
                let away = (from * px).round() + size * px / 2.0;
                let side = |less: f32, more: f32| {
                    if less < more {
                        less - away
                    } else {
                        away - more
                    }
                };
                round(
                    [side(self.left, right), side(self.top, low)],
                    size * px / 2.0,
                )
            }
            Inlay::Rim { wide, from } => {
                let from = (from * px).round().max(1.0);
                let wide = (wide * px).round().max(1.0);
                let near = self.left.min(right).min(self.top.min(low));
                (from..from + wide).contains(&near).then(|| Mark {
                    // Its lower and right side lie in the light from above.
                    shade: f32::from(u8::from(near == right || near == low)),
                    ..Mark::default()
                })
            }
            Inlay::Boss { size } => round(middle, size * px / 2.0),
            Inlay::Rune { size } => {
                rune(middle.map(|d| (d + 0.01).floor()), size * px, self.id).then(Mark::default)
            }
        }
    }
}

/// Whether a whole pixel is on a sign so tall: a stem, with arms to its sides or slanting up and down from it.
fn rune([x, y]: [f32; 2], tall: f32, id: u32) -> bool {
    let step = (tall / 4.0).round().max(1.0);
    let pick = |of: f32, k: u32| (unit(id, k) * of).floor();
    let stem = (pick(3.0, 6) - 1.0) * step;
    if x == stem && y.abs() <= 2.0 * step {
        return true;
    }
    (0..3).any(|k| {
        let side = if stem != 0.0 {
            -stem.signum()
        } else if unit(id, 10 + k) < 0.5 {
            -1.0
        } else {
            1.0
        };
        // Its foot on the stem, and how it goes on from there.
        let foot = (pick(5.0, 20 + k) - 2.0) * step;
        let slant = if foot > 0.0 {
            -pick(2.0, 30 + k)
        } else if foot < 0.0 {
            pick(2.0, 30 + k)
        } else {
            pick(3.0, 30 + k) - 1.0
        };
        let out = (x - stem) * side;
        (0.0..=step).contains(&out) && y == foot + slant * out
    })
}

fn slab(s: &Spot, w: f32, h: f32, gap: f32, stagger: f32, seed: u32) -> Mark {
    let Slab {
        id,
        left: l,
        right: r,
        top: t,
        low: b,
    } = Slab::at(s, w, h, stagger, seed);
    // At least one whole pixel of joint, and joints lie right and below so they are never doubled.
    let joint = (gap * s.px[0].min(s.px[1])).round().max(1.0);
    let (r, b) = (r - joint, b - joint);
    let worn = unit(id, 2) < 0.6;
    let own = match (unit(id, 1) * 100.0) as u32 {
        0..9 => -1.0,
        9..15 => 1.0,
        _ => 0.0,
    };
    let knocked = (l < 1.0 || r < 1.0) && (t < 1.0 || b < 1.0) && worn;
    if r < 0.0 || b < 0.0 || knocked {
        return Mark {
            shade: -2.0,
            solid: true,
            ..Mark::default()
        };
    }
    let (shade, lean) = if t < 1.0 {
        (1.0, [0.0, -0.7])
    } else if b < 1.0 {
        (-1.0, [0.0, 0.7])
    } else if l < 1.0 {
        (1.0f32.min(own + 1.0), [-0.7, 0.0])
    } else if r < 1.0 {
        (-1.0, [0.7, 0.0])
    } else {
        (own, [0.0, 0.0])
    };
    Mark {
        shade,
        lean,
        rise: 1.0,
        solid: true,
        ..Mark::default()
    }
}

/// A tile among rows that hang over the next lower one, half a tile apart.
fn scale(s: &Spot, w: f32, h: f32, seed: u32) -> Mark {
    let (mut n, mut c) = s.grid([w, h], 1);
    // Rows are set off by turns, so there must be an even number of them.
    if n[1] % 2 == 1 {
        c[1] *= n[1] as f32 / (n[1] + 1) as f32;
        n[1] += 1;
    }
    let y = s.v / c[1];
    let row = y.floor();
    let down = (y - row) * c[1] * s.px[1];
    let of = |row: f32| {
        let set_off = 0.5 * row.rem_euclid(2.0);
        let x = s.u / c[0] + set_off;
        let col = x.floor();
        // With what hangs down of it.
        let middle = [(col + 0.5 - set_off) * c[0], (row + 0.67) * c[1]];
        let id = s.chance([col as i32, row as i32], n, middle, seed);
        // Pixels from its left side, and how far its round edge hangs below its row there.
        let t = x - col;
        (
            id,
            t * c[0] * s.px[0],
            c[1] * s.px[1] * 0.34 * (1.0 - (2.0 * t - 1.0).powi(2)),
        )
    };
    let (above, left, hang) = of(row - 1.0);
    let hanging = down < hang;
    let (id, left, to_edge) = if hanging {
        (above, left, hang - down)
    } else {
        let (id, left, own) = of(row);
        (id, left, c[1] * s.px[1] - down + own)
    };
    let own = match (unit(id, 1) * 100.0) as u32 {
        0..12 => -1.0,
        12..20 => 1.0,
        _ => 0.0,
    };
    let shade = if to_edge <= 1.0 {
        -2.0
    } else if !hanging && (down - hang < 1.0 || left < 1.0) {
        -1.0
    } else if to_edge <= 2.2 {
        own + 1.0
    } else {
        own
    };
    Mark {
        shade,
        lean: [0.0, if to_edge <= 2.2 { -0.4 } else { 0.0 }],
        rise: 1.0,
        solid: true,
        ..Mark::default()
    }
}

/// Straw in courses with ragged edges, combed down the slope.
fn thatch(s: &Spot, h: f32, seed: u32) -> Mark {
    let rows = cells(s.period[1], h) as f32;
    let every = s.period[1] / rows;
    let ragged = noise(s.u, 0.5, 0.07, [s.period[0], 1.0], seed) * 0.16
        + noise(s.u, 0.5, 0.6, [s.period[0], 1.0], seed ^ 1) * 0.12;
    let y = s.v / every - ragged;
    let row = (y.floor() as i32).rem_euclid(rows as i32);
    let left = (y.ceil() - y) * every * s.px[1];
    let straw = noise(
        s.u,
        s.v,
        0.05,
        [s.period[0], s.period[1] / 6.0],
        hash(row, 2, seed),
    );
    let tuft = noise(s.u, s.v, 0.4, s.period, seed ^ 3);
    let shade = if left < 1.0 {
        -2.0
    } else if left < 2.0 && straw < 0.6 {
        -1.0
    } else if straw > if left < 4.5 { 0.35 } else { 0.74 } {
        1.0
    } else if straw < 0.27 || tuft < 0.22 {
        -1.0
    } else {
        0.0
    };
    Mark {
        shade,
        lean: [0.0, if left < 4.5 { -0.4 } else { 0.0 }],
        rise: 1.0,
        solid: true,
        ..Mark::default()
    }
}

fn plank(s: &Spot, w: f32, length: f32, seed: u32) -> Mark {
    let (n, c) = s.grid([length, w], 1);
    let y = s.v / c[1];
    let row = (y.floor() as i32).rem_euclid(n[1]);
    let b = (y.ceil() - y) * c[1] * s.px[1];
    let t = (y - y.floor()) * c[1] * s.px[1];
    // Which one it is, and pixels from its two ends.
    let (id, l, r) = if let Some(d) = s.dice {
        // One ends in each tile, anywhere but near the sides. The two are chosen by the corners nearest to their row, so
        // the tiles above and below know them as well.
        let (tile, middle) = (d.tile, (y.floor() + 0.5) * c[1]);
        let [west, east] = [0.0, 1.0].map(|x| d.near([tile[0] + x, middle]));
        let end = 0.2 + 0.6 * unit(hash(west as i32, east as i32, hash(row, 1, seed)), 0);
        let past = (s.u - tile[0] - end) * s.px[0];
        if past < 0.0 {
            (hash(row, 2, seed ^ west), f32::MAX, -past)
        } else {
            (hash(row, 2, seed ^ east), past, f32::MAX)
        }
    } else {
        let x = s.u / c[0] + unit(hash(row, 1, seed), 0).mul_add(0.8, 0.1);
        let l = (x - x.floor()) * c[0] * s.px[0];
        let id = hash((x.floor() as i32).rem_euclid(n[0]), row, seed);
        (id, l, c[0] * s.px[0] - l)
    };
    let own = [0.0, 0.0, -1.0, 0.0][(unit(id, 1) * 4.0) as usize % 4];
    let nail = (l - 2.5).abs() < 0.6 || (r - 2.5).abs() < 0.6;
    let [wide, high] = s.dice.map_or(s.period, |d| d.grid);
    let grain = noise(s.u, s.v * s.px[1], 0.35, [wide, high * s.px[1]], id);
    let shade = if b < 1.0 || l < 1.0 || (nail && (t - c[1] * s.px[1] * 0.45).abs() < 0.8) {
        -2.0
    } else if t < 1.0 {
        own + 1.0
    } else if grain > 0.7 {
        own - 1.0
    } else {
        own
    };
    Mark {
        shade,
        lean: [0.0, if t < 1.0 { -0.4 } else { 0.0 }],
        rise: 1.0,
        solid: true,
        ..Mark::default()
    }
}

/// A ridge of turned earth: lit where it looks north to the light, crumbling down its near side into a dark furrow.
fn furrow(s: &Spot, w: f32, seed: u32) -> Mark {
    let high = s.grid([1.0, w], 1).1[1];
    let every = high * s.px[1];
    // Ploughed by hand: no furrow is quite straight, and each clod lies a little beside the next.
    let bent = (s.rough(s.u, s.v, [0.9; 2], seed) * 2.0 - 1.0) * 0.05;
    let own = |row: i32, salt: u32, size: f32| {
        s.rough(
            s.u,
            row as f32 * high,
            [size, high],
            hash(salt as i32, 3, seed),
        )
    };
    let y = s.v / high + bent;
    let row = y.round() as i32;
    // Pixels from the crest, down the picture.
    let d = (y - y.round()) * every;
    let half = every / 2.0;
    let north = half * (0.42 + 0.34 * own(row, 1, 0.17));
    let south = half * (0.5 + 0.36 * own(row, 2, 0.14));
    // Clods lie as they broke: more of them catch light near the crest than low on the flank.
    let clod = s.rough(s.u, s.v, [0.1; 2], seed ^ 0x51ed) - 0.16 * d / half;
    let (shade, lean, rise) = if d < -north || d > south {
        (if clod < 0.34 { -3.0 } else { -2.0 }, 0.0, 0.0)
    } else if d < 1.4 - north {
        (if clod > 0.45 { 1.0 } else { 0.0 }, -0.7, 0.6)
    } else if d > south - 2.0 {
        (if clod > 0.56 { 0.0 } else { -1.0 }, 0.7, 0.6)
    } else {
        let shade = match clod {
            v if v > 0.7 => 1.0,
            v if v < 0.33 => -1.0,
            _ => 0.0,
        };
        (shade, 0.0, 1.0)
    };
    Mark {
        shade,
        lean: [0.0, lean],
        rise,
        solid: true,
        ..Mark::default()
    }
}

/// How far things of a loose layer reach from their foot, in pixels: to the sides, up and down.
pub fn reach(layer: &Layer, px: f32, flow: Option<Dir8>) -> [f32; 3] {
    match layer.pattern {
        Pattern::Tufts { size, lean } => {
            let tall = (size * px * 1.2).round().max(2.0);
            // The middle blade goes as far as it leans and a gust bends it, those beside it lean out as well.
            let bent = tall * (lean.abs() + 0.36).max(0.78 * (lean.abs() + 0.3) + 0.36);
            [3.0 + bent, tall + 1.0, 1.0]
        }
        Pattern::Flowers { size } => {
            let r = (size * px).ceil();
            [r + 1.0, 2.6 * r + 2.0, 1.0]
        }
        Pattern::Pebbles { size } => [size * 0.42 * px + 1.0; 3],
        // With the foam about it.
        Pattern::Boulders { size } => [size * 0.48 * px + 4.4; 3],
        Pattern::Ripples { size } if layer.inlaid() => lines::ripple_reach(size, px),
        Pattern::Cracks { size } => lines::crack_reach(size, px),
        Pattern::Ripples { size } => afloat::sweep(size, px, flow),
        Pattern::Mottle { size } => [afloat::blot_size(size) * px + 1.0; 3],
        Pattern::Leaves { size } => [size * 0.5 * px + 2.0; 3],
        Pattern::Bubbles { .. } => [2.0; 3],
        _ => [0.0; 3],
    }
}

/// Whether things of a loose layer grow up from their spot. Stones lie about it.
pub const fn grows(layer: &Layer) -> bool {
    matches!(
        layer.pattern,
        Pattern::Tufts { .. } | Pattern::Flowers { .. }
    )
}

/// Whether things of a loose layer stand up from the ground, so that water by them shows them.
pub const fn stands(layer: &Layer) -> bool {
    grows(layer)
        || matches!(
            layer.pattern,
            Pattern::Pebbles { .. } | Pattern::Boulders { .. }
        )
}

/// Things of a loose layer to a tile.
pub fn crowd(layer: &Layer) -> f32 {
    let every = match layer.pattern {
        Pattern::Tufts { size, .. } => size * 1.35,
        Pattern::Pebbles { size }
        | Pattern::Boulders { size }
        | Pattern::Flowers { size }
        | Pattern::Leaves { size }
        | Pattern::Bubbles { size } => size,
        Pattern::Cracks { size } => size * 1.4,
        Pattern::Ripples { size } if layer.inlaid() => size * 1.22,
        // Rows of strokes lie closer than strokes in a row.
        Pattern::Ripples { size } => size * 0.77,
        Pattern::Mottle { size } => return afloat::blots(size, layer.cover),
        _ => return 0.0,
    };
    layer.cover / (every * every).max(0.01)
}

/// One thing of a loose layer, `x` pixels right and `y` below its foot.
pub fn thing(
    layer: &Layer,
    material: &Material,
    [x, y]: [f32; 2],
    id: u32,
    px: f32,
    time: f32,
    flow: Option<Dir8>,
) -> Option<Ink> {
    let liquid = material.liquid.as_ref();
    // What comes and goes has a time of its own.
    let life = (time * f32::from(layer.stirs) + unit(id, 4)).fract();
    // A gust bends them over and lets go, then they swing back once and rest. Each a little after its neighbour.
    let gust = if layer.stirs > 0 {
        let t = (time * f32::from(layer.stirs) + 0.12 * unit(id, 5)).fract();
        if t < 0.5 {
            libm::sinf(t * TAU)
        } else if t < 0.75 {
            -0.35 * libm::sinf((t - 0.5) * 2.0 * TAU)
        } else {
            0.0
        }
    } else {
        0.0
    };
    // As far as it is tall, in part, but a pixel at least or it would not show.
    let bend = |tall: f32| (gust * (0.36 * tall).max(1.4)).round();
    let m = match layer.pattern {
        Pattern::Tufts { size, lean } => {
            let tall = (size * px * (0.7 + 0.5 * unit(id, 4))).round().max(2.0);
            tuft(x, -y, tall, lean, bend(tall))
        }
        Pattern::Flowers { size } => flower(x, -y, size * px, id, bend(0.55 * size * px)),
        Pattern::Pebbles { size } => round([x, y], size * (0.26 + 0.16 * unit(id, 6)) * px),
        Pattern::Boulders { size } => boulder(
            [x, y],
            size * (0.24 + 0.12 * unit(id, 6)) * px,
            id,
            px,
            time,
            liquid.is_some(),
        ),
        Pattern::Cracks { size } => lines::crack([x, y], id, size, px),
        Pattern::Ripples { size } if layer.inlaid() => lines::ripple([x, y], id, size, px),
        Pattern::Ripples { size } => afloat::stroke([x, y], id, size, px, life, flow),
        Pattern::Mottle { size } => afloat::blot([x, y], id, afloat::blot_size(size) * px, life),
        Pattern::Leaves { size } => afloat::leaves([x, y], id, size * 0.5 * px),
        Pattern::Bubbles { .. } => afloat::bubble([x, y], life),
        _ => None,
    }?;
    let relief = (layer.relief * 8.0).min(1.5);
    let foam = liquid.and_then(|l| l.foam).filter(|_| m.foam);
    let (ramp, step) = if let Some(foam) = foam {
        (foam, MIDDLE + 1.0)
    } else if m.solid || layer.ramp.is_some() {
        let own = layer.ramp.filter(|_| !m.stalk);
        (own.unwrap_or(material.ramp), MIDDLE + layer.shade)
    } else {
        // It shades the surface it lies on.
        let below = material.ground.layers.first().map_or(0.0, |l| l.shade);
        (material.ramp, MIDDLE + below + layer.shade)
    };
    let rise = if layer.inlaid() {
        // As high as the ground, or that would hide it.
        let own = material.ground.layers.iter().map(|l| l.relief);
        own.fold(0.0, f32::max)
    } else {
        m.rise * layer.relief
    };
    Some(Ink {
        ramp: ramp.index,
        step: step + m.shade,
        lean: m.lean.map(|l| l * relief),
        rise: rise * px,
        glow: layer.glow,
    })
}

/// Three blades from one foot, `y` up from it. High tufts have more.
fn tuft(x: f32, y: f32, tall: f32, lean: f32, sway: f32) -> Option<Mark> {
    if y < 0.0 || y > tall {
        return None;
    }
    let up = y / tall;
    let side = if tall > 11.0 { 2 } else { 1 };
    for blade in -side..=side {
        let b = blade as f32;
        let high = match blade {
            0 => 1.0,
            -1 | 1 => 0.78,
            _ => 0.5,
        };
        if up > high {
            continue;
        }
        let bend = b * (1.0 + up * tall * 0.3) + lean * up * tall + sway * (up * 1.4).min(1.0);
        if (x - bend.round()).abs() < 0.5 {
            return Some(Mark {
                shade: if up > high - 0.34 {
                    1.0
                } else if up < 0.2 {
                    -1.5
                } else {
                    -0.5
                },
                rise: up,
                solid: true,
                ..Mark::default()
            });
        }
    }
    None
}

/// A blossom of four petals about a bright middle, on a stalk with a leaf.
fn flower(x: f32, y: f32, size: f32, id: u32, sway: f32) -> Option<Mark> {
    let r = (size * 0.5).round().max(1.0);
    let tall = r + 1.0 + (unit(id, 7) * size * 0.8).round();
    let (dx, dy) = (x - sway, y - tall);
    let far = dx.abs() + dy.abs();
    let petal = |shade: f32| {
        Some(Mark {
            shade,
            rise: 1.0,
            solid: true,
            ..Mark::default()
        })
    };
    if far < 0.6 {
        return petal(if r > 1.0 { -1.5 } else { 2.0 });
    }
    // Petals up, down and to the sides, with the gaps between them open.
    if far <= r + 0.3 && (dx.abs() < 1.1 || dy.abs() < 1.1) {
        return petal(if dy < -0.5 { -1.0 } else { 1.0 });
    }
    let stalk = x.abs() < 0.5 && y >= 0.0 && dy < 0.0;
    let leaf =
        (y - 1.0).abs() < 0.6 && (x - if unit(id, 8) < 0.5 { 1.0 } else { -1.0 }).abs() < 0.5;
    (stalk || leaf).then(|| Mark {
        shade: -1.0,
        solid: true,
        stalk: true,
        ..Mark::default()
    })
}
