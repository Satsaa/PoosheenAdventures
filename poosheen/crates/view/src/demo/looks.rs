//! Stand-in ground: four sorts of floor, walls and water. Things are the content's own.

use super::noise::{noise, pack};
use crate::frame::{Fetch, Piece, Strip, StripId};
use crate::scene::{Art, Body};
use crate::things::Things;
use art::sheet::Cover;
use art::{Bitmap, Palette, Texel};
use content::Content;
use core_::{Area, Cell, Form, Placed, Point, Rng, Tile, Tri};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, PoisonError};

/// Materials of the stand-in, which are rows after the content's own ramps.
pub const GRASS: u16 = 0;
pub const EARTH: u16 = 1;
pub const ROCK: u16 = 2;
pub const WATER: u16 = 3;
pub const CAVE: u16 = 4;

const RAMPS: [([u32; 7], u32); 5] = [
    (
        [
            0x24484c, 0x2f6248, 0x468a48, 0x69a84c, 0x8cc454, 0xb8dc6c, 0xe4f29c,
        ],
        0x1c3040,
    ),
    (
        [
            0x4c3450, 0x70485a, 0x9c6c60, 0xc89870, 0xe0b884, 0xf0d6a4, 0xfcf0cc,
        ],
        0x34243c,
    ),
    (
        [
            0x3a3258, 0x544c76, 0x76708e, 0x9a94a4, 0xbab6bc, 0xd8d4d0, 0xf2eee4,
        ],
        0x2a2540,
    ),
    (
        [
            0x203070, 0x26509c, 0x2f76c0, 0x48a0d8, 0x74c6e8, 0xace4f4, 0xf0ffff,
        ],
        0x1a2050,
    ),
    (
        [
            0x2c2648, 0x423a64, 0x5e5480, 0x7e749a, 0xa098b0, 0xc4bcc4, 0xe8e0dc,
        ],
        0x201a38,
    ),
];

type TileKey = (Vec<(u8, i32, u16)>, u8);
/// Names of the tiles met so far, and the tiles by name.
type Tiles = (BTreeMap<TileKey, u32>, Vec<(Tile, u8)>);

pub struct Looks {
    px: i32,
    palette: Palette,
    things: Things,
    /// First row of the stand-in's ramps.
    rows: u16,
    tiles: Mutex<Tiles>,
}

impl Looks {
    pub fn new(content: Arc<Content>, px: i32) -> Self {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
        let mut palette = Palette::new(&content.ramps);
        let rows = palette.rows.len() as u16;
        palette.rows.extend(RAMPS.iter().map(|(steps, ink)| {
            std::array::from_fn(|i| rgb(steps.get(i).copied().unwrap_or(*ink)))
        }));
        Self {
            px,
            palette,
            things: Things::new(content, px),
            rows,
            tiles: Mutex::default(),
        }
    }

    fn tile(&self, tile: &Tile, low: i8, variant: u8) -> StripId {
        let mut t = *tile;
        for c in &mut t.cells {
            c.level = if c.form == Form::Void {
                0
            } else {
                c.level - low
            };
        }
        let form = |f: Form| match f {
            Form::Void => 0,
            Form::Floor => 1,
            Form::Wall { face, row } => 10 + face as i32 + i32::from(row) * 8,
            Form::Liquid { depth } => 100 + i32::from(depth),
            Form::Fall { row, .. } => 200 + i32::from(row),
        };
        let key = (
            t.cells
                .iter()
                .map(|c| (c.level as u8, form(c.form), c.material))
                .collect(),
            variant,
        );
        let mut known = self.tiles.lock().unwrap_or_else(PoisonError::into_inner);
        let (names, list) = &mut *known;
        let next = list.len() as u32;
        let id = *names.entry(key).or_insert(next);
        if id == next {
            list.push((t, variant));
        }
        StripId(self.things.ids() + id)
    }

    fn bake_tile(&self, tile: &Tile, variant: u8) -> Strip {
        let n = self.px;
        let moves = tile
            .cells
            .iter()
            .any(|c| matches!(c.form, Form::Liquid { .. } | Form::Fall { .. }));
        let frames = if moves { 8 } else { 1 };
        let one = |f: i32| {
            let mut b = Bitmap::new(n as u16, n as u16, Point::new(0, 0));
            for y in 0..n {
                for x in 0..n {
                    let (fx, fy) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                    let cell = tile.cells[Tri::at(fx, fy) as usize];
                    if cell.form != Form::Void {
                        b.texels[(y * n + x) as usize] =
                            self.paint(&cell, fx, fy, variant, f as f32 / frames as f32);
                    }
                }
            }
            Arc::new(b)
        };
        Strip {
            frames: (0..frames).map(one).collect(),
            rate: if moves { 7.0 } else { 0.0 },
        }
    }

    fn paint(&self, cell: &Cell, fx: f32, fy: f32, variant: u8, t: f32) -> Texel {
        let n = self.px as f32;
        let seed = u32::from(variant) * 31 + 7;
        let tier = 2.0 * n;
        let level = f32::from(cell.level) * tier;
        let mut texel = Texel {
            ramp: (self.rows + cell.material).to_le_bytes(),
            cover: Cover::Full,
            normal: [128, 128, 255],
            ..Default::default()
        };
        // Bumps fade out toward the tile's sides, so that any two tiles fit.
        let calm = ((0.5 - (fx - 0.5).abs()).min(0.5 - (fy - 0.5).abs()) * 9.0).min(1.0);
        match cell.form {
            Form::Void => {}
            Form::Floor => {
                let (size, rough) = match cell.material {
                    GRASS => (2.4, 0.42),
                    EARTH => (4.0, 0.2),
                    _ => (5.0, 0.3),
                };
                let (u, v) = (fx * n / size, fy * n / size);
                let k = [0, 1, 2].map(|i| noise(u, v * 0.7, seed + i) * rough * calm);
                texel.normal = pack([k[0], k[1], 1.0]);
                // Single blades and pebbles rather than an even rustle.
                let speck = noise(u * 1.3, v * 0.6, seed + 9) * calm;
                let mark = if speck > 0.52 {
                    40.0
                } else if speck < -0.6 {
                    -40.0
                } else {
                    0.0
                };
                texel.tone = (128.0 + mark) as u8;
                texel.height = level as u8;
            }
            Form::Wall { face, row } => {
                let (dx, dy) = face.delta();
                let deep = if face.southward() || cell.material == CAVE {
                    2.0
                } else {
                    1.0
                };
                let len = if face.diagonal() { 0.707 } else { 1.0 };
                let inward =
                    (0.5 - (dx as f32 * (fx - 0.5) + dy as f32 * (fy - 0.5))).clamp(0.0, 1.0);
                let up = (f32::from(row) + inward) / deep;
                let along = (fx * dy as f32 - fy * dx as f32) * n;
                // Boulders stacked in courses.
                let course = (up * tier / (n * 0.36)).floor();
                let shift = course * 0.37 * n + f32::from(variant) * n * 0.25;
                let w = n * 0.5;
                let cx = (along + shift).rem_euclid(w) / w - 0.5;
                let cz = (up * tier / (n * 0.36)).fract() - 0.5;
                let gap = cx.abs() > 0.46 || cz < -0.42;
                let bulge = [cx * 1.1, cz * 1.2];
                texel.normal = pack([
                    dx as f32 * len + bulge[0] * dy.abs() as f32,
                    dy as f32 * len + bulge[0] * dx.abs() as f32,
                    0.35 + bulge[1],
                ]);
                let mut tone = 118.0 + noise(along / 5.0, up * tier / 5.0, seed) * 26.0;
                if gap {
                    tone -= 60.0;
                }
                if up > 0.94 {
                    tone += 60.0;
                    texel.normal = pack([dx as f32 * 0.3, dy as f32 * 0.3, 1.0]);
                }
                texel.tone = tone.clamp(0.0, 255.0) as u8;
                texel.height = (level + up * tier).min(255.0) as u8;
            }
            Form::Liquid { depth } => {
                let wave = |x: f32, y: f32| {
                    ((x + y * 0.5 + t) * TAU).sin() * 0.5
                        + ((x * 2.0 - y - t) * TAU).sin() * 0.3
                        + ((y * 3.0 + x + t * 2.0) * TAU).sin() * 0.3
                };
                let h = wave(fx, fy);
                let e = 0.04;
                texel.normal = pack([
                    (wave(fx - e, fy) - wave(fx + e, fy)) * 0.5,
                    (wave(fx, fy - e) - wave(fx, fy + e)) * 0.5,
                    1.0,
                ]);
                texel.tone =
                    (118.0 - f32::from(depth) * 22.0 + if h > 0.72 { 60.0 } else { 0.0 }) as u8;
                texel.height = level as u8;
                texel.shine = 120;
                texel.polish = 120;
            }
            Form::Fall { row, .. } => {
                let up = (f32::from(row) + 1.0 - fy) / 2.0;
                let lane = (fx * 8.0).floor();
                let run = ((fy - t * 1.0 + lane * 0.37).rem_euclid(1.0) * 4.0).fract();
                texel.normal = pack([((fx * 8.0).fract() - 0.5) * 0.8, 1.0, 0.4]);
                texel.tone = if run > 0.55 { 215 } else { 150 };
                texel.height = (level + up * tier).min(255.0) as u8;
                texel.shine = 120;
                texel.polish = 60;
            }
        }
        texel
    }
}

impl Art for Looks {
    fn px(&self) -> i32 {
        self.px
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        let Some(tile) = id.0.checked_sub(self.things.ids()) else {
            return self.things.strip(id);
        };
        let known = self.tiles.lock().unwrap_or_else(PoisonError::into_inner);
        let tile = known.1.get(tile as usize).copied();
        drop(known);
        tile.map_or(Fetch::Never, |(t, v)| Fetch::Ready(self.bake_tile(&t, v)))
    }

    fn pieces(&self, area: &Area, from: Point, to: Point) -> Vec<Piece> {
        let tier = self.rise(area.kind) * self.px;
        let mut out = Vec::new();
        for y in from.y..to.y {
            for x in from.x..to.x {
                let p = Point::new(x, y);
                let Some(t) = area.tile(p) else { continue };
                let filled = t.cells.iter().filter(|c| c.form != Form::Void);
                let Some(low) = filled.map(|c| c.level).min() else {
                    continue;
                };
                let variant = Rng::new(1).at(x, y).below(24) as u8;
                out.push(Piece {
                    strip: self.tile(t, low, variant),
                    at: Point::new(x * self.px, y * self.px),
                    z: i32::from(low) * tier,
                    layer: 0,
                    ahead: 0.0,
                });
            }
        }
        out
    }

    fn body(&self, _: &Area, thing: &Placed) -> Option<Body> {
        self.things.body(thing)
    }

    fn dab(&self, cell: &Cell) -> Option<(u16, u8)> {
        Some((self.rows + cell.material, 128))
    }

    fn dab_thing(&self, thing: &Placed) -> Option<(u16, u8)> {
        self.things.dab(thing)
    }
}
