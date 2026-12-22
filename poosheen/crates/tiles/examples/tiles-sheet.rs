//! Pictures of test areas, composed on the CPU: `cargo run --release -p pa_tiles --example tiles-sheet -- [folder] [px] [sheet ...]`.

use content::Content;
use core_::{Area, AreaKind, Cell, Dir8, Form, Placed, Point, Tri};
use pa_tiles::sketch::{cell, fill, octagon, raise, text};
use pa_tiles::{Layer, Tileset, preview};
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Studio {
    content: Content,
    set: Tileset,
    palette: art::Palette,
    out: PathBuf,
}

impl Studio {
    fn m(&self, name: &str) -> u16 {
        self.content
            .materials
            .find(name)
            .unwrap_or_else(|| panic!("no {name}"))
            .index
    }

    fn floor(&self, name: &str, level: i8) -> Cell {
        cell(Form::Floor, level, self.m(name))
    }

    fn liquid(&self, name: &str, depth: u8, level: i8) -> Cell {
        cell(Form::Liquid { depth }, level, self.m(name))
    }

    fn span(
        &mut self,
        area: &mut Area,
        name: &str,
        at: (i32, i32),
        facing: Dir8,
        size: (u16, u16),
    ) {
        let r = self
            .content
            .spans
            .find(name)
            .unwrap_or_else(|| panic!("no {name}"));
        let thing = self.set.stand_in(r);
        area.things.push(Placed {
            thing,
            at: Point::new(at.0, at.1),
            level: 0,
            facing,
            span: size,
            seed: 0,
            role: None,
        });
    }

    fn save(&mut self, name: &str, area: &Area) {
        let c = preview::compose(&mut self.set, area, 0.3, Layer::Front);
        let colors = preview::light(&c, &self.palette, &art::preview::Sky::DAY);
        write(&self.out.join(format!("{name}.png")), c.w, c.h, &colors);
    }
}

fn write(path: &Path, w: i32, h: i32, colors: &[[u8; 4]]) {
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(colors.as_flattened())
        .unwrap();
}

fn blank(name: &str, kind: AreaKind, w: i32, h: i32, c: Cell) -> Area {
    let mut a = Area::new(name, kind, w, h);
    fill(&mut a, &[(0, 0), (w, 0), (w, h), (0, h)], c);
    a
}

fn back(mut p: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    p.reverse();
    p
}

/// Strip of a diagonal river or band: all triangles with lo <= x + y (or x - y) < hi.
fn slant(a: &mut Area, rising: bool, lo: i32, hi: i32, c: Cell) {
    let far = 200;
    // Polygons of tile corners along the diagonal.
    let p = if rising {
        [
            (lo + far, -far),
            (hi + far, -far),
            (hi - far, far),
            (lo - far, far),
        ]
    } else {
        [
            (lo - far, -far),
            (hi - far, -far),
            (hi + far, far),
            (lo + far, far),
        ]
    };
    fill(a, &p, c);
}

type Sheet = (&'static str, fn(&mut Studio));

const SHEETS: &[Sheet] = &[
    ("grounds", grounds),
    ("meadows", meadows),
    ("meetings", meetings),
    ("cliffs", cliffs),
    ("double", double),
    ("walls", walls),
    ("river", river),
    ("paths", paths),
    ("coast", coast),
    ("dungeon", dungeon),
    ("cave", cave),
    ("rooms", rooms),
    ("sky", sky),
    ("bridges", bridges),
    ("slanted", slanted),
    ("timings", timings),
];

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "out/tiles".into()));
    let px = args.next().map_or(32, |s| s.parse().unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut s = Studio {
        set: Tileset::new(&content, px),
        palette: art::Palette::new(&content.ramps),
        content,
        out,
    };
    let start = Instant::now();
    let only: Vec<String> = args.collect();
    for (name, draw) in SHEETS {
        if only.is_empty() || only.iter().any(|o| o == name) {
            draw(&mut s);
        }
    }
    println!(
        "{} pieces, everything in {:?}",
        s.set.len(),
        start.elapsed()
    );
}

fn grounds(s: &mut Studio) {
    let all: Vec<(u16, bool)> = s
        .content
        .materials
        .iter()
        .map(|(r, _, m)| (r.index, m.liquid.is_some()))
        .collect();
    let mut a = Area::new("grounds", AreaKind::Surface, 7 * 5, 5 * 5);
    for (i, (m, wet)) in all.iter().enumerate() {
        let (x, y) = (i as i32 % 7 * 5, i as i32 / 7 * 5);
        let form = if *wet {
            Form::Liquid { depth: 1 }
        } else {
            Form::Floor
        };
        fill(&mut a, &octagon(x, y, 5, 5, 0), cell(form, 0, *m));
    }
    s.save("grounds", &a);
}

/// Much of the same ground, to see whether it shows a grid.
fn meadows(s: &mut Studio) {
    let mut a = blank("meadows", AreaKind::Surface, 60, 40, s.floor("grass", 0));
    fill(&mut a, &octagon(36, 22, 18, 14, 5), s.floor("meadow", 0));
    s.save("meadows", &a);
}

fn meetings(s: &mut Studio) {
    let legend = |c: char| match c {
        'g' => s.floor("grass", 0),
        'd' => s.floor("dirt", 0),
        's' => s.floor("sand", 0),
        'p' => s.floor("plaza", 0),
        'n' => s.floor("snow", 0),
        'm' => s.floor("marsh", 0),
        _ => s.floor("forest_floor", 0),
    };
    let a = text(
        "meetings",
        AreaKind::Surface,
        &[
            "gggggggggggggggggggggggg",
            "gg/ddddddd\\ggg/dd\\gggggg",
            "g/ddddddddd\\ggddddgpppgg",
            "gdddd/g\\ddddggddddgpppgg",
            "gddddgggddddgg\\dd/gpppgg",
            "gdddd\\g/ddddggggggggpggg",
            "g\\ddddddddd/gdggggggpggg",
            "gg\\ddddddd/ggggddddddddd",
            "ggggdddggggggggddddddddd",
            "ssssdddssssss\\gggggggggg",
            "sssssssssssssss\\gggnnnnn",
            "sss/mmm\\ssssssss\\g/nnnnn",
            "sssmmmmmmm\\ssffff/nnnnnn",
            "sss\\mmmmmmmssfffnnnnnnnn",
            "ssssssssssssssffnnnnnnnn",
        ],
        legend,
    );
    s.save("meetings", &a);
}

fn cliffs(s: &mut Studio) {
    let (soil, grass, meadow) = (s.m("grass"), s.m("grass"), s.m("meadow"));
    let mut a = blank("cliffs", AreaKind::Surface, 30, 40, s.floor("grass", 0));
    raise(&mut a, &octagon(2, 1, 14, 14, 4), 0, soil, grass);
    // Nested tiers.
    raise(&mut a, &octagon(6, 4, 7, 7, 2), 1, soil, meadow);
    // A cliff with a recess of all angles.
    let rock = s.m("rock");
    raise(
        &mut a,
        &[
            (2, 19),
            (4, 17),
            (27, 17),
            (29, 19),
            (29, 34),
            (27, 36),
            (22, 36),
            (21, 35),
            (21, 33),
            (19, 31),
            (13, 31),
            (11, 33),
            (11, 35),
            (10, 36),
            (4, 36),
            (2, 34),
        ],
        0,
        rock,
        grass,
    );
    // A basin in it.
    let dirt = s.m("dirt");
    raise(&mut a, &back(octagon(10, 21, 10, 6, 2)), 0, rock, dirt);
    raise(
        &mut a,
        &octagon(18, 3, 10, 10, 2),
        0,
        s.m("badlands"),
        s.m("badlands"),
    );
    // Stairs on slanted walls: from their left corner at the crest, in tile diagonals.
    s.span(&mut a, "stairs", (14, 11), Dir8::SE, (2, 2));
    s.span(&mut a, "stairs", (5, 12), Dir8::SW, (2, 2));
    s.span(&mut a, "stairs", (13, 3), Dir8::NE, (1, 2));
    s.save("cliffs", &a);
}

fn double(s: &mut Studio) {
    let mut a = blank("double", AreaKind::Surface, 44, 22, s.floor("grass", 0));
    let (w, g) = (s.m("mossy_rock"), s.m("grass"));
    // Three tiers, each toe on the crest below, on all sides.
    raise(&mut a, &octagon(1, 1, 20, 20, 5), 0, w, g);
    for k in 1..3 {
        // Moving a wall in moves its corners along the mitres.
        let toe = pa_tiles::sketch::crest(&a, &octagon(1, 1, 20, 20, 5));
        let toe = if k == 2 {
            pa_tiles::sketch::crest(&a, &toe)
        } else {
            toe
        };
        raise(&mut a, &toe, k, w, g);
    }
    // Two tiers that touch in front and part behind.
    let (w, g) = (s.m("snow"), s.m("snow"));
    raise(&mut a, &octagon(23, 1, 20, 18, 4), 0, w, g);
    raise(&mut a, &octagon(26, 4, 14, 13, 3), 1, w, g);
    s.span(&mut a, "stairs", (31, 13), Dir8::S, (3, 6));
    s.save("double", &a);
}

fn walls(s: &mut Studio) {
    let names = [
        "grass",
        "rock",
        "mossy_rock",
        "badlands",
        "basalt",
        "ice",
        "crystal",
        "sand",
        "castle",
        "plaza",
        "fierce_tiles",
        "marsh",
    ];
    let mut a = blank("walls", AreaKind::Surface, 40, 27, s.floor("grass", 0));
    for (i, n) in names.iter().enumerate() {
        let (x, y) = (i as i32 % 4 * 10, i as i32 / 4 * 9);
        raise(&mut a, &octagon(x + 1, y + 1, 8, 7, 2), 0, s.m(n), s.m(n));
    }
    s.span(&mut a, "stairs", (4, 15), Dir8::S, (2, 2));
    s.span(&mut a, "ladder", (15, 15), Dir8::S, (1, 2));
    s.span(&mut a, "stairs", (1, 21), Dir8::W, (1, 2));
    s.span(&mut a, "stairs", (18, 21), Dir8::E, (1, 2));
    s.span(&mut a, "stairs", (23, 19), Dir8::N, (2, 1));
    s.save("walls", &a);
}

fn river(s: &mut Studio) {
    let mut a = blank("river", AreaKind::Surface, 30, 30, s.floor("grass", 0));
    let rock = s.m("rock");
    raise(
        &mut a,
        &[(-20, -20), (50, -20), (50, 8), (17, 8), (11, 14), (-20, 14)],
        0,
        rock,
        s.m("grass"),
    );
    let (water, rough) = (s.m("water"), s.m("rough_water"));
    a.flow = vec![None; (a.w * a.h) as usize];
    // Down over a straight wall, and over a slanted one.
    for (x0, dir) in [(3, Dir8::S), (13, Dir8::S), (22, Dir8::S)] {
        for y in 0..a.h {
            for x in x0..x0 + 3 {
                let p = Point::new(x, y);
                let i = a.index(p);
                for t in Tri::ALL {
                    let c = &mut a.tiles[i].cells[t as usize];
                    let m = if x0 == 22 { rough } else { water };
                    *c = match c.form {
                        Form::Wall { row, .. } => cell(Form::Fall { flow: dir, row }, c.level, m),
                        _ => cell(Form::Liquid { depth: 1 }, c.level, m),
                    };
                }
                a.flow[i] = Some(dir);
            }
        }
    }
    // They run into a river along a diagonal, then east.
    let deep = s.liquid("water", 1, 0);
    fill(
        &mut a,
        &[
            (0, 18),
            (6, 18),
            (12, 24),
            (30, 24),
            (30, 28),
            (10, 28),
            (3, 21),
            (0, 21),
        ],
        deep,
    );
    fill(
        &mut a,
        &[(0, 28), (30, 28), (30, 30), (0, 30)],
        s.floor("grass", 0),
    );
    fill(
        &mut a,
        &[(0, 21), (3, 21), (10, 28), (0, 28)],
        s.floor("grass", 0),
    );
    for y in 18..28 {
        for x in 0..30 {
            let i = a.index(Point::new(x, y));
            if y >= 24 {
                a.flow[i] = Some(Dir8::E);
            } else if x < 12 && x >= y - 21 && x <= y - 11 {
                a.flow[i] = Some(if x < 2 { Dir8::E } else { Dir8::SE });
            }
        }
    }
    s.span(&mut a, "plank_bridge", (3, 16), Dir8::E, (3, 1));
    s.span(&mut a, "log_bridge", (13, 19), Dir8::E, (3, 1));
    s.save("river", &a);
}

fn coast(s: &mut Studio) {
    let mut a = blank("coast", AreaKind::Surface, 36, 26, s.liquid("water", 4, 0));
    for (i, d) in [3u8, 2, 1].into_iter().enumerate() {
        let k = 3 - i as i32;
        fill(
            &mut a,
            &octagon(5 - k, 4 - k, 18 + 2 * k, 14 + 2 * k, 4 + k / 2),
            s.liquid("water", d, 0),
        );
    }
    fill(&mut a, &octagon(5, 4, 18, 14, 4), s.floor("sand", 0));
    fill(&mut a, &octagon(8, 6, 12, 9, 3), s.floor("grass", 0));
    fill(&mut a, &octagon(12, 9, 4, 3, 1), s.liquid("water", 1, 0));
    // A rocky point without a beach, a pool of lava and a swamp.
    raise(
        &mut a,
        &octagon(25, 2, 10, 10, 3),
        0,
        s.m("rock"),
        s.m("rock"),
    );
    fill(&mut a, &octagon(28, 4, 4, 3, 1), s.liquid("lava", 1, 1));
    fill(&mut a, &octagon(26, 15, 9, 9, 3), s.floor("marsh", 0));
    fill(&mut a, &octagon(28, 17, 5, 4, 1), s.liquid("swamp", 1, 0));
    s.span(&mut a, "dock", (23, 10), Dir8::E, (4, 1));
    s.span(&mut a, "dock", (12, 18), Dir8::S, (2, 5));
    s.save("coast", &a);
}

fn room(a: &mut Area, toe: &[(i32, i32)], wall: u16, floor: u16) {
    raise(a, &back(toe.to_vec()), 0, wall, floor);
}

fn dungeon(s: &mut Studio) {
    let mut a = Area::new("dungeon", AreaKind::Built, 44, 24);
    room(
        &mut a,
        &octagon(4, 4, 12, 9, 0),
        s.m("calm_tiles"),
        s.m("calm_tiles"),
    );
    fill(&mut a, &octagon(8, 7, 4, 3, 0), s.liquid("water", 1, 0));
    // An L.
    room(
        &mut a,
        &[(20, 4), (39, 4), (39, 10), (28, 10), (28, 18), (20, 18)],
        s.m("fierce_tiles"),
        s.m("fierce_tiles"),
    );
    // A hole in it, and corners cut.
    fill(&mut a, &octagon(22, 11, 4, 4, 1), Cell::default());
    fill(&mut a, &octagon(31, 6, 5, 2, 0), s.liquid("lava", 1, 0));
    room(
        &mut a,
        &octagon(32, 14, 9, 7, 2),
        s.m("old_tiles"),
        s.m("old_tiles"),
    );
    room(
        &mut a,
        &octagon(4, 17, 11, 4, 0),
        s.m("castle"),
        s.m("planks"),
    );
    s.save("dungeon", &a);
}

fn cave(s: &mut Studio) {
    let mut a = Area::new("cave", AreaKind::Cave, 34, 26);
    room(
        &mut a,
        &[
            (7, 5),
            (24, 5),
            (28, 9),
            (28, 15),
            (26, 17),
            (22, 17),
            (20, 19),
            (20, 20),
            (18, 22),
            (9, 22),
            (5, 18),
            (5, 7),
        ],
        s.m("cave_floor"),
        s.m("cave_floor"),
    );
    fill(&mut a, &octagon(9, 14, 7, 6, 2), s.liquid("water", 1, 0));
    raise(
        &mut a,
        &octagon(15, 7, 9, 7, 2),
        0,
        s.m("crystal"),
        s.m("crystal"),
    );
    s.save("cave", &a);
}

/// Five rooms and corridors with little between them.
fn rooms(s: &mut Studio) {
    for (name, kind, walls) in [
        (
            "rooms",
            AreaKind::Built,
            [
                "calm_tiles",
                "fierce_tiles",
                "castle",
                "old_tiles",
                "castle",
            ],
        ),
        ("caves", AreaKind::Cave, ["cave_floor"; 5]),
    ] {
        let mut a = Area::new(name, kind, 46, 38);
        let toes: [Vec<(i32, i32)>; 5] = [
            octagon(5, 5, 10, 7, 0),
            octagon(18, 4, 9, 9, 2),
            octagon(30, 5, 10, 8, 1),
            octagon(6, 21, 11, 9, 3),
            vec![(21, 21), (39, 21), (39, 27), (31, 27), (31, 32), (21, 32)],
        ];
        for (toe, w) in toes.iter().zip(walls) {
            room(&mut a, toe, s.m(w), s.m(w));
        }
        // A cross passage below the upper rooms, one tier deep like them.
        room(
            &mut a,
            &octagon(9, 15, 26, 3, 0),
            s.m(walls[2]),
            s.m(walls[2]),
        );
        // Doors through the shared walls: floor from room to passage.
        for (x, y0, y1, k) in [
            (9, 11, 16, 0),
            (22, 12, 16, 1),
            (33, 12, 16, 2),
            (11, 17, 22, 3),
            (28, 17, 22, 4),
        ] {
            fill(&mut a, &octagon(x, y0, 2, y1 - y0, 0), s.floor(walls[k], 0));
        }
        // A pit in one room that must stay open.
        fill(&mut a, &octagon(24, 24, 4, 5, 1), Cell::default());
        s.save(name, &a);
    }
}

fn paths(s: &mut Studio) {
    let mut a = blank("paths", AreaKind::Surface, 60, 45, s.floor("grass", 0));
    for (i, name) in ["dirt", "cobble", "planks"].into_iter().enumerate() {
        let c = s.floor(name, 0);
        let y = i as i32 * 15;
        // Straight ways, one to three wide, with their ends.
        fill(&mut a, &octagon(1, y + 1, 12, 1, 0), c);
        fill(&mut a, &octagon(1, y + 4, 12, 2, 0), c);
        fill(&mut a, &octagon(1, y + 8, 12, 3, 0), c);
        fill(&mut a, &octagon(4, y + 1, 1, 12, 0), c);
        fill(&mut a, &octagon(9, y + 2, 2, 11, 0), c);
        // A ring with all eight directions, a cross in it and one way out.
        let (x, y) = (16, y + 1);
        fill(&mut a, &octagon(x, y, 13, 13, 4), c);
        fill(&mut a, &octagon(x + 2, y + 2, 9, 9, 3), s.floor("grass", 0));
        fill(&mut a, &octagon(x + 6, y + 2, 1, 9, 0), c);
        fill(&mut a, &octagon(x + 2, y + 6, 15, 1, 0), c);
        // Diagonals of three widths, crossing.
        let mut slope = |x: i32, y: i32, long: i32, wide: i32, up: bool| {
            let k = if up { -1 } else { 1 };
            fill(
                &mut a,
                &[
                    (x, y),
                    (x + long, y + k * long),
                    (x + long + wide, y + k * long),
                    (x + wide, y),
                ],
                c,
            );
        };
        slope(34, y, 12, 1, false);
        slope(34, y + 12, 12, 2, true);
        slope(44, y + 1, 11, 3, false);
        // Steps of one tile: a way that winds.
        for (px, py) in [
            (50, 0),
            (51, 0),
            (52, 0),
            (52, 1),
            (52, 2),
            (53, 2),
            (54, 2),
            (54, 3),
            (54, 4),
            (55, 4),
            (56, 4),
            (57, 4),
            (57, 5),
            (57, 6),
            (57, 7),
        ] {
            fill(&mut a, &octagon(px, y + py, 1, 1, 0), c);
        }
    }
    s.save("paths", &a);
}

fn sky(s: &mut Studio) {
    let mut a = Area::new("sky", AreaKind::Surface, 38, 26);
    fill(&mut a, &octagon(2, 2, 13, 9, 3), s.floor("grass", 0));
    fill(&mut a, &octagon(6, 4, 5, 4, 1), s.liquid("cloud", 1, 0));
    fill(&mut a, &octagon(20, 1, 14, 8, 2), s.floor("meadow", 0));
    raise(
        &mut a,
        &octagon(24, 2, 7, 6, 1),
        0,
        s.m("rock"),
        s.m("meadow"),
    );
    fill(
        &mut a,
        &[(5, 17), (16, 17), (16, 21), (12, 21), (12, 23), (5, 23)],
        s.floor("plaza", 0),
    );
    fill(&mut a, &octagon(22, 14, 12, 8, 2), s.floor("snow", 0));
    // A stream that pours off the edge.
    fill(&mut a, &octagon(26, 17, 3, 5, 0), s.liquid("water", 1, 0));
    s.span(&mut a, "rope_bridge", (15, 5), Dir8::E, (5, 1));
    s.span(&mut a, "rock_bridge", (16, 18), Dir8::E, (6, 1));
    s.span(&mut a, "rope_bridge", (8, 11), Dir8::S, (1, 6));
    s.save("sky", &a);
}

const BRIDGES: [&str; 5] = [
    "plank_bridge",
    "rope_bridge",
    "stone_bridge",
    "log_bridge",
    "rock_bridge",
];

fn bridges(s: &mut Studio) {
    let mut a = blank("bridges", AreaKind::Surface, 46, 30, s.floor("grass", 0));
    let c = s.liquid("water", 1, 0);
    let mut x = 1;
    for long in [2, 4, 9] {
        fill(&mut a, &octagon(x + 1, 0, long, 14, 0), c);
        for (i, n) in BRIDGES.iter().enumerate() {
            if i < 5 {
                s.span(
                    &mut a,
                    n,
                    (x + 1, 1 + i as i32 * 3 - i32::from(i > 2)),
                    Dir8::E,
                    (long as u16, if i == 2 { 2 } else { 1 }),
                );
            }
        }
        x += long + 3;
    }
    let mut x = 26;
    for (i, n) in BRIDGES.iter().enumerate() {
        let wide = if i == 2 { 2 } else { 1 };
        fill(&mut a, &octagon(x, 2, wide + 2, 3, 0), c);
        fill(&mut a, &octagon(x, 7, wide + 2, 6, 0), c);
        s.span(&mut a, n, (x + 1, 2), Dir8::S, (wide as u16, 3));
        s.span(&mut a, n, (x + 1, 7), Dir8::N, (wide as u16, 6));
        x += wide + 3;
    }
    // Over the void.
    fill(&mut a, &octagon(0, 17, 46, 11, 0), Cell::default());
    fill(&mut a, &octagon(0, 17, 3, 11, 0), s.floor("grass", 0));
    fill(&mut a, &octagon(13, 17, 4, 11, 0), s.floor("grass", 0));
    fill(&mut a, &octagon(33, 17, 4, 11, 0), s.floor("grass", 0));
    for (i, n) in ["rope_bridge", "stone_bridge", "rock_bridge", "plank_bridge"]
        .iter()
        .enumerate()
    {
        let wide = if i == 1 { 2 } else { 1 };
        s.span(
            &mut a,
            n,
            (3, 17 + 3 * i as i32 - i32::from(i > 1) / 2),
            Dir8::E,
            (10, wide),
        );
        s.span(&mut a, n, (17, 17 + 3 * i as i32), Dir8::E, (16, wide));
    }
    s.save("bridges", &a);
}

fn slanted(s: &mut Studio) {
    let mut a = blank("slanted", AreaKind::Surface, 40, 34, s.floor("grass", 0));
    let c = s.liquid("water", 1, 0);
    // Rivers along both diagonals, crossed at right angles.
    slant(&mut a, false, 0, 6, c);
    slant(&mut a, true, 52, 58, c);
    for (i, n) in BRIDGES.iter().enumerate() {
        let wide = if i == 2 { 3 } else { 2 };
        // From the lower left bank up to the upper right one.
        let y = 5 + 4 * i as i32;
        s.span(&mut a, n, (y, y), Dir8::NE, (6, wide));
        let y = 14 + 4 * i as i32;
        s.span(&mut a, n, (52 - y, y), Dir8::SE, (6, wide));
    }
    s.save("slanted", &a);
}

/// Laying and baking a chunk that has some of everything.
fn timings(s: &mut Studio) {
    let mut worst = blank("mixed", AreaKind::Surface, 64, 64, s.floor("grass", 0));
    for (x, y) in [(1, 1), (17, 1), (1, 17), (17, 17), (33, 9)] {
        raise(
            &mut worst,
            &octagon(x, y, 14, 14, 3),
            0,
            s.m("rock"),
            s.m("meadow"),
        );
        fill(
            &mut worst,
            &octagon(x + 4, y + 4, 5, 4, 1),
            s.liquid("water", 1, 1),
        );
    }
    slant(&mut worst, false, -2, 1, s.floor("dirt", 0));
    let plain = blank("plain", AreaKind::Surface, 64, 64, s.floor("grass", 0));
    let mut room = Area::new("room", AreaKind::Built, 32, 32);
    self::room(
        &mut room,
        &octagon(4, 4, 24, 24, 2),
        s.m("castle"),
        s.m("castle"),
    );
    for a in [&plain, &worst, &room] {
        let mut set = Tileset::new(&s.content, s.set.px() as u16);
        let n = set.lay(a, Point::default()).len();
        let mut each: Vec<_> = (0..400)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(set.lay(a, Point::default()));
                start.elapsed()
            })
            .collect();
        each.sort_unstable();
        let (best, middle) = (each[0], each[each.len() / 2]);
        let start = Instant::now();
        let new = set.bake().len();
        let all = start.elapsed();
        let start = Instant::now();
        for i in 0..new as u32 {
            std::hint::black_box(set.bake_one(i));
        }
        println!(
            "{}: {n} instances laid in {middle:?} (best {best:?}); {new} pieces baked in {all:?}, {:?} on one thread",
            a.name,
            start.elapsed()
        );
    }
}
