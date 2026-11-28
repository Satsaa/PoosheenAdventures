//! `asin`, `acos`, `atan`, `atan2`, `asinh`, `acosh`, `atanh`, ported statement for statement from
//! V8 12.4.254.21 (Node 22) `src/base/ieee754.cc` (fdlibm).

use super::exp_log::{log, log1p};
use super::words::{hi, lo, with_hi, with_lo};

// Shared coefficients of asin/acos (R(x^2) rational approximation).
const PS0: f64 = 1.66666666666666657415e-01; // 0x3FC55555, 0x55555555
const PS1: f64 = -3.25565818622400915405e-01; // 0xBFD4D612, 0x03EB6F7D
const PS2: f64 = 2.01212532134862925881e-01; // 0x3FC9C155, 0x0E884455
const PS3: f64 = -4.00555345006794114027e-02; // 0xBFA48228, 0xB5688F3B
const PS4: f64 = 7.91534994289814532176e-04; // 0x3F49EFE0, 0x7501B288
const PS5: f64 = 3.47933107596021167570e-05; // 0x3F023DE1, 0x0DFDF709
const QS1: f64 = -2.40339491173441421878e+00; // 0xC0033A27, 0x1C8A2D4B
const QS2: f64 = 2.02094576023350569471e+00; // 0x40002AE5, 0x9C598AC8
const QS3: f64 = -6.88283971605453293030e-01; // 0xBFE6066C, 0x1B8D0159
const QS4: f64 = 7.70381505559019352791e-02; // 0x3FB3B8C5, 0xB12E9282
const PIO2_HI: f64 = 1.57079632679489655800e+00; // 0x3FF921FB, 0x54442D18
const PIO2_LO: f64 = 6.12323399573676603587e-17; // 0x3C91A626, 0x33145C07

/// `Math.acos`.
pub fn acos(x: f64) -> f64 {
    const ONE: f64 = 1.00000000000000000000e+00;
    const PI: f64 = 3.14159265358979311600e+00; // 0x400921FB, 0x54442D18

    let hx = hi(x);
    let ix = hx & 0x7FFFFFFF;
    if ix >= 0x3FF00000 {
        // |x| >= 1
        let lx = lo(x);
        if ((ix - 0x3FF00000) as u32 | lx) == 0 {
            // |x|==1
            if hx > 0 {
                return 0.0; // acos(1) = 0
            } else {
                return PI + 2.0 * PIO2_LO; // acos(-1)= pi
            }
        }
        return f64::NAN; // acos(|x|>1) is NaN
    }
    if ix < 0x3FE00000 {
        // |x| < 0.5
        if ix <= 0x3C600000 {
            return PIO2_HI + PIO2_LO; // if|x|<2**-57
        }
        let z = x * x;
        let p = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
        let q = ONE + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
        let r = p / q;
        PIO2_HI - (x - (PIO2_LO - x * r))
    } else if hx < 0 {
        // x < -0.5
        let z = (ONE + x) * 0.5;
        let p = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
        let q = ONE + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
        let s = z.sqrt();
        let r = p / q;
        let w = r * s - PIO2_LO;
        PI - 2.0 * (s + w)
    } else {
        // x > 0.5
        let z = (ONE - x) * 0.5;
        let s = z.sqrt();
        let df = with_lo(s, 0);
        let c = (z - df * df) / (s + df);
        let p = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
        let q = ONE + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
        let r = p / q;
        let w = r * s + c;
        2.0 * (df + w)
    }
}

/// `Math.acosh`.
pub fn acosh(x: f64) -> f64 {
    const ONE: f64 = 1.0;
    const LN2: f64 = 6.93147180559945286227e-01; // 0x3FE62E42, 0xFEFA39EF
    let hx = hi(x);
    let lx = lo(x);
    if hx < 0x3FF00000 {
        // x < 1
        f64::NAN
    } else if hx >= 0x41B00000 {
        // x > 2**28
        if hx >= 0x7FF00000 {
            // x is inf of NaN
            x + x
        } else {
            log(x) + LN2 // acosh(huge)=log(2x)
        }
    } else if ((hx - 0x3FF00000) as u32 | lx) == 0 {
        0.0 // acosh(1) = 0
    } else if hx > 0x40000000 {
        // 2**28 > x > 2
        let t = x * x;
        log(2.0 * x - ONE / (x + (t - ONE).sqrt()))
    } else {
        // 1<x<2
        let t = x - ONE;
        log1p(t + (2.0 * t + t * t).sqrt())
    }
}

/// `Math.asin`.
pub fn asin(x: f64) -> f64 {
    const ONE: f64 = 1.00000000000000000000e+00;
    const HUGE: f64 = 1.000e+300;
    const PIO4_HI: f64 = 7.85398163397448278999e-01; // 0x3FE921FB, 0x54442D18

    let mut t: f64 = 0.0;
    let hx = hi(x);
    let ix = hx & 0x7FFFFFFF;
    if ix >= 0x3FF00000 {
        // |x|>= 1
        let lx = lo(x);
        if ((ix - 0x3FF00000) as u32 | lx) == 0 {
            // asin(1)=+-pi/2 with inexact
            return x * PIO2_HI + x * PIO2_LO;
        }
        return f64::NAN; // asin(|x|>1) is NaN
    } else if ix < 0x3FE00000 {
        // |x|<0.5
        if ix < 0x3E400000 {
            // if |x| < 2**-27
            if HUGE + x > ONE {
                return x; // return x with inexact if x!=0
            }
        } else {
            t = x * x;
        }
        let p = t * (PS0 + t * (PS1 + t * (PS2 + t * (PS3 + t * (PS4 + t * PS5)))));
        let q = ONE + t * (QS1 + t * (QS2 + t * (QS3 + t * QS4)));
        let w = p / q;
        return x + x * w;
    }
    // 1> |x|>= 0.5
    let mut w = ONE - x.abs();
    t = w * 0.5;
    let mut p = t * (PS0 + t * (PS1 + t * (PS2 + t * (PS3 + t * (PS4 + t * PS5)))));
    let mut q = ONE + t * (QS1 + t * (QS2 + t * (QS3 + t * QS4)));
    let s = t.sqrt();
    if ix >= 0x3FEF3333 {
        // if |x| > 0.975
        w = p / q;
        t = PIO2_HI - (2.0 * (s + s * w) - PIO2_LO);
    } else {
        w = with_lo(s, 0);
        let c = (t - w * w) / (s + w);
        let r = p / q;
        p = 2.0 * s * r - (PIO2_LO - 2.0 * c);
        q = PIO4_HI - 2.0 * w;
        t = PIO4_HI - (p - q);
    }
    if hx > 0 {
        t
    } else {
        -t
    }
}

/// `Math.asinh`.
pub fn asinh(x: f64) -> f64 {
    const ONE: f64 = 1.00000000000000000000e+00;
    const LN2: f64 = 6.93147180559945286227e-01; // 0x3FE62E42, 0xFEFA39EF
    const HUGE: f64 = 1.00000000000000000000e+300;

    let hx = hi(x);
    let ix = hx & 0x7FFFFFFF;
    if ix >= 0x7FF00000 {
        return x + x; // x is inf or NaN
    }
    if ix < 0x3E300000 {
        // |x|<2**-28
        if HUGE + x > ONE {
            return x; // return x inexact except 0
        }
    }
    let w = if ix > 0x41B00000 {
        // |x| > 2**28
        log(x.abs()) + LN2
    } else if ix > 0x40000000 {
        // 2**28 > |x| > 2.0
        let t = x.abs();
        log(2.0 * t + ONE / ((x * x + ONE).sqrt() + t))
    } else {
        // 2.0 > |x| > 2**-28
        let t = x * x;
        log1p(x.abs() + t / (ONE + (ONE + t).sqrt()))
    };
    if hx > 0 {
        w
    } else {
        -w
    }
}

/// `Math.atan`.
pub fn atan(mut x: f64) -> f64 {
    const ATANHI: [f64; 4] = [
        4.63647609000806093515e-01, // atan(0.5)hi 0x3FDDAC67, 0x0561BB4F
        7.85398163397448278999e-01, // atan(1.0)hi 0x3FE921FB, 0x54442D18
        9.82793723247329054082e-01, // atan(1.5)hi 0x3FEF730B, 0xD281F69B
        1.57079632679489655800e+00, // atan(inf)hi 0x3FF921FB, 0x54442D18
    ];
    const ATANLO: [f64; 4] = [
        2.26987774529616870924e-17, // atan(0.5)lo 0x3C7A2B7F, 0x222F65E2
        3.06161699786838301793e-17, // atan(1.0)lo 0x3C81A626, 0x33145C07
        1.39033110312309984516e-17, // atan(1.5)lo 0x3C700788, 0x7AF0CBBD
        6.12323399573676603587e-17, // atan(inf)lo 0x3C91A626, 0x33145C07
    ];
    const AT: [f64; 11] = [
        3.33333333333329318027e-01,  // 0x3FD55555, 0x5555550D
        -1.99999999998764832476e-01, // 0xBFC99999, 0x9998EBC4
        1.42857142725034663711e-01,  // 0x3FC24924, 0x920083FF
        -1.11111104054623557880e-01, // 0xBFBC71C6, 0xFE231671
        9.09088713343650656196e-02,  // 0x3FB745CD, 0xC54C206E
        -7.69187620504482999495e-02, // 0xBFB3B0F2, 0xAF749A6D
        6.66107313738753120669e-02,  // 0x3FB10D66, 0xA0D03D51
        -5.83357013379057348645e-02, // 0xBFADDE2D, 0x52DEFD9A
        4.97687799461593236017e-02,  // 0x3FA97B4B, 0x24760DEB
        -3.65315727442169155270e-02, // 0xBFA2B444, 0x2C6A6C2F
        1.62858201153657823623e-02,  // 0x3F90AD3A, 0xE322DA11
    ];
    const ONE: f64 = 1.0;
    const HUGE: f64 = 1.0e300;

    let id: i32;
    let hx = hi(x);
    let ix = hx & 0x7FFFFFFF;
    if ix >= 0x44100000 {
        // if |x| >= 2^66
        let low = lo(x);
        if ix > 0x7FF00000 || (ix == 0x7FF00000 && (low != 0)) {
            return x + x; // NaN
        }
        if hx > 0 {
            return ATANHI[3] + ATANLO[3];
        } else {
            return -ATANHI[3] - ATANLO[3];
        }
    }
    if ix < 0x3FDC0000 {
        // |x| < 0.4375
        if ix < 0x3E400000 {
            // |x| < 2^-27
            if HUGE + x > ONE {
                return x; // raise inexact
            }
        }
        id = -1;
    } else {
        x = x.abs();
        if ix < 0x3FF30000 {
            // |x| < 1.1875
            if ix < 0x3FE60000 {
                // 7/16 <=|x|<11/16
                id = 0;
                x = (2.0 * x - ONE) / (2.0 + x);
            } else {
                // 11/16<=|x|< 19/16
                id = 1;
                x = (x - ONE) / (x + ONE);
            }
        } else if ix < 0x40038000 {
            // |x| < 2.4375
            id = 2;
            x = (x - 1.5) / (ONE + 1.5 * x);
        } else {
            // 2.4375 <= |x| < 2^66
            id = 3;
            x = -1.0 / x;
        }
    }
    // end of argument reduction
    let mut z = x * x;
    let w = z * z;
    // break sum from i=0 to 10 aT[i]z**(i+1) into odd and even poly
    let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
    let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
    if id < 0 {
        x - x * (s1 + s2)
    } else {
        let id = id as usize;
        z = ATANHI[id] - ((x * (s1 + s2) - ATANLO[id]) - x);
        if hx < 0 {
            -z
        } else {
            z
        }
    }
}

/// `Math.atan2(y, x)`.
pub fn atan2(y: f64, x: f64) -> f64 {
    const TINY: f64 = 1.0e-300;
    const ZERO: f64 = 0.0;
    const PI_O_4: f64 = 7.8539816339744827900E-01; // 0x3FE921FB, 0x54442D18
    const PI_O_2: f64 = 1.5707963267948965580E+00; // 0x3FF921FB, 0x54442D18
    const PI: f64 = 3.1415926535897931160E+00; // 0x400921FB, 0x54442D18
    const PI_LO: f64 = 1.2246467991473531772E-16; // 0x3CA1A626, 0x33145C07

    let hx = hi(x);
    let lx = lo(x);
    let ix = hx & 0x7FFFFFFF;
    let hy = hi(y);
    let ly = lo(y);
    let iy = hy & 0x7FFFFFFF;
    if ((ix as u32 | ((lx | (lx as i32).wrapping_neg() as u32) >> 31)) > 0x7FF00000)
        || ((iy as u32 | ((ly | (ly as i32).wrapping_neg() as u32) >> 31)) > 0x7FF00000)
    {
        return x + y; // x or y is NaN
    }
    if (hx.wrapping_sub(0x3FF00000) as u32 | lx) == 0 {
        return atan(y); // x=1.0
    }
    let mut m = ((hy >> 31) & 1) | ((hx >> 30) & 2); // 2*sign(x)+sign(y)

    // when y = 0
    if (iy as u32 | ly) == 0 {
        match m {
            0 | 1 => return y,      // atan(+-0,+anything)=+-0
            2 => return PI + TINY,  // atan(+0,-anything) = pi
            _ => return -PI - TINY, // atan(-0,-anything) =-pi
        }
    }
    // when x = 0
    if (ix as u32 | lx) == 0 {
        return if hy < 0 {
            -PI_O_2 - TINY
        } else {
            PI_O_2 + TINY
        };
    }

    // when x is INF
    if ix == 0x7FF00000 {
        if iy == 0x7FF00000 {
            match m {
                0 => return PI_O_4 + TINY,        // atan(+INF,+INF)
                1 => return -PI_O_4 - TINY,       // atan(-INF,+INF)
                2 => return 3.0 * PI_O_4 + TINY,  // atan(+INF,-INF)
                _ => return -3.0 * PI_O_4 - TINY, // atan(-INF,-INF)
            }
        } else {
            match m {
                0 => return ZERO,       // atan(+...,+INF)
                1 => return -ZERO,      // atan(-...,+INF)
                2 => return PI + TINY,  // atan(+...,-INF)
                _ => return -PI - TINY, // atan(-...,-INF)
            }
        }
    }
    // when y is INF
    if iy == 0x7FF00000 {
        return if hy < 0 {
            -PI_O_2 - TINY
        } else {
            PI_O_2 + TINY
        };
    }

    // compute y/x
    let k = (iy - ix) >> 20;
    let z = if k > 60 {
        // |y/x| >  2**60
        m &= 1;
        PI_O_2 + 0.5 * PI_LO
    } else if hx < 0 && k < -60 {
        0.0 // 0 > |y|/x > -2**-60
    } else {
        atan((y / x).abs()) // safe to do y/x
    };
    match m {
        0 => z,                // atan(+,+)
        1 => -z,               // atan(-,+)
        2 => PI - (z - PI_LO), // atan(+,-)
        _ => (z - PI_LO) - PI, // atan(-,-)
    }
}

/// `Math.atanh`.
pub fn atanh(mut x: f64) -> f64 {
    const ONE: f64 = 1.0;
    const HUGE: f64 = 1e300;
    const ZERO: f64 = 0.0;

    let hx = hi(x);
    let lx = lo(x);
    let ix = hx & 0x7FFFFFFF;
    if (ix as u32 | ((lx | (lx as i32).wrapping_neg() as u32) >> 31)) > 0x3FF00000 {
        // |x|>1
        return f64::NAN;
    }
    if ix == 0x3FF00000 {
        return if x > 0.0 {
            f64::INFINITY
        } else {
            f64::NEG_INFINITY
        };
    }
    if ix < 0x3E300000 && (HUGE + x) > ZERO {
        return x; // x<2**-28
    }
    x = with_hi(x, ix as u32);
    let t = if ix < 0x3FE00000 {
        // x < 0.5
        let t = x + x;
        0.5 * log1p(t + t * x / (ONE - x))
    } else {
        0.5 * log1p((x + x) / (ONE - x))
    };
    if hx >= 0 {
        t
    } else {
        -t
    }
}
