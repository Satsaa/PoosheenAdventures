//! `exp`, `expm1`, `log`, `log1p`, `log2`, `log10`, ported statement for statement from
//! V8 12.4.254.21 (Node 22) `src/base/ieee754.cc` (fdlibm).

use super::words::{from_words, hi, lo, with_hi, with_lo};

/// `Math.exp`.
pub fn exp(mut x: f64) -> f64 {
    const ONE: f64 = 1.0;
    const HALF: [f64; 2] = [0.5, -0.5];
    const O_THRESHOLD: f64 = 7.09782712893383973096e+02; // 0x40862E42, 0xFEFA39EF
    const U_THRESHOLD: f64 = -7.45133219101941108420e+02; // 0xC0874910, 0xD52D3051
    const LN2HI: [f64; 2] = [
        6.93147180369123816490e-01,  // 0x3FE62E42, 0xFEE00000
        -6.93147180369123816490e-01, // 0xBFE62E42, 0xFEE00000
    ];
    const LN2LO: [f64; 2] = [
        1.90821492927058770002e-10,  // 0x3DEA39EF, 0x35793C76
        -1.90821492927058770002e-10, // 0xBDEA39EF, 0x35793C76
    ];
    const INVLN2: f64 = 1.44269504088896338700e+00; // 0x3FF71547, 0x652B82FE
    const P1: f64 = 1.66666666666666019037e-01; // 0x3FC55555, 0x5555553E
    const P2: f64 = -2.77777777770155933842e-03; // 0xBF66C16C, 0x16BEBD93
    const P3: f64 = 6.61375632143793436117e-05; // 0x3F11566A, 0xAF25DE2C
    const P4: f64 = -1.65339022054652515390e-06; // 0xBEBBBD41, 0xC5D26BF1
    const P5: f64 = 4.13813679705723846039e-08; // 0x3E663769, 0x72BEA4D0
    const E: f64 = 2.718281828459045; // 0x4005BF0A, 0x8B145769
    const HUGE: f64 = 1.0e+300;
    const TWOM1000: f64 = 9.33263618503218878990e-302; // 2**-1000=0x01700000,0
    const TWO1023: f64 = 8.988465674311579539e307; // 0x1p1023

    let mut hi_: f64 = 0.0;
    let mut lo_: f64 = 0.0;
    let mut k: i32 = 0;

    let mut hx = hi(x) as u32;
    let xsb = ((hx >> 31) & 1) as usize; // sign bit of x
    hx &= 0x7FFFFFFF; // high word of |x|

    // filter out non-finite argument
    if hx >= 0x40862E42 {
        // if |x|>=709.78...
        if hx >= 0x7FF00000 {
            let lx = lo(x);
            if ((hx & 0xFFFFF) | lx) != 0 {
                return x + x; // NaN
            } else {
                return if xsb == 0 { x } else { 0.0 }; // exp(+-inf)={inf,0}
            }
        }
        if x > O_THRESHOLD {
            return HUGE * HUGE; // overflow
        }
        if x < U_THRESHOLD {
            return TWOM1000 * TWOM1000; // underflow
        }
    }

    // argument reduction
    if hx > 0x3FD62E42 {
        // if  |x| > 0.5 ln2
        if hx < 0x3FF0A2B2 {
            // and |x| < 1.5 ln2
            // V8: special case exp(1) to return the correct value of E.
            if x == 1.0 {
                return E;
            }
            hi_ = x - LN2HI[xsb];
            lo_ = LN2LO[xsb];
            k = 1 - xsb as i32 - xsb as i32;
        } else {
            k = (INVLN2 * x + HALF[xsb]) as i32;
            let t = k as f64;
            hi_ = x - t * LN2HI[0]; // t*ln2HI is exact here
            lo_ = t * LN2LO[0];
        }
        x = hi_ - lo_;
    } else if hx < 0x3E300000 {
        // when |x|<2**-28
        if HUGE + x > ONE {
            return ONE + x; // trigger inexact
        }
    } else {
        k = 0;
    }

    // x is now in primary range
    let t = x * x;
    let twopk = if k >= -1021 {
        from_words(0x3FF00000u32.wrapping_add((k as u32) << 20), 0)
    } else {
        from_words(0x3FF00000u32.wrapping_add(((k + 1000) as u32) << 20), 0)
    };
    let c = x - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    if k == 0 {
        return ONE - ((x * c) / (c - 2.0) - x);
    }
    let y = ONE - ((lo_ - (x * c) / (2.0 - c)) - hi_);
    if k >= -1021 {
        if k == 1024 {
            return y * 2.0 * TWO1023;
        }
        y * twopk
    } else {
        y * twopk * TWOM1000
    }
}

/// `Math.log`.
pub fn log(mut x: f64) -> f64 {
    const LN2_HI: f64 = 6.93147180369123816490e-01; // 3fe62e42 fee00000
    const LN2_LO: f64 = 1.90821492927058770002e-10; // 3dea39ef 35793c76
    const TWO54: f64 = 1.80143985094819840000e+16; // 43500000 00000000
    const ZERO: f64 = 0.0;

    let mut hx = hi(x);
    let lx = lo(x);
    let mut k: i32 = 0;
    if hx < 0x00100000 {
        // x < 2**-1022
        if ((hx & 0x7FFFFFFF) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log(+-0)=-inf
        }
        if hx < 0 {
            return f64::NAN; // log(-#) = NaN
        }
        k -= 54;
        x *= TWO54; // subnormal number, scale up x
        hx = hi(x);
    }
    if hx >= 0x7FF00000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000FFFFF;
    let mut i = (hx + 0x95F64) & 0x100000;
    x = with_hi(x, (hx | (i ^ 0x3FF00000)) as u32); // normalize x or x/2
    k += i >> 20;
    let f = x - 1.0;
    if (0x000FFFFF & (2 + hx)) < 3 {
        // -2**-20 <= f < 2**-20
        if f == ZERO {
            if k == 0 {
                return ZERO;
            } else {
                let dk = k as f64;
                return dk * LN2_HI + dk * LN2_LO;
            }
        }
        let r = f * f * (0.5 - 0.33333333333333333 * f);
        if k == 0 {
            return f - r;
        } else {
            let dk = k as f64;
            return dk * LN2_HI - ((r - dk * LN2_LO) - f);
        }
    }
    let s = f / (2.0 + f);
    let dk = k as f64;
    let z = s * s;
    i = hx - 0x6147A;
    let w = z * z;
    let j = 0x6B851 - hx;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (hfsq - s * (hfsq + r))
        } else {
            dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f)
        }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f)
    }
}

/// `Math.log1p`.
pub fn log1p(x: f64) -> f64 {
    const LN2_HI: f64 = 6.93147180369123816490e-01; // 3fe62e42 fee00000
    const LN2_LO: f64 = 1.90821492927058770002e-10; // 3dea39ef 35793c76
    const TWO54: f64 = 1.80143985094819840000e+16; // 43500000 00000000
    const LP1: f64 = 6.666666666666735130e-01; // 3FE55555 55555593
    const LP2: f64 = 3.999999999940941908e-01; // 3FD99999 9997FA04
    const LP3: f64 = 2.857142874366239149e-01; // 3FD24924 94229359
    const LP4: f64 = 2.222219843214978396e-01; // 3FCC71C5 1D8E78AF
    const LP5: f64 = 1.818357216161805012e-01; // 3FC74664 96CB03DE
    const LP6: f64 = 1.531383769920937332e-01; // 3FC39A09 D078C69F
    const LP7: f64 = 1.479819860511658591e-01; // 3FC2F112 DF3E5244
    const ZERO: f64 = 0.0;

    let mut f: f64 = 0.0;
    let mut c: f64 = 0.0;
    let mut hu: i32 = 0;

    let hx = hi(x);
    let ax = hx & 0x7FFFFFFF;

    let mut k: i32 = 1;
    if hx < 0x3FDA827A {
        // 1+x < sqrt(2)+
        if ax >= 0x3FF00000 {
            // x <= -1.0
            if x == -1.0 {
                return f64::NEG_INFINITY; // log1p(-1)=+inf
            } else {
                return f64::NAN; // log1p(x<-1)=NaN
            }
        }
        if ax < 0x3E200000 {
            // |x| < 2**-29
            if TWO54 + x > ZERO && ax < 0x3C900000 {
                // |x| < 2**-54
                return x;
            } else {
                return x - x * x * 0.5;
            }
        }
        if hx > 0 || hx <= 0xBFD2BEC4u32 as i32 {
            k = 0;
            f = x;
            hu = 1;
        } // sqrt(2)/2- <= 1+x < sqrt(2)+
    }
    if hx >= 0x7FF00000 {
        return x + x;
    }
    if k != 0 {
        let mut u: f64;
        if hx < 0x43400000 {
            u = 1.0 + x;
            hu = hi(u);
            k = (hu >> 20) - 1023;
            c = if k > 0 { 1.0 - (u - x) } else { x - (u - 1.0) }; // correction term
            c /= u;
        } else {
            u = x;
            hu = hi(u);
            k = (hu >> 20) - 1023;
            c = 0.0;
        }
        hu &= 0x000FFFFF;
        // The approximation to sqrt(2) used in thresholds is not critical. However, the ones
        // used above must give less strict bounds than the one here so that the k==0 case is
        // never reached from here, since here we have committed to using the correction term
        // but don't use it if k==0.
        if hu < 0x6A09E {
            // u ~< sqrt(2)
            u = with_hi(u, (hu | 0x3FF00000) as u32); // normalize u
        } else {
            k += 1;
            u = with_hi(u, (hu | 0x3FE00000) as u32); // normalize u/2
            hu = (0x00100000 - hu) >> 2;
        }
        f = u - 1.0;
    }
    let hfsq = 0.5 * f * f;
    if hu == 0 {
        // |f| < 2**-20
        if f == ZERO {
            if k == 0 {
                return ZERO;
            } else {
                c += k as f64 * LN2_LO;
                return k as f64 * LN2_HI + c;
            }
        }
        let r = hfsq * (1.0 - 0.66666666666666666 * f);
        if k == 0 {
            return f - r;
        } else {
            return k as f64 * LN2_HI - ((r - (k as f64 * LN2_LO + c)) - f);
        }
    }
    let s = f / (2.0 + f);
    let z = s * s;
    let r = z * (LP1 + z * (LP2 + z * (LP3 + z * (LP4 + z * (LP5 + z * (LP6 + z * LP7))))));
    if k == 0 {
        f - (hfsq - s * (hfsq + r))
    } else {
        k as f64 * LN2_HI - ((hfsq - (s * (hfsq + r) + (k as f64 * LN2_LO + c))) - f)
    }
}

const LG1: f64 = 6.666666666666735130e-01; // 3FE55555 55555593
const LG2: f64 = 3.999999999940941908e-01; // 3FD99999 9997FA04
const LG3: f64 = 2.857142874366239149e-01; // 3FD24924 94229359
const LG4: f64 = 2.222219843214978396e-01; // 3FCC71C5 1D8E78AF
const LG5: f64 = 1.818357216161805012e-01; // 3FC74664 96CB03DE
const LG6: f64 = 1.531383769920937332e-01; // 3FC39A09 D078C69F
const LG7: f64 = 1.479819860511658591e-01; // 3FC2F112 DF3E5244

/// `k_log1p(f)`: log(1+f) - f for 1+f in ~[sqrt(2)/2, sqrt(2)].
#[inline]
fn k_log1p(f: f64) -> f64 {
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    let r = t2 + t1;
    let hfsq = 0.5 * f * f;
    s * (hfsq + r)
}

/// `Math.log2`.
pub fn log2(mut x: f64) -> f64 {
    const TWO54: f64 = 1.80143985094819840000e+16; // 0x43500000, 0x00000000
    const IVLN2HI: f64 = 1.44269504072144627571e+00; // 0x3FF71547, 0x65200000
    const IVLN2LO: f64 = 1.67517131648865118353e-10; // 0x3DE705FC, 0x2EEFA200

    let mut hx = hi(x);
    let lx = lo(x);
    let mut k: i32 = 0;
    if hx < 0x00100000 {
        // x < 2**-1022
        if ((hx & 0x7FFFFFFF) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log(+-0)=-inf
        }
        if hx < 0 {
            return f64::NAN; // log(-#) = NaN
        }
        k -= 54;
        x *= TWO54; // subnormal number, scale up x
        hx = hi(x);
    }
    if hx >= 0x7FF00000 {
        return x + x;
    }
    if hx == 0x3FF00000 && lx == 0 {
        return 0.0; // log(1) = +0
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000FFFFF;
    let i = (hx + 0x95F64) & 0x100000;
    x = with_hi(x, (hx | (i ^ 0x3FF00000)) as u32); // normalize x or x/2
    k += i >> 20;
    let y = k as f64;
    let f = x - 1.0;
    let hfsq = 0.5 * f * f;
    let r = k_log1p(f);

    // f-hfsq must (for args near 1) be evaluated in extra precision; see ieee754.cc.
    let mut hi_ = f - hfsq;
    hi_ = with_lo(hi_, 0);
    let lo_ = (f - hi_) - hfsq + r;
    let mut val_hi = hi_ * IVLN2HI;
    let mut val_lo = (lo_ + hi_) * IVLN2LO + lo_ * IVLN2HI;

    // spadd(val_hi, val_lo, y), except for not using double_t:
    let w = y + val_hi;
    val_lo += (y - w) + val_hi;
    val_hi = w;

    val_lo + val_hi
}

/// `Math.log10`.
pub fn log10(mut x: f64) -> f64 {
    const TWO54: f64 = 1.80143985094819840000e+16; // 0x43500000, 0x00000000
    const IVLN10: f64 = 4.34294481903251816668e-01;
    const LOG10_2HI: f64 = 3.01029995663611771306e-01; // 0x3FD34413, 0x509F6000
    const LOG10_2LO: f64 = 3.69423907715893078616e-13; // 0x3D59FEF3, 0x11F12B36

    let mut hx = hi(x);
    let mut lx = lo(x);
    let mut k: i32 = 0;
    if hx < 0x00100000 {
        // x < 2**-1022
        if ((hx & 0x7FFFFFFF) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log(+-0)=-inf
        }
        if hx < 0 {
            return f64::NAN; // log(-#) = NaN
        }
        k -= 54;
        x *= TWO54; // subnormal number, scale up x
        hx = hi(x);
        lx = lo(x);
    }
    if hx >= 0x7FF00000 {
        return x + x;
    }
    if hx == 0x3FF00000 && lx == 0 {
        return 0.0; // log(1) = +0
    }
    k += (hx >> 20) - 1023;

    let i = ((k as u32 & 0x80000000) >> 31) as i32;
    hx = (hx & 0x000FFFFF) | ((0x3FF - i) << 20);
    let y = (k + i) as f64;
    x = with_hi(x, hx as u32);
    x = with_lo(x, lx);

    let z = y * LOG10_2LO + IVLN10 * log(x);
    z + y * LOG10_2HI
}

/// `Math.expm1`.
pub fn expm1(mut x: f64) -> f64 {
    const ONE: f64 = 1.0;
    const TINY: f64 = 1.0e-300;
    const O_THRESHOLD: f64 = 7.09782712893383973096e+02; // 0x40862E42, 0xFEFA39EF
    const LN2_HI: f64 = 6.93147180369123816490e-01; // 0x3FE62E42, 0xFEE00000
    const LN2_LO: f64 = 1.90821492927058770002e-10; // 0x3DEA39EF, 0x35793C76
    const INVLN2: f64 = 1.44269504088896338700e+00; // 0x3FF71547, 0x652B82FE
                                                    // Scaled Q's: Qn_here = 2**n * Qn_above, for R(2*z) where z = hxs = x*x/2:
    const Q1: f64 = -3.33333333333331316428e-02; // BFA11111 111110F4
    const Q2: f64 = 1.58730158725481460165e-03; // 3F5A01A0 19FE5585
    const Q3: f64 = -7.93650757867487942473e-05; // BF14CE19 9EAADBB7
    const Q4: f64 = 4.00821782732936239552e-06; // 3ED0CFCA 86E65239
    const Q5: f64 = -2.01099218183624371326e-07; // BE8AFDB7 6E09C32D
    const HUGE: f64 = 1.0e+300;

    let mut y: f64;
    let mut c: f64 = 0.0;
    let mut t: f64;
    let k: i32;

    let mut hx = hi(x) as u32;
    let xsb = hx & 0x80000000; // sign bit of x
    hx &= 0x7FFFFFFF; // high word of |x|

    // filter out huge and non-finite argument
    if hx >= 0x4043687A {
        // if |x|>=56*ln2
        if hx >= 0x40862E42 {
            // if |x|>=709.78...
            if hx >= 0x7FF00000 {
                let low = lo(x);
                if ((hx & 0xFFFFF) | low) != 0 {
                    return x + x; // NaN
                } else {
                    return if xsb == 0 { x } else { -1.0 }; // exp(+-inf)={inf,-1}
                }
            }
            if x > O_THRESHOLD {
                return HUGE * HUGE; // overflow
            }
        }
        if xsb != 0 {
            // x < -56*ln2, return -1.0 with inexact
            if x + TINY < 0.0 {
                // raise inexact
                return TINY - ONE; // return -1
            }
        }
    }

    // argument reduction
    if hx > 0x3FD62E42 {
        // if  |x| > 0.5 ln2
        let hi_: f64;
        let lo_: f64;
        if hx < 0x3FF0A2B2 {
            // and |x| < 1.5 ln2
            if xsb == 0 {
                hi_ = x - LN2_HI;
                lo_ = LN2_LO;
                k = 1;
            } else {
                hi_ = x + LN2_HI;
                lo_ = -LN2_LO;
                k = -1;
            }
        } else {
            k = (INVLN2 * x + if xsb == 0 { 0.5 } else { -0.5 }) as i32;
            t = k as f64;
            hi_ = x - t * LN2_HI; // t*ln2_hi is exact here
            lo_ = t * LN2_LO;
        }
        x = hi_ - lo_;
        c = (hi_ - x) - lo_;
    } else if hx < 0x3C900000 {
        // when |x|<2**-54, return x
        t = HUGE + x; // return x with inexact flags when x!=0
        return x - (t - (HUGE + x));
    } else {
        k = 0;
    }

    // x is now in primary range
    let hfx = 0.5 * x;
    let hxs = x * hfx;
    let r1 = ONE + hxs * (Q1 + hxs * (Q2 + hxs * (Q3 + hxs * (Q4 + hxs * Q5))));
    t = 3.0 - r1 * hfx;
    let mut e = hxs * ((r1 - t) / (6.0 - x * t));
    if k == 0 {
        return x - (x * e - hxs); // c is 0
    }
    let twopk = from_words(0x3FF00000u32.wrapping_add((k as u32) << 20), 0); // 2^k
    e = x * (e - c) - c;
    e -= hxs;
    if k == -1 {
        return 0.5 * (x - e) - 0.5;
    }
    if k == 1 {
        if x < -0.25 {
            return -2.0 * (e - (x + 0.5));
        } else {
            return ONE + 2.0 * (x - e);
        }
    }
    if k <= -2 || k > 56 {
        // suffice to return exp(x)-1
        y = ONE - (e - x);
        if k == 1024 {
            y = y * 2.0 * 8.98846567431158e+307;
        } else {
            y *= twopk;
        }
        return y - ONE;
    }
    t = ONE;
    if k < 20 {
        t = with_hi(t, (0x3FF00000 - (0x200000 >> k)) as u32); // t=1-2^-k
        y = t - (e - x);
        y *= twopk;
    } else {
        t = with_hi(t, ((0x3FF - k) << 20) as u32); // 2^-k
        y = x - (e + t);
        y += ONE;
        y *= twopk;
    }
    y
}
