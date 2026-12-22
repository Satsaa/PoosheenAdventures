//! Grows plans from the content's rules and prints them, with a walk-through and the reasons behind the
//! goal: `cargo run -p pa_graph --example plans -- [seed] [chances]`.

use content::Content;
use core_::Rng;
use graph::grammar::Item;
use graph::plan::{self, Bar, Story, Worked};
use graph::solve::{Got, Lock, Problem, Solver};
use pa_graph as graph;
use std::time::Instant;

fn main() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut args = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<f64>().ok());
    let seed = args.next().unwrap_or(1.0) as u64;
    let chances = args.next().unwrap_or(22.0);

    let mut p = plan::seed();
    let mut story = Story::new(&content);
    let rng = Rng::new(seed);
    let clock = Instant::now();
    plan::grow(
        &mut p,
        &mut story,
        &rng,
        rng.fork("size").poisson(chances),
        1.0,
    );
    println!(
        "grown in {:?}\n{}",
        clock.elapsed(),
        plan::describe(&p, &content)
    );
    let w = Worked::new(&p, &story, true);
    let Some((goal, _)) = p.nodes().find(|(_, s)| s.goal) else {
        return;
    };
    println!("walk:");
    for s in w.walk(&p, &content, goal).unwrap_or_default() {
        println!("  {s}");
    }
    for (e, edge) in p.edges().filter(|(_, e)| e.data.bar != Bar::Open) {
        println!("why the way {}-{} is barred:", edge.from.0, edge.to.0);
        for l in plan::why(&p, Item::Edge(e)) {
            println!("  {l}");
        }
    }

    // How cheap is asking? A land of a thousand places.
    let mut land = Problem::default();
    let mut r = rng.fork("land");
    for i in 0..1000 {
        let at = land.place();
        if i > 0 {
            let from = r.below(i);
            let lock = if r.chance(0.2) {
                Lock::fact(r.below(20) as u32)
            } else {
                Lock::open()
            };
            land.way(from as u32, at, lock, true);
        }
    }
    for f in 0..20 {
        land.give(r.below(1000) as u32, Got::Fact(f), Lock::open());
    }
    for _ in 0..500 {
        let (a, b) = (r.below(1000) as u32, r.below(1000) as u32);
        land.way(a, b, Lock::fact(r.below(20) as u32), true);
    }
    let ways = land.ways.len() as u32;
    let solver = Solver::new(land);
    let clock = Instant::now();
    let base = solver.solve();
    println!(
        "\n1000 places, {ways} ways: solved in {:?}, {} reached in {} rounds",
        clock.elapsed(),
        base.count(),
        base.rounds()
    );
    let clock = Instant::now();
    let lost: usize = (0..ways)
        .map(|w| base.count() - solver.if_shut(&base, w).count())
        .sum();
    println!(
        "asked \"what if shut\" {ways} times in {:?} ({lost} places lost in all)",
        clock.elapsed()
    );
}
