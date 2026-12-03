//! Differential tests of the contour port against the playground's `generateTerrain`.
//!
//! `tests/contour/golden.txt` is what `node tests/contour/dump.mjs tests/contour/cases.json`
//! prints: the JS contours of every case, which the port must reproduce corner for corner. The
//! ignored `matches_js_over_a_seed_matrix` runs node itself over many more seeds and settings
//! (`cargo test -p pterrain --test contour_parity -- --ignored`), or over the cases of the file
//! `CONTOUR_CASES` names (in the form of `tests/contour/cases.json`).
use std::path::Path;
use std::process::Command;

use pterrain::{contour, Options, Scene};
use serde_json::Value;

fn options(v: &Value) -> Options {
    let f = |k: &str| v[k].as_f64().unwrap_or_else(|| panic!("option {k}"));
    let b = |k: &str| v[k].as_bool().unwrap_or_else(|| panic!("option {k}"));
    Options {
        levels: f("levels") as i32,
        relief: f("relief"),
        north: f("north"),
        shelves: f("shelves"),
        ridges: f("ridges") as usize,
        ridge_width: f("ridge_width"),
        variation: f("variation"),
        detail: f("detail"),
        jogged: b("jogged"),
        local_terraces: b("local_terraces"),
        attached: b("attached"),
        ..Options::default()
    }
}

/// The scene as `dump.mjs` prints it.
fn dump(seed: &str, scene: &Scene) -> String {
    let mut lines = vec![format!(
        "case {seed} {}x{} {} {}",
        scene.w,
        scene.h,
        if scene.local_terraces { "local" } else { "flanks" },
        scene.contours.len()
    )];
    let path = |p: &[[i32; 2]]| p.iter().map(|[x, y]| format!("{x},{y}")).collect::<Vec<_>>().join(" ");
    for c in &scene.contours {
        lines.push(format!("{} {} | {} | {}", c.level, u8::from(c.hole), path(&c.toe), path(&c.crest)));
    }
    lines.join("\n")
}

fn run(case: &Value) -> String {
    let seed = case["seed"].as_str().expect("seed");
    let (w, h) = (case["w"].as_u64().expect("w") as usize, case["h"].as_u64().expect("h") as usize);
    let scene = contour::generate(pcore::rng::hash_str(seed), w, h, &options(&case["options"]));
    dump(seed, &scene)
}

/// Compares the port with the JS case by case; returns the first difference of each failing case.
fn compare(cases: &[Value], expected: &str) -> Vec<String> {
    let blocks: Vec<&str> = expected.split("\ncase ").collect();
    assert_eq!(blocks.len(), cases.len(), "one reference block per case");
    let mut failures = Vec::new();
    for (case, block) in cases.iter().zip(blocks) {
        let want = block.trim_end().strip_prefix("case ").unwrap_or(block.trim_end());
        let want = format!("case {want}");
        let got = run(case);
        if got == want {
            continue;
        }
        let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
        let at = (0..g.len().max(w.len())).find(|&i| g.get(i) != w.get(i)).expect("the texts differ");
        failures.push(format!(
            "{case}\n  line {at}\n  rust: {}\n  js:   {}",
            g.get(at).unwrap_or(&"<none>"),
            w.get(at).unwrap_or(&"<none>")
        ));
    }
    failures
}

fn dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/contour"))
}

#[test]
fn matches_the_js_reference_contours() {
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(dir().join("cases.json")).expect("cases"))
        .expect("cases parse");
    let expected = std::fs::read_to_string(dir().join("golden.txt")).expect("golden");
    let failures = compare(&cases, &expected);
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}

/// Sixty seeds over the five sizes and every setting the port reads.
fn matrix() -> Vec<Value> {
    let sizes = [(104, 80), (176, 132), (224, 168), (131, 89), (72, 200)];
    let mut cases = Vec::new();
    for i in 0..60 {
        let (w, h) = sizes[i % sizes.len()];
        let o = serde_json::json!({
            "levels": ([6, 3, 4, 1, 2, 5][i % 6]),
            "relief": ([0.58, 1.0, 1.55][(i / 2) % 3]),
            "north": ([0.0, 1.35, 2.4][(i / 3) % 3]),
            "shelves": ([0.0, 1.0, 2.0, 1.5][(i / 4) % 4]),
            "ridges": ([0, 1, 2, 3][i % 4]),
            "ridge_width": ([10.0, 15.0, 23.0][(i + 1) % 3]),
            "variation": ([0.0, 0.1, 0.21][(i / 5) % 3]),
            "detail": ([0.0, 1.0, 2.0, 1.5][(i / 7) % 4]),
            "jogged": i % 5 != 2,
            "local_terraces": i % 3 != 1,
            "attached": i % 4 != 3,
        });
        cases.push(serde_json::json!({"seed": format!("matrix-{i}"), "w": w, "h": h, "options": o}));
    }
    cases
}

#[test]
#[ignore = "runs node over a large matrix"]
fn matches_js_over_a_seed_matrix() {
    let cases: Vec<Value> = match std::env::var("CONTOUR_CASES") {
        Ok(path) => serde_json::from_str(&std::fs::read_to_string(path).expect("CONTOUR_CASES")).expect("cases parse"),
        Err(_) => matrix(),
    };
    let path = std::env::temp_dir().join(format!("contour-matrix-{}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_string(&cases).expect("json")).expect("write cases");
    let out = Command::new("node").arg(dir().join("dump.mjs")).arg(&path).output().expect("node runs");
    std::fs::remove_file(&path).ok();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let failures = compare(&cases, &String::from_utf8(out.stdout).expect("utf-8"));
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}
