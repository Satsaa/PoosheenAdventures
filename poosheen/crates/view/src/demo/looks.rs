//! Stand-in pictures: a dozen things and four sorts of ground.

use super::solid::{Form as F, Solid, bake, noise, pack, solid};
use crate::frame::{Fetch, Piece, Pose, Strip, StripId};
use crate::scene::{Art, Body};
use art::sheet::Cover;
use art::{Bitmap, Palette, Texel};
use content::Light;
use core_::{Area, Cell, Form, Placed, Point, Rng, Tile, Tri};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, PoisonError};

/// Ramps, by row.
pub const GRASS: u16 = 0;
pub const EARTH: u16 = 1;
pub const ROCK: u16 = 2;
pub const WATER: u16 = 3;
pub const CAVE: u16 = 4;
const LEAF: u8 = 5;
const BARK: u8 = 6;
const BRASS: u8 = 7;
const FLAME: u8 = 8;
const CRYSTAL: u8 = 9;
const TILE_ROOF: u8 = 10;
const PLASTER: u8 = 11;
const GRAY_FUR: u8 = 12;
const MINT: u8 = 13;
const PETAL: u8 = 14;
const AUTUMN: u8 = 15;

const RAMPS: [([u32; 7], u32); 16] = [
    (
        [
            0x1c2a4a, 0x245048, 0x35803f, 0x57ad3c, 0x86cf44, 0xbbe85a, 0xeefc9a,
        ],
        0x1a1c3c,
    ),
    (
        [
            0x3a2348, 0x643a50, 0x96604f, 0xc89058, 0xe4b870, 0xf6d894, 0xfff4c8,
        ],
        0x2c1a3c,
    ),
    (
        [
            0x2a2150, 0x443a70, 0x665c8c, 0x9089a6, 0xb8b2bc, 0xdcd8d0, 0xfaf6e6,
        ],
        0x1c1638,
    ),
    (
        [
            0x18205c, 0x1c3c90, 0x2066bc, 0x3296da, 0x62c4ec, 0xa4e8f6, 0xf0ffff,
        ],
        0x141a4c,
    ),
    (
        [
            0x1c1638, 0x32285a, 0x4e4278, 0x6f6492, 0x9288a8, 0xb8b0bc, 0xe4dcd4,
        ],
        0x120e28,
    ),
    (
        [
            0x162848, 0x1c4c4c, 0x2a7444, 0x46a03c, 0x78c644, 0xb4e45a, 0xf0fc9c,
        ],
        0x141a38,
    ),
    (
        [
            0x2a1a3c, 0x4a2c44, 0x74484a, 0xa06c50, 0xc49462, 0xe2bc82, 0xf8e4b4,
        ],
        0x1e1230,
    ),
    (
        [
            0x44243c, 0x7c4030, 0xb87028, 0xe6a432, 0xf8cc50, 0xfeec90, 0xffffe0,
        ],
        0x341a30,
    ),
    (
        [
            0x801c30, 0xc03420, 0xf06820, 0xffa030, 0xffcc50, 0xfff090, 0xffffe8,
        ],
        0x501028,
    ),
    (
        [
            0x20206c, 0x2c3cac, 0x3074dc, 0x40b4f0, 0x74e0f8, 0xb4f8fc, 0xf8ffff,
        ],
        0x181850,
    ),
    (
        [
            0x3c1a40, 0x701e48, 0xa83044, 0xd84c40, 0xf07c54, 0xfcae7c, 0xffe0b8,
        ],
        0x2a1234,
    ),
    (
        [
            0x4a3a64, 0x7c6884, 0xb09c9c, 0xdccab4, 0xf0e4cc, 0xfaf4e2, 0xffffff,
        ],
        0x32244c,
    ),
    (
        [
            0x2a2848, 0x444466, 0x666a88, 0x8e94a6, 0xb4bac2, 0xd8dcdc, 0xfaf8f0,
        ],
        0x1c1a34,
    ),
    (
        [
            0x18385c, 0x1e6470, 0x2e9884, 0x54cca0, 0x8ceabc, 0xc4fadc, 0xf4fff4,
        ],
        0x142a48,
    ),
    (
        [
            0x5c1c5c, 0x982878, 0xd84488, 0xf878a0, 0xffa8bc, 0xffd0d4, 0xfff4f0,
        ],
        0x401448,
    ),
    (
        [
            0x44203c, 0x803038, 0xc05030, 0xe88430, 0xf8b444, 0xfcdc6c, 0xfff8b8,
        ],
        0x301830,
    ),
];

/// Things, by number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Kind {
    Tree,
    Pine,
    Bush,
    Flower,
    Boulder,
    LampPost,
    Fire,
    House,
    Cat,
    Chest,
    Crystal,
    Door,
    Hole,
    Mushroom,
}

pub const KINDS: [Kind; 14] = [
    Kind::Tree,
    Kind::Pine,
    Kind::Bush,
    Kind::Flower,
    Kind::Boulder,
    Kind::LampPost,
    Kind::Fire,
    Kind::House,
    Kind::Cat,
    Kind::Chest,
    Kind::Crystal,
    Kind::Door,
    Kind::Hole,
    Kind::Mushroom,
];
const LOOKS: u32 = 4;
/// Strips from here on are ground.
const GROUND: u32 = 1000;

type TileKey = (Vec<(u8, i32, u16)>, u8);

pub struct Looks {
    px: i32,
    palette: Palette,
    tiles: Mutex<(BTreeMap<TileKey, u32>, Vec<(Tile, u8)>)>,
}

impl Looks {
    pub fn new(px: i32) -> Self {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
        Self {
            px,
            palette: Palette {
                rows: RAMPS
                    .iter()
                    .map(|(steps, ink)| {
                        std::array::from_fn(|i| rgb(steps.get(i).copied().unwrap_or(*ink)))
                    })
                    .collect(),
            },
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
        StripId(GROUND + id)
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
            ramp: cell.material.to_le_bytes(),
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

/// A leafy ball made of clumps.
fn crown(out: &mut Vec<Solid>, c: [f32; 3], r: f32, ramp: u8, lean: f32, rng: &mut Rng) {
    let clump = |at: [f32; 3], r: f32| Solid {
        rough: (0.55, r * 0.2),
        ..solid(F::Egg(at, [r, r, r * 0.85]), ramp)
    };
    out.push(clump([c[0] + lean * 0.6, c[1], c[2]], r));
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU + rng.unit() as f32;
        let high = rng.range(-0.25, 0.55) as f32;
        out.push(clump(
            [
                c[0] + a.cos() * r * 0.62 + lean * (1.0 + high),
                c[1] + a.sin() * r * 0.5,
                c[2] + high * r,
            ],
            r * 0.58,
        ));
    }
}

fn shapes(kind: Kind, look: u32, n: f32, t: f32) -> Vec<Solid> {
    let mut rng = Rng::new(u64::from(look)).fork("look").nth(kind as u64);
    let sway = (t * TAU).sin() * n * 0.05;
    let big = rng.range(0.9, 1.15) as f32;
    let mut o = Vec::new();
    let v = |x: f32, y: f32, z: f32| [x * n, y * n, z * n];
    match kind {
        Kind::Tree => {
            let ramp = if look == 3 { AUTUMN } else { LEAF };
            o.push(Solid {
                rough: (0.4, n * 0.12),
                ..solid(F::Cone([0.0; 3], 1.3 * n, 0.26 * n, 0.15 * n), BARK)
            });
            crown(
                &mut o,
                v(0.0, 0.0, 1.95 * big),
                0.85 * n * big,
                ramp,
                sway,
                &mut rng,
            );
        }
        Kind::Pine => {
            o.push(solid(F::Cone([0.0; 3], 0.6 * n, 0.2 * n, 0.15 * n), BARK));
            for i in 0..4 {
                let k = i as f32;
                o.push(Solid {
                    rough: (0.6, n * 0.12),
                    tone: 0.42,
                    ..solid(
                        F::Cone(
                            [sway * k * 0.5, 0.0, (0.4 + k * 0.55) * n * big],
                            0.85 * n,
                            (0.85 - k * 0.17) * n,
                            0.05 * n,
                        ),
                        LEAF,
                    )
                });
            }
        }
        Kind::Bush => crown(
            &mut o,
            v(0.0, 0.0, 0.3),
            0.42 * n * big,
            LEAF,
            sway * 0.6,
            &mut rng,
        ),
        Kind::Flower => {
            o.push(solid(
                F::Cone([sway * 0.5, 0.0, 0.0], 0.3 * n, 0.05 * n, 0.04 * n),
                LEAF,
            ));
            o.push(solid(
                F::Egg([sway, 0.0, 0.38 * n], [0.15 * n, 0.15 * n, 0.12 * n]),
                PETAL,
            ));
        }
        Kind::Boulder => o.push(Solid {
            rough: (0.5, n * 0.2),
            ..solid(
                F::Egg(v(0.0, 0.0, 0.2), [0.5 * n * big, 0.4 * n, 0.45 * n]),
                ROCK as u8,
            )
        }),
        Kind::LampPost => {
            o.push(solid(
                F::Cone([0.0; 3], 0.12 * n, 0.16 * n, 0.12 * n),
                GRAY_FUR,
            ));
            o.push(Solid {
                shine: 0.7,
                polish: 0.5,
                tone: 0.3,
                ..solid(F::Cone([0.0; 3], 1.45 * n, 0.07 * n, 0.06 * n), GRAY_FUR)
            });
            o.push(Solid {
                glow: 1.0,
                tone: 0.75 + 0.1 * (t * TAU).sin(),
                ..solid(
                    F::Egg(v(0.0, 0.0, 1.62), [0.17 * n, 0.17 * n, 0.2 * n]),
                    FLAME,
                )
            });
            o.push(Solid {
                shine: 0.9,
                polish: 0.6,
                ..solid(
                    F::Cone(v(0.0, 0.0, 1.78), 0.16 * n, 0.22 * n, 0.03 * n),
                    BRASS,
                )
            });
        }
        Kind::Fire => {
            o.push(Solid {
                rough: (0.5, n * 0.1),
                ..solid(F::Cone([0.0; 3], 0.34 * n, 0.22 * n, 0.3 * n), ROCK as u8)
            });
            for i in 0..4 {
                let k = i as f32;
                let a = (t + k * 0.27) * TAU;
                o.push(Solid {
                    glow: 1.0,
                    tone: 0.4 + k * 0.16,
                    ..solid(
                        F::Cone(
                            [a.sin() * n * 0.05, k * n * 0.02, (0.3 + k * 0.03) * n],
                            (0.55 - k * 0.09 + 0.09 * (a * 2.0).cos()) * n,
                            (0.2 - k * 0.035) * n,
                            0.01 * n,
                        ),
                        FLAME,
                    )
                });
            }
        }
        Kind::House => {
            o.push(Solid {
                rough: (0.12, n * 0.3),
                ..solid(F::Block(v(-1.9, -2.0, 0.0), v(1.9, 0.0, 1.5)), PLASTER)
            });
            o.push(solid(
                F::Block(v(-0.35, 0.0, 0.0), v(0.35, 0.05, 0.95)),
                BARK,
            ));
            for x in [-1.2, 1.2] {
                o.push(Solid {
                    glow: 0.8,
                    tone: 0.7,
                    ..solid(
                        F::Block(v(x - 0.28, 0.0, 0.5), v(x + 0.28, 0.04, 1.0)),
                        FLAME,
                    )
                });
                o.push(solid(
                    F::Block(v(x - 0.03, 0.0, 0.5), v(x + 0.03, 0.07, 1.0)),
                    BARK,
                ));
            }
            for i in 0..7 {
                let k = i as f32 / 7.0;
                o.push(Solid {
                    rough: (0.25, n * 0.16),
                    tone: 0.5 + if i % 2 == 0 { 0.07 } else { -0.05 },
                    ..solid(
                        F::Roof([
                            -2.15 * n,
                            2.15 * n,
                            -1.0 * n,
                            (1.3 - k * 1.2) * n,
                            (1.42 + k * 0.92 + 0.03) * n,
                            2.45 * n,
                        ]),
                        TILE_ROOF,
                    )
                });
            }
            o.push(Solid {
                rough: (0.4, n * 0.15),
                ..solid(F::Block(v(1.0, -1.3, 1.8), v(1.45, -0.9, 2.9)), ROCK as u8)
            });
        }
        Kind::Cat => {
            let b = (t * TAU).sin() * 0.02;
            let fur = |f| Solid {
                rough: (0.2, n * 0.08),
                ..solid(f, GRAY_FUR)
            };
            o.push(fur(F::Egg(
                v(0.0, 0.0, 0.32),
                [0.3 * n, 0.24 * n, (0.32 + b) * n],
            )));
            o.push(fur(F::Egg(
                v(0.0, 0.05, 0.78 + b),
                [0.29 * n, 0.24 * n, 0.24 * n],
            )));
            for x in [-0.17, 0.17] {
                o.push(fur(F::Cone(
                    v(x, 0.02, 0.92 + b),
                    0.22 * n,
                    0.1 * n,
                    0.01 * n,
                )));
                o.push(Solid {
                    tone: 0.0,
                    ..solid(
                        F::Egg(v(x * 0.7, 0.26, 0.78 + b), [0.045 * n, 0.04 * n, 0.07 * n]),
                        GRAY_FUR,
                    )
                });
            }
            o.push(solid(
                F::Cone(v(0.0, 0.02, 0.5 + b), 0.13 * n, 0.29 * n, 0.25 * n),
                MINT,
            ));
            o.push(Solid {
                shine: 1.0,
                polish: 0.6,
                ..solid(
                    F::Egg(v(0.0, 0.3, 0.52 + b), [0.07 * n, 0.05 * n, 0.07 * n]),
                    BRASS,
                )
            });
        }
        Kind::Chest => {
            o.push(Solid {
                rough: (0.2, n * 0.2),
                ..solid(F::Block(v(-0.4, -0.25, 0.0), v(0.4, 0.25, 0.42)), BARK)
            });
            o.push(solid(
                F::Roof([-0.42 * n, 0.42 * n, 0.0, 0.28 * n, 0.42 * n, 0.62 * n]),
                BARK,
            ));
            for x in [-0.3, 0.3] {
                o.push(Solid {
                    shine: 1.0,
                    polish: 0.5,
                    ..solid(
                        F::Block(v(x - 0.05, -0.25, 0.0), v(x + 0.05, 0.29, 0.46)),
                        BRASS,
                    )
                });
            }
            let gleam = if (t * 8.0) as u32 == 0 { 1.0 } else { 0.0 };
            o.push(Solid {
                shine: 1.0,
                polish: 0.4,
                glow: gleam,
                ..solid(F::Block(v(-0.08, 0.2, 0.26), v(0.08, 0.33, 0.46)), BRASS)
            });
        }
        Kind::Crystal => {
            for i in 0..5 {
                let a = i as f32 * 1.3 + big;
                let tall = 0.5 + 0.18 * ((i * 7 + look as i32) % 4) as f32;
                o.push(Solid {
                    shine: 1.0,
                    polish: 0.8,
                    glow: if ((t * 5.0) as i32 + i) % 5 == 0 {
                        0.8
                    } else {
                        0.4
                    },
                    tone: 0.45 + 0.05 * i as f32,
                    ..solid(
                        F::Cone(
                            [a.cos() * n * 0.24, a.sin() * n * 0.16, 0.0],
                            tall * n,
                            0.16 * n,
                            0.02 * n,
                        ),
                        CRYSTAL,
                    )
                });
            }
        }
        Kind::Door => {
            o.push(Solid {
                rough: (0.4, n * 0.2),
                tone: 0.6,
                ..solid(
                    F::Block(v(-0.62, -0.1, 0.0), v(0.62, 0.02, 1.6)),
                    ROCK as u8,
                )
            });
            o.push(Solid {
                tone: 0.0,
                ..solid(F::Block(v(-0.4, 0.0, 0.0), v(0.4, 0.04, 1.25)), CAVE as u8)
            });
        }
        Kind::Hole => {}
        Kind::Mushroom => {
            o.push(solid(
                F::Cone([0.0; 3], 0.3 * n, 0.1 * n, 0.08 * n),
                PLASTER,
            ));
            o.push(Solid {
                glow: 0.5,
                shine: 0.4,
                tone: 0.55 + 0.08 * (t * TAU).sin(),
                ..solid(
                    F::Egg(v(0.0, 0.0, 0.34), [0.28 * n, 0.24 * n, 0.17 * n]),
                    MINT,
                )
            });
        }
    }
    o
}

/// Half width, height above and below the spot, in tiles.
const fn room(kind: Kind) -> (f32, f32, f32) {
    match kind {
        Kind::Tree => (1.4, 3.4, 0.5),
        Kind::Pine => (1.1, 3.6, 0.9),
        Kind::House => (2.3, 4.6, 0.3),
        Kind::LampPost => (0.4, 2.2, 0.3),
        _ => (0.8, 1.9, 0.6),
    }
}

/// Cuts the empty border off.
fn trim(b: &Bitmap) -> Bitmap {
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if b.get(x, y).is_some_and(|t| t.cover != Cover::None) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x0 >= x1 {
        return Bitmap::new(1, 1, Point::new(0, 0));
    }
    let mut out = Bitmap::new(
        (x1 - x0) as u16,
        (y1 - y0) as u16,
        Point::new(b.pivot.x - x0, b.pivot.y - y0),
    );
    for y in y0..y1 {
        for x in x0..x1 {
            if let (Some(from), Some(to)) = (b.get(x, y), out.get_mut(x - x0, y - y0)) {
                *to = *from;
            }
        }
    }
    out
}

fn hole(n: i32) -> Bitmap {
    let mut b = Bitmap::new(n as u16, n as u16, Point::new(n / 2, n / 2));
    let r = n as f32 * 0.42;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (
                x as f32 + 0.5 - n as f32 / 2.0,
                (y as f32 + 0.5 - n as f32 / 2.0) * 1.15,
            );
            let d = (dx * dx + dy * dy).sqrt();
            if d < r {
                let rim = d > r - 2.5;
                b.texels[(y * n + x) as usize] = Texel {
                    ramp: CAVE.to_le_bytes(),
                    tone: if rim { 90 } else { 0 },
                    cover: if d > r - 1.0 || !rim {
                        Cover::Line
                    } else {
                        Cover::Full
                    },
                    normal: pack([-dx / r, -dy / r, 0.4]),
                    ..Default::default()
                };
            }
        }
    }
    b
}

impl Art for Looks {
    fn px(&self) -> i32 {
        self.px
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        if id.0 >= GROUND {
            let tile = {
                let known = self.tiles.lock().unwrap_or_else(PoisonError::into_inner);
                known.1.get((id.0 - GROUND) as usize).copied()
            };
            return tile.map_or(Fetch::Never, |(t, v)| Fetch::Ready(self.bake_tile(&t, v)));
        }
        let Some(&kind) = KINDS.get((id.0 / LOOKS) as usize) else {
            return Fetch::Never;
        };
        if kind == Kind::Hole {
            return Fetch::Ready(Strip::still(hole(self.px)));
        }
        let n = self.px as f32;
        let (side, up, down) = room(kind);
        let (w, h) = ((side * 2.0 * n) as u16, ((up + down) * n) as u16);
        let pivot = Point::new((side * n) as i32, (up * n) as i32);
        let look = id.0 % LOOKS;
        let frames = 8;
        Fetch::Ready(Strip {
            frames: (0..frames)
                .map(|f| {
                    let s = shapes(kind, look, n, f as f32 / frames as f32);
                    Arc::new(trim(&bake(&s, w, h, pivot, look * 101 + 1)))
                })
                .collect(),
            rate: if matches!(kind, Kind::Fire | Kind::Crystal) {
                9.0
            } else {
                6.0
            },
        })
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
        let kind = *KINDS.get(usize::from(thing.thing))?;
        let look = Rng::new(thing.seed).below(LOOKS as usize) as u32;
        let n = self.px;
        let light = |color, reach, height, power, flicker| {
            Some(Light {
                color,
                reach,
                height,
                power,
                flicker,
            })
        };
        let warm = 0xffb060;
        Some(Body {
            strip: StripId(kind as u32 * LOOKS + look),
            at: match kind {
                Kind::House | Kind::Door => Point::new(n / 2, n),
                Kind::Hole => Point::new(n / 2, n / 2),
                _ => Point::new(n / 2, n * 3 / 4),
            },
            sort: 0,
            pose: if kind == Kind::Hole {
                Pose::Lies
            } else {
                Pose::Stands
            },
            swap: 0,
            light: match kind {
                Kind::LampPost => light(warm, 5.5, 1.6, 1.15, 0.05),
                Kind::Fire => light(0xff8c3c, 5.0, 0.7, 1.25, 0.6),
                Kind::House => light(0xffc070, 3.5, 0.8, 0.8, 0.05),
                Kind::Crystal => light(0x48b8ff, 3.6, 0.6, 0.8, 0.1),
                Kind::Mushroom => light(0x58f0b0, 2.2, 0.4, 0.55, 0.1),
                _ => None,
            },
            light_at: match kind {
                Kind::House => Point::new(0, n / 2),
                _ => Point::new(0, 0),
            },
        })
    }

    fn dab(&self, cell: &Cell) -> Option<(u16, u8)> {
        Some((cell.material, 128))
    }

    fn dab_thing(&self, thing: &Placed) -> Option<(u16, u8)> {
        match KINDS.get(usize::from(thing.thing))? {
            Kind::Tree | Kind::Pine => Some((LEAF.into(), 70)),
            Kind::House => Some((TILE_ROOF.into(), 140)),
            Kind::Door | Kind::Hole => Some((CAVE, 0)),
            _ => None,
        }
    }
}
