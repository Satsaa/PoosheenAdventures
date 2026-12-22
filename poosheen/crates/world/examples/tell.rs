//! Tells what a world is: `cargo run -p pa_world --example tell -- seeds=1,2 w=480 h=360 [ways=1] [facts=1]`.

use content::Content;
use pa_world::{Neighbours, Settings, make};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let args: BTreeMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect();
    let number = |k: &str, d: i32| args.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let seeds = args.get("seeds").map_or("1", String::as_str);
    for seed in seeds.split(',').filter_map(|s| s.parse().ok()) {
        let settings = Settings {
            land: land::Settings::sized(number("w", 480), number("h", 360)),
            ..Settings::default()
        };
        let mut steps: Vec<(String, Instant)> = Vec::new();
        let start = Instant::now();
        let made = make(seed, settings, &content, &Neighbours::default(), &mut |w, _| {
            if steps.last().is_none_or(|s| s.0 != w) {
                steps.push((w.to_owned(), Instant::now()));
            }
            true
        })
        .expect("nobody said to stop");
        let took = start.elapsed().as_millis();
        let p = &made.plan;
        println!(
            "seed {seed}: {took} ms, {} areas, {} zones, {} necks ({} shut), {} stages, {} places below, {} scenes, {} things, {} species and faces, {} troubles",
            made.world.areas.len(),
            p.zones.len(),
            p.necks.len(),
            p.shut.len(),
            p.stages,
            p.delves.len(),
            made.staged.len(),
            made.world.areas.iter().map(|a| a.things.len()).sum::<usize>(),
            made.world.grown.len(),
            made.proof.troubles.len(),
        );
        if number("times", 0) != 0 {
            for w in steps.windows(2) {
                println!("{:9} ms {}", (w[1].1 - w[0].1).as_millis(), w[0].0);
            }
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for w in &p.ways {
            if let Some(b) = &w.built {
                *kinds.entry(format!("{} ({})", content.crossings[b.kind].name, b.purpose.word())).or_default() += 1;
                if number("ways", 0) != 0 {
                    let needs: Vec<_> = w.needs.iter().map(|a| content.abilities[*a].name.as_str()).collect();
                    println!(
                        "  {} {:?} {}->{} ({} -> {} tiles) needs {needs:?} at {:?} stage {:?}",
                        content.crossings[b.kind].name, b.purpose, w.from, w.to,
                        p.size(w.from), p.size(w.to), b.at, p.stage[w.to as usize],
                    );
                }
            }
        }
        println!("  {}", kinds.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "));
        println!(
            "  finds: {}",
            p.keys.iter().map(|k| content.things[k.1].name.clone()).collect::<Vec<_>>().join(", ")
        );
        let ground: usize = p.zones.iter().map(|z| z.tiles.len()).sum();
        let had: usize = p.zones.iter().zip(&p.stage).filter(|z| z.1.is_some()).map(|z| z.0.tiles.len()).sum();
        println!("  {had} of {ground} tiles of ground lie on the way; start {:?} in zone {}", p.start, p.home);
        for b in &made.deep.built {
            let d = &p.delves[b.delve];
            if number("facts", 0) != 0 {
                println!("  area {}: {} ({}), door {:?} field {} stage {:?}", b.area, b.name, pa_world::deep::purpose(d), d.sites[0].front, d.sites[0].field, p.stage[d.sites[0].zone as usize]);
            }
        }
        for t in made.proof.troubles.iter().take(number("troubles", 12) as usize) {
            println!("  ! {t}");
        }
    }
}
