//! The JS number semantics the contour port relies on. `Math.min`/`Math.max` propagate NaN where
//! `f64::min`/`max` drop it, and `Math.hypot` is V8's own normalised Kahan sum, which is exact
//! arithmetic plus a square root and so gives V8's bits on every platform.

/// `Math.sign` (keeps ±0 and NaN).
pub(crate) fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `Math.min(a, b)`.
pub(crate) fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// `Math.max(a, b)`.
pub(crate) fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `Math.min(...xs)` of a non-empty list.
pub(crate) fn min_of(xs: impl IntoIterator<Item = f64>) -> f64 {
    xs.into_iter().fold(f64::INFINITY, min)
}

/// `Math.max(...xs)` of a non-empty list.
pub(crate) fn max_of(xs: impl IntoIterator<Item = f64>) -> f64 {
    xs.into_iter().fold(f64::NEG_INFINITY, max)
}

/// `Math.round` (half up).
pub(crate) fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `Math.hypot(a, b)` as V8 computes it (`MathHypot` in `builtins/math.tq`): both values over the
/// larger, squared and summed with Kahan compensation, then the root times the larger.
pub(crate) fn hypot(a: f64, b: f64) -> f64 {
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let values = [a.abs(), b.abs()];
    let top = values[0].max(values[1]);
    if top == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for v in values {
        let n = v / top;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * top
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypot_matches_v8_on_known_values() {
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(1.0, 1.0), std::f64::consts::SQRT_2);
        assert_eq!(hypot(0.0, -0.0), 0.0);
    }

    #[test]
    fn min_and_max_propagate_nan() {
        assert!(min(f64::NAN, 1.0).is_nan());
        assert!(max(1.0, f64::NAN).is_nan());
        assert_eq!(round(-0.5), 0.0);
        assert_eq!(round(2.5), 3.0);
    }
}
