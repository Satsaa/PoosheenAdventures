//! An area composed on the CPU with one plain sun, to look at pieces without a renderer. Not the game's light.

use crate::key::Layer;
use crate::{CHUNK, Tileset};
use art::{Palette, Texel, sheet::Cover};
use core_::{Area, Point};

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub texels: Vec<Texel>,
    /// How many pieces of the ground layer cover each pixel.
    pub ground: Vec<u8>,
}

/// Draws the whole area at `time` seconds, up to and including `last`.
pub fn compose(set: &mut Tileset, area: &Area, time: f32, last: Layer) -> Canvas {
    let mut all = Vec::new();
    for y in 0..=(area.h - 1) / CHUNK {
        for x in 0..=(area.w - 1) / CHUNK {
            all.extend(set.lay(area, Point::new(x, y)));
        }
    }
    set.bake();
    all.sort_by_key(|i| (i.layer, i.order));
    let (w, h) = (area.w * set.px(), area.h * set.px());
    let mut c = Canvas {
        w,
        h,
        texels: vec![Texel::default(); (w * h) as usize],
        ground: vec![0; (w * h) as usize],
    };
    for i in all.iter().filter(|i| i.layer <= last) {
        let Some(piece) = set.piece(i.piece) else {
            continue;
        };
        let n = piece.frames.len();
        let frame = (time / piece.seconds * n as f32) as usize % n;
        let b = &piece.frames[frame];
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                let t = b.texels[(y * i32::from(b.w) + x) as usize];
                let (px, py) = (i.x - b.pivot.x + x, i.y - b.pivot.y + y);
                if t.cover == Cover::None || px < 0 || py < 0 || px >= w || py >= h {
                    continue;
                }
                let at = (py * w + px) as usize;
                c.texels[at] = t;
                if i.layer == Layer::Ground {
                    c.ground[at] += 1;
                }
            }
        }
    }
    c
}

/// Colors under an afternoon sun: whole steps along the ramp, by how squarely it is met.
pub fn light(c: &Canvas, palette: &Palette) -> Vec<[u8; 4]> {
    const SUN: [f32; 3] = [-0.5, 0.18, 0.85];
    c.texels
        .iter()
        .map(|t| {
            let row = &palette.rows[u16::from_le_bytes(t.ramp) as usize % palette.rows.len()];
            match t.cover {
                Cover::None => [13, 9, 24, 255],
                Cover::Line => row[Palette::STEPS],
                Cover::Full => {
                    let n = t.normal.map(|v| (f32::from(v) - 128.0) / 127.0);
                    let met = n[0] * SUN[0] + n[1] * SUN[1] + n[2] * SUN[2];
                    let by = ((met - SUN[2]) / 0.3).round().clamp(-2.0, 1.0);
                    let step = (f32::from(t.tone) / 255.0 * 6.0).round() + by;
                    row[step.clamp(0.0, 6.0) as usize]
                }
            }
        })
        .collect()
}
