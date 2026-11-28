//! JavaScript `Math.*`, bit for bit as V8 12.4.254.21 (Node 22) computes it.
//!
//! The transcendental functions are statement-for-statement ports of V8's `src/base/ieee754.cc`
//! (fdlibm-derived; <https://github.com/v8/v8/blob/12.4.254.21/src/base/ieee754.cc>, identical to
//! Node v22's `deps/v8/src/base/ieee754.cc`). Node's V8 is built without
//! `V8_USE_LIBM_TRIG_FUNCTIONS` (there is no `--use-libm-trig-functions` flag in `node
//! --v8-options`), so `sin`/`cos` are the fdlibm ones too. Never call Rust's `f64::sin` & co.:
//! they go to the platform libm and differ in the last bit.
//!
//! `hypot` is V8's Torque builtin `MathHypot` (`src/builtins/math.tq`), `round` is CSA
//! `Float64Round` (`src/codegen/code-stub-assembler.cc`), which TurboFan's `NumberRound` lowering
//! reproduces.

// The fdlibm ports keep fdlibm's constants as written (with their hex values in comments) and its
// NaN-producing `x - x`; clippy's suggestions would change the source the port is checked against.
#[allow(clippy::approx_constant, clippy::eq_op)]
mod exp_log;
#[allow(clippy::approx_constant, clippy::eq_op)]
mod hyperbolic;
#[allow(clippy::approx_constant, clippy::eq_op)]
mod inv_trig;
#[allow(clippy::approx_constant, clippy::eq_op)]
mod pow;
#[allow(clippy::approx_constant, clippy::eq_op)]
mod trig;
mod words;

// Native builds (the CLI, checked against Node) use the fdlibm ports. In the browser the TS page uses
// the browser's own `Math`, whose transcendental functions are implementation-defined: Chromium's
// sin/cos come from libm and differ from Node's in the last bit (cos(55°)), and Firefox and Safari
// have their own. So the wasm build calls the host's `Math` for these, which makes the Rust page
// match the TS page bit for bit in whichever browser runs both.
#[cfg(not(target_arch = "wasm32"))]
pub use exp_log::{exp, expm1, log, log10, log1p, log2};
#[cfg(not(target_arch = "wasm32"))]
pub use hyperbolic::{cosh, sinh, tanh};
#[cfg(not(target_arch = "wasm32"))]
pub use inv_trig::{acos, acosh, asin, asinh, atan, atan2, atanh};
#[cfg(not(target_arch = "wasm32"))]
pub use pow::{cbrt, pow};
#[cfg(not(target_arch = "wasm32"))]
pub use trig::{cos, sin, tan};
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
pub use host::*;
/// The fdlibm ports (Node's results) in every build, for tests and the fuzz.
pub mod fdlibm {
    pub use super::exp_log::{exp, expm1, log, log10, log1p, log2};
    pub use super::hyperbolic::{cosh, sinh, tanh};
    pub use super::inv_trig::{acos, acosh, asin, asinh, atan, atan2, atanh};
    pub use super::pow::{cbrt, pow};
    pub use super::trig::{cos, sin, tan};
}

/// `Math.PI`.
pub const PI: f64 = std::f64::consts::PI;
/// `Math.E`.
pub const E: f64 = std::f64::consts::E;
/// `Math.LN2`.
pub const LN2: f64 = std::f64::consts::LN_2;
/// `Math.LN10`.
pub const LN10: f64 = std::f64::consts::LN_10;
/// `Math.LOG2E`.
pub const LOG2E: f64 = std::f64::consts::LOG2_E;
/// `Math.LOG10E`.
pub const LOG10E: f64 = std::f64::consts::LOG10_E;
/// `Math.SQRT2`.
pub const SQRT2: f64 = std::f64::consts::SQRT_2;
/// `Math.SQRT1_2`.
pub const SQRT1_2: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// `Math.abs`.
#[inline]
pub fn abs(x: f64) -> f64 {
    x.abs()
}

/// `Math.floor` (exact; IEEE `roundTowardNegative`).
#[inline]
pub fn floor(x: f64) -> f64 {
    x.floor()
}

/// `Math.ceil` (exact; `ceil(-0.5)` is `-0`).
#[inline]
pub fn ceil(x: f64) -> f64 {
    x.ceil()
}

/// `Math.trunc`.
#[inline]
pub fn trunc(x: f64) -> f64 {
    x.trunc()
}

/// `Math.sqrt` (correctly rounded, as IEEE requires and V8's `sqrtsd` does).
#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// `Math.fround`: round to the nearest `f32` (ties to even), back to `f64`.
#[inline]
pub fn fround(x: f64) -> f64 {
    x as f32 as f64
}

/// `Math.round`, as V8's CSA `Float64Round`: `c = ceil(x); c - 0.5 <= x ? c : c - 1`.
///
/// So `round(-2.5) == -2`, `round(2.5) == 3`, `round(-0.4) == -0`, `round(-0.0) == -0`,
/// `round(0.49999999999999994) == 0`, NaN stays NaN.
#[inline]
pub fn round(x: f64) -> f64 {
    let c = x.ceil();
    if c - 0.5 <= x {
        c
    } else {
        c - 1.0
    }
}

/// `Math.sign`: 1, -1, or the argument itself for ±0 and NaN.
#[inline]
pub fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `Math.max(a, b)`: NaN if either is NaN; `+0` beats `-0`.
#[inline]
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a.is_sign_positive() {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)`: NaN if either is NaN; `-0` beats `+0`.
#[inline]
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

/// `Math.max(...xs)`; `-Infinity` for no arguments.
pub fn max_n(xs: &[f64]) -> f64 {
    xs.iter().fold(f64::NEG_INFINITY, |acc, &x| max(acc, x))
}

/// `Math.min(...xs)`; `Infinity` for no arguments.
pub fn min_n(xs: &[f64]) -> f64 {
    xs.iter().fold(f64::INFINITY, |acc, &x| min(acc, x))
}

/// `Math.hypot(...xs)`, V8's Torque `MathHypot`: 0 args -> 0; any ±Infinity -> Infinity (even
/// with a NaN); else any NaN -> NaN; max 0 -> 0; otherwise every |x| is divided by the max, the
/// squares are summed with Kahan compensation, and the result is `sqrt(sum) * max`.
pub fn hypot(xs: &[f64]) -> f64 {
    let length = xs.len();
    if length == 0 {
        return 0.0;
    }
    let mut one_arg_is_nan = false;
    let mut max = 0.0f64;
    for &value in xs {
        if value.is_nan() {
            one_arg_is_nan = true;
        } else {
            let abs_value = value.abs();
            if abs_value > max {
                max = abs_value;
            }
        }
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    } else if one_arg_is_nan {
        return f64::NAN;
    } else if max == 0.0 {
        return 0.0;
    }

    // Kahan summation to avoid rounding errors.
    // Normalize the numbers to the largest one to avoid overflow.
    let mut sum = 0.0f64;
    let mut compensation = 0.0f64;
    for &value in xs {
        let n = value.abs() / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// `Math.hypot(a, b)`.
#[inline]
pub fn hypot2(a: f64, b: f64) -> f64 {
    hypot(&[a, b])
}

/// `Math.hypot(a, b, c)`.
#[inline]
pub fn hypot3(a: f64, b: f64, c: f64) -> f64 {
    hypot(&[a, b, c])
}

/// `Math.clz32`.
#[inline]
pub fn clz32(x: f64) -> f64 {
    crate::conv::to_u32(x).leading_zeros() as f64
}
