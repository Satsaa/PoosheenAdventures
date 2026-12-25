//! Lines in dry ground: cracks, and what the wind draws in sand and snow. Each is strewn by itself at any pixel, so no
//! ground comes back after a few tiles.

use crate::noise::{hash, noise, unit};
use crate::paint::Mark;
use core::f32::consts::TAU;

/// The noise of a single line has no need to come back within it.
const WIDE: [f32; 2] = [64.0; 2];
/// Straight pieces of a crack.
const PIECES: usize = 6;

/// How far a crack gets from its middle, in pixels.
fn far(size: f32, px: f32) -> f32 {
    (size * 0.7).min(0.8) * px
}

/// How far a crack gets from its place, in pixels: to the sides, up and down.
pub fn crack_reach(size: f32, px: f32) -> [f32; 3] {
    let r = far(size, px) * 1.04 + 1.0;
    // With its lit lip.
    [r, r, r + 1.0]
}

/// A dark line that turns at every step and forks once, any way across the ground, with a lit lip below it.
pub fn crack([x, y]: [f32; 2], id: u32, size: f32, px: f32) -> Option<Mark> {
    let r = far(size, px) * (0.7 + 0.3 * unit(id, 1));
    let (sin, cos) = libm::sincosf(TAU * unit(id, 2));
    // Along its way and across it.
    let node = |k: usize| {
        let side = if k == 0 || k == PIECES { 0.2 } else { 0.5 };
        [
            r * (k as f32 / PIECES as f32 * 2.0 - 1.0),
            r * side * (unit(id, 10 + k as u32) - 0.5),
        ]
    };
    let from = node(PIECES / 2 + (unit(id, 3) * 2.0) as usize);
    let side = if unit(id, 4) < 0.5 { -1.0 } else { 1.0 };
    let fork = [
        from[0] + r * (0.2 + 0.2 * unit(id, 5)),
        from[1] + side * r * (0.3 + 0.2 * unit(id, 6)),
    ];
    let on = |x: f32, y: f32| {
        let at = [x * cos + y * sin, y * cos - x * sin];
        (0..PIECES).any(|k| beside(at, node(k), node(k + 1)) < 0.55)
            || beside(at, from, fork) < 0.55
    };
    lipped(on(x, y), || on(x, y - 1.0), 1.5)
}

/// How far a place is from the line between two others.
fn beside(at: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (way, to) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
    let long = (way[0] * way[0] + way[1] * way[1]).max(1e-6);
    let t = ((to[0] * way[0] + to[1] * way[1]) / long).clamp(0.0, 1.0);
    libm::hypotf(to[0] - way[0] * t, to[1] - way[1] * t)
}

/// How far a ripple gets from its place, in pixels: to the sides, up and down.
pub fn ripple_reach(size: f32, px: f32) -> [f32; 3] {
    let up = size * 0.2 * px + 1.0;
    [size * px + 1.0, up, up + 1.0]
}

/// A line from west to east that rises and falls a little, lit below.
pub fn ripple([x, y]: [f32; 2], id: u32, size: f32, px: f32) -> Option<Mark> {
    let half = size * px * (0.5 + 0.5 * unit(id, 1));
    let bent = |x: f32| {
        let n = noise(
            x / (size * px) + 8.0,
            0.5,
            0.8,
            WIDE,
            hash(id as i32, 2, 0x21b),
        );
        ((n - 0.5) * 0.4 * size * px).round()
    };
    let on = |x: f32, y: f32| x.abs() < half && (y - bent(x)).abs() < 0.5;
    lipped(on(x, y), || on(x, y - 1.0), 1.0)
}

/// Dark where the line is, and light on the pixel below it.
fn lipped(on: bool, above: impl Fn() -> bool, dark: f32) -> Option<Mark> {
    let shade = if on {
        -dark
    } else if above() {
        1.0
    } else {
        return None;
    };
    Some(Mark {
        shade,
        ..Mark::default()
    })
}
