//! Where the ways of many worlds end: `cargo run -p pa_world --example ends -- from=1 to=96 w=300 h=220`. Only plans are
//! made, so many seeds take little time.

use content::Content;
use pa_world::{Settings, lay_out};
use std::collections::BTreeMap;

fn main() {
    let args: BTreeMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect();
    let number = |k: &str, d: u64| args.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let settings = Settings {
        land: land::Settings::sized(number("w", 300) as i32, number("h", 220) as i32),
        ..Settings::default()
    };
    let mut sums: [BTreeMap<String, usize>; 5] = Default::default();
    for seed in number("from", 1)..=number("to", 24) {
        let (_, plan) = lay_out(seed, &settings, &content, &mut |_, _| true).expect("no stop");
        let mut says = [const { String::new() }; 5];
        says[0] = "nowhere".into();
        let mut at = String::new();
        if let Some(d) = plan.delves.iter().find(|d| d.end) {
            let s = &d.sites[0];
            let f = &plan.fields[s.field];
            at = format!(" at {} {},{}", s.field, s.front.x, s.front.y);
            says[0] = if f.sky { "in the sky" } else { "on land" }.into();
            says[1] = content.places[d.place].name.clone();
            says[2] = content.fronts.name(s.look).into();
            let o = f.area.owner[f.area.index(s.front)][2];
            let r = &f.area.regions[usize::from(o)];
            says[3] = content.biomes[content::Ref::new(r.biome)].name.clone();
            says[4] = s
                .needs
                .first()
                .map_or("open", |a| &content.abilities[*a].name)
                .into();
        }
        println!(
            "seed {seed}: {} stages, {}{at}",
            plan.stages,
            says.join(", ")
        );
        for (s, w) in sums.iter_mut().zip(says) {
            *s.entry(w).or_default() += 1;
        }
    }
    for s in sums {
        let mut s: Vec<_> = s.into_iter().collect();
        s.sort_by_key(|x| std::cmp::Reverse(x.1));
        println!("{s:?}");
    }
}
