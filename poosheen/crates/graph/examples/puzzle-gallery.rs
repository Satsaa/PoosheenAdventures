//! Pictures of composed puzzles, on real ground and with the models there are: at the start, at the turning
//! point and solved. `puzzle-gallery <first> <count> [tag to see more of]` writes `out/gallery/<seed>.png`.
//! Things without a model are drawn as signs of what they do.

use art::preview::{Canvas, Sky};
use art::{Baker, Palette};
use content::{Content, Effect, Model, Stands, Thing, Trigger};
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Rng, Tile};
use pa_graph::puzzle::machine::{Look, Machine, State};
use pa_graph::puzzle::{Ask, Ground, Kit, Puzzle, Room};
use std::path::Path;
use tiles::{Layer, Tileset, preview};

const PX: i32 = 32;
type Rgb = [f32; 3];

fn plain(room: &Room, content: &Content) -> Area {
    let m = |name: &str| content.materials.find(name).expect(name).index;
    let (floor, wall) = (m("calm_tiles"), m("castle"));
    let cell = |form, material| Cell {
        form,
        level: 0,
        material,
    };
    let mut area = Area::new("room", AreaKind::Built, room.w, room.h);
    for y in 0..room.h {
        for x in 0..room.w {
            let p = Point::new(x, y);
            let open = |d: &Dir8| room.at(p.step(*d)).walkable();
            let c = if room.at(p).walkable() {
                cell(Form::Floor, floor)
            } else if let Some(face) = Dir8::CARDINAL.iter().chain(&Dir8::ALL).find(|d| open(d)) {
                let face = *face;
                cell(Form::Wall { face, row: 0 }, wall)
            } else {
                Cell::default()
            };
            *area.tile_mut(p).unwrap() = Tile::all(c);
        }
    }
    area
}

fn make(content: &Content) -> impl Fn(Ground) -> Cell {
    let m = |name: &str| content.materials.find(name).expect(name).index;
    let (floor, wall, wet) = (m("calm_tiles"), m("castle"), m("water"));
    move |g| {
        let (form, material) = match g {
            Ground::Floor | Ground::Ledge => (Form::Floor, floor),
            Ground::Void => (Form::Void, floor),
            Ground::Liquid => (Form::Liquid { depth: 1 }, wet),
            Ground::Wall | Ground::Cliff => (
                Form::Wall {
                    face: Dir8::S,
                    row: 0,
                },
                wall,
            ),
        };
        Cell {
            form,
            level: 0,
            material,
        }
    }
}

fn does(t: &Thing, f: impl Fn(&Effect) -> bool) -> bool {
    t.mechanism.as_ref().is_some_and(|m| m.does.iter().any(f))
}

struct Studio<'c> {
    content: &'c Content,
    set: Tileset,
    palette: Palette,
}

fn tile(c: &mut Canvas, p: Point, from: (i32, i32), to: (i32, i32), color: Rgb, much: f32) {
    for y in from.1..to.1 {
        for x in from.0..to.0 {
            let at = ((p.y * PX + y) * c.w as i32 + p.x * PX + x) as usize;
            if let Some(q) = c.pixels.get_mut(at) {
                *q = std::array::from_fn(|k| q[k] * (1.0 - much) + color[k] * much);
            }
        }
    }
}

const SIGNS: [Rgb; 5] = [
    [0.95, 0.35, 0.3],
    [0.35, 0.6, 1.0],
    [1.0, 0.85, 0.3],
    [0.4, 0.85, 0.45],
    [0.8, 0.5, 0.95],
];

impl Studio<'_> {
    fn draw(&mut self, p: &Puzzle, look: &Look, hero: Point) -> Canvas {
        let mut area = plain(&p.room, self.content);
        p.apply(&mut area, Point::new(0, 0), 1, make(self.content));
        area.things.clear();
        let dry = self.content.materials.find("wet_sand").unwrap().index;
        // Ground that comes and goes.
        for (part, set) in p.parts.iter().zip(&look.set) {
            let t = &self.content.things[part.thing];
            let whole = |form, material| {
                let level = 0;
                Tile::all(Cell {
                    form,
                    level,
                    material,
                })
            };
            let change = if *set && does(t, |e| matches!(e, Effect::Level(n) if *n < 0)) {
                Some(whole(Form::Floor, dry))
            } else if *set && does(t, |e| matches!(e, Effect::Crumbles { at_once: false, .. })) {
                Some(Tile::default())
            } else {
                None
            };
            let own = [part.at];
            let tiles = if part.tiles.is_empty() {
                &own[..]
            } else {
                &part.tiles
            };
            for (at, tile) in tiles.iter().filter_map(|t| Some((t, change?))) {
                *area.tile_mut(*at).unwrap() = tile;
            }
        }
        let c = preview::compose(&mut self.set, &area, 0.3, Layer::Front);
        let lit = preview::light(&c, &self.palette, &Sky::DAY);
        let mut out = Canvas::new(c.w as usize, c.h as usize, [0.0; 3]);
        for (to, from) in out.pixels.iter_mut().zip(&lit) {
            *to = std::array::from_fn(|k| f32::from(from[k]) / 255.0);
        }
        for q in &look.lit {
            tile(&mut out, *q, (12, 12), (20, 20), [1.0, 0.95, 0.5], 0.75);
        }
        let mut order: Vec<usize> = (0..p.parts.len()).collect();
        let lies = |i: &usize| !self.content.things[p.parts[*i].thing].solid;
        order.sort_by_key(|i| (!lies(i), look.at[*i].map(|q| q.y)));
        let mut drawn = false;
        for i in order {
            let Some(at) = look.at[i] else { continue };
            if !drawn && !lies(&i) && at.y > hero.y {
                self.hero(&mut out, hero);
                drawn = true;
            }
            self.part(&mut out, p, look, i, at);
        }
        if !drawn {
            self.hero(&mut out, hero);
        }
        out
    }

    fn hero(&self, c: &mut Canvas, at: Point) {
        let m = &self.content.models[self.content.models.find("poosheen").unwrap()];
        self.model(c, m, "idle", at);
    }

    fn model(&self, c: &mut Canvas, m: &Model, clip: &str, at: Point) {
        let frames = m.clips.get(clip).map_or(1, |c| c.frames);
        let b = Baker::new(m, PX as u16).bake(clip, frames - 1, Dir8::S);
        let (x, y) = (at.x * PX + PX / 2, at.y * PX + PX / 2 + 6);
        c.put(&b, x, y, &self.palette, &Sky::DAY, &[]);
    }

    fn part(&self, c: &mut Canvas, p: &Puzzle, look: &Look, i: usize, at: Point) {
        let part = &p.parts[i];
        let t = &self.content.things[part.thing];
        let set = look.set[i];
        // What belongs together has one color.
        let sign = |n: u8| SIGNS[usize::from(n) % SIGNS.len()];
        if let Some((r, _)) = t.models.first() {
            let mut m = self.content.models[*r].clone();
            if m.joins() {
                let there = |q: Point| {
                    let mut all = p.parts.iter().zip(&look.at);
                    all.any(|(o, at)| o.thing == part.thing && *at == Some(q))
                };
                let (x, y) = (at.x, at.y);
                let near = Dir8::ALL.into_iter().filter(|d| {
                    let (dx, dy) = d.delta();
                    // A diagonal only where no corner already joins the two.
                    let corner = there(Point::new(x + dx, y)) || there(Point::new(x, y + dy));
                    there(at.step(*d)) && (dx == 0 || dy == 0 || !corner)
                });
                m = m.joined(&near.collect::<Vec<_>>());
            }
            let changed = m.clips.keys().rfind(|n| *n != "idle").cloned();
            let clip = changed.filter(|_| set).unwrap_or_else(|| "idle".into());
            self.model(c, &m, &clip, at);
            if set
                && t.mechanism
                    .as_ref()
                    .is_some_and(|m| m.on.iter().any(|t| matches!(t, Trigger::Can(_))))
            {
                tile(c, at, (12, 2), (20, 10), [1.0, 0.7, 0.2], 0.9);
            }
        } else {
            self.sign(c, t, part, set, at);
        }
        if let Some((n, _)) = part.hears {
            tile(c, at, (1, 26), (7, 32), sign(n), 1.0);
        }
        if let Some(n) = part.tells {
            tile(c, at, (25, 26), (31, 32), sign(n), 1.0);
        }
        // Its place in a row, as strokes.
        for k in 0..part.mark + u8::from(t.mechanism.as_ref().is_some_and(|m| m.ordered)) {
            let x = 3 + 5 * i32::from(k);
            tile(c, at, (x, 1), (x + 3, 9), [1.0; 3], 1.0);
        }
        for (k, n) in part.shows.iter().enumerate() {
            let x = 1 + 6 * k as i32;
            for up in 0..=i32::from(*n) {
                tile(c, at, (x, 24 - 5 * up), (x + 4, 27 - 5 * up), [1.0; 3], 1.0);
            }
        }
    }

    /// For things nobody has made a model of.
    fn sign(&self, c: &mut Canvas, t: &Thing, part: &pa_graph::puzzle::Part, set: bool, at: Point) {
        let own = [at];
        let tiles = if part.tiles.is_empty() {
            &own[..]
        } else {
            &part.tiles
        };
        let gray = [0.3, 0.3, 0.38];
        if does(t, |e| *e == Effect::Spans) {
            for q in tiles {
                let much = if set { 1.0 } else { 0.18 };
                tile(c, *q, (2, 2), (30, 30), [0.62, 0.45, 0.28], much);
                tile(c, *q, (2, 15), (30, 17), [0.4, 0.28, 0.17], much);
            }
        } else if does(t, |e| *e == Effect::Opens)
            && t.mechanism.as_ref().is_some_and(|m| m.on.is_empty())
        {
            let (top, color) = if t.solid {
                (-14, gray)
            } else {
                (4, [0.6, 0.85, 1.0])
            };
            for k in 0..5 {
                let x = 3 + 6 * k;
                let from = if set { 24 } else { top };
                tile(c, at, (x, from), (x + 3, 28), color, 1.0);
            }
        } else if does(t, |e| matches!(e, Effect::Crumbles { .. })) {
            if !set {
                let at_once = does(t, |e| matches!(e, Effect::Crumbles { at_once: true, .. }));
                let color = if at_once {
                    [0.55, 0.35, 0.6]
                } else {
                    [0.35, 0.25, 0.2]
                };
                for (a, b) in [
                    ((4, 6), (14, 8)),
                    ((12, 8), (14, 18)),
                    ((14, 16), (27, 18)),
                    ((8, 22), (20, 24)),
                ] {
                    tile(c, at, a, b, color, 0.8);
                }
                if at_once && part.firm {
                    tile(c, at, (14, 26), (18, 30), [0.3, 0.8, 0.4], 0.8);
                }
            }
        } else if does(t, |e| *e == Effect::Shines) {
            tile(c, at, (6, -4), (26, 26), [0.45, 0.35, 0.25], 1.0);
            tile(c, at, (10, 4), (22, 18), [1.0, 0.95, 0.5], 1.0);
        } else if t.stands == Stands::Liquid || does(t, |e| *e == Effect::Drifts) {
            for q in tiles {
                tile(c, *q, (8, 10), (24, 22), [0.85, 0.95, 1.0], 0.7);
            }
        } else {
            let color = if set {
                [1.0, 0.8, 0.3]
            } else {
                [0.7, 0.3, 0.45]
            };
            tile(c, at, (5, -2), (27, 26), [0.2, 0.15, 0.25], 1.0);
            tile(c, at, (7, 0), (25, 24), color, 1.0);
        }
    }
}

/// The states a solution goes through, and where the player is in each.
fn film(m: &Machine, p: &Puzzle) -> Vec<(State, Point)> {
    let mut s = m.start;
    let mut all = vec![(s, p.room.entrance)];
    for act in &p.proof.solution {
        let mut out = Vec::new();
        m.next(&s, &mut out);
        s = out.iter().find(|o| o.1 == *act).and_then(|o| o.0).unwrap();
        all.push((
            s,
            Point::new(i32::from(act.at) % 32, i32::from(act.at) / 32),
        ));
    }
    all
}

/// Where something that was got open is shut again, or else the middle.
fn turning(m: &Machine, film: &[(State, Point)]) -> usize {
    let sets: Vec<Vec<bool>> = film
        .iter()
        .map(|f| m.bars(&f.0).map(|b| b.1).collect())
        .collect();
    (1..film.len().saturating_sub(1))
        .find(|i| (0..sets[0].len()).any(|b| sets[i - 1][b] && !sets[*i][b]))
        .unwrap_or(film.len() / 2)
}

fn save(path: &Path, shots: &[Canvas]) {
    let gap = 8;
    let w = shots.iter().map(|s| s.w + gap).sum::<usize>();
    let h = shots[0].h;
    let mut all = Canvas::new(w, h, [0.05, 0.03, 0.09]);
    let mut left = 0;
    for s in shots {
        for y in 0..h {
            all.pixels[y * w + left..][..s.w].copy_from_slice(&s.pixels[y * s.w..][..s.w]);
        }
        left += s.w + gap;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(file, w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.write_header()
        .unwrap()
        .write_image_data(&all.bytes(1))
        .unwrap();
}

#[path = "shared/rooms.rs"]
mod rooms;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let kit = Kit::new(&content);
    let mut studio = Studio {
        set: Tileset::new(&content, PX as u16),
        palette: Palette::new(&content.ramps),
        content: &content,
    };
    std::fs::create_dir_all("out/gallery").unwrap();
    let first: u64 = number(0, 0);
    for seed in first..first + number(1, 4) {
        let (room, mut ask, rng): (Room, Ask, Rng) = rooms::asked(&content, seed);
        ask.theme.extend(args.get(2).map(|t| (t.clone(), 30.0)));
        let Some(p) = kit.compose(&room, &ask, &rng) else {
            continue;
        };
        let m = Machine::new(&content, &p.room, &p.parts, &p.have).unwrap();
        let film = film(&m, &p);
        let shots = [0, turning(&m, &film), film.len() - 1];
        let shots = shots.map(|i| studio.draw(&p, &m.look(&film[i].0), film[i].1));
        save(Path::new(&format!("out/gallery/{seed}.png")), &shots);
        println!("== {seed}, difficulty {:.2}", ask.difficulty);
        println!("{}", rooms::text(&p, &content));
    }
}
