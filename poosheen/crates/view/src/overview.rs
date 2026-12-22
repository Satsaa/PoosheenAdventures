//! The map from afar: a picture made from the area's data, one or more tiles to a pixel. It is made of the same
//! texels as everything else, so the hour, the mood and the lamps show on it too.

use crate::frame::{Fetch, Lamp, Piece, Strip, StripId, Supply};
use crate::scene::{Art, Scene, cuts};
use art::sheet::Cover;
use art::{Bitmap, Palette, Texel};
use content::{Content, Ref};
use core_::{Area, Cell, Dir8, Form, Point, Rng};
use std::sync::Arc;

/// Side of the pieces it is cut into.
const SIDE: i32 = 256;

pub struct Overview {
    /// Tiles per pixel.
    pub tiles: i32,
    across: i32,
    pieces: Vec<Arc<Bitmap>>,
    palette: Palette,
    realm: u64,
}

fn normal(v: [f32; 3]) -> [u8; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| (c / l * 127.0 + 128.0) as u8)
}

fn ground(area: &Area, art: &dyn Art, content: &Content, cell: &Cell, at: Point) -> Texel {
    let (ramp, tone) = art.dab(cell).unwrap_or_else(|| {
        let known = usize::from(cell.material) < content.materials.len();
        let ramp = if known {
            content.materials[Ref::new(cell.material)].ramp.index
        } else {
            0
        };
        (ramp, 128)
    });
    let grain = Rng::new(3).at(at.x, at.y).unit() as f32 * 22.0 - 11.0;
    let up = f32::from(cell.level) * 9.0;
    let (shade, facing, height, shine) = match cell.form {
        Form::Void => return Texel::default(),
        Form::Floor => (up + grain, [0.0, 0.0, 1.0], 0, 0),
        Form::Wall { face, row } => {
            let (x, y) = face.delta();
            let l = if face.diagonal() { 0.707 } else { 1.0 };
            let depth = i32::from(area.wall_depth(face)).max(1);
            (
                up - 34.0 + grain,
                [x as f32 * l, y as f32 * l, 0.55],
                (i32::from(row) * 2 + 1) * 3 / depth,
                0,
            )
        }
        Form::Liquid { depth } => (up - f32::from(depth) * 16.0, [0.0, 0.0, 1.0], 0, 60),
        Form::Fall { .. } => (70.0, [0.0, 0.7, 0.7], 2, 90),
    };
    Texel {
        ramp: ramp.to_le_bytes(),
        tone: (f32::from(tone) + shade).clamp(0.0, 255.0) as u8,
        cover: Cover::Full,
        normal: normal(facing),
        height: (height + (i32::from(cell.level) + 8).max(0) * 3).min(255) as u8,
        shine,
        polish: 60,
        ..Default::default()
    }
}

/// The cell there is most of among some tiles, so that a pixel of many tiles is not a matter of luck.
fn most(area: &Area, from: Point, tiles: i32) -> Option<Cell> {
    let mut seen: Vec<(Cell, u32)> = Vec::new();
    for y in from.y..from.y + tiles {
        for x in from.x..from.x + tiles {
            let Some(t) = area.tile(Point::new(x, y)) else {
                continue;
            };
            for c in &t.cells {
                match seen.iter_mut().find(|(s, _)| s == c) {
                    Some((_, n)) => *n += 1,
                    None => seen.push((*c, 1)),
                }
            }
        }
    }
    // On a draw the first one seen, not the last.
    seen.iter().rev().max_by_key(|(_, n)| *n).map(|(c, _)| *c)
}

impl Overview {
    pub fn new(scene: &Scene, content: &Content, tiles: i32) -> Self {
        let (area, art) = (scene.area(), &*scene.studio.art);
        let (w, h) = (cuts(area.w, tiles), cuts(area.h, tiles));
        let (across, down) = (cuts(w, SIDE), cuts(h, SIDE));
        let mut pieces: Vec<Bitmap> = (0..across * down)
            .map(|_| Bitmap::new(SIDE as u16, SIDE as u16, Point::new(0, 0)))
            .collect();
        let mut put = |x: i32, y: i32, t: Texel| {
            let piece = (y / SIDE * across + x / SIDE) as usize;
            if let Some(to) = pieces[piece].get_mut(x % SIDE, y % SIDE) {
                *to = t;
            }
        };
        for y in 0..h {
            for x in 0..w {
                let p = Point::new(x * tiles, y * tiles);
                if let Some(cell) = most(area, p, tiles) {
                    put(x, y, ground(area, art, content, &cell, p));
                }
            }
        }
        for t in &area.things {
            if let Some((ramp, tone)) = art.dab_thing(t)
                && area.has(t.at)
            {
                let lean = Dir8::ALL[(t.seed % 8) as usize].delta();
                put(
                    t.at.x / tiles,
                    t.at.y / tiles,
                    Texel {
                        ramp: ramp.to_le_bytes(),
                        tone,
                        cover: Cover::Full,
                        normal: normal([lean.0 as f32 * 0.4, lean.1 as f32 * 0.4, 1.0]),
                        height: ((i32::from(t.level) + 8).max(0) * 3 + 2).min(255) as u8,
                        ..Default::default()
                    },
                );
            }
        }
        for b in &area.buildings {
            let Some((_, _, shell)) = content.shells.iter().nth(usize::from(b.shell)) else {
                continue;
            };
            let Some((roof, _)) = shell.roof.materials.first() else {
                continue;
            };
            let ramp = content.materials[*roof].ramp.index;
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    let p = Point::new(b.at.x + x, b.at.y + y);
                    if b.cell(x, y) == 0 || !area.has(p) {
                        continue;
                    }
                    // Roofs slope to the north and to the south.
                    let lean = if 2 * y < i32::from(b.h) { -0.5 } else { 0.5 };
                    put(
                        p.x / tiles,
                        p.y / tiles,
                        Texel {
                            ramp: ramp.to_le_bytes(),
                            tone: 128,
                            cover: Cover::Full,
                            normal: normal([0.0, lean, 1.0]),
                            height: ((i32::from(b.level) + 9).max(0) * 3).min(255) as u8,
                            ..Default::default()
                        },
                    );
                }
            }
        }
        Self {
            tiles,
            across,
            pieces: pieces.into_iter().map(Arc::new).collect(),
            palette: art.palette().clone(),
            // Scenes count up from one, so the other half of the numbers is free.
            realm: 1 << 63 | scene.land() << 8 | u64::from(tiles as u8),
        }
    }

    /// Lamps as seen from here, from those of the area.
    pub fn lamps(&self, px: i32, lamps: &mut [Lamp]) {
        let per = (self.tiles * px) as f32;
        for l in lamps {
            l.at = Point::new(
                l.at.x.div_euclid(self.tiles * px),
                l.at.y.div_euclid(self.tiles * px),
            );
            l.reach = (l.reach / per).max(1.6);
            l.z = 24;
            l.up = 1;
        }
    }
}

impl Supply for Overview {
    fn realm(&self) -> u64 {
        self.realm
    }

    fn land(&self) -> u64 {
        self.realm
    }

    fn px(&self) -> i32 {
        1
    }

    fn chunk(&self) -> i32 {
        SIDE
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        self.pieces.get(id.0 as usize).map_or(Fetch::Never, |b| {
            Fetch::Ready(Strip {
                frames: vec![b.clone()],
                rate: 0.0,
            })
        })
    }

    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        let i = chunk.y * self.across + chunk.x;
        let known = (0..self.across).contains(&chunk.x) && chunk.y >= 0;
        if !known || i as usize >= self.pieces.len() {
            return Vec::new();
        }
        vec![Piece {
            strip: StripId(i as u32),
            at: Point::new(chunk.x * SIDE, chunk.y * SIDE),
            z: 0,
            layer: 0,
            stands: None,
            ahead: 0.0,
            surface: 0,
        }]
    }
}
