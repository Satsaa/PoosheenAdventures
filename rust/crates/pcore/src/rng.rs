//! Port of `demo/src/core/rng.ts`.
//! Deterministic RNG. Child seeds are derived from parent seed + id, so any subtree can be
//! regenerated lazily and independently (same idea will carry over to the Rust crate).
//!
//! Seeds and hashes are JS numbers (`f64`), as in the TS: the 32-bit operations go through the
//! `jsnum` conversions exactly where JS applies ToInt32/ToUint32.

use jsnum::conv::{imul, or, to_u32, ushr, xor};
use jsnum::math;

/// FNV offset basis: the default `h` of `hashStr`.
pub const HASH_START: f64 = 2166136261.0;

/// `hashStr(s)`: over the UTF-16 code units of `s`, as `charCodeAt` reads them.
pub fn hash_str(s: &str) -> f64 {
    hash_str_from(s, HASH_START)
}

/// `hashStr(s, h)`.
pub fn hash_str_from(s: &str, h: f64) -> f64 {
    let mut h = h;
    for c in s.encode_utf16() {
        h = xor(h, c as f64) as f64;
        h = imul(h, 16777619.0) as f64;
    }
    h = xor(h, ushr(h, 13.0) as f64) as f64;
    h = imul(h, 0x5bd1e995 as f64) as f64;
    to_u32(xor(h, ushr(h, 15.0) as f64) as f64) as f64
}

/// `childSeed(parent, id)`.
pub fn child_seed(parent: f64, id: &str) -> f64 {
    hash_str_from(id, xor(parent, 0x9e3779b9u32 as f64) as f64)
}

/// mulberry32. `s` is a JS number that grows by `0x6d2b79f5` on every draw without wrapping, as in
/// the TS (`this.s += 0x6d2b79f5`); only the reads of it are taken modulo 2^32.
#[derive(Clone, Debug)]
pub struct Rng {
    s: f64,
}

impl Rng {
    pub fn new(seed: f64) -> Self {
        let s = to_u32(seed) as f64;
        Self { s: if s == 0.0 { 1.0 } else { s } }
    }
    /// the state (`this.s`), as a dump of the object writes it
    pub fn state(&self) -> f64 {
        self.s
    }
    /// float in [0,1) — mulberry32 (named as in the TS; not an iterator)
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.s += 0x6d2b79f5u32 as f64;
        let mut t = self.s;
        t = imul(xor(t, ushr(t, 15.0) as f64) as f64, or(t, 1.0) as f64) as f64;
        t = xor(t, t + imul(xor(t, ushr(t, 7.0) as f64) as f64, or(t, 61.0) as f64) as f64) as f64;
        to_u32(xor(t, ushr(t, 14.0) as f64) as f64) as f64 / 4294967296.0
    }
    pub fn int(&mut self, n: f64) -> f64 {
        math::floor(self.next() * n)
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + self.int(b - a + 1.0)
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.next() < p
    }
    /// `pick(xs)`; `None` where the TS gets `undefined` (an empty list; it still draws).
    pub fn pick_opt<'a, A>(&mut self, xs: &'a [A]) -> Option<&'a A> {
        let i = self.int(xs.len() as f64);
        xs.get(i as usize)
    }
    /// `pick(xs)` on a list the caller knows is not empty.
    pub fn pick<'a, A>(&mut self, xs: &'a [A]) -> &'a A {
        self.pick_opt(xs).expect("Rng::pick on an empty list")
    }
    /// `weighted(xs, w)`; `None` where the TS gets `undefined` (an empty list).
    pub fn weighted_opt<'a, A>(&mut self, xs: &'a [A], mut w: impl FnMut(&A) -> f64) -> Option<&'a A> {
        let mut total = 0.0;
        for x in xs {
            total += math::max(0.0, w(x));
        }
        let mut r = self.next() * total;
        for x in xs {
            r -= math::max(0.0, w(x));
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
    pub fn shuffle<A: Clone>(&mut self, xs: &[A]) -> Vec<A> {
        let mut a = xs.to_vec();
        let mut i = a.len() as isize - 1;
        while i > 0 {
            let j = self.int((i + 1) as f64) as usize;
            a.swap(i as usize, j);
            i -= 1;
        }
        a
    }
}

/// Smooth 2D value noise in [0,1], deterministic per seed.
pub fn value_noise(seed: f64, x: f64, y: f64) -> f64 {
    let xi = math::floor(x);
    let yi = math::floor(y);
    let fx = x - xi;
    let fy = y - yi;
    let h = |ix: f64, iy: f64| {
        let mut n = xor(xor(imul(ix, 374761393.0) as f64, imul(iy, 668265263.0) as f64) as f64, seed) as f64;
        n = imul(xor(n, ushr(n, 13.0) as f64) as f64, 1274126177.0) as f64;
        to_u32(xor(n, ushr(n, 16.0) as f64) as f64) as f64 / 4294967296.0
    };
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = h(xi, yi);
    let b = h(xi + 1.0, yi);
    let c = h(xi, yi + 1.0);
    let d = h(xi + 1.0, yi + 1.0);
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}
