//! What the stand-in ground is roughened with.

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
