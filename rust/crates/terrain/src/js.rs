//! The few JS number operations whose exact results the baker depends on.

/// `Math.hypot(a, b)` as V8 computes it: both terms scaled by the larger one and
/// summed with Kahan compensation. It differs from a libm `hypot` in the last bit.
pub fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a.is_nan() || b.is_nan() {
        return if a == f64::INFINITY || b == f64::INFINITY { f64::INFINITY } else { f64::NAN };
    }
    let max = if b > a { b } else { a };
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if max == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// `Math.round`: half-way cases go towards +infinity.
pub fn round(x: f64) -> f64 {
    let r = x.ceil();
    if r - 0.5 > x {
        r - 1.0
    } else {
        r
    }
}

/// `Math.max(a, b)` for non-NaN numbers (+0 is above -0).
pub fn max(a: f64, b: f64) -> f64 {
    if a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)` for non-NaN numbers (-0 is below +0).
pub fn min(a: f64, b: f64) -> f64 {
    if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.sign` of an integer.
pub fn sign(x: i32) -> i32 {
    x.signum()
}

/// A store into a `Uint8ClampedArray` (ties to even).
pub fn clamp8(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        0
    } else if x >= 255.0 {
        255
    } else {
        x.round_ties_even() as u8
    }
}

/// `1 << n` as JS evaluates it on a 32-bit integer: the count is taken mod 32.
pub fn bit(n: i32) -> u32 {
    1u32 << (n & 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_rounding_and_clamping() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(-0.4), 0.0);
        assert_eq!(clamp8(2.5), 2);
        assert_eq!(clamp8(3.5), 4);
        assert_eq!(clamp8(-3.0), 0);
        assert_eq!(clamp8(300.0), 255);
        assert_eq!(bit(-1), 1 << 31);
        assert_eq!(max(0.0, -0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(min(0.0, -0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(hypot(3.0, 4.0), 5.0);
    }
}
