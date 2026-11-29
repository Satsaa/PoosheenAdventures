//! Port of `demo/src/render/bake/sdf.ts` (the ray marcher; the SDF toolkit it renders, materials,
//! `Model` and the primitives, is the `model` crate).
//!
//! A software ray marcher that renders a Model into a Sprite (albedo / normal / height / emissive)
//! from the fixed cabinet camera described in ./sheet.rs.
//! Units: tiles. Tile footprint = [0,1] x [0,1] in (x east, y south), z up.

use std::f64::consts::FRAC_1_SQRT_2;
use crate::sheet::{hex_to_rgb, or1, Sprite, TILE_PX};
use model::{hash_n, noise3, Mat, Model};

/// `rgb(hex)` (the TS caches it; the value is the same)
pub fn rgb(hex: &str) -> [f64; 3] {
    hex_to_rgb(hex)
}

// ---------------------------------------------------------------- ray marcher

const SQ: f64 = FRAC_1_SQRT_2;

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
    let ox = (pad * TILE_PX + 0.5).floor() * scale;
    let oy = ((m.z_max * TILE_PX).ceil() + 1.0) * scale;
    let w = ((fw + 2.0 * pad) * TILE_PX + 0.5).floor() * scale;
    let ty = (pad * TILE_PX + 0.5).floor() * scale;
    let top_rows = ((fh + 2.0 * pad) * TILE_PX + 0.5).floor() * scale;
    let h = (oy + (((fh - z_min) * TILE_PX).ceil() + 1.0) * scale).max(top_rows);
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
                            s.top[(j * wu + i) * 2] = ((z * 40.0 + 0.5).floor() + 1.0).min(255.0) as u8;
                            // and from the ground up: where the model starts over this point (a crown's underside, a flier's belly)
                            let mut zb = 0.0;
                            let mut n = 0;
                            while n < 48 && zb < z {
                                let db = sdf(gx, gy, zb);
                                if db < 0.004 {
                                    break;
                                }
                                zb += db.max(0.006);
                                n += 1;
                            }
                            s.top[(j * wu + i) * 2 + 1] = (zb.min(z) * 40.0).floor().min(254.0) as u8;
                        }
                        break;
                    }
                    z -= d.max(0.006);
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
            let st = d.max(0.004) * SQ;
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
        step = top.min((step + 0.5).floor()).max(0.0);
        s.set(i, j, rgb(ramp[step as usize]), nx, ny, nz, z, mt.emit, mt.id.unwrap_or(0.0));
    };
    let normal = |sx: f64, y: f64, z: f64| -> (f64, f64, f64) {
        let e = 0.006;
        let nx = sdf(sx + e, y, z) - sdf(sx - e, y, z);
        let ny = sdf(sx, y + e, z) - sdf(sx, y - e, z);
        let nz = sdf(sx, y, z + e) - sdf(sx, y, z - e);
        let nl = or1(libm::hypot(libm::hypot(nx, ny), nz));
        (nx / nl, ny / nl, nz / nl)
    };
    // pass 1: one sample per pixel centre (coverage + material)
    let n_px = wu * hu;
    let mut cov = vec![0u8; n_px];
    let mut mat_i = vec![-1i16; n_px];
    let mut hit_y = vec![0f64; n_px]; // (kept at f32 precision)
    let mut hit_z = vec![0f64; n_px];
    for j in 0..hu {
        for i in 0..wu {
            let Some((ry, rz)) = ray(i as f64 + 0.5, j as f64 + 0.5) else { continue };
            let k = j * wu + i;
            cov[k] = 1;
            hit_y[k] = f64::from(ry as f32);
            hit_z[k] = f64::from(rz as f32);
            mat_i[k] = (m.mat)((i as f64 + 0.5 - ox) / px_t, ry, rz) as i16;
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
    s.mark_rim();
    s
}
