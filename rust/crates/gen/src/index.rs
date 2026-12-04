//! Port of `demo/src/gen/index.ts`.
//! Public entry point: seed string in, finished World out.

use canon::{Canon, CV};
use pcore::rng::{child_seed, hash_str};
use pcore::settings::{normalize_settings, GenSettings};
use pcore::solver::{solve, SolveOpts};
use pcore::trace::trace;
use pcore::types::{DimKind, Lint, World, WorldStats};
use shape::tileset::{check_tiles, summarise_issues};
use std::collections::HashMap;

use crate::encode::blueprint_cv;
use crate::logic::{build_blueprint_on, prepare_terrain, Blueprint, PreparedTerrain};
use crate::tiles::realise_placement;
use crate::validate::run_lints;

/// The seed of attempt `n`: `childSeed(hashStr(seedStr), 'attempt' + n)`.
pub fn attempt_seed(seed_str: &str, n: u32) -> u32 {
    child_seed(hash_str(seed_str), &format!("attempt{n}"))
}

/// The start of `attempt(seedStr, S, n)`: the attempt's seed and its blueprint, traced as the TS
/// traces them (`attempt`, then `blueprint`). An `Err` is what `buildBlueprint` throws.
pub fn attempt_blueprint(seed_str: &str, s: &GenSettings, n: u32) -> Result<(u32, Blueprint), String> {
    blueprint_with_terrain(seed_str, s, n, prepare_terrain(hash_str(seed_str), s))
}
fn blueprint_with_terrain(seed_str: &str, s: &GenSettings, n: u32, terrain: PreparedTerrain) -> Result<(u32, Blueprint), String> {
    let seed = attempt_seed(seed_str, n);
    trace("attempt", || CV::Obj(vec![("n".into(), n.to_cv()), ("seed".into(), seed.to_cv())]));
    let bp = build_blueprint_on(seed, hash_str(seed_str), s, terrain)?;
    trace("blueprint", || blueprint_cv(&bp));
    Ok((seed, bp))
}

fn lint(id: &str, label: &str, ok: bool, detail: String, warn: Option<bool>) -> Lint {
    Lint { id: id.into(), label: label.into(), ok, detail, warn }
}

/// One attempt. An `Err` is what the TS throws (the blueprint could not be built, or the tile pass
/// found it cramped and another attempt will follow).
fn attempt(seed_str: &str, s: &GenSettings, n: u32, t0: f64, can_retry: bool, terrain: PreparedTerrain) -> Result<World, String> {
    let (seed, blueprint) = blueprint_with_terrain(seed_str, s, n, terrain)?;
    // A cramped gate or dock can fit elsewhere on the same relief and region graph.
    let mut placement = 0;
    let mut best = None;
    let mut fewest_issues = usize::MAX;
    let (bp, tiles, issues) = loop {
        let mut bp = blueprint.clone();
        let layout = if placement == 0 { seed } else { child_seed(seed, &format!("placement{placement}")) };
        let last = placement == 2;
        match realise_placement(&mut bp, seed, layout, can_retry || !last) {
            Ok(tiles) if tiles.problems.is_empty() || last => {
                let issues: Vec<_> = tiles.dims.iter().flat_map(check_tiles).collect();
                if tiles.problems.is_empty() && issues.len() < fewest_issues {
                    if issues.is_empty() { break (bp, tiles, issues); }
                    fewest_issues = issues.len();
                    best = Some((bp, tiles, issues));
                } else if last && best.is_none() {
                    break (bp, tiles, issues);
                }
            }
            Err(error) if last && best.is_none() => return Err(error),
            _ => {}
        }
        if last { break best.expect("a valid placement was retained"); }
        placement += 1;
    };
    trace("tiles", || {
        let t = CV::Obj(vec![("dims".into(), CV::Arr(tiles.dims.iter().map(Canon::to_cv).collect())), ("problems".into(), tiles.problems.to_cv())]);
        CV::Obj(vec![("tiles".into(), t), ("bp".into(), blueprint_cv(&bp))])
    });
    let graph = bp.graph();
    let solution = solve(&graph, &bp.ctx.items, &SolveOpts::default());
    trace("solution", || solution.to_cv());
    let kind: HashMap<&str, DimKind> = tiles.dims.iter().map(|d| (d.id.as_str(), d.kind)).collect();
    let dim_of: HashMap<&str, &str> = graph.locs.iter().map(|l| (l.id.as_str(), l.dim.as_str())).collect();
    let dim_kind = |loc: &str| dim_of.get(loc).and_then(|d| kind.get(d)).map_or_else(|| "interior".into(), |&k| kind_str(k));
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
    let detail = if issues.is_empty() {
        let area: usize = tiles.dims.iter().map(|d| d.w * d.h).sum();
        let objects: usize = tiles.dims.iter().map(|d| d.objects.len()).sum();
        format!("{area} tiles and {objects} objects checked")
    } else {
        summarise_issues(&issues, 4).join("; ")
    };
    lints.push(lint("tileset", "Every tile has what it needs where it stands (tile table)", issues.is_empty(), detail, Some(true)));
    // what a player sees as a dead end on the painted maps: every one was closed or holds something
    let ends: Vec<_> = crate::dead_ends::of_world(&tiles.dims).into_iter().filter(|(_, e)| !e.cliff).collect();
    let detail = if ends.is_empty() {
        format!("{} maps walked", tiles.dims.len())
    } else {
        let at = |(k, e): &(usize, crate::dead_ends::DeadEnd)| {
            let d = &tiles.dims[*k];
            format!("{} at {},{} ({} steps)", d.name, e.tip % d.w, e.tip / d.w, e.len)
        };
        let more = if ends.len() > 4 { format!(" (+{})", ends.len() - 4) } else { String::new() };
        ends.iter().take(4).map(at).collect::<Vec<_>>().join("; ") + &more
    };
    lints.push(lint("deadends", "No walkable branch on a map leads to nothing", ends.is_empty(), detail, None));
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
    lints.push(lint("shape", "World shape (from the seed unless set)", true, format!("landlocked {}%: {how}", (sh.landlocked * 100.0 + 0.5).floor()), None));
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
        stats: WorldStats { attempts: n + 1, ms: pcore::env::date_now() - t0 },
    })
}

fn kind_str(k: DimKind) -> String {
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
    let terrain = prepare_terrain(hash_str(seed_str), &s);
    for n in 0..max_attempts {
        let last = n + 1 == max_attempts;
        match attempt(seed_str, &s, n, t0, !last, terrain.clone()) {
            Ok(w) => {
                if w.ok && w.lints.iter().all(|l| l.id != "tileset" || l.ok) {
                    return Ok(w);
                }
                if best.as_ref().is_none_or(|previous| !previous.ok && w.ok) {
                    best = Some(w);
                }
            }
            Err(e) => {
                if last && best.is_none() {
                    return Err(e);
                }
            }
        }
    }
    best.ok_or_else(|| "no attempt was made".into())
}
