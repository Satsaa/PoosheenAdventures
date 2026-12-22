//! Randomness that does not depend on order. A stream is named by where it comes from
//! (`world.fork("rivers").at(x, y)`), so adding a draw in one place changes nothing anywhere else,
//! and work can run on any number of threads with the same result.

#[derive(Clone, Copy, Debug)]
pub struct Rng {
    key: u64,
    n: u64,
}

const fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Rng {
    pub const fn new(seed: u64) -> Self {
        Self {
            key: mix(seed ^ 0x9e37_79b9_7f4a_7c15),
            n: 0,
        }
    }

    /// The stream of a named part. Independent of how much was drawn from this one.
    pub fn fork(&self, name: &str) -> Self {
        let mut k = self.key;
        for b in name.bytes() {
            k = mix(k ^ u64::from(b)).wrapping_add(0x9e37_79b9_7f4a_7c15);
        }
        Self {
            key: mix(k ^ name.len() as u64),
            n: 0,
        }
    }

    /// The stream of a numbered part.
    pub const fn nth(&self, i: u64) -> Self {
        Self {
            key: mix(
                mix(self.key ^ 0x51_7c_c1_b7).wrapping_add(i.wrapping_mul(0x9e37_79b9_7f4a_7c15))
            ),
            n: 0,
        }
    }

    /// The stream of a place.
    pub const fn at(&self, x: i32, y: i32) -> Self {
        self.nth((x as u32 as u64) << 32 | y as u32 as u64)
    }

    pub const fn next_u64(&mut self) -> u64 {
        self.n = self.n.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(self.key.wrapping_add(self.n))
    }

    /// In 0..1.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn range(&mut self, from: f64, to: f64) -> f64 {
        from + (to - from) * self.unit()
    }

    /// In 0..n. `n` must not be 0.
    pub fn below(&mut self, n: usize) -> usize {
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    /// Mean 0, spread 1.
    pub fn normal(&mut self) -> f64 {
        let r = libm::sqrt(-2.0 * libm::log(1.0 - self.unit()));
        r * libm::cos(core::f64::consts::TAU * self.unit())
    }

    /// How many of something fall in an area where `mean` are expected: the way to turn a density into
    /// a count. A bigger world gets more on average, never a fixed number.
    pub fn poisson(&mut self, mean: f64) -> usize {
        if mean <= 0.0 {
            return 0;
        }
        if mean > 60.0 {
            return libm::round(self.normal() * libm::sqrt(mean) + mean).max(0.0) as usize;
        }
        let (floor, mut p, mut k) = (libm::exp(-mean), 1.0, 0);
        loop {
            p *= self.unit();
            if p <= floor {
                return k;
            }
            k += 1;
        }
    }

    /// An index by weight, or none when every weight is 0.
    pub fn weighted(&mut self, weights: impl IntoIterator<Item = f64> + Clone) -> Option<usize> {
        let total: f64 = weights.clone().into_iter().map(|w| w.max(0.0)).sum();
        if total.is_nan() || total <= 0.0 {
            return None;
        }
        let mut left = self.unit() * total;
        let mut last = None;
        for (i, w) in weights.into_iter().enumerate() {
            if w > 0.0 {
                last = Some(i);
                if left < w {
                    return last;
                }
                left -= w;
            }
        }
        last
    }

    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> Option<&'a T> {
        if of.is_empty() {
            None
        } else {
            Some(&of[self.below(of.len())])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forks_ignore_draws() {
        let a = Rng::new(7);
        let mut b = a;
        b.next_u64();
        assert_eq!(a.fork("x").next_u64(), b.fork("x").next_u64());
        assert_ne!(a.fork("x").next_u64(), a.fork("y").next_u64());
        assert_ne!(a.at(1, 2).next_u64(), a.at(2, 1).next_u64());
    }

    #[test]
    fn counts_follow_density() {
        for mean in [0.4, 5.0, 200.0] {
            let root = Rng::new(3);
            let sum: usize = (0..4000).map(|i| root.nth(i).poisson(mean)).sum();
            assert!((sum as f64 / 4000.0 - mean).abs() < mean * 0.06 + 0.02);
        }
    }

    #[test]
    fn weights_skip_zero() {
        let mut r = Rng::new(1);
        for _ in 0..500 {
            assert_eq!(r.weighted([0.0, 2.0, 0.0]), Some(1));
        }
        assert_eq!(r.weighted([0.0, 0.0]), None);
    }
}
