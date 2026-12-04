//! Grottos: a hole in the overworld's ground dropping into a one-room cave with a small reward in
//! it, and the way back out where the player came in. A grotto is its own place, joined to its
//! region by a two-way edge, so the solver and the slot lint see what it holds. What it holds is
//! drawn from `content::GROTTOS`; where one is dug is decided here and in `slots`: a spot with
//! nothing to offer, each with the `grottos` setting's chance.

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
    let name = crate::places::grotto_name(ctx, region, &id, g.name);
    let s = single_room(ctx, &id, &name, PlaceStyle::Cave, child_seed(ctx.node(rh).seed, &id));
    ctx.interiors[s.interior].lava = Some(false);
    ctx.interiors[s.interior].heights = Some(false);
    let e = ctx.edge(&rid, &s.entry_loc, NONE, GateKind::Portal, EdgeExtra::default());
    ctx.interiors[s.interior].entrance_edge = e.id.clone();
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
    ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::StairsDown, label: name, req: NONE, interior: s.interior });
    ctx.node_mut(rh).children.push(s.node);
    Some(g)
}

/// Overworld regions whose own zones hold no check at all (and no grotto yet) may get a grotto
/// that holds anything not costly.
pub fn fill_quiet_regions(ctx: &mut Ctx) {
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
            if let Some(mut rng) = roll(ctx, region, "quiet") {
                dig(ctx, &mut rng, region, None);
            }
        }
    }
}
