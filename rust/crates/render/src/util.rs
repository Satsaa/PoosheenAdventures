//! Port of `demo/src/render/util.ts`.
//! Small helpers shared by the renderer: hashing, colour maths, easing.
//! (`ctx2d` is a browser call: it belongs to the web crate.)

use std::cell::RefCell;
use std::collections::HashMap;

/// Deterministic hash of an integer pair (+ salt) to [0,1).
pub fn hash2(x: f64, y: f64, s: f64) -> f64 {
    // the low 32 bits of the integer part, so large salts still differ
    let int = |v: f64| v as i64 as u32;
    let mut n = int(x).wrapping_mul(374761393) ^ int(y).wrapping_mul(668265263) ^ int(s).wrapping_mul(0x27d4eb2d);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    f64::from(n) / 4294967296.0
}

pub fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub type Rgb = [f64; 3];

thread_local! {
    // (only looked up, never iterated)
    static RGB_CACHE: RefCell<HashMap<String, Rgb>> = RefCell::new(HashMap::new());
}

pub fn hex_rgb(hex: &str) -> Rgb {
    if let Some(c) = RGB_CACHE.with(|m| m.borrow().get(hex).copied()) {
        return c;
    }
    // "#rgb" or "#rrggbb": the leading hex digits of the first six, grey if there are none
    let h = hex.replacen('#', "", 1);
    let h: String = if h.chars().count() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.chars().take(6).collect() };
    let digits = &h[..h.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(h.len())];
    let c = u32::from_str_radix(digits, 16).map_or([128.0; 3], |n| [f64::from((n >> 16) & 255), f64::from((n >> 8) & 255), f64::from(n & 255)]);
    RGB_CACHE.with(|m| m.borrow_mut().insert(hex.to_owned(), c));
    c
}

fn rgb_str(c: Rgb, a: f64) -> String {
    let r = clamp((c[0] + 0.5).floor(), 0.0, 255.0);
    let g = clamp((c[1] + 0.5).floor(), 0.0, 255.0);
    let b = clamp((c[2] + 0.5).floor(), 0.0, 255.0);
    if a >= 1.0 {
        format!("rgb({r},{g},{b})")
    } else {
        format!("rgba({r},{g},{b},{a:.3})")
    }
}

/// Lighten (amt>0) or darken (amt<0) a hex colour; amt in [-1,1]. (`a` is 1 in the TS by default.)
pub fn shade(hex: &str, amt: f64, a: f64) -> String {
    let c = hex_rgb(hex);
    let t = if amt < 0.0 { 0.0 } else { 255.0 };
    let k = amt.abs();
    rgb_str([c[0] + (t - c[0]) * k, c[1] + (t - c[1]) * k, c[2] + (t - c[2]) * k], a)
}

pub const FONT: &str = "'Space Grotesk', 'Inter', system-ui, sans-serif";
