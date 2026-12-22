//! Smooth random fields. Only additions and products of `f32`, so every machine gets the same.

use crate::par;
use core_::Rng;

#[derive(Clone, Copy)]
pub struct Noise {
    seed: u32,
}

pub const fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

impl Noise {
    pub fn new(mut rng: Rng) -> Self {
        Self {
            seed: rng.next_u64() as u32,
        }
    }

    /// Between 0 and 1, features about one unit apart.
    pub fn at(self, x: f32, y: f32) -> f32 {
        let (fx, fy) = (x.floor(), y.floor());
        let (ix, iy, tx, ty) = (fx as i32, fy as i32, x - fx, y - fy);
        let ease = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (u, v) = (ease(tx), ease(ty));
        // Slopes at the corners: smoother and less tied to the lattice than values.
        let slope = |cx: i32, cy: i32, dx: f32, dy: f32| {
            let h = hash(cx, cy, self.seed);
            let a = (h & 0xffff) as f32 / 32768.0 - 1.0;
            let b = (h >> 16) as f32 / 32768.0 - 1.0;
            a * dx + b * dy
        };
        let top = slope(ix, iy, tx, ty) * (1.0 - u) + slope(ix + 1, iy, tx - 1.0, ty) * u;
        let low = slope(ix, iy + 1, tx, ty - 1.0) * (1.0 - u)
            + slope(ix + 1, iy + 1, tx - 1.0, ty - 1.0) * u;
        (0.5 + 0.95 * (top * (1.0 - v) + low * v)).clamp(0.0, 1.0)
    }

    /// Several sizes of features on top of each other, each half as strong as the one before.
    pub fn fbm(self, x: f32, y: f32, octaves: u32) -> f32 {
        let (mut sum, mut total, mut amp, mut f) = (0.0, 0.0, 1.0, 1.0);
        for o in 0..octaves {
            let layer = Self {
                seed: self.seed.wrapping_add(o.wrapping_mul(0x6d2b_79f5)),
            };
            sum += amp * layer.at(x * f + 17.3 * o as f32, y * f - 9.1 * o as f32);
            total += amp;
            amp *= 0.5;
            f *= 2.0;
        }
        sum / total
    }
}

/// A smooth field sampled every `pitch` tiles, sample (i, j) at tile corner (i, j) * pitch.
#[derive(Clone)]
pub struct Field {
    pub pitch: i32,
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

impl Field {
    pub fn new(
        w: i32,
        h: i32,
        pitch: i32,
        f: impl Fn(usize, f32, f32) -> f32 + Sync + Send,
    ) -> Self {
        let (cw, ch) = ((w / pitch + 2) as usize, (h / pitch + 2) as usize);
        let mut data = vec![0.0; cw * ch];
        par::chunks(&mut data, cw, |j, row| {
            for (i, v) in row.iter_mut().enumerate() {
                *v = f(
                    j * cw + i,
                    (i as i32 * pitch) as f32,
                    (j as i32 * pitch) as f32,
                );
            }
        });
        Self {
            pitch,
            w: cw,
            h: ch,
            data,
        }
    }

    /// Nothing, in place of a field that has served its purpose: the large ones are a burden.
    pub fn spent() -> Self {
        Self {
            pitch: 1,
            w: 2,
            h: 2,
            data: vec![0.0; 4],
        }
    }

    /// The same places with other values.
    pub fn like(&self, f: impl Fn(usize, f32, f32) -> f32 + Sync + Send) -> Self {
        Self::new(
            (self.w as i32 - 2) * self.pitch,
            (self.h as i32 - 2) * self.pitch,
            self.pitch,
            f,
        )
    }

    pub fn at(&self, x: f32, y: f32) -> f32 {
        let p = self.pitch as f32;
        let gx = (x / p).clamp(0.0, (self.w - 1) as f32 - 0.001);
        let gy = (y / p).clamp(0.0, (self.h - 1) as f32 - 0.001);
        let (i, j) = (gx as usize, gy as usize);
        let (u, v) = (gx - i as f32, gy - j as f32);
        let k = j * self.w + i;
        let d = &self.data;
        (d[k] * (1.0 - u) + d[k + 1] * u) * (1.0 - v)
            + (d[k + self.w] * (1.0 - u) + d[k + self.w + 1] * u) * v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_centred_and_spread() {
        let n = Noise::new(Rng::new(1));
        let v: Vec<f32> = (0..10_000)
            .map(|i| n.fbm((i % 100) as f32 * 0.37, (i / 100) as f32 * 0.41, 3))
            .collect();
        let mean = v.iter().sum::<f32>() / 1e4;
        let spread = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / 1e4).sqrt();
        assert!(
            (mean - 0.5).abs() < 0.03 && (0.08..0.2).contains(&spread),
            "{mean} {spread}"
        );
    }

    #[test]
    fn fields_interpolate() {
        let f = Field::new(40, 40, 4, |_, x, y| x + 2.0 * y);
        assert!((f.at(13.0, 7.0) - 27.0).abs() < 1e-3);
    }
}
