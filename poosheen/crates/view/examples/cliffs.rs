//! Cliffs of every direction, on one another, with ledges, a corner of each sort and a river that falls away from the
//! viewer, drawn by hand to judge how rock is put together and lit:
//! `cargo run --release -p pa_view --example cliffs -- FOLDER 8,12,16 [rock:other rock:ground] [X,Y,W,H of tiles, ...]
//! [grid=on outlines=on ...]`.

use content::Content;
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, World};
use pa_view::demo::Demo;
use pa_view::offscreen::Offscreen;
use pa_view::{Found, Maker, Say, Settings, Viewer, ZOOMS, Zoom};
use std::sync::Arc;
use tiles::sketch::{cell, crest, fill, octagon, raise};

struct Cliffs {
    demo: Demo,
    /// Two sorts of rock and the ground on them.
    of: Vec<String>,
}

fn scene(content: &Content, of: &[String]) -> Area {
    let m = |name: &str| content.materials.find(name).map_or(0, |r| r.index);
    let floor = |name: &str, level| -> Cell { cell(Form::Floor, level, m(name)) };
    let (rock, moss, grass) = (m(&of[0]), m(&of[1]), m(&of[2]));
    let mut a = Area::new("Cliffs", AreaKind::Surface, 72, 72);
    fill(&mut a, &octagon(0, 0, 72, 72, 0), floor(&of[2], 0));
    // Three tiers, each foot on the edge below, on all sides.
    let mut toe = octagon(2, 2, 22, 22, 6);
    for k in 0..3 {
        raise(&mut a, &toe, k, rock, grass);
        toe = crest(&a, &toe);
    }
    // Two that touch here and part there, with a ledge that opens from nothing.
    let toe = octagon(2, 27, 30, 17, 4);
    raise(&mut a, &toe, 0, moss, grass);
    let upper = [
        (6, 28),
        (13, 28),
        (16, 31),
        (21, 31),
        (24, 28),
        (28, 28),
        (31, 31),
        (31, 37),
        (29, 39),
        (22, 39),
        (20, 37),
        (14, 37),
        (11, 40),
        (9, 40),
        (5, 36),
        (5, 29),
    ];
    raise(&mut a, &upper, 1, moss, grass);
    // A bay from every side, and a basin.
    let bays = [
        (28, 6),
        (32, 2),
        (40, 2),
        (43, 5),
        (47, 5),
        (50, 2),
        (58, 2),
        (62, 6),
        (62, 11),
        (59, 14),
        (62, 17),
        (62, 21),
        (59, 24),
        (50, 24),
        (47, 21),
        (42, 21),
        (39, 24),
        (31, 24),
        (28, 21),
    ];
    raise(&mut a, &bays, 0, rock, grass);
    let mut basin = octagon(32, 7, 9, 9, 3);
    basin.reverse();
    raise(&mut a, &basin, 0, rock, m("dirt"));
    // A lake up there that runs over to the north.
    fill(
        &mut a,
        &octagon(49, 8, 9, 6, 2),
        cell(Form::Liquid { depth: 1 }, 1, m("water")),
    );
    a.flow = vec![None; (a.w * a.h) as usize];
    for y in 0..9 {
        for x in 53..56 {
            let i = a.index(Point::new(x, y));
            for c in &mut a.tiles[i].cells {
                c.form = match c.form {
                    Form::Wall { row, .. } => Form::Fall { flow: Dir8::N, row },
                    _ => Form::Liquid { depth: 1 },
                };
                c.material = m("water");
            }
            a.flow[i] = Some(Dir8::N);
        }
    }
    // Two that touch in the south and part behind.
    raise(&mut a, &octagon(38, 28, 22, 18, 5), 0, rock, grass);
    raise(&mut a, &octagon(41, 32, 16, 12, 3), 1, rock, grass);
    // One alone with all its eight sides, and one of two tiers.
    raise(&mut a, &octagon(4, 52, 20, 14, 4), 0, rock, grass);
    let toe = octagon(32, 51, 24, 17, 5);
    raise(&mut a, &toe, 0, rock, grass);
    raise(&mut a, &octagon(36, 54, 16, 10, 3), 1, rock, grass);
    a
}

impl Maker for Cliffs {
    fn make(&self, seed: u64, _: Say) -> Option<Found> {
        let world = World {
            seed,
            start: Point::new(12, 12),
            areas: vec![scene(&self.demo.content, &self.of)],
            ..World::default()
        };
        Some(world.into())
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn pa_view::Art> {
        self.demo.art(world, px)
    }
}

fn main() {
    let (of, args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| a.contains(':'));
    let (says, args): (Vec<String>, Vec<String>) = args.into_iter().partition(|a| a.contains('='));
    let of = of.first().map_or("rock:mossy_rock:grass", String::as_str);
    let of: Vec<String> = of.split(':').map(String::from).collect();
    assert!(of.len() == 3, "rock:other rock:ground");
    let folder = args.first().map_or(".", String::as_str);
    let hours: Vec<f32> = args.get(1).map_or(vec![12.0], |h| {
        h.split(',').map(|h| h.parse().expect("an hour")).collect()
    });
    let content = Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));
    let maker = Arc::new(Cliffs {
        demo: Demo {
            content: content.clone(),
        },
        of,
    });
    let mut settings = Settings {
        zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(1)).expect("it"),
        ..Settings::default()
    };
    settings.graphics.choose("best").expect("it");
    for s in &says {
        settings.graphics.say(s).expect("a setting");
    }
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = Viewer::new(content, maker.clone(), settings);
    v.patient = true;
    v.still = true;
    let parts: Vec<Vec<i32>> = args
        .iter()
        .skip(2)
        .map(|a| a.split(',').map(|n| n.parse().expect("tiles")).collect())
        .collect();
    v.resize(320, 320);
    v.wanted();
    v.made(maker.make(1, &|_, _| true));
    for (i, p) in parts.iter().enumerate() {
        let &[x, y, w, h] = p.as_slice() else {
            panic!("X,Y,W,H");
        };
        let (wide, high) = (w as u32 * 32, h as u32 * 32);
        v.resize(wide, high);
        v.go(0, Some(Point::new(x + w / 2, y + h / 2)));
        for hour in &hours {
            v.set_hour(*hour);
            v.set_seconds(3.0);
            let canvas = off.canvas(wide, high);
            let view = canvas.create_view(&Default::default());
            v.draw(&mut off.renderer, &view, None).expect("a world");
            let bytes = off.read(&canvas).expect("a picture");
            let path = format!("{folder}/{i}-{hour}.png");
            let file = std::fs::File::create(&path).expect("a file");
            let mut e = png::Encoder::new(std::io::BufWriter::new(file), wide, high);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut out = e.write_header().expect("a picture");
            out.write_image_data(&bytes).expect("a picture");
        }
    }
}
