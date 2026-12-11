//! Port of `demo/src/gen/regions.ts`.
//! World level -> regions -> places. One routine for overworld, underworld and sky.
//! (`realise`, `elderGift` and `placeItem`, which turn payloads into places, are in `places.rs`.)

use content::ItemId;
use pcore::types::{BiomeId, PlaceStyle};
use content::{is_passage, GateSpec, BIOMES};
use pcore::req::{any, has, use_, NONE};
use pcore::rng::{child_seed, Rng};
use pcore::types::{DimId, DimKind, Edge, GateKind, HEdge, HKind, HMeta, ItemKey, Req};
use std::collections::{HashMap, HashSet};

use crate::blueprint::{hnode, meta_dim, Ctx, DoorBP, EdgeExtra, ExitBP, Feature, HId, InteriorBP, ObjTpl, OpeningBP, PId, RegionBP, RegionId, RoomBP, StackBP};
use crate::lockgraph::{build_lock_graph, LockGraphInput, LockGraphOutput};
use crate::places::realise;
use crate::spatial::{Fill, Partition, River};

/// `{ biome, elev, name, color }`: how a region looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub biome: BiomeId,
    pub elev: f64,
    pub name: String,
    pub color: String,
}

/// islands: region pairs that can be joined over the water, with the ocean filler they share
pub struct SeaSpec {
    pub pairs: Vec<(usize, usize, usize)>,
    pub needs: Option<ItemKey>,
}

/// `afterGraph(stack, lg)`, given the stack's index in `ctx.stacks`
pub type AfterGraph<'a> = &'a mut dyn FnMut(&mut Ctx, usize, &LockGraphOutput);

pub struct StackSpec<'a> {
    pub id: DimId,
    pub kind: DimKind,
    pub name: String,
    pub stack: i8,
    pub part: Partition,
    pub seed: u32,
    pub payloads: Vec<PId>,
    pub entry_region: usize,
    pub entry_caps: Vec<ItemKey>,
    pub entry_payloads: usize,
    pub theme: &'a dyn Fn(usize) -> Theme,
    pub rivers: Option<Vec<River>>,
    pub fill: Option<Fill>,
    /** islands: region pairs that can be joined over the water, with the ocean filler they share */
    pub sea: Option<SeaSpec>,
    /** called once the graph is known and before anything is placed: last chance to re-theme a region (gets the stack's index) */
    pub after_graph: Option<AfterGraph<'a>>,
    /** a portal payload landed in `region`: build the sub-world and connect it */
    pub on_portal: &'a mut dyn FnMut(&mut Ctx, RegionId, PId) -> Result<(), String>,
}

fn likes_of(biome: BiomeId) -> &'static [ItemId] {
    BIOMES.iter().find(|b| b.id == biome).map_or(&[], |b| b.likes)
}

/// `buildStack`: returns the stack's index in `ctx.stacks`.
pub fn build_stack(ctx: &mut Ctx, spec: StackSpec) -> Result<usize, String> {
    let StackSpec { id: sid, kind, name: sname, stack: snum, part, seed, payloads, entry_region, entry_caps, entry_payloads, theme, rivers, fill, sea, after_graph, on_portal } = spec;
    let mut rng = Rng::new(seed);
    let world = hnode(ctx, &sid, HKind::World, &sname, seed, meta_dim(&sid));
    let si = ctx.stacks.len();
    ctx.stacks.push(StackBP {
        id: sid.clone(),
        kind,
        name: sname.clone(),
        stack: snum,
        part: part.clone(),
        entry: entry_region,
        regions: vec![],
        openings: vec![],
        hnode: world,
        fill,
        rivers,
        unused: None,
    });

    let nreg = part.regions.len();
    for idx in 0..nreg {
        let th = theme(idx);
        let id = format!("{sid}{idx}");
        let meta = HMeta { biome: Some(th.biome), elev: Some(th.elev), dim: Some(sid.clone()), ..Default::default() };
        let node = hnode(ctx, &id, HKind::Region, &th.name, child_seed(seed, &id), meta);
        let l = ctx.loc(&id, &th.name, &id, &sid);
        ctx.node_mut(node).locs.push(l);
        // On a small island the approach to the pier and the cliff feet use
        // much of the room. Keep major buildings on a larger landing.
        let screens = &part.regions[idx];
        let island = sea.is_some() && !part.adj.iter().any(|e| e.a == idx || e.b == idx);
        let small_island = island && !screens.iter().any(|&sc| {
            sc % part.gw + 1 < part.gw && [sc + 1, sc + part.gw, sc + part.gw + 1].iter().all(|j| screens.contains(j))
        });
        // A native region can span screens yet be a thin shore round its ponds or a strip between
        // cliffs: what it can hold is the ground the tile pass leaves it, not its screens.
        let thin = kind == DimKind::Overworld
            && idx != entry_region
            && ctx.landscape.as_ref().is_some_and(|t| t.room[idx] < crate::landscape::playable::PLACE_ROOM);
        let barren = nreg > 1 && (part.regions[idx].len() <= 1 || small_island || thin);
        ctx.stacks[si].regions.push(RegionBP { id, idx, stack: si, biome: th.biome, elev: th.elev, name: th.name, color: th.color, hnode: node, feats: vec![], barren, blocky: None, screens: part.regions[idx].len() });
    }
    let rid = |i: usize| RegionId { stack: si, idx: i };
    let by_id: HashMap<String, usize> = ctx.stacks[si].regions.iter().map(|r| (r.id.clone(), r.idx)).collect();
    // the sea between two regions, either way round
    let mut sea_of: HashMap<(usize, usize), usize> = HashMap::new();
    if let Some(s) = &sea {
        for &(a, b, f) in &s.pairs {
            sea_of.insert((a, b), f);
            sea_of.insert((b, a), f);
        }
    }

    // region graph: only regions that touch may be connected
    let regions = &ctx.stacks[si].regions;
    let biome_of: HashMap<String, BiomeId> = regions.iter().map(|r| (r.id.clone(), r.biome)).collect();
    let likes = |a: &str, b: &str| -> Vec<ItemKey> { likes_of(biome_of[a]).iter().chain(likes_of(biome_of[b])).map(|i| i.key()).collect() };
    let mut inp = LockGraphInput::new(
        regions.iter().map(|r| r.id.clone()).collect(),
        regions[entry_region].id.clone(),
        part.adj.iter().map(|a| (regions[a.a].id.clone(), regions[a.b].id.clone())).collect(),
        entry_caps,
        payloads,
        entry_payloads,
        1.0 - ctx.settings.lock_density,
    );
    inp.no_gate = if ctx.settings.time_doors { None } else { Some([ItemId::Sundial.key()].into_iter().collect()) };
    inp.depth_bias = Some(ctx.settings.linearity);
    inp.likes = Some(&likes);
    inp.barren = Some(regions.iter().filter(|r| r.barren).map(|r| r.id.clone()).collect::<HashSet<String>>());
    // a dark passage is a tunnel: it needs ground under the border, room for a mouth either side,
    // and tunnels at all
    let roomy: HashSet<String> = regions.iter().filter(|r| !r.barren).map(|r| r.id.clone()).collect();
    let tunnels = ctx.settings.tunnels > 0.0;
    let dug = |a: &str, b: &str| tunnels && kind != DimKind::Sky && roomy.contains(a) && roomy.contains(b);
    inp.passage_ok = Some(&dug);
    if let Some(s) = &sea {
        inp.sea_candidates = Some(s.pairs.iter().map(|&(a, b, _)| (regions[a].id.clone(), regions[b].id.clone())).collect());
        inp.sea_needs = s.needs.clone();
    }
    let lg = build_lock_graph(&mut rng, &inp, &mut ctx.payloads);
    // the dead ends of the region graph: filled once everything else is placed (`fill_region_slots`)
    let slots = crate::slots::census(&sid, &lg, &|n: &str| lg.assign.get(n).is_some_and(|a| !a.is_empty()));
    ctx.slots.extend(slots);
    if let Some(f) = after_graph {
        f(ctx, si, &lg);
    }
    for le in &lg.edges {
        let a = rid(*by_id.get(&le.a).unwrap());
        let b = rid(*by_id.get(&le.b).unwrap());
        let gate = GateSpec { gate: le.gate, req: le.req.clone(), spends: le.spends.clone(), label: le.label.clone() };
        let sea_edge = le.sea == Some(true);
        let separated = kind == DimKind::Overworld && ctx.landscape.as_ref().is_some_and(|t| t.tunnels.contains(&(a.idx.min(b.idx), a.idx.max(b.idx))));
        if !sea_edge && (is_passage(le.gate) || separated || kind != DimKind::Sky && !ctx.region(a).barren && !ctx.region(b).barren && rng.chance(ctx.settings.tunnels)) {
            // not a gap in the border but a cave under it, with a mouth on either side and the gate inside
            tunnel(ctx, &mut rng, a, b, &gate);
            let he = HEdge { a: ctx.region(a).id.clone(), b: ctx.region(b).id.clone(), req: le.req.clone(), gate: le.gate, one_way: None };
            ctx.node_mut(world).edges.push(he);
            ctx.rnode(b).needs = le.req.clone();
            if let Some(sp) = &le.spends {
                local_source(ctx, a, sp);
                local_source(ctx, b, sp);
            }
            continue;
        }
        if sea_edge {
            // over the water: a pier on each shore, both on the same sea
            let f = sea_of[&(a.idx, b.idx)];
            sea_dock(ctx, a, f, &mut rng);
            let req = sea_dock(ctx, b, f, &mut rng).req;
            ctx.rnode(b).needs = req;
            continue;
        }
        let (aid, bid) = (ctx.region(a).id.clone(), ctx.region(b).id.clone());
        let e = ctx.edge(&aid, &bid, le.req.clone(), le.gate, EdgeExtra::default());
        ctx.stacks[si].openings.push(OpeningBP { edge_id: e.id, a: a.idx, b: b.idx, gate: le.gate, req: le.req.clone(), label: le.label.clone(), one_way: None, optional: None });
        ctx.node_mut(world).edges.push(HEdge { a: aid, b: bid, req: le.req.clone(), gate: le.gate, one_way: None });
        ctx.rnode(b).needs = le.req.clone();
        if let Some(sp) = &le.spends {
            // loops may let the player arrive from either side, so both sides get a refill
            local_source(ctx, a, sp);
            local_source(ctx, b, sp);
        }
    }
    ctx.stacks[si].unused = Some(lg.unused.clone());

    // each region turns its payloads into places, in progression order
    for r in &lg.order {
        let region = rid(*by_id.get(r).unwrap());
        let n = ctx.region(region).hnode;
        ctx.node_mut(n).entry_caps = lg.caps_at.get(r).cloned().unwrap_or_default();
        ctx.node_mut(n).meta.tier = lg.tier.get(r).copied();
        ctx.node_mut(world).children.push(n);
        let mut prng = Rng::new(ctx.node(n).seed);
        for &p in lg.assign.get(r).unwrap() {
            realise(ctx, &mut prng, region, p, &mut *on_portal)?;
        }
    }
    Ok(si)
}

/// A cave with two mouths: in at `a`, out at `b`. Two or three chambers in a row; one passage
/// between them carries the gate. Where the regions lie at different heights the tunnel climbs.
/// A dark passage (`is_passage`) is the middle of three chambers: both ways into it ask for the
/// light, and it is dark until the light is owned.
pub fn tunnel(ctx: &mut Ctx, rng: &mut Rng, a: RegionId, b: RegionId, gate: &GateSpec) {
    let (ra, rb) = (ctx.region(a).clone(), ctx.region(b).clone());
    let aseed = ctx.node(ra.hnode).seed;
    let id = format!("{}.{}", ra.id, ctx.uid("tunnel"));
    let name = format!("Tunnel, {} to {}", ra.name, rb.name);
    let n = rng.range(2, 3) as usize;
    let passage = is_passage(gate.gate);
    let n = if passage { 3 } else { n };
    let node = hnode(ctx, &id, HKind::Place, &name, child_seed(aseed, &id), HMeta { place_kind: Some("tunnel".into()), dim: Some(id.clone()), ..Default::default() });
    ctx.node_mut(node).needs = gate.req.clone();
    // heights: from one mouth's level to the other's; a level tunnel may still hump in the middle.
    // (At most two levels apart: the walls stand a level above the highest floor, and a wall more than
    // three levels above the lowest would have a face deeper than the drawing looks for lower ground.)
    let base = ra.elev.min(rb.elev);
    let ea = (ra.elev - base).min(2.0);
    let eb = (rb.elev - base).min(2.0);
    let heights = ctx.settings.cave_heights;
    let hump = if heights && ea == eb && n == 3 && rng.chance(0.5) { 1.0 } else { 0.0 };
    let mut rooms: Vec<RoomBP> = Vec::new();
    for k in 0..n {
        let part = if k == 0 {
            format!("{} end", ra.name)
        } else if k == n - 1 {
            format!("{} end", rb.name)
        } else {
            String::new() // (the way through has no name of its own, dark or not)
        };
        let lid = format!("{id}.r{k}");
        let loc = ctx.loc(&lid, &if part.is_empty() { name.clone() } else { format!("{name}: {part}") }, &lid, &id);
        let rn = hnode(ctx, &loc, HKind::Room, &part, child_seed(aseed, &loc), meta_dim(&id));
        ctx.node_mut(rn).locs.push(loc.clone());
        ctx.node_mut(node).children.push(rn);
        let elev = if heights { (ea + ((eb - ea) * k as f64) / (n - 1) as f64 + 0.5).floor() + if k == 1 { hump } else { 0.0 } } else { 0.0 };
        let dark = (passage && k == 1).then(|| gate.req.clone());
        rooms.push(RoomBP { cell: k, loc, objs: vec![], far: None, elev: Some(elev), dark, name: part });
    }
    let lava = molten(ctx, a) || molten(ctx, b);
    let mut interior = InteriorBP { heights: Some(heights), lava: Some(lava), ..InteriorBP::new(&id, &name, PlaceStyle::Cave, n, 1, rooms) };
    let gated = rng.int(n - 1);
    for k in 0..n - 1 {
        let open = GateSpec { gate: GateKind::Open, req: NONE, spends: None, label: "Open passage".into() };
        let g = if k == gated || passage { gate.clone() } else { open };
        let e = ctx.edge(&interior.rooms[k].loc.clone(), &interior.rooms[k + 1].loc.clone(), g.req.clone(), g.gate, EdgeExtra::default());
        interior.doors.push(DoorBP { edge_id: e.id.clone(), a: k, b: k + 1, gate: g.gate, req: g.req.clone(), label: g.label.clone() });
        ctx.node_mut(node).edges.push(HEdge { a: e.a.clone(), b: e.b.clone(), req: g.req.clone(), gate: g.gate, one_way: None });
        // what the gate spends, the chambers on both sides of it give back
        if let (true, Some(sp)) = (k == gated, &gate.spends) {
            for room in [k, k + 1] {
                let label = format!("Pots ({})", ctx.items.get(sp).unwrap().name);
                let s = ctx.source(&interior.rooms[room].loc.clone(), sp, &label, NONE);
                let icon = ctx.items.get(sp).unwrap().icon.clone();
                interior.rooms[room].objs.push(ObjTpl::source(&s, "pot", &icon));
            }
        }
    }
    let ea0 = ctx.edge(&ra.id, &interior.rooms[0].loc.clone(), NONE, GateKind::Portal, EdgeExtra::default());
    let eb0 = ctx.edge(&rb.id, &interior.rooms[n - 1].loc.clone(), NONE, GateKind::Portal, EdgeExtra::default());
    interior.entrance_edge = ea0.id.clone();
    interior.exits = Some(vec![ExitBP { edge_id: eb0.id.clone(), room: n - 1 }]);
    ctx.interiors.push(interior);
    let ii = ctx.interiors.len() - 1;
    ctx.region_mut(a).feats.push(Feature::Entrance { edge_id: ea0.id, style: PlaceStyle::Cave, label: format!("Tunnel to {}", rb.name), req: NONE, interior: ii });
    ctx.region_mut(b).feats.push(Feature::Entrance { edge_id: eb0.id, style: PlaceStyle::Cave, label: format!("Tunnel to {}", ra.name), req: NONE, interior: ii });
    ctx.rnode(a).children.push(node);
}

/// The pier that joins `region` to the sea `filler`. Unlike a dock that is only built where it
/// happens to fit, this one is an edge of the graph: an island hangs on it, so the map must build it.
/// Without a Boat in the world a ferryman works every such pier.
pub fn sea_dock(ctx: &mut Ctx, region: RegionId, filler: usize, rng: &mut Rng) -> Edge {
    let built = ctx.region(region).feats.iter().find_map(|f| match f {
        Feature::Dock { filler: x, edge_id: Some(e), .. } if *x == filler && !e.is_empty() => Some(e.clone()),
        _ => None,
    });
    if let Some(eid) = built {
        return ctx.edges.iter().find(|e| e.id == eid).unwrap().clone();
    }
    let st = region.stack;
    let sea = format!("{}.fill{filler}", ctx.stacks[st].id);
    let fare = use_(ItemId::Rupees, Some(ctx.settings.ferry_fare));
    let ferry = !ctx.has_boat || rng.chance(ctx.settings.ferries);
    let req = if ctx.has_boat {
        if ferry {
            any(vec![has(ItemId::Boat, None), fare])
        } else {
            has(ItemId::Boat, None)
        }
    } else {
        fare
    };
    if !ctx.locs.contains_key(&sea) {
        let stack = &ctx.stacks[st];
        let name = stack.fill.as_ref().and_then(|f| f.names.as_ref()).and_then(|n| n.get(filler)).cloned().unwrap_or_else(|| "The Sea".into());
        let dim = stack.id.clone();
        let meta = HMeta { biome: Some(BiomeId::Ocean), elev: Some(0.0), dim: Some(dim.clone()), ..Default::default() };
        let node = hnode(ctx, &sea, HKind::Region, &name, 0, meta);
        let l = ctx.loc(&sea, &name, &sea, &dim);
        ctx.node_mut(node).locs.push(l);
        ctx.node_mut(node).needs = req.clone();
        let sh = ctx.stacks[st].hnode;
        ctx.node_mut(sh).children.push(node);
    }
    let rid = ctx.region(region).id.clone();
    let e = ctx.edge(&rid, &sea, req.clone(), GateKind::Dock, EdgeExtra::default());
    let sh = ctx.stacks[st].hnode;
    ctx.node_mut(sh).edges.push(HEdge { a: rid, b: sea, req, gate: GateKind::Dock, one_way: None });
    ctx.region_mut(region).feats.push(Feature::Dock { filler, edge_id: Some(e.id.clone()), ferry: Some(ferry) });
    e
}

/// Places entered from a magma cave are hot inside too.
pub fn molten(ctx: &Ctx, region: RegionId) -> bool {
    ctx.settings.lava > 0.0 && ctx.region(region).biome == BiomeId::Magma
}

/// Whatever a gate makes the player spend, the near side of the gate gives back.
pub fn local_source(ctx: &mut Ctx, region: RegionId, item: impl AsRef<str>) {
    let item = item.as_ref();
    let rid = ctx.region(region).id.clone();
    if ctx.sources.iter().any(|s| s.loc == rid && s.gives == item && s.req == NONE) {
        return;
    }
    let obj = growth(ctx, &rid, item);
    ctx.region_mut(region).feats.push(Feature::Spot { obj });
}

/// A patch of what grows `item` at `loc`, free to pick: its source in the logic, and the object
/// that stands for it on the map.
pub(crate) fn growth(ctx: &mut Ctx, loc: &str, item: &str) -> ObjTpl {
    let label = ItemId::from_name(item).and_then(|i| i.def().grows_as).unwrap_or("Tall grass");
    let s = ctx.source(loc, item, label, NONE);
    let icon = ctx.items.get(item).unwrap().icon.clone();
    ObjTpl::source(&s, "flower", &icon)
}

pub fn place(ctx: &mut Ctx, region: RegionId, kind: &str, name: &str, provides: &[ItemKey], needs: Req) -> HId {
    let r = ctx.region(region);
    let (rid, rh) = (r.id.clone(), r.hnode);
    let dim = ctx.stacks[region.stack].id.clone();
    let id = format!("{rid}.{}", ctx.uid(kind));
    let seed = child_seed(ctx.node(rh).seed, &id);
    let n = hnode(ctx, &id, HKind::Place, name, seed, HMeta { place_kind: Some(kind.into()), dim: Some(dim), ..Default::default() });
    ctx.node_mut(n).provides = provides.to_vec();
    ctx.node_mut(n).needs = needs;
    ctx.node_mut(rh).children.push(n);
    n
}
