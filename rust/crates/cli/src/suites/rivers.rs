//! test-rivers.ts: rivers, their banks, falls, bridges and caves over 200 worlds.
//! (Its map print, `argv[4]`, is a debugging aid and is left out.)

use super::{failed_lints, fixed_num, generate, hash_ids, json_obj, per_seed, slice16, Log, Why};
use content::T;
use pcore::types::GateKind;
use std::ops::Range;

/// attempts, riverZones, shoreEdges, waterfalls, ladders, bridgeTiles, bankRegions, riverCaves
const KEYS: [&str; 8] = ["attempts", "riverZones", "shoreEdges", "waterfalls", "ladders", "bridgeTiles", "bankRegions", "riverCaves"];

enum Seed {
    World { counts: [f64; 8], why: Option<Vec<String>> },
    Thrown(String),
}

fn one(i: usize) -> Seed {
    let w = match generate(&format!("river{i}"), &serde_json::json!({})) {
        Ok(w) => w,
        Err(e) => return Seed::Thrown(e),
    };
    let d = &w.dims[0];
    let counts = [
        f64::from(w.stats.attempts),
        w.graph.locs.iter().filter(|l| l.id.contains(".rv")).count() as f64,
        w.graph.edges.iter().filter(|e| e.gate == GateKind::Shore).count() as f64,
        d.objects.iter().filter(|o| o.gate == Some(GateKind::Waterfall)).count() as f64,
        d.objects.iter().filter(|o| o.style.as_deref() == Some("ladder")).count() as f64,
        d.ground.iter().filter(|&&g| g == T::PLANK).count() as f64,
        d.regions.iter().filter(|r| r.name.contains("bank")).count() as f64,
        w.dims.iter().filter(|x| x.objects.iter().any(|o| o.label == "Underground river")).count() as f64,
    ];
    let why = (!w.ok).then(|| failed_lints(&w).into_iter().map(|(id, d)| format!("{id}: {}", slice16(&hash_ids(&d), 120))).collect());
    Seed::World { counts, why }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let (mut bad, mut thrown) = (0, 0);
    let mut sum = [0.0; 8];
    let mut why = Why::default();
    for (i, s) in seeds.clone().zip(per_seed(seeds, one)) {
        match s {
            Seed::World { counts, why: w } => {
                for k in 0..8 {
                    sum[k] += counts[k];
                }
                if let Some(w) = w {
                    bad += 1;
                    for x in w {
                        why.add(x);
                    }
                }
            }
            Seed::Thrown(e) => {
                thrown += 1;
                if thrown < 4 {
                    log.line(format!("THROW river{i} Error: {e}"));
                }
            }
        }
    }
    log.line(why.top(8));
    let mut fields = vec![("N", n.to_string()), ("bad", bad.to_string()), ("thrown", thrown.to_string())];
    fields.extend(KEYS.iter().zip(sum).map(|(k, v)| (*k, fixed_num(v / n, 2))));
    log.line(format!("RIVERS {}", json_obj(&fields)));
    if bad as f64 > n * 0.02 || thrown > 0 {
        log.fail();
    }
}
