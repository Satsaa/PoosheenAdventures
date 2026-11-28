//! Word access to IEEE doubles: the `EXTRACT_WORDS` / `GET_HIGH_WORD` / ... macros of V8's
//! `src/base/ieee754.cc`.

/// High 32 bits, as the signed `int32_t` fdlibm uses.
#[inline]
pub(crate) fn hi(x: f64) -> i32 {
    (x.to_bits() >> 32) as u32 as i32
}

/// Low 32 bits.
#[inline]
pub(crate) fn lo(x: f64) -> u32 {
    x.to_bits() as u32
}

/// `INSERT_WORDS(d, hi, lo)`.
#[inline]
pub(crate) fn from_words(hi: u32, lo: u32) -> f64 {
    f64::from_bits(((hi as u64) << 32) | lo as u64)
}

/// `SET_HIGH_WORD(d, v)`.
#[inline]
pub(crate) fn with_hi(x: f64, v: u32) -> f64 {
    f64::from_bits((x.to_bits() & 0x0000_0000_FFFF_FFFF) | ((v as u64) << 32))
}

/// `SET_LOW_WORD(d, v)`.
#[inline]
pub(crate) fn with_lo(x: f64, v: u32) -> f64 {
    f64::from_bits((x.to_bits() & 0xFFFF_FFFF_0000_0000) | v as u64)
}

/// C `scalbn(x, n)` (exact, single rounding; musl's algorithm).
pub(crate) fn scalbn(x: f64, mut n: i32) -> f64 {
    let x1p1023 = f64::from_bits(0x7fe0_0000_0000_0000); // 0x1p1023
    let x1p53 = f64::from_bits(0x4340_0000_0000_0000); // 0x1p53
    let x1p_1022 = f64::from_bits(0x0010_0000_0000_0000); // 0x1p-1022
    let mut y = x;
    if n > 1023 {
        y *= x1p1023;
        n -= 1023;
        if n > 1023 {
            y *= x1p1023;
            n -= 1023;
            if n > 1023 {
                n = 1023;
            }
        }
    } else if n < -1022 {
        // make sure final n < -53 to avoid double rounding in the subnormal range
        y *= x1p_1022 * x1p53;
        n += 1022 - 53;
        if n < -1022 {
            y *= x1p_1022 * x1p53;
            n += 1022 - 53;
            if n < -1022 {
                n = -1022;
            }
        }
    }
    y * f64::from_bits(((0x3ff + n) as u64) << 52)
}
