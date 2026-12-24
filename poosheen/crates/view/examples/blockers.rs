//! Everything that can bar a way, in the ways it bars: `cargo run --release -p pa_view --example blockers -- OUT.png
//! [hour]`. Each stands in an entrance to a cliff, and again on the open floor below it.

use content::{Content, Ref, Stands};
use core_::{Area, AreaKind, Dir8, Form, Placed, Point, World};
use pa_view::demo::Demo;
use pa_view::offscreen::Offscreen;
use pa_view::{Found, Maker, Say, Settings, Viewer, ZOOMS, Zoom};
use std::sync::Arc;
use tiles::sketch::{cell, fill, octagon, raise};

const ROW: i32 = 14;

struct Gallery {
    demo: Demo,
}

fn scene(content: &Content) -> Area {
    let m = |name: &str| content.materials.find(name).map_or(0, |r| r.index);
    let all: Vec<u16> = (0..content.things.len() as u16)
        .filter(|i| {
            let t = &content.things[Ref::new(*i)];
            t.bars() && t.stands == Stands::Floor && t.size == (1, 1) && !t.models.is_empty()
        })
        .collect();
    for (i, t) in all.iter().enumerate() {
        println!(
            "{},{}: {}",
            i as i32 / ROW,
            i as i32 % ROW,
            content.things[Ref::new(*t)].name
        );
    }
    let rows = all.len() as i32 / ROW + 1;
    let wide = ROW * 2 + 6;
    let mut a = Area::new("Blockers", AreaKind::Surface, wide, rows * 9 + 4);
    let whole = [(0, 0), (wide, 0), (wide, rows * 9 + 4), (0, rows * 9 + 4)];
    fill(&mut a, &whole, cell(Form::Floor, 0, m("cobble")));
    let put = |a: &mut Area, thing: u16, at: Point, facing: Dir8, level: i8| {
        a.things.push(Placed {
            thing,
            at,
            level,
            facing,
            span: (1, 1),
            seed: 7,
            role: None,
        });
    };
    let find = |name: &str| content.things.find(name).map(|r| r.index);
    for r in 0..rows {
        let y = 2 + r * 9;
        raise(
            &mut a,
            &octagon(1, y, wide - 2, 4, 1),
            0,
            m("rock"),
            m("grass"),
        );
        for (i, t) in all
            .iter()
            .skip((r * ROW) as usize)
            .take(ROW as usize)
            .enumerate()
        {
            let x = 3 + i as i32 * 2;
            // The last tile down that is wall.
            let foot = (y..y + 6).rev().map(|y| Point::new(x, y)).find(|p| {
                let cell = a.tile(*p).and_then(|t| t.whole());
                matches!(cell.map(|c| c.form), Some(Form::Wall { .. }))
            });
            if let Some(at) = foot {
                let way = ["archway", "cave-mouth", "stairs-up"][i % 3];
                if let Some(w) = find(way) {
                    put(&mut a, w, at, Dir8::S, 0);
                }
                put(&mut a, *t, at, Dir8::S, 0);
            }
            put(&mut a, *t, Point::new(x, y + 6), Dir8::S, 0);
        }
    }
    a
}

impl Maker for Gallery {
    fn make(&self, seed: u64, _: Say) -> Option<Found> {
        let world = World {
            seed,
            start: Point::new(12, 12),
            areas: vec![scene(&self.demo.content)],
            ..World::default()
        };
        Some(world.into())
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn pa_view::Art> {
        self.demo.art(world, px)
    }
}

/// What is built in, or what the folder in `CONTENT` holds: to see what a change of it does.
fn content() -> Arc<Content> {
    fn walk(dir: &std::path::Path, name: &str, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).expect("a folder").flatten() {
            let whole = format!("{name}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(&e.path(), &format!("{whole}/"), out);
            } else if whole.ends_with(".ron") {
                out.push((whole, std::fs::read_to_string(e.path()).expect("a text")));
            }
        }
    }
    let read = match std::env::var_os("CONTENT") {
        None => Content::embedded(),
        Some(root) => {
            let mut files = Vec::new();
            walk(root.as_ref(), "", &mut files);
            files.sort();
            Content::from_files(&files)
        }
    };
    Arc::new(read.unwrap_or_else(|p| panic!("{}", p.join("\n"))))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().map_or("blockers.png", String::as_str);
    let hour = args.get(1).map_or(12.0, |h| h.parse().expect("an hour"));
    let content = content();
    let maker = Arc::new(Gallery {
        demo: Demo {
            content: content.clone(),
        },
    });
    let mut settings = Settings {
        zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(1)).expect("it"),
        ..Settings::default()
    };
    settings.graphics.choose("best").expect("it");
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = Viewer::new(content, maker.clone(), settings);
    v.patient = true;
    v.still = true;
    let found = maker.make(1, &|_, _| true).expect("a world");
    let (w, h) = (found.world.areas[0].w, found.world.areas[0].h);
    let (wide, high) = (w as u32 * 32, h as u32 * 32);
    v.resize(wide, high);
    v.wanted();
    v.made(Some(found));
    v.go(0, Some(Point::new(w / 2, h / 2)));
    v.set_hour(hour);
    v.set_seconds(3.0);
    let canvas = off.canvas(wide, high);
    let view = canvas.create_view(&Default::default());
    v.draw(&mut off.renderer, &view, None).expect("a world");
    let bytes = off.read(&canvas).expect("a picture");
    pa_view::offscreen::save(std::path::Path::new(path), wide, high, &bytes).expect("a file");
}
