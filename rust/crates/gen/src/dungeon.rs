//! Port of `demo/src/gen/dungeon.ts`.
//! Place level -> rooms. A dungeon is the same lock-graph problem as the overworld, on a room
//! grid, with small keys added. Interiors live in their own dimension, so they can be any size.

use jsnum::{math, JsMap, JsSet};
use content::{gate_for, ENEMIES, WEAPONS};
use pcore::req::{has, use_, NONE};
use pcore::rng::{child_seed, Rng};
use pcore::types::{CheckKind, GateKind, HKind, HMeta, ItemDef, ItemId, ItemKind, LocId, ObjKind, Req};

use crate::blueprint::{hnode, meta_dim, Ctx, DoorBP, EdgeExtra, HId, IId, InteriorBP, ObjTpl, PId, Payload, PayloadKind, RoomBP, StairBP};
use crate::lockgraph::{build_lock_graph, LockGraphInput};
use crate::spatial::{grow_blob, neighbours};

pub struct PlaceResult {
    pub interior: IId,
    pub node: HId,
    pub entry_loc: LocId,
}

/// `{ placeKind, dim }`
fn meta_place(kind: &str, dim: &str) -> HMeta {
    HMeta { place_kind: Some(kind.into()), dim: Some(dim.into()), ..Default::default() }
}

/// A one-room interior: cave, house, shop, sanctum. (`room` of the TS result is
/// `ctx.interiors[interior].rooms[0]`.)
pub fn single_room(ctx: &mut Ctx, id: &str, name: &str, style: &str, seed: u32) -> PlaceResult {
    let node = hnode(ctx, id, HKind::Place, name, seed, meta_place(style, id));
    let loc = ctx.loc(&format!("{id}.r0"), name, id, id);
    let room = RoomBP { cell: 0, loc: loc.clone(), objs: vec![], far: None, elev: None };
    let rn = hnode(ctx, &loc, HKind::Room, name, child_seed(seed, "r0"), meta_dim(id));
    ctx.node_mut(rn).locs.push(loc.clone());
    ctx.node_mut(node).children.push(rn);
    ctx.interiors.push(InteriorBP::new(id, name, style, 1, 1, vec![room]));
    PlaceResult { interior: ctx.interiors.len() - 1, node, entry_loc: loc }
}

/// `{ f, c }`: a room's floor and cell
#[derive(Clone, Copy)]
struct Where {
    f: usize,
    c: usize,
}

pub fn build_dungeon(ctx: &mut Ctx, id: &str, name: &str, seed: u32, payload: PId) -> PlaceResult {
    let mut rng = Rng::new(seed);
    let pdata = ctx.payloads[payload].data.clone().unwrap();
    let scope = pdata.scope.clone().unwrap();
    let tool: Option<ItemId> = pdata.tool.clone().flatten();
    let s = ctx.settings.clone();
    let caps = ctx.payloads[payload].caps.clone().unwrap_or_default();
    let key_def = |id: String, name: String, icon: &str, color: &str| ItemDef { id, name, kind: ItemKind::Key, icon: icon.into(), color: color.into(), container: None, base_cap: None, upgrades: None };
    let key = ctx.item(key_def(format!("key:{scope}"), format!("Small Key ({name})"), "⚷", "#d8d8e8"));
    let big = ctx.item(key_def(format!("bigkey:{scope}"), format!("Boss Key ({name})"), "♛", "#ffd24a"));

    // Floors: a dungeon either climbs or digs down. Every floor uses the same room grid, so a
    // staircase joins the room directly above to the room directly below.
    let count = math::max(2.0, f64::from(rng.range(s.dungeon_rooms as i32 - 1, s.dungeon_rooms as i32 + 1)));
    let max_floors = math::max(1.0, math::min(s.dungeon_floors, math::floor(count / 3.0)));
    let ff = if max_floors > 1.0 { f64::from(rng.range((max_floors as i32 - 1).max(1), max_floors as i32)) } else { 1.0 };
    let digs = rng.chance(0.6);
    let per = math::ceil(count / ff);
    // the room grid grows with the room count, leaving about a third of it empty for interesting shapes
    let gh = math::max(2.0, math::ceil(math::sqrt(per * 1.2))) as usize;
    let gw = math::max(2.0, math::ceil((per * 1.5) / gh as f64)) as usize;
    let entry_cell = (gh - 1) * gw + rng.range((gw >> 2) as i32, (gw - 1 - (gw >> 2)) as i32) as usize;
    let dim_of = |f: usize| if f == 0 { id.to_owned() } else { format!("{id}.f{f}") };
    let rid = |f: usize, c: usize| format!("{}.r{c}", dim_of(f));
    let mut where_: JsMap<String, Where> = JsMap::new();
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut floor_cells: Vec<Vec<usize>> = Vec::new();
    let nf = ff as usize;
    let mut left = count;
    for f in 0..nf {
        let want = if f == nf - 1 { left } else { math::min(left - (ff - 1.0 - f as f64), per) };
        let start = if f == 0 { entry_cell } else { *rng.pick(&floor_cells[f - 1]) };
        let cells = grow_blob(&mut rng, gw, gh, start, math::max(1.0, want));
        left -= cells.len() as f64;
        floor_cells.push(cells.clone());
        for &c in &cells {
            where_.set(rid(f, c), Where { f, c });
        }
        for &c in &cells {
            for n in neighbours(gw, gh, c) {
                if n > c && cells.contains(&n) {
                    candidates.push((rid(f, c), rid(f, n)));
                }
            }
        }
        if f == 0 {
            continue;
        }
        // stairs: where the floor was started from, and sometimes a second flight elsewhere
        let shared: Vec<usize> = cells.iter().copied().filter(|&c| c != start && floor_cells[f - 1].contains(&c)).collect();
        let mut flights = vec![start];
        if !shared.is_empty() && rng.chance(0.5) {
            flights.push(*rng.pick(&shared));
        }
        for c in flights {
            candidates.push((rid(f - 1, c), rid(f, c)));
        }
    }
    let nodes: Vec<String> = where_.keys().cloned().collect();
    let floor_name = |f: usize| {
        if nf == 1 {
            String::new()
        } else if digs {
            if f == 0 {
                "1F".to_owned()
            } else {
                format!("B{f}")
            }
        } else {
            format!("{}F", f + 1)
        }
    };

    // The brief for the rooms: order of what must be found. Keys come before the doors they open.
    let p = |ctx: &mut Ctx, it: &str| {
        ctx.payloads.push(Payload::new(it, PayloadKind::Item, vec![it.to_owned()]));
        ctx.payloads.len() - 1
    };
    let mut keys = if s.small_keys == 0.0 { 0.0 } else { f64::from(rng.range((s.small_keys as i32 - 1).max(1), s.small_keys as i32)) };
    let mut payloads: Vec<PId> = Vec::new();
    let k0 = keys;
    keys -= 1.0;
    if k0 > 0.0 {
        payloads.push(p(ctx, &key));
    }
    if let Some(t) = &tool {
        payloads.push(p(ctx, t));
    }
    loop {
        let k = keys;
        keys -= 1.0;
        if k <= 0.0 {
            break;
        }
        payloads.push(p(ctx, &key));
    }
    payloads.push(p(ctx, &big));
    ctx.payloads.push(Payload { terminal: Some(true), ..Payload::new("boss", PayloadKind::Boss, vec!["medallion".into()]) });
    payloads.push(ctx.payloads.len() - 1);

    let mut inp = LockGraphInput::new(nodes, rid(0, entry_cell), candidates, caps.clone(), payloads, 0.0, 0.65);
    inp.lock_scope = Some(scope.clone());
    inp.depth_bias = Some(1.6);
    inp.no_gate = if s.time_doors { None } else { Some(["sundial".to_owned()].into_iter().collect()) };
    let mut lg = build_lock_graph(&mut rng, &inp, &mut ctx.payloads);

    // some open doorways are sealed until the room behind them is cleared: a lock made of enemies
    let mut sealed: JsSet<String> = JsSet::new();
    for le in lg.edges.iter_mut() {
        if le.gate != GateKind::Open || !rng.chance(0.45 * math::min(1.0, s.enemies)) {
            continue;
        }
        let mut owned: Vec<ItemId> = caps.clone();
        owned.extend(lg.caps_at.get(&le.b).cloned().unwrap_or_default());
        let Some(weapon) = WEAPONS.iter().find(|x| owned.iter().any(|o| o == **x)) else { continue };
        let ammo = match *weapon {
            "bow" => Some("arrows"),
            "bombBag" => Some("bombs"),
            _ => None,
        };
        le.gate = GateKind::Foes;
        le.req = match ammo {
            Some(a) => use_(a, None),
            None => has(weapon, None),
        };
        le.spends = ammo.map(str::to_owned);
        le.label = "Sealed until the room is cleared".into();
        sealed.add(le.a.clone()); // the fight is on the near side of the door
    }
    let foes: Vec<_> = ENEMIES.iter().filter(|e| e.biomes.contains(&"dungeon")).collect();

    let node = hnode(ctx, id, HKind::Place, name, seed, meta_place("dungeon", id));
    let mut floors: Vec<InteriorBP> = (0..nf)
        .map(|f| {
            let fname = if nf == 1 { name.to_owned() } else { format!("{name}, {}", floor_name(f)) };
            InteriorBP {
                group: Some(id.into()),
                floor: Some(f as f64),
                floor_name: Some(floor_name(f)),
                stairs: Some(vec![]),
                heights: Some(s.cave_heights),
                ..InteriorBP::new(&dim_of(f), &fname, "dungeon", gw, gh, vec![])
            }
        })
        .collect();
    let mut room_idx: JsMap<String, usize> = JsMap::new();
    let mut entry: Option<(usize, usize)> = None; // (floor, room) of the entrance hall
    let mut children: Vec<HId> = Vec::new();
    for (i, r) in lg.order.iter().enumerate() {
        let Where { f, c: cell } = *where_.get(r).unwrap();
        let got: Vec<PId> = lg.assign.get(r).unwrap().clone();
        let is_boss = got.iter().any(|&g| ctx.payloads[g].kind == PayloadKind::Boss);
        let rname = if i == 0 {
            "Entrance hall".to_owned()
        } else if is_boss {
            "Boss lair".to_owned()
        } else {
            format!("Chamber {i}")
        };
        let floor_part = if nf > 1 { format!(" {}", floor_name(f)) } else { String::new() };
        let loc = ctx.loc(r, &format!("{name}{floor_part}: {rname}"), r, &dim_of(f));
        let mut room = RoomBP { cell, loc: loc.clone(), objs: vec![], far: None, elev: None };
        for &g in &got {
            let (it, gkind) = (ctx.payloads[g].provides[0].clone(), ctx.payloads[g].kind);
            let boss = gkind == PayloadKind::Boss;
            let ckind = if is_boss && boss { CheckKind::Boss } else { CheckKind::Chest };
            let c = ctx.check(&loc, &it, ckind, &if boss { format!("Boss of {name}") } else { format!("{name} chest") }, NONE);
            room.objs.push(ObjTpl { kind: if boss { ObjKind::Boss } else { ObjKind::Chest }, ..ObjTpl::chest(&c) });
        }
        if !is_boss {
            let n = math::max(if sealed.has(r) { 1.0 } else { 0.0 }, if i == 0 { 0.0 } else { math::min(5.0, math::round(rng.next() * 2.0 * s.enemies)) });
            let mut k = 0;
            while (k as f64) < n {
                let e = rng.weighted(&foes, |x| x.weight);
                room.objs.push(ObjTpl { enemy: Some(e.id.into()), icon: Some(e.icon.into()), ..ObjTpl::new(format!("o.en.{r}.{k}"), ObjKind::Enemy, e.name) });
                k += 1;
            }
        }
        if got.is_empty() && i > 0 && rng.chance(0.5) {
            let c = ctx.check(&loc, "heart", CheckKind::Chest, &format!("{name} side chest"), NONE);
            room.objs.push(ObjTpl::chest(&c));
        }
        let hname = if nf > 1 { format!("{}: {rname}", floor_name(f)) } else { rname };
        let meta = HMeta { dim: Some(dim_of(f)), tier: lg.tier.get(r).copied(), ..Default::default() };
        let rn = hnode(ctx, r, HKind::Room, &hname, child_seed(seed, r), meta);
        ctx.node_mut(rn).locs.push(loc);
        ctx.node_mut(rn).entry_caps = lg.caps_at.get(r).cloned().unwrap_or_default();
        ctx.node_mut(rn).provides = got.iter().map(|&g| ctx.payloads[g].provides[0].clone()).collect();
        ctx.node_mut(node).children.push(rn);
        children.push(rn);
        room_idx.set(r.clone(), floors[f].rooms.len());
        entry.get_or_insert((f, floors[f].rooms.len()));
        floors[f].rooms.push(room);
    }

    let mut spent: JsSet<ItemId> = JsSet::new();
    let mut reached: JsSet<usize> = JsSet::new();
    reached.add(0);
    for le in &lg.edges {
        let e = ctx.edge(&le.a, &le.b, le.req.clone(), le.gate, EdgeExtra { lock: le.lock.clone(), ..Default::default() });
        let (a, b) = (*where_.get(&le.a).unwrap(), *where_.get(&le.b).unwrap());
        if a.f == b.f {
            floors[a.f].doors.push(DoorBP {
                edge_id: e.id.clone(),
                a: *room_idx.get(&le.a).unwrap(),
                b: *room_idx.get(&le.b).unwrap(),
                gate: le.gate,
                req: le.req.clone(),
                label: le.label.clone(),
            });
        } else {
            // a staircase: one flight, seen from both floors. Deeper means down in a dungeon that digs.
            let slot = (a.f.min(b.f) % 2) as f64;
            let label = if le.gate == GateKind::Open { "Stairs".to_owned() } else { format!("Stairs ({})", lower_first(&le.label)) };
            let mut flight = |from: Where, to: Where, r: &str, home: bool| {
                floors[from.f].stairs.as_mut().unwrap().push(StairBP {
                    edge_id: e.id.clone(),
                    room: *room_idx.get(r).unwrap(),
                    to: dim_of(to.f),
                    up: if digs { to.f < from.f } else { to.f > from.f },
                    gate: le.gate,
                    req: le.req.clone(),
                    label: label.clone(),
                    slot,
                    home,
                })
            };
            flight(a, b, &le.a, false);
            flight(b, a, &le.b, !reached.has(&b.f)); // the first flight to reach a floor is its way back out
            reached.add(b.f);
        }
        let need: Req = if le.lock.is_some() { Req::Has { item: key.clone(), n: None } } else { le.req.clone() };
        ctx.node_mut(node).edges.push(pcore::types::HEdge { a: le.a.clone(), b: le.b.clone(), req: need.clone(), gate: le.gate, one_way: None });
        if let Some(sp) = &le.spends {
            spent.add(sp.clone());
        }
        let child = *children.iter().find(|&&c| ctx.node(c).id == le.b).unwrap();
        ctx.node_mut(child).needs = need;
    }
    // No deadlock: whatever this dungeon makes you spend, its first room gives back for free.
    let (ef, er) = entry.unwrap();
    for it in spent.iter() {
        let loc = floors[ef].rooms[er].loc.clone();
        let label = format!("Pots ({})", ctx.items.get(it).unwrap().name);
        let src = ctx.source(&loc, it, &label, NONE);
        let icon = ctx.items.get(it).unwrap().icon.clone();
        floors[ef].rooms[er].objs.push(ObjTpl::source(&src, "pot", &icon));
    }
    // optional loops: unused room adjacencies on one floor become shortcut candidates, verified later
    // (only between rooms on the same side of every locked door, so key logic is untouched)
    for (a, b) in &lg.unused {
        let (wa, wb) = (*where_.get(a).unwrap(), *where_.get(b).unwrap());
        if wa.f == wb.f && lg.lock_depth.get(a) == lg.lock_depth.get(b) {
            floors[wa.f].loops.get_or_insert_with(Vec::new).push((*room_idx.get(a).unwrap(), *room_idx.get(b).unwrap()));
        }
    }
    let entry_loc = floors[ef].rooms[er].loc.clone();
    let first = ctx.interiors.len();
    ctx.interiors.extend(floors);
    PlaceResult { interior: first, node, entry_loc }
}

/// `s.charAt(0).toLowerCase() + s.slice(1)`
pub fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `{ req, label }` of the gate an item opens.
pub fn describe_gate(item: &str) -> (Req, String) {
    match gate_for(item) {
        Some(g) => (g.req, g.label),
        None => (NONE, "Open".into()),
    }
}
