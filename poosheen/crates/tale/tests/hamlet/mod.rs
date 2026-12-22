//! The plainest of towns: houses in rows with a well between them, so that tales can be tried on a real world
//! whoever builds its towns.

use content::Ref;
use core_::{Building, Point};
use pact::{Door, Spot, Town, TownAsk, TownGive, Use};

const W: i32 = 5;
const H: i32 = 4;

pub fn build(ask: &TownAsk) -> TownGive {
    let mut out = TownGive::default();
    let a = ask.area;
    let mut taken = vec![false; ask.uses.len()];
    let homes: Vec<_> = ask
        .content
        .places
        .iter()
        .filter(|p| p.2.tags.iter().any(|t| t.0 == "home"))
        .map(|p| p.0)
        .collect();
    for (n, s) in ask.settlements.iter().enumerate() {
        let level = a.tile(s.at).map(|t| t.cells[0].level);
        let mut built = 0;
        for k in 0..81 {
            let (x, y) = (
                s.at.x + (k % 9 - 4) * (W + 2),
                s.at.y + (k / 9 - 4) * (H + 3),
            );
            let tiles =
                || (-1..=H + 1).flat_map(move |j| (-1..=W).map(move |i| Point::new(x + i, y + j)));
            let good = tiles().all(|p| {
                a.has(p)
                    && ask.uses[a.index(p)] == Use::Free
                    && !taken[a.index(p)]
                    && a.tile(p).map(|t| t.cells[0].level) == level
            });
            // The middle stays empty.
            if !good || k == 40 || built as f32 >= s.homes {
                continue;
            }
            tiles().for_each(|p| taken[a.index(p)] = true);
            let building = out.buildings.len() as u32;
            out.buildings.push(Building {
                shell: 0,
                at: Point::new(x, y),
                w: W as u8,
                h: H as u8,
                cells: vec![15; (W * H) as usize],
                floors: 1,
                doors: vec![(2, H as u8 - 1)],
                level: level.unwrap_or(0),
                family: n as u32,
                seed: building,
                ruin: 0,
            });
            // Every third one is something else than a house.
            let place = homes[if built % 3 == 2 {
                built as usize / 3 % homes.len()
            } else {
                0
            }];
            out.doors.push(Door {
                building,
                at: Point::new(x + 2, y + H - 1),
                place: Ref::new(place.index),
                plot: vec![(0, 0, 9, 8)],
                town: n as u32,
            });
            built += 1;
        }
        for (i, what) in ["well", "bench", "bench", "field"].iter().enumerate() {
            let at = Point::new(s.at.x + 2 * i as i32 - 3, s.at.y + 1);
            if a.has(at) && ask.uses[a.index(at)] == Use::Free && !taken[a.index(at)] {
                out.spots.push(Spot {
                    at,
                    what: (*what).into(),
                    town: n as u32,
                });
            }
        }
        out.towns.push(Town {
            name: format!("Hamlet {}", n + 1),
            middle: s.at,
            bounds: (s.at.x - 30, s.at.y - 30, 60, 60),
            tags: s.tags.clone(),
        });
    }
    out
}
