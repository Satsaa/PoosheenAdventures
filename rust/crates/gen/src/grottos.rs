//! Grottos: a plain hole in the overworld's ground that the player drops into, landing in a small
//! natural hollow with a reward in it. The only way out is the low pedestal standing in the shaft
//! of light that falls through the hole: stepping onto it lifts the player back up to the hole.
//! There is no door in a grotto. A grotto is its own place, joined to its region by two one-way
//! edges (the drop down the hole, the rise from the pedestal), so the solver and the slot lint see
//! what it holds and how it is left. What it holds is drawn from `content::GROTTOS`; where one is
//! dug is decided here and in `slots`: a spot with nothing to offer, each with the `grottos`
//! setting's chance.

use content::{grottos_for, Grotto, ItemId, ENEMIES, GOSSIP_LINES, SEALED_GROTTO, T};
use indexmap::IndexMap;
use pcore::req::NONE;
use pcore::rng::{child_seed, Rng};
use pcore::types::{CheckKind, DimKind, Dir, GateKind, ItemKey, LocId, Npc, NpcStage, ObjKind, PlaceStyle, Req};

use crate::blueprint::{Ctx, EdgeExtra, Feature, NicheBP, ObjTpl, RegionId};
use crate::dungeon::single_room;
use crate::interior_tiles::{Build, Rect};
use crate::stack_base::{map_obj, place};

/// The roll for a grotto at a spot of `region`: whether one may be dug there (an overworld
/// region, with the setting's chance), and the draw for what it holds.
pub fn roll(ctx: &mut Ctx, region: RegionId, why: &str) -> Option<Rng> {
    if !matches!(ctx.stacks[region.stack].kind, DimKind::Overworld | DimKind::Underworld) || ctx.region(region).barren {
        return None;
    }
    let mut rng = Rng::new(child_seed(ctx.rnode(region).seed, &format!("grotto.{why}")));
    rng.chance(ctx.settings.grottos).then_some(rng)
}

/// Dig a grotto in `region`. `earns`: the chest the way to it has earned, which the grotto must
/// hold (`content::grottos_for`). The kind it is, or `None` when no kind fits.
pub fn dig(ctx: &mut Ctx, rng: &mut Rng, region: RegionId, earns: Option<ItemId>) -> Option<&'static Grotto> {
    let kinds: Vec<&'static Grotto> = grottos_for(earns).collect();
    if kinds.is_empty() {
        return None;
    }
    let g = *rng.weighted(&kinds, |g| g.weight);
    let (rid, rh, biome) = (ctx.region(region).id.clone(), ctx.region(region).hnode, ctx.region(region).biome);
    let id = format!("{rid}.{}", ctx.uid("grotto"));
    let name = crate::places::grotto_name(ctx, region, &id, g.name);
    let s = single_room(ctx, &id, &name, PlaceStyle::Grotto, child_seed(ctx.node(rh).seed, &id));
    let e = hollow(ctx, &rid, s.interior, &s.entry_loc);
    let mut objs: Vec<ObjTpl> = Vec::new();
    if let Some(item) = g.chest {
        let what = ctx.items.get(item.name()).unwrap().name.to_lowercase();
        let c = ctx.check(&s.entry_loc, item, CheckKind::Chest, &format!("{} chest ({what})", g.name), NONE);
        objs.push(ObjTpl::chest(&c));
        ctx.node_mut(s.node).provides = vec![item.key()];
    }
    if g.pots {
        let src = ctx.source(&s.entry_loc, ItemId::Rupees, &format!("{} pots (rupees)", g.name), NONE);
        objs.push(ObjTpl::source(&src, "pot", "◆"));
    }
    // as many as the enemy density makes of them (creatures of the day or the night stay above ground)
    let foes: Vec<_> = ENEMIES.iter().filter(|e| e.roams(biome) && !e.night && !e.day).collect();
    let n = if foes.is_empty() { 0 } else { (f64::from(g.foes) * ctx.settings.enemies + 0.5).floor().min(5.0) as u32 };
    for k in 0..n {
        let f = *rng.weighted(&foes, |x| x.weight);
        objs.push(ObjTpl { enemy: Some(f.creature.name().into()), icon: Some(f.icon.into()), ..ObjTpl::new(format!("o.en.{id}.{k}"), ObjKind::Enemy, f.name) });
    }
    if g.gossip {
        let npc = format!("hermit.{id}");
        let line = (*rng.pick(GOSSIP_LINES)).to_owned();
        let stage = NpcStage { when: NONE, loc: s.entry_loc.clone(), dim: id.clone(), x: 0.0, y: 0.0, line, offers: vec![], phase: None };
        ctx.npcs.push(Npc { id: npc.clone(), name: "Hermit".into(), role: "Grotto".into(), icon: "☺".into(), color: "#b8a888".into(), stages: vec![stage] });
        objs.push(ObjTpl { npc_id: Some(npc.clone()), stage: Some(0), icon: Some("☺".into()), ..ObjTpl::new(format!("o.{npc}.0"), ObjKind::Npc, "Hermit (Grotto)") });
    }
    ctx.interiors[s.interior].rooms[0].objs.extend(objs);
    ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e, style: PlaceStyle::Grotto, label: name, req: NONE, interior: s.interior });
    ctx.node_mut(rh).children.push(s.node);
    Some(g)
}

/// Make the interior `ii` a grotto under the region `rid`, entered at the zone `entry`: a natural
/// hollow with nothing to climb, joined to the region by the drop down its hole and the rise from
/// its pedestal, one way each. The drop's edge (the one the hole on the map carries).
fn hollow(ctx: &mut Ctx, rid: &str, ii: usize, entry: &str) -> String {
    let one_way = || EdgeExtra { one_way: Some(true), ..EdgeExtra::default() };
    let down = ctx.edge(rid, entry, NONE, GateKind::Portal, one_way());
    let up = ctx.edge(entry, rid, NONE, GateKind::Portal, one_way());
    let it = &mut ctx.interiors[ii];
    it.lava = Some(false);
    it.heights = Some(false);
    it.entrance_edge.clone_from(&down.id);
    it.rise = Some(up.id);
    down.id
}

/// A gated alcove whose region had no notch in its rim for it (and no free-standing ring of rocks
/// is ever built for one: it would stand in the open like a cage) goes underground: a grotto is dug
/// in the region, and the alcove is cut into a wall of its hollow, behind the same gate. Further
/// alcoves of the region join the same hollow, up to [`NICHES`] of them, so one hole holds them
/// rather than a hole each. The alcove's edge now starts in the hollow, its zone lies in the grotto,
/// and the hollow is reached for free and left by its pedestal, so what the alcove needs and holds
/// is just as before. The hole to place on the region's map, or `None` when the alcove joined a
/// hollow already dug.
pub(crate) fn sink_pocket(ctx: &mut Ctx, region: RegionId, f: &Feature) -> Option<Feature> {
    let Feature::Pocket { edge_id, gate, req, label, loc, obj } = f else { unreachable!() };
    let (rid, rh) = (ctx.region(region).id.clone(), ctx.region(region).hnode);
    let prefix = format!("{rid}.");
    let dug = ctx.interiors.iter().position(|it| it.name == SEALED_GROTTO && it.id.starts_with(&prefix) && it.niches.len() < NICHES);
    let (ii, entry, hole) = match dug {
        Some(ii) => (ii, ctx.interiors[ii].rooms[0].loc.clone(), None),
        None => {
            let id = format!("{prefix}{}", ctx.uid("grotto"));
            let s = single_room(ctx, &id, SEALED_GROTTO, PlaceStyle::Grotto, child_seed(ctx.node(rh).seed, &id));
            let down = hollow(ctx, &rid, s.interior, &s.entry_loc);
            ctx.node_mut(rh).children.push(s.node);
            (s.interior, s.entry_loc, Some(Feature::Entrance { edge_id: down, style: PlaceStyle::Grotto, label: SEALED_GROTTO.into(), req: NONE, interior: s.interior }))
        }
    };
    let id = ctx.interiors[ii].id.clone();
    for e in ctx.edges.iter_mut().filter(|e| &e.id == edge_id) {
        e.a.clone_from(&entry);
    }
    for n in &mut ctx.nodes {
        for h in n.edges.iter_mut().filter(|h| h.a == rid && &h.b == loc && h.gate == *gate) {
            h.a.clone_from(&entry);
        }
    }
    let info = ctx.locs.get_mut(loc).expect("the alcove's zone");
    info.dim.clone_from(&id);
    let place = info.hnode.clone();
    if let Some(n) = ctx.nodes.iter_mut().find(|n| n.id == place) {
        n.meta.dim = Some(id.clone());
    }
    // what the gate spends grows in the hollow, on its near side, as it grew by the alcove above
    let mut spent = Vec::new();
    spends(req, &mut spent);
    for item in spent.into_iter().filter(|i| i.as_str() != ItemId::Rupees.name()) {
        if ctx.sources.iter().any(|s| s.loc == entry && s.gives == item) {
            continue;
        }
        let grows = ItemId::from_name(&item).and_then(|i| i.def().grows_as).unwrap_or("Tall grass");
        let src = ctx.source(&entry, &item, grows, NONE);
        let icon = ctx.items.get(&item).map(|d| d.icon.clone()).unwrap_or_default();
        ctx.interiors[ii].rooms[0].objs.push(ObjTpl::source(&src, "flower", &icon));
    }
    ctx.interiors[ii].niches.push(NicheBP { edge_id: edge_id.clone(), gate: *gate, req: req.clone(), label: label.clone(), loc: loc.clone(), obj: obj.clone() });
    hole
}

/// How many alcoves one sealed grotto's hollow holds: one in its back wall, one in each side wall.
pub const NICHES: usize = 3;

/// The items `req` spends.
fn spends(req: &Req, out: &mut Vec<ItemKey>) {
    match req {
        Req::Use { item, .. } => out.push(item.clone()),
        Req::All { of } | Req::Any { of } => of.iter().for_each(|r| spends(r, out)),
        _ => {}
    }
}

/// How many grottos the quiet regions of a world get at most: a grotto stays a small surprise
/// (those that a dead end earns, in `slots`, come on top).
pub const QUIET_GROTTOS: usize = 1;

/// Overworld regions whose own zones hold no check at all (and no grotto yet) may get a grotto
/// that holds anything not costly, at most [`QUIET_GROTTOS`] of them, drawn among those that roll one.
pub fn fill_quiet_regions(ctx: &mut Ctx) {
    let mut won: Vec<(RegionId, Rng)> = Vec::new();
    for si in 0..ctx.stacks.len() {
        for idx in 0..ctx.stacks[si].regions.len() {
            let region = RegionId { stack: si, idx };
            if ctx.region(region).id == ctx.start {
                continue;
            }
            let zones = crate::slots::region_zones(ctx, region);
            let quiet = ctx.checks.iter().filter(|c| zones.contains(&c.loc)).count() < 3 && !ctx.region(region).feats.iter().any(Feature::stands_free);
            if !quiet {
                continue;
            }
            if let Some(rng) = roll(ctx, region, "quiet") {
                won.push((region, rng));
            }
        }
    }
    let mut draw = Rng::new(child_seed(ctx.rnode(RegionId { stack: 0, idx: 0 }).seed, "grotto.quiet.draw"));
    while won.len() > QUIET_GROTTOS {
        won.remove(draw.int(won.len()));
    }
    for (region, mut rng) in won {
        dig(ctx, &mut rng, region, None);
    }
}

/// Cut the `k`th niche of a sealed grotto into the walls of its hollow `r`, level with the pedestal
/// in its middle: the back wall's, then the west and the east wall's. The chest stands in the
/// notch, its gate on the hollow's edge row with clear floor before it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cut_niche(b: &mut Build, r: &Rect, k: usize, n: &NicheBP, e: f64, anchors: &mut IndexMap<usize, LocId>, barriers: &mut IndexMap<usize, String>) {
    let (cx, cy) = ((r.x0 + r.x1) >> 1, (r.y0 + r.y1 + 1) >> 1);
    let ((gx, gy), dir) = match k {
        0 => ((cx, r.y0), Dir::N),
        1 => ((r.x0, cy), Dir::W),
        _ => ((r.x1, cy), Dir::E),
    };
    let (dx, dy) = match dir { Dir::N => (0, -1), Dir::W => (-1, 0), _ => (1, 0) };
    let (c, g) = (b.at(gx + dx, gy + dy), b.at(gx, gy));
    b.floor(c, e);
    for step in -1..=1 {
        b.taken.insert((gy - dy * step) * b.w + gx - dx * step);
    }
    anchors.insert(c, n.loc.clone());
    barriers.insert(g, n.edge_id.clone());
    if n.gate == GateKind::Water {
        b.dim.ground[g] = T::WATER;
    }
    let mut o = map_obj(format!("g.{}", n.edge_id), ObjKind::Gate, gx as usize, gy as usize, n.label.clone());
    o.gate = Some(n.gate);
    o.req = Some(n.req.clone());
    o.edge_id = Some(n.edge_id.clone());
    o.dir = Some(dir);
    b.dim.objects.push(o);
    b.dim.objects.push(place(&n.obj, (gx + dx) as usize, (gy + dy) as usize));
}
