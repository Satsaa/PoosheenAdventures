//! The depth view: how high the ground stands at every point, as the terrain model has it (the same
//! surface the drawing shades), so a wall's face shows as the slope it is drawn as. Colour runs with
//! height over the map's own range; a dark line marks every whole level, hill shading shows which
//! way a slope falls, and a faint grid marks the tiles, so a face's depth in tiles can be counted.

use pcore::types::Dimension;
use shape::shape::{field_of, kind_at, surface, KIND};
pub use shape::shape::LIFT_PX;

/// The surface's lift in px, `ppt` samples a tile each way, and the range it spans.
pub struct Depth {
    /// size in samples
    pub w: usize,
    pub h: usize,
    /// samples per tile, each way
    pub ppt: usize,
    /// lift in px per sample, row by row
    pub lift: Vec<f32>,
    /// `kind_at & 3` per tile: ground, nothing, liquid
    pub kind: Vec<u8>,
    /// lowest and highest lift over ground and liquid
    pub lo: f64,
    pub hi: f64,
}

impl Depth {
    /// the lift in px at map point (x, y), in tiles; None off the map
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        let (sx, sy) = ((x * self.ppt as f64).floor(), (y * self.ppt as f64).floor());
        if sx < 0.0 || sy < 0.0 || sx >= self.w as f64 || sy >= self.h as f64 {
            return None;
        }
        Some(f64::from(self.lift[sy as usize * self.w + sx as usize]))
    }
}

pub fn depth_of(dim: &Dimension, ppt: usize) -> Depth {
    // Door traversal uses the threshold under the lintel. Sample the enclosing
    // wall surface used by the terrain mesh, including its sloped face.
    let masonry = crate::compose::room_masonry(dim);
    let d = masonry.as_ref();
    let f = field_of(d);
    let (tw, th) = (d.w, d.h);
    let (w, h) = (tw * ppt, th * ppt);
    let kind: Vec<u8> = (0..tw * th).map(|i| kind_at(d, i) & 3).collect();
    let mut lift = vec![0f32; w * h];
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let step = 16.0 / ppt as f64;
    for ty in 0..th {
        for tx in 0..tw {
            let void = kind[ty * tw + tx] == KIND::VOID;
            for v in 0..ppt {
                for u in 0..ppt {
                    let l = surface(&f, tx as i32, ty as i32, (u as f64 + 0.5) * step, (v as f64 + 0.5) * step);
                    lift[(ty * ppt + v) * w + tx * ppt + u] = l as f32;
                    if !void {
                        lo = lo.min(l);
                        hi = hi.max(l);
                    }
                }
            }
        }
    }
    if !lo.is_finite() {
        (lo, hi) = (0.0, LIFT_PX);
    }
    if hi - lo < LIFT_PX {
        hi = lo + LIFT_PX;
    }
    Depth { w, h, ppt, lift, kind, lo, hi }
}

/// low (deep blue) to high (pale yellow)
const RAMP: [[f64; 3]; 6] = [[22.0, 26.0, 88.0], [34.0, 100.0, 172.0], [36.0, 168.0, 150.0], [150.0, 202.0, 72.0], [242.0, 186.0, 58.0], [252.0, 244.0, 214.0]];

pub fn ramp(t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0) * (RAMP.len() - 1) as f64;
    let k = (t.floor() as usize).min(RAMP.len() - 2);
    let u = t - k as f64;
    let (a, b) = (RAMP[k], RAMP[k + 1]);
    [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u]
}

/// The depth view as RGBA, `d.w` by `d.h`.
pub fn depth_rgba(d: &Depth) -> Vec<u8> {
    let (w, h, ppt) = (d.w, d.h, d.ppt);
    let tw = w / ppt;
    let l = |x: usize, y: usize| f64::from(d.lift[y.min(h - 1) * w + x.min(w - 1)]);
    let level = |v: f64| (v / LIFT_PX + 1e-6).floor();
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let k = d.kind[(y / ppt) * tw + x / ppt];
            let o = (y * w + x) * 4;
            out[o + 3] = 255;
            if k == KIND::VOID {
                out[o..o + 3].copy_from_slice(&[8, 8, 12]);
                continue;
            }
            let v = l(x, y);
            let mut c = ramp((v - d.lo) / (d.hi - d.lo));
            // hill shading, light from the north-west: ground falling that way is lit
            let (xl, yl) = (x.saturating_sub(1), y.saturating_sub(1));
            let slope = (l(xl, y) - l(x + 1, y)) + (l(x, yl) - l(x, y + 1));
            let shade = (1.0 + slope * 0.035).clamp(0.55, 1.4);
            c = c.map(|q| q * shade);
            if k == KIND::LIQUID {
                let stripe = (x + y) % 6 < 2;
                let wat = [80.0, 150.0, 255.0];
                c = [0, 1, 2].map(|i| c[i] * 0.45 + wat[i] * if stripe { 0.7 } else { 0.55 });
            }
            // a line on every whole level
            if level(v) != level(l(x + 1, y)) || level(v) != level(l(x, y + 1)) {
                c = c.map(|q| q * 0.35);
            } else if x % ppt == 0 || y % ppt == 0 {
                c = c.map(|q| q * 0.85);
            }
            for i in 0..3 {
                out[o + i] = c[i].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
