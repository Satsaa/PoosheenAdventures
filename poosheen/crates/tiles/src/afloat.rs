//! What lies on a liquid: strokes of light, patches, leaves and bubbles. Each is strewn by itself at any pixel, so no
//! water comes back after a few tiles.

use crate::bake::heading;
use crate::noise::{hash, noise, unit};
use crate::paint::Mark;
use core::f32::consts::{PI, TAU};
use core_::Dir8;

/// Tiles a stroke goes while it lasts, on a stream and on still water.
const DRIFT: f32 = 0.9;
const STILL: f32 = 0.12;
/// The noise of a single thing has no need to come back within it.
const WIDE: [f32; 2] = [64.0; 2];

fn along(flow: Option<Dir8>) -> ([f32; 2], f32) {
    flow.map_or(([1.0, 0.0], STILL), |d| (heading(d), DRIFT))
}

/// How far a stroke gets from its place, in pixels: to the sides, up and down.
pub fn sweep(size: f32, px: f32, flow: Option<Dir8>) -> [f32; 3] {
    let ([x, y], drift) = along(flow);
    let long = (0.44 * size + 0.5 * drift) * px + 1.0;
    // Its bow and the dark below it.
    let side = x.abs() * long + y.abs() * 3.0 + 1.0;
    let up = y.abs() * long + x.abs() * 3.0 + 1.0;
    [side, up, up]
}

/// A short bright stroke that grows, drifts with the stream and vanishes, with a dark one below it.
pub fn stroke(
    d: [f32; 2],
    id: u32,
    size: f32,
    px: f32,
    life: f32,
    flow: Option<Dir8>,
) -> Option<Mark> {
    let ([x, y], drift) = along(flow);
    let half = size * px * (0.22 + 0.22 * unit(id, 5)) * libm::sinf(PI * life);
    if half < 1.0 {
        return None;
    }
    // Anywhere between pixels, or all would be of one shape.
    let gone = (life - 0.5) * drift * px;
    let (dx, dy) = (
        d[0] - gone * x + unit(id, 1) - 0.5,
        d[1] - gone * y + unit(id, 2) - 0.5,
    );
    let a = dx * x + dy * y;
    // A slight bow, up at the ends, for still water.
    let bow = if flow.is_none() {
        (a / half).powi(2) * 1.4
    } else {
        0.0
    };
    let b = dy * x - dx * y + bow;
    let wide = if flow.is_some_and(Dir8::diagonal) {
        0.75
    } else {
        0.5
    };
    let shade = if a.abs() < half && b.abs() <= wide {
        if a.abs() < half * 0.5 { 2.0 } else { 1.0 }
    } else if a.abs() < half * 0.8 && (b - 1.5).abs() <= wide {
        -1.0
    } else {
        return None;
    };
    Some(Mark {
        shade,
        ..Mark::default()
    })
}

/// How far a patch reaches from its middle, in tiles. A few of them together make the larger ones.
pub fn blot_size(size: f32) -> f32 {
    (size * 0.55).min(0.36)
}

/// Patches to a tile, of which a share is to be covered though they lie over one another.
pub fn blots(size: f32, cover: f32) -> f32 {
    let r = blot_size(size);
    -libm::logf(1.0 - cover.min(0.95)) / (1.4 * r * r)
}

/// A patch without any straight side, `r` pixels to its farthest, whose edge goes in and out.
pub fn blot([x, y]: [f32; 2], id: u32, r: f32, life: f32) -> Option<Mark> {
    let (sin, cos) = libm::sincosf(TAU * life);
    let (u, v) = (x / r, y / r);
    let n = noise(u + 0.3 * cos, v + 0.3 * sin, 0.8, WIDE, id) * 0.65
        + noise(u, v, 0.35, WIDE, id ^ 5) * 0.35;
    let far = 0.45 + 0.55 * ((n - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0);
    (libm::hypotf(u, v) < far).then(Mark::default)
}

/// Small leaves side by side, a pixel or two each, touching amid the raft and with ever more water between them farther out.
pub fn leaves([x, y]: [f32; 2], id: u32, r: f32) -> Option<Mark> {
    // Each has three pixels by two to lie in, and no row begins where the one above it does.
    let row = (y / 2.0).floor();
    let shift = (unit(hash(row as i32, 1, id), 0) * 3.0).floor();
    let col = ((x + shift) / 3.0).floor();
    let own = hash(col as i32, row as i32, id ^ 0x1eaf);
    let (dx, dy) = (x + shift - col * 3.0, y - row * 2.0);
    let (u, v) = ((col * 3.0 + 1.5 - shift) / r, (row * 2.0 + 1.0) * 1.2 / r);
    let n = noise(u, v, 0.7, WIDE, id) * 0.6 + noise(u, v, 0.3, WIDE, id ^ 9) * 0.4;
    let far = 0.4 + 0.6 * ((n - 0.5) * 2.0 + 0.5).clamp(0.0, 1.0);
    let room = 1.0 - libm::hypotf(u, v) / far;
    if unit(own, 4) > room * 3.0 {
        return None;
    }
    // Amid the raft they touch.
    let tight = unit(own, 6) < room * 1.3;
    let left = if tight || unit(own, 1) < 0.5 {
        0.0
    } else {
        1.0
    };
    let wide = match unit(own, 2) {
        _ if tight => 3.0,
        w if w < 0.7 => 2.0,
        _ => 1.0,
    };
    let high = if tight || unit(own, 3) < 0.45 {
        2.0
    } else {
        1.0
    };
    if dx < left || dx >= left + wide || dy >= high {
        return None;
    }
    let tone = match unit(own, 5) {
        t if t < 0.2 => 1.0,
        t if t < 0.88 => 0.0,
        _ => -1.0,
    };
    // Its side toward us is in shade, unless the next one hides that.
    let side = if tight && unit(own, 7) >= 0.3 {
        0.0
    } else {
        dy
    };
    Some(Mark {
        shade: tone - side,
        solid: true,
        ..Mark::default()
    })
}

/// Gas from the ground: a bright pixel that comes up, lies there and bursts into a ring.
pub fn bubble([x, y]: [f32; 2], life: f32) -> Option<Mark> {
    let away = x.abs() + y.abs();
    let shade = if (0.3..0.7).contains(&life) {
        (away < 0.5).then_some(2.0)
    } else if (0.7..0.85).contains(&life) {
        ((away - 1.0).abs() < 0.5).then_some(if y < 0.0 { 2.0 } else { 1.0 })
    } else {
        None
    }?;
    Some(Mark {
        shade,
        ..Mark::default()
    })
}
