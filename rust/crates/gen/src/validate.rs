//! Port of `demo/src/gen/validate.ts`.
//! Lints: every promise the generator makes is re-checked on the finished graph.


use content::ItemId;
use indexmap::{IndexMap, IndexSet};
use std::collections::{HashMap, HashSet};
use pcore::record::Record;
use pcore::req::{eval_req, req_items, Caps};
use pcore::solver::{solve, SolveOpts};
use pcore::types::{Edge, HKind, HNode, ItemDef, ItemKey, Lint, LocId, LogicGraph, Npc, Req, Solution};

type Items = Record<ItemDef>;

/// For every item a requirement mentions: the zones still reachable in a world without it.
/// One solve per item answers "what must a player own to stand in zone Z" for every zone at once.
pub fn required_table(g: &LogicGraph, items: &Items) -> IndexMap<ItemKey, Record<usize>> {
    let mut mentioned: IndexSet<ItemKey> = IndexSet::new();
    for e in &g.edges {
        req_items(&e.req, &mut mentioned);
        if let Some(l) = &e.lock {
            mentioned.insert(format!("key:{l}"));
        }
    }
    for c in &g.checks {
        req_items(&c.req, &mut mentioned);
    }
    for s in &g.sources {
        req_items(&s.req, &mut mentioned);
    }
    let snapshot: Vec<ItemKey> = mentioned.iter().cloned().collect();
    for it in snapshot {
        if let Some(def) = items.get(&it) {
            if let Some(c) = &def.container {
                mentioned.insert(c.clone());
            }
            for u in def.upgrades.iter().flatten() {
                mentioned.insert(u.item.clone());
            }
        }
    }
    let mut table = IndexMap::new();
    for it in mentioned.iter() {
        let without = HashSet::from([it.clone()]);
        table.insert(it.clone(), solve(g, items, &SolveOpts { without: Some(&without), ..Default::default() }).loc_sphere);
    }
    table
}

/// A one-way edge is safe if a player holding only what is unavoidable at its top can still get
/// back to the start (or finish the game) from its bottom. More inventory never hurts. One with a
/// free one-way edge straight back (a grotto's hole and its pedestal) is a round trip that always
/// brings the player back where they were, so it is safe.
pub fn one_way_safe(g: &LogicGraph, items: &Items, e: &Edge, table: &IndexMap<ItemKey, Record<usize>>) -> bool {
    if g.edges.iter().any(|y| y.one_way == Some(true) && y.a == e.b && y.b == e.a && matches!(y.req, Req::None) && y.lock.is_none()) {
        return true;
    }
    let mut must: IndexSet<ItemKey> = IndexSet::new();
    for (it, reach) in table.iter() {
        if reach.get(&e.a).is_none() {
            must.insert(it.clone());
        }
    }
    let mut ri = Vec::new();
    req_items(&e.req, &mut ri);
    for it in ri {
        must.insert(it);
    }
    let inv: Vec<(ItemKey, f64)> = must.iter().map(|it| (it.clone(), g.checks.iter().filter(|c| &c.item == it).count() as f64)).collect();
    let skip: HashSet<String> = g.checks.iter().filter(|c| must.contains(&c.item)).map(|c| c.id.clone()).collect();
    let s = solve(g, items, &SolveOpts { start: Some(e.b.clone()), inv: Some(inv), skip_checks: Some(&skip), ..Default::default() });
    s.loc_sphere.get(&g.start).is_some() || s.ok
}

fn uses_of(req: &Req, out: &mut Vec<ItemKey>) {
    match req {
        Req::Use { item, .. } => out.push(item.clone()),
        Req::All { of } | Req::Any { of } => of.iter().for_each(|r| uses_of(r, out)),
        _ => {}
    }
}
fn uses(req: &Req) -> Vec<ItemKey> {
    let mut out = Vec::new();
    uses_of(req, &mut out);
    out
}

/// `sp.inv` etc. as the solver's `Caps`
fn caps_of(inv: &Record<f64>, renewable: &[ItemKey], any_time: bool) -> Caps {
    Caps { inv: inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(), renewable: renewable.iter().cloned().collect(), any_time: Some(any_time) }
}

/// `s.replace(/\.f\d+$/, '')`
fn strip_floor(s: &str) -> &str {
    if let Some(i) = s.rfind(".f") {
        let tail = &s[i + 2..];
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            return &s[..i];
        }
    }
    s
}

pub fn run_lints(g: &LogicGraph, items: &Items, sol: &Solution, npcs: &[Npc], tree: &HNode, dim_kind: &dyn Fn(&str) -> String) -> Vec<Lint> {
    let mut lints: Vec<Lint> = Vec::new();
    let mut add = |id: &str, label: &str, bad: Vec<String>, good: String| {
        let detail = if bad.is_empty() {
            good
        } else {
            let more = if bad.len() > 4 { format!(" (+{})", bad.len() - 4) } else { String::new() };
            bad[..bad.len().min(4)].join("; ") + &more
        };
        lints.push(Lint { id: id.into(), label: label.into(), ok: bad.is_empty(), detail, warn: None });
    };
    let loc_name: HashMap<LocId, String> = g.locs.iter().map(|l| (l.id.clone(), l.name.clone())).collect();
    let name_of = |id: &str| loc_name.get(id).cloned().unwrap_or_else(|| "undefined".into());
    // (floors of one building count as one place: its entrance hall refills whatever it makes you spend)
    let mut loc_dim: HashMap<LocId, String> = g.locs.iter().map(|l| (l.id.clone(), strip_floor(&l.dim).to_owned())).collect();
    fn dungeon_locations(node: &HNode, groups: &mut HashMap<LocId, String>) {
        if node.meta.place_kind.as_deref() == Some("dungeon") {
            for room in &node.children {
                for loc in &room.locs { groups.insert(loc.clone(), node.id.clone()); }
            }
        } else {
            for child in &node.children { dungeon_locations(child, groups); }
        }
    }
    dungeon_locations(tree, &mut loc_dim);
    let sphere = |id: &str| sol.loc_sphere.get(id).map(|&s| s as f64);

    add("solvable", "Goal reachable from the start", if sol.ok { vec![] } else { vec!["goal item never collected".into()] }, format!("{} spheres", sol.spheres.len()));
    add(
        "complete",
        "Every chest, NPC reward and shop item is obtainable",
        sol.unreached_checks.iter().map(|c| g.checks.iter().find(|k| &k.id == c).unwrap().label.clone()).collect(),
        format!("{} checks", g.checks.len()),
    );
    add("zones", "Every zone is reachable", g.locs.iter().filter(|l| sphere(&l.id).is_none()).map(|l| l.name.clone()).collect(), format!("{} zones", g.locs.len()));

    // slots: a zone with one way in and nothing in it is a dead end that only annoys
    let leaves = crate::slots::final_leaves(g, tree).len();
    add("slots", "Every dead end holds something", crate::slots::final_dead_ends(g, npcs, tree).iter().map(|z| name_of(z)).collect(), format!("{leaves} dead ends"));

    let one_way: Vec<&Edge> = g.edges.iter().filter(|e| e.one_way == Some(true)).collect();
    let table = if one_way.is_empty() { IndexMap::new() } else { required_table(g, items) };
    add(
        "softlock",
        "One-way drops never trap the player",
        one_way.iter().filter(|e| !one_way_safe(g, items, e, &table)).map(|e| format!("{} → {}", name_of(&e.a), name_of(&e.b))).collect(),
        format!("{} one-way edges", one_way.len()),
    );

    // consumables: a free-standing source nearby for everything a gate spends
    let mut bad: Vec<String> = Vec::new();
    let mut spends = 0;
    for e in &g.edges {
        for it in uses(&e.req) {
            if it == ItemId::Rupees {
                continue;
            }
            spends += 1;
            let near = if sphere(&e.a).unwrap_or(99.0) <= sphere(&e.b).unwrap_or(99.0) { &e.a } else { &e.b };
            let interior = dim_kind(near) == "interior";
            let ok = g.sources.iter().any(|s| {
                s.gives == it
                    && !uses(&s.req).contains(&it)
                    && matches!(s.req, Req::None)
                    && if interior { loc_dim.get(&s.loc) == loc_dim.get(near) && sphere(&s.loc).unwrap_or(99.0) <= sphere(near).unwrap_or(99.0) } else { &s.loc == near }
            });
            if !ok {
                bad.push(format!("{} at {}", items.get(&it).unwrap().name, name_of(near)));
            }
        }
    }
    add("replenish", "Each ammo gate has a free refill on its near side", bad, format!("{spends} ammo gates"));

    // shops and other paid refills must be payable with the best wallet the world offers
    let last = sol.spheres.last();
    let empty = Record::new();
    let end_caps = caps_of(last.map_or(&empty, |l| &l.inv), last.map_or(&[], |l| &l.renewable), g.time_flows);
    add(
        "sources",
        "Every refill and shop shelf can actually be used",
        g.sources.iter().filter(|s| !eval_req(&s.req, &end_caps, items)).map(|s| s.label.clone()).collect(),
        format!("{} sources", g.sources.len()),
    );

    // small keys: worst-case logic passed (implied by solvable); also report the raw counts
    let scopes: IndexSet<String> = g.edges.iter().filter_map(|e| e.lock.clone()).collect();
    add(
        "keys",
        "Small keys cannot be wasted (worst-case order)",
        scopes
            .iter()
            .filter(|s| {
                let key = format!("key:{s}");
                g.checks.iter().filter(|c| c.item == key).count() < g.edges.iter().filter(|e| e.lock.as_ref() == Some(*s)).count()
            })
            .map(|s| format!("too few keys in {s}"))
            .collect(),
        format!("{} locked doors", g.edges.iter().filter(|e| e.lock.is_some()).count()),
    );

    // NPC stages: when a stage activates, the player can already walk there
    let mut npc_bad: Vec<String> = Vec::new();
    let mut stages = 0;
    let sphere_caps: Vec<Caps> = sol.spheres.iter().map(|sp| caps_of(&sp.inv, &sp.renewable, g.time_flows)).collect();
    for n in npcs {
        for (i, st) in n.stages.iter().enumerate() {
            stages += 1;
            if i == 0 || st.loc == n.stages[i - 1].loc {
                continue; // where an NPC starts is free; only MOVES can strand the player (staying put is no move)
            }
            let k = sphere_caps.iter().position(|c| eval_req(&st.when, c, items)).map_or(-1.0, |k| k as f64);
            let none = matches!(st.when, Req::None);
            let first = if none { -1.0 } else { k };
            if k < 0.0 && !none {
                npc_bad.push(format!("{}: stage never activates", n.name));
            } else if sphere(&st.loc).unwrap_or(99.0) > first + 1.0 {
                npc_bad.push(format!("{} moves to {} before it is reachable", n.name, name_of(&st.loc)));
            }
        }
    }
    add("npc", "NPCs never move somewhere the player cannot follow", npc_bad, format!("{stages} NPC stages"));

    // hierarchy: the caps a parent promised a child are obtainable without entering the child
    let mut cap_bad: Vec<String> = Vec::new();
    let mut nodes = 0;
    let item_name = |m: &ItemKey| items.get(m).map_or_else(|| m.clone(), |d| d.name.clone());
    fn collect(m: &HNode, inside: &mut HashSet<LocId>) {
        for l in &m.locs {
            inside.insert(l.clone());
        }
        for c in &m.children {
            collect(c, inside);
        }
    }
    let mut stack: Vec<&HNode> = vec![tree];
    // (the TS walks recursively, depth first, children in order: the same order as this stack)
    while let Some(n) = stack.pop() {
        if !n.locs.is_empty() && !n.entry_caps.is_empty() && n.kind != HKind::Game {
            nodes += 1;
            let mut inside = HashSet::new();
            collect(n, &mut inside);
            if !inside.contains(&g.start) {
                let s = solve(g, items, &SolveOpts { blocked: Some(&inside), ..Default::default() });
                let got: IndexSet<&ItemKey> = s.spheres.iter().flat_map(|sp| sp.collected.iter().map(|c| &c.item)).collect();
                let miss: Vec<&ItemKey> = n.entry_caps.iter().filter(|c| !got.contains(c)).collect();
                if !miss.is_empty() {
                    cap_bad.push(format!("{} was promised {}", n.name, miss.iter().map(|m| item_name(m)).collect::<Vec<_>>().join(", ")));
                }
            }
        }
        let rooms: Vec<&HNode> = n.children.iter().filter(|c| c.kind == HKind::Room).collect();
        if n.kind == HKind::Place && rooms.len() > 1 {
            // rooms are checked inside their own dungeon: given what the dungeon was promised, is each
            // room's promise obtainable without entering that room? (a small local solve per room)
            let locs: IndexSet<&LocId> = rooms.iter().flat_map(|r| r.locs.iter()).collect();
            let sub = LogicGraph {
                time_flows: g.time_flows,
                start: rooms[0].locs[0].clone(),
                goal: String::new(),
                locs: g.locs.iter().filter(|l| locs.contains(&l.id)).cloned().collect(),
                edges: g.edges.iter().filter(|e| locs.contains(&e.a) && locs.contains(&e.b)).cloned().collect(),
                checks: g.checks.iter().filter(|c| locs.contains(&c.loc)).cloned().collect(),
                sources: g.sources.iter().filter(|x| locs.contains(&x.loc)).cloned().collect(),
            };
            let inv: Vec<(ItemKey, f64)> = n.entry_caps.iter().map(|c| (c.clone(), 99.0)).collect();
            for r in &rooms[1..] {
                if r.entry_caps.is_empty() {
                    continue;
                }
                nodes += 1;
                let blocked: HashSet<LocId> = r.locs.iter().cloned().collect();
                let s = solve(&sub, items, &SolveOpts { blocked: Some(&blocked), inv: Some(inv.clone()), ..Default::default() });
                let got: IndexSet<&ItemKey> = n.entry_caps.iter().chain(s.spheres.iter().flat_map(|sp| sp.collected.iter().map(|c| &c.item))).collect();
                let miss: Vec<&ItemKey> = r.entry_caps.iter().filter(|c| !got.contains(c)).collect();
                if !miss.is_empty() {
                    cap_bad.push(format!("{}, {} was promised {}", n.name, r.name, miss.iter().map(|m| item_name(m)).collect::<Vec<_>>().join(", ")));
                }
            }
            continue;
        }
        stack.extend(n.children.iter().rev());
    }
    add("briefs", "Items promised on entry are obtainable outside the node", cap_bad, format!("{nodes} briefs"));
    lints
}
