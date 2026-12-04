//! Port of `demo/src/gen/dungeon.ts`.
//! Place level -> rooms. A dungeon is the same lock-graph problem as the overworld, on a room
//! grid, with small keys added. Interiors live in their own dimension, so they can be any size.

use pcore::types::PlaceStyle;
use indexmap::{IndexMap, IndexSet};
use content::{fight, gate_for, is_passage, GateSpec, ItemId, ENEMIES, GATES, WEAPONS};
use pcore::req::NONE;
use pcore::rng::{child_seed, Rng};
use pcore::types::{CheckKind, GateKind, HKind, HMeta, ItemDef, ItemKey, ItemKind, LocId, ObjKind, Req};
use std::collections::{HashMap, HashSet};

use crate::blueprint::{hnode, meta_dim, Ctx, DoorBP, EdgeExtra, HId, IId, InteriorBP, ObjTpl, PId, Payload, PayloadKind, RoomBP, StairBP};
use crate::lockgraph::{build_lock_graph, LockGraphInput, LockGraphOutput};
use crate::slots::{rank_rooms, RoomRules, SlotFill};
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
pub fn single_room(ctx: &mut Ctx, id: &str, name: &str, style: PlaceStyle, seed: u32) -> PlaceResult {
    let node = hnode(ctx, id, HKind::Place, name, seed, meta_place(style.name(), id));
    let loc = ctx.loc(&format!("{id}.r0"), name, id, id);
    let room = RoomBP { cell: 0, loc: loc.clone(), objs: vec![], far: None, elev: None, dark: None, name: String::new() };
    // (the one room is the place: it has no name of its own)
    let rn = hnode(ctx, &loc, HKind::Room, "", child_seed(seed, "r0"), meta_dim(id));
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

/// `gloom`: how gloomy the dungeon's biome is (`content::BiomeDef::gloom`).
pub fn build_dungeon(ctx: &mut Ctx, id: &str, name: &str, seed: u32, payload: PId, gloom: f64) -> PlaceResult {
    let mut rng = Rng::new(seed);
    let pdata = ctx.payloads[payload].data.clone().unwrap();
    let scope = pdata.scope.clone().unwrap();
    let tool: Option<ItemKey> = pdata.tool.clone().flatten();
    let s = ctx.settings.clone();
    let caps = ctx.payloads[payload].caps.clone().unwrap_or_default();
    let key_def = |id: String, name: String, icon: &str, color: &str| ItemDef { id, name, kind: ItemKind::Key, icon: icon.into(), color: color.into(), container: None, base_cap: None, upgrades: None };
    let key = ctx.item(key_def(format!("key:{scope}"), format!("Small Key ({name})"), "⚷", "#d8d8e8"));
    let big = ctx.item(key_def(format!("bigkey:{scope}"), format!("Boss Key ({name})"), "♛", "#ffd24a"));

    // Floors: a dungeon either climbs or digs down. Every floor uses the same room grid, so a
    // staircase joins the room directly above to the room directly below.
    let rooms = s.dungeon_rooms as i32;
    let count = rng.range(rooms - 1, rooms + 1).max(2) as usize;
    let max_floors = (s.dungeon_floors as usize).min(count / 3).max(1);
    let nf = if max_floors > 1 { rng.range(max_floors as i32 - 1, max_floors as i32) as usize } else { 1 };
    let digs = rng.chance(0.6);
    let per = count.div_ceil(nf);
    // the room grid grows with the room count, leaving about a third of it empty for interesting shapes
    let gh = (per as f64 * 1.2).sqrt().ceil().max(2.0) as usize;
    let gw = ((per as f64 * 1.5) / gh as f64).ceil().max(2.0) as usize;
    let entry_cell = (gh - 1) * gw + rng.range((gw >> 2) as i32, (gw - 1 - (gw >> 2)) as i32) as usize;
    let dim_of = |f: usize| if f == 0 { id.to_owned() } else { format!("{id}.f{f}") };
    let rid = |f: usize, c: usize| format!("{}.r{c}", dim_of(f));
    let mut where_: IndexMap<String, Where> = IndexMap::new();
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut floor_cells: Vec<Vec<usize>> = Vec::new();
    let mut left = count as isize;
    for f in 0..nf {
        // (leaving at least a room for each floor still to come)
        let want = if f == nf - 1 { left } else { (left - (nf - 1 - f) as isize).min(per as isize) };
        let start = if f == 0 { entry_cell } else { *rng.pick(&floor_cells[f - 1]) };
        let cells = grow_blob(&mut rng, gw, gh, start, want.max(1) as usize);
        left -= cells.len() as isize;
        floor_cells.push(cells.clone());
        for &c in &cells {
            where_.insert(rid(f, c), Where { f, c });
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

    // The brief for the rooms: order of what must be found. Keys come before the doors they open.
    let p = |ctx: &mut Ctx, it: &str| {
        ctx.payloads.push(Payload::new(it, PayloadKind::Item, vec![it.to_owned()]));
        ctx.payloads.len() - 1
    };
    let keys = if s.small_keys == 0 { 0 } else { rng.range((s.small_keys as i32 - 1).max(1), s.small_keys as i32) };
    let mut payloads: Vec<PId> = Vec::new();
    // the first key comes before the tool, the rest after it
    if keys > 0 {
        payloads.push(p(ctx, &key));
    }
    if let Some(t) = &tool {
        payloads.push(p(ctx, t));
    }
    for _ in 1..keys {
        payloads.push(p(ctx, &key));
    }
    payloads.push(p(ctx, &big));
    ctx.payloads.push(Payload { terminal: Some(true), ..Payload::new("boss", PayloadKind::Boss, vec![ItemId::Medallion.key()]) });
    payloads.push(ctx.payloads.len() - 1);

    let mut inp = LockGraphInput::new(nodes, rid(0, entry_cell), candidates, caps.clone(), payloads, 0, 0.65);
    inp.lock_scope = Some(scope.clone());
    inp.depth_bias = Some(1.6);
    // (a light locks no way of a dungeon: a dungeon is dark by its theme, as one wing, see `dark_wing`)
    let lights = GATES.iter().filter(|(_, g)| is_passage(g.gate)).map(|(it, _)| it.key());
    inp.no_gate = Some(lights.chain((!s.time_doors).then(|| ItemId::Sundial.key())).collect());
    let mut lg = build_lock_graph(&mut rng, &inp, &mut ctx.payloads);

    // some open doorways are sealed until the room behind them is cleared: a lock made of enemies
    let mut sealed: HashSet<String> = HashSet::new();
    for le in lg.edges.iter_mut() {
        if le.gate != GateKind::Open || !rng.chance(0.45 * s.enemies.min(1.0)) {
            continue;
        }
        let mut owned: Vec<ItemKey> = caps.clone();
        owned.extend(lg.caps_at.get(&le.b).cloned().unwrap_or_default());
        let Some((req, ammo)) = WEAPONS.iter().find(|&&w| owned.iter().any(|o| *o == w)).and_then(|&w| fight(w)) else { continue };
        le.gate = GateKind::Foes;
        le.req = req;
        le.spends = ammo.map(ItemId::key);
        le.label = "Sealed until the room is cleared".into();
        sealed.insert(le.a.clone()); // the fight is on the near side of the door
    }
    // dead ends: a room that holds nothing and leads nowhere is filled, or pruned (never built).
    // Only rooms behind open doors are pruned, so every lock and seal keeps the room it guards.
    // (`dungeon_rooms` is the size of the grown grid blob; what is built is what is left.)
    let rules = RoomRules { keep: ((lg.order.len() as f64 * s.dungeon_keep).ceil() as usize).max(1), rupee_share: s.dungeon_rupee_rooms };
    let ranked = {
        let held = |n: &str| lg.assign.get(n).is_some_and(|a| !a.is_empty());
        rank_rooms(&mut Rng::new(child_seed(seed, "slots")), id, &lg, &held, &rules)
    };
    let pruned: HashSet<String> = ranked.iter().filter(|x| x.fill == SlotFill::Pruned).map(|x| x.node.clone()).collect();
    let fill_of: HashMap<String, SlotFill> = ranked.iter().map(|x| (x.node.clone(), x.fill)).collect();
    ctx.slots.extend(ranked);
    lg.order.retain(|r| !pruned.contains(r));
    lg.edges.retain(|e| !pruned.contains(&e.b));
    lg.unused.retain(|(a, b)| !pruned.contains(a) && !pruned.contains(b));
    // dark passages: a gloomy dungeon has a dark wing of the rooms that are built (see `dark_wing`).
    // Its mouth is the passage gate; every room of it is dark, lit by what opens that gate.
    let mut dark: HashMap<String, Req> = HashMap::new();
    if let Some(wing) = dark_wing(ctx, &mut Rng::new(child_seed(seed, "dark")), &lg, &caps, &sealed, s.dark_passages, gloom) {
        let le = &mut lg.edges[wing.mouth];
        le.gate = wing.light.gate;
        le.req = wing.light.req.clone();
        le.label = wing.light.label.clone();
        dark = wing.rooms.into_iter().map(|r| (r, wing.light.req.clone())).collect();
    }
    // a floor all of whose rooms were pruned is not built (they are the deepest: a floor is only
    // reached through the one before it)
    let nf = lg.order.iter().map(|r| where_[r].f + 1).max().unwrap_or(1);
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
    let foes: Vec<_> = ENEMIES.iter().filter(|e| e.haunts(PlaceStyle::Dungeon)).collect();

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
                ..InteriorBP::new(&dim_of(f), &fname, PlaceStyle::Dungeon, gw, gh, vec![])
            }
        })
        .collect();
    let mut room_idx: HashMap<String, usize> = HashMap::new();
    let mut entry: Option<(usize, usize)> = None; // (floor, room) of the entrance hall
    let mut children: Vec<HId> = Vec::new();
    for (i, r) in lg.order.iter().enumerate() {
        let Where { f, c: cell } = where_[r];
        let got: Vec<PId> = lg.assign.get(r).unwrap().clone();
        let is_boss = got.iter().any(|&g| ctx.payloads[g].kind == PayloadKind::Boss);
        // only a room that is something has a name: the way in, the boss's lair, the room that holds
        // the dungeon's treasure. The rest (a dark room too) are rooms of the dungeon, on their floor.
        let treasure = tool.as_ref().is_some_and(|t| got.iter().any(|&g| ctx.payloads[g].provides.contains(t)));
        let rname = if i == 0 {
            "Entrance hall"
        } else if is_boss {
            "Boss lair"
        } else if treasure {
            "Treasure vault"
        } else {
            ""
        };
        let floor_part = if nf > 1 { format!(" {}", floor_name(f)) } else { String::new() };
        let lname = if rname.is_empty() { format!("{name}{floor_part}") } else { format!("{name}{floor_part}: {rname}") };
        let loc = ctx.loc(r, &lname, r, &dim_of(f));
        let mut room = RoomBP { cell, loc: loc.clone(), objs: vec![], far: None, elev: None, dark: dark.get(r).cloned(), name: rname.into() };
        for &g in &got {
            let (it, gkind) = (ctx.payloads[g].provides[0].clone(), ctx.payloads[g].kind);
            let boss = gkind == PayloadKind::Boss;
            let ckind = if is_boss && boss { CheckKind::Boss } else { CheckKind::Chest };
            let c = ctx.check(&loc, &it, ckind, &if boss { format!("Boss of {name}") } else { format!("{name} chest") }, NONE);
            room.objs.push(ObjTpl { kind: if boss { ObjKind::Boss } else { ObjKind::Chest }, ..ObjTpl::chest(&c) });
        }
        if !is_boss {
            let n = f64::max(if sealed.contains(r) { 1.0 } else { 0.0 }, if i == 0 { 0.0 } else { (rng.next() * 2.0 * s.enemies + 0.5).floor().min(5.0) });
            let mut k = 0;
            while (k as f64) < n {
                let e = rng.weighted(&foes, |x| x.weight);
                room.objs.push(ObjTpl { enemy: Some(e.creature.name().into()), icon: Some(e.icon.into()), ..ObjTpl::new(format!("o.en.{r}.{k}"), ObjKind::Enemy, e.name) });
                k += 1;
            }
        }
        // a dead end holds something worth the walk (see `slots`)
        match fill_of.get(r) {
            Some(SlotFill::Heart) => {
                let c = ctx.check(&loc, ItemId::Heart, CheckKind::Chest, &format!("{name} side chest"), NONE);
                room.objs.push(ObjTpl::chest(&c));
            }
            Some(SlotFill::RupeeChest) => {
                let c = ctx.check(&loc, ItemId::Rupees, CheckKind::Chest, &format!("{name} rupee chest"), NONE);
                room.objs.push(ObjTpl::chest(&c));
            }
            Some(SlotFill::Rupees) => {
                let src = ctx.source(&loc, ItemId::Rupees, &format!("{name} pots (rupees)"), NONE);
                room.objs.push(ObjTpl::source(&src, "pot", "◆"));
            }
            _ => {}
        }
        let hname = if nf > 1 && !rname.is_empty() { format!("{}: {rname}", floor_name(f)) } else { rname.to_owned() };
        let meta = HMeta { dim: Some(dim_of(f)), tier: lg.tier.get(r).copied(), ..Default::default() };
        let rn = hnode(ctx, r, HKind::Room, &hname, child_seed(seed, r), meta);
        ctx.node_mut(rn).locs.push(loc);
        ctx.node_mut(rn).entry_caps = lg.caps_at.get(r).cloned().unwrap_or_default();
        ctx.node_mut(rn).provides = got.iter().map(|&g| ctx.payloads[g].provides[0].clone()).collect();
        ctx.node_mut(node).children.push(rn);
        children.push(rn);
        room_idx.insert(r.clone(), floors[f].rooms.len());
        entry.get_or_insert((f, floors[f].rooms.len()));
        floors[f].rooms.push(room);
    }

    let mut spent: IndexSet<ItemKey> = IndexSet::new();
    let mut reached: HashSet<usize> = HashSet::new();
    reached.insert(0);
    for le in &lg.edges {
        let e = ctx.edge(&le.a, &le.b, le.req.clone(), le.gate, EdgeExtra { lock: le.lock.clone(), ..Default::default() });
        let (a, b) = (where_[&le.a], where_[&le.b]);
        if a.f == b.f {
            floors[a.f].doors.push(DoorBP {
                edge_id: e.id.clone(),
                a: room_idx[&le.a],
                b: room_idx[&le.b],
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
                    room: room_idx[r],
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
            flight(b, a, &le.b, !reached.contains(&b.f)); // the first flight to reach a floor is its way back out
            reached.insert(b.f);
        }
        let need: Req = if le.lock.is_some() { Req::Has { item: key.clone(), n: None } } else { le.req.clone() };
        ctx.node_mut(node).edges.push(pcore::types::HEdge { a: le.a.clone(), b: le.b.clone(), req: need.clone(), gate: le.gate, one_way: None });
        if let Some(sp) = &le.spends {
            spent.insert(sp.clone());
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
    // (nor between rooms behind different dark rooms: a dark room and all behind it are only
    // reached through the one way in that asks for its light)
    let parent: HashMap<&str, &str> = lg.edges.iter().map(|e| (e.b.as_str(), e.a.as_str())).collect();
    let dark_line = |r: &str| -> Vec<String> {
        let (mut r, mut line) = (r, Vec::new());
        loop {
            if dark.contains_key(r) {
                line.push(r.to_owned());
            }
            let Some(&p) = parent.get(r) else { return line };
            r = p;
        }
    };
    for (a, b) in &lg.unused {
        let (wa, wb) = (where_[a], where_[b]);
        if wa.f == wb.f && lg.lock_depth.get(a) == lg.lock_depth.get(b) && dark_line(a) == dark_line(b) {
            floors[wa.f].loops.get_or_insert_with(Vec::new).push((room_idx[a], room_idx[b]));
        }
    }
    let entry_loc = floors[ef].rooms[er].loc.clone();
    let first = ctx.interiors.len();
    ctx.interiors.extend(floors);
    PlaceResult { interior: first, node, entry_loc }
}

/// A dungeon's dark wing: the way in that is its mouth (a passage gate, by index into the lock
/// graph's edges), the light that opens it, and the rooms of the wing, all of them dark.
struct DarkWing {
    mouth: usize,
    light: &'static GateSpec,
    rooms: Vec<String>,
}

/// The dark wing of a dungeon, if it has one. Darkness is the dungeon's theme before it is a
/// room's: the setting times the gloom of its biome is the chance that the dungeon has a wing at
/// all, and a gloomier dungeon has a bigger wing. The wing is one connected stretch of rooms: its
/// mouth is an open way into a room where the light is owned, and it grows on from the rooms in
/// it through the ways deeper in (whatever their own gates), so every dark room but the first is
/// entered from another dark room, and none is reached before the light. A dark room is the gate
/// (it is dark, its doorways are plain doorways), so it holds no boss and is never the way back to
/// the entrance.
fn dark_wing(ctx: &Ctx, rng: &mut Rng, lg: &LockGraphOutput, caps: &[ItemKey], sealed: &HashSet<String>, setting: f64, gloom: f64) -> Option<DarkWing> {
    let chance = setting * gloom;
    if chance <= 0.0 || !rng.chance(chance.min(1.0)) {
        return None;
    }
    let boss = |r: &str| lg.assign.get(r).is_some_and(|g| g.iter().any(|&g| ctx.payloads[g].kind == PayloadKind::Boss));
    let light_at = |r: &str| {
        let owned = |it: &ItemId| caps.iter().chain(lg.caps_at.get(r).into_iter().flatten()).any(|o| *o == *it);
        GATES.iter().find(|(it, g)| is_passage(g.gate) && owned(it)).map(|(_, g)| g)
    };
    // (the ways on from a room of the wing)
    let on_from = |r: &str| -> Vec<usize> { (0..lg.edges.len()).filter(|&k| lg.edges[k].a == r && !boss(&lg.edges[k].b)).collect() };
    let mouths: Vec<usize> = (0..lg.edges.len())
        .filter(|&k| {
            let le = &lg.edges[k];
            le.gate == GateKind::Open && le.lock.is_none() && !boss(&le.b) && !sealed.contains(&le.b) && light_at(&le.b).is_some()
        })
        .collect();
    // (a mouth the wing can grow from, where there is one)
    let roomy: Vec<usize> = mouths.iter().copied().filter(|&k| !on_from(&lg.edges[k].b).is_empty()).collect();
    let &mouth = rng.pick_opt(if roomy.is_empty() { &mouths } else { &roomy })?;
    let share = (0.12 + 0.12 * gloom.min(3.0)) * (0.75 + 0.5 * rng.next());
    let size = ((lg.order.len() as f64 * share).round() as usize).max(2);
    let mut rooms = vec![lg.edges[mouth].b.clone()];
    let mut front = on_from(&rooms[0]);
    while rooms.len() < size && !front.is_empty() {
        let k = front.swap_remove(rng.range(0, front.len() as i32 - 1) as usize);
        rooms.push(lg.edges[k].b.clone());
        front.extend(on_from(&lg.edges[k].b));
    }
    Some(DarkWing { mouth, light: light_at(&rooms[0]).unwrap(), rooms })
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
