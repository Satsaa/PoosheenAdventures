//! The golden-in gen.* parity stages: the Rust side of `parity/ts/gen.ts`, building the same
//! inputs the same way (read that file for what each stage covers).

use canon::{Canon, CV};
use jsnum::JsMap;
use pcore::solver::{solve, SolveOpts};
use std::collections::HashSet;
use pcore::types::{DimKind, ItemKind, LogicGraph, World};

fn kind_str(k: DimKind) -> String {
    match k.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!(),
    }
}

pub fn lints_dump(w: &World) -> CV {
    let kind: JsMap<String, String> = w.dims.iter().map(|d| (d.id.clone(), kind_str(d.kind))).collect();
    let dim_of: JsMap<String, String> = w.graph.locs.iter().map(|l| (l.id.clone(), l.dim.clone())).collect();
    let dim_kind = |loc: &str| dim_of.get(loc).and_then(|d| kind.get(d)).cloned().unwrap_or_else(|| "interior".into());
    let mut tools: Vec<String> = w.items.keys().into_iter().cloned().collect();
    jsnum::sort_default_str(&mut tools);
    tools.retain(|id| w.items.get(id).unwrap().kind == ItemKind::Tool);
    let first: HashSet<String> = tools.into_iter().take(1).collect();
    let without = solve(&w.graph, &w.items, &SolveOpts { without: Some(&first), ..Default::default() });
    let mut drops: LogicGraph = w.graph.clone();
    for (i, e) in drops.edges.iter_mut().enumerate() {
        if i % 7 == 3 {
            e.one_way = Some(true);
        }
    }
    let drop_sol = solve(&drops, &w.items, &SolveOpts::default());
    let lints = |g: &LogicGraph, sol| gen::validate::run_lints(g, &w.items, sol, &w.npcs, &w.tree, &dim_kind).to_cv();
    CV::Arr(vec![lints(&w.graph, &w.solution), lints(&w.graph, &without), lints(&drops, &drop_sol)])
}
