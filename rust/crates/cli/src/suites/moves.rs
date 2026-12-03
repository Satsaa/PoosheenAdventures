//! Moves against the logic: every crossing a move of the registry offers in play between two logic
//! locations, on the world suite's seeds and on the settings suite's fuzzed settings. Per move: how
//! many there are, and how many the logic does not account for (which fails the suite).

use super::{fixed_num, generate, json_obj, per_seed, settings::draw, Log};
use content::MOVES;
use gen::move_logic::{audit, Crossing};
use pcore::rng::Rng;
use std::ops::Range;

struct Seed {
    attempts: f64,
    /// landings per move, anywhere
    hops: Vec<usize>,
    crossings: Vec<Crossing>,
    thrown: Option<String>,
}

fn measure(seed: &str, settings: &serde_json::Value) -> Seed {
    match generate(seed, settings) {
        Ok(w) => {
            let mut hops = vec![0; MOVES.len()];
            for d in &w.dims {
                let gates = gen::reach::gate_tiles(d);
                for h in gen::routes::hops(d, |j| gates.contains(&j)) {
                    hops[h.mv as usize] += 1;
                }
            }
            Seed { attempts: f64::from(w.stats.attempts), hops, crossings: audit(&w), thrown: None }
        }
        Err(e) => Seed { attempts: 0.0, hops: vec![0; MOVES.len()], crossings: Vec::new(), thrown: Some(e) },
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let mut rng = Rng::new(12345);
    let fuzz: Vec<_> = seeds.clone().map(|_| draw(&mut rng).to_json()).collect();
    let lo = seeds.start;
    let plain = per_seed(seeds.clone(), |i| measure(&format!("seed{i}"), &serde_json::json!({ "maxAttempts": 12 })));
    let fuzzed = per_seed(seeds.clone(), |i| measure(&format!("fuzz{i}"), &fuzz[i - lo]));
    let n = seeds.len() as f64;
    let mut pass = true;
    for (name, worlds) in [("world", plain), ("settings", fuzzed)] {
        let attempts: f64 = worlds.iter().map(|s| s.attempts).sum();
        for s in worlds.iter().filter_map(|s| s.thrown.as_ref()).take(3) {
            log.line(format!("{name} THROW {s}"));
        }
        for mv in MOVES {
            let all: Vec<&Crossing> = worlds.iter().flat_map(|s| &s.crossings).filter(|c| c.mv == mv.id).collect();
            let count = |f: &dyn Fn(&Crossing) -> bool| all.iter().filter(|c| f(c)).count().to_string();
            let unaccounted: Vec<&&Crossing> = all.iter().filter(|c| !c.implied).collect();
            for c in unaccounted.iter().take(3) {
                log.line(format!("UNACCOUNTED {name} {} {}: {} -> {} at {:?}", mv.id, c.dim, c.from, c.to, c.tiles));
            }
            pass &= unaccounted.is_empty();
            log.line(format!(
                "{name} {} {}",
                mv.id,
                json_obj(&[
                    ("used", worlds.iter().filter(|s| s.hops[mv.id as usize] > 0).count().to_string()),
                    ("landings", worlds.iter().map(|s| s.hops[mv.id as usize]).sum::<usize>().to_string()),
                    ("worlds", worlds.iter().filter(|s| s.crossings.iter().any(|c| c.mv == mv.id)).count().to_string()),
                    ("crossings", all.len().to_string()),
                    ("direct", count(&|c| c.direct)),
                    ("implied", count(&|c| c.implied)),
                    ("gated", count(&|c| c.gated)),
                    ("oneWay", count(&|c| c.one_way)),
                    ("unaccounted", unaccounted.len().to_string()),
                ])
            ));
        }
        log.line(format!("{name} avgAttempts {}", fixed_num(attempts / n, 2)));
    }
    if !pass {
        log.fail();
    }
}
