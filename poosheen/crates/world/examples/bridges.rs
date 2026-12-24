//! Lists every bridge, dock and flight of stairs outside, with the ground at both its ends:
//! `cargo run --release -p pa_world --example bridges -- 1 2 3`.

use content::{Content, Ref};
use core_::{Form, Placed, Point, Tri};
use pa_world::{Neighbours, Settings, make};
use std::collections::BTreeMap;

fn main() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    for seed in std::env::args().skip(1).filter_map(|s| s.parse().ok()) {
        let settings = Settings::default();
        let made = make(
            seed,
            settings,
            &content,
            &Neighbours::default(),
            &mut |_, _| true,
        )
        .unwrap();
        let area = &made.world.areas[0];
        let ends = |t: &Placed| {
            let strip = town::Strip::of(t);
            strip.ends().map(|bits| {
                let mut found: BTreeMap<&str, u32> = BTreeMap::new();
                for (x, y, mask) in bits {
                    for t in Tri::ALL.into_iter().filter(|t| mask >> *t as u8 & 1 == 1) {
                        let cell = area.tile(Point::new(x, y)).map(|c| c.cells[t as usize]);
                        let name = cell
                            .filter(|c| c.form == Form::Floor)
                            .map_or("-", |c| &content.materials[Ref::new(c.material)].name);
                        *found.entry(name).or_default() += 1;
                    }
                }
                let all: Vec<String> = found.iter().map(|(n, k)| format!("{n} {k}")).collect();
                all.join("+")
            })
        };
        for t in &area.things {
            if usize::from(t.thing) >= content.things.len() {
                continue;
            }
            let thing = &content.things[Ref::new(t.thing)];
            if thing.span.is_some() {
                let [a, b] = ends(t);
                let (mut all, mut dry) = (0u32, 0u32);
                for (x, y, mask) in town::Strip::of(t).tiles() {
                    let cells = area.tile(Point::new(x, y)).map(|c| c.cells);
                    for (i, c) in cells.iter().flatten().enumerate() {
                        all += u32::from(mask >> i & 1);
                        dry += u32::from(mask >> i & 1) * u32::from(c.form == Form::Floor);
                    }
                }
                println!(
                    "{seed} {} --at {},{} {:?} {}x{} dry {dry}/{all} | {a} | {b}",
                    thing.name, t.at.x, t.at.y, t.facing, t.span.0, t.span.1
                );
            }
        }
    }
}
