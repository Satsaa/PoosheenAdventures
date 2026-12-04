//! Port of `demo/src/gen/regions.ts`, second half: how a region turns its payloads into places
//! (`realise`, `elderGift`, `placeItem`). Split from `regions.rs` by size.

use content::ItemId;
use pcore::types::PlaceStyle;
use content::{biome, gate, is_passage, tool_stems, GateSpec, CAVE_FORMS, DARK_CAVE_FORMS, RIVER_CAVE_FORMS};
use pcore::req::{has, NONE};
use pcore::rng::{child_seed, Rng};
use pcore::types::{Check, CheckKind, GateKind, HEdge, HKind, ItemKey, Npc, NpcStage, ObjKind, Req};

use crate::blueprint::{hnode, meta_dim, Ctx, EdgeExtra, FarBank, Feature, ObjTpl, PId, PayloadKind, RegionId};
use crate::dungeon::{build_dungeon, single_room};
use crate::regions::{local_source, molten, place};

/// `{ when, loc: r.id, dim: r.stack.id, x: 0, y: 0, line, offers }`
pub fn stage_at(ctx: &Ctx, r: RegionId, when: Req, line: &str, offers: Vec<String>) -> NpcStage {
    NpcStage { when, loc: ctx.region(r).id.clone(), dim: ctx.stacks[r.stack].id.clone(), x: 0.0, y: 0.0, line: line.into(), offers, phase: None }
}

pub fn realise(ctx: &mut Ctx, rng: &mut Rng, region: RegionId, p: PId, on_portal: &mut dyn FnMut(&mut Ctx, RegionId, PId) -> Result<(), String>) -> Result<(), String> {
    let pl = ctx.payloads[p].clone();
    let caps = pl.caps.clone().unwrap_or_default();
    let rid = ctx.region(region).id.clone();
    let rseed = ctx.node(ctx.region(region).hnode).seed;
    match pl.kind {
        PayloadKind::Item => {
            if pl.data.as_ref().and_then(|d| d.gift) == Some(true) {
                elder_gift(ctx, region, p)
            } else {
                place_item(ctx, rng, region, &pl.provides[0], &caps, true, false)
            }
        }
        PayloadKind::Dungeon => {
            let scope = pl.data.as_ref().unwrap().scope.clone().unwrap();
            // named after the tool inside (or, holding none, its region), in a form of its region's biome
            let tool = pl.data.as_ref().and_then(|d| d.tool.clone()).flatten();
            let theme = biome(ctx.region(region).biome).expect("a region of a biome");
            let name = name_after(ctx, region, tool.as_deref(), &format!("dungeon.{rid}.{scope}"), theme.dungeons);
            let d = build_dungeon(ctx, &format!("{rid}.{scope}"), &name, child_seed(rseed, &pl.id), p, theme.gloom);
            ctx.node_mut(d.node).entry_caps = caps;
            if molten(ctx, region) {
                let group = ctx.interiors[d.interior].id.clone();
                for floor in ctx.interiors.iter_mut() {
                    if floor.group.as_deref() == Some(group.as_str()) {
                        floor.lava = Some(true);
                    }
                }
            }
            let e = ctx.edge(&rid, &d.entry_loc, NONE, GateKind::Portal, EdgeExtra::default());
            ctx.interiors[d.interior].entrance_edge = e.id.clone();
            ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::Dungeon, label: name, req: NONE, interior: d.interior });
            ctx.rnode(region).children.push(d.node);
        }
        PayloadKind::Portal => return on_portal(ctx, region, p),
        PayloadKind::Quest => return crate::quests::realise_step(ctx, rng, region, p),
        PayloadKind::Sanctum => {
            let s = single_room(ctx, &format!("{rid}.sanctum"), "Sealed Sanctum", PlaceStyle::Sanctum, child_seed(rseed, "sanctum"));
            let needs = pl.needs.clone().unwrap_or(NONE);
            let e = ctx.edge(&rid, &s.entry_loc, needs.clone(), GateKind::Seal, EdgeExtra::default());
            ctx.interiors[s.interior].entrance_edge = e.id.clone();
            let c = ctx.check(&s.entry_loc, &pl.provides[0], CheckKind::Boss, "Baddie, the big fat Poosheen", NONE);
            ctx.interiors[s.interior].rooms[0].objs.push(ObjTpl { kind: ObjKind::Boss, ..ObjTpl::chest(&c) });
            ctx.node_mut(s.node).provides = pl.provides.clone();
            ctx.node_mut(s.node).needs = needs.clone();
            ctx.node_mut(s.node).entry_caps = caps.clone();
            ctx.sanctum_caps = caps;
            ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::Sanctum, label: "Sealed Sanctum".into(), req: needs, interior: s.interior });
            ctx.rnode(region).children.push(s.node);
        }
        PayloadKind::Boss => {}
    }
    Ok(())
}

/// A grotto's name: its kind ("Lair Grotto") after its region's stem ("Mossback Lair Grotto"), so no
/// two in a world share one (`grottos.rs` digs them).
pub(crate) fn grotto_name(ctx: &mut Ctx, region: RegionId, key: &str, kind: &str) -> String {
    let form = format!("{{}} {kind}");
    name_after(ctx, region, None, &format!("grotto.{key}"), &[&form])
}

/// A place's name in one of `forms`: after the tool it holds, or else after its region (its stem).

fn name_after(ctx: &mut Ctx, region: RegionId, holds: Option<&str>, key: &str, forms: &[&str]) -> String {
    let rname = ctx.region(region).name.clone();
    let own = ctx.names.stem_of(&rname).unwrap_or(&rname).to_owned();
    let stems: Vec<&str> = holds.and_then(tool_stems).map_or_else(|| vec![own.as_str()], <[&str]>::to_vec);
    ctx.names.name_with(key, &stems, forms, None)
}

fn elder_gift(ctx: &mut Ctx, region: RegionId, p: PId) {
    let rid = ctx.region(region).id.clone();
    let item = ctx.payloads[p].provides[0].clone();
    let c = ctx.check(&rid, &item, CheckKind::Npc, "Elder's gift", NONE);
    if !ctx.npcs.iter().any(|n| n.id == "elder") {
        place(ctx, region, "npc", "Elder's porch", &[], NONE);
        let stage = stage_at(ctx, region, NONE, "", vec![]);
        ctx.npcs.push(Npc { id: "elder".into(), name: "Elder Toud".into(), role: "Main quest".into(), icon: "♔".into(), color: "#c8a2ff".into(), stages: vec![stage] });
    }
    let rh = ctx.region(region).hnode;
    let porch = *ctx.node(rh).children.iter().find(|&&n| ctx.node(n).name == "Elder's porch").unwrap();
    ctx.node_mut(porch).provides.push(item);
    let elder = ctx.npcs.iter().position(|n| n.id == "elder").unwrap();
    ctx.npcs[elder].stages[0].offers.push(c.id);
    let names: Vec<String> = ctx.npcs[elder].stages[0]
        .offers
        .iter()
        .map(|o| {
            let it = &ctx.checks.iter().find(|k| &k.id == o).unwrap().item;
            ctx.items.get(it).unwrap().name.clone()
        })
        .collect();
    ctx.npcs[elder].stages[0].line = format!("It is dangerous to nap alone. Take {}{}.", if names.len() > 1 { "these: " } else { "this " }, names.join(", "));
}

/// A loose item: cave, gated alcove, or chest in the open. `main` items never hide behind later tools.
/// A light (a passage gate, see `GateKindDef::passage`) does not shut an alcove: the cave it
/// guards is dark inside instead.
pub fn place_item(ctx: &mut Ctx, rng: &mut Rng, region: RegionId, item: impl AsRef<str>, caps: &[ItemKey], main: bool, force_alcove: bool) {
    let item = item.as_ref();
    let passage = |c: &ItemKey| gate(c).is_some_and(|g| is_passage(g.gate));
    let gateable: Vec<ItemKey> = caps.iter().filter(|c| gate(c).is_some() && !passage(c) && (*c != ItemId::Sundial || ctx.settings.time_doors)).cloned().collect();
    let lights: Vec<&ItemKey> = caps.iter().filter(|c| passage(c)).collect();
    // (a tool that must open something and can only light a cave lights one)
    let forced_light = force_alcove && gateable.is_empty() && !lights.is_empty();
    let roll = if forced_light { 0.0 } else if force_alcove { 0.5 } else { rng.next() };
    let what = ctx.items.get(item).unwrap().name.clone();
    let r = ctx.region(region);
    let (rid, rh) = (r.id.clone(), r.hnode);
    let rseed = ctx.node(rh).seed;
    if roll < 0.34 {
        // (a cave is dark as its biome is gloomy, unless only its light can open it)
        let gloom = biome(r.biome).map_or(0.0, |b| b.gloom);
        let light = lights.first().filter(|_| forced_light || rng.chance((0.4 * gloom).min(0.9))).and_then(|l| gate(l));
        let dark = light.is_some();
        let id = format!("{rid}.{}", ctx.uid("cave"));
        // a river can run through a place too: the cave's treasure then sits on the far bank
        let wet = caps.iter().any(|c| c == ItemId::Flippers) && rng.chance(ctx.settings.river_caves);
        let name = name_after(ctx, region, Some(item), &format!("cave.{id}"), if wet { RIVER_CAVE_FORMS } else if dark { DARK_CAVE_FORMS } else { CAVE_FORMS });
        let s = single_room(ctx, &id, &name, PlaceStyle::Cave, child_seed(rseed, &id));
        let req = light.map_or(NONE, |g| g.req.clone());
        let lava = !wet && molten(ctx, region);
        ctx.interiors[s.interior].lava = Some(lava);
        ctx.interiors[s.interior].heights = Some(ctx.settings.cave_heights);
        let e = ctx.edge(&rid, &s.entry_loc, req.clone(), light.map_or(GateKind::Portal, |g| g.gate), EdgeExtra::default());
        ctx.interiors[s.interior].entrance_edge = e.id.clone();
        // the cave itself is the dark passage: its mouth is a plain cave mouth
        ctx.interiors[s.interior].rooms[0].dark = light.map(|g| g.req.clone());
        let mut chest_loc = s.entry_loc.clone();
        if wet {
            let swim = has(ItemId::Flippers, None);
            chest_loc = ctx.loc(&format!("{id}.far"), "River Cave: far bank", &format!("{id}.far"), &id);
            let far = hnode(ctx, &chest_loc, HKind::Room, "Far bank", child_seed(rseed, &format!("{id}far")), meta_dim(&id));
            ctx.node_mut(far).locs.push(chest_loc.clone());
            ctx.node_mut(far).needs = swim.clone();
            ctx.node_mut(far).provides = vec![item.to_owned()];
            ctx.node_mut(s.node).children.push(far);
            let cross = ctx.edge(&s.entry_loc, &chest_loc, swim.clone(), GateKind::Water, EdgeExtra::default());
            ctx.node_mut(s.node).edges.push(HEdge { a: s.entry_loc.clone(), b: chest_loc.clone(), req: swim.clone(), gate: GateKind::Water, one_way: None });
            ctx.interiors[s.interior].rooms[0].far = Some(FarBank { loc: chest_loc.clone(), edge_id: cross.id, req: swim, objs: vec![] });
        }
        let c = ctx.check(&chest_loc, item, CheckKind::Chest, &format!("{} chest ({what})", if wet { "River cave" } else { "Cave" }), NONE);
        let room = &mut ctx.interiors[s.interior].rooms[0];
        match room.far.as_mut() {
            Some(far) => far.objs.push(ObjTpl::chest(&c)),
            None => room.objs.push(ObjTpl::chest(&c)),
        }
        ctx.node_mut(s.node).provides = vec![item.to_owned()];
        ctx.node_mut(s.node).needs = req.clone();
        if main {
            ctx.node_mut(s.node).entry_caps = caps.to_vec();
        }
        let label = ctx.interiors[s.interior].name.clone();
        ctx.region_mut(region).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::Cave, label, req, interior: s.interior });
        ctx.node_mut(rh).children.push(s.node);
    } else if roll < 0.8 && !gateable.is_empty() {
        let index_of = |c: &ItemKey| gateable.iter().position(|x| x == c).unwrap() as f64;
        let g = gate(rng.weighted(&gateable, |c| 1.0 + index_of(c))).unwrap();
        alcove(ctx, region, item, g, main.then_some(caps), &format!("Alcove chest ({what})"));
    } else {
        let c = ctx.check(&rid, item, CheckKind::Chest, &format!("Chest in the open ({what})"), NONE);
        let n = place(ctx, region, "grove", if main { "Clearing" } else { "Hidden nook" }, &[item.to_owned()], NONE);
        ctx.node_mut(n).entry_caps = if main { caps.to_vec() } else { vec![] };
        ctx.region_mut(region).feats.push(Feature::Spot { obj: ObjTpl::chest(&c) });
    }
}

/// A one-tile alcove shut by the gate `g`, holding a chest with `item`; whatever the gate spends
/// grows nearby. `caps`: the brief of the alcove's node, for an item on the main path.
pub fn alcove(ctx: &mut Ctx, region: RegionId, item: &str, g: &GateSpec, caps: Option<&[ItemKey]>, label: &str) -> Check {
    let (rid, rname) = (ctx.region(region).id.clone(), ctx.region(region).name.clone());
    let node = place(ctx, region, "alcove", &format!("{} alcove", g.label), &[item.to_owned()], g.req.clone());
    if let Some(caps) = caps {
        ctx.node_mut(node).entry_caps = caps.to_vec();
    }
    let nid = ctx.node(node).id.clone();
    let dim = ctx.stacks[region.stack].id.clone();
    let loc = ctx.loc(&nid, &format!("{} alcove, {rname}", g.label), &nid, &dim);
    ctx.node_mut(node).locs.push(loc.clone());
    let e = ctx.edge(&rid, &loc, g.req.clone(), g.gate, EdgeExtra::default());
    let c = ctx.check(&loc, item, CheckKind::Chest, label, NONE);
    ctx.region_mut(region).feats.push(Feature::Pocket { edge_id: e.id, gate: g.gate, req: g.req.clone(), label: g.label.clone(), loc, obj: ObjTpl::chest(&c) });
    if let Some(sp) = &g.spends {
        local_source(ctx, region, sp);
    }
    c
}
