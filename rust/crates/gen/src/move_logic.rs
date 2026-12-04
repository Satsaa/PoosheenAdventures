//! Moves between logic locations. The logic is measured from the tiles: wherever a move of the
//! registry crosses from one location into another, the logic must already allow that step with
//! what the move needs, or it gets an edge that says so. A free move never may: it would walk past
//! a gate, so the anchor that allows it comes off the map.
use crate::logic::Blueprint;
use crate::reach::{gate_tiles, holds};
use crate::routes::{check_routes, crosses, hops};
use crate::tiles::Layers;
use crate::validate::{one_way_safe, required_table};
use content::MoveId;
use indexmap::IndexMap;
use pcore::record::Record;
use pcore::req::{eval_req, req_items, Caps};
use pcore::types::{Dimension, Edge, ItemDef, LocId, LogicGraph, Req, World};
use std::collections::HashSet;

/// What a player holding only what `req` asks for can use: the edges of `g` they may take.
pub(crate) struct Allowed<'a> {
    g: &'a LogicGraph,
    usable: Vec<bool>,
}

impl<'a> Allowed<'a> {
    pub fn new(g: &'a LogicGraph, items: &Record<ItemDef>, req: &Req) -> Self {
        let mut held: Vec<String> = Vec::new();
        req_items(req, &mut held);
        let caps = Caps {
            inv: held.into_iter().map(|it| (it, 1.0)).collect(),
            any_time: Some(g.time_flows),
            ..Default::default()
        };
        let usable = g.edges.iter().map(|e| e.lock.is_none() && eval_req(&e.req, &caps, items)).collect();
        Allowed { g, usable }
    }

    /// An edge goes from `a` to `b` directly.
    pub fn direct(&self, a: &str, b: &str) -> bool {
        self.g.edges.iter().zip(&self.usable).any(|(e, &ok)| ok && (e.a == a && e.b == b || e.one_way != Some(true) && e.a == b && e.b == a))
    }

    /// `b` can be reached from `a` along edges alone.
    pub fn path(&self, a: &str, b: &str) -> bool {
        let mut seen: HashSet<&str> = HashSet::from([a]);
        let mut todo = vec![a];
        while let Some(at) = todo.pop() {
            if at == b {
                return true;
            }
            for (e, &ok) in self.g.edges.iter().zip(&self.usable) {
                if !ok {
                    continue;
                }
                let next = if e.a == at {
                    Some(e.b.as_str())
                } else if e.b == at && e.one_way != Some(true) {
                    Some(e.a.as_str())
                } else {
                    None
                };
                if let Some(n) = next.filter(|n| seen.insert(n)) {
                    todo.push(n);
                }
            }
        }
        false
    }
}

/// One move from one logic location into another on one map, however many tiles allow it.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    pub dim: String,
    pub mv: MoveId,
    pub from: LocId,
    pub to: LocId,
    /// tiles it starts from and lands on, the first of them
    pub tiles: (usize, usize),
    pub count: usize,
    /// an edge of the logic takes this step with only what the move needs
    pub direct: bool,
    /// the logic gets there anyway with only what the move needs (perhaps the long way round)
    pub implied: bool,
    /// some edge joins the two locations behind a requirement the move does not meet
    pub gated: bool,
    /// the same move does not lead back
    pub one_way: bool,
}

/// Every crossing on `d` with geometry stopped only by `blocked`, grouped by move and locations.
pub(crate) fn crossings(d: &Dimension, blocked: impl Fn(usize) -> bool, g: &LogicGraph, items: &Record<ItemDef>) -> Vec<Crossing> {
    // (move, zone left, zone entered) -> (first origin and landing, landings)
    type Group = ((usize, usize), usize);
    let mut groups: IndexMap<(MoveId, i32, i32), Group> = IndexMap::new();
    for h in hops(d, blocked).iter().filter(|h| crosses(d, h)) {
        groups.entry((h.mv, d.zone[h.from], d.zone[h.to])).or_insert(((h.from, h.to), 0)).1 += 1;
    }
    let mut allowed: IndexMap<MoveId, Allowed> = IndexMap::new();
    let keys: Vec<_> = groups.keys().copied().collect();
    groups
        .iter()
        .map(|(&(mv, a, b), &(tiles, count))| {
            let rule = allowed.entry(mv).or_insert_with(|| Allowed::new(g, items, &mv.def().req()));
            let (from, to) = (d.zone_loc[a as usize].clone(), d.zone_loc[b as usize].clone());
            let gated = g.edges.iter().zip(&rule.usable).any(|(e, &ok)| !ok && (e.a == from && e.b == to || e.a == to && e.b == from));
            Crossing {
                dim: d.id.clone(),
                mv,
                tiles,
                count,
                direct: rule.direct(&from, &to),
                implied: rule.path(&from, &to),
                gated,
                one_way: !keys.contains(&(mv, b, a)),
                from,
                to,
            }
        })
        .collect()
}

/// The crossings a finished world offers in play (only its gates stop a move).
pub fn audit(w: &World) -> Vec<Crossing> {
    w.dims
        .iter()
        .flat_map(|d| {
            let gates = gate_tiles(d);
            crossings(d, |j| gates.contains(&j), &w.graph, &w.items)
        })
        .collect()
}

/// The logic edge a crossing by a move with a requirement becomes.
pub(crate) fn move_edge(c: &Crossing, two_way: bool) -> Edge {
    let mv = c.mv.def();
    Edge {
        id: format!("move.{}.{}.{}", c.mv.name(), c.from, c.to),
        a: c.from.clone(),
        b: c.to.clone(),
        req: mv.req(),
        gate: mv.gate(),
        one_way: (!two_way).then_some(true),
        lock: None,
    }
}

/// The one-way edges of `g` a player could be trapped behind (`validate::one_way_safe`).
fn unsafe_drops(g: &LogicGraph, items: &Record<ItemDef>) -> Vec<String> {
    if !g.edges.iter().any(|e| e.one_way == Some(true)) {
        return Vec::new();
    }
    let table = required_table(g, items);
    g.edges.iter().filter(|e| e.one_way == Some(true) && !one_way_safe(g, items, e, &table)).map(|e| e.id.clone()).collect()
}

/// Take an anchor that allows `c` off the map if nothing else depends on it: the route check
/// finds no more problems without it. A move with a requirement loses the anchor it lands on
/// first; a free move the one it starts from.
fn remove_anchor(g: &LogicGraph, items: &Record<ItemDef>, layers: &mut Layers, k: usize, c: &Crossing) -> bool {
    let mv = c.mv.def();
    let mut before = Vec::new();
    check_routes(layers, g, items, &mut before);
    let mut spots = [(mv.from, c.tiles.0), (mv.lands, c.tiles.1)];
    if mv.needs.is_some() {
        spots.reverse();
    }
    for (spot, tile) in spots {
        let d = layers.get_mut(k).0;
        let w = d.w;
        let Some(at) = d.objects.iter().position(|o| holds(o, spot) && o.y as usize * w + o.x as usize == tile) else { continue };
        let o = d.objects.remove(at);
        let mut after = Vec::new();
        check_routes(layers, g, items, &mut after);
        if after.len() <= before.len() {
            return true;
        }
        layers.get_mut(k).0.objects.insert(at, o);
    }
    false
}

/// Make the logic say what the moves on the finished maps allow (gates alone stop them). A crossing
/// between locations the logic already joins with what the move needs is fine. Otherwise a move
/// with a requirement becomes an edge with that requirement, one-way unless the move also leads
/// back, unless that edge could trap the player; then, and for a free move, the anchor that allows
/// it comes off the map, or the attempt has a problem. Returns the edges added to `g`. (Extra
/// edges only ever make the other lints easier; trapping behind a one-way edge is the exception.)
fn settle(g: &mut LogicGraph, items: &Record<ItemDef>, layers: &mut Layers, problems: &mut Vec<String>) -> Vec<Edge> {
    let first = g.edges.len();
    let mut trapped: Option<Vec<String>> = None;
    loop {
        let found = (0..layers.len()).find_map(|k| {
            let (d, barriers, _) = layers.get(k);
            crossings(d, |j| barriers.contains_key(&j), g, items).into_iter().find(|c| !c.implied).map(|c| (k, c))
        });
        let Some((k, c)) = found else { break };
        if c.mv.def().needs.is_some() {
            let before = trapped.get_or_insert_with(|| unsafe_drops(g, items)).clone();
            g.edges.push(move_edge(&c, !c.one_way));
            if unsafe_drops(g, items).iter().all(|id| before.contains(id)) {
                continue;
            }
            g.edges.pop();
        }
        if !remove_anchor(g, items, layers, k, &c) {
            problems.push(format!("{} from {} into {} in {} is not in the logic", c.mv.def().name, c.from, c.to, c.dim));
            break;
        }
    }
    g.edges.split_off(first)
}

/// `settle` on the blueprint's logic. Returns the ids of the edges added.
pub(crate) fn settle_moves(bp: &mut Blueprint, layers: &mut Layers, problems: &mut Vec<String>) -> Vec<String> {
    let added = settle(&mut bp.graph(), &bp.ctx.items, layers, problems);
    let ids = added.iter().map(|e| e.id.clone()).collect();
    bp.ctx.edges.extend(added);
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flowers::add_flower;
    use crate::tile_util::new_dim;
    use crate::tiles::Layer;
    use content::T;
    use pcore::types::{DimKind, GateKind};

    /// One row of a cavern: `a`/`b` floor of location a/b, upper case with a launch flower, `~` chasm.
    fn strip(spec: &str) -> Layers {
        let w = spec.len();
        let mut d = new_dim("cave", "Cave", DimKind::Underworld, w, 1, w, 1, None);
        d.region.fill(0);
        d.zone_loc = vec!["a".into(), "b".into()];
        let mut anchors = IndexMap::new();
        for (i, c) in spec.chars().enumerate() {
            if c == '~' {
                (d.ground[i], d.solid[i], d.zone[i]) = (T::CHASM, 1, -1);
                continue;
            }
            (d.ground[i], d.solid[i]) = (T::FLOATSTONE, 0);
            d.zone[i] = i32::from(c.eq_ignore_ascii_case(&'b'));
            if c.is_ascii_uppercase() {
                add_flower(&mut d, i);
            }
            let loc = c.to_ascii_lowercase().to_string();
            if !anchors.values().any(|l| *l == loc) {
                anchors.insert(i, loc);
            }
        }
        Layers { sts: vec![], ins: vec![Layer { dim: d, barriers: IndexMap::new(), anchors }] }
    }

    fn edge(id: &str, a: &str, b: &str, req: Req, one_way: bool) -> Edge {
        Edge { id: id.into(), a: a.into(), b: b.into(), req, gate: GateKind::Open, one_way: one_way.then_some(true), lock: None }
    }

    fn graph(edges: Vec<Edge>) -> LogicGraph {
        LogicGraph { time_flows: true, start: "a".into(), goal: "gem".into(), locs: vec![], edges, checks: vec![], sources: vec![] }
    }

    fn run(layers: &mut Layers, g: &mut LogicGraph) -> (Vec<Edge>, Vec<String>) {
        let mut problems = Vec::new();
        let added = settle(g, &Record::new(), layers, &mut problems);
        (added, problems)
    }

    fn flowers(layers: &Layers) -> usize {
        layers.ins[0].dim.objects.iter().filter(|o| o.is_launch_flower()).count()
    }

    fn bow() -> Req {
        pcore::req::has("bow", None)
    }

    #[test]
    fn a_hookshot_crossing_becomes_a_one_way_edge_when_the_player_can_get_back() {
        let mut layers = strip("aaaaaa~~bbBb");
        let mut g = graph(vec![edge("back", "b", "a", Req::None, true)]);
        let found = crossings(&layers.ins[0].dim, |_| false, &g, &Record::new());
        assert_eq!(found.len(), 1);
        let c = &found[0];
        assert_eq!((c.mv, c.from.as_str(), c.to.as_str(), c.tiles), (MoveId::Hookshot, "a", "b", (5, 10)));
        assert!(!c.direct && !c.implied && c.one_way && !c.gated);
        let (added, problems) = run(&mut layers, &mut g);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(added.len(), 1);
        let e = &added[0];
        assert_eq!((e.a.as_str(), e.b.as_str(), e.one_way, e.gate), ("a", "b", Some(true), GateKind::Chasm));
        assert_eq!(e.req, MoveId::Hookshot.def().req());
        assert_eq!(g.edges.len(), 1, "the edges added are handed back");
        g.edges.extend(added);
        assert!(crossings(&layers.ins[0].dim, |_| false, &g, &Record::new()).iter().all(|c| c.implied && c.direct));
        // a gate on the line stops it, and then there is nothing to add
        let mut layers = strip("aaaaaa~~bbBb");
        layers.ins[0].barriers.insert(7, "x".into());
        let (added, _) = run(&mut layers, &mut graph(vec![]));
        assert!(added.is_empty());
    }

    #[test]
    fn a_hookshot_that_leads_back_too_becomes_a_two_way_edge() {
        let mut layers = strip("aaaAaa~~bbBb");
        let (added, problems) = run(&mut layers, &mut graph(vec![edge("gate", "a", "b", bow(), false)]));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].one_way, None);
        assert_eq!(flowers(&layers), 2);
    }

    #[test]
    fn a_crossing_the_logic_already_allows_changes_nothing() {
        let mut layers = strip("aaaaaa~~bbBb");
        let mut g = graph(vec![edge("walk", "a", "b", Req::None, false)]);
        let (added, problems) = run(&mut layers, &mut g);
        assert!(added.is_empty() && problems.is_empty());
        // ... also the long way round, with what the move needs
        let mut g = graph(vec![edge("1", "a", "c", pcore::req::has("hookshot", None), false), edge("2", "c", "b", Req::None, true)]);
        let (added, problems) = run(&mut layers, &mut g);
        assert!(added.is_empty() && problems.is_empty());
    }

    #[test]
    fn a_trapping_edge_loses_its_optional_anchor_or_is_a_problem() {
        // no way back from b: the edge would trap the player, and the flower is optional
        let mut layers = strip("aaaaaa~~bbBb");
        let (added, problems) = run(&mut layers, &mut graph(vec![edge("gate", "a", "b", bow(), false)]));
        assert!(added.is_empty() && problems.is_empty(), "{problems:?}");
        assert_eq!(flowers(&layers), 0);
        // here that flower is the only way back from the far flower's islet
        let mut layers = strip("aaaaaa~~bbBb~B");
        let mut problems = Vec::new();
        check_routes(&layers, &graph(vec![]), &Record::new(), &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        let (added, problems) = run(&mut layers, &mut graph(vec![edge("gate", "a", "b", bow(), false)]));
        assert!(added.is_empty());
        assert_eq!(problems, ["Hookshot from a into b in cave is not in the logic"]);
        assert_eq!(flowers(&layers), 2);
    }

    #[test]
    fn a_free_move_into_another_location_loses_its_flower() {
        let mut layers = strip("aaaaaA~~bbbb");
        let found = crossings(&layers.ins[0].dim, |_| false, &graph(vec![]), &Record::new());
        assert!(found.iter().any(|c| c.mv == MoveId::LaunchFlower && c.from == "a" && c.to == "b"));
        let (added, problems) = run(&mut layers, &mut graph(vec![edge("gate", "a", "b", bow(), false)]));
        assert!(added.is_empty() && problems.is_empty(), "{problems:?}");
        assert_eq!(flowers(&layers), 0);
    }

    #[test]
    fn allowed_edges_follow_the_requirement_and_one_way_direction() {
        let g = graph(vec![edge("1", "a", "b", bow(), true), edge("2", "b", "c", Req::None, false)]);
        let free = Allowed::new(&g, &Record::new(), &Req::None);
        assert!(!free.direct("a", "b") && !free.path("a", "c") && free.path("c", "b"));
        let armed = Allowed::new(&g, &Record::new(), &bow());
        assert!(armed.direct("a", "b") && !armed.direct("b", "a") && armed.path("a", "c") && !armed.path("c", "a"));
    }
}
