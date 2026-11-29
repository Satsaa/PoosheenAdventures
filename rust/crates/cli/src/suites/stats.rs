//! test-stats.ts: how the tools are used across 150 worlds (a report; it never fails).

use super::{fixed_num, generate, js, json_obj, json_str, name_of, per_seed, Log};
use content::PROGRESSION_TOOLS;
use jsnum::JsMap;
use std::collections::HashSet;
use pcore::req::req_items;
use pcore::solver::required_for;
use std::ops::Range;

struct Seed {
    dead: usize,
    not_req: usize,
    edges: usize,
    gates: Vec<String>,
}

fn one(i: usize) -> Seed {
    let w = generate(&format!("st{i}"), &serde_json::json!({})).unwrap_or_else(|e| panic!("st{i}: {e}"));
    let mut used = HashSet::new();
    let mut gates = Vec::new();
    for e in &w.graph.edges {
        req_items(&e.req, &mut used);
        gates.push(name_of(&e.gate));
    }
    let dead = PROGRESSION_TOOLS.iter().filter(|&&t| !used.contains(t) && !(t == "bombBag" && used.contains("bombs")) && !(t == "bow" && used.contains("arrows"))).count();
    let goal_loc = &w.graph.checks.iter().find(|c| c.item == w.graph.goal).expect("the goal's check").loc;
    let tools: Vec<String> = PROGRESSION_TOOLS.iter().map(|t| t.to_string()).collect();
    let req = required_for(&w.graph, &w.items, goal_loc, &tools);
    Seed { dead, not_req: PROGRESSION_TOOLS.len() - req.len(), edges: w.graph.edges.len(), gates }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let (mut dead, mut not_req, mut edges) = (0, 0, 0);
    let mut gates: JsMap<String, f64> = JsMap::new();
    for s in per_seed(seeds, one) {
        dead += s.dead;
        not_req += s.not_req;
        edges += s.edges;
        for g in s.gates {
            let c = gates.get(&g).copied().unwrap_or(0.0) + 1.0;
            gates.set(g, c);
        }
    }
    let g: Vec<String> = gates.iter().map(|(k, v)| format!("{}:{}", json_str(k), fixed_num(v / n, 1))).collect();
    log.line(json_obj(&[
        ("deadToolsPerSeed", js(dead as f64 / n)),
        ("toolsNotRequiredForGoalPerSeed", fixed_num(not_req as f64 / n, 2)),
        ("edgesPerSeed", fixed_num(edges as f64 / n, 1)),
        ("gates", format!("{{{}}}", g.join(","))),
    ]));
}
