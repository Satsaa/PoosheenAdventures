//! The canonical text of a number: the shortest digits that read back to the same double, laid out
//! as ECMAScript's `Number::toString` does (plain decimal for 1e-7 <= |x| < 1e21, otherwise
//! `d.ddde±n`; `-0` writes `0`), so a dump reads the same as the TS reference's and as JSON.

/// The canonical text of `x` (`NaN`, `Infinity` and `-Infinity` for the non-finite values).
pub fn number(x: f64) -> String {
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

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn layout() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (f64::NAN, "NaN"),
            (f64::NEG_INFINITY, "-Infinity"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (123456789012.0, "123456789012"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (0.000001, "0.000001"),
            (0.0000015, "0.0000015"),
            (1e-7, "1e-7"),
            (-1.5e-7, "-1.5e-7"),
            (2f64.powi(-25), "2.9802322387695312e-8"),
            (f64::from_bits(1), "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
        ];
        for &(x, want) in cases {
            assert_eq!(number(x), want, "{x:e}");
        }
    }
}
