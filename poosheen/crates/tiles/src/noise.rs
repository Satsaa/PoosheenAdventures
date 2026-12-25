//! Hashes and noise over a grid that wraps, so whatever is built on them repeats without a seam.

pub const fn hash(a: i32, b: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9e37_79b9;
    h = (h ^ a as u32).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = (h ^ b as u32).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x27d4_eb2f);
    h ^ (h >> 15)
}

/// The `n`th number in 0..1 drawn from a hash.
pub fn unit(h: u32, n: u32) -> f32 {
    (hash(h as i32, n as i32, 0x51_7c_c1) >> 8) as f32 / (1u32 << 24) as f32
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// How many cells of about `size` fit in `period`.
pub fn cells(period: f32, size: f32) -> i32 {
    ((period / size.max(0.01)).round() as i32).max(1)
}

/// Value noise in 0..1, repeating every `period`.
pub fn noise(u: f32, v: f32, size: f32, period: [f32; 2], seed: u32) -> f32 {
    let n = [cells(period[0], size), cells(period[1], size)];
    let at = [u * n[0] as f32 / period[0], v * n[1] as f32 / period[1]];
    between(at, |i, j| {
        hash(i.rem_euclid(n[0]), j.rem_euclid(n[1]), seed)
    })
}

/// Value noise at a place on a grid, whose points have these hashes.
pub fn between([x, y]: [f32; 2], of: impl Fn(i32, i32) -> u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (ease(x - i), ease(y - j));
    let at = |a: i32, b: i32| unit(of(i as i32 + a, j as i32 + b), 0);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    top + (low - top) * fy
}

/// The same along a line, in -1..1.
pub fn wave(u: f32, size: f32, period: f32, seed: u32) -> f32 {
    noise(u, 0.5, size, [period, 1.0], seed) * 2.0 - 1.0
}

/// Hashes keys fast and the same everywhere. Nobody chooses keys to do harm.
#[derive(Default, Clone, Copy)]
pub struct Quick(u64);

impl core::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut b = [0; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(b));
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u64(v.into());
    }
    fn write_u16(&mut self, v: u16) {
        self.write_u64(v.into());
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v.into());
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub type Quickly = core::hash::BuildHasherDefault<Quick>;
