//! Pictures of test areas, composed on the CPU: `cargo run --release -p pa_tiles --example tiles-sheet -- [folder] [px] [sheet ...]`.

use art::preview::Sky;
use content::Content;
use core_::{Area, AreaKind, Building, Cell, Dir8, Form, Placed, Point, Tri};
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
        self.save_under(name, area, &Sky::DAY);
    }

    fn save_under(&mut self, name: &str, area: &Area, sky: &Sky) {
        let c = preview::compose(&mut self.set, area, 0.3, Layer::Front);
        let colors = preview::light(&c, &self.palette, sky);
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
    ("mouths", mouths),
    ("bank", high_bank),
    ("gates", gates),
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
    ("ends", ends),
    ("sky", sky),
    ("bridges", bridges),
    ("houses", houses),
    ("town", town),
    ("roofs", roofs),
    ("covers", covers),
    ("laying", laying),
    ("ruins", ruins),
    ("motion", motion),
    ("gusts", gusts),
    ("slanted", slanted),
    ("timings", timings),
];

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "out/tiles".into()));
    let px = args.next().map_or(32, |s| s.parse().unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let content = std::env::var_os("CONTENT")
        .map_or_else(Content::embedded, |root| Content::folder(Path::new(&root)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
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
    let mut a = Area::new(
        "grounds",
        AreaKind::Surface,
        8 * 5,
        (all.len() as i32 + 7) / 8 * 5,
    );
    for (i, (m, wet)) in all.iter().enumerate() {
        let (x, y) = (i as i32 % 8 * 5, i as i32 / 8 * 5);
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
    // The middle channel turns southeast across the slanted wall. Its two
    // banks follow x-y=1 and x-y=5, cutting their tiles in half.
    for y in 0..a.h {
        let start = 1 + y.clamp(6, 15);
        let diagonal = (6..15).contains(&y);
        for (xs, m) in [
            (3..6, water),
            (start..start + 4 + i32::from(diagonal), water),
            (22..25, rough),
        ] {
            let slant = diagonal && xs.start == start;
            for x in xs {
                let i = a.index(Point::new(x, y));
                for t in Tri::ALL {
                    if slant {
                        let (dx, dy) = t.side().delta();
                        if !(2..10).contains(&(2 * (x - y) + dx - dy)) {
                            continue;
                        }
                    }
                    let c = &mut a.tiles[i].cells[t as usize];
                    *c = match c.form {
                        Form::Wall { row, face } => {
                            cell(Form::Fall { flow: face, row }, c.level, m)
                        }
                        _ => cell(Form::Liquid { depth: 1 }, c.level, m),
                    };
                }
                a.flow[i] = Some(if slant { Dir8::SE } else { Dir8::S });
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
    s.span(&mut a, "log_bridge", (16, 19), Dir8::E, (4, 1));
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

/// Where floors end over a liquid, over a pit in a room, and in the sky, with square and slanting corners of both sorts.
fn ends(s: &mut Studio) {
    let (water, void) = (s.liquid("water", 1, 0), Cell::default());
    for (kind, name, below, floors) in [
        (
            AreaKind::Built,
            "ends-water",
            water,
            ["plaza", "cobble", "mud", "badlands"],
        ),
        (
            AreaKind::Built,
            "ends-void",
            void,
            ["plaza", "calm_tiles", "grass", "cave_floor"],
        ),
        (
            AreaKind::Surface,
            "ends-sky",
            void,
            ["plaza", "cobble", "grass", "badlands"],
        ),
    ] {
        let mut a = blank(name, kind, 34, 13, below);
        for (i, floor) in floors.into_iter().enumerate() {
            let x = 1 + i as i32 * 8;
            let floor = s.floor(floor, 0);
            fill(&mut a, &octagon(x, 1, 3, 3, 0), floor);
            fill(&mut a, &octagon(x + 4, 1, 3, 3, 1), floor);
            // A tooth, a notch, and one side that slants into the other.
            let shape = [
                (0, 5),
                (3, 5),
                (3, 6),
                (4, 6),
                (6, 4),
                (7, 4),
                (7, 10),
                (5, 8),
                (3, 10),
                (2, 10),
                (2, 8),
                (0, 8),
            ];
            fill(&mut a, &shape.map(|(dx, dy)| (x + dx, dy)), floor);
        }
        s.save(name, &a);
    }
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

/// A building from a drawing of its footprint: `#` whole tiles, `D` one with a door, and corners cut by the
/// triangles named n e s w after the side that is left whole: `a` keeps south and east, `b` south and west,
/// `c` north and east, `d` north and west.
fn building(
    s: &Studio,
    shell: &str,
    at: (i32, i32),
    plan: &[&str],
    floors: u8,
    family: u32,
    seed: u32,
    ruin: u8,
) -> Building {
    let shell = s
        .content
        .shells
        .find(shell)
        .unwrap_or_else(|| panic!("no {shell}"))
        .index;
    let w = plan.iter().map(|l| l.len()).max().unwrap_or(0);
    let mut cells = Vec::new();
    let mut doors = Vec::new();
    for (y, line) in plan.iter().enumerate() {
        for x in 0..w {
            let c = line.as_bytes().get(x).copied().unwrap_or(b' ');
            cells.push(match c {
                b' ' => 0,
                b'a' => 0b0110,
                b'b' => 0b1100,
                b'c' => 0b0011,
                b'd' => 0b1001,
                _ => 15,
            });
            if c == b'D' {
                doors.push((x as u8, y as u8));
            }
        }
    }
    Building {
        shell,
        at: Point::new(at.0, at.1),
        w: w as u8,
        h: plan.len() as u8,
        cells,
        floors,
        doors,
        level: 0,
        family,
        seed,
        ruin,
        stands: Vec::new(),
    }
}

/// A building of a sheet: shell, place, plan, floors, family, seed and percent of ruin.
type Lot<'a> = (&'a str, (i32, i32), &'a [&'a str], u8, u32, u32, u8);

fn houses(s: &mut Studio) {
    let mut a = blank("houses", AreaKind::Surface, 60, 43, s.floor("grass", 0));
    let c = s.floor("dirt", 0);
    for y in [11, 25, 40] {
        fill(&mut a, &octagon(0, y, 60, 2, 0), c);
    }
    let all: [Lot; 12] = [
        (
            "cottage",
            (2, 7),
            &["#####", "#####", "#####", "##D##"],
            1,
            1,
            1,
            0,
        ),
        (
            "cottage",
            (10, 6),
            &["###   ", "######", "######", "####D#", "###   "],
            1,
            1,
            2,
            0,
        ),
        (
            "townhouse",
            (20, 6),
            &["####", "####", "####", "####", "#D##"],
            3,
            2,
            3,
            0,
        ),
        (
            "townhouse",
            (27, 7),
            &["#######", "#######", "#######", "###D###"],
            2,
            2,
            5,
            0,
        ),
        (
            "townhouse",
            (38, 6),
            &["a#####b", "#######", "#######", "#######", "c##D##d"],
            2,
            3,
            6,
            0,
        ),
        (
            "farmhouse",
            (49, 6),
            &["########", "########", "########", "###  ###", "##D  ###"],
            1,
            4,
            7,
            0,
        ),
        (
            "manor",
            (2, 19),
            &[
                "##     ##",
                "#########",
                "#########",
                "#########",
                "##  D  ##",
                "##     ##",
            ],
            2,
            5,
            8,
            0,
        ),
        (
            "chapel",
            (16, 17),
            &[
                " ### ", "#####", "#####", " ### ", " ### ", " ### ", " ### ", " #D# ",
            ],
            1,
            5,
            9,
            0,
        ),
        (
            "desert_house",
            (26, 20),
            &["######  ", "########", "########", "###D####"],
            1,
            6,
            10,
            0,
        ),
        (
            "desert_house",
            (38, 20),
            &["####", "####", "####", "##D#"],
            2,
            6,
            12,
            0,
        ),
        (
            "cottage",
            (47, 20),
            &["######", "######", "######", "##D###"],
            1,
            1,
            13,
            55,
        ),
        (
            "castle",
            (3, 33),
            &[
                "################",
                "################",
                "################",
                "################",
                "################",
                "################",
                "#######D########",
            ],
            2,
            7,
            14,
            0,
        ),
    ];
    for (shell, at, plan, floors, family, seed, ruin) in all {
        let b = building(s, shell, at, plan, floors, family, seed, ruin);
        a.buildings.push(b);
    }
    let more: [Lot; 3] = [
        (
            "keep",
            (24, 35),
            &[
                "a########b",
                "##########",
                "##########",
                "##########",
                "####D#####",
            ],
            2,
            8,
            15,
            45,
        ),
        (
            "townhouse",
            (39, 36),
            &["######", "######", "######", "##D###"],
            2,
            2,
            16,
            60,
        ),
        (
            "manor",
            (50, 35),
            &["a####b", "######", "######", "######", "c#D##d"],
            3,
            9,
            17,
            0,
        ),
    ];
    for (shell, at, plan, floors, family, seed, ruin) in more {
        let b = building(s, shell, at, plan, floors, family, seed, ruin);
        a.buildings.push(b);
    }
    s.save("houses", &a);
}

/// One family by a square, with other seeds: a town that looks like one, and people could walk between.
fn town(s: &mut Studio) {
    let mut a = blank("town", AreaKind::Surface, 42, 38, s.floor("grass", 0));
    let c = s.floor("cobble", 0);
    fill(&mut a, &octagon(13, 14, 16, 12, 4), c);
    fill(&mut a, &octagon(0, 18, 42, 3, 0), c);
    fill(&mut a, &octagon(19, 0, 3, 38, 0), c);
    fill(&mut a, &octagon(17, 17, 7, 5, 1), s.floor("plaza", 0));
    fill(&mut a, &octagon(19, 18, 3, 2, 0), s.liquid("water", 1, 0));
    let family = 21;
    for (i, (at, plan, floors)) in [
        (
            (2, 13),
            &["######", "######", "######", "######", "##D###"][..],
            2,
        ),
        ((9, 9), &["#####", "#####", "#####", "##D##"][..], 2),
        (
            (24, 9),
            &["########", "########", "########", "#####  D"][..],
            1,
        ),
        (
            (33, 12),
            &["a####b", "######", "######", "######", "######", "##D###"][..],
            3,
        ),
        (
            (2, 28),
            &["###    ", "#######", "#######", "####D##", "###    "][..],
            2,
        ),
        ((11, 29), &["#####", "#####", "#####", "###D#"][..], 1),
        (
            (24, 28),
            &["#######", "#######", "#######", "c##D##d"][..],
            2,
        ),
        ((34, 29), &["#####", "#####", "#####", "#D###"][..], 3),
    ]
    .into_iter()
    .enumerate()
    {
        let b = building(s, "townhouse", at, plan, floors, family, 40 + i as u32, 0);
        a.buildings.push(b);
    }
    s.save("town", &a);
    s.save_under("night", &a, &Sky::NIGHT);
}

/// Level roofs from small to large.
fn roofs(s: &mut Studio) {
    let mut a = blank("roofs", AreaKind::Surface, 58, 40, s.floor("sand", 0));
    let all: [Lot; 9] = [
        ("desert_house", (2, 4), &["###", "###", "#D#"], 1, 3, 1, 0),
        (
            "desert_house",
            (8, 3),
            &["#####", "#####", "#####", "##D##"],
            2,
            3,
            2,
            0,
        ),
        (
            "desert_house",
            (16, 3),
            &["########", "########", "########", "####    ", "#D##    "],
            1,
            3,
            3,
            0,
        ),
        (
            "desert_house",
            (27, 3),
            &[
                "##########",
                "##########",
                "##########",
                "##########",
                "##########",
                "####D#####",
            ],
            1,
            4,
            4,
            0,
        ),
        (
            "keep",
            (41, 4),
            &["a######b", "########", "########", "########", "###D####"],
            2,
            8,
            5,
            0,
        ),
        (
            "castle",
            (2, 20),
            &["######", "######", "######", "######", "##D###"],
            2,
            7,
            6,
            0,
        ),
        (
            "castle",
            (12, 18),
            &["####################"; 14],
            2,
            7,
            7,
            0,
        ),
        (
            "castle",
            (36, 19),
            &[
                "#######      #######",
                "#######      #######",
                "####################",
                "####################",
                "####################",
                "####################",
                "####################",
                "#######      #######",
                "#######      #######",
                "#######      #######",
            ],
            2,
            9,
            8,
            0,
        ),
        (
            "keep",
            (36, 34),
            &["##########", "##########", "##########", "####D#####"],
            1,
            8,
            9,
            0,
        ),
    ];
    for (shell, at, plan, floors, family, seed, ruin) in all {
        let b = building(s, shell, at, plan, floors, family, seed, ruin);
        a.buildings.push(b);
    }
    s.save("roofs", &a);
}

/// A building of a shell whose roof is of this material, form and line, and nothing else.
fn roofed(
    s: &Studio,
    material: &str,
    form: content::RoofForm,
    line: content::RoofLine,
) -> (Studio, &'static str) {
    let name = "shop";
    let mut content = std::env::var_os("CONTENT")
        .map_or_else(Content::embedded, |root| Content::folder(Path::new(&root)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let shell = content.shells.find(name).unwrap();
    let m = content.materials.find(material).unwrap();
    let roof = &mut content.shells[shell].roof;
    roof.forms = vec![(form, 1.0)];
    roof.lines = vec![(line, 1.0)];
    roof.materials = vec![(m, 1.0)];
    let set = Tileset::new(&content, s.set.px() as u16);
    let palette = art::Palette::new(&content.ramps);
    let out = s.out.clone();
    let studio = Studio {
        content,
        set,
        palette,
        out,
    };
    (studio, name)
}

/// Everything that is laid on roofs, on hips and gables of every line. One picture for each material.
fn covers(s: &mut Studio) {
    use content::RoofForm::{Gable, Hip};
    use content::RoofLine::{Broken, Hat, Round, Straight};
    let all: Vec<String> = s
        .content
        .materials
        .iter()
        .filter(|(_, _, m)| m.cover.is_some())
        .map(|(_, n, _)| n.to_owned())
        .collect();
    let square: &[&str] = &["#####", "#####", "#####", "##D##"];
    let cut: &[&str] = &["a###b", "#####", "#####", "c#D#d"];
    let deep: &[&str] = &["####", "####", "####", "#D##"];
    for name in &all {
        let mut strip: Vec<(i32, i32, Vec<[u8; 4]>)> = Vec::new();
        for (form, line, plan) in [
            (Hip, Straight, square),
            (Hip, Hat, square),
            (Hip, Broken, square),
            (Hip, Round, square),
            (Hip, Straight, cut),
            (Gable, Straight, square),
            (Gable, Round, deep),
        ] {
            let (mut own, shell) = roofed(s, name, form, line);
            let mut a = blank("cover", AreaKind::Surface, 6, 8, own.floor("sand", 0));
            // An even seed and one odd, for ridges along both ways where the plan is square.
            let b = building(
                &own,
                shell,
                (0, 3),
                plan,
                1,
                3,
                4 + plan.len() as u32 % 2,
                0,
            );
            a.buildings.push(b);
            let c = preview::compose(&mut own.set, &a, 0.3, Layer::Front);
            strip.push((c.w, c.h, preview::light(&c, &own.palette, &Sky::DAY)));
        }
        let h = strip[0].1;
        let mut colors = Vec::new();
        for y in 0..h {
            for (w, _, c) in &strip {
                colors.extend_from_slice(&c[(y * w) as usize..((y + 1) * w) as usize]);
            }
        }
        let w = strip.iter().map(|s| s.0).sum();
        write(&s.out.join(format!("cover-{name}.png")), w, h, &colors);
    }
}

/// How long houses take, one after the other from nothing, as in one worker: the first of a kind and all later ones.
fn laying(s: &mut Studio) {
    let names: Vec<String> = s
        .content
        .shells
        .iter()
        .map(|(_, n, _)| n.to_owned())
        .collect();
    let mut set = Tileset::new(&s.content, s.set.px() as u16);
    let plan: &[&str] = &["#######", "#######", "#######", "####   ", "#D##   "];
    for round in 0..3 {
        let mut a = blank("laying", AreaKind::Surface, 64, 64, s.floor("sand", 0));
        for (i, name) in names.iter().enumerate() {
            let at = (i as i32 % 7 * 9, 3 + i as i32 / 7 * 9);
            let b = building(s, name, at, plan, 1, 3, 90 + (round * 100 + i) as u32, 0);
            a.buildings.push(b);
        }
        for x in 0..4 {
            set.lay(&a, Point::new(x % 2, x / 2));
        }
        let mut all = std::time::Duration::ZERO;
        let mut most = all;
        let mut n = 0;
        for i in 0..set.len() as u32 {
            if set.piece(i).is_some() || !matches!(set.key(i), Some(pa_tiles::Key::Shell { .. })) {
                continue;
            }
            let start = Instant::now();
            set.bake_if(|k, _| k == i);
            let took = start.elapsed();
            all += took;
            most = most.max(took);
            n += 1;
        }
        println!(
            "{} houses, {n} pieces: {all:?}, the longest {most:?}",
            names.len()
        );
    }
}

/// Each sort of building falling down, more from left to right.
fn ruins(s: &mut Studio) {
    let mut a = blank("ruins", AreaKind::Surface, 46, 50, s.floor("grass", 0));
    let shells: [(&str, &[&str], u8); 5] = [
        ("cottage", &["#######", "#######", "#######", "##D####"], 1),
        (
            "townhouse",
            &["###    ", "#######", "#######", "####D##"],
            2,
        ),
        ("manor", &["a#####b", "#######", "#######", "###D###"], 2),
        (
            "castle",
            &[
                "#########",
                "#########",
                "#########",
                "#########",
                "####D####",
            ],
            2,
        ),
        (
            "keep",
            &[
                "#########",
                "#########",
                "#########",
                "#########",
                "####D####",
            ],
            2,
        ),
    ];
    for (row, (shell, plan, floors)) in shells.into_iter().enumerate() {
        for (k, ruin) in [25, 50, 70, 90].into_iter().enumerate() {
            let y = [4, 13, 23, 33, 44][row];
            let seed = (row * 4 + k) as u32 + 30;
            let b = building(
                s,
                shell,
                (1 + 11 * k as i32, y),
                plan,
                floors,
                2,
                seed,
                ruin,
            );
            a.buildings.push(b);
        }
    }
    s.save("ruins", &a);
}

/// A meadow at four moments, to see the wind go through it.
fn gusts(s: &mut Studio) {
    let a = blank("gusts", AreaKind::Surface, 16, 12, s.floor("meadow", 0));
    let (w, h) = (a.w * s.set.px(), a.h * s.set.px());
    let mut out = vec![[13, 9, 24, 255]; (w * h * 4) as usize];
    for f in 0..4 {
        let c = preview::compose(&mut s.set, &a, f as f32 * 0.6, Layer::Front);
        let colors = preview::light(&c, &s.palette, &Sky::DAY);
        for (i, color) in colors.iter().enumerate() {
            let (x, y) = (i as i32 % w + f % 2 * w, i as i32 / w + f / 2 * h);
            out[(y * 2 * w + x) as usize] = *color;
        }
    }
    write(&s.out.join("gusts.png"), 2 * w, 2 * h, &out);
}

/// Frame strips of what moves: a row for each scene, an eighth of a second from one picture to the next.
fn motion(s: &mut Studio) {
    const FRAMES: i32 = 8;
    let mut scenes: Vec<Area> = Vec::new();
    // A fall into a river, with its lip, sides and foot.
    let mut a = blank("fall", AreaKind::Surface, 5, 6, s.floor("grass", 0));
    raise(
        &mut a,
        &[(-9, -9), (14, -9), (14, 4), (-9, 4)],
        0,
        s.m("rock"),
        s.m("grass"),
    );
    a.flow = vec![Some(Dir8::S); 30];
    for y in 0..6 {
        for x in 1..4 {
            for t in Tri::ALL {
                let i = a.index(Point::new(x, y));
                let c = &mut a.tiles[i].cells[t as usize];
                *c = match c.form {
                    Form::Wall { row, .. } => {
                        cell(Form::Fall { flow: Dir8::S, row }, c.level, s.m("water"))
                    }
                    _ => cell(Form::Liquid { depth: 1 }, c.level, s.m("water")),
                };
            }
        }
    }
    scenes.push(a);
    let mut a = blank("shore", AreaKind::Surface, 5, 4, s.liquid("water", 2, 0));
    fill(&mut a, &octagon(0, 0, 5, 4, 0), s.liquid("water", 1, 0));
    fill(
        &mut a,
        &[(0, 0), (4, 0), (1, 3), (0, 3)],
        s.floor("sand", 0),
    );
    fill(&mut a, &[(0, 0), (2, 0), (0, 2)], s.floor("grass", 0));
    scenes.push(a);
    let mut a = blank("lava", AreaKind::Surface, 5, 3, s.liquid("lava", 1, 0));
    fill(&mut a, &octagon(0, 0, 2, 1, 0), s.floor("basalt", 0));
    scenes.push(a);
    let mut a = blank(
        "rapids",
        AreaKind::Surface,
        5,
        3,
        s.liquid("rough_water", 1, 0),
    );
    a.flow = vec![Some(Dir8::E); 15];
    scenes.push(a);
    scenes.push(blank(
        "grass",
        AreaKind::Surface,
        5,
        4,
        s.floor("meadow", 0),
    ));

    let px = s.set.px();
    let gap = px / 8;
    let (w, h) = (
        FRAMES * (5 * px + gap),
        scenes.iter().map(|a| a.h * px + gap).sum::<i32>(),
    );
    let mut out = vec![[13, 9, 24, 255]; (w * h) as usize];
    let mut top = 0;
    for a in &scenes {
        for f in 0..FRAMES {
            let c = preview::compose(&mut s.set, a, f as f32 / 8.0, Layer::Front);
            let colors = preview::light(&c, &s.palette, &Sky::DAY);
            for (i, color) in colors.iter().enumerate() {
                let (x, y) = (i as i32 % c.w, i as i32 / c.w);
                out[((top + y) * w + f * (5 * px + gap) + x) as usize] = *color;
            }
        }
        top += a.h * px + gap;
    }
    write(&s.out.join("motion.png"), w, h, &out);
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
    let mut castle = blank("castle", AreaKind::Surface, 32, 32, s.floor("grass", 0));
    let b = building(s, "castle", (8, 16), &["################"; 9], 2, 1, 1, 0);
    castle.buildings.push(b);
    for a in [&plain, &worst, &room, &castle] {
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
        // One after the other from nothing, as one worker would: how long all take, and the longest of them.
        let new = set.len() as u32;
        let mut one: Vec<_> = (0..new)
            .map(|i| {
                let start = Instant::now();
                std::hint::black_box(set.bake_one(i));
                start.elapsed()
            })
            .collect();
        one.sort_unstable();
        let (sum, longest) = (one.iter().sum::<std::time::Duration>(), one[one.len() - 1]);
        let mut set = Tileset::new(&s.content, s.set.px() as u16);
        set.lay(a, Point::default());
        let start = Instant::now();
        set.bake();
        let all = start.elapsed();
        println!(
            "{}: {n} instances laid in {middle:?} (best {best:?}); {new} pieces baked in {all:?}, on one thread in {sum:?} and the longest in {longest:?}",
            a.name,
        );
    }
}

/// A river entering the back and side of a chamber, with and without a fall.
fn mouths(s: &mut Studio) {
    let mut a = Area::new("mouths", AreaKind::Cave, 19, 13);
    room(
        &mut a,
        &octagon(3, 4, 13, 6, 1),
        s.m("rock"),
        s.m("cave_floor"),
    );
    let wet = s.liquid("water", 1, 0);
    fill(&mut a, &octagon(6, 4, 3, 6, 0), wet);
    fill(&mut a, &octagon(12, 4, 2, 4, 0), wet);
    fill(&mut a, &octagon(8, 6, 8, 2, 0), wet);
    let fall = Cell {
        form: Form::Fall {
            flow: Dir8::S,
            row: 0,
        },
        ..wet
    };
    fill(&mut a, &octagon(6, 3, 3, 1, 0), fall);
    s.save("mouths", &a);

    // From one tile to five, including a spring across a texture wrap.
    let mut b = Area::new("streams", AreaKind::Cave, 22, 14);
    room(
        &mut b,
        &octagon(3, 4, 16, 7, 1),
        s.m("rock"),
        s.m("cave_floor"),
    );
    for (x, width) in [(5, 1), (7, 2), (11, 5)] {
        fill(&mut b, &octagon(x, 4, width, 7, 0), wet);
        fill(&mut b, &octagon(x, 3, width, 1, 0), fall);
    }
    fill(&mut b, &octagon(3, 6, 16, 3, 0), wet);
    s.save("streams", &b);
}

fn high_bank(s: &mut Studio) {
    let mut a = blank("bank", AreaKind::Surface, 22, 14, s.floor("meadow", 3));
    raise(
        &mut a,
        &octagon(1, 1, 20, 7, 2),
        3,
        s.m("rock"),
        s.m("grass"),
    );
    s.save("bank", &a);
}

fn gates(s: &mut Studio) {
    fn curtain(s: &Studio, shell: &str, at: (i32, i32), seed: u32) -> Building {
        let mut b = building(s, shell, at, &["###   #### ###"], 1, 1, seed, 0);
        let height = s.content.shells[content::Ref::new(b.shell)].storey_of(1, 1, 1);
        b.stands = vec![
            core_::Stand {
                walk: [(height * core_::Stand::PARTS as f32).round() as i16; 2],
                ..Default::default()
            };
            b.cells.len()
        ];
        for x in [3, 4, 5, 10] {
            b.stands[x].gate = Some(core_::Gate {
                kind: if x == 10 {
                    core_::Opening::Breach
                } else {
                    core_::Opening::Doors
                },
                row: true,
                ..Default::default()
            });
        }
        b
    }
    for shell in [
        "town_wall",
        "abbey_wall",
        "brick_curtain",
        "old_curtain",
        "mud_wall",
    ] {
        let mut a = blank("gate", AreaKind::Surface, 16, 8, s.floor("grass", 0));
        fill(&mut a, &octagon(4, 0, 3, 8, 0), s.floor("cobble", 0));
        a.buildings.push(curtain(s, shell, (1, 4), 12));
        core_::join(&mut a.buildings);
        s.save(shell, &a);
    }

    let mut a = blank("leaves", AreaKind::Surface, 16, 22, s.floor("grass", 0));
    fill(&mut a, &octagon(4, 0, 3, 22, 0), s.floor("cobble", 0));
    for (n, kind) in [
        core_::Opening::Doors,
        core_::Opening::Closed,
        core_::Opening::Freestanding,
        core_::Opening::FreestandingClosed,
    ]
    .into_iter()
    .enumerate()
    {
        let mut b = curtain(s, "town_wall", (1, 4 + 5 * n as i32), 12);
        for k in 3..6 {
            b.stands[k].gate.as_mut().unwrap().kind = kind;
            b.cells[k] = if kind.closed() { 15 } else { 0 };
        }
        a.buildings.push(b);
    }
    core_::join(&mut a.buildings);
    s.save("gate-leaves", &a);

    for closed in [false, true] {
        let mut a = blank("gate-pair", AreaKind::Surface, 16, 8, s.floor("grass", 0));
        for x in [3, 10] {
            fill(&mut a, &octagon(x, 0, 3, 8, 0), s.floor("cobble", 0));
        }
        let mut b = curtain(s, "town_wall", (1, 4), 12);
        for (start, kind) in [
            (2, core_::Opening::Doors),
            (9, core_::Opening::Freestanding),
        ] {
            for k in start..start + 3 {
                b.stands[k].gate = Some(core_::Gate {
                    kind: if closed {
                        kind.toggled().unwrap()
                    } else {
                        kind
                    },
                    row: true,
                    ..Default::default()
                });
                b.cells[k] = if closed { 15 } else { 0 };
            }
        }
        b.stands[5].gate = None;
        b.cells[5] = 15;
        a.buildings.push(b);
        core_::join(&mut a.buildings);
        s.save(if closed { "gates-closed" } else { "gates-open" }, &a);
    }

    // Same family, ground and shells in every row. Only the town seed changes.
    let mut a = blank("gates", AreaKind::Surface, 20, 26, s.floor("grass", 0));
    fill(&mut a, &octagon(6, 0, 3, 26, 0), s.floor("cobble", 0));
    for (row, seed) in [12, 31, 57, 82].into_iter().enumerate() {
        let y = 5 + row as i32 * 6;
        let wall = curtain(s, "town_wall", (3, y), seed);
        for x in [1, 17] {
            let mut tower = building(s, "wall_tower", (x, y - 1), &["##", "##"], 2, 1, seed, 0);
            tower.stands = vec![core_::Stand::default(); 4];
            tower.stands[2..].fill(wall.stands[0]);
            a.buildings.push(tower);
        }
        a.buildings.push(wall);
    }
    core_::join(&mut a.buildings);
    s.save("gate-variants", &a);
    // The turns belong to the horizontal pieces. Split the long sides too,
    // so the walkway and its coping must agree across independent bakes.
    let mut a = blank("turns", AreaKind::Surface, 20, 13, s.floor("grass", 0));
    for (x, shell, seed) in [(1, "town_wall", 12), (11, "mud_wall", 31)] {
        for (at, shape) in [
            ((x, 3), vec!["########"]),
            ((x, 11), vec!["########"]),
            ((x, 4), vec!["#"; 7]),
            ((x + 7, 4), vec!["#"; 4]),
            ((x + 7, 8), vec!["#"; 3]),
        ] {
            let mut wall = building(s, shell, at, &shape, 1, 1, seed, 0);
            let height = s.content.shells[content::Ref::new(wall.shell)].storey_of(1, 1, 1);
            wall.stands = vec![
                core_::Stand {
                    walk: [(height * core_::Stand::PARTS as f32).round() as i16; 2],
                    ..Default::default()
                };
                wall.cells.len()
            ];
            a.buildings.push(wall);
        }
    }
    core_::join(&mut a.buildings);
    s.save("wall-turns", &a);
}
