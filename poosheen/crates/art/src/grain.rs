//! Small relief and paint across a surface. It lives in the space of the shape, so it goes where the shape
//! goes, and it comes in clusters of pixels rather than as noise.

use crate::shape::around;
use crate::vec::hash;
use content::model::{Grain, Shape, V3};
use std::sync::LazyLock;

/// What grain does to one point: steps along the ramp, and how far the surface leans, in the shape's space.
#[derive(Clone, Copy, Debug, Default)]
pub struct Relief {
    pub tone: f32,
    pub lean: V3,
}

/// Middles are the same every so many cells, far enough apart not to be seen.
const AROUND: usize = 16;
const CELLS: usize = AROUND * AROUND * AROUND;

/// Where the middle of each cell is, and a number for it. Looked up millions of times.
static MIDDLES: LazyLock<Box<[(V3, u32); CELLS]>> = LazyLock::new(|| {
    let n = AROUND as i32;
    (0..n * n * n)
        .map(|i| {
            let h = hash(i % n, i / n % n, i / n / n);
            let at =
                std::array::from_fn(|k| 0.5 + ((h >> (8 * k) & 255) as f32 / 255.0 - 0.5) * 0.6);
            (at, h >> 7)
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
});

/// Rounded down. The usual way calls a library on processors taken at their least, millions of times.
fn floor(v: f32) -> i32 {
    let i = v as i32;
    i - i32::from(v < i as f32)
}

/// A corner of the eight cells around a point, and the middle in it.
#[inline(always)]
fn middle(middles: &[(V3, u32); CELLS], base: [i32; 3], i: i32, p: V3) -> (f32, V3, u32) {
    let c = [
        base[0] + (i & 1),
        base[1] + (i >> 1 & 1),
        base[2] + (i >> 2),
    ];
    let [x, y, z] = c.map(|v| v as usize % AROUND);
    let (at, h) = middles[(z * AROUND + y) * AROUND + x];
    let off: V3 = std::array::from_fn(|k| c[k] as f32 + at[k] - p[k]);
    (off[0] * off[0] + off[1] * off[1] + off[2] * off[2], off, h)
}

/// The nearest of the scattered middles around `p`, and what is left of the way to the second nearest.
/// `p` counts in cells.
fn scattered(p: V3) -> (f32, f32, u32, V3) {
    let middles = &**MIDDLES;
    let base = p.map(|v| floor(v - 0.5));
    let (mut near, mut second, mut id, mut to) = (9.0f32, 9.0f32, 0, [0.0; 3]);
    for i in 0..8 {
        let (d, off, h) = middle(middles, base, i, p);
        if d < near {
            (second, near, id, to) = (near, d, h, off);
        } else {
            second = second.min(d);
        }
    }
    (near.sqrt(), second.sqrt(), id, to)
}

/// How far a grain can stand out from its shape, in tiles.
pub fn stands_out(grain: Option<Grain>) -> f32 {
    match grain {
        Some(Grain::Leaves(size)) => size * 0.42,
        _ => 0.0,
    }
}

/// How far it stands out here.
pub fn lift(grain: Option<Grain>, p: V3) -> f32 {
    match grain {
        Some(Grain::Leaves(size)) => {
            let p = p.map(|v| v / size);
            let base = p.map(|v| floor(v - 0.5));
            let middles = &**MIDDLES;
            // Only how near the nearest is.
            let near = (0..8)
                .fold(9.0f32, |n, i| n.min(middle(middles, base, i, p).0))
                .sqrt();
            size * 0.42 * (1.0 - near * near * 1.6).max(0.0)
        }
        _ => 0.0,
    }
}

/// Along the longest side of a shape, across it, and through it, by the way the surface faces.
fn laid(shape: &Shape, facing: V3) -> (usize, usize) {
    let (lo, hi) = around(shape);
    let size: V3 = std::array::from_fn(|i| hi[i] - lo[i]);
    let along = (0..3).fold(2, |a, i| if size[i] > size[a] + 1e-4 { i } else { a });
    let (b, c) = ((along + 1) % 3, (along + 2) % 3);
    let across = if facing[b].abs() > facing[c].abs() {
        c
    } else {
        b
    };
    (along, across)
}

/// `pixel` is the size of one in the shape's space.
pub fn relief(grain: Grain, shape: &Shape, p: V3, facing: V3, pixel: f32) -> Relief {
    let mut out = Relief::default();
    match grain {
        Grain::Fur(size) => {
            let s = size.max(pixel);
            // Short strokes that hang down, every other column shifted.
            let column = [(p[0] / s).floor() as i32, (p[1] / s).floor() as i32];
            let shift = (hash(column[0], column[1], 7) & 255) as f32 / 255.0;
            let row = (p[2] / (s * 2.6) + shift).floor() as i32;
            match hash(column[0], column[1], row) >> 8 & 63 {
                0..=2 => out.tone = -1.0,
                3 => out.tone = 1.0,
                _ => {}
            }
        }
        Grain::Scales(size) => {
            let s = size.max(pixel * 3.0);
            let around = if facing[0].abs() > facing[1].abs() {
                p[1]
            } else {
                p[0]
            };
            let row = (p[2] / (s * 0.75)).floor();
            let x = around / s + if row as i32 & 1 == 0 { 0.0 } else { 0.5 };
            let fx = x - x.floor() - 0.5;
            let fz = p[2] / (s * 0.75) - row;
            // The rim of a scale is an arc over the row below.
            let rim = fz - fx * fx * 1.8;
            if rim < pixel / (s * 0.75) * 0.9 {
                out.tone = -1.0;
            } else if rim > 0.75 && fx < 0.0 {
                out.tone = 1.0;
            }
        }
        Grain::Wood(size) => {
            let s = size.max(pixel);
            let (along, across) = laid(shape, facing);
            let other = 3 - along - across;
            let track = (p[across] / s).floor() as i32 * 31 + (p[other] / (s * 4.0)).floor() as i32;
            let shift = (hash(track, 3, 1) & 255) as f32 / 255.0;
            let piece = (p[along] / (s * 5.0) + shift).floor() as i32;
            match hash(track, piece, 5) >> 6 & 7 {
                0 | 1 => out.tone = -1.0,
                2 => out.tone = 1.0,
                _ => {}
            }
        }
        Grain::Planks(size) => {
            let (_, across) = laid(shape, facing);
            // Boards of a pixel or two are only noise: fewer and wider ones then.
            let size = if size < pixel * 3.5 { size * 2.0 } else { size };
            let board = p[across] / size + 0.5;
            let edge = (board - board.floor()).min(1.0 - (board - board.floor())) * size;
            let (lo, hi) = around(shape);
            let rim = (hi[across] - p[across]).min(p[across] - lo[across]);
            if edge < pixel * 0.55 && rim > size * 0.3 {
                out.tone = -2.0;
            } else {
                out = relief(Grain::Wood(size * 0.3), shape, p, facing, pixel);
                if hash(board.floor() as i32, 11, 2) & 3 == 0 && out.tone == 0.0 {
                    out.tone = -0.5;
                }
            }
        }
        Grain::Rock(size) => {
            let (near, second, id, _) = scattered(p.map(|v| v / size));
            // Facets: each leans its own way.
            for k in 0..3 {
                out.lean[k] = ((id >> (5 * k) & 31) as f32 / 31.0 - 0.5) * 0.9;
            }
            if (second - near) * size < pixel * 0.7 && id & 3 != 0 {
                out.tone = -1.0;
            }
        }
        Grain::Weave(size) => {
            let s = size.max(pixel);
            let around = if facing[0].abs() > facing[1].abs() {
                p[1]
            } else {
                p[0]
            };
            let (a, b) = ((around / s).floor() as i32, (p[2] / s).floor() as i32);
            if (a + 2 * b).rem_euclid(4) == 0 {
                out.tone = -1.0;
            }
        }
        Grain::Hammered(size) => {
            let (near, second, id, to) = scattered(p.map(|v| v / size.max(pixel * 2.0)));
            // Each dent is a little hollow: its sides lean in, so light breaks on it instead of on a line.
            for k in 0..3 {
                out.lean[k] = to[k] * 0.55;
            }
            if second - near < 0.12 && id & 3 == 0 {
                out.tone = 1.0;
            }
        }
        Grain::Folded(size) => {
            let s = size.max(pixel * 1.5);
            let (along, across) = laid(shape, facing);
            // The folds run across, and bend as they go.
            let bend = |v: f32| (v - v.floor() - 0.5).abs() * 4.0 - 1.0;
            let wave = p[along] / s + bend(p[across] / (s * 3.0)) * 0.8;
            let wave = wave + bend(p[along] / (s * 7.0)) * 0.7;
            match (wave.floor() as i32).rem_euclid(3) {
                0 => out.tone = -1.0,
                1 => {}
                _ => out.tone = 0.5,
            }
        }
        Grain::Facets(size) => {
            let (near, second, id, _) = scattered(p.map(|v| v / size.max(pixel * 2.5)));
            for k in 0..3 {
                out.lean[k] = ((id >> (5 * k) & 31) as f32 / 31.0 - 0.5) * 1.5;
            }
            out.tone = [-1.0, 0.0, 0.0, 1.0][(id >> 16 & 3) as usize];
            if (second - near) * size < pixel * 0.6 && id & 1 == 0 {
                out.tone = 2.0;
            }
        }
        Grain::Leather(size) => {
            let (near, second, id, _) = scattered(p.map(|v| v / size.max(pixel * 2.5)));
            if (second - near) * size < pixel * 0.5 && id & 1 == 0 {
                out.tone = -1.0;
            }
            for k in 0..3 {
                out.lean[k] = ((id >> (5 * k) & 31) as f32 / 31.0 - 0.5) * 0.25;
            }
        }
        Grain::Leaves(size) => {
            let (near, second, id, to) = scattered(p.map(|v| v / size));
            // Each tuft is lit on its upper side and dark where it dips under the next.
            out.tone = match id & 7 {
                0 | 1 => -1.0,
                2 => 1.0,
                _ => 0.0,
            };
            if second - near < 0.16 && to[2] > 0.0 {
                out.tone -= 1.0;
            }
        }
    }
    out
}

/// Bilinear taps on a material-space grid, box filtered to the requested
/// mip level. A block of N samples has its centre at (N-1)/2 in base texels.
/// Project every tap onto the tangent plane of the current skin so adjacent
/// materials, painted details and empty space never leak into a sample.
fn level(grain: Grain, shape: &Shape, p: V3, facing: V3, pixel: f32, mip: u32) -> Relief {
    let w = (0..3).fold(0, |a, b| {
        if facing[b].abs() > facing[a].abs() {
            b
        } else {
            a
        }
    });
    if facing[w].abs() < 1e-5 {
        return relief(grain, shape, p, facing, pixel);
    }
    let (u, v) = ((w + 1) % 3, (w + 2) % 3);
    let count = 1u32 << mip;
    let width = count as f32;
    let center = 0.5 * (width - 1.0);
    let [x, y] = [u, v].map(|i| ((p[i] / pixel - center) / width).rem_euclid(1.0));
    let mut out = Relief::default();
    for (du, wx) in [(-x, 1.0 - x), (1.0 - x, x)] {
        for (dv, wy) in [(-y, 1.0 - y), (1.0 - y, y)] {
            let weight = wx * wy / (width * width);
            for j in 0..count {
                let dy = dv * width + (j as f32 - center);
                for i in 0..count {
                    let dx = du * width + (i as f32 - center);
                    let mut at = p;
                    at[u] += pixel * dx;
                    at[v] += pixel * dy;
                    at[w] -= pixel * (dx * facing[u] + dy * facing[v]) / facing[w];
                    let r = relief(grain, shape, at, facing, pixel);
                    out.tone += weight * r.tone;
                    for k in 0..3 {
                        out.lean[k] += weight * r.lean[k];
                    }
                }
            }
        }
    }
    out
}

/// Blend neighbouring mip levels before light and palette selection. The
/// preview uses a four-level chain, from single samples to 8x8 patches.
pub fn trilinear(grain: Grain, shape: &Shape, p: V3, facing: V3, pixel: f32, lod: f32) -> Relief {
    let lod = lod.clamp(0.0, 3.0);
    let lower = lod as u32;
    let mix = lod - lower as f32;
    let a = level(grain, shape, p, facing, pixel, lower);
    if mix == 0.0 {
        return a;
    }
    let b = level(grain, shape, p, facing, pixel, lower + 1);
    Relief {
        tone: a.tone + (b.tone - a.tone) * mix,
        lean: std::array::from_fn(|i| a.lean[i] + (b.lean[i] - a.lean[i]) * mix),
    }
}
