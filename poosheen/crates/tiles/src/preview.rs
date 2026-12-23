//! An area composed on the CPU, to look at pieces without a renderer.

use crate::key::Layer;
use crate::{CHUNK, Tileset};
use art::preview::{Sky, lit};
use art::{Palette, Texel, sheet::Cover};
use core_::{Area, Point};
use std::collections::BTreeSet;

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
    all.retain(|i| i.layer <= last);
    let shown: BTreeSet<u32> = all.iter().map(|i| i.piece).collect();
    set.bake_if(|i, _| shown.contains(&i));
    all.sort_by_key(|i| (i.layer, i.order));
    let (w, h) = (area.w * set.px(), area.h * set.px());
    let mut c = Canvas {
        w,
        h,
        texels: vec![Texel::default(); (w * h) as usize],
        ground: vec![0; (w * h) as usize],
    };
    for i in &all {
        let Some(piece) = set.piece(i.piece) else {
            continue;
        };
        let n = piece.frames.len();
        let time = time + f32::from(i.ahead) / 64.0;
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

/// Colors under the light of `art::preview`, which the renderer follows. No cast shadows.
pub fn light(c: &Canvas, palette: &Palette, sky: &Sky) -> Vec<[u8; 4]> {
    c.texels
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if t.cover == Cover::None {
                return [13, 9, 24, 255];
            }
            let (x, y) = (i as i32 % c.w, i as i32 / c.w);
            let at = [x as f32, y as f32, f32::from(t.height)];
            let [r, g, b] =
                lit(t, at, palette, sky, &[]).map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
            [r, g, b, 255]
        })
        .collect()
}
