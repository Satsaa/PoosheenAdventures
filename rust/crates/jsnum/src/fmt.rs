//! Number <-> string as JavaScript does it: `Number.prototype.toString()` (also `String(x)`,
//! `` `${x}` ``, `x + ''`), `parseFloat` and `parseInt`.

/// `String(x)` / `Number.prototype.toString()` with radix 10.
///
/// Shortest digits that round-trip (Rust's `{:e}` and V8's Grisu3/Bignum fallback both produce the
/// shortest, closest digit string), laid out with ECMA-262 Number::toString rules:
/// decimal for 1e-7 < |x| < 1e21, otherwise `d.ddde±n`; `-0` prints `0`.
pub fn to_js_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let sci = format!("{:e}", x.abs());
    let (mant, exp) = sci
        .split_once('e')
        .expect("LowerExp always has an exponent");
    let exp: i32 = exp.parse().expect("LowerExp exponent is an integer");
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();
    let mut n = exp + 1; // value = 0.d1d2...dk * 10^n
    if let Some((d, p)) = shortest_tie_to_even(x.abs(), digits.len()) {
        digits = d;
        n = p;
    }
    let k = digits.len() as i32;

    let mut out = String::with_capacity(k as usize + 8);
    if x < 0.0 {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(&digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let e = n - 1;
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if e < 0 { '-' } else { '+' });
        out.push_str(&e.abs().to_string());
    }
    out
}

/// The one place Rust's shortest digits and V8's differ: when `x` lies exactly halfway between
/// the two closest `k`-digit candidates, V8's `BignumDtoa` (`GenerateShortestDigits`) rounds to
/// the even last digit, Rust rounds up (`2**-25` is `2.9802322387695312e-8` in JS). That needs
/// the exact decimal expansion of `x` to have `k + 1` significant digits ending in 5, which
/// only happens for `x = m * 2^-n` (m odd) with `n <= 27` (else `m * 5^n` has 20+ digits).
/// Returns the V8 digits and decimal-point position when it is such a tie, else `None`.
fn shortest_tie_to_even(ax: f64, k: usize) -> Option<(String, i32)> {
    let bits = ax.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    let (mut m, mut e2) = if biased == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), biased - 1075)
    };
    let tz = m.trailing_zeros();
    m >>= tz;
    e2 += tz as i32;
    if e2 >= 0 || -e2 > 27 {
        return None;
    }
    let nfrac = -e2;
    let exact = (m as u128 * 5u128.pow(nfrac as u32)).to_string(); // ax = exact * 10^-nfrac
    if exact.len() != k + 1 || !exact.ends_with('5') {
        return None;
    }
    let point = exact.len() as i32 - nfrac; // ax = 0.<exact> * 10^point
    let down = exact[..k].to_string();
    let mut up = down.clone().into_bytes();
    let mut up_point = point;
    let mut i = up.len();
    loop {
        if i == 0 {
            up.insert(0, b'1');
            up_point += 1;
            break;
        }
        i -= 1;
        if up[i] == b'9' {
            up[i] = b'0';
        } else {
            up[i] += 1;
            break;
        }
    }
    let up = String::from_utf8(up).expect("ascii digits");
    let trim = |s: &str| s.trim_end_matches('0').to_string();
    let round_trips = |d: &str, p: i32| format!("0.{d}e{p}").parse::<f64>().ok() == Some(ax);
    let down_even = (down.as_bytes()[k - 1] - b'0').is_multiple_of(2);
    let (first, second) = if down_even {
        ((down, point), (up, up_point))
    } else {
        ((up, up_point), (down, point))
    };
    for (d, p) in [first, second] {
        if round_trips(&d, p) {
            return Some((trim(&d), p));
        }
    }
    None
}

/// JS `WhiteSpace` or `LineTerminator` (what `parseFloat`/`parseInt`/`Number()` trim).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `parseFloat(s)`: skip leading whitespace, take the longest prefix that is a
/// `StrDecimalLiteral` (`[+-]` then `Infinity` or digits with optional `.` fraction and
/// `e[+-]digits` exponent), convert it with correct rounding; NaN if there is none.
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start_matches(is_js_whitespace).as_bytes();
    let mut i = 0;
    let mut negative = false;
    if i < t.len() && (t[i] == b'+' || t[i] == b'-') {
        negative = t[i] == b'-';
        i += 1;
    }
    if t[i..].starts_with(b"Infinity") {
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let int_start = i;
    while i < t.len() && t[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = &t[int_start..i];
    let mut frac_digits: &[u8] = &[];
    if i < t.len() && t[i] == b'.' {
        let fs = i + 1;
        let mut j = fs;
        while j < t.len() && t[j].is_ascii_digit() {
            j += 1;
        }
        if !int_digits.is_empty() || j > fs {
            frac_digits = &t[fs..j];
            i = j;
        }
    }
    if int_digits.is_empty() && frac_digits.is_empty() {
        return f64::NAN;
    }
    let mut exp_part = String::new();
    if i < t.len() && (t[i] == b'e' || t[i] == b'E') {
        let mut j = i + 1;
        let mut esign = "";
        if j < t.len() && (t[j] == b'+' || t[j] == b'-') {
            esign = if t[j] == b'-' { "-" } else { "" };
            j += 1;
        }
        let es = j;
        while j < t.len() && t[j].is_ascii_digit() {
            j += 1;
        }
        if j > es {
            // Clamp absurd exponents (V8 caps them too); the result is 0 or Infinity either way.
            let ed = std::str::from_utf8(&t[es..j])
                .unwrap_or("0")
                .trim_start_matches('0');
            let ed = if ed.len() > 9 { "999999999" } else { ed };
            exp_part = format!("e{esign}{}", if ed.is_empty() { "0" } else { ed });
        }
    }
    let lit = format!(
        "{}{}.{}{}",
        if negative { "-" } else { "" },
        if int_digits.is_empty() {
            "0"
        } else {
            std::str::from_utf8(int_digits).unwrap_or("0")
        },
        if frac_digits.is_empty() {
            "0"
        } else {
            std::str::from_utf8(frac_digits).unwrap_or("0")
        },
        exp_part
    );
    lit.parse::<f64>().unwrap_or(f64::NAN)
}

/// Digit value of `c` in `radix` (2..=36), as V8's `isDigit`.
fn digit(c: u8, radix: u32) -> Option<u32> {
    let d = match c {
        b'0'..=b'9' => (c - b'0') as u32,
        b'a'..=b'z' => (c - b'a') as u32 + 10,
        b'A'..=b'Z' => (c - b'A') as u32 + 10,
        _ => return None,
    };
    (d < radix).then_some(d)
}

/// `parseInt(s)` (radix detected: `0x` prefix -> 16, else 10).
pub fn parse_int(s: &str) -> f64 {
    parse_int_radix(s, 0.0)
}

/// `parseInt(s, radix)`, ported from V8 `StringToIntHelper` / `NumberParseIntHelper`
/// (`src/numbers/conversions.cc`): radix 10 is correctly rounded, powers of two are rounded half
/// to even, other radices accumulate in doubles exactly as V8 does (inexact past ~2^53, as the
/// spec allows). Radix is ToInt32'd; 0 means detect; outside 2..=36 gives NaN.
pub fn parse_int_radix(s: &str, radix: f64) -> f64 {
    let mut radix = crate::conv::to_i32(radix);
    if radix != 0 && !(2..=36).contains(&radix) {
        return f64::NAN;
    }
    let t = s.trim_start_matches(is_js_whitespace).as_bytes();
    if t.is_empty() {
        return f64::NAN;
    }
    let mut cur = 0;
    let end = t.len();
    let mut negative = false;
    if t[cur] == b'+' || t[cur] == b'-' {
        negative = t[cur] == b'-';
        cur += 1;
        if cur == end {
            return f64::NAN;
        }
    }
    let signed_zero = if negative { -0.0 } else { 0.0 };
    let mut leading_zero = false;
    if radix == 0 {
        radix = 10;
        if t[cur] == b'0' {
            cur += 1;
            if cur == end {
                return signed_zero;
            }
            if t[cur] == b'x' || t[cur] == b'X' {
                radix = 16;
                cur += 1;
                if cur == end {
                    return f64::NAN;
                }
            } else {
                leading_zero = true;
            }
        }
    } else if radix == 16 && t[cur] == b'0' {
        cur += 1;
        if cur == end {
            return signed_zero;
        }
        if t[cur] == b'x' || t[cur] == b'X' {
            cur += 1;
            if cur == end {
                return f64::NAN;
            }
        } else {
            leading_zero = true;
        }
    }
    while t[cur] == b'0' {
        leading_zero = true;
        cur += 1;
        if cur == end {
            return signed_zero;
        }
    }
    let radix = radix as u32;
    if !leading_zero && digit(t[cur], radix).is_none() {
        return f64::NAN;
    }
    let mut n = cur;
    while n < end && digit(t[n], radix).is_some() {
        n += 1;
    }
    let ds = &t[cur..n];
    let result = if radix == 10 {
        if ds.is_empty() {
            0.0
        } else {
            std::str::from_utf8(ds)
                .ok()
                .and_then(|d| d.parse::<f64>().ok())
                .unwrap_or(f64::NAN)
        }
    } else if radix.is_power_of_two() {
        parse_pow2(ds, radix)
    } else {
        parse_generic(ds, radix)
    };
    if negative {
        -result
    } else {
        result
    }
}

/// `InternalStringToIntDouble<radix_log_2>`: exact, rounding half to even on overflow of 53 bits.
fn parse_pow2(ds: &[u8], radix: u32) -> f64 {
    let log2 = radix.trailing_zeros() as i32;
    let mut it = ds.iter().skip_while(|c| **c == b'0').peekable();
    if it.peek().is_none() {
        return 0.0;
    }
    let ds: Vec<u32> = it.map(|&c| digit(c, radix).unwrap_or(0)).collect();
    let mut number: i64 = 0;
    let mut exponent: i32 = 0;
    let mut idx = 0;
    while idx < ds.len() {
        number = number * radix as i64 + ds[idx] as i64;
        let mut overflow = (number >> 53) as i32;
        if overflow != 0 {
            let mut overflow_bits_count = 1;
            while overflow > 1 {
                overflow_bits_count += 1;
                overflow >>= 1;
            }
            let dropped_bits_mask = (1i32 << overflow_bits_count) - 1;
            let dropped_bits = (number as i32) & dropped_bits_mask;
            number >>= overflow_bits_count;
            exponent = overflow_bits_count;
            let mut zero_tail = true;
            for &d in &ds[idx + 1..] {
                zero_tail = zero_tail && d == 0;
                exponent += log2;
            }
            let middle_value = 1i32 << (overflow_bits_count - 1);
            if dropped_bits > middle_value
                || (dropped_bits == middle_value && ((number & 1) != 0 || !zero_tail))
            {
                number += 1; // Rounding up.
            }
            // Rounding up may cause overflow.
            if (number & (1i64 << 53)) != 0 {
                exponent += 1;
                number >>= 1;
            }
            break;
        }
        idx += 1;
    }
    if exponent == 0 {
        number as f64
    } else {
        // `2 ** exponent * number`, rounded once
        libm::scalbn(number as f64, exponent)
    }
}

/// `NumberParseIntHelper::HandleGenericCase`: 32-bit multiply-and-add parts, accumulated in doubles.
fn parse_generic(ds: &[u8], radix: u32) -> f64 {
    const MAXIMUM_MULTIPLIER: u32 = 0xFFFF_FFFF / 36;
    let mut result = 0.0f64;
    let mut idx = 0;
    let mut done = false;
    while !done {
        let mut part: u32 = 0;
        let mut multiplier: u32 = 1;
        loop {
            if idx >= ds.len() {
                done = true;
                break;
            }
            let d = digit(ds[idx], radix).unwrap_or(0);
            let m = multiplier.wrapping_mul(radix);
            if m > MAXIMUM_MULTIPLIER {
                break;
            }
            part = part * radix + d;
            multiplier = m;
            idx += 1;
        }
        result = result * multiplier as f64 + part as f64;
    }
    result
}

/// `Number.prototype.toFixed(digits)` (`digits` in 0..=100).
///
/// ECMA-262: below 1e21, `n` is the integer for which `n / 10^f - x` is closest to zero, the larger
/// one on a tie (half up on the magnitude: the sign is taken off first); at or above 1e21 it is
/// `String(x)`. The digits come from the exact decimal expansion of the double, so a tie is a tie
/// of the binary value (`(0.0625).toFixed(3)` is `0.063`, `(1.005).toFixed(2)` is `1.00`).
pub fn to_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.abs() >= 1e21 {
        return to_js_string(x);
    }
    let (sign, x) = if x < 0.0 { ("-", -x) } else { ("", x.abs()) }; // (abs: -0 has no sign)
                                                                     // a double has at most 1074 fractional digits: this is its exact value
    let exact = format!("{x:.1100}");
    let (int, frac) = exact
        .split_once('.')
        .expect("a fixed precision always has a point");
    let mut ds: Vec<u8> = int.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes()[digits] >= b'5' {
        let mut k = ds.len();
        loop {
            if k == 0 {
                ds.insert(0, b'1');
                break;
            }
            k -= 1;
            if ds[k] == b'9' {
                ds[k] = b'0';
            } else {
                ds[k] += 1;
                break;
            }
        }
    }
    let s = String::from_utf8(ds).expect("ascii digits");
    let (i, f) = s.split_at(s.len() - digits);
    let i = i.trim_start_matches('0');
    let i = if i.is_empty() { "0" } else { i };
    if digits == 0 {
        format!("{sign}{i}")
    } else {
        format!("{sign}{i}.{f}")
    }
}

#[cfg(test)]
mod to_fixed_tests {
    use super::to_fixed;

    #[test]
    fn as_v8() {
        // expectations from Node 22
        let cases: &[(f64, usize, &str)] = &[
            (0.0625, 3, "0.063"),
            (1.005, 2, "1.00"),
            (0.5, 0, "1"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (-0.0, 3, "0.000"),
            (-0.0004, 3, "-0.000"),
            (0.9995, 3, "1.000"),
            (99.9999, 2, "100.00"),
            (0.35, 1, "0.3"),
            (123.456, 1, "123.5"),
            (1e21, 3, "1e+21"),
            (f64::NAN, 2, "NaN"),
        ];
        for &(x, d, want) in cases {
            assert_eq!(to_fixed(x, d), want, "({x}).toFixed({d})");
        }
    }
}
