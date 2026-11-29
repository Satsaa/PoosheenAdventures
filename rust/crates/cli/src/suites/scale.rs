//! test-scale.ts: from tiny to huge settings, 3 seeds each; every world must be valid.
//! `--seeds a..b` picks the seeds of each case (3 by default).

use super::{pad_end, pad_start, per_seed, slice16, Log};
use jsnum::to_fixed;
use serde_json::{json, Value};
use std::ops::Range;

fn cases() -> Vec<(&'static str, Value)> {
    vec![
        ("default 8x6", json!({})),
        ("16x12, 20 regions", json!({ "worldW": 16, "worldH": 12, "regions": 20, "underworldSize": 40, "skySize": 20, "dungeons": 5 })),
        ("32x24, 48 regions", json!({ "worldW": 32, "worldH": 24, "regions": 48, "underworldSize": 150, "underworldRegions": 8, "skySize": 60, "dungeons": 10, "sealMedallions": 10, "dungeonRooms": 16, "smallKeys": 4 })),
        ("64x48, 96 regions", json!({ "worldW": 64, "worldH": 48, "regions": 96, "underworldSize": 512, "underworldRegions": 16, "skySize": 300, "dungeons": 24, "sealMedallions": 24, "dungeonRooms": 30, "smallKeys": 6 })),
        ("64x48 max rooms", json!({ "worldW": 64, "worldH": 48, "regions": 96, "dungeons": 24, "sealMedallions": 24, "dungeonRooms": 64, "smallKeys": 12 })),
        ("tiny 3x3", json!({ "worldW": 3, "worldH": 3, "regions": 4, "underworldSize": 4, "skySize": 2, "dungeons": 1 })),
        ("no dungeons", json!({ "dungeons": 0 })),
        ("1 region", json!({ "regions": 1 })),
        ("dense 8x6 12 regions", json!({ "regions": 12 })),
    ]
}

struct Seed {
    ok: bool,
    ms: f64,
    att: f64,
    /// the failure, or (seed 0) the world's size
    detail: Option<String>,
}

fn one(s: &Value, i: usize, first: bool) -> Seed {
    match super::generate(&format!("scale{i}"), s) {
        Ok(w) => {
            let detail = if !w.ok {
                Some(w.lints.iter().filter(|l| !l.ok).map(|l| format!("{}: {}", l.id, slice16(&l.detail, 110))).collect::<Vec<_>>().join(" | "))
            } else if first {
                let d = &w.dims[0];
                Some(format!("{}x{} tiles, {} zones, {} edges, {} maps, {} spheres", d.w, d.h, w.graph.locs.len(), w.graph.edges.len(), w.dims.len(), w.solution.spheres.len()))
            } else {
                None
            };
            Seed { ok: w.ok, ms: w.stats.ms, att: f64::from(w.stats.attempts), detail }
        }
        Err(e) => Seed { ok: false, ms: 0.0, att: 0.0, detail: Some(format!("THROW Error: {e}")) },
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let cases = cases();
    let per = seeds.len();
    let lo = seeds.start;
    // every (case, seed) at once: the big cases take most of the time
    let all = per_seed(0..cases.len() * per, |k| one(&cases[k / per].1, lo + k % per, k % per == 0));
    for (c, (name, _)) in cases.iter().enumerate() {
        let (mut ok, mut ms, mut att) = (0, 0.0, 0.0);
        let mut detail = String::new();
        for (k, s) in all[c * per..(c + 1) * per].iter().enumerate() {
            if s.ok {
                ok += 1;
            }
            ms += s.ms;
            att += s.att;
            // `detail = ...` on a failure; `detail ||= ...` for seed 0
            match &s.detail {
                Some(d) if !s.ok => detail = d.clone(),
                Some(d) if k == 0 && detail.is_empty() => detail = d.clone(),
                _ => {}
            }
        }
        if ok < per {
            log.fail();
        }
        let n = per as f64;
        log.line(format!("{} ok {ok}/{per}  {} ms  attempts {}  {detail}", pad_end(name, 24), pad_start(&to_fixed(ms / n, 0), 6), to_fixed(att / n, 1)));
    }
}
