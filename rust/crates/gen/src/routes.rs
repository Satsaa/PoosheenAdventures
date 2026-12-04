//! The route check: every logic location is one place to the player. Walking condenses into
//! areas; free moves, gates of free edges and ways through other maps join them; every area of a
//! location must be reachable from its anchor and back. Moves come from the registry, so a new
//! move is checked here without naming it.
use crate::flowers::around;
use crate::reach::Reach;
use crate::tiles::Layers;
use content::{MoveId, MOVES};
use indexmap::IndexMap;
use pcore::record::Record;
use pcore::solver::{solve, SolveOpts};
use pcore::types::{Dimension, ItemDef, LocId, LogicGraph, Req};
use std::collections::{BTreeMap, HashMap, HashSet};

const NO_AREA: usize = usize::MAX;

/// One use of a move on a map: from tile `from` it can land on `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hop {
    pub mv: MoveId,
    pub from: usize,
    pub to: usize,
}

/// Every landing of every move on `d`, by geometry alone: nothing but the `blocked` tiles (the
/// gates) stands in the way, whatever the logic says. In registry order, then origin order.
pub fn hops(d: &Dimension, blocked: impl Fn(usize) -> bool) -> Vec<Hop> {
    let mut out = Vec::new();
    for mv in MOVES {
        let reach = Reach::new(d, mv);
        if !reach.possible() {
            continue;
        }
        for from in reach.origins() {
            out.extend(reach.landings(from, &blocked).into_iter().map(|to| Hop { mv: mv.id, from, to }));
        }
    }
    out
}

/// Where the logic is sure the player carries what a move needs: for each move that needs an item,
/// the locations no player reaches without that item (one solve without it answers for all). There
/// the move is as good as free.
#[derive(Clone, Debug, Default)]
pub struct Sure(Vec<(MoveId, HashSet<LocId>)>);

impl Sure {
    pub fn of(g: &LogicGraph, items: &Record<ItemDef>) -> Sure {
        let mut all = None;
        let sure = MOVES.iter().filter_map(|mv| {
            let item = mv.needs?.key();
            let locs = if items.get(&item).is_none() {
                HashSet::new()
            } else {
                // reached with everything, but not without the item
                let all = all.get_or_insert_with(|| solve(g, items, &SolveOpts::default()).loc_sphere);
                let without = HashSet::from([item]);
                let reached = solve(g, items, &SolveOpts { without: Some(&without), ..Default::default() }).loc_sphere;
                g.locs.iter().filter(|l| all.get(&l.id).is_some() && reached.get(&l.id).is_none()).map(|l| l.id.clone()).collect()
            };
            Some((mv.id, locs))
        });
        Sure(sure.collect())
    }

    /// `mv` can be used in `loc`: it is free, or the player is sure to carry its item there.
    pub fn usable(&self, mv: MoveId, loc: &str) -> bool {
        mv.def().needs.is_none() || self.0.iter().any(|(m, locs)| *m == mv && locs.contains(loc))
    }
}

/// A hop between two different logic locations.
pub fn crosses(d: &Dimension, h: &Hop) -> bool {
    d.zone[h.from] >= 0 && d.zone[h.to] >= 0 && d.zone[h.from] != d.zone[h.to]
}

/// Condense reversible walking into single vertices. Gates stay closed during this pass.
fn walking_areas(d: &Dimension, barriers: &IndexMap<usize, String>, count: &mut usize) -> Vec<usize> {
    let mut areas = vec![NO_AREA; d.ground.len()];
    let floor = |i| d.solid[i] == 0 && !barriers.contains_key(&i) && d.zone[i] >= 0;
    for start in 0..areas.len() {
        if areas[start] != NO_AREA || !floor(start) {
            continue;
        }
        let area = *count;
        *count += 1;
        areas[start] = area;
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for j in around(d.w, d.h, i) {
                if areas[j] == NO_AREA && d.zone[j] == d.zone[start] && floor(j) {
                    areas[j] = area;
                    todo.push(j);
                }
            }
        }
    }
    areas
}

fn reachable(start: usize, edges: &[HashSet<usize>]) -> HashSet<usize> {
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(i) = todo.pop() {
        for &j in &edges[i] {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

/// A logic location promises access to its checks, exits and resources, including after any
/// legal landing. Its walking areas may connect by different routes in each direction.
/// An exit into another map counts when the player can get back around without another item.
/// A move that needs an item counts only in a location no player reaches without that item
/// ([`Sure`]); elsewhere a location must hold together without it.
pub(crate) fn check_routes(layers: &Layers, graph: &LogicGraph, items: &Record<ItemDef>, problems: &mut Vec<String>) {
    let hops: Vec<Vec<Hop>> = (0..layers.len())
        .map(|k| {
            let (d, barriers, _) = layers.get(k);
            hops(d, |j| barriers.contains_key(&j))
        })
        .collect();
    if !(0..layers.len()).any(|k| MOVES.iter().any(|mv| Reach::new(layers.get(k).0, mv).possible())) {
        return;
    }
    let mut count = 0;
    let areas: Vec<_> = (0..layers.len())
        .map(|k| {
            let (d, barriers, _) = layers.get(k);
            walking_areas(d, barriers, &mut count)
        })
        .collect();
    let mut forward = vec![HashSet::new(); count];
    let mut backward = vec![HashSet::new(); count];
    let mut join = |a: usize, b: usize| {
        if a != b && a != NO_AREA && b != NO_AREA {
            forward[a].insert(b);
            backward[b].insert(a);
        }
    };
    let empty_caps = pcore::req::Caps {
        any_time: Some(graph.time_flows),
        ..Default::default()
    };
    let empty_items = pcore::record::Record::new();
    let free = |req: &Req| pcore::req::eval_req(req, &empty_caps, &empty_items);
    let free_edges: HashMap<_, _> = graph
        .edges
        .iter()
        .filter(|e| free(&e.req) && e.lock.is_none())
        .map(|e| (e.id.as_str(), e))
        .collect();
    let dims: HashMap<_, _> = (0..layers.len()).map(|k| (layers.get(k).0.id.as_str(), k)).collect();
    let mut move_zones = Vec::new();
    let sure = std::cell::OnceCell::new();
    for (k, area) in areas.iter().enumerate() {
        let (d, barriers, anchors) = layers.get(k);
        let mut zones = BTreeMap::<i32, HashSet<usize>>::new();
        // Free moves join walking areas of one location. A move that starts on an anchor must
        // land somewhere in its own location.
        for mv in MOVES.iter().filter(|mv| mv.needs.is_none()) {
            let reach = Reach::new(d, mv);
            let here: Vec<_> = hops[k].iter().filter(|h| h.mv == mv.id && !crosses(d, h)).collect();
            for i in reach.origins() {
                let mut landed = false;
                for h in here.iter().filter(|h| h.from == i) {
                    join(area[i], area[h.to]);
                    landed = true;
                }
                if !reach.starts_on_anchor() && !landed {
                    continue;
                }
                if area[i] == NO_AREA || !landed {
                    let id = d.objects.iter().find(|o| o.y as usize * d.w + o.x as usize == i).map_or("?", |o| o.id.as_str());
                    problems.push(format!("{id} has no accessible {} landing in {}", mv.name, d.name));
                    continue;
                }
                zones.entry(d.zone[i]).or_default();
            }
        }
        // a move that needs an item joins them where the player is sure to carry it
        for h in hops[k].iter().filter(|h| h.mv.def().needs.is_some() && !crosses(d, h) && d.zone[h.from] >= 0) {
            let sure = sure.get_or_init(|| Sure::of(graph, items));
            if sure.usable(h.mv, &d.zone_loc[d.zone[h.from] as usize]) {
                join(area[h.from], area[h.to]);
            }
        }
        for f in &d.objects {
            let i = f.y as usize * d.w + f.x as usize;
            let (Some(to), Some(edge)) = (&f.to, f.edge_id.as_deref().and_then(|id| free_edges.get(id))) else { continue };
            if f.req.as_ref().is_some_and(|req| !free(req)) {
                continue;
            }
            let Some(&dest) = dims.get(to.dim.as_str()) else { continue };
            let target = layers.get(dest).0;
            let j = to.y as usize * target.w + to.x as usize;
            if area[i] == NO_AREA || areas[dest].get(j).copied().unwrap_or(NO_AREA) == NO_AREA {
                continue;
            }
            let here = &d.zone_loc[d.zone[i] as usize];
            let there = &target.zone_loc[target.zone[j] as usize];
            if (here == &edge.a && there == &edge.b) || (edge.one_way != Some(true) && here == &edge.b && there == &edge.a) {
                join(area[i], areas[dest][j]);
            }
        }
        // Treat each contiguous gate footprint separately. Two disconnected tiles carrying
        // the same edge id cannot teleport the player between different walking areas.
        let mut visited = HashSet::new();
        for (&start, id) in barriers {
            let Some(edge) = free_edges.get(id.as_str()) else { continue };
            if !visited.insert(start) {
                continue;
            }
            let mut a = HashSet::new();
            let mut b = HashSet::new();
            let mut todo = vec![start];
            while let Some(i) = todo.pop() {
                for j in around(d.w, d.h, i) {
                    if barriers.get(&j) == Some(id) && visited.insert(j) {
                        todo.push(j);
                    }
                    if area[j] == NO_AREA {
                        continue;
                    }
                    let loc = &d.zone_loc[d.zone[j] as usize];
                    if loc == &edge.a {
                        a.insert(area[j]);
                    }
                    if loc == &edge.b {
                        b.insert(area[j]);
                    }
                }
            }
            for &from in &a {
                for &to in &b {
                    join(from, to);
                    if edge.one_way != Some(true) {
                        join(to, from);
                    }
                }
            }
        }
        // every location in more than one walking area must hold together, and those moves join
        let mut parts_of = BTreeMap::<i32, HashSet<usize>>::new();
        for (i, &part) in area.iter().enumerate().filter(|(_, part)| **part != NO_AREA) {
            parts_of.entry(d.zone[i]).or_default().insert(part);
        }
        for (z, parts) in parts_of {
            if parts.len() > 1 || zones.contains_key(&z) {
                let loc = &d.zone_loc[z as usize];
                let anchor = anchors.iter().find(|(_, id)| *id == loc).map(|(&i, _)| area[i]);
                move_zones.push((loc, anchor, parts));
            }
        }
    }
    for (loc, anchor, parts) in move_zones {
        let Some(start) = anchor.filter(|&i| i != NO_AREA) else {
            problems.push(format!("Zone {loc}, joined by moves, has no accessible anchor"));
            continue;
        };
        if parts.len() > 1 && (!parts.is_subset(&reachable(start, &forward)) || !parts.is_subset(&reachable(start, &backward))) {
            problems.push(format!("Landings in {loc} leave an unreachable or trapped walking area"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flowers::add_flower;
    use crate::tile_util::{map_obj, new_dim};
    use crate::tiles::Layer;
    use content::T;
    use pcore::types::{DimKind, DimPos, Edge, GateKind, ObjKind};

    fn room(id: &str, width: usize) -> Layer {
        let mut d = new_dim(id, id, DimKind::Interior, width, 1, width, 1, None);
        d.region.fill(0);
        d.zone.fill(0);
        d.zone_loc.push(id.into());
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        Layer {
            dim: d,
            barriers: IndexMap::new(),
            anchors: IndexMap::from([(0, id.into())]),
        }
    }

    fn door(layer: &mut Layer, x: usize, edge: &str, dest: &str, to_x: usize) {
        let mut o = map_obj(edge, ObjKind::Entrance, x, 0, "Passage");
        o.to = Some(DimPos {
            dim: dest.into(),
            x: to_x as f64,
            y: 0.0,
        });
        o.edge_id = Some(edge.into());
        layer.dim.objects.push(o);
    }

    #[test]
    fn one_way_landing_can_escape_through_another_map() {
        let mut cave = room("cave", 4);
        cave.dim.solid[1] = 1;
        cave.dim.ground[1] = T::WATER;
        add_flower(&mut cave.dim, 0);
        let mut hall = room("hall", 2);
        // The isolated landing at x=2 has no flower. Its one-way door reaches
        // a hall whose other end leads back to the original cave shore.
        door(&mut cave, 3, "out", "hall", 0);
        door(&mut hall, 1, "back", "cave", 0);
        let layers = Layers {
            sts: vec![],
            ins: vec![cave, hall],
        };
        let edge = |id: &str, a: &str, b: &str| Edge {
            id: id.into(),
            a: a.into(),
            b: b.into(),
            req: Req::None,
            gate: GateKind::Open,
            one_way: Some(true),
            lock: None,
        };
        let mut graph = LogicGraph {
            time_flows: true,
            start: "cave".into(),
            goal: "gem".into(),
            locs: vec![],
            checks: vec![],
            sources: vec![],
            edges: vec![edge("out", "cave", "hall"), edge("back", "hall", "cave")],
        };
        let check = |g: &LogicGraph| {
            let mut problems = Vec::new();
            check_routes(&layers, g, &Record::new(), &mut problems);
            problems
        };
        assert!(check(&graph).is_empty());
        graph.edges[1].req = Req::Has {
            item: "hookshot".into(),
            n: None,
        };
        assert!(!check(&graph).is_empty(), "escape cannot depend on finding a future item");
        graph.edges[1] = edge("back", "cave", "hall");
        assert!(!check(&graph).is_empty(), "the one-way exit cannot be used backwards");
        graph.edges.clear();
        assert!(!check(&graph).is_empty(), "an isolated landing with no escape must fail");
    }

    #[test]
    fn hops_list_every_registered_move_and_cross_zone_ones_are_found() {
        let mut layer = room("cave", 9);
        add_flower(&mut layer.dim, 6);
        layer.dim.zone[0] = 1;
        let hs = hops(&layer.dim, |_| false);
        assert!(hs.iter().any(|h| h.mv == MoveId::LaunchFlower && h.from == 6 && h.to == 2));
        assert!(hs.iter().any(|h| h.mv == MoveId::Hookshot && h.from == 1 && h.to == 6));
        assert!(!hs.iter().any(|h| h.mv == MoveId::Hookshot && h.from == 0), "out of range");
        assert!(!hs.iter().any(|h| crosses(&layer.dim, h)));
        layer.dim.zone[2] = 1;
        let across: Vec<_> = hs.iter().filter(|h| crosses(&layer.dim, h)).collect();
        assert!(!across.is_empty() && across.iter().all(|h| h.from == 2 || h.to == 2));
    }
}
