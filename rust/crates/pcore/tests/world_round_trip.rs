//! Every world the TS dumped (`node parity/run.mjs <tier> --ts-only --keep`) parses into
//! `pcore::types::World` and writes back byte for byte: the Rust types hold all of a world.

use pcore::types::World;
use std::path::{Path, PathBuf};

fn worlds(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            worlds(&p, out);
        } else if p.file_name().is_some_and(|n| n == "world.json") {
            out.push(p);
        }
    }
}

#[test]
fn every_dumped_world_round_trips() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../parity/out/ts");
    let mut n = 0;
    let Ok(tiers) = std::fs::read_dir(&root) else {
        eprintln!("no TS dumps in {}: run `node parity/run.mjs quick --ts-only --keep` first", root.display());
        return;
    };
    for tier in tiers.flatten() {
        let mut files = Vec::new();
        worlds(&tier.path(), &mut files);
        files.sort();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let v = pcore::golden::load(&f, &tier.path().join("big")).unwrap();
            if v.get("error").is_some() {
                eprintln!("{}: generation failed in the TS, skipped", f.display());
                continue;
            }
            let w: World = canon::Canon::from_cv(&v).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let back = canon::to_string(&w);
            if back != text {
                let at = back.bytes().zip(text.bytes()).position(|(a, b)| a != b).unwrap_or(back.len().min(text.len()));
                let lo = at.saturating_sub(200);
                panic!("{}: differs at byte {at}\n ts: {}\n rs: {}", f.display(), &text[lo..(at + 200).min(text.len())], &back[lo..(at + 200).min(back.len())]);
            }
            n += 1;
        }
    }
    eprintln!("{n} worlds round-trip");
}
