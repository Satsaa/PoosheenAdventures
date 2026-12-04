//! The base tile (`tileset.js` `surfaceOf`, `bakeTile`; `geometry.js` `texel`
//! and its rock bedding), unrelieved.
use crate::geometry::{Ground, Tile};
use crate::js::{clamp8, hypot, max as jmax, min as jmin, round};
use crate::Sector;
use std::f64::consts::PI;

use crate::geometry::JOIN_REACH;

/// A sector at one texel, with the wall's band.
#[derive(Clone, Copy)]
pub struct Surface {
    pub s: Sector,
    pub band: i32,
}

pub fn surface_of(tile: &Tile, u: f64, v: f64) -> Surface {
    let sector = if u >= v {
        if u + v >= 1.0 {
            1
        } else {
            0
        }
    } else if u + v >= 1.0 {
        2
    } else {
        3
    };
    let s = tile.sectors[sector];
    if !s.wall {
        return Surface { s, band: 0 };
    }
    let z = (s.offset as f64 + s.nx as f64 * u + s.ny as f64 * v) * 16.0 / s.depth as f64;
    // Match the half-open polygon convention on an exact band boundary.
    let band = if s.nx < 0 || (s.nx == 0 && s.ny < 0) { z.ceil() - 1.0 } else { z.floor() };
    Surface { s, band: band.clamp(0.0, 15.0) as i32 }
}

pub(super) const ROCK: [[f64; 3]; 8] = [
    [0x3c as f64, 0x30 as f64, 0x28 as f64],
    [0x58 as f64, 0x41 as f64, 0x2e as f64],
    [0x72 as f64, 0x52 as f64, 0x39 as f64],
    [0x88 as f64, 0x69 as f64, 0x44 as f64],
    [0x71 as f64, 0x53 as f64, 0x38 as f64],
    [0xa1 as f64, 0x80 as f64, 0x53 as f64],
    [0xb8 as f64, 0x97 as f64, 0x66 as f64],
    [0x81 as f64, 0x68 as f64, 0x49 as f64],
];
const STONE: [usize; 16] = [0, 1, 1, 2, 2, 3, 2, 2, 4, 4, 5, 5, 3, 5, 6, 7];
// A complete two-storey face, sampled in uninterrupted tile units across its
// middle. Only its exposed bottom and top have a foot shadow or crown.
const TALL_STONE: [usize; 32] = [0, 1, 1, 2, 2, 3, 2, 2, 4, 4, 3, 5, 5, 4, 3, 3, 3, 2, 2, 4, 3, 5, 2, 2, 4, 4, 5, 5, 3, 5, 6, 7];
const TONES: [usize; 8] = [0, 2, 4, 1, 7, 3, 5, 6]; // rock palette sorted from recess to highlight

fn noise(x: i32, y: i32) -> f64 {
    let mut z = ((x ^ 1479) as u32).wrapping_mul(1597334677) ^ ((y ^ 829) as u32).wrapping_mul(3812015801);
    z = (z ^ (z >> 16)).wrapping_mul(2246822507);
    (z ^ (z >> 13)) as f64 / 4294967296.0
}

// Four shared corner samples give straight runs different bed profiles while
// matching the stone and the ground contact across each tile edge.
pub fn edge_variation(tile: &Tile, u: f64, v: f64) -> f64 {
    let flags = tile.corners;
    let x = u * u * (3.0 - 2.0 * u);
    let y = v * v * (3.0 - 2.0 * v);
    let bit = |k: u8| ((flags >> k) & 1) as f64;
    let a = bit(0) * (1.0 - x) + bit(1) * x;
    let b = bit(2) * (1.0 - x) + bit(3) * x;
    2.0 * (a + (b - a) * y) - 1.0
}

pub fn joint_weight(tile: &Tile, u: f64, v: f64, level: i32) -> f64 {
    let mut distance = JOIN_REACH;
    for join in &tile.contacts {
        if join.level != level {
            continue;
        }
        let (along, across) = if join.axis == 0 { (u, v) } else { (v, u) };
        let slope = join.slope;
        let projection = (along + slope * (across - join.line)) / (1.0 + slope * slope);
        let nearest = jmax(join.lo, jmin(join.hi, projection));
        distance = jmin(distance, hypot(along - nearest, across - join.line - slope * nearest));
    }
    let t = distance / JOIN_REACH;
    1.0 - t * t * (3.0 - 2.0 * t)
}

fn tone_index(stone: usize) -> f64 {
    TONES.iter().position(|&t| t == stone).unwrap() as f64
}

fn joint_shade(upper_half: bool, height: f64, wave: f64, weight: f64) -> usize {
    let step = round(16.0 * height - 0.5 + wave + 1.6 * weight);
    let local = STONE[step.clamp(0.0, 15.0) as usize];
    if weight == 0.0 {
        return local;
    }
    let full = TALL_STONE[(if upper_half { 16.0 } else { 0.0 } + step).clamp(0.0, 31.0) as usize];
    // Quantize the terminating ledge to the same stone palette as the facing.
    TONES[round(tone_index(local) * (1.0 - weight) + tone_index(full) * weight) as usize]
}

/// `texel(tile, point, x, y, rx, ry, false)`.
pub fn texel(tile: &Tile, s: &Sector, x: f64, y: f64, rx: i32, ry: i32) -> [f64; 3] {
    let height = if s.wall {
        (s.offset as f64 + s.nx as f64 * x + s.ny as f64 * y) / s.depth as f64
    } else {
        0.0
    };
    texel_at_height(tile, s, x, y, rx, ry, height)
}

pub(super) fn texel_at_height(tile: &Tile, s: &Sector, x: f64, y: f64, rx: i32, ry: i32, height: f64) -> [f64; 3] {
    let variant = tile.variant as i32;
    let grain = noise(rx + 37 * variant, ry + 67 * variant);
    // Periodic edge profiles carry the bedding across cardinal and diagonal tiles.
    let turn = 2.0 * PI;
    let broad = libm::sin(turn * x + libm::sin(turn * y)) + libm::cos(turn * (x + y));
    if s.wall {
        let wave = libm::sin(turn * (x + y) + 0.65 * libm::sin(turn * (x - y)));
        let top = joint_weight(tile, x, y, s.level);
        let bottom = joint_weight(tile, x, y, s.level - 1);
        let upper_half = bottom > top || (bottom == top && height < 0.5);
        // The beds meet at the toe and crest, even where one face turns into another.
        let inset = (4.0 * height.min(1.0 - height)).clamp(0.0, 1.0);
        let shade = joint_shade(upper_half, height, (wave * 0.75 + edge_variation(tile, x, y) * 0.72) * inset, jmax(top, bottom));
        let light = (grain - 0.5) * 8.0 + broad * 1.6;
        return ROCK[shade].map(|c| c + light);
    }
    let grass = s.lower() && tile.low == Ground::Grass;
    let base: [f64; 3] = if grass { [91.0, 137.0, 71.0] } else { [185.0, 159.0, 107.0] };
    let fleck = if grain > 0.962 {
        if grass {
            11.0
        } else {
            16.0
        }
    } else if grain < 0.035 {
        -13.0
    } else {
        0.0
    };
    base.map(|c| c + (grain - 0.5) * 9.0 + broad * 2.2 + fleck)
}

/// `bakeTile(tile, size, 0)`: opaque RGBA.
pub fn bake_base(tile: &Tile, size: usize) -> Vec<u8> {
    let mut pixels = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let u = (x as f64 + 0.5) / size as f64;
            let v = (y as f64 + 0.5) / size as f64;
            let point = surface_of(tile, u, v);
            let color = texel(tile, &point.s, u, v, x as i32, y as i32);
            let i = 4 * (y * size + x);
            pixels[i] = clamp8(color[0]);
            pixels[i + 1] = clamp8(color[1]);
            pixels[i + 2] = clamp8(color[2]);
            pixels[i + 3] = 255;
        }
    }
    pixels
}
