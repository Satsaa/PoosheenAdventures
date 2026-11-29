//! Port of `demo/src/render/bake/sdf.ts`.
//!
//! Tiny SDF toolkit + software ray marcher that renders a Model into a Sprite (albedo / normal /
//! height / emissive) from the fixed cabinet camera described in ./sheet.rs.
//! Units: tiles. Tile footprint = [0,1] x [0,1] in (x east, y south), z up.

use crate::sheet::{hex_to_rgb, or1, u8s, Sprite, TILE_PX};
use jsnum::{fround, imul, math, to_i16, ushr};
use std::rc::Rc;

/// A material.
#[derive(Clone, Debug, PartialEq)]
pub struct Mat {
    /// colour ramp dark -> light (3-5 steps); the baker picks a step, lighting does the rest
    pub ramp: &'static [&'static str],
    /// emitted colour 0..255 (constant)
    pub emit: Option<[f64; 3]>,
    /// MAT.* id
    pub id: Option<f64>,
    /// ramp-step bias (+ = lighter)
    pub bias: Option<f64>,
}

/// `{ ramp }`
pub const fn mat(ramp: &'static [&'static str]) -> Mat {
    Mat { ramp, emit: None, id: None, bias: None }
}

impl Mat {
    pub const fn id(mut self, id: f64) -> Self {
        self.id = Some(id);
        self
    }
    pub const fn emit(mut self, e: [f64; 3]) -> Self {
        self.emit = Some(e);
        self
    }
    pub const fn bias(mut self, b: f64) -> Self {
        self.bias = Some(b);
        self
    }
}

/// A distance (or material) function of a point.
pub type Sdf = Rc<dyn Fn(f64, f64, f64) -> f64>;

#[derive(Clone)]
pub struct Model {
    /// tiles of footprint covered (sprite width = (fw + 2*padX) * 16)
    pub fw: Option<f64>,
    pub fh: Option<f64>,
    /// tile units of horizontal padding on each side for overhanging shapes
    pub pad_x: Option<f64>,
    /// highest z reached (tiles)
    pub z_max: f64,
    /// lowest z (negative for pits)
    pub z_min: Option<f64>,
    pub sdf: Sdf,
    /// material index at a surface point
    pub mat: Sdf,
    pub mats: Vec<Mat>,
    pub outline: Option<f64>,
    /// extra per-pixel ramp noise amplitude (default 0.6)
    pub grain: Option<f64>,
}

// ---------------------------------------------------------------- primitives (all return distance)
pub fn sph(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, r: f64) -> f64 {
    math::hypot3(x - cx, y - cy, z - cz) - r
}

/// `box(...)` with the default rounding r = 0
pub fn box0(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, bx: f64, by: f64, bz: f64) -> f64 {
    box_(x, y, z, cx, cy, cz, bx, by, bz, 0.0)
}

pub fn box_(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, bx: f64, by: f64, bz: f64, r: f64) -> f64 {
    let qx = math::abs(x - cx) - bx + r;
    let qy = math::abs(y - cy) - by + r;
    let qz = math::abs(z - cz) - bz + r;
    math::hypot3(math::max(qx, 0.0), math::max(qy, 0.0), math::max(qz, 0.0)) + math::min(math::max_n(&[qx, qy, qz]), 0.0) - r
}

/// vertical cylinder centred at (cx,cy) spanning z0..z1
pub fn cyl_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, z0: f64, z1: f64, r: f64) -> f64 {
    let dr = math::hypot2(x - cx, y - cy) - r;
    let dz = math::max(z0 - z, z - z1);
    math::min(math::max(dr, dz), 0.0) + math::hypot2(math::max(dr, 0.0), math::max(dz, 0.0))
}

/// vertical cone: base radius r at z0, apex at z0+h
pub fn cone_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, z0: f64, h: f64, r: f64) -> f64 {
    let q = math::hypot2(x - cx, y - cy);
    let t = (z - z0) / h;
    if t < 0.0 {
        return math::max(z0 - z, q - r);
    }
    let rr = r * (1.0 - math::min(1.0, t));
    // approximate: scaled radial distance, conservative factor
    let s = h / math::hypot2(h, r);
    math::max_n(&[(q - rr) * s, z - (z0 + h), z0 - z])
}

pub fn capsule(x: f64, y: f64, z: f64, ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64, r: f64) -> f64 {
    let (px, py, pz, dx, dy, dz) = (x - ax, y - ay, z - az, bx - ax, by - ay, bz - az);
    let h = math::max(0.0, math::min(1.0, (px * dx + py * dy + pz * dz) / (dx * dx + dy * dy + dz * dz)));
    math::hypot3(px - dx * h, py - dy * h, pz - dz * h) - r
}

pub fn ellip(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, rx: f64, ry: f64, rz: f64) -> f64 {
    let k0 = math::hypot3((x - cx) / rx, (y - cy) / ry, (z - cz) / rz);
    let k1 = math::hypot3((x - cx) / (rx * rx), (y - cy) / (ry * ry), (z - cz) / (rz * rz));
    if k1 > 0.0 {
        (k0 * (k0 - 1.0)) / k1
    } else {
        -math::min_n(&[rx, ry, rz])
    }
}

pub fn torus_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, big_r: f64, r: f64) -> f64 {
    let q = math::hypot2(x - cx, y - cy) - big_r;
    math::hypot2(q, z - cz) - r
}

/// gable roof prism: ridge along x at y=cy, eaves at z0 spanning y in [cy-hy, cy+hy], ridge at z0+hz
pub fn roof_x(x: f64, y: f64, z: f64, x0: f64, x1: f64, cy: f64, hy: f64, z0: f64, hz: f64) -> f64 {
    let dx = math::max(x0 - x, x - x1);
    let dy = math::abs(y - cy);
    let slope = (dy / hy) * hz + (z - z0) - hz; // >0 above roof plane
    let n = math::hypot2(1.0, hz / hy);
    let d_roof = slope / n;
    math::max_n(&[dx, d_roof, z0 - z, dy - hy])
}

pub fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = math::max(k - math::abs(a - b), 0.0) / k;
    math::min(a, b) - h * h * k * 0.25
}

/// the end of both hashes: mix an int32 to [0, 1)
fn finish(n: i32) -> f64 {
    let n = imul(f64::from(n ^ ushr(f64::from(n), 13.0) as i32), 1274126177.0);
    f64::from(ushr(f64::from(n ^ ushr(f64::from(n), 16.0) as i32), 0.0)) / 4294967296.0
}

/// cheap 3D value noise in [0,1]
pub fn noise3(x: f64, y: f64, z: f64, seed: f64) -> f64 {
    let (xi, yi, zi) = (math::floor(x), math::floor(y), math::floor(z));
    let (fx, fy, fz) = (x - xi, y - yi, z - zi);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let h = |a: f64, b: f64, c: f64| finish(imul(a, 374761393.0) ^ imul(b, 668265263.0) ^ imul(c, 1442695041.0) ^ imul(seed, f64::from(0x27d4eb2d)));
    let l = |a: f64, b: f64, t: f64| a + (b - a) * t;
    l(
        l(l(h(xi, yi, zi), h(xi + 1.0, yi, zi), ux), l(h(xi, yi + 1.0, zi), h(xi + 1.0, yi + 1.0, zi), ux), uy),
        l(l(h(xi, yi, zi + 1.0), h(xi + 1.0, yi, zi + 1.0), ux), l(h(xi, yi + 1.0, zi + 1.0), h(xi + 1.0, yi + 1.0, zi + 1.0), ux), uy),
        uz,
    )
}

pub fn hash_n(a: f64, b: f64, s: f64) -> f64 {
    // (`a | 0` and the others: imul converts to int32 the same way)
    finish(imul(a, 374761393.0) ^ imul(b, 668265263.0) ^ imul(s, f64::from(0x27d4eb2d)))
}

/// `rgb(hex)` (the TS caches it; the value is the same)
pub fn rgb(hex: &str) -> [f64; 3] {
    hex_to_rgb(hex)
}

// ---------------------------------------------------------------- ray marcher

const SQ: f64 = math::SQRT1_2;

/// `m.mats[mi] || m.mats[0]`
fn mat_at(m: &Model, mi: f64) -> &Mat {
    if mi >= 0.0 && mi.fract() == 0.0 && (mi as usize) < m.mats.len() {
        &m.mats[mi as usize]
    } else {
        &m.mats[0]
    }
}

/// Render a model into a sprite. Sprite pivot = tile NW ground corner.
pub fn render_model(m: &Model, seed: f64, scale: f64) -> Sprite {
    let (fw, fh, pad) = (m.fw.unwrap_or(1.0), m.fh.unwrap_or(1.0), m.pad_x.unwrap_or(0.25));
    let z_min = m.z_min.unwrap_or(0.0);
    // sizes are worked out on the tile grid's px and then multiplied, so a finer bake has exactly
    // the same footprint and pivot; PX is how many texels a tile gets
    let px_t = TILE_PX * scale;
    let ox = math::round(pad * TILE_PX) * scale;
    let oy = (math::ceil(m.z_max * TILE_PX) + 1.0) * scale;
    let w = math::round((fw + 2.0 * pad) * TILE_PX) * scale;
    let ty = math::round(pad * TILE_PX) * scale;
    let top_rows = math::round((fh + 2.0 * pad) * TILE_PX) * scale;
    let h = math::max(oy + (math::ceil((fh - z_min) * TILE_PX) + 1.0) * scale, top_rows);
    let (wu, hu) = (w as usize, h as usize);
    let mut s = Sprite::new(wu, hu, ox, oy);
    s.ty = ty;
    s.scale = scale;
    let sdf = &*m.sdf;
    // top-down height map (for world-space shadows): straight down from above
    if m.z_max > 0.08 {
        for j in 0..top_rows as usize {
            for i in 0..wu {
                let gx = (i as f64 + 0.5 - ox) / px_t;
                let gy = (j as f64 + 0.5 - ty) / px_t;
                let mut z = m.z_max + 0.02;
                for _ in 0..48 {
                    let d = sdf(gx, gy, z);
                    if d < 0.004 {
                        if z > 0.03 {
                            s.top[(j * wu + i) * 2] = u8s(math::min(255.0, math::round(z * 40.0) + 1.0));
                            // and from the ground up: where the model starts over this point (a crown's underside, a flier's belly)
                            let mut zb = 0.0;
                            let mut n = 0;
                            while n < 48 && zb < z {
                                let db = sdf(gx, gy, zb);
                                if db < 0.004 {
                                    break;
                                }
                                zb += math::max(db, 0.006);
                                n += 1;
                            }
                            s.top[(j * wu + i) * 2 + 1] = u8s(math::min(254.0, math::floor(math::min(zb, z) * 40.0)));
                        }
                        break;
                    }
                    z -= math::max(d, 0.006);
                    if z < 0.02 {
                        break;
                    }
                }
            }
        }
    }
    let grain = m.grain.unwrap_or(0.6);
    // one ray through screen point (px, py) in sprite pixels
    let ray = |px: f64, py: f64| -> Option<(f64, f64)> {
        let sx = (px - ox) / px_t;
        let sy = (py - oy) / px_t;
        let mut z = m.z_max + 0.05;
        let mut y = sy + z;
        for _ in 0..90 {
            let d = sdf(sx, y, z);
            if d < 0.003 {
                return Some((y, z));
            }
            let st = math::max(d, 0.004) * SQ;
            z -= st;
            y -= st;
            if z < z_min - 0.02 {
                break;
            }
        }
        None
    };
    let shade_at = |s: &mut Sprite, i: usize, j: usize, sx: f64, y: f64, z: f64, mi: f64, nx: f64, ny: f64, nz: f64| {
        let mt = mat_at(m, mi);
        let ramp = mt.ramp;
        let top = ramp.len() as f64 - 1.0;
        // flat ramp step: up-facing a bit lighter, plus pixel grain; lighting does the shading
        let g = (hash_n(i as f64, j as f64, seed + mi * 31.0) - 0.5) * grain + (noise3(sx * 6.0, y * 6.0, z * 6.0, seed) - 0.5) * 0.8;
        let mut step = top * 0.55 + nz * 0.9 + g + mt.bias.unwrap_or(0.0);
        step = math::max(0.0, math::min(top, math::round(step)));
        s.set(i, j, rgb(ramp[step as usize]), nx, ny, nz, z, mt.emit, mt.id.unwrap_or(0.0));
    };
    let normal = |sx: f64, y: f64, z: f64| -> (f64, f64, f64) {
        let e = 0.006;
        let nx = sdf(sx + e, y, z) - sdf(sx - e, y, z);
        let ny = sdf(sx, y + e, z) - sdf(sx, y - e, z);
        let nz = sdf(sx, y, z + e) - sdf(sx, y, z - e);
        let nl = or1(math::hypot3(nx, ny, nz));
        (nx / nl, ny / nl, nz / nl)
    };
    // pass 1: one sample per pixel centre (coverage + material)
    let n_px = wu * hu;
    let mut cov = vec![0u8; n_px];
    let mut mat_i = vec![-1i16; n_px];
    let mut hit_y = vec![0f64; n_px]; // (Float32Array: stored through fround)
    let mut hit_z = vec![0f64; n_px];
    for j in 0..hu {
        for i in 0..wu {
            let Some((ry, rz)) = ray(i as f64 + 0.5, j as f64 + 0.5) else { continue };
            let k = j * wu + i;
            cov[k] = 1;
            hit_y[k] = fround(ry);
            hit_z[k] = fround(rz);
            mat_i[k] = to_i16((m.mat)((i as f64 + 0.5 - ox) / px_t, ry, rz));
        }
    }
    // pass 2: pixels on a silhouette or material edge are re-sampled 3x3 and kept only when a majority
    // of the 9 samples is covered; they take the dominant material and the normal at the samples' centroid
    const SS: usize = 3;
    let (wi, hi) = (wu as i64, hu as i64);
    let mut votes: Vec<(f64, u32)> = Vec::new();
    for j in 0..hu {
        for i in 0..wu {
            let k = j * wu + i;
            let mut edge = false;
            for (di, dj) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (ii, jj) = (i as i64 + di, j as i64 + dj);
                let out = ii < 0 || jj < 0 || ii >= wi || jj >= hi;
                let kk = if out { 0 } else { (jj * wi + ii) as usize };
                let c2 = if out { 0 } else { cov[kk] };
                if c2 != cov[k] || (c2 != 0 && mat_i[kk] != mat_i[k]) {
                    edge = true;
                    break;
                }
            }
            let sx = (i as f64 + 0.5 - ox) / px_t;
            if !edge {
                if cov[k] == 0 {
                    continue;
                }
                let (nx, ny, nz) = normal(sx, hit_y[k], hit_z[k]);
                shade_at(&mut s, i, j, sx, hit_y[k], hit_z[k], f64::from(mat_i[k]), nx, ny, nz);
                continue;
            }
            let (mut n, mut ax, mut zs, mut ys) = (0.0, 0.0, 0.0, 0.0);
            // each material's samples, in the order first seen (the first of equal counts wins); a
            // material is a key as in a JS Map: -0 is 0 and every NaN one
            votes.clear();
            for b in 0..SS {
                for a in 0..SS {
                    let px = i as f64 + (a as f64 + 0.5) / SS as f64;
                    let py = j as f64 + (b as f64 + 0.5) / SS as f64;
                    let Some((ry, rz)) = ray(px, py) else { continue };
                    let ssx = (px - ox) / px_t;
                    let mi = (m.mat)(ssx, ry, rz);
                    let mi = if mi == 0.0 { 0.0 } else if mi.is_nan() { f64::NAN } else { mi };
                    match votes.iter_mut().find(|(k, _)| k.to_bits() == mi.to_bits()) {
                        Some((_, v)) => *v += 1,
                        None => votes.push((mi, 1)),
                    }
                    ax += ssx;
                    zs += rz;
                    ys += ry;
                    n += 1.0;
                }
            }
            if n * 2.0 < (SS * SS) as f64 {
                continue;
            }
            let (mut best, mut bv) = (0.0, 0);
            for &(mi, v) in &votes {
                if v > bv {
                    bv = v;
                    best = mi;
                }
            }
            // normal at the centroid of the covered samples
            let (nx, ny, nz) = normal(ax / n, ys / n, zs / n);
            shade_at(&mut s, i, j, sx, ys / n, zs / n, best, nx, ny, nz);
        }
    }
    if let Some(o) = m.outline {
        if o != 0.0 && o < 0.5 {
            s.outline(o);
        }
    }
    s.mark_rim();
    s
}
