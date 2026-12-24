//! Looks to ink: what a surface has at one point. Every pattern is a function of the place in the world
//! that wraps after a few tiles, so two pieces that show neighbouring places agree at their edge.

use crate::noise::{cells, hash, noise, unit, wave};
use content::{Layer, Look, Material, Pattern};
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
    pub flow: Option<Dir8>,
    /// Another arrangement of whatever lies wholly inside the tile. What crosses its sides stays.
    pub variant: u32,
    /// How visible what moves is here, 0 to 1.
    pub lively: f32,
    /// Whether broad patches cover the tile's corners, clockwise from north-west. Chosen for each corner of
    /// the map, so patches have no pattern. Without it they wrap like the rest.
    pub patch: Option<[bool; 4]>,
}

/// What laying needs to know of a material's ground.
#[derive(Clone, Copy)]
pub struct Trait {
    /// Tiles after which it wraps. Loose things may wrap soon, as each tile arranges its own; what is fitted
    /// together would show it.
    pub period: u8,
    /// Size and share of its broad patches.
    pub patch: Option<(f32, f32)>,
    /// Has things that a tile can arrange anew.
    pub varies: bool,
}

impl Trait {
    pub fn of(m: &Material) -> Self {
        let layers = &m.ground.layers;
        let wet = m.liquid.is_some();
        // What is strewn about is not part of the surface.
        let loose = layers
            .iter()
            .all(|l| l.loose() || matches!(l.pattern, Pattern::Flat | Pattern::Mottle { .. }));
        Self {
            period: if layers.len() == 1 && loose && !wet {
                2
            } else {
                4
            },
            patch: layers.iter().find_map(|l| match l.pattern {
                Pattern::Mottle { size } if l.stirs == 0 && !wet => Some((size, l.cover)),
                _ => None,
            }),
            varies: if wet {
                layers
                    .iter()
                    .any(|l| matches!(l.pattern, Pattern::Boulders { .. }))
            } else {
                // One layer of patches lies as the map says; everything after it can vary by itself.
                !loose
                    || layers
                        .iter()
                        .filter(|l| matches!(l.pattern, Pattern::Mottle { .. }))
                        .count()
                        > 1
            },
        }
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
struct Mark {
    shade: f32,
    lean: [f32; 2],
    rise: f32,
    /// Hides what is below instead of shading it.
    solid: bool,
    foam: bool,
    /// Has the ground's own color rather than the layer's.
    stalk: bool,
}

pub const MIDDLE: f32 = 3.0;

pub fn look(look: &Look, material: &Material, spot: &Spot, seed: u32) -> Ink {
    let mut ink = Ink {
        ramp: material.ramp.index,
        step: MIDDLE,
        lean: [0.0; 2],
        rise: 0.0,
        glow: 0.0,
    };
    let mut patch = spot.patch;
    for (i, layer) in look.layers.iter().enumerate() {
        let mut spot = *spot;
        spot.patch = None;
        if matches!(layer.pattern, Pattern::Mottle { .. }) {
            // The first patches of a ground lie as the map says, further ones wrap.
            spot.patch = patch.take();
        }
        let spot = &spot;
        let Some(m) = mark(
            layer,
            spot,
            material.liquid.is_some(),
            hash(i as i32, 7, seed),
        ) else {
            continue;
        };
        if let Some(foam) = material
            .liquid
            .as_ref()
            .and_then(|l| l.foam)
            .filter(|_| m.foam)
        {
            ink.ramp = foam.index;
            ink.step = MIDDLE + 1.0 + m.shade;
        } else if m.solid || layer.ramp.is_some() || i == 0 {
            ink.ramp = layer.ramp.unwrap_or(material.ramp).index;
            ink.step = MIDDLE + layer.shade + m.shade;
        } else {
            ink.step += layer.shade + m.shade;
        }
        if m.solid {
            ink.lean = [0.0; 2];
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
    fn inside(&self, u: f32, v: f32, ru: f32, rv: f32) -> bool {
        (u - ru).floor() == (u + ru).floor() && (v - rv).floor() == (v + rv).floor()
    }

    /// Hash of a feature: the variant counts only when the feature cannot reach another tile.
    fn pick(&self, id: u32, u: f32, v: f32, ru: f32, rv: f32) -> u32 {
        if self.variant > 0 && self.inside(u, v, ru, rv) {
            hash(id as i32, self.variant as i32, 0x77)
        } else {
            id
        }
    }

    /// Fades to nothing at the sides of the tile.
    fn window(&self) -> f32 {
        let f = |x: f32| {
            let d = (x - x.floor()).min(x.ceil() - x);
            // Lines look a pixel up for their lit side, so the last pixels must be bare already.
            ((d - 1.6 / self.px[0]) * 5.0).clamp(0.0, 1.0)
        };
        if self.variant == 0 {
            0.0
        } else {
            f(self.u) * f(self.v)
        }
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
            self.variant as i32,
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
    let n = [cells(s.period[0], su), cells(s.period[1], sv)];
    let c = [s.period[0] / n[0] as f32, s.period[1] / n[1] as f32];
    let g = [s.u / c[0], s.v / c[1]];
    let base = [g[0].floor() as i32, g[1].floor() as i32];
    let stagger = if n[1] % 2 == 0 { 0.5 } else { 0.0 };
    let mut sites = [([0.0f32; 2], 0u32); 25];
    let (mut best, mut near) = (0, f32::MAX);
    for k in 0..25 {
        let (i, j) = (base[0] + k as i32 % 5 - 2, base[1] + k as i32 / 5 - 2);
        let id = hash(i.rem_euclid(n[0]), j.rem_euclid(n[1]), seed);
        let shift = if j.rem_euclid(2) == 1 { stagger } else { 0.0 };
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

fn mark(layer: &Layer, s: &Spot, liquid: bool, seed: u32) -> Option<Mark> {
    let stirs = f32::from(layer.stirs);
    let plain = |shade: f32| Mark {
        shade,
        ..Mark::default()
    };
    match layer.pattern {
        Pattern::Flat => Some(Mark {
            solid: true,
            ..Mark::default()
        }),
        Pattern::Mottle { size } if s.patch.is_some() => {
            let on = s.patch.unwrap_or_default().map(|b| f32::from(u8::from(b)));
            let ease = |x: f32| {
                let t = x - x.floor();
                t * t * (3.0 - 2.0 * t)
            };
            let (x, y) = (ease(s.u), ease(s.v));
            let top = on[0] + (on[1] - on[0]) * x;
            let low = on[3] + (on[2] - on[3]) * x;
            // The wobble alone never reaches the threshold, so a side between two bare corners is bare.
            let n = noise(s.u, s.v, 0.5, s.period, seed) * 0.65
                + noise(s.u, s.v, (size * 0.2).max(0.14), s.period, seed ^ 5) * 0.35;
            let away = ((n - 0.5) * 1.9).clamp(-0.49, 0.49);
            (top + (low - top) * y + away > 0.5).then(|| plain(0.0))
        }
        Pattern::Mottle { size } => {
            let turn = TAU * s.time * stirs.min(1.0);
            let (du, dv) = if stirs > 0.0 {
                (size * 0.3 * libm::cosf(turn), size * 0.3 * libm::sinf(turn))
            } else {
                (0.0, 0.0)
            };
            let (u, v) = (s.u + du, s.v + dv);
            let n = noise(u, v, size, s.period, seed) * 0.66
                + noise(u, v, size * 0.45, s.period, seed ^ 5) * 0.34
                + (noise(u, v, size * 0.6, s.period, hash(s.variant as i32, 3, seed)) - 0.5)
                    * 0.7
                    * s.window();
            (n > 0.5 + (0.5 - layer.cover) * 0.85).then(|| plain(0.0))
        }
        // These only ever lie on dry ground, strewn.
        Pattern::Tufts { .. } | Pattern::Flowers { .. } => None,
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
        Pattern::Boulders { size } => {
            // Room for the foam as well.
            let foam = 3.4 / s.px[0];
            s.scatter(size, seed).find_map(|(id, at)| {
                if unit(id, 5) >= layer.cover {
                    return None;
                }
                let r = size * (0.24 + 0.12 * unit(id, 6));
                let at = s.keep(at, [r * 1.1 + foam; 2], [r * 1.1 + foam; 2]);
                let d = [(s.u - at[0]) * s.px[0], (s.v - at[1]) * s.px[1]];
                boulder(d, r * s.px[0], id, s.px[0], s.time, liquid)
            })
        }
        Pattern::Slabs { w, h, gap, stagger } => Some(slab(s, w, h, gap, stagger, seed)),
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
                let broken = noise(s.u, s.v, size * 0.8, s.period, seed ^ 3)
                    + noise(s.u, s.v, 0.5, s.period, hash(s.variant as i32, 9, seed)) * s.window();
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
        Pattern::Ripples { size } if layer.stirs > 0 => glint(layer, s, size, stirs, seed),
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

fn slab(s: &Spot, w: f32, h: f32, gap: f32, stagger: f32, seed: u32) -> Mark {
    let n = [cells(s.period[0], w), cells(s.period[1], h)];
    let c = [s.period[0] / n[0] as f32, s.period[1] / n[1] as f32];
    let y = s.v / c[1];
    let row = y.floor() as i32;
    let x = s.u / c[0] - stagger * row.rem_euclid(n[1]) as f32;
    let col = x.floor() as i32;
    let id = hash(col.rem_euclid(n[0]), row.rem_euclid(n[1]), seed);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (l, r) = (fx * c[0] * s.px[0], (1.0 - fx) * c[0] * s.px[0]);
    let (t, b) = (fy * c[1] * s.px[1], (1.0 - fy) * c[1] * s.px[1]);
    // At least one whole pixel of joint, and joints lie right and below so they are never doubled.
    let joint = (gap * s.px[0].min(s.px[1])).round().max(1.0);
    let (r, b) = (r - joint, b - joint);
    let middle = [
        (col as f32 + 0.5 + stagger * row.rem_euclid(n[1]) as f32) * c[0],
        (row as f32 + 0.5) * c[1],
    ];
    let worn = unit(id, 2) < 0.6;
    let id = s.pick(id, middle[0], middle[1], c[0] * 0.49, c[1] * 0.49);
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
    let mut n = [cells(s.period[0], w), cells(s.period[1], h)];
    // Rows are set off by turns, so there must be an even number of them.
    n[1] += n[1] % 2;
    let c = [s.period[0] / n[0] as f32, s.period[1] / n[1] as f32];
    let y = s.v / c[1];
    let row = y.floor();
    let down = (y - row) * c[1] * s.px[1];
    let of = |row: f32| {
        let x = s.u / c[0] + 0.5 * row.rem_euclid(2.0);
        let col = x.floor();
        let id = hash(
            (col as i32).rem_euclid(n[0]),
            (row as i32).rem_euclid(n[1]),
            seed,
        );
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
    let n = [cells(s.period[0], length), cells(s.period[1], w)];
    let c = [s.period[0] / n[0] as f32, s.period[1] / n[1] as f32];
    let y = s.v / c[1];
    let row = (y.floor() as i32).rem_euclid(n[1]);
    let x = s.u / c[0] + unit(hash(row, 1, seed), 0).mul_add(0.8, 0.1);
    let id = hash((x.floor() as i32).rem_euclid(n[0]), row, seed);
    let b = (y.ceil() - y) * c[1] * s.px[1];
    let t = (y - y.floor()) * c[1] * s.px[1];
    let l = (x - x.floor()) * c[0] * s.px[0];
    let r = c[0] * s.px[0] - l;
    let own = [0.0, 0.0, -1.0, 0.0][(unit(id, 1) * 4.0) as usize % 4];
    let nail = (l - 2.5).abs() < 0.6 || (r - 2.5).abs() < 0.6;
    let grain = noise(
        s.u * 1.0,
        s.v * s.px[1],
        0.35,
        [s.period[0], s.period[1] * s.px[1]],
        id,
    );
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
    let n = cells(s.period[1], w);
    let every = s.period[1] / n as f32 * s.px[1];
    // Ploughed by hand: no furrow is quite straight, and each clod lies a little beside the next.
    let bent = wave(s.u, 0.9, s.period[0], seed) * 0.05;
    let own = |row: i32, salt: u32, size: f32| {
        let of = hash(row.rem_euclid(n), salt as i32, seed);
        noise(s.u, 0.5, size, [s.period[0], 1.0], of)
    };
    let y = s.v / s.period[1] * n as f32 + bent;
    let row = y.round() as i32;
    // Pixels from the crest, down the picture.
    let d = (y - y.round()) * every;
    let half = every / 2.0;
    let north = half * (0.42 + 0.34 * own(row, 1, 0.17));
    let south = half * (0.5 + 0.36 * own(row, 2, 0.14));
    // Clods lie as they broke: more of them catch light near the crest than low on the flank.
    let clod = noise(s.u, s.v, 0.1, s.period, seed ^ 0x51ed) - 0.16 * d / half;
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
pub fn reach(layer: &Layer, px: f32) -> [f32; 3] {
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
        Pattern::Boulders { size } => [size * 0.42 * px + 2.0; 3],
        _ => [0.0; 3],
    }
}

/// Things of a loose layer to a tile.
pub fn crowd(layer: &Layer) -> f32 {
    let every = match layer.pattern {
        Pattern::Tufts { size, .. } => size * 1.35,
        Pattern::Pebbles { size } | Pattern::Boulders { size } | Pattern::Flowers { size } => size,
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
) -> Option<Ink> {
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
            false,
        ),
        _ => None,
    }?;
    let relief = (layer.relief * 8.0).min(1.5);
    Some(Ink {
        ramp: layer
            .ramp
            .filter(|_| !m.stalk)
            .unwrap_or(material.ramp)
            .index,
        step: MIDDLE + layer.shade + m.shade,
        lean: m.lean.map(|l| l * relief),
        rise: m.rise * layer.relief * px,
        glow: 0.0,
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

/// Short bright strokes that grow, drift with the stream and vanish. Each has its own time, so the loop
/// has no start.
fn glint(layer: &Layer, s: &Spot, size: f32, stirs: f32, seed: u32) -> Option<Mark> {
    let n = [cells(s.period[0], size), cells(s.period[1], size * 0.6)];
    let c = [s.period[0] / n[0] as f32, s.period[1] / n[1] as f32];
    let base = [(s.u / c[0]).floor() as i32, (s.v / c[1]).floor() as i32];
    let along = s.flow.map_or([1.0, 0.0], |d| {
        let (x, y) = d.delta();
        let k = if d.diagonal() {
            core::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        [x as f32 * k, y as f32 * k]
    });
    for j in -2..=2 {
        for i in -2..=2 {
            let (gi, gj) = (base[0] + i, base[1] + j);
            let id = hash(gi.rem_euclid(n[0]), gj.rem_euclid(n[1]), seed);
            if unit(id, 3) >= layer.cover {
                continue;
            }
            let life = (s.time * stirs + unit(id, 4)).fract();
            let grown = libm::sinf(core::f32::consts::PI * life);
            let drift = if s.flow.is_some() {
                (life - 0.5) * 0.9
            } else {
                (life - 0.5) * 0.12
            };
            let at = [
                (gi as f32 + unit(id, 1)) * c[0] + along[0] * drift,
                (gj as f32 + unit(id, 2)) * c[1] + along[1] * drift,
            ];
            let d = [(s.u - at[0]) * s.px[0], (s.v - at[1]) * s.px[1]];
            let a = d[0] * along[0] + d[1] * along[1];
            let half = size * s.px[0] * (0.22 + 0.22 * unit(id, 5)) * grown * s.lively;
            if half < 1.0 {
                continue;
            }
            // A slight bow, up at the ends, for still water.
            let bow = if s.flow.is_none() {
                (a / half).powi(2) * 1.4
            } else {
                0.0
            };
            let b = d[1] * along[0] - d[0] * along[1] + bow;
            let wide = if s.flow.is_some_and(Dir8::diagonal) {
                0.75
            } else {
                0.5
            };
            if a.abs() < half && b.abs() <= wide {
                return Some(Mark {
                    shade: if a.abs() < half * 0.5 { 2.0 } else { 1.0 },
                    ..Mark::default()
                });
            }
            if a.abs() < half * 0.8 && (b - 1.5).abs() <= wide {
                return Some(Mark {
                    shade: -1.0,
                    ..Mark::default()
                });
            }
        }
    }
    None
}
