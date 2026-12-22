//! A stand-in world to try the renderer on until the real one is connected: some hills, a stream, a village and
//! two caves. Nothing here is meant to stay.

mod looks;
mod noise;

pub use looks::Looks;

use crate::maker::{Maker, Say};
use crate::scene::Art;
use content::{Content, Stands, Thing};
use core_::{Area, AreaKind, Cell, Dir8, Form, Link, Placed, Point, Rng, Tile, Tri, World};
use looks::{CAVE, EARTH, GRASS, ROCK, WATER};
use std::sync::Arc;

pub struct Demo {
    pub content: Arc<Content>,
}

/// Things by what they are, so that the stand-in shows whatever the content has.
struct Stock<'a> {
    content: &'a Content,
}

impl Stock<'_> {
    fn some(&self, rng: &mut Rng, fits: impl Fn(&Thing) -> bool) -> Option<u16> {
        let all: Vec<u16> = self
            .content
            .things
            .iter()
            .filter(|(_, _, t)| !t.models.is_empty() && fits(t))
            .map(|(r, ..)| r.index)
            .collect();
        rng.pick(&all).copied()
    }

    fn tagged(&self, rng: &mut Rng, tag: &str) -> Option<u16> {
        self.some(rng, |t| t.tags.iter().any(|x| x.0 == tag))
    }
}

impl Maker for Demo {
    fn make(&self, seed: u64, say: Say) -> Option<World> {
        let mut world = World {
            seed,
            ..Default::default()
        };
        if !say("Raising hills") {
            return None;
        }
        let rng = Rng::new(seed);
        let stock = &Stock {
            content: &self.content,
        };
        let mut land = Area::new("Stand-in land", AreaKind::Surface, 128, 96);
        let door = hills(&mut land, stock, rng.fork("hills"));
        if !say("Building a village") {
            return None;
        }
        village(&mut land, stock, rng.fork("village"));
        if !say("Planting trees") {
            return None;
        }
        let hole = plant(&mut land, stock, rng.fork("plants"));
        if !say("Digging caves") {
            return None;
        }
        let (lit, way) = cave("Lamp-lit cave", stock, rng.fork("cave"), 0.45);
        let (deep, deep_way) = cave("The deep", stock, rng.fork("deep"), 0.15);
        world.start = Point::new(64, 58);
        world.areas = vec![land, lit, deep];
        world.links = vec![
            Link {
                from: (0, door),
                to: (1, way),
                back: true,
            },
            Link {
                from: (0, hole),
                to: (2, deep_way),
                back: false,
            },
        ];
        Some(world)
    }

    fn art(&self, _: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::new(self.content.clone(), px))
    }
}

const fn floor(level: i8, material: u16) -> Tile {
    Tile::all(Cell {
        form: Form::Floor,
        level,
        material,
    })
}

const fn wall(level: i8, face: Dir8, row: u8, material: u16) -> Cell {
    Cell {
        form: Form::Wall { face, row },
        level,
        material,
    }
}

fn put(area: &mut Area, x: i32, y: i32, tile: Tile) {
    if let Some(t) = area.tile_mut(Point::new(x, y)) {
        *t = tile;
    }
}

pub fn thing(kind: u16, x: i32, y: i32, level: i8, seed: u64) -> Placed {
    Placed {
        thing: kind,
        at: Point::new(x, y),
        level,
        facing: Dir8::S,
        span: (1, 1),
        seed,
        role: None,
    }
}

/// Raises the tiles from (x0, y0) to (x1, y1) one tier, with walls around them.
fn mesa(area: &mut Area, [x0, y0, x1, y1]: [i32; 4], level: i8) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            put(area, x, y, floor(level + 1, GRASS));
        }
        put(area, x0 - 1, y, Tile::all(wall(level, Dir8::W, 0, ROCK)));
        put(area, x1 + 1, y, Tile::all(wall(level, Dir8::E, 0, ROCK)));
    }
    for x in x0..=x1 {
        put(area, x, y0 - 1, Tile::all(wall(level, Dir8::N, 0, ROCK)));
        put(area, x, y1 + 1, Tile::all(wall(level, Dir8::S, 1, ROCK)));
        put(area, x, y1 + 2, Tile::all(wall(level, Dir8::S, 0, ROCK)));
    }
    let low = Cell {
        form: Form::Floor,
        level,
        material: GRASS,
    };
    let mut corner = |x, y, face: Dir8, row, cut: bool| {
        let mut t = Tile::all(wall(level, face, row, ROCK));
        if cut {
            for tri in Tri::toward(face) {
                t.cells[*tri as usize] = low;
            }
        }
        put(area, x, y, t);
    };
    corner(x0 - 1, y0 - 1, Dir8::NW, 0, true);
    corner(x1 + 1, y0 - 1, Dir8::NE, 0, true);
    corner(x0 - 1, y1 + 1, Dir8::SW, 1, false);
    corner(x1 + 1, y1 + 1, Dir8::SE, 1, false);
    corner(x0 - 1, y1 + 2, Dir8::SW, 0, true);
    corner(x1 + 1, y1 + 2, Dir8::SE, 0, true);
}

fn hills(area: &mut Area, stock: &Stock, mut rng: Rng) -> Point {
    area.tiles.fill(floor(0, GRASS));
    // A stream from the north, down a fall, past the village.
    let (x, y) = (50 + rng.below(6) as i32, 34 + rng.below(4) as i32);
    let (left, right) = (x - 14 - rng.below(5) as i32, x + 14 + rng.below(8) as i32);
    mesa(area, [left, y - 22, right, y], 0);
    mesa(area, [left + 5, y - 17, left + 13, y - 9], 1);
    mesa(area, [right + 14, y - 10, right + 30, y + 3], 0);
    mesa(area, [6, y + 14, 22, y + 26], 0);
    let water = |level, depth| {
        Tile::all(Cell {
            form: Form::Liquid { depth },
            level,
            material: WATER,
        })
    };
    for v in 0..area.h {
        let bend = if v > y + 9 { (v - y - 9).min(8) } else { 0 };
        for i in 0..4 {
            let at = x + i - bend;
            let depth = if (1..3).contains(&i) { 2 } else { 1 };
            let tile = if v < y - 22 {
                continue;
            } else if v <= y {
                water(1, depth)
            } else if v <= y + 2 {
                Tile::all(Cell {
                    form: Form::Fall {
                        flow: Dir8::S,
                        row: (y + 2 - v) as u8,
                    },
                    level: 0,
                    material: WATER,
                })
            } else {
                water(0, depth)
            };
            put(area, at, v, tile);
        }
    }
    let door = Point::new(right - 5, y + 2);
    if let Some(d) = stock.some(&mut rng, |t| t.stands == Stands::Wall && t.size.0 == 1) {
        area.things.push(thing(d, door.x, door.y, 0, 1));
    }
    if let Some(lamp) = stock.tagged(&mut rng, "lamp") {
        for (i, dx) in [-2, 2].into_iter().enumerate() {
            let seed = 40 + i as u64;
            area.things
                .push(thing(lamp, door.x + dx, door.y + 1, 0, seed));
        }
    }
    door
}

fn free(area: &Area, p: Point) -> Option<i8> {
    let c = area.tile(p)?.whole()?;
    (c.form == Form::Floor && c.material == GRASS).then_some(c.level)
}

fn village(area: &mut Area, stock: &Stock, mut rng: Rng) {
    let y = 58;
    for x in 54..area.w - 8 {
        for v in y..y + 2 {
            if free(area, Point::new(x, v)) == Some(0) {
                put(area, x, v, floor(0, EARTH));
            }
        }
    }
    let mut x = 60;
    while x < area.w - 10 {
        let mut put = |kind: Option<u16>, dx: i32, dy: i32| {
            if let Some(k) = kind {
                area.things
                    .push(thing(k, x + dx, y + dy, 0, rng.next_u64()));
            }
        };
        let mut own = Rng::new(x as u64);
        put(stock.tagged(&mut own, "lamp"), 0, -1);
        for i in 0..3 {
            put(stock.tagged(&mut own, "fence"), 1 + i, -2);
        }
        put(stock.some(&mut own, |t| t.actor.is_some()), 2, own_row(x));
        put(stock.tagged(&mut own, "container"), 4, -1);
        put(stock.tagged(&mut own, "container"), 5, -1);
        put(stock.tagged(&mut own, "writing"), 3, 3);
        x += 7;
    }
}

/// Folk stand on either half of the road.
const fn own_row(x: i32) -> i32 {
    x / 7 % 2
}

fn plant(area: &mut Area, stock: &Stock, rng: Rng) -> Point {
    let mut taken: Vec<Point> = area.things.iter().map(|t| t.at).collect();
    let hole = Point::new(66, 72);
    taken.push(hole);
    let mut new = Vec::new();
    if let Some(k) = stock.tagged(&mut rng.fork("lift"), "lift") {
        new.push(thing(k, hole.x, hole.y, 0, 2));
    }
    for y in 1..area.h - 1 {
        for x in 1..area.w - 1 {
            let mut own = rng.at(x, y);
            let Some(level) = free(area, Point::new(x, y)) else {
                continue;
            };
            if taken
                .iter()
                .any(|t| (t.x - x).abs() < 3 && (-4..=2).contains(&(t.y - y)))
            {
                continue;
            }
            let wood = noise::noise(x as f32 / 9.0, y as f32 / 7.0, rng.nth(1).next_u64() as u32);
            let kind = if wood > 0.12 && own.chance(0.24) {
                stock.tagged(&mut own, "tree")
            } else if own.chance(0.09) {
                stock.some(&mut own, |t| {
                    let is = |w: &str| t.tags.iter().any(|x| x.0 == w);
                    is("rock") || is("plant") && !is("tree")
                })
            } else {
                None
            };
            if let Some(k) = kind {
                new.push(thing(k, x, y, level, own.next_u64()));
            }
        }
    }
    area.things.extend(new);
    hole
}

/// Halls in rock, dug out of the dark.
fn cave(name: &str, stock: &Stock, mut rng: Rng, dim: f32) -> (Area, Point) {
    let mut area = Area::new(name, AreaKind::Cave, 64, 48);
    area.dim = Some(dim);
    let mut open = vec![false; (64 * 48) as usize];
    let mut dig = |x0: i32, y0: i32, x1: i32, y1: i32| {
        for y in y0..=y1 {
            for x in x0..=x1 {
                open[(y * 64 + x) as usize] = true;
            }
        }
    };
    let mut halls = Vec::new();
    for i in 0..6 {
        let (cx, cy) = (12 + i % 3 * 19, 13 + i / 3 * 20);
        let (w, h) = (4 + rng.below(4) as i32, 3 + rng.below(4) as i32);
        dig(cx - w, cy - h, cx + w, cy + h);
        halls.push((cx, cy, w, h));
    }
    dig(12, 12, 50, 14);
    dig(12, 32, 50, 34);
    dig(30, 13, 32, 33);
    let is = |x: i32, y: i32| {
        (0..64).contains(&x) && (0..48).contains(&y) && open[(y * 64 + x) as usize]
    };
    for y in 0..48 {
        for x in 0..64 {
            if is(x, y) {
                put(&mut area, x, y, floor(0, CAVE));
                continue;
            }
            // Walls two deep around everything that is open.
            let near = |d: Dir8| {
                let (dx, dy) = d.delta();
                (1..=2).find(|k| is(x + dx * k, y + dy * k))
            };
            let face = [Dir8::S, Dir8::N, Dir8::E, Dir8::W]
                .into_iter()
                .chain([Dir8::SE, Dir8::SW, Dir8::NE, Dir8::NW])
                .find_map(|d| near(d).map(|k| (d, k as u8 - 1)));
            if let Some((face, row)) = face {
                put(&mut area, x, y, Tile::all(wall(0, face, row, CAVE)));
            }
        }
    }
    for (cx, cy, w, h) in halls {
        let mut put = |kind: Option<u16>, x: i32, y: i32| {
            if let Some(k) = kind {
                area.things.push(thing(k, x, y, 0, rng.next_u64()));
            }
        };
        let mut own = Rng::new(seed_of(cx, cy));
        put(stock.tagged(&mut own, "lamp"), cx - w + 1, cy - h + 1);
        if own.chance(0.5) {
            put(stock.tagged(&mut own, "lamp"), cx + w - 1, cy + h - 1);
        }
        for _ in 0..own.poisson(5.0) {
            let (x, y) = (
                cx - w + 1 + own.below(w as usize * 2 - 1) as i32,
                cy - h + 2 + own.below(h as usize * 2 - 2) as i32,
            );
            let kind = stock.some(&mut own, |t| {
                t.stands == Stands::Floor && !t.tags.iter().any(|x| x.0 == "plant")
            });
            put(kind, x, y);
        }
    }
    area.things.sort_by_key(|t| (t.at.y, t.at.x));
    area.things.dedup_by_key(|t| t.at);
    (area, Point::new(12, 13))
}

const fn seed_of(x: i32, y: i32) -> u64 {
    (x * 1000 + y) as u64
}

/// Many things and lamps on a plain, for measuring: this many of each, on `w` by `h` tiles.
pub fn crowd(content: &Content, w: i32, h: i32, things: usize, lamps: usize) -> World {
    let stock = Stock { content };
    let mut area = Area::new("Crowd", AreaKind::Surface, w, h);
    area.tiles.fill(floor(0, GRASS));
    let mut rng = Rng::new(11);
    for i in 0..things {
        let kind = if i < lamps {
            stock.tagged(&mut rng, "lamp")
        } else {
            stock.some(&mut rng, |t| t.light.is_none() && t.stands == Stands::Floor)
        };
        let (x, y) = (rng.below(w as usize) as i32, rng.below(h as usize) as i32);
        if let Some(k) = kind {
            area.things.push(thing(k, x, y, 0, rng.next_u64()));
        }
    }
    World {
        areas: vec![area],
        ..Default::default()
    }
}
