//! A very small maker of pictures from solid shapes, enough to try light and sorting on.

use art::sheet::Cover;
use art::{Bitmap, Texel};
use core_::Point;

#[derive(Clone, Copy)]
pub enum Form {
    /// Middle and half sizes.
    Egg([f32; 3], [f32; 3]),
    /// Middle of its base, height, radius at base and top.
    Cone([f32; 3], f32, f32, f32),
    /// Two corners.
    Block([f32; 3], [f32; 3]),
    /// A roof with its ridge from west to east: west, east, middle row, half depth, eaves, ridge height.
    Roof([f32; 6]),
}

#[derive(Clone, Copy)]
pub struct Solid {
    pub form: Form,
    pub ramp: u8,
    /// 0 to 1, 0.5 the ramp's middle.
    pub tone: f32,
    /// Strength of small bumps, and their size.
    pub rough: (f32, f32),
    pub shine: f32,
    pub polish: f32,
    pub glow: f32,
}

pub const fn solid(form: Form, ramp: u8) -> Solid {
    Solid {
        form,
        ramp,
        tone: 0.5,
        rough: (0.0, 1.0),
        shine: 0.0,
        polish: 0.3,
        glow: 0.0,
    }
}

/// Smooth noise in -1..1.
pub fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let at = |x: i32, y: i32| {
        let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
            ^ (y as u32).wrapping_mul(0x85eb_ca77)
            ^ seed.wrapping_mul(0xc2b2_ae3d);
        h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
        (h ^ h >> 15) as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - fx), ease(y - fy));
    let top = at(ix, iy) * (1.0 - u) + at(ix + 1, iy) * u;
    let low = at(ix, iy + 1) * (1.0 - u) + at(ix + 1, iy + 1) * u;
    top * (1.0 - v) + low * v
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|c| c / l)
}

pub fn pack(n: [f32; 3]) -> [u8; 3] {
    unit(n).map(|c| (c * 127.0 + 128.0).round() as u8)
}

/// Where the line of sight through picture spot (x, s) first meets the shape: height and normal.
/// Along that line south grows with height: y = s + z.
fn hit(form: &Form, x: f32, s: f32) -> Option<(f32, [f32; 3])> {
    match *form {
        Form::Egg(c, r) => {
            let dx = (x - c[0]) / r[0];
            let (a, b) = (1.0 / (r[1] * r[1]), 1.0 / (r[2] * r[2]));
            let q = s - c[1];
            let (qa, qb) = (a + b, 2.0 * (q * a - c[2] * b));
            let qc = q * q * a + c[2] * c[2] * b + dx * dx - 1.0;
            let d = qb * qb - 4.0 * qa * qc;
            if d < 0.0 {
                return None;
            }
            let z = (-qb + d.sqrt()) / (2.0 * qa);
            let n = [dx / r[0], (s + z - c[1]) * a, (z - c[2]) * b];
            (z >= 0.0).then_some((z, n))
        }
        Form::Cone(c, h, r0, r1) => {
            let (top, dx) = (c[2] + h, x - c[0]);
            let y = s + top - c[1];
            if dx * dx + y * y <= r1 * r1 {
                return Some((top, [0.0, 0.0, 1.0]));
            }
            let k = (r1 - r0) / h;
            // (x)² + (s + z - cy)² = (r0 + k (z - cz))²
            let (q, m) = (s - c[1], r0 - k * c[2]);
            let (qa, qb) = (1.0 - k * k, 2.0 * (q - k * m));
            let qc = dx * dx + q * q - m * m;
            let d = qb * qb - 4.0 * qa * qc;
            if d < 0.0 {
                return None;
            }
            let z = (-qb + d.sqrt()) / (2.0 * qa);
            (z >= c[2] && z <= top).then(|| (z, [dx, s + z - c[1], -k * (r0 + k * (z - c[2]))]))
        }
        Form::Block(a, b) => {
            if x < a[0] || x > b[0] {
                return None;
            }
            let y = s + b[2];
            if y >= a[1] && y <= b[1] {
                return Some((b[2], [0.0, 0.0, 1.0]));
            }
            let z = b[1] - s;
            (z >= a[2] && z <= b[2]).then_some((z, [0.0, 1.0, 0.0]))
        }
        Form::Roof([x0, x1, mid, half, eaves, ridge]) => {
            if x < x0 || x > x1 {
                return None;
            }
            let k = (ridge - eaves) / half;
            // South side: z = ridge - k (y - mid) with y = s + z; the north side likewise with the other sign.
            let south = (ridge - k * (s - mid)) / (1.0 + k);
            let y = s + south - mid;
            if (0.0..=half).contains(&y) {
                return Some((south, [0.0, k, 1.0]));
            }
            let north = (ridge + k * (s - mid)) / (1.0 - k).max(0.05);
            let y = s + north - mid;
            (-half..0.0).contains(&y).then_some((north, [0.0, -k, 1.0]))
        }
    }
}

/// `w` by `h` pixels with the origin at `pivot`. Later shapes win where equal.
pub fn bake(solids: &[Solid], w: u16, h: u16, pivot: Point, seed: u32) -> Bitmap {
    let mut out = Bitmap::new(w, h, pivot);
    let wide = usize::from(w);
    let mut depth = vec![f32::NEG_INFINITY; wide * usize::from(h)];
    for i in 0..depth.len() {
        let (px, py) = ((i % wide) as i32, (i / wide) as i32);
        let (x, s) = ((px - pivot.x) as f32 + 0.5, (py - pivot.y) as f32 + 0.5);
        for (k, o) in solids.iter().enumerate() {
            let Some((z, n)) = hit(&o.form, x, s) else {
                continue;
            };
            if z < depth[i] {
                continue;
            }
            depth[i] = z;
            let mut n = unit(n);
            let mut tone = o.tone;
            if o.rough.0 > 0.0 {
                let (u, v) = (x / o.rough.1, (s + z * 0.4) / o.rough.1);
                let own = seed + k as u32 * 7;
                n[0] += noise(u, v, own) * o.rough.0;
                n[1] += noise(u, v, own + 1) * o.rough.0;
                n[2] += noise(u, v, own + 2) * o.rough.0 * 0.5;
                tone += noise(u, v, own + 3) * o.rough.0 * 0.22;
            }
            out.texels[i] = Texel {
                ramp: [o.ramp, 0],
                tone: (tone * 255.0).clamp(0.0, 255.0) as u8,
                cover: Cover::Full,
                normal: pack(n),
                height: z.clamp(0.0, 255.0) as u8,
                shine: (o.shine * 255.0) as u8,
                polish: (o.polish * 255.0) as u8,
                glow: (o.glow * 255.0) as u8,
                spare: 0,
            };
        }
    }
    // Lines: along the outline, and where one part stands well in front of another.
    let lines: Vec<usize> = (0..depth.len())
        .filter(|&i| {
            let (x, y) = ((i % wide) as i32, (i / wide) as i32);
            depth[i].is_finite()
                && out.texels[i].glow == 0
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (x, y) = (x + dx, y + dy);
                    let inside = x >= 0 && y >= 0 && x < i32::from(w) && y < i32::from(h);
                    let next = if inside {
                        depth[y as usize * wide + x as usize]
                    } else {
                        f32::NEG_INFINITY
                    };
                    !next.is_finite() || next - depth[i] > 7.0
                })
        })
        .collect();
    for i in lines {
        out.texels[i].cover = Cover::Line;
    }
    out
}
