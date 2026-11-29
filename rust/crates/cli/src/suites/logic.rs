//! test-logic.ts: blueprints alone (no tiles), solved and linted.

use super::{fixed_num, json_obj, name_of, per_seed, Log};
use pcore::req::fmt_req;
use pcore::rng::hash_str;
use pcore::settings::default_settings;
use pcore::solver::{solve, SolveOpts};
use std::ops::Range;
use std::time::Instant;

struct Seed {
    /// spheres, checks, locs, oneWay
    stats: [f64; 4],
    bad: Option<String>,
    thrown: Option<String>,
    /// the lines seed 0 prints
    first: Vec<String>,
}

fn one(i: usize) -> Seed {
    let mut s = Seed { stats: [0.0; 4], bad: None, thrown: None, first: Vec::new() };
    let bp = match gen::build_blueprint(hash_str(&format!("seed{i}")), &default_settings()) {
        Ok(bp) => bp,
        Err(e) => {
            s.thrown = Some(e);
            return s;
        }
    };
    let graph = bp.graph();
    let sol = solve(&graph, &bp.ctx.items, &SolveOpts::default());
    let dim_kind = |loc: &str| {
        let dim = &bp.ctx.locs.get(loc).expect("a loc of the blueprint").dim;
        if bp.ctx.stacks.iter().any(|s| &s.id == dim) { "stack" } else { "interior" }.to_string()
    };
    let tree = bp.ctx.hnode_tree(bp.tree);
    let lints = gen::validate::run_lints(&graph, &bp.ctx.items, &sol, &bp.ctx.npcs, &tree, &dim_kind);
    let bad: Vec<String> = lints.iter().filter(|l| !l.ok).map(|b| format!("{}: {}", b.id, b.detail)).collect();
    s.stats = [sol.spheres.len() as f64, graph.checks.len() as f64, graph.locs.len() as f64, graph.edges.iter().filter(|e| e.one_way == Some(true)).count() as f64];
    if !bad.is_empty() {
        s.bad = Some(format!("seed{i} {}", bad.join(" | ")));
    }
    if i == 0 {
        s.first.push(format!("order {}", bp.plan.tools.join(" > ")));
        for sp in &sol.spheres {
            let got: Vec<&str> = sp.collected.iter().map(|c| c.item.as_str()).collect();
            s.first.push(format!(" sphere {} locs+ {} {}", (sp.index as f64), sp.new_locs.len(), got.join(",")));
        }
        for e in graph.edges.iter().take(12) {
            let arrow = if e.one_way == Some(true) { "->" } else { "<->" };
            s.first.push(format!("   {} {arrow} {} {} {} {}", e.a, e.b, name_of(&e.gate), fmt_req(&e.req, &bp.ctx.items), e.lock.as_deref().unwrap_or("")));
        }
    }
    s
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let t0 = Instant::now();
    let n = seeds.len() as f64;
    let (mut fail, mut thrown) = (0, 0);
    let mut stats = [0.0; 4];
    for (i, s) in seeds.clone().zip(per_seed(seeds, one)) {
        for k in 0..4 {
            stats[k] += s.stats[k];
        }
        if let Some(b) = s.bad {
            fail += 1;
            if fail <= 8 {
                log.line(b);
            }
        }
        if let Some(e) = s.thrown {
            thrown += 1;
            if thrown <= 5 {
                log.line(format!("seed{i} THROW {e}"));
            }
        }
        for l in s.first {
            log.line(l);
        }
    }
    let names = ["spheres", "checks", "locs", "oneWay"];
    let avg: Vec<(&str, String)> = names.iter().zip(stats).map(|(k, v)| (*k, fixed_num(v / n, 1))).collect();
    let summary = json_obj(&[
        ("N", n.to_string()),
        ("fail", fail.to_string()),
        ("thrown", thrown.to_string()),
        ("ms", t0.elapsed().as_millis().to_string()),
        ("avg", json_obj(&avg)),
    ]);
    log.line(format!("SUMMARY {summary}"));
}
