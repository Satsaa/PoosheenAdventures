//! Port of `demo/src/gen/logic.ts`, part 3: `addLoops` and `finishTree`.


use content::ItemId;
use pcore::types::PlaceStyle;
use indexmap::{IndexMap, IndexSet};
use std::collections::{HashMap, HashSet};
use content::{gate, is_passage};
use pcore::req::{any, has, NONE};
use pcore::rng::Rng;
use pcore::solver::{solve, SolveOpts};
use pcore::types::{DimKind, GateKind, HEdge, HKind, ItemKey, Loc, Req};

use crate::blueprint::{Ctx, DoorBP, EdgeExtra, Feature, HId, OpeningBP, RegionId};
use crate::logic::graph_of;
use crate::regions::{local_source, tunnel};
use crate::validate::{one_way_safe, required_table};

/// Cycles: shortcuts, one-way ledges, extra stairs between stacked worlds. Each is kept only if
/// still valid. `locs` are the graph's zones; the caves a tunnel digs are added to them.
pub fn add_loops(ctx: &mut Ctx, rng: &mut Rng, locs: &mut Vec<Loc>, over: usize) {
    let s = ctx.settings.clone();
    let tools = |ctx: &Ctx, r: RegionId, q: RegionId| -> Vec<ItemKey> {
        let (nr, nq) = (ctx.node(ctx.region(r).hnode), ctx.node(ctx.region(q).hnode));
        let late = if nr.meta.tier.unwrap_or(0) >= nq.meta.tier.unwrap_or(0) { nr } else { nq };
        late.entry_caps.iter().filter(|c| gate(c).is_some() && (*c != ItemId::Sundial || s.time_doors)).cloned().collect()
    };
    for si in 0..ctx.stacks.len() {
        let by_id: HashMap<String, usize> = ctx.stacks[si].regions.iter().map(|r| (r.id.clone(), r.idx)).collect();
        let rid = |i: usize| RegionId { stack: si, idx: i };
        for (ia, ib) in ctx.stacks[si].unused.clone().unwrap_or_default() {
            if !rng.chance(s.shortcuts) {
                continue;
            }
            let mut a = rid(by_id[&ia]);
            let mut b = rid(by_id[&ib]);
            let sh = ctx.stacks[si].hnode;
            if ctx.region(a).elev != ctx.region(b).elev && s.ledges {
                if ctx.region(a).elev < ctx.region(b).elev {
                    std::mem::swap(&mut a, &mut b);
                }
                // proposed now, judged below once every other loop exists
                let (aid, bid) = (ctx.region(a).id.clone(), ctx.region(b).id.clone());
                let e = ctx.edge(&aid, &bid, NONE, GateKind::Ledge, EdgeExtra { one_way: Some(true), ..Default::default() });
                ctx.stacks[si].openings.push(OpeningBP { edge_id: e.id, a: a.idx, b: b.idx, gate: GateKind::Ledge, req: NONE, label: "Ledge (one-way drop)".into(), one_way: Some(true), optional: Some(true) });
                ctx.node_mut(sh).edges.push(HEdge { a: aid, b: bid, req: NONE, gate: GateKind::Ledge, one_way: Some(true) });
            } else {
                let pool = tools(ctx, a, b);
                if pool.is_empty() {
                    continue;
                }
                let g = gate(rng.pick(&pool)).unwrap();
                let (aid, bid) = (ctx.region(a).id.clone(), ctx.region(b).id.clone());
                let dug = s.tunnels > 0.0 && ctx.stacks[si].kind != DimKind::Sky && !ctx.region(a).barren && !ctx.region(b).barren;
                // a dark passage is a tunnel or nothing (see `GateKindDef::passage`)
                let passage = is_passage(g.gate);
                if passage && !dug {
                    continue;
                }
                if dug && (passage || rng.chance(s.tunnels)) {
                    // the shortcut is a cave under the border
                    tunnel(ctx, rng, a, b, g);
                    // its rooms are zones of the graph too, or nothing could be reached through them
                    add_new_locs(ctx, locs);
                    ctx.node_mut(sh).edges.push(HEdge { a: aid, b: bid, req: g.req.clone(), gate: g.gate, one_way: None });
                    if let Some(sp) = &g.spends {
                        local_source(ctx, a, sp);
                        local_source(ctx, b, sp);
                    }
                    continue;
                }
                let e = ctx.edge(&aid, &bid, g.req.clone(), g.gate, EdgeExtra::default());
                ctx.stacks[si].openings.push(OpeningBP { edge_id: e.id, a: a.idx, b: b.idx, gate: g.gate, req: g.req.clone(), label: format!("{} (shortcut)", g.label), one_way: None, optional: Some(true) });
                ctx.node_mut(sh).edges.push(HEdge { a: aid, b: bid, req: g.req.clone(), gate: g.gate, one_way: None });
                if let Some(sp) = &g.spends {
                    local_source(ctx, a, sp);
                    local_source(ctx, b, sp);
                }
            }
        }
        // extra stairs: every other region of a stacked world also connects to whatever is above/below it
        if si == over {
            continue;
        }
        let entry = ctx.stacks[si].entry;
        // An island is reached over the sea: stairs may only climb back to the landmass the stacked
        // world is entered from, or its caves would be a dry way between the island and the mainland.
        let landmass = |ctx: &Ctx, r: RegionId| (ctx.node(ctx.region(r).hnode).meta.island == Some(true)).then_some(r.idx);
        let entry_id = ctx.region(rid(entry)).id.clone();
        let source = ctx.edges.iter().find(|e| e.gate == GateKind::Portal && e.b == entry_id).and_then(|e| {
            ctx.stacks[over].regions.iter().position(|r| r.id == e.a).map(|idx| RegionId { stack: over, idx })
        });
        let home = source.map(|r| landmass(ctx, r));
        for idx in 0..ctx.stacks[si].regions.len() {
            if idx == entry {
                continue;
            }
            let r = rid(idx);
            if !rng.chance(s.extra_stairs) {
                continue;
            }
            let screen = *rng.pick(&ctx.stacks[si].part.regions[idx]);
            let c = ctx.stacks[over].part.cell[screen];
            if c < 0 || ctx.stacks[over].regions[c as usize].barren {
                continue; // nothing above but the sea
            }
            let top = RegionId { stack: over, idx: c as usize };
            if home.is_some_and(|h| h != landmass(ctx, top)) {
                continue; // another landmass, across the sea
            }
            let (tid, rid_) = (ctx.region(top).id.clone(), ctx.region(r).id.clone());
            let e = ctx.edge(&tid, &rid_, NONE, GateKind::Portal, EdgeExtra::default());
            let down = ctx.stacks[si].stack < 0;
            let (style, label) = if down { (PlaceStyle::StairsDown, "Stairs to the Underworld (shortcut)") } else { (PlaceStyle::Beanstalk, "Beanstalk (shortcut)") };
            ctx.region_mut(top).feats.push(Feature::Vertical { edge_id: e.id, style, label: label.into(), req: NONE, other: r, optional: Some(true) });
        }
    }
    // dungeon shortcuts only join rooms on the same side of every locked door, so key logic should
    // be untouched; one solve confirms it, and if it ever disagrees they are all taken back
    let mut added: Vec<(usize, String)> = Vec::new();
    for d in 0..ctx.interiors.len() {
        for (a, b) in ctx.interiors[d].loops.clone().unwrap_or_default() {
            if !rng.chance(s.dungeon_loops) {
                continue;
            }
            let (la, lb) = (ctx.interiors[d].rooms[a].loc.clone(), ctx.interiors[d].rooms[b].loc.clone());
            let e = ctx.edge(&la, &lb, NONE, GateKind::Open, EdgeExtra::default());
            ctx.interiors[d].doors.push(DoorBP { edge_id: e.id.clone(), a, b, gate: GateKind::Open, req: NONE, label: "Open doorway (loop)".into() });
            added.push((d, e.id));
        }
    }
    if !added.is_empty() {
        let sol = solve(&graph_of(ctx, locs), &ctx.items, &SolveOpts::default());
        if !sol.ok || !sol.unreached_checks.is_empty() {
            let ids: HashSet<String> = added.iter().map(|x| x.1.clone()).collect();
            ctx.edges.retain(|e| !ids.contains(&e.id));
            for (d, _) in &added {
                ctx.interiors[*d].doors.retain(|x| !ids.contains(&x.edge_id));
            }
        }
    }
    // More routes mean fewer items are unavoidable at the top of a ledge, so re-check every drop now.
    let mut again = true;
    while again {
        again = false;
        let drops: Vec<_> = ctx.edges.iter().filter(|x| x.one_way == Some(true)).cloned().collect();
        let table = if drops.is_empty() { IndexMap::new() } else { required_table(&graph_of(ctx, locs), &ctx.items) };
        for e in drops {
            // (the graph shares `ctx.edges`: a drop taken out is gone for the next one judged)
            if one_way_safe(&graph_of(ctx, locs), &ctx.items, &e, &table) {
                continue;
            }
            let at = ctx.edges.iter().position(|x| x.id == e.id).unwrap();
            ctx.edges.remove(at);
            for st in 0..ctx.stacks.len() {
                ctx.stacks[st].openings.retain(|o| o.edge_id != e.id);
                let sh = ctx.stacks[st].hnode;
                ctx.node_mut(sh).edges.retain(|h| !(h.one_way == Some(true) && h.a == e.a && h.b == e.b));
            }
            again = true;
        }
    }
}

/// Append the zones made since `locs` was taken from `ctx.locs` (placed later, by the tile pass).
pub(crate) fn add_new_locs(ctx: &Ctx, locs: &mut Vec<Loc>) {
    let have: HashSet<&str> = locs.iter().map(|l| l.id.as_str()).collect();
    let new: Vec<Loc> = ctx.locs.iter().filter(|(id, _)| !have.contains(id.as_str())).map(|(id, l)| Loc { id: id.clone(), name: l.name.clone(), hnode: l.hnode.clone(), dim: l.dim.clone(), x: 0.0, y: 0.0 }).collect();
    locs.extend(new);
}

/// Report upward, after loops exist: what each node provides is the union of its children's,
/// and `needs` is recomputed as "any of the ways in", so extra stairs and shortcuts show up.
pub fn finish_tree(n: HId, ctx: &mut Ctx) -> Vec<ItemKey> {
    let mut own: IndexSet<ItemKey> = ctx.node(n).provides.iter().cloned().collect();
    for l in &ctx.node(n).locs {
        for c in &ctx.checks {
            if &c.loc == l {
                own.insert(c.item.clone());
            }
        }
    }
    for c in ctx.node(n).children.clone() {
        for it in finish_tree(c, ctx) {
            own.insert(it);
        }
    }
    let provides: Vec<ItemKey> = own.iter().cloned().collect();
    ctx.node_mut(n).provides = provides.clone();
    let caps: IndexSet<ItemKey> = ctx.node(n).entry_caps.iter().cloned().collect();
    ctx.node_mut(n).entry_caps = caps.iter().cloned().collect();
    let mut inside: HashSet<String> = HashSet::new();
    fn collect(ctx: &Ctx, m: HId, inside: &mut HashSet<String>) {
        for l in &ctx.node(m).locs {
            inside.insert(l.clone());
        }
        for &c in &ctx.node(m).children {
            collect(ctx, c, inside);
        }
    }
    collect(ctx, n, &mut inside);
    if inside.contains(&ctx.start) {
        ctx.node_mut(n).needs = NONE; // you begin here: nothing is needed to get in
    } else if !inside.is_empty() && ctx.node(n).kind != HKind::Game {
        let ways: Vec<Req> = ctx
            .edges
            .iter()
            .filter(|e| (inside.contains(&e.b) && !inside.contains(&e.a)) || (inside.contains(&e.a) && !inside.contains(&e.b) && e.one_way != Some(true)))
            .map(|e| match &e.lock {
                Some(l) => has(format!("key:{l}"), None),
                None => e.req.clone(),
            })
            .collect();
        if !ways.is_empty() {
            // (unique by JSON text: every requirement of one kind is built with the same key order,
            // so equal text is equal value)
            let mut uniq: Vec<Req> = Vec::new();
            for w in ways {
                if !uniq.contains(&w) {
                    uniq.push(w);
                }
            }
            ctx.node_mut(n).needs = any(uniq);
        }
    }
    provides
}
