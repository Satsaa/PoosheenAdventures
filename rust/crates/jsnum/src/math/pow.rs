//! `Math.pow` / `**` and `Math.cbrt`, ported statement for statement from V8 12.4.254.21 (Node 22)
//! `src/base/ieee754.cc` `ieee754::pow` (fdlibm `e_pow.c`). Every V8 tier uses this one function
//! for `Math.pow` and `**`: the `MathPow` builtin and `Float64Pow` in TurboFan/Maglev both call
//! `ExternalReference::ieee754_pow_function` = `base::ieee754::pow`, and constant folding uses it
//! too (see `src/codegen/external-reference.cc`).

use super::words::{from_words, hi, lo, scalbn, with_hi, with_lo};

/// `Math.pow(x, y)` / `x ** y`.
pub fn pow(x: f64, y: f64) -> f64 {
    const BP: [f64; 2] = [1.0, 1.5];
    const DP_H: [f64; 2] = [0.0, 5.84962487220764160156e-01]; // 0x3FE2B803, 0x40000000
    const DP_L: [f64; 2] = [0.0, 1.35003920212974897128e-08]; // 0x3E4CFDEB, 0x43CFD006
    const ZERO: f64 = 0.0;
    const ONE: f64 = 1.0;
    const TWO: f64 = 2.0;
    const TWO53: f64 = 9007199254740992.0; // 0x43400000, 0x00000000
    const HUGE: f64 = 1.0e300;
    const TINY: f64 = 1.0e-300;
    // poly coefs for (3/2)*(log(x)-2s-2/3*s**3
    const L1: f64 = 5.99999999999994648725e-01; // 0x3FE33333, 0x33333303
    const L2: f64 = 4.28571428578550184252e-01; // 0x3FDB6DB6, 0xDB6FABFF
    const L3: f64 = 3.33333329818377432918e-01; // 0x3FD55555, 0x518F264D
    const L4: f64 = 2.72728123808534006489e-01; // 0x3FD17460, 0xA91D4101
    const L5: f64 = 2.30660745775561754067e-01; // 0x3FCD864A, 0x93C9DB65
    const L6: f64 = 2.06975017800338417784e-01; // 0x3FCA7E28, 0x4A454EEF
    const P1: f64 = 1.66666666666666019037e-01; // 0x3FC55555, 0x5555553E
    const P2: f64 = -2.77777777770155933842e-03; // 0xBF66C16C, 0x16BEBD93
    const P3: f64 = 6.61375632143793436117e-05; // 0x3F11566A, 0xAF25DE2C
    const P4: f64 = -1.65339022054652515390e-06; // 0xBEBBBD41, 0xC5D26BF1
    const P5: f64 = 4.13813679705723846039e-08; // 0x3E663769, 0x72BEA4D0
    const LG2: f64 = 6.93147180559945286227e-01; // 0x3FE62E42, 0xFEFA39EF
    const LG2_H: f64 = 6.93147182464599609375e-01; // 0x3FE62E43, 0x00000000
    const LG2_L: f64 = -1.90465429995776804525e-09; // 0xBE205C61, 0x0CA86C39
    const OVT: f64 = 8.0085662595372944372e-0017; // -(1024-log2(ovfl+.5ulp))
    const CP: f64 = 9.61796693925975554329e-01; // 0x3FEEC709, 0xDC3A03FD =2/(3ln2)
    const CP_H: f64 = 9.61796700954437255859e-01; // 0x3FEEC709, 0xE0000000 =(float)cp
    const CP_L: f64 = -7.02846165095275826516e-09; // 0xBE3E2FE0, 0x145B01F5 =tail cp_h
    const IVLN2: f64 = 1.44269504088896338700e+00; // 0x3FF71547, 0x652B82FE =1/ln2
    const IVLN2_H: f64 = 1.44269502162933349609e+00; // 0x3FF71547, 0x60000000 =24b 1/ln2
    const IVLN2_L: f64 = 1.92596299112661746887e-08; // 0x3E54AE0B, 0xF85DDF44 =1/ln2 tail

    let mut z: f64;
    let mut ax: f64;
    let mut p_h: f64;
    let mut p_l: f64;
    let t1: f64;
    let t2: f64;
    let mut t: f64;
    let mut u: f64;
    let mut v: f64;
    let mut i: i32;
    let mut j: i32;
    let mut k: i32;
    let mut n: i32;

    let hx = hi(x);
    let lx = lo(x);
    let hy = hi(y);
    let ly = lo(y);
    let mut ix = hx & 0x7fffffff;
    let iy = hy & 0x7fffffff;

    // y==zero: x**0 = 1
    if (iy as u32 | ly) == 0 {
        return ONE;
    }

    // +-NaN return x+y
    if ix > 0x7ff00000
        || ((ix == 0x7ff00000) && (lx != 0))
        || iy > 0x7ff00000
        || ((iy == 0x7ff00000) && (ly != 0))
    {
        return x + y;
    }

    // determine if y is an odd int when x < 0
    // yisint = 0 ... y is not an integer
    // yisint = 1 ... y is an odd int
    // yisint = 2 ... y is an even int
    let mut yisint: i32 = 0;
    if hx < 0 {
        if iy >= 0x43400000 {
            yisint = 2; // even integer y
        } else if iy >= 0x3ff00000 {
            k = (iy >> 20) - 0x3ff; // exponent
            if k > 20 {
                let jj = ly >> (52 - k);
                if (jj << (52 - k)) == ly {
                    yisint = 2 - (jj & 1) as i32;
                }
            } else if ly == 0 {
                j = iy >> (20 - k);
                if (j << (20 - k)) == iy {
                    yisint = 2 - (j & 1);
                }
            }
        }
    }

    // special value of y
    if ly == 0 {
        if iy == 0x7ff00000 {
            // y is +-inf
            if ((ix - 0x3ff00000) as u32 | lx) == 0 {
                return y - y; // inf**+-1 is NaN
            } else if ix >= 0x3ff00000 {
                // (|x|>1)**+-inf = inf,0
                return if hy >= 0 { y } else { ZERO };
            } else {
                // (|x|<1)**-,+inf = inf,0
                return if hy < 0 { -y } else { ZERO };
            }
        }
        if iy == 0x3ff00000 {
            // y is  +-1
            if hy < 0 {
                return ONE / x;
            } else {
                return x;
            }
        }
        if hy == 0x40000000 {
            return x * x; // y is  2
        }
        if hy == 0x3fe00000 {
            // y is  0.5
            if hx >= 0 {
                // x >= +0
                return x.sqrt();
            }
        }
    }

    ax = x.abs();
    // special value of x
    if lx == 0 && (ix == 0x7ff00000 || ix == 0 || ix == 0x3ff00000) {
        z = ax; // x is +-0,+-inf,+-1
        if hy < 0 {
            z = ONE / z; // z = (1/|x|)
        }
        if hx < 0 {
            if ((ix - 0x3ff00000) | yisint) == 0 {
                // (-1)**non-int is NaN
                z = f64::NAN;
            } else if yisint == 1 {
                z = -z; // (x<0)**odd = -(|x|**odd)
            }
        }
        return z;
    }

    n = (hx >> 31) + 1;

    // (x<0)**(non-int) is NaN
    if (n | yisint) == 0 {
        return f64::NAN;
    }

    let mut s = ONE; // s (sign of result -ve**odd) = -1 else = 1
    if (n | (yisint - 1)) == 0 {
        s = -ONE; // (-ve)**(odd int)
    }

    // |y| is huge
    if iy > 0x41e00000 {
        // if |y| > 2**31
        if iy > 0x43f00000 {
            // if |y| > 2**64, must o/uflow
            if ix <= 0x3fefffff {
                return if hy < 0 { HUGE * HUGE } else { TINY * TINY };
            }
            if ix >= 0x3ff00000 {
                return if hy > 0 { HUGE * HUGE } else { TINY * TINY };
            }
        }
        // over/underflow if x is not close to one
        if ix < 0x3fefffff {
            return if hy < 0 {
                s * HUGE * HUGE
            } else {
                s * TINY * TINY
            };
        }
        if ix > 0x3ff00000 {
            return if hy > 0 {
                s * HUGE * HUGE
            } else {
                s * TINY * TINY
            };
        }
        // now |1-x| is tiny <= 2**-20, suffice to compute log(x) by x-x^2/2+x^3/3-x^4/4
        t = ax - ONE; // t has 20 trailing zeros
        let ww = (t * t) * (0.5 - t * (0.3333333333333333333333 - t * 0.25));
        u = IVLN2_H * t; // ivln2_h has 21 sig. bits
        v = t * IVLN2_L - ww * IVLN2;
        let tt1 = with_lo(u + v, 0);
        t1 = tt1;
        t2 = v - (t1 - u);
    } else {
        n = 0;
        // take care subnormal number
        if ix < 0x00100000 {
            ax *= TWO53;
            n -= 53;
            ix = hi(ax);
        }
        n += (ix >> 20) - 0x3ff;
        j = ix & 0x000fffff;
        // determine interval
        ix = j | 0x3ff00000; // normalize ix
        if j <= 0x3988E {
            k = 0; // |x|<sqrt(3/2)
        } else if j < 0xBB67A {
            k = 1; // |x|<sqrt(3)
        } else {
            k = 0;
            n += 1;
            ix -= 0x00100000;
        }
        ax = with_hi(ax, ix as u32);
        let kk = k as usize;

        // compute ss = s_h+s_l = (x-1)/(x+1) or (x-1.5)/(x+1.5)
        u = ax - BP[kk]; // bp[0]=1.0, bp[1]=1.5
        v = ONE / (ax + BP[kk]);
        let ss = u * v;
        let s_h = with_lo(ss, 0);
        // t_h=ax+bp[k] High
        let mut t_h = with_hi(
            ZERO,
            (((ix >> 1) | 0x20000000) + 0x00080000 + (k << 18)) as u32,
        );
        let mut t_l = ax - (t_h - BP[kk]);
        let s_l = v * ((u - s_h * t_h) - s_h * t_l);
        // compute log(ax)
        let mut s2 = ss * ss;
        let mut r = s2 * s2 * (L1 + s2 * (L2 + s2 * (L3 + s2 * (L4 + s2 * (L5 + s2 * L6)))));
        r += s_l * (s_h + ss);
        s2 = s_h * s_h;
        t_h = 3.0 + s2 + r;
        t_h = with_lo(t_h, 0);
        t_l = r - ((t_h - 3.0) - s2);
        // u+v = ss*(1+...)
        u = s_h * t_h;
        v = s_l * t_h + t_l * ss;
        // 2/(3log2)*(ss+...)
        p_h = u + v;
        p_h = with_lo(p_h, 0);
        p_l = v - (p_h - u);
        let z_h = CP_H * p_h; // cp_h+cp_l = 2/(3*log2)
        let z_l = CP_L * p_h + p_l * CP + DP_L[kk];
        // log2(ax) = (ss+..)*2/(3*log2) = n + dp_h + z_h + z_l
        t = n as f64;
        let tt1 = with_lo(((z_h + z_l) + DP_H[kk]) + t, 0);
        t1 = tt1;
        t2 = z_l - (((t1 - t) - DP_H[kk]) - z_h);
    }

    // split up y into y1+y2 and compute (y1+y2)*(t1+t2)
    let y1 = with_lo(y, 0);
    p_l = (y - y1) * t1 + y * t2;
    p_h = y1 * t1;
    z = p_l + p_h;
    j = hi(z);
    i = lo(z) as i32;
    if j >= 0x40900000 {
        // z >= 1024
        if ((j - 0x40900000) | i) != 0 {
            // if z > 1024
            return s * HUGE * HUGE; // overflow
        } else if p_l + OVT > z - p_h {
            return s * HUGE * HUGE; // overflow
        }
    } else if (j & 0x7fffffff) >= 0x4090cc00 {
        // z <= -1075
        if (j.wrapping_sub(0xc090cc00u32 as i32) | i) != 0 {
            // z < -1075
            return s * TINY * TINY; // underflow
        } else if p_l <= z - p_h {
            return s * TINY * TINY; // underflow
        }
    }
    // compute 2**(p_h+p_l)
    i = j & 0x7fffffff;
    k = (i >> 20) - 0x3ff;
    n = 0;
    if i > 0x3fe00000 {
        // if |z| > 0.5, set n = [z+0.5]
        n = j + (0x00100000 >> (k + 1));
        k = ((n & 0x7fffffff) >> 20) - 0x3ff; // new k for n
        t = with_hi(ZERO, (n & !(0x000fffff >> k)) as u32);
        n = ((n & 0x000fffff) | 0x00100000) >> (20 - k);
        if j < 0 {
            n = -n;
        }
        p_h -= t;
    }
    t = with_lo(p_l + p_h, 0);
    u = t * LG2_H;
    v = (p_l - (t - p_h)) * LG2 + t * LG2_L;
    z = u + v;
    let w = v - (z - u);
    t = z * z;
    let tt1 = z - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    let r = (z * tt1) / ((tt1 - TWO) - (w + z * w));
    z = ONE - (r - z);
    j = hi(z);
    j = j.wrapping_add(((n as u32) << 20) as i32);
    if (j >> 20) <= 0 {
        z = scalbn(z, n); // subnormal output
    } else {
        let tmp = hi(z);
        z = with_hi(z, tmp.wrapping_add(((n as u32) << 20) as i32) as u32);
    }
    s * z
}

/// `Math.cbrt`.
pub fn cbrt(x: f64) -> f64 {
    const B1: u32 = 715094163; // B1 = (1023-1023/3-0.03306235651)*2**20
    const B2: u32 = 696219795; // B2 = (1023-1023/3-54/3-0.03306235651)*2**20
                               // |1/cbrt(x) - p(x)| < 2**-23.5 (~[-7.93e-8, 7.929e-8]).
    const P0: f64 = 1.87595182427177009643; // 0x3FFE03E6, 0x0F61E692
    const P1: f64 = -1.88497979543377169875; // 0xBFFE28E0, 0x92F02420
    const P2: f64 = 1.621429720105354466140; // 0x3FF9F160, 0x4A49D6C2
    const P3: f64 = -0.758397934778766047437; // 0xBFE844CB, 0xBEE751D9
    const P4: f64 = 0.145996192886612446982; // 0x3FC2B000, 0xD4E4EDD7

    let mut hx = hi(x) as u32;
    let low = lo(x);
    let sign = hx & 0x80000000; // sign= sign(x)
    hx ^= sign;
    if hx >= 0x7FF00000 {
        return x + x; // cbrt(NaN,INF) is itself
    }

    // Rough cbrt to 5 bits (see ieee754.cc).
    let mut t: f64 = 0.0;
    if hx < 0x00100000 {
        // zero or subnormal?
        if (hx | low) == 0 {
            return x; // cbrt(0) is itself
        }
        t = with_hi(t, 0x43500000); // set t= 2**54
        t *= x;
        let high = hi(t) as u32;
        t = from_words(sign | ((high & 0x7FFFFFFF) / 3 + B2), 0);
    } else {
        t = from_words(sign | (hx / 3 + B1), 0);
    }

    // New cbrt to 23 bits: cbrt(x) = t*cbrt(x/t**3) ~= t*P(t**3/x)
    let mut r = (t * t) * (t / x);
    t *= (P0 + r * (P1 + r * P2)) + ((r * r) * r) * (P3 + r * P4);

    // Round t away from zero to 23 bits.
    let mut bits = t.to_bits();
    bits = (bits.wrapping_add(0x80000000)) & 0xFFFFFFFFC0000000;
    t = f64::from_bits(bits);

    // one step Newton iteration to 53 bits with error < 0.667 ulps
    let s = t * t; // t*t is exact
    r = x / s; // error <= 0.5 ulps; |r| < |t|
    let w = t + t; // t+t is exact
    r = (r - t) / (w + r); // r-t is exact; w+r ~= 3*t
    t += t * r; // error <= 0.5 + 0.5/3 + epsilon
    t
}
