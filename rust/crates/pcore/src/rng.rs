//! Port of `demo/src/core/rng.ts`.
//! Deterministic RNG. Child seeds are derived from parent seed + id, so any subtree can be
//! regenerated lazily and independently.
//!
//! Seeds and hashes are `u32`, and the 32-bit arithmetic wraps (`Math.imul` is `wrapping_mul`).

/// FNV offset basis: the default `h` of `hashStr`.
pub const HASH_START: u32 = 2166136261;

/// `hashStr(s)`: over the UTF-16 code units of `s`, as `charCodeAt` reads them.
pub fn hash_str(s: &str) -> u32 {
    hash_str_from(s, HASH_START)
}

/// `hashStr(s, h)`.
pub fn hash_str_from(s: &str, h: u32) -> u32 {
    let mut h = s.encode_utf16().fold(h, |h, c| (h ^ u32::from(c)).wrapping_mul(16777619));
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1e995);
    h ^ (h >> 15)
}

/// `childSeed(parent, id)`.
pub fn child_seed(parent: u32, id: &str) -> u32 {
    hash_str_from(id, parent ^ 0x9e3779b9)
}

/// What mulberry32 adds to its state on every draw.
const STEP: u64 = 0x6d2b79f5;

/// mulberry32 over the low 32 bits of `s`. The TS state is a JS number that grows by `STEP` on
/// every draw and is never wrapped, and dumps write it as it is; so `s` does not wrap either.
#[derive(Clone, Debug)]
pub struct Rng {
    s: u64,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self { s: u64::from(if seed == 0 { 1 } else { seed }) }
    }
    /// the state (`this.s`), as a dump of the object writes it
    pub fn state(&self) -> f64 {
        self.s as f64
    }
    /// float in [0,1) — mulberry32 (named as in the TS; not an iterator)
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.s += STEP;
        let mut t = self.s as u32;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
    /// `int(n)`: an integer in `0..n` (0 when `n` is 0).
    pub fn int(&mut self, n: usize) -> usize {
        // the product is not negative, so the cast is the TS's `Math.floor`
        (self.next() * n as f64) as usize
    }
    /// `range(a, b)`: an integer in `a..=b`.
    pub fn range(&mut self, a: i32, b: i32) -> i32 {
        // (`Math.floor`: an empty range, `b < a`, gives values below `a`, as in the TS)
        a + jsnum::math::floor(self.next() * f64::from(b - a + 1)) as i32
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.next() < p
    }
    /// `pick(xs)`; `None` where the TS gets `undefined` (an empty list; it still draws).
    pub fn pick_opt<'a, A>(&mut self, xs: &'a [A]) -> Option<&'a A> {
        let i = self.int(xs.len());
        xs.get(i)
    }
    /// `pick(xs)` on a list the caller knows is not empty.
    pub fn pick<'a, A>(&mut self, xs: &'a [A]) -> &'a A {
        self.pick_opt(xs).expect("Rng::pick on an empty list")
    }
    /// `weighted(xs, w)`; `None` where the TS gets `undefined` (an empty list).
    pub fn weighted_opt<'a, A>(&mut self, xs: &'a [A], mut w: impl FnMut(&A) -> f64) -> Option<&'a A> {
        // (`Math.max(0, w)`: a NaN weight counts as NaN, as in the TS)
        let weight = |x: f64| jsnum::math::max(0.0, x);
        let total = xs.iter().fold(0.0, |t, x| t + weight(w(x)));
        let mut r = self.next() * total;
        for x in xs {
            r -= weight(w(x));
            if r <= 0.0 {
                return Some(x);
            }
        }
        xs.last()
    }
    /// `weighted(xs, w)` on a list the caller knows is not empty.
    pub fn weighted<'a, A>(&mut self, xs: &'a [A], w: impl FnMut(&A) -> f64) -> &'a A {
        self.weighted_opt(xs, w).expect("Rng::weighted on an empty list")
    }
    /// A shuffled copy (Fisher-Yates from the back).
    pub fn shuffle<A: Clone>(&mut self, xs: &[A]) -> Vec<A> {
        let mut a = xs.to_vec();
        for i in (1..a.len()).rev() {
            let j = self.int(i + 1);
            a.swap(i, j);
        }
        a
    }
}

/// Smooth 2D value noise in [0,1], deterministic per seed.
pub fn value_noise(seed: u32, x: f64, y: f64) -> f64 {
    let xi = jsnum::math::floor(x);
    let yi = jsnum::math::floor(y);
    let fx = x - xi;
    let fy = y - yi;
    // lattice coordinates wrap to 32 bits, as `Math.imul` reads them
    let (ix, iy) = (jsnum::conv::to_i32(xi) as u32, jsnum::conv::to_i32(yi) as u32);
    let h = |ix: u32, iy: u32| {
        let mut n = ix.wrapping_mul(374761393) ^ iy.wrapping_mul(668265263) ^ seed;
        n = (n ^ (n >> 13)).wrapping_mul(1274126177);
        f64::from(n ^ (n >> 16)) / 4294967296.0
    };
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = h(ix, iy);
    let b = h(ix.wrapping_add(1), iy);
    let c = h(ix, iy.wrapping_add(1));
    let d = h(ix.wrapping_add(1), iy.wrapping_add(1));
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}

#[cfg(test)]
mod tests {
    use super::*;

    // expected values from the TS (`demo/src/core/rng.ts`) under Node
    #[test]
    fn same_as_the_ts() {
        assert_eq!(hash_str("seed0"), 1821139102);
        assert_eq!(hash_str_from("é😀", 12345), 1177050125);
        let mut r = Rng::new(hash_str("seed0"));
        assert_eq!([r.next(), r.next(), r.next()], [0.20420410251244903, 0.17982096155174077, 0.4841516443993896]);
        assert_eq!(r.state(), 7315836541.0);
        assert_eq!(Rng::new(0).state(), 1.0);
        assert_eq!(value_noise(3000000000, 1e10 + 0.25, -3e9 - 1.5), 0.48371214764847537);
        assert_eq!(value_noise(7, 2.5, -0.75), 0.5760591363614367);
    }
}
