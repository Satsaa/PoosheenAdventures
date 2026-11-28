//! JavaScript number conversions: ToInt32/ToUint32, the bitwise operators, typed-array stores and
//! `%`. Never use Rust `as` casts from `f64` in ported code (they saturate; JS wraps).

/// ToInt32 / ToUint32 core: the low 32 bits of `trunc(x)` modulo 2^32; NaN and ±Infinity -> 0.
#[inline]
fn low32(x: f64) -> u32 {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased == 0x7ff {
        return 0; // NaN, ±Infinity
    }
    let exp = biased - 1075; // value = mant * 2^exp
    let mant = if biased == 0 {
        bits & 0x000f_ffff_ffff_ffff
    } else {
        (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000
    };
    let mag: u32 = if exp >= 0 {
        if exp >= 64 {
            0
        } else {
            (mant << exp) as u32
        }
    } else if exp <= -53 {
        0
    } else {
        (mant >> (-exp)) as u32
    };
    if (bits >> 63) != 0 {
        mag.wrapping_neg()
    } else {
        mag
    }
}

/// ToInt32 (`x | 0`, `Int32Array` store).
#[inline]
pub fn to_i32(x: f64) -> i32 {
    low32(x) as i32
}

/// ToUint32 (`x >>> 0`, `Uint32Array` store).
#[inline]
pub fn to_u32(x: f64) -> u32 {
    low32(x)
}

/// ToInt16 (`Int16Array` store).
#[inline]
pub fn to_i16(x: f64) -> i16 {
    low32(x) as i16
}

/// ToUint16 (`Uint16Array` store).
#[inline]
pub fn to_u16(x: f64) -> u16 {
    low32(x) as u16
}

/// ToInt8 (`Int8Array` store).
#[inline]
pub fn to_i8(x: f64) -> i8 {
    low32(x) as i8
}

/// ToUint8 (`Uint8Array` store): truncate, modulo 256; NaN/±Infinity -> 0.
#[inline]
pub fn to_u8(x: f64) -> u8 {
    low32(x) as u8
}

/// ToUint8Clamp (`Uint8ClampedArray` store): NaN -> 0, clamp to [0, 255], round half to even.
#[inline]
pub fn to_u8_clamped(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 255.0 {
        return 255;
    }
    x.round_ties_even() as u8
}

/// `Math.imul(a, b)`.
#[inline]
pub fn imul(a: f64, b: f64) -> i32 {
    to_i32(a).wrapping_mul(to_i32(b))
}

/// `a << b` on numbers.
#[inline]
pub fn shl(a: f64, b: f64) -> i32 {
    to_i32(a).wrapping_shl(to_u32(b) & 31)
}

/// `a >> b` on numbers (sign-propagating).
#[inline]
pub fn shr(a: f64, b: f64) -> i32 {
    to_i32(a).wrapping_shr(to_u32(b) & 31)
}

/// `a >>> b` on numbers (zero-fill).
#[inline]
pub fn ushr(a: f64, b: f64) -> u32 {
    to_u32(a).wrapping_shr(to_u32(b) & 31)
}

/// `a & b` on numbers.
#[inline]
pub fn and(a: f64, b: f64) -> i32 {
    to_i32(a) & to_i32(b)
}

/// `a | b` on numbers.
#[inline]
pub fn or(a: f64, b: f64) -> i32 {
    to_i32(a) | to_i32(b)
}

/// `a ^ b` on numbers.
#[inline]
pub fn xor(a: f64, b: f64) -> i32 {
    to_i32(a) ^ to_i32(b)
}

/// `~a` on numbers.
#[inline]
pub fn not(a: f64) -> i32 {
    !to_i32(a)
}

/// `a % b` on numbers: the IEEE `fmod` (exact; result has the sign of the dividend). Rust's `%`
/// on `f64` is the same operation; this keeps it explicit in ported code.
#[inline]
pub fn rem(a: f64, b: f64) -> f64 {
    a % b
}
