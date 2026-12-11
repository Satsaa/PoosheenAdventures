//! Port of `demo/src/gen/tiles.ts`.
//! Blueprint -> tile maps, then PROVE the maps say the same thing as the logic graph:
//! flood-fill the walkable tiles into zones and check every edge, gate and object against it.
//! (Split by size: rivers and seas becoming logic, and the one-way drops they make unsafe, are in
//! `tiles_water.rs`; the dumps of the working state in `encode_tiles.rs`.)

use content::{ItemId, MotifId};
use indexmap::{IndexMap, IndexSet};
use std::collections::HashMap;
use canon::CV;

use pcore::trace::trace;
use pcore::types::{DimKind, DimPos, Dimension, Dir, LocId, LogicGraph, ObjKind, PlaceStyle};

use crate::blueprint::{Ctx, HId, InteriorBP};
use crate::encode_tiles::{features_cv, layers_cv, st_cv};
use crate::interior_tiles::realise_interior_with;
use crate::motifs::RoomLogic;
use crate::logic::Blueprint;
use crate::logic_loops::finish_tree;
use crate::settle::{settle_shape, settle_tiles, Terrain};
use crate::stack_base::{carve_openings, init_stack, map_obj, ST};
use crate::stack_features::{place_features, SeaOpts};
use crate::tiles_water::{add_native_waterfalls, add_rivers, add_seas, settle_one_ways};

pub struct TileResult {
    pub dims: Vec<Dimension>,
    pub problems: Vec<String>,
}

/// `{ dim, barriers, anchors }` of an interior (a stack's are its `ST`'s own).
pub struct Layer {
    pub dim: Dimension,
    pub barriers: IndexMap<usize, String>,
    pub anchors: IndexMap<usize, LocId>,
}

/// The layers: every stack's, then every interior's.
pub struct Layers {
    pub sts: Vec<ST>,
    pub ins: Vec<Layer>,
}

impl Layers {
    pub fn len(&self) -> usize {
        self.sts.len() + self.ins.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, k: usize) -> (&Dimension, &IndexMap<usize, String>, &IndexMap<usize, LocId>) {
        if k < self.sts.len() {
            let s = &self.sts[k];
            (&s.dim, &s.barriers, &s.anchors)
        } else {
            let l = &self.ins[k - self.sts.len()];
            (&l.dim, &l.barriers, &l.anchors)
        }
    }
    pub fn get_mut(&mut self, k: usize) -> (&mut Dimension, &IndexMap<usize, String>, &IndexMap<usize, LocId>) {
        if k < self.sts.len() {
            let s = &mut self.sts[k];
            (&mut s.dim, &s.barriers, &s.anchors)
        } else {
            let n = self.sts.len();
            let l = &mut self.ins[k - n];
            (&mut l.dim, &l.barriers, &l.anchors)
        }
    }
}

/// Loops the map has no room for are taken out of the graph again; they were never needed.
pub(crate) fn drop_edge(ctx: &mut Ctx, tree: HId, edge_id: &str, dropped: &mut usize) {
    let Some(k) = ctx.edges.iter().position(|e| e.id == edge_id) else { return };
    let e = ctx.edges.remove(k);
    for &w in &ctx.node(tree).children.clone() {
        ctx.node_mut(w).edges.retain(|h| !(h.a == e.a && h.b == e.b && h.gate == e.gate));
    }
    *dropped += 1;
}

/// `Err`: the attempt is cramped (something did not fit and another attempt will follow, so
/// nothing more is worked out for it), with the first problem.
pub fn realise_tiles(bp: &mut Blueprint, seed: u32, can_retry: bool) -> Result<TileResult, String> {
    realise_placement(bp, seed, seed, can_retry)
}

pub(crate) fn realise_placement(bp: &mut Blueprint, seed: u32, placement: u32, can_retry: bool) -> Result<TileResult, String> {
    let mut problems: Vec<String> = Vec::new();
    let tree = bp.tree;
    let mut dropped = 0;
    let mut sts: Vec<ST> = Vec::new();
    // each stack's terrain as the first wall pass left it: the last pass only looks where it changed since
    let mut settled: Vec<Option<Terrain>> = Vec::new();
    for si in 0..bp.ctx.stacks.len() {
        let s = bp.ctx.settings.clone();
        let part = &bp.ctx.stacks[si].part;
        let mut st = init_stack(&bp.ctx, si, part.gw, part.gh, placement, bp.terrain_seed, s.border_wobble, s.scenery, s.river_width, s.lava);
        let id = bp.ctx.stacks[si].id.clone();
        trace(&format!("stack.init.{id}"), || st_cv(&bp.ctx, &st, 0));
        carve_openings(&mut bp.ctx, &mut st, &mut |ctx, e| drop_edge(ctx, tree, e, &mut dropped));
        trace(&format!("stack.carve.{id}"), || st_cv(&bp.ctx, &st, 0));
        // the walls are settled now, on the bare terrain, before anything is placed: every building,
        // object and prop then goes onto ground that already has its final shape. Ground that would
        // only lead off to nothing is not there: the land is shaped again with it closed as rim, so
        // no stairs are cut up to a ledge nobody has a reason to climb
        let native = bp.ctx.landscape.is_some();
        let mut round = 0;
        let (st, snapshot) = loop {
            let mut shaped = st.clone();
            let snapshot = shape_stack(&mut shaped, native);
            round += 1;
            if round > content::DEAD_ENDS.rounds || crate::dead_ends::stack::close_as_rim(&bp.ctx, &mut st, &crate::dead_ends::stack::closable(&shaped), false) == 0 {
                break (shaped, snapshot);
            }
        };
        settled.push(snapshot);
        trace(&format!("stack.shape.{id}"), || st_cv(&bp.ctx, &st, 0));
        sts.push(st);
    }
    let s0 = bp.ctx.settings.clone();
    let sea = SeaOpts { boat: bp.plan.tools.iter().any(|t| t == ItemId::Boat), ferries: s0.ferries, outcrops: s0.outcrops };
    let mut doors = place_features(&mut bp.ctx, &mut sts, &mut |ctx, e| drop_edge(ctx, tree, e, &mut dropped), &sea);
    trace("features", || features_cv(&bp.ctx, &sts, &doors));
    // an alcove sunk into a grotto (`grottos::sink_pocket`) moved its zone underground and dug the
    // grotto's own: the graph's zones follow
    for l in &mut bp.graph_locs {
        if let Some(info) = bp.ctx.locs.get(&l.id) { l.dim.clone_from(&info.dim); }
    }
    crate::logic_loops::add_new_locs(&bp.ctx, &mut bp.graph_locs);
    for st in &sts {
        problems.extend(st.problems.iter().cloned());
    }
    // something did not fit and there is another attempt to come: stop here, the rest would be thrown away
    if can_retry && !problems.is_empty() {
        return Err(problems.swap_remove(0));
    }
    let mut layers = Layers { sts, ins: vec![] };

    // Late grotto conversions also inherit the region that owns their entrance.
    crate::interior_theme::inherit(&mut bp.ctx, seed);
    // interiors, linked both ways to the door that leads to them
    let logic = RoomLogic::of(&bp.ctx, &bp.graph());
    let mut motifs: HashMap<LocId, MotifId> = HashMap::new();
    for ii in 0..bp.ctx.interiors.len() {
        let ib = &bp.ctx.interiors[ii];
        // a place whose way in is a hole (no face of higher ground took its mouth) is left as a
        // grotto is: by a pedestal of light under the hole, along the same way
        let sunk: Vec<String> = std::iter::once(&ib.entrance_edge)
            .chain(ib.exits.iter().flatten().map(|x| &x.edge_id))
            .filter(|e| doors.get(*e).is_some_and(|door| layers.sts[door.st].dim.objects[door.obj].style.as_deref() == Some(content::SUNK_ENTRANCE.name())))
            .filter(|_| ib.rise.is_none())
            .cloned()
            .collect();
        let dug;
        let ib = if sunk.is_empty() {
            ib
        } else {
            dug = InteriorBP { sunk, ..ib.clone() };
            &dug
        };
        let mut it = realise_interior_with(ib, seed, &logic);
        for (room, m) in ib.rooms.iter().zip(&it.motifs) {
            if let Some(m) = m { motifs.insert(room.loc.clone(), *m); }
        }
        if !ib.floor.is_some_and(|f| f != 0.0 && !f.is_nan()) {
            // (an upper or lower floor is reached by stairs, which the interior placed itself)
            let mut ways = vec![(ib.entrance_edge.clone(), it.exit.clone())];
            for x in ib.exits.as_deref().unwrap_or(&[]) {
                ways.push((x.edge_id.clone(), it.exits.get(&x.edge_id).unwrap().clone()));
            }
            for (k, (edge_id, at)) in ways.into_iter().enumerate() {
                let Some(door) = doors.get_mut(&edge_id) else {
                    problems.push(format!("{} has no entrance on the map", ib.name));
                    continue;
                };
                layers.sts[door.st].dim.objects[door.obj].to = Some(DimPos { dim: it.dim.id.clone(), x: at.x, y: at.y });
                let back = DimPos { dim: door.dim.clone(), x: door.x as f64, y: door.y as f64 };
                if k == 0 {
                    it.dim.parent = Some(back.clone());
                }
                // a grotto is left by its pedestal, along an edge of its own: the hole only drops in
                let rise = ib.rise.as_ref().filter(|_| k == 0);
                let pedestal = rise.is_some() || ib.sunk.contains(&edge_id);
                let mut o = map_obj(format!("x.{edge_id}"), ObjKind::Entrance, 0, 0, if pedestal { "Pedestal of light" } else { "Way out" });
                (o.x, o.y) = (at.x, at.y);
                o.style = Some(if pedestal { PlaceStyle::Pedestal } else { PlaceStyle::Exit }.name().into());
                o.dir = if pedestal { None } else { Some(Dir::S) };
                o.edge_id = Some(rise.cloned().unwrap_or(edge_id));
                o.to = Some(back);
                it.dim.objects.push(o);
            }
        }
        layers.ins.push(Layer { dim: it.dim, barriers: it.barriers, anchors: it.anchors });
    }
    crate::dungeon_rooms::connect_storeys(&mut layers.ins);
    trace("interiors", || layers_cv(&layers));
    for st in &mut layers.sts {
        if st.dim.kind == pcore::types::DimKind::Underworld { crate::flowers::seed_underworld(st); }
    }
    let graph = bp.graph();
    for k in 0..layers.len() {
        zones(&mut layers, k, &graph, &mut problems);
    }
    trace("zones", || layers_cv(&layers));
    let over = layers.sts.iter().position(|st| st.dim.id == "over");
    let mut wet: IndexSet<String> = IndexSet::new();
    for k in 0..layers.sts.len() {
        for id in add_rivers(bp, &mut layers.sts[k], &mut problems).iter() {
            wet.insert(id.clone());
        }
    }
    if let Some(o) = over {
        wet.extend(crate::tiles_water::add_islets(bp, &mut layers.sts[o]));
        wet.extend(add_seas(bp, &mut layers.sts[o]));
        wet.extend(add_native_waterfalls(bp, &mut layers.sts[o]));
    }
    if !wet.is_empty() || dropped > 0 {
        settle_one_ways(bp, &mut layers);
        finish_tree(tree, &mut bp.ctx);
    }
    trace("water", || CV::Obj(vec![("layers".into(), layers_cv(&layers)), ("wet".into(), CV::Arr(wet.iter().map(|s| CV::Str(s.clone())).collect()))]));
    // the water is in: what it left of the land as a dead end is seen to as the features' were
    for st in &mut layers.sts {
        crate::dead_ends::stack::settle(&mut bp.ctx, st);
    }
    // a stub of an interior's floor that leads nowhere is walled up before its walls settle
    for l in layers.ins.iter_mut().filter(|l| l.dim.kind == DimKind::Interior) {
        crate::dead_ends::rooms::wall_up(&mut l.dim, &l.barriers, &mut l.anchors);
    }
    // props and walls get what the tile table says they need (the checker then confirms it)
    for k in 0..layers.len() {
        if let Some(st) = layers.sts.get_mut(k).filter(|st| st.terrain.is_some()) {
            crate::terrain_routes::finish(&mut st.dim);
            crate::settle::settle_props(&mut st.dim);
            // (the props that just grew in may have shut ground in: that is seen to as well)
            if crate::dead_ends::stack::settle(&mut bp.ctx, st) {
                crate::terrain_routes::finish(&mut st.dim);
                crate::settle::settle_props(&mut st.dim);
            }
            continue;
        }
        let (dim, barriers, anchors) = layers.get_mut(k);
        let keep = |i: usize| barriers.contains_key(&i) || anchors.contains_key(&i);
        let gate = |i: usize| barriers.contains_key(&i);
        settle_tiles(dim, &keep, &gate, settled.get(k).and_then(Option::as_ref));
    }
    // the logic gets what the moves on the finished maps allow
    wet.extend(crate::move_logic::settle_moves(bp, &mut layers, &mut problems));
    crate::routes::check_routes(&layers, &bp.graph(), &bp.ctx.items, &mut problems);
    trace("settled", || layers_cv(&layers));
    verify(&layers, &bp.graph(), &mut problems, &mut wet);

    // coordinates the rest of the app wants
    let mut loc_at: HashMap<LocId, DimPos> = HashMap::new();
    for k in 0..layers.len() {
        let (dim, _, anchors) = layers.get(k);
        let w = dim.w;
        for (&i, loc) in anchors.iter() {
            loc_at.insert(loc.clone(), DimPos { dim: dim.id.clone(), x: (i % w) as f64, y: (i / w) as f64 });
        }
    }
    for loc in bp.graph_locs.iter_mut() {
        if let Some(p) = loc_at.get(&loc.id) {
            loc.dim.clone_from(&p.dim);
            if let Some(info) = bp.ctx.locs.get_mut(&loc.id) { info.dim.clone_from(&p.dim); }
            loc.x = p.x;
            loc.y = p.y;
        }
    }
    for node in &mut bp.ctx.nodes {
        if node.kind == pcore::types::HKind::Room {
            if let Some(at) = node.locs.first().and_then(|loc| loc_at.get(loc)) {
                node.meta.dim = Some(at.dim.clone());
            }
            node.meta.motif = node.locs.first().and_then(|loc| motifs.get(loc)).map(|m| m.name().to_string());
        }
    }
    for k in 0..layers.len() {
        let (dim, _, _) = layers.get(k);
        for o in &dim.objects {
            let Some(npc_id) = &o.npc_id else { continue };
            let stage = bp.ctx.npcs.iter_mut().find(|n| &n.id == npc_id).and_then(|n| n.stages.get_mut(o.stage.unwrap_or(0)));
            if let Some(stage) = stage {
                stage.dim.clone_from(&dim.id);
                stage.x = o.x;
                stage.y = o.y;
            }
        }
    }
    for k in 0..layers.len() {
        let (dim, barriers, _) = layers.get_mut(k);
        // play aims moves on this map: it needs the gates that stop them
        if content::MOVES.iter().any(|mv| crate::reach::Reach::new(dim, mv).possible()) {
            dim.gate_tiles = Some(barriers.keys().copied().collect());
        }
    }
    let Layers { sts, ins } = layers;
    Ok(TileResult { dims: sts.into_iter().map(|s| s.dim).chain(ins.into_iter().map(|l| l.dim)).collect(), problems })
}

/// Shape a stack's land on its bare terrain: its walls, the ways between its levels, what is cut
/// off closed, the seats of its doors. Returns the terrain as the wall pass left it (where the map
/// has no terrain of its own).
fn shape_stack(st: &mut ST, native: bool) -> Option<Terrain> {
    if st.terrain.is_some() {
        if st.dim.kind != DimKind::Overworld || !native {
            crate::settle::sea_level(&mut st.dim, true);
            crate::terrain_routes::fit_coast(st);
        }
        crate::terrain_routes::shape_routes(st);
    } else {
        let barriers = &st.barriers;
        let gate = |i: usize| barriers.contains_key(&i);
        settle_shape(&mut st.dim, &gate, &gate, None);
    }
    let snapshot = st.terrain.is_none().then(|| Terrain { elev: st.dim.elev.clone(), solid: st.dim.solid.clone(), ground: st.dim.ground.clone() });
    close_cut_off(st);
    crate::terrain_routes::open_cliff_rims(st);
    crate::stack_openings::seat_doors(st);
    snapshot
}

/// The wall pass closes ground: each region keeps the piece of open ground its openings lead to
/// (failing that, its largest), and whatever was cut off from it becomes closed ground too, so
/// nothing is ever placed in a pocket nobody can reach.
fn close_cut_off(st: &mut ST) {
    let w = st.dim.w;
    let n = w * st.dim.h;
    let mut comp = vec![-1i32; n];
    let (mut size, mut gated): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for s0 in 0..n {
        if comp[s0] >= 0 || st.dim.solid[s0] != 0 || st.owner[s0] < 0 || st.barriers.contains_key(&s0) {
            continue;
        }
        let id = size.len();
        let mut todo = vec![s0];
        comp[s0] = id as i32;
        size.push(0);
        gated.push(0);
        while let Some(i) = todo.pop() {
            let x = i % w;
            size[id] += 1;
            let ii = i as i64;
            for j in [if x > 0 { ii - 1 } else { -1 }, if x < w - 1 { ii + 1 } else { -1 }, ii - w as i64, ii + w as i64] {
                if j < 0 || j >= n as i64 {
                    continue;
                }
                let j = j as usize;
                if st.barriers.contains_key(&j) {
                    gated[id] += 1;
                    continue;
                }
                if comp[j] >= 0 || st.dim.solid[j] != 0 || st.owner[j] != st.owner[s0] {
                    continue;
                }
                comp[j] = id as i32;
                todo.push(j);
            }
        }
    }
    for r in 0..st.interior.len() {
        let tiles = std::mem::take(&mut st.interior[r]);
        let mut ids: Vec<i32> = Vec::new();
        for &i in &tiles {
            if comp[i] >= 0 && !ids.contains(&comp[i]) {
                ids.push(comp[i]);
            }
        }
        if ids.is_empty() {
            st.interior[r] = tiles;
            continue;
        }
        ids.sort_by(|&a, &b| {
            let (a, b) = (a as usize, b as usize);
            gated[b].cmp(&gated[a]).then(size[b].cmp(&size[a]))
        });
        let best = ids[0];
        for &i in &tiles {
            if comp[i] >= 0 && comp[i] != best && st.reserved[i] == 0 {
                st.dim.solid[i] = 1;
                st.border[i] = 1;
            }
        }
        st.interior[r] = tiles.into_iter().filter(|&i| comp[i] == best).collect();
    }
}

/// Flood-fill walkable tiles into zones. Gate tiles separate zones; each zone must hold exactly one anchor.
fn zones(layers: &mut Layers, k: usize, g: &LogicGraph, problems: &mut Vec<String>) {
    let (dim, barriers, anchors) = layers.get_mut(k);
    let w = dim.w;
    let n = w * dim.h;
    let mut comp = vec![-1i64; n];
    // (later objects on a tile replace earlier ones, as in a Map built from the list)
    let mut obj_at: HashMap<usize, usize> = HashMap::new();
    for (k, o) in dim.objects.iter().enumerate() {
        obj_at.insert((o.y * dim.w as f64 + o.x) as usize, k);
    }
    let mut flights = HashMap::new();
    // A free move keeps its landings in its own zone. Ownership is undirected. The finished route
    // check proves which direction players can actually travel, including returns by another exit.
    for h in crate::routes::hops(dim, |j| barriers.contains_key(&j)) {
        if h.mv.def().needs.is_none() {
            flights.entry(h.from).or_insert_with(Vec::new).push(h.to);
            flights.entry(h.to).or_insert_with(Vec::new).push(h.from);
        }
    }
    for s in 0..n {
        if dim.solid[s] != 0 || barriers.contains_key(&s) || comp[s] >= 0 {
            continue;
        }
        let mut tiles = vec![s];
        comp[s] = s as i64;
        let mut locs: IndexSet<LocId> = IndexSet::new();
        let mut k = 0;
        while k < tiles.len() {
            let i = tiles[k];
            if let Some(a) = anchors.get(&i).filter(|a| !a.is_empty()) {
                locs.insert(a.clone());
            }
            if let Some(targets) = flights.get(&i) {
                for &j in targets {
                    if comp[j] < 0 { comp[j] = s as i64; tiles.push(j); }
                }
            }
            let x = i % w;
            let ii = i as i64;
            for j in [if x > 0 { ii - 1 } else { -1 }, if x < w - 1 { ii + 1 } else { -1 }, ii - w as i64, ii + w as i64] {
                if j < 0 || j >= n as i64 {
                    continue;
                }
                let j = j as usize;
                if comp[j] >= 0 || dim.solid[j] != 0 || barriers.contains_key(&j) {
                    continue;
                }
                comp[j] = s as i64;
                tiles.push(j);
            }
            k += 1;
        }
        if locs.len() == 1 {
            dim.zone_loc.push(locs.first().unwrap().clone());
            let z = dim.zone_loc.len() as i32 - 1;
            for &i in &tiles {
                dim.zone[i] = z;
            }
        } else if locs.is_empty() {
            // a walkable scrap nobody owns: close it, unless something was placed in it
            for &i in &tiles {
                if let Some(&o) = obj_at.get(&i) {
                    problems.push(format!("{} sits in an unowned pocket of {}", dim.objects[o].label, dim.name));
                }
                dim.solid[i] = 1;
                if dim.deco[i] == 0 && dim.kind != DimKind::Sky {
                    dim.deco[i] = content::D::ROCK;
                }
            }
        } else {
            problems.push(format!("zones leak into each other in {}: {}", dim.name, locs.iter().cloned().collect::<Vec<_>>().join(" + ")));
        }
    }
    // a gate tile is drawn with the zone on its near side
    let edge: HashMap<&str, &pcore::types::Edge> = g.edges.iter().map(|e| (e.id.as_str(), e)).collect();
    for (&i, id) in barriers.iter() {
        let a = edge.get(id.as_str()).map_or("", |e| e.a.as_str());
        dim.zone[i] = dim.zone_loc.iter().position(|l| l == a).map_or(-1, |p| p as i32);
    }
}

/// What does not match between the maps and the logic graph, as problems; `realised`: the edges
/// that have a gate or an entrance on some map.
fn verify(layers: &Layers, g: &LogicGraph, problems: &mut Vec<String>, realised: &mut IndexSet<String>) {
    let edge: HashMap<&str, &pcore::types::Edge> = g.edges.iter().map(|e| (e.id.as_str(), e)).collect();
    let check: HashMap<&str, &pcore::types::Check> = g.checks.iter().map(|c| (c.id.as_str(), c)).collect();
    let source: HashMap<&str, &pcore::types::Source> = g.sources.iter().map(|s| (s.id.as_str(), s)).collect();
    let show = |l: &Option<&str>| l.unwrap_or("undefined").to_owned();
    for k in 0..layers.len() {
        let (dim, barriers, _) = layers.get(k);
        let w = dim.w as i64;
        let n = dim.zone.len() as i64;
        // land zones only: river water has a zone of its own, but a gate is judged by the ground on either side
        let loc_of = |i: i64| -> Option<&str> {
            if i < 0 || i >= n {
                return None;
            }
            let iu = i as usize;
            if barriers.contains_key(&iu) || dim.solid[iu] != 0 || dim.zone[iu] < 0 {
                None
            } else {
                dim.zone_loc.get(dim.zone[iu] as usize).map(String::as_str)
            }
        };
        // every gate (one tile, or a whole band of water) has exactly the two zones of its edge on either side
        let mut sides_of: IndexMap<&str, IndexSet<&str>> = IndexMap::new();
        for (&i, id) in barriers.iter() {
            let i = i as i64;
            let sides = sides_of.entry(id.as_str()).or_default();
            for j in [i - 1, i + 1, i - w, i + w] {
                if let Some(l) = loc_of(j) {
                    sides.insert(l);
                }
            }
        }
        for (&id, sides) in sides_of.iter() {
            match edge.get(id) {
                None => problems.push(format!("gate without an edge in {}", dim.name)),
                Some(e) => {
                    if sides.len() != 2 || !sides.contains(e.a.as_str()) || !sides.contains(e.b.as_str()) {
                        problems.push(format!("gate {id} in {} joins [{}] instead of {} / {}", dim.name, sides.iter().copied().collect::<Vec<_>>().join(", "), e.a, e.b));
                    }
                }
            }
            realised.insert(id.to_owned());
        }
        // a door stands in a straight run of its wall, never where the wall changes direction
        for o in &dim.objects {
            if let Some(dir) = crate::tile_util::door_dir(dim, o) {
                if !dim.in_straight_wall(o.x as usize, o.y as usize, dir) {
                    problems.push(format!("{} in {} stands where its wall turns", o.label, dim.name));
                }
            }
        }
        // every object stands in the zone the logic says it is in
        for o in &dim.objects {
            let here = loc_of((o.y * dim.w as f64 + o.x) as i64);
            let want = if let Some(c) = o.check_id.as_ref().filter(|c| !c.is_empty()) {
                check.get(c.as_str()).map(|c| c.loc.as_str())
            } else if let Some(s) = o.source_id.as_ref().filter(|s| !s.is_empty()) {
                source.get(s.as_str()).map(|s| s.loc.as_str())
            } else {
                None
            };
            if let Some(want) = want.filter(|w| !w.is_empty()) {
                if here != Some(want) {
                    problems.push(format!("{} is in {} but logic says {want}", o.label, show(&here)));
                }
            }
            if o.kind == ObjKind::Entrance {
                if let Some(eid) = o.edge_id.as_ref().filter(|e| !e.is_empty()) {
                    let Some(e) = edge.get(eid.as_str()) else {
                        // its edge was taken out of the logic: the way exists on the map but not in the graph
                        problems.push(format!("{} in {} leads along {eid}, which the logic no longer has", o.label, dim.name));
                        continue;
                    };
                    if here != Some(e.a.as_str()) && here != Some(e.b.as_str()) {
                        problems.push(format!("{} stands in {}, not on its edge {} / {}", o.label, show(&here), e.a, e.b));
                    }
                    realised.insert(eid.clone());
                }
            }
        }
    }
    for e in &g.edges {
        if !realised.contains(&e.id) {
            problems.push(format!("edge {} — {} has no gate or door on any map", e.a, e.b));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::new_dim;

    /// An entrance whose edge was taken out of the logic is a problem of the attempt, not a crash.
    #[test]
    fn entrance_on_a_dropped_edge_is_a_problem() {
        let mut dim = new_dim("in", "Cellar", DimKind::Interior, 3, 3, 3, 3, None);
        let mut o = map_obj("v.e9", ObjKind::Entrance, 1, 1, "Stairs");
        o.edge_id = Some("e9".into());
        dim.objects.push(o);
        let layers = Layers { sts: vec![], ins: vec![Layer { dim, barriers: IndexMap::new(), anchors: IndexMap::new() }] };
        let g = LogicGraph { time_flows: false, start: "a".into(), goal: ItemId::Victory.key(), locs: vec![], edges: vec![], checks: vec![], sources: vec![] };
        let (mut problems, mut realised) = (Vec::new(), IndexSet::new());
        verify(&layers, &g, &mut problems, &mut realised);
        assert_eq!(problems, ["Stairs in Cellar leads along e9, which the logic no longer has"]);
        assert!(realised.is_empty());
    }
}
