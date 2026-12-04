//! Grottos: a plain hole in the overworld's ground that the player drops into, landing in a small
//! natural hollow with a reward in it. The only way out is the low pedestal standing in the shaft
//! of light that falls through the hole: stepping onto it lifts the player back up to the hole.
//! There is no door in a grotto. A grotto is its own place, joined to its region by two one-way
//! edges (the drop down the hole, the rise from the pedestal), so the solver and the slot lint see
//! what it holds and how it is left. What it holds is drawn from `content::GROTTOS`; where one is
//! dug is decided here and in `slots`: a spot with nothing to offer, each with the `grottos`
//! setting's chance.

use content::{grottos_for, Grotto, ItemId, ENEMIES, GOSSIP_LINES};
use pcore::req::NONE;
use pcore::rng::{child_seed, Rng};
use pcore::types::{CheckKind, DimKind, GateKind, Npc, NpcStage, ObjKind, PlaceStyle};

use crate::blueprint::{Ctx, EdgeExtra, Feature, ObjTpl, RegionId};
use crate::dungeon::single_room;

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
    let s = single_room(ctx, &id, g.name, PlaceStyle::Grotto, child_seed(ctx.node(rh).seed, &id));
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
    ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e, style: PlaceStyle::Grotto, label: g.name.into(), req: NONE, interior: s.interior });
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

/// How many grottos the quiet regions of a world get at most: a grotto stays a small surprise
/// (those that a dead end earns, in `slots`, come on top).
pub const QUIET_GROTTOS: usize = 2;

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
