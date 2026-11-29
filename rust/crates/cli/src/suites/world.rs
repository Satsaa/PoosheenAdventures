//! test-world.ts: whole worlds, with the generator's retries; why the failures failed.
//! (Its map print, `argv[4]`, is a debugging aid and is left out.)

use super::{failed_lints, fixed_num, generate, hash_ids, json_obj, per_seed, slice16, Log, Why};
use std::ops::Range;
use std::time::Instant;

struct Seed {
    attempts: f64,
    ok: bool,
    why: Vec<String>,
    thrown: Option<String>,
}

fn one(i: usize) -> Seed {
    match generate(&format!("seed{i}"), &serde_json::json!({ "maxAttempts": 12 })) {
        Ok(w) => Seed {
            attempts: f64::from(w.stats.attempts),
            ok: w.ok,
            why: if w.ok { Vec::new() } else { failed_lints(&w).into_iter().map(|(id, d)| format!("{id}: {}", slice16(&hash_ids(&d), 90))).collect() },
            thrown: None,
        },
        Err(e) => Seed { attempts: 0.0, ok: true, why: Vec::new(), thrown: Some(e) },
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let t0 = Instant::now();
    let n = seeds.len() as f64;
    let (mut bad, mut attempts, mut first, mut thrown) = (0, 0.0, 0, 0);
    let mut why = Why::default();
    for (i, s) in seeds.clone().zip(per_seed(seeds, one)) {
        if let Some(e) = s.thrown {
            thrown += 1;
            if thrown < 4 {
                log.line(format!("seed{i} THROW Error: {e}"));
            }
            continue;
        }
        attempts += s.attempts;
        if s.attempts == 1.0 && s.ok {
            first += 1;
        }
        if !s.ok {
            bad += 1;
            for k in s.why {
                why.add(k);
            }
        }
    }
    log.line(why.top(12));
    let ms = t0.elapsed().as_millis() as f64;
    let summary = json_obj(&[
        ("N", n.to_string()),
        ("bad", bad.to_string()),
        ("thrown", thrown.to_string()),
        ("firstTry", first.to_string()),
        ("avgAttempts", fixed_num(attempts / n, 2)),
        ("msPer", fixed_num(ms / n, 1)),
    ]);
    log.line(format!("SUMMARY {summary}"));
}
