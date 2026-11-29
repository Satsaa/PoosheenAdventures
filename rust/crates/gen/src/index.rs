//! Port of `demo/src/gen/index.ts`.
//! Public entry point: seed string in, finished World out.

use canon::{Canon, CV};
use jsnum::{math, JsMap};
use pcore::rng::{child_seed, hash_str};
use pcore::settings::{normalize_settings, GenSettings};
use pcore::solver::{solve, SolveOpts};
use pcore::trace::trace;
use pcore::types::{Lint, World, WorldStats};
use shape::tileset::{check_tiles, summarise_issues};

use crate::encode::blueprint_cv;
use crate::logic::{build_blueprint, Blueprint};
use crate::tiles::realise_tiles;
use crate::validate::run_lints;

/// The seed of attempt `n`: `childSeed(hashStr(seedStr), 'attempt' + n)`.
pub fn attempt_seed(seed_str: &str, n: f64) -> u32 {
    child_seed(hash_str(seed_str), &format!("attempt{}", jsnum::to_js_string(n)))
}

/// The start of `attempt(seedStr, S, n)`: the attempt's seed and its blueprint, traced as the TS
/// traces them (`attempt`, then `blueprint`). An `Err` is what `buildBlueprint` throws.
pub fn attempt_blueprint(seed_str: &str, s: &GenSettings, n: f64) -> Result<(u32, Blueprint), String> {
    let seed = attempt_seed(seed_str, n);
    trace("attempt", || CV::Obj(vec![("n".into(), CV::Num(n)), ("seed".into(), CV::Num(f64::from(seed)))]));
    let bp = build_blueprint(seed, s)?;
    trace("blueprint", || blueprint_cv(&bp));
    Ok((seed, bp))
}

fn lint(id: &str, label: &str, ok: bool, detail: String, warn: Option<bool>) -> Lint {
    Lint { id: id.into(), label: label.into(), ok, detail, warn }
}

/// One attempt. An `Err` is what the TS throws (the blueprint could not be built, or the tile pass
/// found it cramped and another attempt will follow).
fn attempt(seed_str: &str, s: &GenSettings, n: f64, t0: f64, can_retry: bool) -> Result<World, String> {
    let (seed, mut bp) = attempt_blueprint(seed_str, s, n)?;
    let tiles = realise_tiles(&mut bp, seed, can_retry)?;
    trace("tiles", || {
        let t = CV::Obj(vec![("dims".into(), CV::Arr(tiles.dims.iter().map(crate::tile_util::dim_cv).collect())), ("problems".into(), tiles.problems.to_cv())]);
        CV::Obj(vec![("tiles".into(), t), ("bp".into(), blueprint_cv(&bp))])
    });
    let graph = bp.graph();
    let solution = solve(&graph, &bp.ctx.items, &SolveOpts::default());
    trace("solution", || solution.to_cv());
    let kind: JsMap<String, String> = tiles.dims.iter().map(|d| (d.id.clone(), kind_str(d.kind))).collect();
    let dim_of: JsMap<String, String> = graph.locs.iter().map(|l| (l.id.clone(), l.dim.clone())).collect();
    let dim_kind = |loc: &str| dim_of.get(loc).and_then(|d| kind.get(d)).cloned().unwrap_or_else(|| "interior".into());
    let tree = bp.ctx.hnode_tree(bp.tree);
    let mut lints = run_lints(&graph, &bp.ctx.items, &solution, &bp.ctx.npcs, &tree, &dim_kind);
    let p = &tiles.problems;
    lints.push(lint(
        "tiles",
        "Tile maps match the logic graph (zones, gates, objects)",
        p.is_empty(),
        if p.is_empty() { format!("{} tile maps, {} edges realised", tiles.dims.len(), graph.edges.len()) } else { p[..p.len().min(4)].join("; ") },
        None,
    ));
    // the tile table's own check: every ground, prop and object has what its place needs
    let issues: Vec<_> = tiles.dims.iter().flat_map(check_tiles).collect();
    let detail = if issues.is_empty() {
        let area: f64 = tiles.dims.iter().fold(0.0, |a, d| a + d.w * d.h);
        let objects = tiles.dims.iter().fold(0, |a, d| a + d.objects.len());
        format!("{} tiles and {objects} objects checked", jsnum::to_js_string(area))
    } else {
        summarise_issues(&issues, 4).join("; ")
    };
    lints.push(lint("tileset", "Every tile has what it needs where it stands (tile table)", issues.is_empty(), detail, Some(true)));
    let sh = bp.ctx.shape.clone();
    let sides = [("north", sh.sea.n), ("east", sh.sea.e), ("south", sh.sea.s), ("west", sh.sea.w)];
    let sea_sides: Vec<&str> = sides.iter().filter(|x| x.1).map(|x| x.0).collect();
    let land_sides: Vec<&str> = sides.iter().filter(|x| !x.1).map(|x| x.0).collect();
    let how = if sea_sides.len() == 4 {
        "a full island, sea on every side".to_owned()
    } else if sea_sides.is_empty() {
        "fully landlocked, no ocean".to_owned()
    } else {
        format!("sea to the {}; the land goes on to the {}", sea_sides.join(", "), land_sides.join(", "))
    };
    lints.push(lint("shape", "World shape (from the seed unless set)", true, format!("landlocked {}%: {how}", jsnum::to_js_string(math::round(sh.landlocked * 100.0))), None));
    let ok = lints.iter().all(|l| l.ok || l.warn == Some(true));
    Ok(World {
        seed: seed_str.into(),
        settings: s.clone(),
        shape: Some(sh),
        items: bp.ctx.items.clone(),
        dims: tiles.dims,
        tree,
        graph,
        npcs: bp.ctx.npcs.clone(),
        quests: bp.ctx.quests.clone(),
        solution,
        lints,
        ok,
        stats: WorldStats { attempts: n as u32 + 1, ms: pcore::env::date_now() - t0 },
    })
}

fn kind_str(k: pcore::types::DimKind) -> String {
    match k.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!(),
    }
}

/// Generate-and-test: almost every attempt is valid by construction; when the tile pass cannot
/// fit something (a region came out too cramped), the next attempt reshuffles from a derived seed.
/// Still fully deterministic per seed string and settings. An `Err` is what the TS throws.
pub fn generate_world(seed_str: &str, settings: Option<&canon::serde_json::Value>) -> Result<World, String> {
    let s = normalize_settings(settings);
    let max_attempts = s.max_attempts;
    let t0 = pcore::env::date_now();
    let mut best: Option<World> = None;
    let mut n = 0.0;
    while n < max_attempts {
        match attempt(seed_str, &s, n, t0, n < max_attempts - 1.0) {
            Ok(w) => {
                if w.ok {
                    return Ok(w);
                }
                if best.is_none() {
                    best = Some(w);
                }
            }
            Err(e) => {
                if n == max_attempts - 1.0 && best.is_none() {
                    return Err(e);
                }
            }
        }
        n += 1.0;
    }
    best.ok_or_else(|| "no attempt was made".into())
}
