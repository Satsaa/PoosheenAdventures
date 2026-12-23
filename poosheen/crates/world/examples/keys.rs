//! What is found in many worlds, in order, and how often each ability is asked for by the ways and doors laid out:
//! `cargo run --release -p pa_world --example keys -- from=1 to=48 w=300 h=220`. Only plans are made.

use content::Content;
use pa_world::{Settings, lay_out};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let args: BTreeMap<String, u64> = std::env::args()
        .skip(1)
        .filter_map(|a| {
            let (k, v) = a.split_once('=')?;
            Some((k.to_owned(), v.parse().ok()?))
        })
        .collect();
    let number = |k: &str, d: u64| args.get(k).copied().unwrap_or(d);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let settings = Settings {
        land: land::Settings::sized(number("w", 300) as i32, number("h", 220) as i32),
        ..Settings::default()
    };
    let (from, to) = (number("from", 1), number("to", 24));
    // By ability: worlds that have it, and ways that ask for it there.
    let mut sums: Vec<(usize, usize)> = vec![(0, 0); content.abilities.len()];
    let watch = Instant::now();
    for seed in from..=to {
        let (_, plan) = lay_out(seed, &settings, &content, &mut |_, _| true).expect("no stop");
        let asked = |a| {
            let ways = plan.ways.iter().filter(|w| w.built.is_some());
            let doors = plan.delves.iter().flat_map(|d| &d.sites);
            ways.filter(|w| w.needs.contains(&a)).count()
                + doors.filter(|s| s.needs.contains(&a)).count()
        };
        let mut says = Vec::new();
        for (a, _) in &plan.keys {
            let n = asked(*a);
            let of = &mut sums[usize::from(a.index)];
            *of = (of.0 + 1, of.1 + n);
            says.push(format!("{} {n}", content.abilities[*a].name));
        }
        let open = plan.stage.iter().zip(&plan.zones);
        let shut = open.filter(|(s, z)| s.is_none() && z.tiles.len() >= pa_world::plan::LEDGE);
        println!(
            "seed {seed}: {} found, {} grounds left out: {}",
            says.len(),
            shut.count(),
            says.join(", ")
        );
    }
    let worlds = (to + 1 - from) as usize;
    println!("{:?} for each plan", watch.elapsed() / worlds as u32);
    let mut all: Vec<_> = content.abilities.iter().zip(sums).collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for ((_, _, a), (n, asks)) in all {
        println!(
            "{:12} in {n:3} of {worlds}, asked for {:.1} times where it is",
            a.name,
            asks as f64 / n.max(1) as f64
        );
    }
}
