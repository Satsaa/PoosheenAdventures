//! `cosh`, `sinh`, `tanh`, ported statement for statement from V8 12.4.254.21 (Node 22)
//! `src/base/ieee754.cc` (fdlibm).

use super::exp_log::{exp, expm1};
use super::words::hi;

/// `Math.cosh`.
pub fn cosh(x: f64) -> f64 {
    const KCOSH_OVERFLOW: f64 = 710.4758600739439;
    const ONE: f64 = 1.0;
    const HALF: f64 = 0.5;
    const HUGE: f64 = 1.0e+300;

    // High word of |x|.
    let ix = hi(x) & 0x7FFFFFFF;

    // |x| in [0,0.5*log2], return 1+expm1(|x|)^2/(2*exp(|x|))
    if ix < 0x3FD62E43 {
        let t = expm1(x.abs());
        let w = ONE + t;
        // For |x| < 2^-55, cosh(x) = 1
        if ix < 0x3C800000 {
            return w;
        }
        return ONE + (t * t) / (w + w);
    }

    // |x| in [0.5*log2, 22], return (exp(|x|)+1/exp(|x|)/2
    if ix < 0x40360000 {
        let t = exp(x.abs());
        return HALF * t + HALF / t;
    }

    // |x| in [22, log(maxdouble)], return half*exp(|x|)
    if ix < 0x40862E42 {
        return HALF * exp(x.abs());
    }

    // |x| in [log(maxdouble), overflowthreshold]
    if x.abs() <= KCOSH_OVERFLOW {
        let w = exp(HALF * x.abs());
        let t = HALF * w;
        return t * w;
    }

    // x is INF or NaN
    if ix >= 0x7FF00000 {
        return x * x;
    }

    // |x| > overflowthreshold.
    HUGE * HUGE
}

/// `Math.sinh`.
pub fn sinh(x: f64) -> f64 {
    const KSINH_OVERFLOW: f64 = 710.4758600739439;
    const TWO_M28: f64 = 3.725290298461914e-9; // 2^-28, empty lower half
    const LOG_MAXD: f64 = 709.7822265625; // 0x40862E42 00000000, empty lower half
    const SHUGE: f64 = 1.0e307;

    let h = if x < 0.0 { -0.5 } else { 0.5 };
    // |x| in [0, 22]. return sign(x)*0.5*(E+E/(E+1))
    let ax = x.abs();
    if ax < 22.0 {
        // For |x| < 2^-28, sinh(x) = x
        if ax < TWO_M28 {
            return x;
        }
        let t = expm1(ax);
        if ax < 1.0 {
            return h * (2.0 * t - t * t / (t + 1.0));
        }
        return h * (t + t / (t + 1.0));
    }
    // |x| in [22, log(maxdouble)], return 0.5 * exp(|x|)
    if ax < LOG_MAXD {
        return h * exp(ax);
    }
    // |x| in [log(maxdouble), overflowthreshold]
    if ax <= KSINH_OVERFLOW {
        let w = exp(0.5 * ax);
        let t = h * w;
        return t * w;
    }
    // |x| > overflowthreshold or is NaN. Return Infinity of the appropriate sign or NaN.
    x * SHUGE
}

/// `Math.tanh`.
pub fn tanh(x: f64) -> f64 {
    const TINY: f64 = 1.0e-300;
    const ONE: f64 = 1.0;
    const TWO: f64 = 2.0;
    const HUGE: f64 = 1.0e300;

    let jx = hi(x);
    let ix = jx & 0x7FFFFFFF;

    // x is INF or NaN
    if ix >= 0x7FF00000 {
        if jx >= 0 {
            return ONE / x + ONE; // tanh(+-inf)=+-1
        } else {
            return ONE / x - ONE; // tanh(NaN) = NaN
        }
    }

    let z;
    // |x| < 22
    if ix < 0x40360000 {
        // |x|<22
        if ix < 0x3E300000 {
            // |x|<2**-28
            if HUGE + x > ONE {
                return x; // tanh(tiny) = tiny with inexact
            }
        }
        if ix >= 0x3FF00000 {
            // |x|>=1
            let t = expm1(TWO * x.abs());
            z = ONE - TWO / (t + TWO);
        } else {
            let t = expm1(-TWO * x.abs());
            z = -t / (t + TWO);
        }
    } else {
        // |x| >= 22, return +-1
        z = ONE - TINY; // raise inexact flag
    }
    if jx >= 0 {
        z
    } else {
        -z
    }
}
