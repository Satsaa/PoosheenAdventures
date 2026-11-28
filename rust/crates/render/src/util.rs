//! Port of `demo/src/render/util.ts`.
//! Small helpers shared by the renderer: hashing, colour maths, easing.
//! (`ctx2d` is a browser call: it belongs to the web crate.)

use jsnum::{imul, math, to_i32, to_u32, ushr};
use std::cell::RefCell;
use std::collections::HashMap;

/// Deterministic hash of an integer pair (+ salt) to [0,1).
pub fn hash2(x: f64, y: f64, s: f64) -> f64 {
    let mut n = imul(f64::from(to_i32(x)), 374761393.0) ^ imul(f64::from(to_i32(y)), 668265263.0) ^ imul(f64::from(to_i32(s)), f64::from(0x27d4eb2d));
    n = imul(f64::from(n ^ to_i32(f64::from(ushr(f64::from(n), 13.0)))), 1274126177.0);
    n ^= to_i32(f64::from(ushr(f64::from(n), 16.0)));
    f64::from(to_u32(f64::from(n))) / 4294967296.0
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
    // (hex.replace('#', ''): the first '#' only)
    let mut h: Vec<u16> = hex.replacen('#', "", 1).encode_utf16().collect();
    if h.len() == 3 {
        h = vec![h[0], h[0], h[1], h[1], h[2], h[2]];
    }
    let n = jsnum::parse_int_radix(&String::from_utf16_lossy(&h[..h.len().min(6)]), 16.0);
    let mut c = [f64::from(jsnum::conv::and(f64::from(jsnum::shr(n, 16.0)), 255.0)), f64::from(jsnum::conv::and(f64::from(jsnum::shr(n, 8.0)), 255.0)), f64::from(jsnum::conv::and(n, 255.0))];
    if !n.is_finite() {
        c = [128.0, 128.0, 128.0];
    }
    RGB_CACHE.with(|m| m.borrow_mut().insert(hex.to_owned(), c));
    c
}

fn rgb_str(c: Rgb, a: f64) -> String {
    let r = clamp(math::round(c[0]), 0.0, 255.0);
    let g = clamp(math::round(c[1]), 0.0, 255.0);
    let b = clamp(math::round(c[2]), 0.0, 255.0);
    let s = jsnum::to_js_string;
    if a >= 1.0 {
        format!("rgb({},{},{})", s(r), s(g), s(b))
    } else {
        format!("rgba({},{},{},{})", s(r), s(g), s(b), jsnum::to_fixed(a, 3))
    }
}

/// Lighten (amt>0) or darken (amt<0) a hex colour; amt in [-1,1]. (`a` is 1 in the TS by default.)
pub fn shade(hex: &str, amt: f64, a: f64) -> String {
    let c = hex_rgb(hex);
    let t = if amt < 0.0 { 0.0 } else { 255.0 };
    let k = math::abs(amt);
    rgb_str([c[0] + (t - c[0]) * k, c[1] + (t - c[1]) * k, c[2] + (t - c[2]) * k], a)
}

pub const FONT: &str = "'Space Grotesk', 'Inter', system-ui, sans-serif";
