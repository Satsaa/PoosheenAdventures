//! Every dead end holds something: across many worlds, no zone joined to just one other is left
//! empty, pruned dungeon rooms leave nothing behind, and every locked door opens onto a built room.
use canon::serde_json::{json, Value};
use pcore::types::GateKind;

fn check(seed: &str, settings: &Value) {
    pcore::settings::use_small_defaults();
    let w = gen::index::generate_world(seed, Some(settings)).unwrap_or_else(|e| panic!("{seed}: {e}"));
    let lint = w.lints.iter().find(|l| l.id == "slots").expect("the slots lint runs");
    assert!(lint.ok, "{seed}: empty dead ends {}", lint.detail);
    assert!(gen::slots::final_dead_ends(&w.graph, &w.npcs, &w.tree).is_empty(), "{seed}");
    let locs: Vec<&str> = w.graph.locs.iter().map(|l| l.id.as_str()).collect();
    for e in &w.graph.edges {
        assert!(locs.contains(&e.a.as_str()) && locs.contains(&e.b.as_str()), "{seed}: edge {} to a zone that was not built", e.id);
    }
    // a pruned room is gone for good: every zone is joined to the world
    for l in &w.graph.locs {
        assert!(l.id == w.graph.start || w.graph.edges.iter().any(|e| e.a == l.id || e.b == l.id), "{seed}: {} stands alone", l.id);
    }
    // a locked door never guards an empty room
    let held = |z: &str| w.graph.checks.iter().any(|c| c.loc == z) || w.graph.sources.iter().any(|s| s.loc == z);
    for e in w.graph.edges.iter().filter(|e| e.gate == GateKind::Locked) {
        let beyond = w.graph.edges.iter().filter(|o| o.id != e.id && (o.a == e.b || o.b == e.b)).count();
        assert!(beyond > 0 || held(&e.b), "{seed}: locked door {} onto an empty room", e.id);
    }
    assert!(w.ok, "{seed}");
    no_dead_end(seed, &w);
}

/// No walkable ground of any map leads nowhere and holds nothing (`gen::dead_ends`).
fn no_dead_end(seed: &str, w: &pcore::types::World) {
    let left: Vec<String> = gen::dead_ends::of_world(&w.dims).iter().map(|(k, e)| {
        let d = &w.dims[*k];
        format!("{} in {} at {},{}", gen::dead_ends::kind(d, e), d.name, e.tip % d.w, e.tip / d.w)
    }).collect();
    assert!(left.is_empty(), "{seed}: dead ends left empty: {left:?}");
    assert!(w.lints.iter().any(|l| l.id == "deadends" && l.ok), "{seed}: the deadends lint");
}

#[test]
fn worlds_of_the_shipped_size_leave_no_dead_end() {
    // (the shipped defaults: the large world of the page, where every kind of map is at its fullest)
    for i in 0..3 {
        let seed = format!("slot{i}");
        let w = gen::index::generate_world(&seed, Some(&json!({}))).unwrap_or_else(|e| panic!("{seed}: {e}"));
        no_dead_end(&seed, &w);
    }
}

#[test]
fn small_worlds_leave_no_dead_end_empty() {
    for i in 0..16 {
        check(&format!("slot{i}"), &json!({}));
    }
}

#[test]
fn rewards_go_to_the_end_of_cul_de_sacs() {
    // (most long passages that lead nowhere end in a chest or a source: about a third are left
    // empty, in regions with no reward to give)
    let (mut all, mut empty) = (0, 0);
    for i in 0..16 {
        pcore::settings::use_small_defaults();
        let w = gen::index::generate_world(&format!("slot{i}"), Some(&json!({}))).unwrap();
        for d in w.dims.iter().filter(|d| d.kind != pcore::types::DimKind::Interior) {
            all += gen::cul_de_sacs::of_dim(d).iter().filter(|c| c.len >= gen::cul_de_sacs::NOTABLE).count();
            empty += gen::cul_de_sacs::empty_notable(d).len();
        }
    }
    assert!(all > 0 && empty * 2 < all, "{empty} of {all} notable cul-de-sacs empty");
}

#[test]
fn big_dungeons_leave_no_dead_end_empty() {
    let s = json!({ "worldW": 12, "worldH": 9, "regions": 12, "dungeons": 4, "dungeonRooms": 20, "smallKeys": 4 });
    for i in 0..4 {
        check(&format!("slot{}", i * 3), &s);
    }
}
