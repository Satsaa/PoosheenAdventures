//! Port of `demo/src/render/particles.ts`.
//! Ambient particles: per-biome emitters sampled inside the visible area only, capped pool.
//! `Math.random` is `pcore::env::random`.

use crate::terrain::DimRender;
use canon::Canon;
use content::{prop, tile, Emitter, T};
use jsnum::math;
use pcore::env::random;
use pcore::types::{DimKind, Dimension};

#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum PKind {
    Firefly,
    Pollen,
    Leaf,
    Snow,
    Ember,
    Dust,
    Glint,
    Wisp,
    Sparkle,
    Mote,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct P {
    pub k: PKind,
    /** world tile units */
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub life: f64,
    pub max: f64,
    /** px at 32 px/tile */
    pub size: f64,
    pub col: &'static str,
    pub ph: f64,
}

/// `Partial<P>` as `add` takes it (only the fields the emitters set)
#[derive(Clone, Copy, Debug, Default)]
pub struct POpts {
    pub vx: Option<f64>,
    pub vy: Option<f64>,
    pub max: Option<f64>,
    pub size: Option<f64>,
    pub col: Option<&'static str>,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Particles {
    pub list: Vec<P>,
    pub cap: f64,
    pub density: f64,
}

impl Default for Particles {
    fn default() -> Self {
        Self { list: Vec::new(), cap: 300.0, density: 1.0 }
    }
}

fn o(vx: Option<f64>, vy: Option<f64>, max: f64, size: f64, col: &'static str) -> POpts {
    POpts { vx, vy, max: Some(max), size: Some(size), col: Some(col) }
}

impl Particles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    #[allow(clippy::approx_constant)] // (6.28 as the TS writes it, not 2 pi)
    pub fn add(&mut self, k: PKind, x: f64, y: f64, o: POpts) {
        if self.list.len() as f64 >= self.cap {
            return;
        }
        let ph = random() * 6.28;
        let base = P { k, x, y, vx: o.vx.unwrap_or(0.0), vy: o.vy.unwrap_or(0.0), life: 0.0, max: o.max.unwrap_or(3.0), size: o.size.unwrap_or(4.0), col: o.col.unwrap_or("rgb(255,255,255)"), ph };
        self.list.push(base);
    }

    /// Sample random visible tiles and spawn biome-appropriate particles.
    pub fn emit(&mut self, dr: &DimRender, vx0: f64, vy0: f64, vx1: f64, vy1: f64, dt: f64) {
        let dim = dr.dim;
        let (w, h) = (dim.w as f64, dim.h as f64);
        let (ground, deco) = (&dim.ground, &dim.deco);
        let area = (vx1 - vx0) * (vy1 - vy0);
        // spawn density independent of zoom, with a ceiling
        let tries = math::min(28.0, math::round(math::min(14.0, math::max(1.0, area * dt * 0.05)) * self.density));
        let mut k = 0.0;
        while k < tries && (self.list.len() as f64) < self.cap {
            k += 1.0;
            let fx = vx0 + random() * (vx1 - vx0);
            let fy = vy0 + random() * (vy1 - vy0) + dr.max_ve * dr.h_t * 0.5;
            let (x, y) = (math::floor(fx), math::floor(fy));
            if x < 0.0 || y < 0.0 || x >= w || y >= h {
                if dim.kind == DimKind::Sky && random() < 0.05 {
                    self.wisp(fx, fy);
                }
                continue;
            }
            let i = (y * w + x) as usize;
            let (g, d) = (ground[i], deco[i]);
            let sy = fy - f64::from(dr.ve[i]) * dr.h_t; // surface y
            let r = random();
            if g == T::VOID {
                if dim.kind == DimKind::Sky && r < 0.08 {
                    self.wisp(fx, fy);
                } else if dim.kind != DimKind::Sky && r < 0.01 {
                    self.add(PKind::Mote, fx, sy, POpts { vy: Some(-0.05), ..o(None, None, 4.0, 3.0, "rgb(150,130,200)") });
                }
                continue;
            }
            if prop(d).is_some_and(|p| p.glints) && r < 0.6 {
                let gx = x + 0.2 + random() * 0.6;
                let gy = sy - 0.2 + random() * 0.4;
                let col = if random() < 0.5 { "rgb(120,240,255)" } else { "rgb(255,130,240)" };
                self.add(PKind::Glint, gx, gy, o(None, None, 0.7, 7.0, col));
                continue;
            }
            let Some(em) = tile(g).particles else { continue };
            match em {
                Emitter::Meadow { firefly } => {
                    let forest = prop(d).is_some_and(|p| p.forest) || has_tree_near(dim, x, y);
                    if forest && r < 0.12 {
                        let max = 4.0 + random() * 3.0;
                        self.add(PKind::Firefly, fx, sy, o(Some(0.0), Some(0.0), max, 5.0, firefly));
                    } else if forest && r < 0.17 {
                        let col = if random() < 0.5 { "#d9822b" } else { "#9bc23a" };
                        self.add(PKind::Leaf, fx, sy - 0.8, o(Some(0.25), Some(0.35), 4.0, 4.0, col));
                    } else if !forest && r < 0.05 {
                        self.add(PKind::Pollen, fx, sy, o(Some(0.15), Some(-0.08), 4.0, 3.0, "rgb(255,250,200)"));
                    }
                }
                Emitter::Snowfall => {
                    if r < 0.35 {
                        self.add(PKind::Snow, fx, sy - 2.0, o(Some(0.2), Some(0.7), 4.0, 3.0, "#ffffff"));
                    }
                }
                Emitter::Embers => {
                    if r < 0.5 {
                        let vx = (random() - 0.5) * 0.3;
                        let vy = -0.6 - random() * 0.6;
                        let max = 1.5 + random();
                        let col = if random() < 0.5 { "rgb(255,140,40)" } else { "rgb(255,210,80)" };
                        self.add(PKind::Ember, fx, sy, o(Some(vx), Some(vy), max, 5.0, col));
                    }
                }
                Emitter::Dust => {
                    if r < 0.12 {
                        self.add(PKind::Dust, fx, sy, o(Some(0.05), Some(-0.03), 5.0, 3.0, "rgb(200,180,150)"));
                    }
                }
                Emitter::Wisps => {
                    if r < 0.06 {
                        self.wisp(fx, sy);
                    }
                }
                Emitter::Glints => {
                    if r < 0.025 {
                        self.add(PKind::Glint, fx, sy, o(None, None, 0.5, 5.0, "rgb(200,240,255)"));
                    }
                }
                Emitter::SandPollen => {
                    if r < 0.02 {
                        self.add(PKind::Pollen, fx, sy, o(Some(0.5), Some(0.0), 2.0, 2.0, "rgb(255,230,170)"));
                    }
                }
            }
        }
    }

    pub fn wisp(&mut self, x: f64, y: f64) {
        let vx = 0.18 + random() * 0.15;
        let size = 26.0 + random() * 20.0;
        self.add(PKind::Wisp, x, y, o(Some(vx), Some(0.0), 7.0, size, "#ffffff"));
    }

    pub fn update(&mut self, dt: f64, t: f64) {
        let l = &mut self.list;
        let mut j = 0;
        for i in 0..l.len() {
            let mut p = l[i].clone();
            p.life += dt;
            if p.life >= p.max {
                continue;
            }
            match p.k {
                PKind::Firefly => {
                    p.vx += (math::sin(t * 1.3 + p.ph * 3.0) * 0.6 - p.vx) * dt;
                    p.vy += (math::cos(t * 1.1 + p.ph * 2.0) * 0.5 - p.vy) * dt;
                }
                PKind::Leaf => p.vx = 0.3 + math::sin(t * 2.0 + p.ph) * 0.4,
                PKind::Snow => p.vx = 0.2 + math::sin(t + p.ph) * 0.2,
                PKind::Dust | PKind::Mote => p.vx = math::sin(t * 0.5 + p.ph) * 0.08,
                _ => {}
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            l[j] = p;
            j += 1;
        }
        l.truncate(j);
    }
}

fn has_tree_near(dim: &Dimension, x: f64, y: f64) -> bool {
    for dy in -2..=2 {
        for dx in -2..=2 {
            let (xx, yy) = (x + f64::from(dx), y + f64::from(dy));
            if xx < 0.0 || yy < 0.0 || xx >= dim.w as f64 || yy >= dim.h as f64 {
                continue;
            }
            let d = dim.deco[(yy * dim.w as f64 + xx) as usize];
            if prop(d).is_some_and(|p| p.forest) {
                return true;
            }
        }
    }
    false
}
