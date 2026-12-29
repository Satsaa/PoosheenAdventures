//! Entrances that lead to the next room, up and down, in walls that look each way, and what one climbs in the rooms of a
//! house: `cargo run --release -p pa_view --example storeys -- OUT.png [hour] [old] [small]`. With `old` the rooms have the
//! ladders and hatches in them that caves have. `small` is for tiles of 16 pixels.

use content::storeys::{Climb, Leads};
use content::{Content, Thing};
use core_::{Area, AreaKind, Dir8, Form, Link, Placed, Point, World};
use pa_view::demo::Demo;
use pa_view::offscreen::Offscreen;
use pa_view::{Found, Maker, Say, Settings, Viewer, ZOOMS, Zoom};
use std::sync::Arc;
use tiles::sketch::{cell, fill, octagon, raise};

const WIDE: i32 = 22;
const HIGH: i32 = 8;
const ALL: [Leads; 3] = [Leads::Level, Leads::Up, Leads::Down];

struct Gallery {
    demo: Demo,
    old: bool,
}

fn rooms(content: &Content, old: bool) -> World {
    let m = |name: &str| content.materials.find(name).map_or(0, |r| r.index);
    let tagged = |tag: &str| {
        let has = |t: &Thing| t.tags.iter().any(|x| x.0 == tag);
        let named = content.things.find(tag);
        let first = || content.things.iter().find(|t| has(t.2)).map(|t| t.0);
        named.or_else(first).expect(tag).index
    };
    let put = |a: &mut Area, tag: &str, at: Point, facing: Dir8| {
        a.things.push(Placed {
            thing: tagged(tag),
            at,
            level: 0,
            facing,
            span: (1, 1),
            seed: 7,
            role: None,
        });
    };
    // Where the ways go: to a room on this floor, on the next and on the one below.
    let there = [1, 2, -1].map(|floor| Area {
        floor,
        ..Area::new("Elsewhere", AreaKind::Built, 1, 1)
    });

    let looks = [
        ("framed-plaster", "planks", "archway"),
        ("brick-wall", "brick", "archway"),
        ("rock", "cave_floor", "cave-mouth"),
    ];
    let step = HIGH + 3;
    let mut a = Area::new("Storeys", AreaKind::Built, WIDE + 4, step * 3 + 2);
    let mut links = Vec::new();
    for (i, (wall, floor, door)) in looks.into_iter().enumerate() {
        let y = 2 + i as i32 * step;
        let band = [(0, y - 2), (a.w, y - 2), (a.w, y + step), (0, y + step)];
        fill(&mut a, &band, cell(Form::Floor, 1, m(wall)));
        let mut toe = octagon(2, y, WIDE, HIGH, 0);
        toe.reverse();
        raise(&mut a, &toe, 0, m(wall), m(floor));
        for (face, first) in [(Dir8::S, 15), (Dir8::N, 3), (Dir8::E, 1), (Dir8::W, 1)] {
            let spots = (0..a.w * step).map(|i| Point::new(i % a.w, y - 2 + i / a.w));
            let walls = spots.filter(|p| {
                let cell = a.tile(*p).and_then(|t| t.whole());
                cell.is_some_and(|c| matches!(c.form, Form::Wall { face: f, .. } if f == face))
            });
            let walls: Vec<Point> = walls.skip(first).step_by(2).take(3).collect();
            for (at, leads) in walls.into_iter().zip(ALL) {
                put(&mut a, door, at, face);
                links.push(Link {
                    from: (0, at),
                    to: (1 + leads as u32, Point::new(0, 0)),
                    back: true,
                });
            }
        }
        let mut x = 3;
        for climb in Climb::ALL {
            for leads in [Leads::Up, Leads::Down] {
                let tag = match leads {
                    Leads::Up if old => "ladder-up",
                    Leads::Down if old => "hatch",
                    _ => climb.tag(leads).expect("a way up or down"),
                };
                put(&mut a, tag, Point::new(x, y), Dir8::S);
                x += if climb == Climb::Flight { 3 } else { 2 };
            }
        }
    }
    World {
        start: Point::new(12, 12),
        areas: [a].into_iter().chain(there).collect(),
        links,
        ..World::default()
    }
}

impl Maker for Gallery {
    fn make(&self, seed: u64, _: Say) -> Option<Found> {
        let world = World {
            seed,
            ..rooms(&self.demo.content, self.old)
        };
        Some(world.into())
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn pa_view::Art> {
        self.demo.art(world, px)
    }
}

/// What is built in, or what the folder in `CONTENT` holds: to see what a change of it does.
fn content() -> Arc<Content> {
    let read = std::env::var_os("CONTENT")
        .map_or_else(Content::embedded, |root| Content::folder(root.as_ref()));
    Arc::new(read.unwrap_or_else(|p| panic!("{}", p.join("\n"))))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().map_or("storeys.png", String::as_str);
    let hour = args.get(1).map_or(12.0, |h| h.parse().expect("an hour"));
    let content = content();
    let maker = Arc::new(Gallery {
        demo: Demo {
            content: content.clone(),
        },
        old: args.iter().any(|a| a == "old"),
    });
    let mut settings = Settings {
        zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(1)).expect("it"),
        ..Settings::default()
    };
    settings.graphics.choose("best").expect("it");
    let px = if args.iter().any(|a| a == "small") {
        16
    } else {
        32
    };
    let density = format!("density={px}");
    settings.graphics.say(&density).expect("it");
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = Viewer::new(content, maker.clone(), settings);
    v.patient = true;
    v.still = true;
    let found = maker.make(1, &|_, _| true).expect("a world");
    let (w, h) = (found.world.areas[0].w, found.world.areas[0].h);
    let (wide, high) = (w as u32 * px, h as u32 * px);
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
