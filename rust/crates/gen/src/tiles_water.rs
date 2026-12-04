//! Port of `demo/src/gen/tiles.ts`, part 2: rivers and seas become logic once they are painted, and
//! the one-way drops that more routes make unsafe get a way back up.

use content::ItemId;
use pcore::types::BiomeId;
use indexmap::IndexSet;
use std::collections::{HashMap, HashSet};
use content::{CAVE_RIVER_NAMES, FERRY_NAMES, LAKE_NAMES, RIVER_NAMES};

use pcore::req::{any, has, use_, NONE};
use pcore::types::{CheckKind, DimPos, Dir, Edge, GateKind, HEdge, HKind, HMeta, Loc, LocId, Npc, NpcStage, ObjKind, RegionInfo};

use crate::blueprint::{hnode, EdgeExtra, HId};
use crate::logic::Blueprint;
use crate::spatial::FILL;
use crate::stack_base::{map_obj, Holds, ST};
use crate::tiles::Layers;
use crate::validate::{one_way_safe, required_table};

/// `bp.tree.children.find((c) => c.id === id)!`
fn world_of(bp: &Blueprint, id: &str) -> HId {
    let ctx = &bp.ctx;
    *ctx.node(bp.tree).children.iter().find(|&&c| ctx.node(c).id == id).expect("no world node for this map")
}

/// `{ id, name, hnode: id, dim, x, y }`
fn zone_loc(id: &str, name: &str, dim: &str, x: f64, y: f64) -> Loc {
    Loc { id: id.into(), name: name.into(), hnode: id.into(), dim: dim.into(), x, y }
}

/// The zone of a stretch of river or lake.
fn seg_loc(dim_id: &str, sg: &crate::stack_base::Seg) -> LocId {
    format!("{dim_id}.rv{}.{}", sg.river, sg.seg)
}

/// The islands in lakes become places once the water has (`add_rivers` leaves them out of the
/// lakes' shores): each is joined to every lake it has a level bank on by a swim, as any shore is. An
/// island is a dead end of the world's lock graph like any other: a slot, its reward the one its cost
/// earns (`slots::Cost::treasure`), and a clump of its region's rim growth on its tips. One with no
/// level bank on a lake the logic has (a lake nobody gets into from the land) is closed again, as rim.
pub(crate) fn add_islets(bp: &mut Blueprint, st: &mut ST) -> IndexSet<String> {
    use crate::slots::{Cost, Slot, SlotFill};
    use content::waters::LAKE_ISLANDS;
    let mut made: IndexSet<String> = IndexSet::new();
    let (w, n) = (st.w, st.dim.ground.len());
    let dim_id = st.dim.id.clone();
    let world = world_of(bp, &dim_id);
    let near = |i: usize| [i.checked_sub(1).filter(|_| !i.is_multiple_of(w)), (i % w + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten();
    for it in st.islets.clone() {
        let open = |st: &ST, i: usize| st.dim.solid[i] == 0 && !st.barriers.contains_key(&i) && st.dim.zone[i] >= 0 && st.dim.zone_loc[st.dim.zone[i] as usize] == it.loc;
        // a bank level with a lake that is a zone of the logic, and that lake
        let lake_at = |st: &ST, j: usize| {
            let g = st.river[j];
            (g > 0 && st.dim.zone[j] >= 0).then(|| seg_loc(&dim_id, &st.segs[g as usize - 1])).filter(|id| &st.dim.zone_loc[st.dim.zone[j] as usize] == id)
        };
        let bank = |st: &ST, i: usize| near(i).find_map(|j| lake_at(st, j).filter(|_| st.river[j] > 0 && f64::from(st.dim.elev[i]) == st.segs[st.river[j] as usize - 1].level));
        let banks: Vec<(usize, LocId)> = it.tiles.iter().copied().filter(|&i| open(st, i)).filter_map(|i| bank(st, i).map(|lake| (i, lake))).collect();
        let region = &bp.ctx.stacks[st.si].regions[it.region];
        let (rim, region_name, parent) = (crate::stack_base::style_of(region.biome).rim, region.name.clone(), region.hnode);
        let Some(lake) = banks.first().map(|(_, lake)| lake.clone()) else {
            for &i in &it.tiles {
                st.dim.solid[i] = 1;
                st.dim.zone[i] = -1;
                st.dim.deco[i] = if st.rng.chance(LAKE_ISLANDS.growth) { st.rng.pick_opt(rim).copied().unwrap_or(0) } else { 0 };
            }
            st.anchors.shift_remove(&it.tile);
            continue;
        };
        // a clump of the region's growth on tips of the outline only, never its last bank: taking a
        // tip away can never cut the rest in two
        let tips: Vec<usize> = it.tiles.iter().copied().filter(|&i| i != it.tile && open(st, i) && near(i).filter(|&j| open(st, j)).count() == 1).collect();
        let mut left = banks.len();
        for i in st.rng.shuffle(&tips) {
            let on_bank = banks.iter().any(|&(b, _)| b == i);
            if (on_bank && left == 1) || !st.rng.chance(LAKE_ISLANDS.clump) {
                continue;
            }
            let Some(&deco) = st.rng.pick_opt(rim) else { break };
            left -= usize::from(on_bank);
            st.dim.solid[i] = 1;
            st.dim.zone[i] = -1;
            st.dim.deco[i] = deco;
        }
        let ctx = &mut bp.ctx;
        let name = format!("Islet off {region_name}");
        let (x, y) = (it.tile % w, it.tile / w);
        let node = hnode(ctx, &it.loc, HKind::Place, "Islet", 0, HMeta { place_kind: Some("islet".into()), dim: Some(dim_id.clone()), ..Default::default() });
        let l = ctx.loc(&it.loc, &name, &it.loc, &dim_id);
        ctx.node_mut(node).locs.push(l);
        ctx.node_mut(parent).children.push(node);
        bp.graph_locs.push(zone_loc(&it.loc, &name, &dim_id, x as f64, y as f64));
        let lakes: IndexSet<&LocId> = banks.iter().map(|(_, lake)| lake).collect();
        for &lake in &lakes {
            let e = ctx.edge(&it.loc, lake, has(ItemId::Flippers, None), GateKind::Shore, EdgeExtra::default());
            ctx.node_mut(world).edges.push(HEdge { a: it.loc.clone(), b: lake.clone(), req: e.req.clone(), gate: GateKind::Shore, one_way: None });
            made.insert(e.id);
        }
        let cost = Cost::of(GateKind::Shore, 1);
        let fill = match cost.treasure() {
            Some(fill) => {
                let (item, what) = if fill == SlotFill::Heart { (ItemId::Heart, "heart piece") } else { (ItemId::Rupees, "rupees") };
                ctx.node_mut(node).provides = vec![item.key()];
                let c = ctx.check(&it.loc, item, CheckKind::Chest, &format!("Islet chest ({what}), {region_name}"), NONE);
                let mut o = map_obj(format!("o.{}", c.id), ObjKind::Chest, x, y, c.label.clone());
                o.check_id = Some(c.id);
                st.dim.objects.push(o);
                fill
            }
            None => {
                let sr = ctx.source(&it.loc, ItemId::Rupees, "Tall grass (rupees)", NONE);
                let mut o = map_obj(format!("o.{}", sr.id), ObjKind::Source, x, y, sr.label.clone());
                o.source_id = Some(sr.id);
                st.dim.objects.push(o);
                SlotFill::Rupees
            }
        };
        ctx.slots.push(Slot {
            scope: dim_id.clone(),
            node: it.loc.clone(),
            parent: lake,
            gate: GateKind::Shore,
            req: has(ItemId::Flippers, None),
            tier: 0,
            lock_depth: 0,
            detour: 1,
            cost,
            fill,
        });
    }
    made
}

/// Rivers become logic only after they are painted, because where a bank is level with the water
/// is a fact of the finished map. Every stretch of river is a zone; a level bank is a two-way
/// "shore" edge that needs the Swim Gear; a drop to the next stretch is a one-way waterfall.
/// Extra two-way edges can never break a solvable world, and one-way ones are re-checked below.
pub(crate) fn add_rivers(bp: &mut Blueprint, st: &mut ST, problems: &mut Vec<String>) -> IndexSet<String> {
    let mut made: IndexSet<String> = IndexSet::new();
    if st.segs.is_empty() {
        return made;
    }
    let w = st.w;
    let wi = w as i64;
    let rivers = if st.dim.kind == pcore::types::DimKind::Underworld { &CAVE_RIVER_NAMES } else { &RIVER_NAMES };
    // the stem of each river named so far: its every stretch shares it ("Whisker River", "Whisker Falls")
    let mut river_stem: HashMap<usize, String> = HashMap::new();
    let n = st.dim.ground.len();
    let physical = st.dim.kind == pcore::types::DimKind::Overworld && bp.ctx.landscape.is_some();
    let segs = st.segs.clone();
    let mut tiles_of: Vec<Vec<usize>> = segs.iter().map(|_| vec![]).collect();
    let mut shores: Vec<IndexSet<LocId>> = segs.iter().map(|_| IndexSet::new()).collect();
    let mut falls: HashMap<(usize, usize), (usize, Dir)> = HashMap::new();
    // (an island in a lake is no way into it: `add_islets` joins it to the lakes the land enters)
    let islets: HashSet<LocId> = st.islets.iter().map(|it| it.loc.clone()).collect();
    for i in 0..n {
        let g = st.river[i];
        if g == 0 {
            continue;
        }
        let g = g as usize;
        tiles_of[g - 1].push(i);
        let level = segs[g - 1].level;
        let x = i % w;
        let ii = i as i64;
        let around = [(ii - wi, Dir::N), (if x < w - 1 { ii + 1 } else { -1 }, Dir::E), (ii + wi, Dir::S), (if x > 0 { ii - 1 } else { -1 }, Dir::W)];
        for (j, dir) in around {
            if j < 0 || j >= n as i64 {
                continue;
            }
            let j = j as usize;
            if st.river[j] != 0 {
                let rj = st.river[j] as usize;
                if !physical
                    && rj != g
                    && segs[rj - 1].level < level
                    && !falls.contains_key(&(g - 1, rj - 1))
                {
                    falls.insert((g - 1, rj - 1), (j, dir));
                }
            } else if st.dim.solid[j] == 0 && !st.barriers.contains_key(&j) && st.dim.zone[j] >= 0 && f64::from(st.dim.elev[j]) == level && !islets.contains(&st.dim.zone_loc[st.dim.zone[j] as usize]) {
                shores[g - 1].insert(st.dim.zone_loc[st.dim.zone[j] as usize].clone()); // a level bank: wade in, wade out
            }
        }
    }
    // each stretch must be one body of water, or swimmers could not pass along it
    let mut mark = vec![0u8; n];
    for (k, sg) in segs.iter().enumerate() {
        let all = &tiles_of[k];
        if all.is_empty() {
            continue;
        }
        let mut count = 0;
        let mut stack = vec![all[0]];
        mark[all[0]] = 1;
        while let Some(i) = stack.pop() {
            count += 1;
            let x = i % w;
            let ii = i as i64;
            for j in [ii - wi, if x < w - 1 { ii + 1 } else { -1 }, ii + wi, if x > 0 { ii - 1 } else { -1 }] {
                if j < 0 || j >= n as i64 {
                    continue;
                }
                let j = j as usize;
                if mark[j] != 0 || st.river[j] as usize != k + 1 {
                    continue;
                }
                mark[j] = 1;
                stack.push(j);
            }
        }
        if count != all.len() {
            problems.push(format!("a stretch of river {} is broken into separate pools", sg.river));
        }
    }

    let swim = bp.plan.tools.iter().any(|t| t == ItemId::Flippers);
    let dim_id = st.dim.id.clone();
    let world = world_of(bp, &dim_id);
    let mut kept: Vec<Option<LocId>> = vec![None; segs.len()];
    let mut order: Vec<_> = (0..segs.len()).collect();
    if physical {
        order.sort_by(|&a, &b| segs[b].level.total_cmp(&segs[a].level));
    }
    // The graph tracks every swimmable pool. At world scale label only
    // substantial bodies, so small pockets of runoff don't hide the land.
    let mut by_size: Vec<_> = (0..segs.len()).filter(|&k| tiles_of[k].len() >= 32).collect();
    by_size.sort_by_key(|&k| std::cmp::Reverse(tiles_of[k].len()));
    let labels: HashSet<_> = by_size.into_iter().take((n / 20_000).clamp(2, 10)).collect();
    let mut incoming = vec![Vec::new(); segs.len()];
    for (&(u, v), &f) in &falls {
        if v == u + 1 && segs[u].river == segs[v].river {
            incoming[v].push((u, f));
        }
    }
    for edges in &mut incoming {
        edges.sort_by_key(|e| e.0);
    }
    // A receiving pool can be reached from upstream even where it has no level bank.
    let mut feeders = vec![Vec::new(); segs.len()];
    if physical {
        for fall in &bp.ctx.landscape.as_ref().unwrap().cascades {
            let from = st.river[fall.lip];
            let to = st.river[fall.landing];
            if from > 0 && to > 0 {
                feeders[to as usize - 1].push(from as usize - 1);
            }
        }
    }
    // (names already given to a stretch of water: a second one is told apart by a qualifier)
    for k in order {
        let sg = &segs[k];
        let all: Vec<usize> = tiles_of[k].iter().copied().filter(|&i| st.bridge[i] == 0).collect();
        let fall_obj = |id: String, (tile, dir): (usize, Dir)| {
            let mut o = map_obj(id, ObjKind::Gate, tile % w, tile / w, "Waterfall");
            o.gate = Some(GateKind::Waterfall);
            o.dir = Some(dir);
            o
        };
        if !swim || sg.lava || all.is_empty() || (shores[k].is_empty() && !incoming[k].iter().any(|&(u, _)| kept[u].is_some()) && !feeders[k].iter().any(|&u| kept[u].is_some())) {
            for &(u, f) in &incoming[k] {
                if !sg.lava {
                    st.dim.objects.push(fall_obj(format!("wf.{u}.{k}"), f));
                }
            }
            continue;
        }
        let lake = physical && bp.ctx.landscape.as_ref().is_some_and(|t| all.iter().filter(|&&i| t.water[i] == crate::landscape::LAKE).count() * 2 > all.len());
        let biome = if lake { BiomeId::Lake } else { BiomeId::River };
        let seg_s = sg.seg.to_string();
        let names = &mut bp.ctx.names;
        let name = if lake {
            names.name(&format!("lake.{dim_id}.{k}"), &LAKE_NAMES, None)
        } else {
            let kin = river_stem.get(&sg.river).cloned();
            let name = names.name(&format!("river.{dim_id}.{}.{seg_s}", sg.river), rivers, kin.as_deref());
            river_stem.entry(sg.river).or_insert_with(|| names.stem_of(&name).unwrap_or(&name).to_owned());
            name
        };
        let id = seg_loc(&dim_id, sg);
        let mid = all[all.len() >> 1];
        let ctx = &mut bp.ctx;
        let node = hnode(ctx, &id, HKind::Region, &name, 0, HMeta { biome: Some(biome), elev: Some(sg.level), dim: Some(dim_id.clone()), ..Default::default() });
        let l = ctx.loc(&id, &name, &id, &dim_id);
        ctx.node_mut(node).locs.push(l);
        ctx.node_mut(node).needs = has(ItemId::Flippers, None);
        ctx.node_mut(world).children.push(node);
        let (mx, my) = ((mid % w) as f64, (mid / w) as f64);
        bp.graph_locs.push(zone_loc(&id, &name, &dim_id, mx, my));
        if !physical || labels.contains(&k) {
            st.dim.regions.push(RegionInfo {
                id: id.clone(),
                name: name.clone(),
                biome: biome.name().into(),
                elev: sg.level,
                x: mx,
                y: my,
                color: "#4fb6e8".into(),
            });
        }
        st.anchors.insert(mid, id.clone());
        st.dim.zone_loc.push(id.clone());
        let z = st.dim.zone_loc.len() as i32 - 1;
        for &i in &all {
            st.dim.zone[i] = z;
        }
        for land in shores[k].iter() {
            let e = ctx.edge(land, &id, has(ItemId::Flippers, None), GateKind::Shore, EdgeExtra::default());
            ctx.node_mut(world).edges.push(HEdge { a: land.clone(), b: id.clone(), req: e.req.clone(), gate: GateKind::Shore, one_way: None });
            made.insert(e.id);
        }
        for &(u, f) in &incoming[k] {
            let up_loc = &kept[u];
            let e: Option<Edge> = up_loc.as_ref().map(|u| ctx.edge(u, &id, NONE, GateKind::Waterfall, EdgeExtra { one_way: Some(true), ..Default::default() }));
            if let Some(e) = &e {
                ctx.node_mut(world).edges.push(HEdge { a: e.a.clone(), b: e.b.clone(), req: NONE, gate: GateKind::Waterfall, one_way: Some(true) });
                made.insert(e.id.clone());
            }
            let mut o = fall_obj(e.as_ref().map_or_else(|| format!("wf.{k}"), |e| format!("g.{}", e.id)), f);
            o.edge_id = e.map(|e| e.id);
            st.dim.objects.push(o);
        }
        kept[k] = Some(id);
    }
    made
}

/// Native falls join whole water reaches. Create their edges after the sea and river zones
/// exist so a fall into the ocean lands in the same water the map displays.
pub(crate) fn add_native_waterfalls(bp: &mut Blueprint, st: &mut ST) -> IndexSet<String> {
    let mut made = IndexSet::new();
    let Some(terrain) = bp.ctx.landscape.clone() else { return made };
    let dim = &mut st.dim;
    let world = world_of(bp, &dim.id);
    for fall in &terrain.cascades {
        let mut o = map_obj(format!("wf.{}", fall.lip), ObjKind::Gate, fall.lip % st.w, fall.lip / st.w, "Waterfall");
        o.gate = Some(GateKind::Waterfall);
        o.dir = Some(fall.dir);
        o.to = Some(DimPos { dim: dim.id.clone(), x: (fall.landing % st.w) as f64, y: (fall.landing / st.w) as f64 });
        let zone = |tile: usize| usize::try_from(dim.zone[tile]).ok().and_then(|z| dim.zone_loc.get(z));
        if let (Some(a), Some(b)) = (zone(fall.lip), zone(fall.landing)) {
            if a != b {
                // Reaching the sea's shore by water does not pay a ferry or provide a boat.
                let req = if terrain.water[fall.landing] != crate::landscape::OCEAN {
                    NONE
                } else if bp.ctx.has_boat {
                    has(ItemId::Boat, None)
                } else {
                    use_(ItemId::Rupees, Some(bp.ctx.settings.ferry_fare))
                };
                let edge = bp.ctx.edge(a, b, req, GateKind::Waterfall, EdgeExtra { one_way: Some(true), ..Default::default() });
                bp.ctx.node_mut(world).edges.push(HEdge { a: a.clone(), b: b.clone(), req: edge.req.clone(), gate: GateKind::Waterfall, one_way: Some(true) });
                o.id = format!("g.{}", edge.id);
                o.edge_id = Some(edge.id.clone());
                made.insert(edge.id);
            }
        }
        dim.objects.push(o);
    }
    made
}

/// Rivers add routes, and more routes change what a player is sure to own at the top of a drop.
/// The map is already painted, so an unsafe drop is not removed: it gets a rope ladder or a
/// climbing vine and becomes two-way, which is always safe.
pub(crate) fn settle_one_ways(bp: &mut Blueprint, layers: &mut Layers) {
    loop {
        let mut again = false;
        // (`g` is the TS graph, which shares `ctx.edges`: what changes in one changes in the other)
        let mut g = bp.graph();
        let drops: Vec<Edge> = g.edges.iter().filter(|e| e.one_way == Some(true)).cloned().collect();
        if drops.is_empty() {
            return;
        }
        let table = required_table(&g, &bp.ctx.items);
        for e in &drops {
            if one_way_safe(&g, &bp.ctx.items, e, &table) {
                continue;
            }
            for x in g.edges.iter_mut().chain(bp.ctx.edges.iter_mut()).filter(|x| x.id == e.id) {
                x.one_way = None;
            }
            again = true;
            let gid = format!("g.{}", e.id);
            for k in 0..layers.len() {
                let (dim, _, _) = layers.get_mut(k);
                let Some(o) = dim.objects.iter_mut().find(|x| x.id == gid) else { continue };
                if o.gate == Some(GateKind::Waterfall) {
                    o.style = Some("ladder".into());
                    o.label = "Waterfall with a climbing vine".into();
                } else {
                    o.kind = ObjKind::Gate;
                    o.gate = Some(GateKind::Stairs);
                    o.label = "Ledge with a rope ladder".into();
                }
            }
            for w in bp.ctx.node(bp.tree).children.clone() {
                for h in bp.ctx.node_mut(w).edges.iter_mut() {
                    if h.one_way == Some(true) && h.a == e.a && h.b == e.b {
                        h.one_way = None;
                    }
                }
            }
        }
        if !again {
            return;
        }
    }
}

fn filler_biome(kind: i8) -> BiomeId {
    match kind {
        FILL::OCEAN => BiomeId::Ocean,
        FILL::RANGE => BiomeId::Range,
        FILL::THICKET => BiomeId::Thicket,
        _ => BiomeId::Wastes,
    }
}
fn filler_color(kind: i8) -> &'static str {
    match kind {
        FILL::OCEAN => "#3f7fd0",
        FILL::RANGE => "#9a8f86",
        FILL::THICKET => "#2f6f42",
        _ => "#c9a965",
    }
}

/// Filler regions get names on the map, and a sea with a dock becomes a zone. A dock joins its
/// region to the sea for anyone with the Boat (or the fare, where a ferryman works). The piers
/// that lead to islands were planned with the graph; every other dock, and every sandbar and cay,
/// is an extra route read off the finished map, as rivers are.
pub(crate) fn add_seas(bp: &mut Blueprint, st: &mut ST) -> IndexSet<String> {
    let mut made: IndexSet<String> = IndexSet::new();
    let Some(fill) = bp.ctx.stacks[st.si].fill.clone() else { return made };
    let w = st.w;
    let s = bp.ctx.settings.clone();
    let dim_id = st.dim.id.clone();
    let world = world_of(bp, &dim_id);
    let boat = bp.plan.tools.iter().any(|t| t == ItemId::Boat);
    let mut sea_loc: HashMap<usize, LocId> = HashMap::new();
    let mut sea_zone: HashMap<usize, i32> = HashMap::new();
    let sea_with_dock: HashSet<usize> = st.docks.iter().map(|d| d.filler).collect();
    let gw = bp.ctx.stacks[st.si].part.gw;

    for (fi, f) in fill.list.iter().enumerate() {
        let name = fill.names.as_ref().and_then(|ns| ns.get(fi)).cloned().unwrap_or_else(|| "The Sea".into());
        // label where the filler is thickest: the screen with the most filler around it
        let mut best = f.screens.first().copied();
        let mut best_n = -1;
        for &sc in &f.screens {
            let mut n = 0;
            for dy in -2..=2i64 {
                for dx in -2..=2i64 {
                    let x = (sc % gw) as i64 + dx;
                    let t = sc as i64 + dy * gw as i64 + dx;
                    if x >= 0 && x < gw as i64 && t >= 0 && (t as usize) < fill.of.len() && fill.of[t as usize] == fi as i16 {
                        n += 1;
                    }
                }
            }
            if n > best_n {
                best_n = n;
                best = Some(sc);
            }
        }
        let (x, y) = best.map_or((f64::NAN, f64::NAN), |b| (((b % gw) * 12 + 6).min(st.w - 1) as f64, ((b / gw) * 10 + 5).min(st.h - 1) as f64));
        let id = format!("{dim_id}.fill{fi}");
        st.dim.regions.push(RegionInfo { id: id.clone(), name: name.clone(), biome: filler_biome(f.kind).name().into(), elev: 0.0, x, y, color: filler_color(f.kind).into() });
        if let Some(planned) = bp.graph_locs.iter_mut().find(|l| l.id == id) {
            planned.x = x;
            planned.y = y;
        } else {
            if f.kind != FILL::OCEAN || !sea_with_dock.contains(&fi) {
                continue;
            }
            // a sea someone can sail: a zone of its own
            let ctx = &mut bp.ctx;
            let node = hnode(ctx, &id, HKind::Region, &name, 0, HMeta { biome: Some(BiomeId::Ocean), elev: Some(0.0), dim: Some(dim_id.clone()), ..Default::default() });
            let l = ctx.loc(&id, &name, &id, &dim_id);
            ctx.node_mut(node).locs.push(l);
            ctx.node_mut(node).needs = if boat { has(ItemId::Boat, None) } else { use_(ItemId::Rupees, Some(s.ferry_fare)) };
            ctx.node_mut(world).children.push(node);
            bp.graph_locs.push(zone_loc(&id, &name, &dim_id, x, y));
        }
        sea_loc.insert(fi, id.clone());
        st.dim.zone_loc.push(id);
        sea_zone.insert(fi, st.dim.zone_loc.len() as i32 - 1);
    }
    if sea_loc.is_empty() {
        return made;
    }
    for i in 0..st.fill_at.len() {
        if st.fill_at[i] < 0 {
            continue;
        }
        if let Some(&z) = sea_zone.get(&(st.fill_at[i] as usize)) {
            if st.dim.solid[i] != 0 {
                st.dim.zone[i] = z;
            }
        }
    }

    let fare = use_(ItemId::Rupees, Some(s.ferry_fare));
    let fare_s = s.ferry_fare.to_string();
    let ctx = &mut bp.ctx;
    for (n, d) in st.docks.iter().enumerate() {
        let sea = sea_loc.get(&d.filler).expect("a dock on a sea that is not a zone").clone();
        let region = ctx.stacks[st.si].regions[d.region].id.clone();
        let mut e = d.edge_id.as_ref().filter(|x| !x.is_empty()).and_then(|eid| ctx.edges.iter().find(|x| &x.id == eid).cloned());
        if e.is_none() {
            let req = if d.ferry {
                if boat {
                    any(vec![has(ItemId::Boat, None), fare.clone()])
                } else {
                    fare.clone()
                }
            } else {
                has(ItemId::Boat, None)
            };
            let made_e = ctx.edge(&region, &sea, req.clone(), GateKind::Dock, EdgeExtra::default());
            ctx.node_mut(world).edges.push(HEdge { a: region.clone(), b: sea.clone(), req, gate: GateKind::Dock, one_way: None });
            e = Some(made_e);
        }
        let e = e.unwrap();
        made.insert(e.id.clone());
        let label = if d.ferry { format!("Ferry dock ({fare_s} rupees{})", if boat { ", or your own Boat" } else { "" }) } else { "Dock".into() };
        let mut o = map_obj(format!("k.{}", e.id), ObjKind::Entrance, d.end % w, d.end / w, label);
        o.style = Some("dock".into());
        o.edge_id = Some(e.id.clone());
        o.req = Some(e.req.clone());
        o.dir = Some(d.dir);
        st.dim.objects.push(o);
        if !d.ferry {
            continue;
        }
        let who = format!("{} the Ferryman", FERRY_NAMES[n % FERRY_NAMES.len()]);
        let id = format!("ferry{n}");
        let (fx, fy) = ((d.first % w) as f64, (d.first / w) as f64);
        ctx.npcs.push(Npc {
            id: id.clone(),
            name: who.clone(),
            role: "Ferry".into(),
            icon: "⚓".into(),
            color: "#8fd0ff".into(),
            stages: vec![NpcStage {
                when: NONE,
                loc: region.clone(),
                dim: dim_id.clone(),
                x: fx,
                y: fy,
                line: format!("Any dock with a ferry, {fare_s} rupees a crossing.{}", if boat { " Got your own boat? Then you do not need me." } else { "" }),
                offers: vec![],
                phase: None,
            }],
        });
        let mut o = map_obj(format!("o.{id}.0"), ObjKind::Npc, d.first % w, d.first / w, format!("{who} (Ferry)"));
        o.npc_id = Some(id);
        o.stage = Some(0);
        o.icon = Some("⚓".into());
        st.dim.objects.push(o);
    }

    for it in st.outcrops.clone() {
        let Some(sea) = sea_loc.get(&it.filler).cloned() else { continue };
        let sea_name = ctx.locs.get(&sea).expect("a sea zone with no name").name.clone();
        let what = if it.holds == Holds::Chest { "Cay" } else { "Sandbar" };
        let name = format!("{what} in {sea_name}");
        let (x, y) = (it.tile % w, it.tile / w);
        let node = hnode(ctx, &it.loc, HKind::Place, what, 0, HMeta { place_kind: Some("outcrop".into()), dim: Some(dim_id.clone()), ..Default::default() });
        let l = ctx.loc(&it.loc, &name, &it.loc, &dim_id);
        ctx.node_mut(node).locs.push(l);
        let sea_node = *ctx.node(world).children.iter().find(|&&c| ctx.node(c).id == sea).expect("no node for the sea");
        ctx.node_mut(sea_node).children.push(node);
        bp.graph_locs.push(zone_loc(&it.loc, &name, &dim_id, x as f64, y as f64));
        made.insert(ctx.edge(&sea, &it.loc, NONE, GateKind::Shore, EdgeExtra::default()).id);
        if it.holds == Holds::Chest {
            ctx.node_mut(node).provides = vec![ItemId::Heart.key()];
            let c = ctx.check(&it.loc, ItemId::Heart, CheckKind::Chest, &format!("Cay chest, {sea_name}"), NONE);
            let mut o = map_obj(format!("o.{}", c.id), ObjKind::Chest, x, y, c.label.clone());
            o.check_id = Some(c.id);
            st.dim.objects.push(o);
        } else if it.holds == Holds::Pots {
            let sr = ctx.source(&it.loc, ItemId::Rupees, "Washed-up pots (rupees)", NONE);
            let mut o = map_obj(format!("o.{}", sr.id), ObjKind::Source, x, y, sr.label.clone());
            o.source_id = Some(sr.id);
            o.style = Some("pot".into());
            o.icon = Some("◆".into());
            st.dim.objects.push(o);
        }
    }
    made
}
