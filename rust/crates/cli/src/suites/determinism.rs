//! test-determinism.ts: 25 worlds generated twice must be byte-identical (`stats`, the timing, aside).

use super::{generate, per_seed, Log};
use canon::{Canon, CV};
use std::ops::Range;

/// the world as `JSON.stringify` with `stats` dropped (everywhere, as the replacer does)
fn strip(v: CV) -> CV {
    match v {
        CV::Obj(f) => CV::Obj(f.into_iter().filter(|(k, _)| k != "stats").map(|(k, v)| (k, strip(v))).collect()),
        CV::Arr(a) => CV::Arr(a.into_iter().map(strip).collect()),
        CV::Map(m) => CV::Map(m.into_iter().map(|(k, v)| (strip(k), strip(v))).collect()),
        CV::Set(s) => CV::Set(s.into_iter().map(strip).collect()),
        v => v,
    }
}

fn text(seed: &str) -> String {
    match generate(seed, &serde_json::json!({})) {
        Ok(w) => canon::write(&strip(w.to_cv()), &mut |_, _| {}),
        Err(e) => format!("THROW {e}"),
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len();
    let diff = per_seed(seeds, |i| text(&format!("det{i}")) != text(&format!("det{i}"))).into_iter().filter(|&d| d).count();
    if diff == 0 {
        log.line(format!("DETERMINISM ok: {n} seeds generated twice, byte-identical"));
    } else {
        log.line(format!("DETERMINISM FAILED on {diff} seeds"));
        log.fail();
    }
}
