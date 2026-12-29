//! How the floors of places lie over each other: `cargo run --release -p pa_inside --example floors -- [seeds=60]`.
//! For each sort of place how many floors every stair, ladder, hatch and hole goes, how far from each other its two
//! ends are on the plan all floors share, and how far the ways between its mouths turn on the way in.

#[path = "insides/briefs.rs"]
mod briefs;

use content::{Content, Ref};
use core_::{Dir8, Point, rise};
use pa_inside::{build, laws};
use std::collections::BTreeMap;

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(60, |a| a.parse().expect("a number"));
    let content = Content::embedded().expect("content");
    let mut all: (BTreeMap<i32, u32>, Vec<i32>) = Default::default();
    let mut numbers: BTreeMap<i8, u32> = BTreeMap::new();
    // In houses and elsewhere: how many ends show as what, and how many of them are south of a wall.
    let mut kinds: BTreeMap<(bool, &str), (u32, u32)> = BTreeMap::new();
    let (mut turns, mut tiles) = (Vec::new(), 0);
    let began = std::time::Instant::now();
    for name in briefs::ALL {
        let (mut by, mut far) = (BTreeMap::<i32, u32>::new(), Vec::new());
        for seed in 0..seeds {
            let brief = briefs::brief(&content, name, seed);
            let x = build(&brief, &content, seed);
            for a in &x.areas {
                *numbers.entry(a.floor).or_default() += 1;
                tiles += a.tiles.len();
            }
            let next = |l: &core_::Link| {
                x.ways
                    .iter()
                    .any(|w| w.area == l.from.0 && w.tiles.contains(&l.from.1))
            };
            for l in x.links.iter().filter(|l| !next(l)) {
                for (k, p) in [l.from, l.to] {
                    let area = &x.areas[k as usize];
                    let mut here = area.things.iter().filter(|t| t.at == p);
                    let tags = |t: &core_::Placed| {
                        (usize::from(t.thing) < content.things.len())
                            .then(|| &content.things[Ref::new(t.thing)].tags)
                    };
                    let known = [
                        "flight",
                        "spiral",
                        "house-ladder",
                        "stairs",
                        "steps-out",
                        "hatch",
                        "ladder",
                        "hidden",
                    ];
                    let of = here.find_map(|t| {
                        let tags = tags(t)?;
                        known
                            .iter()
                            .find(|k| tags.iter().any(|t| t.0.starts_with(**k)))
                    });
                    let north = laws::whole_wall(area, p.step(Dir8::N)) == Some(Dir8::S);
                    let of = kinds
                        .entry((!brief.plot.is_empty(), of.copied().unwrap_or("nothing")))
                        .or_default();
                    of.0 += 1;
                    of.1 += u32::from(north);
                }
                let n = |k: u32| x.areas[k as usize].floor;
                *by.entry(rise(n(l.from.0), n(l.to.0)).abs()).or_default() += 1;
                let (p, q) = (l.from.1, l.to.1);
                far.push((p.x - q.x).abs().max((p.y - q.y).abs()));
            }
            for i in 0..x.doors.len() {
                for j in i + 1..x.doors.len() {
                    let way = |a: Point, b: Point| (f64::from(b.x - a.x), f64::from(b.y - a.y));
                    let o = way(brief.entrances[i].at, brief.entrances[j].at);
                    let n = way(x.doors[i].at, x.doors[j].at);
                    let dot = o.0 * n.0 + o.1 * n.1;
                    let long = o.0.hypot(o.1) * n.0.hypot(n.1);
                    turns.push((dot / long.max(1e-9)).clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
        }
        far.sort_unstable();
        let near = far.iter().filter(|d| **d <= 3).count();
        println!(
            "{name:8} {:4} ways; floors gone {by:?}; ends within 3 tiles {near}, middle {}, most {}",
            far.len(),
            far.get(far.len() / 2).unwrap_or(&0),
            far.last().unwrap_or(&0)
        );
        by.iter()
            .for_each(|(k, n)| *all.0.entry(*k).or_default() += n);
        all.1.extend(far);
    }
    all.1.sort_unstable();
    let near = all.1.iter().filter(|d| **d <= 3).count();
    println!(
        "ALL {} ways; floors gone {:?}; within 3 tiles {near}; middle {}; most {}",
        all.1.len(),
        all.0,
        all.1[all.1.len() / 2],
        all.1[all.1.len() - 1]
    );
    println!(
        "floors by number {numbers:?}, {tiles} tiles in all, {:?}",
        began.elapsed()
    );
    turns.sort_by(f64::total_cmp);
    let good = turns.iter().filter(|t| **t <= 60.0).count();
    println!(
        "mouths: {} pairs, {good} turned by 60 degrees or less, most {:?}",
        turns.len(),
        turns.last()
    );
    for ((house, kind), (all, north)) in kinds {
        println!(
            "{} {kind}: {all}, {north} by a north wall",
            if house { "house" } else { "deep" }
        );
    }
}
