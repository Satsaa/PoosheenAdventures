//! How hard the places below are, and what they are built of: `cargo run -p pa_world --example tiers -- 1 2 3`, by the
//! seeds of worlds. The folder CONTENT names is read instead of the entries built in.

use content::{Content, Ref};
use pa_world::{Neighbours, Settings, make};
use std::collections::BTreeMap;

fn main() {
    let content = std::env::var("CONTENT").map_or_else(
        |_| Content::embedded(),
        |f| Content::folder(std::path::Path::new(&f)),
    );
    let content = content.unwrap_or_else(|p| panic!("{}", p.join("\n")));
    // By tier in their order, and by theme.
    let mut all: BTreeMap<(u32, &str), BTreeMap<&str, u32>> = BTreeMap::new();
    for seed in std::env::args().skip(1) {
        let seed = seed.parse().expect("a number");
        let near = Neighbours::default();
        let made = make(seed, Settings::default(), &content, &near, &mut |_, _| true);
        let made = made.expect("nobody said to stop");
        for b in &made.deep.built {
            let d = &made.plan.delves[b.delve];
            let Some(along) = made.plan.hard(d) else {
                continue;
            };
            let theme = content.themes.name(b.theme);
            // By the point it is nearest to, whatever came of the odds.
            let far = |t: &content::Tier| (t.at - along).abs();
            let near = content.tiers.iter();
            let (_, hard, tier) = near
                .min_by(|a, b| far(a.2).total_cmp(&far(b.2)))
                .expect("tiers");
            let order = (tier.at * 1000.0) as u32;
            *all.entry((order, hard))
                .or_default()
                .entry(theme)
                .or_default() += 1;
            // Who lives there, by plan.
            let mut folk: BTreeMap<&str, u32> = BTreeMap::new();
            let areas = b.area as usize..(b.area + b.areas) as usize;
            for p in made.world.areas[areas].iter().flat_map(|a| &a.things) {
                if let Some(g) = content.grown_of(p.thing) {
                    let plan = content.plans.name(Ref::new(made.world.grown[g].plan));
                    *folk.entry(plan).or_default() += 1;
                }
            }
            let folk: Vec<String> = folk.iter().map(|(p, n)| format!("{p} {n}")).collect();
            println!(
                "seed {seed} --area {} {along:.2} {hard} {theme} {} ({}): {}",
                b.area,
                content.places.name(d.place),
                b.name,
                folk.join(", ")
            );
        }
    }
    for ((_, hard), themes) in all {
        let mut themes: Vec<_> = themes.into_iter().collect();
        themes.sort_by_key(|t| std::cmp::Reverse(t.1));
        let told: Vec<String> = themes.iter().map(|(t, n)| format!("{t} {n}")).collect();
        println!("{hard}: {}", told.join(", "));
    }
}
