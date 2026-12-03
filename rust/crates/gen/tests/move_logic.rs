//! Play and logic agree on moves: every landing play offers is either inside one logic location
//! or a step the logic already takes with what the move needs.
use content::{Spot, MOVES};
use gen::index::generate_world;
use gen::reach::{play_reach, Reach};
use pcore::record::Record;
use pcore::req::{eval_req, req_items, Caps};
use pcore::types::{LogicGraph, Req, World};
use std::collections::HashSet;

/// `b` is reachable from `a` along edges a player holding only what `req` asks for can take.
fn logic_allows(g: &LogicGraph, items: &Record<pcore::types::ItemDef>, req: &Req, a: &str, b: &str) -> bool {
    let mut held: Vec<String> = Vec::new();
    req_items(req, &mut held);
    let caps = Caps { inv: held.into_iter().map(|it| (it, 1.0)).collect(), any_time: Some(g.time_flows), ..Default::default() };
    let mut seen = HashSet::from([a.to_owned()]);
    let mut todo = vec![a.to_owned()];
    while let Some(at) = todo.pop() {
        if at == b {
            return true;
        }
        for e in g.edges.iter().filter(|e| e.lock.is_none() && eval_req(&e.req, &caps, items)) {
            let next = if e.a == at {
                &e.b
            } else if e.b == at && e.one_way != Some(true) {
                &e.a
            } else {
                continue;
            };
            if seen.insert(next.clone()) {
                todo.push(next.clone());
            }
        }
    }
    false
}

/// Every landing of every move in play, checked against the logic: (landings, between locations).
fn check(w: &World) -> (usize, usize) {
    let (mut landings, mut across) = (0, 0);
    for d in &w.dims {
        for mv in MOVES {
            let reach = Reach::new(d, mv);
            for from in reach.origins() {
                let (x, y) = ((from % d.w) as f64, (from / d.w) as f64);
                for to in play_reach(d, mv, (x, y)) {
                    landings += 1;
                    let (a, b) = (d.zone[from], d.zone[to]);
                    assert!(b >= 0, "{}: {} lands outside every location in {}", w.seed, mv.name, d.id);
                    if a == b {
                        continue;
                    }
                    across += 1;
                    let (a, b) = (&d.zone_loc[a as usize], &d.zone_loc[b as usize]);
                    assert!(mv.needs.is_some(), "{}: a free {} leaves {a} for {b} in {}", w.seed, mv.name, d.id);
                    assert!(logic_allows(&w.graph, &w.items, &mv.req(), a, b), "{}: {} from {a} into {b} in {} is not in the logic", w.seed, mv.name, d.id);
                }
            }
            if mv.lands != Spot::Floor && reach.possible() {
                assert!(d.gate_tiles.is_some(), "{}: play needs the gates of {}", w.seed, d.id);
            }
        }
    }
    (landings, across)
}

#[test]
fn every_landing_in_play_is_inside_a_location_or_in_the_logic() {
    let seeds: Vec<String> = ["poosheen".to_owned()].into_iter().chain((0..40).map(|k| format!("moves-{k}"))).collect();
    let out = pcore::par::map_init(seeds.len(), || (), |_, k| {
        let w = generate_world(&seeds[k], None).unwrap();
        assert!(w.ok, "{}: {:?}", w.seed, w.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>());
        check(&w)
    });
    let landings: usize = out.iter().map(|o| o.0).sum();
    assert!(landings > 10_000, "the moves are used: {landings} landings");
    // the hookshot is a tool: worlds without it still hold together
    let settings = canon::serde_json::json!({ "items": { "hookshot": { "enabled": false } } });
    let w = generate_world("moves-off", Some(&settings)).unwrap();
    assert!(w.ok);
    check(&w);
}
