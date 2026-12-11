//! Every TS test suite on a few seeds: each passes, and prints the line it ends with. (The full
//! seed sets run with `cli test all`.)

use cli::suites::{run_suite, suite, Log};

fn run(name: &str, seeds: std::ops::Range<usize>) -> Log {
    let log = run_suite(suite(name).expect("a suite"), Some(seeds), false);
    assert!(!log.failed, "{name} failed:\n{}", log.lines.join("\n"));
    log
}

fn ends(log: &Log, prefix: &str) {
    assert!(log.find(prefix).is_some(), "no {prefix} line:\n{}", log.lines.join("\n"));
}

#[test]
fn logic() {
    ends(&run("logic", 0..20), "SUMMARY {\"N\":20,\"fail\":0,\"thrown\":0,");
}

#[test]
fn world() {
    ends(&run("world", 0..4), "SUMMARY {\"N\":4,\"bad\":0,\"thrown\":0,");
}

#[test]
fn determinism() {
    ends(&run("determinism", 0..2), "DETERMINISM ok: 2 seeds generated twice, byte-identical");
}

#[test]
fn settings() {
    let log = run("settings", 0..4);
    ends(&log, "impossible price reported by the validator: true");
    ends(&log, "settings take effect: true");
    ends(&log, "SETTINGS {\"N\":4,\"bad\":0,\"thrown\":0,");
}

#[test]
fn rivers() {
    ends(&run("rivers", 0..4), "RIVERS {\"N\":4,\"bad\":0,\"thrown\":0,");
}

#[test]
fn dungeon() {
    ends(&run("dungeon", 0..4), "DUNGEONS");
}

#[test]
fn stats() {
    ends(&run("stats", 0..4), "{\"deadToolsPerSeed\":");
}

#[test]
fn render() {
    ends(&run("render", 0..2), "RENDER ok");
}

#[test]
fn tiles() {
    ends(&run("tiles", 0..3), "TILES ok");
}

#[test]
fn scale() {
    assert_eq!(run("scale", 0..1).lines.len(), 10);
}

#[test]
fn features() {
    assert_eq!(run("features", 0..16).lines.len(), 15);
}
