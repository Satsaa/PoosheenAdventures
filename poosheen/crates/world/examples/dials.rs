//! What each dial does to worlds, all its choices beside each other, and whether they stay whole:
//! `cargo run --release -p pa_world --example dials -- seeds=1,2 w=300 h=220 only=towns,magic ends=1`.
//! With `ends` only the least and the most of each.

use content::Content;
use pa_world::{Neighbours, Settings, make};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

#[path = "../tests/shared/knobs.rs"]
mod knobs;

fn main() {
    let args: BTreeMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.into(), v.into())))
        .collect();
    let number = |k: &str, d| args.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let list = |k: &str, d: &str| -> Vec<String> {
        let all = args.get(k).map_or(d, String::as_str).split(',');
        all.filter(|w| !w.is_empty()).map(str::to_owned).collect()
    };
    let (seeds, only) = (list("seeds", "1,2"), list("only", ""));
    let content = Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));
    for (_, name, d) in content::dial::dials(&content) {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        for (i, choice) in d.choices.iter().enumerate() {
            if number("ends", 0) > 0 && i > 0 && i + 1 < d.choices.len() {
                continue;
            }
            let (mut sums, mut troubles) = (vec![0.0; d.turns.len()], Vec::new());
            let watch = Instant::now();
            for seed in &seeds {
                let mut s = Settings {
                    land: land::Settings::sized(number("w", 300), number("h", 220)),
                    ..Settings::default()
                };
                d.turns.iter().for_each(|(k, to)| s.turn(*k, to[i]));
                let seed = seed.parse().expect("seeds are numbers");
                let none = Neighbours::default();
                let made = make(seed, s, &content, &none, &mut |_, _| true).expect("no stop");
                for (sum, (k, _)) in sums.iter_mut().zip(&d.turns) {
                    *sum += knobs::measure(*k, &made, &content) / seeds.len() as f64;
                }
                let of = made.proof.troubles.iter();
                troubles.extend(of.map(|t| format!("seed {seed}: {t}")));
            }
            let says: Vec<String> = (sums.iter().zip(&d.turns))
                .map(|(v, (k, to))| format!("{k:?} {} gives {v:.3}", to[i]))
                .collect();
            let took = watch.elapsed() / seeds.len() as u32;
            println!("{name}={choice}: {} in {took:.1?}", says.join(", "));
            troubles.iter().take(40).for_each(|t| println!("!   {t}"));
        }
    }
}
