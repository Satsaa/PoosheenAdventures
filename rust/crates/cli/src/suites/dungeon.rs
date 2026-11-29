//! test-dungeon.ts: 200 worlds' dungeons must be valid; why the failures failed.
//! (Its map print, `argv[4]`, is a debugging aid and is left out.)

use super::{failed_lints, generate, hash_ids, json_obj, per_seed, slice16, Log, Why};
use std::ops::Range;

/// the failed lints of a world that is not ok (`None` when it is)
fn one(i: usize) -> Option<Vec<String>> {
    // (the TS does not catch here: a throw ends the run)
    let w = generate(&format!("dng{i}"), &serde_json::json!({})).unwrap_or_else(|e| panic!("dng{i}: {e}"));
    (!w.ok).then(|| {
        failed_lints(&w)
            .into_iter()
            .map(|(id, d)| {
                let first = d.split(';').next().unwrap_or("");
                format!("{id}: {}", slice16(&hash_ids(first), 110))
            })
            .collect()
    })
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let mut bad = 0;
    let mut why = Why::default();
    for w in per_seed(seeds, one).into_iter().flatten() {
        bad += 1;
        for x in w {
            why.add(x);
        }
    }
    log.line(why.top(8));
    log.line(format!("DUNGEONS {}", json_obj(&[("N", n.to_string()), ("bad", bad.to_string())])));
    if bad as f64 > n * 0.02 {
        log.fail();
    }
}
