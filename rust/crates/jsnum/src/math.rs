//! `Math.*` for the ported code. The transcendental functions are the `libm` crate's (a pure Rust
//! port of musl's libm): the same bits natively and in wasm, on every platform and in every browser,
//! so a seed gives the same world everywhere. Never call `f64::sin` & co.: std goes to the
//! platform's libm, which differs in the last bit between platforms.
//!
//! The rest keeps the JS semantics the callers rely on: `round` rounds half up toward +Infinity,
//! `min`/`max` give NaN when any argument is NaN and order `-0` below `+0`, `pow` gives NaN where JS
//! does and C does not. The operations IEEE defines exactly (`abs`, `floor`, `ceil`, `trunc`,
//! `sqrt`) use core's.

/// `Math.sin`.
#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
/// `Math.cos`.
#[inline]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
/// `Math.tan`.
#[inline]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}
/// `Math.asin`.
#[inline]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}
/// `Math.acos`.
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}
/// `Math.atan`.
#[inline]
pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}
/// `Math.atan2(y, x)`.
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}
/// `Math.sinh`.
#[inline]
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}
/// `Math.cosh`.
#[inline]
pub fn cosh(x: f64) -> f64 {
    libm::cosh(x)
}
/// `Math.tanh`.
#[inline]
pub fn tanh(x: f64) -> f64 {
    libm::tanh(x)
}
/// `Math.asinh`.
#[inline]
pub fn asinh(x: f64) -> f64 {
    libm::asinh(x)
}
/// `Math.acosh`.
#[inline]
pub fn acosh(x: f64) -> f64 {
    libm::acosh(x)
}
/// `Math.atanh`.
#[inline]
pub fn atanh(x: f64) -> f64 {
    libm::atanh(x)
}
/// `Math.exp`.
#[inline]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
/// `Math.expm1`.
#[inline]
pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}
/// `Math.log`.
#[inline]
pub fn log(x: f64) -> f64 {
    libm::log(x)
}
/// `Math.log1p`.
#[inline]
pub fn log1p(x: f64) -> f64 {
    libm::log1p(x)
}
/// `Math.log2`.
#[inline]
pub fn log2(x: f64) -> f64 {
    libm::log2(x)
}
/// `Math.log10`.
#[inline]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}
/// `Math.cbrt`.
#[inline]
pub fn cbrt(x: f64) -> f64 {
    libm::cbrt(x)
}

/// `Math.pow` / `**`: C's `pow` except where JS differs: a NaN exponent is always NaN (C gives
/// `pow(1, NaN) == 1`), and so is `(±1) ** ±Infinity` (C gives 1).
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    if y.is_nan() || (y.is_infinite() && x.abs() == 1.0) {
        f64::NAN
    } else {
        libm::pow(x, y)
    }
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

/// `Math.sqrt` (correctly rounded, as IEEE requires).
#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

/// `Math.fround`: round to the nearest `f32` (ties to even), back to `f64`.
#[inline]
pub fn fround(x: f64) -> f64 {
    x as f32 as f64
}

/// `Math.round`: half up toward +Infinity, `c = ceil(x); c - 0.5 <= x ? c : c - 1`.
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

/// `Math.hypot(...xs)`: 0 for no arguments; Infinity if any is infinite (even with a NaN), as JS
/// and C agree. Folded pairwise through `libm::hypot`.
pub fn hypot(xs: &[f64]) -> f64 {
    xs.iter().fold(0.0, |acc, &x| libm::hypot(acc, x))
}

/// `Math.hypot(a, b)`.
#[inline]
pub fn hypot2(a: f64, b: f64) -> f64 {
    libm::hypot(a, b)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pow_where_js_differs_from_c() {
        assert!(pow(1.0, f64::NAN).is_nan());
        assert!(pow(1.0, f64::INFINITY).is_nan() && pow(-1.0, f64::NEG_INFINITY).is_nan());
        assert_eq!(pow(f64::NAN, 0.0), 1.0);
        assert_eq!(pow(2.0, 10.0), 1024.0);
        assert_eq!(pow(2.0, -1074.0), f64::from_bits(1));
    }

    #[test]
    fn hypot_as_js() {
        assert_eq!(hypot(&[]), 0.0);
        assert_eq!(hypot(&[-3.0]), 3.0);
        assert_eq!(hypot2(3.0, 4.0), 5.0);
        assert_eq!(hypot3(2.0, 3.0, 6.0), 7.0);
        assert_eq!(hypot(&[f64::NAN, f64::NEG_INFINITY]), f64::INFINITY);
        assert_eq!(hypot(&[f64::INFINITY, f64::NAN]), f64::INFINITY);
        assert!(hypot(&[1.0, f64::NAN]).is_nan());
        assert!(hypot2(1e300, 1e300).is_finite());
    }

    #[test]
    fn exact_cases() {
        assert_eq!(sin(0.0), 0.0);
        assert!(sin(-0.0).is_sign_negative());
        assert_eq!(cos(0.0), 1.0);
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(log(1.0), 0.0);
        assert_eq!(log2(1024.0), 10.0);
        assert_eq!(cbrt(27.0), 3.0);
        assert_eq!(atan2(0.0, -1.0), PI);
    }
}
