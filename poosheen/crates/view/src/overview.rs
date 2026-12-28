//! The map from afar: a picture made from the area's data, one or more tiles to a pixel. It is made of the same
//! texels as everything else, but it is a map and not the land from high up: roads and rivers are never lost between
//! two pixels, shores and roads have a line, woods and peaks are small signs, and it is lit by a mood of its own.

use crate::frame::{Fetch, Lamp, Piece, Strip, StripId, Supply};
use crate::scene::{Art, Scene, cuts};
use art::sheet::Cover;
use art::{Bitmap, Palette, Texel};
use content::{Biome, Content, Ref};
use core_::{Area, Cell, Form, Point, Rng};
use std::collections::BTreeMap;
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
    place: u64,
    /// The ground it is of.
    pub land: u64,
}

fn normal(v: [f32; 3]) -> [u8; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| (c / l * 127.0 + 128.0) as u8)
}

/// What a pixel of the map shows.
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Void,
    Land,
    Wall,
    Road,
    Water,
    Roof,
}

fn ground(art: &dyn Art, content: &Content, cell: &Cell, at: Point) -> (Sort, Texel) {
    let (ramp, tone) = art.dab(cell).unwrap_or_else(|| {
        let known = usize::from(cell.material) < content.materials.len();
        let ramp = if known {
            content.materials[Ref::new(cell.material)].ramp.index
        } else {
            0
        };
        (ramp, 128)
    });
    // Clumps rather than specks, which would look like something to go to.
    let grain = Rng::new(3).at(at.x / 3, at.y / 2).unit() as f32 * 16.0 - 8.0;
    let up = f32::from(cell.level) * 11.0;
    let (sort, shade, facing, shine) = match cell.form {
        Form::Void => return (Sort::Void, Texel::default()),
        Form::Floor => (Sort::Land, up + grain, [0.0, 0.0, 1.0], 0),
        Form::Wall { face, .. } => {
            let (x, y) = face.delta();
            let l = if face.diagonal() { 0.707 } else { 1.0 };
            // Hills are told by their sides: light toward the north-west and dark away from it, as the light falls.
            let sunny = (-x - y) as f32 * l;
            (
                Sort::Wall,
                up - 12.0 + sunny * 26.0,
                [x as f32 * l, y as f32 * l, 0.9],
                0,
            )
        }
        // Three depths one can tell apart, and none of them black.
        Form::Liquid { depth } => (
            Sort::Water,
            up + 26.0 - f32::from(depth.min(3)) * 20.0,
            [0.0, 0.0, 1.0],
            0,
        ),
        Form::Fall { .. } => (Sort::Water, 80.0, [0.0, 0.3, 0.9], 0),
    };
    let texel = Texel {
        ramp: ramp.to_le_bytes(),
        tone: (f32::from(tone) + shade).clamp(0.0, 255.0) as u8,
        cover: Cover::Full,
        normal: normal(facing),
        // Flat, as a map is: nothing on it throws a shadow.
        height: 8,
        shine,
        polish: 60,
        ..Default::default()
    };
    (sort, texel)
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

/// Ground that is walked on, for one that is the same thing everywhere.
fn roads(content: &Content) -> Vec<u16> {
    content.roads.iter().map(|r| r.2.ground.index).collect()
}

/// The picture while it is being drawn.
struct Sheet {
    w: i32,
    h: i32,
    sorts: Vec<Sort>,
    texels: Vec<Texel>,
}

impl Sheet {
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let inside = (0..self.w).contains(&x) && (0..self.h).contains(&y);
        inside.then(|| (y * self.w + x) as usize)
    }

    fn sort(&self, x: i32, y: i32) -> Sort {
        self.at(x, y).map_or(Sort::Void, |i| self.sorts[i])
    }

    /// Lines along shores, roads and roofs.
    fn line(&mut self) {
        const BESIDE: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let old = self.texels.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                let i = (y * self.w + x) as usize;
                let by = |s: Sort| BESIDE.iter().any(|(dx, dy)| self.sort(x + dx, y + dy) == s);
                let dry = |s: Sort| matches!(s, Sort::Land | Sort::Wall | Sort::Road);
                let own = self.sorts[i];
                let more = if own == Sort::Water {
                    let shore = by(Sort::Land) || by(Sort::Wall) || by(Sort::Road);
                    // A river two pixels wide would be nothing but foam.
                    if shore { 34 } else { 0 }
                } else if dry(own) && by(Sort::Water) {
                    -62
                } else if dry(own) && own != Sort::Road && by(Sort::Road) {
                    -44
                } else if dry(own) && self.sort(x, y - 1) == Sort::Roof {
                    -60
                } else {
                    continue;
                };
                self.texels[i].tone = (i32::from(old[i].tone) + more).clamp(0, 255) as u8;
            }
        }
    }

    /// Puts a small sign with the middle of its foot at a pixel, if there is nothing it would hide.
    fn sign(&mut self, x: i32, y: i32, rows: &[&str], ramp: u16) -> bool {
        let wide = rows[0].len() as i32;
        let (left, top) = (x - wide / 2, y - rows.len() as i32 + 1);
        let spots = || {
            rows.iter().enumerate().flat_map(move |(dy, row)| {
                let put = row.bytes().enumerate().filter(|(_, c)| *c != b'.');
                put.map(move |(dx, c)| (left + dx as i32, top + dy as i32, c))
            })
        };
        if spots().any(|(x, y, _)| !matches!(self.sort(x, y), Sort::Land | Sort::Wall)) {
            return false;
        }
        for (x, y, c) in spots() {
            let Some(i) = self.at(x, y) else { continue };
            self.texels[i] = Texel {
                ramp: ramp.to_le_bytes(),
                // A digit is a step of the ramp.
                tone: ((c - b'0') * 42).min(252),
                cover: Cover::Full,
                normal: normal([0.0, 0.0, 1.0]),
                height: 8,
                ..Default::default()
            };
            // So that the next one does not cut into it.
            self.sorts[i] = Sort::Roof;
        }
        true
    }
}

// Lit from the north-west, like the hills. Digits are steps of a ramp, dots let through what is below.
pub const ROUND: [&str; 5] = [".454.", "45432", "44321", ".321.", "..0.."];
pub const POINTED: [&str; 6] = ["..5..", ".543.", ".432.", "54321", "43211", "..0.."];
const PEAK: [&str; 6] = [
    "....6....",
    "...662...",
    "..66521..",
    ".5545211.",
    "554422111",
    "000000000",
];
const LOW_PEAK: [&str; 4] = ["...5...", "..5521.", ".554211", "0000000"];

/// Pixels between two signs for woods, and between two for peaks.
const WOODS: i32 = 7;
const PEAKS: i32 = 13;

/// Small signs where there are many trees, and on heights above the land around them.
fn signs(sheet: &mut Sheet, area: &Area, art: &dyn Art, content: &Content, tiles: i32) {
    // The trees of each square of the raster: how many, one of them, and whether most are pointed.
    let (across, down) = (cuts(sheet.w, WOODS), cuts(sheet.h, WOODS));
    let mut woods: Vec<(i32, i32, u16)> = vec![(0, 0, 0); (across * down) as usize];
    for t in &area.things {
        let known = usize::from(t.thing) < content.things.len();
        if !known || !area.has(t.at) {
            continue;
        }
        let has = |word: &str| {
            let tags = &content.things[Ref::new(t.thing)].tags;
            tags.iter().any(|t| t.0 == word)
        };
        if let Some((ramp, _)) = art.dab_thing(t).filter(|_| has("tree")) {
            let (x, y) = (t.at.x / tiles / WOODS, t.at.y / tiles / WOODS);
            let w = &mut woods[(y * across + x) as usize];
            w.0 += 1;
            w.1 += i32::from(has("needled") || has("snow-laden"));
            w.2 = ramp;
        }
    }
    let square = f64::from((WOODS * tiles).pow(2));
    // The heights first, as there are fewer of them. South over north, as everything else that stands.
    let level = |x: i32, y: i32| {
        let cell = area.tile(Point::new(x * tiles, y * tiles))?.cells[0];
        matches!(cell.form, Form::Floor | Form::Wall { .. }).then_some(cell.level)
    };
    for y in 0..cuts(sheet.h, PEAKS) {
        for x in 0..cuts(sheet.w, PEAKS) {
            let mut rng = Rng::new(11).at(x, y);
            let spots = (0..PEAKS * PEAKS).step_by(3).filter_map(|i| {
                let p = (x * PEAKS + i % PEAKS, y * PEAKS + i / PEAKS);
                Some((level(p.0, p.1)?, p))
            });
            let Some((high, _)) = spots.clone().max_by_key(|s| s.0) else {
                continue;
            };
            let tops: Vec<_> = spots.filter(|s| s.0 == high).collect();
            let Some((_, (px, py))) = rng.pick(&tops).copied() else {
                continue;
            };
            let far = PEAKS * 3 / 2;
            let ways = [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ];
            let low = ways
                .iter()
                .filter_map(|(dx, dy)| level(px + dx * far, py + dy * far));
            let over = low.min().map_or(0, |l| i32::from(high) - i32::from(l));
            let Some(cliff) = cliff(area, content, Point::new(px * tiles, py * tiles)) else {
                continue;
            };
            if over >= 3 {
                sheet.sign(px, py, &PEAK, cliff);
            } else if over == 2 && rng.chance(0.6) {
                sheet.sign(px, py, &LOW_PEAK, cliff);
            }
        }
    }
    for y in 0..down {
        for x in 0..across {
            let (many, pointed, ramp) = woods[(y * across + x) as usize];
            // From about one tree on twenty tiles on it is a wood.
            let mut rng = Rng::new(12).at(x, y);
            if many == 0 || !rng.chance(f64::from(many) / square * 18.0) {
                continue;
            }
            let rows: &[&str] = if pointed * 2 > many { &POINTED } else { &ROUND };
            // Not in rows, and once more beside it if the first spot is taken.
            for _ in 0..2 {
                let px = x * WOODS + WOODS / 2 + rng.below(4) as i32 - 2;
                let py = y * WOODS + WOODS / 2 + rng.below(4) as i32;
                if sheet.sign(px, py, rows, ramp) {
                    break;
                }
            }
        }
    }
}

/// The ramp of the rock of a country.
fn cliff(area: &Area, content: &Content, at: Point) -> Option<u16> {
    let own = area.owner.get(area.index(at))?[0];
    let biome = area.regions.get(usize::from(own))?.biome;
    let known = usize::from(biome) < content.biomes.len();
    let biome: &Biome = known.then(|| &content.biomes[Ref::new(biome)])?;
    Some(content.materials[biome.cliff].ramp.index)
}

impl Overview {
    pub fn new(scene: &Scene, content: &Content, tiles: i32) -> Self {
        let (area, art) = (scene.area(), &*scene.studio.art);
        let (w, h) = (cuts(area.w, tiles), cuts(area.h, tiles));
        let mut sheet = Sheet {
            w,
            h,
            sorts: vec![Sort::Void; (w * h) as usize],
            texels: vec![Texel::default(); (w * h) as usize],
        };
        let roads = roads(content);
        let trodden = |c: &Cell| c.form == Form::Floor && roads.contains(&c.material);
        // Rooms are laid with the same ground as roads, and there it is only their floor.
        let outside = area.dim.is_none();
        for y in 0..h {
            for x in 0..w {
                let p = Point::new(x * tiles, y * tiles);
                let Some(most) = most(area, p, tiles) else {
                    continue;
                };
                // What is narrow would come and go from pixel to pixel if only the most counted.
                let all = (0..tiles * tiles).map(|i| Point::new(p.x + i % tiles, p.y + i / tiles));
                let all = all.filter(|q| area.has(*q));
                let road = all.clone().filter(|_| outside).find_map(|q| {
                    let c = area.tile(q)?.cells;
                    let many = c.iter().filter(|c| trodden(c)).count();
                    if many >= 2 {
                        c.into_iter().find(trodden)
                    } else {
                        None
                    }
                });
                let river = all.clone().find_map(|q| {
                    area.flow.get(area.index(q)).copied().flatten()?;
                    let wet = |c: &Cell| matches!(c.form, Form::Liquid { .. });
                    area.tile(q)?.cells.into_iter().find(wet)
                });
                let cell = road.or(river).unwrap_or(most);
                let (mut sort, mut texel) = ground(art, content, &cell, p);
                if road.is_some() {
                    sort = Sort::Road;
                    texel.tone = 196;
                }
                let i = (y * w + x) as usize;
                (sheet.sorts[i], sheet.texels[i]) = (sort, texel);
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
                    let north = 2 * y < i32::from(b.h);
                    let Some(i) = sheet.at(p.x / tiles, p.y / tiles) else {
                        continue;
                    };
                    sheet.sorts[i] = Sort::Roof;
                    sheet.texels[i] = Texel {
                        ramp: ramp.to_le_bytes(),
                        tone: if north { 200 } else { 150 },
                        cover: Cover::Full,
                        normal: normal([0.0, if north { -0.3 } else { 0.3 }, 1.0]),
                        height: 8,
                        ..Default::default()
                    };
                }
            }
        }
        sheet.line();
        if outside {
            signs(&mut sheet, area, art, content, tiles);
        }
        let (across, down) = (cuts(w, SIDE), cuts(h, SIDE));
        let mut pieces: Vec<Bitmap> = (0..across * down)
            .map(|_| Bitmap::new(SIDE as u16, SIDE as u16, Point::new(0, 0)))
            .collect();
        for (i, t) in sheet.texels.iter().enumerate() {
            let (x, y) = (i as i32 % w, i as i32 / w);
            let piece = (y / SIDE * across + x / SIDE) as usize;
            if let Some(to) = pieces[piece].get_mut(x % SIDE, y % SIDE) {
                *to = *t;
            }
        }
        Self {
            tiles,
            across,
            pieces: pieces.into_iter().map(Arc::new).collect(),
            palette: art.palette().clone(),
            // Scenes count up from one, so the other half of the numbers is free.
            realm: 1 << 63 | scene.soil() << 8 | u64::from(tiles as u8),
            place: 1 << 63 | scene.place() << 8 | u64::from(tiles as u8),
            land: scene.soil(),
        }
    }

    /// The lights of an area as seen from here. A single one is nothing on a map; where there are several together
    /// people live, and that is one light.
    pub fn lamps(&self, px: i32, lamps: &mut Vec<Lamp>) {
        const TOGETHER: i32 = 8;
        const LEAST: usize = 3;
        let per = self.tiles * px;
        let mut lots: BTreeMap<(i32, i32), Vec<Lamp>> = BTreeMap::new();
        // Warm ones: what glows green or blue in the woods is nobody's home.
        for l in lamps.drain(..).filter(|l| l.color[0] > l.color[1]) {
            let (x, y) = (l.at.x.div_euclid(per), l.at.y.div_euclid(per));
            let lot = (y.div_euclid(TOGETHER), x.div_euclid(TOGETHER));
            let at = Point::new(x, y);
            lots.entry(lot).or_default().push(Lamp { at, ..l });
        }
        for lot in lots.into_values().filter(|l| l.len() >= LEAST) {
            let many = lot.len() as i32;
            let mean = |f: &dyn Fn(&Lamp) -> i32| lot.iter().map(f).sum::<i32>() / many;
            lamps.push(Lamp {
                moves: false,
                before: 0,
                at: Point::new(mean(&|l| l.at.x), mean(&|l| l.at.y)),
                z: 10,
                up: 2,
                reach: 12.0,
                steady: 12.0,
                color: std::array::from_fn(|i| {
                    lot.iter().map(|l| l.color[i]).sum::<f32>() / many as f32
                }),
                power: 1.3,
            });
        }
    }
}

impl Supply for Overview {
    fn realm(&self) -> u64 {
        self.realm
    }

    // The map is no ground that changes: its land is its realm.
    #[allow(clippy::misnamed_getters)]
    fn land(&self) -> u64 {
        self.realm
    }

    fn place(&self) -> u64 {
        self.place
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
            house: None,
            surface: 0,
        }]
    }
}
