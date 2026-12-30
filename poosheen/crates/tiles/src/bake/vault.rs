//! Streams through a wall. Distances run across the whole opening, in tiles,
//! and from the back of the rock out toward the room.

use super::{FLAT, Stock, line};
use crate::key::{Phase, Rim, WHOLE, Wall};
use crate::noise::{hash, noise, unit, wave};
use art::Bitmap;
use core_::Dir8;

/// The piece of cliff a spring took the place of.
pub(super) fn spring(material: u16, (phase, drift): Phase) -> Wall {
    Wall {
        material,
        face: Dir8::S,
        row: 0,
        depth: 1,
        units: 1,
        phase,
        drift,
        lies: 0,
        north: None,
        top: Rim::Ends,
        foot: Rim::Ends,
        mix: None,
        mitre: 0,
        turns: Default::default(),
        mouth: None,
        mask: WHOLE,
    }
}

impl Stock {
    pub(super) fn cliff(&self, w: &Wall) -> Bitmap {
        if self.coursed(w.material) {
            self.tile(w.mask, |x, y| self.wall_texel(w, x, y))
        } else {
            self.rock_wall(w)
        }
    }

    pub(super) fn vault(
        &self,
        w: &Wall,
        cliff: &Bitmap,
        liquid: u16,
        run: Phase,
        spring: bool,
        time: f32,
    ) -> Bitmap {
        let p = self.px as f32;
        let width = 1.0 + f32::from(run.0) + f32::from(run.1);
        // Keep the seed of the first tile even across a wrap of the wall.
        let step = if matches!(w.face, Dir8::S | Dir8::W) {
            1
        } else {
            -1
        };
        let start = i32::from(w.phase) - step * i32::from(run.0);
        let seed = hash(start.rem_euclid(8), w.drift.into(), 0x7d2 ^ w.face as u32);
        let back = self.px - 1;
        self.tile(w.mask, |x, y| {
            let (across, out) = match w.face {
                Dir8::S => (x, y),
                Dir8::N => (back - x, back - y),
                Dir8::W => (y, back - x),
                _ => (back - y, x),
            };
            let u = (across as f32 + 0.5) / p + f32::from(run.0);
            let v = (out as f32 + 0.5) / p;
            let side = u.min(width - u);
            let bend = 1.0 - 2.0 * side / width;
            let chip = |size| noise(u, v, size, [8.0; 2], seed) - 0.5;
            let rough = 0.21 * chip(0.31) + 0.09 * chip(0.10);
            // The rock projects down in teeth. Its sides spread apart at
            // the waterline, with a much narrower cleft up near the roof.
            let arch = 0.17 + 0.47 * bend * bend + rough;
            let bank = side - (1.0 - v) * (0.32 + rough) - 0.055;
            let inside = (v - arch).min(bank);
            let mut stone = cliff.texels[(y * self.px + x) as usize];
            if inside < 0.0 {
                if inside > -0.07 - rough * 0.35 {
                    stone.tone = stone.tone.saturating_sub(85);
                }
                return stone;
            }
            // Looking into a tunnel one sees black above the distant water.
            // Looking down over its near edge the stream vanishes directly
            // under the overhang, following the curve of the rock.
            let high = match w.face {
                Dir8::S if spring => 0.32,
                Dir8::S => 0.54,
                Dir8::N => 0.0,
                _ => 0.32,
            };
            let pool = high + 0.21 * bend * bend + 0.06 * wave(u, 0.38, 8.0, seed ^ 1);
            let depth = (v - pool).min(inside - 1.0 / p);
            if depth <= 0.0 {
                return line(self.wall_ramp(w.material), &FLAT);
            }
            let mut water = if spring {
                self.fall_texel(liquid, w.face, (w.phase, w.drift), x, y, time)
            } else {
                self.liquid_texel(liquid, x, y)
            };
            let mut light = 0;
            if spring {
                // Slivers of spray run down the foremost strands and the
                // two flanks of the curtain, breaking up before the foam.
                let spray = noise(u, (v - time) * 0.24, 0.06, [8.0, 0.24], seed ^ 2);
                if spray > 0.75 || bank < 0.07 + 0.09 * spray {
                    light = if spray > 0.57 { 85 } else { 42 };
                }
                // A few single pixels thrown up by the impact. Each follows
                // its own arc and starts over hidden in the froth.
                if v > 0.6 && self.foam(liquid).is_some() {
                    let k = (u / 0.37).floor();
                    let id = hash(k as i32, 0, seed ^ 5);
                    let t = (time + unit(id, 0)).fract();
                    let across = (k + 0.5) * 0.37 + (unit(id, 1) - 0.5) * 0.28 * t;
                    let up = (0.18 + 0.20 * unit(id, 2)) * 4.0 * t * (1.0 - t);
                    if (u - across).abs() * p < 0.5 && (1.0 - v - up).abs() * p < 0.5 {
                        light = 255;
                    }
                }
            } else {
                // Broken ripples bow toward the dark. Streams cross a room
                // from north to south or west to east.
                let phase = v - 0.22 * bend * bend + 0.04 * wave(u, 0.32, 8.0, seed ^ 3);
                let current = if matches!(w.face, Dir8::S | Dir8::E) {
                    -time
                } else {
                    time
                };
                let ring = (phase / 0.24 + current).rem_euclid(1.0) * 0.24 * p;
                let glint = noise(u, phase, 0.17, [8.0; 2], seed ^ 4);
                if ring < 1.0 && glint > 0.48 && v < 0.97 {
                    light = if glint > 0.70 { 85 } else { 42 };
                }
            }
            // Bands of shadow follow the submerged rock, reaching farthest
            // over a stream that goes away from us.
            let reach = if spring { 0.25 } else { 0.49 };
            let shade = (1.0 - depth / reach).max(0.0) * ((1.0 - v) * 4.0).min(1.0);
            water.tone = water
                .tone
                .saturating_add(light)
                .saturating_sub((shade * 4.0).round() as u8 * 42);
            water.shine = ((1.0 - shade) * f32::from(water.shine)) as u8;
            water
        })
    }
}
