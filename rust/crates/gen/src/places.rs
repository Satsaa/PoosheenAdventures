//! Port of `demo/src/gen/regions.ts`, second half: how a region turns its payloads into places
//! (`realise`, `elderGift`, `placeItem`). Split from `regions.rs` by size.

use content::ItemId;
use pcore::types::PlaceStyle;
use content::{gate, DUNGEON_NAMES, NPC_NAMES};
use pcore::req::{has, NONE};
use pcore::rng::{child_seed, Rng};
use pcore::types::{CheckKind, GateKind, HEdge, HKind, ItemKey, Npc, NpcStage, ObjKind, Quest, QuestStep, Req};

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
            let nth = scope[1..].parse::<f64>().expect("a dungeon scope is `d<n>`") - 1.0;
            let round = (nth / DUNGEON_NAMES.len() as f64).floor();
            let suffix = if round != 0.0 { format!(" {}", ["II", "III", "IV", "V", "VI"].get((round - 1.0) as usize).copied().unwrap_or("undefined")) } else { String::new() };
            let name = format!("{}{suffix}", DUNGEON_NAMES[(nth as usize) % DUNGEON_NAMES.len()]);
            let d = build_dungeon(ctx, &format!("{rid}.{scope}"), &name, child_seed(rseed, &pl.id), p);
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
        PayloadKind::Favor => {
            let who = NPC_NAMES[rng.int(NPC_NAMES.len())];
            let quest = ctx.items.values().into_iter().find(|i| i.id == "quest:favor").unwrap().clone();
            let needs = pl.needs.clone().unwrap_or(NONE);
            let c = ctx.check(&rid, &pl.provides[0], CheckKind::Npc, &format!("{who}'s thanks"), needs.clone());
            let node = place(ctx, region, "npc", &format!("{who}'s camp"), &pl.provides, needs.clone());
            ctx.node_mut(node).entry_caps = caps;
            let stages = vec![
                stage_at(ctx, region, NONE, &format!("I dropped my {} somewhere out there. Bring it back and I'll talk to the guard for you.", quest.name), vec![c.id.clone()]),
                stage_at(ctx, region, has(&pl.provides[0], None), "You found it! The guard owes me one. The pass is open to you now.", vec![]),
            ];
            ctx.npcs.push(Npc { id: "favor".into(), name: who.into(), role: "Favor".into(), icon: "☺".into(), color: "#f0c674".into(), stages });
            let found = ctx.checks.iter().find(|k| k.item == quest.id).map(|k| k.id.clone());
            let rname = ctx.region(region).name.clone();
            ctx.quests.push(Quest {
                id: "q.favor".into(),
                name: format!("A favor for {who}"),
                main: false,
                reward: pl.provides[0].clone(),
                steps: vec![
                    QuestStep { text: format!("Find the {}", quest.name), req: NONE, check: found },
                    QuestStep { text: format!("Return it to {who} in {rname}"), req: needs, check: Some(c.id) },
                    QuestStep { text: "The guard lets you through".into(), req: has(&pl.provides[0], None), check: None },
                ],
            });
        }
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
pub fn place_item(ctx: &mut Ctx, rng: &mut Rng, region: RegionId, item: impl AsRef<str>, caps: &[ItemKey], main: bool, force_alcove: bool) {
    let item = item.as_ref();
    let gateable: Vec<ItemKey> = caps.iter().filter(|c| gate(c).is_some() && (*c != ItemId::Sundial || ctx.settings.time_doors)).cloned().collect();
    let roll = if force_alcove { 0.5 } else { rng.next() };
    let what = ctx.items.get(item).unwrap().name.clone();
    let r = ctx.region(region);
    let (rid, rh, rname) = (r.id.clone(), r.hnode, r.name.clone());
    let rseed = ctx.node(rh).seed;
    if roll < 0.34 {
        let dark = caps.iter().any(|c| c == ItemId::Lantern) && rng.chance(0.4);
        let id = format!("{rid}.{}", ctx.uid("cave"));
        // a river can run through a place too: the cave's treasure then sits on the far bank
        let wet = caps.iter().any(|c| c == ItemId::Flippers) && rng.chance(ctx.settings.river_caves);
        let s = single_room(ctx, &id, if wet { "River Cave" } else if dark { "Lightless Cave" } else { "Cave" }, PlaceStyle::Cave, child_seed(rseed, &id));
        let req = if dark { has(ItemId::Lantern, None) } else { NONE };
        let lava = !wet && molten(ctx, region);
        ctx.interiors[s.interior].lava = Some(lava);
        ctx.interiors[s.interior].heights = Some(ctx.settings.cave_heights);
        let e = ctx.edge(&rid, &s.entry_loc, req.clone(), if dark { GateKind::Dark } else { GateKind::Portal }, EdgeExtra::default());
        ctx.interiors[s.interior].entrance_edge = e.id.clone();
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
        let node = place(ctx, region, "alcove", &format!("{} alcove", g.label), &[item.to_owned()], g.req.clone());
        if main {
            ctx.node_mut(node).entry_caps = caps.to_vec();
        }
        let nid = ctx.node(node).id.clone();
        let dim = ctx.stacks[region.stack].id.clone();
        let loc = ctx.loc(&nid, &format!("{} alcove, {rname}", g.label), &nid, &dim);
        ctx.node_mut(node).locs.push(loc.clone());
        let e = ctx.edge(&rid, &loc, g.req.clone(), g.gate, EdgeExtra::default());
        let c = ctx.check(&loc, item, CheckKind::Chest, &format!("Alcove chest ({what})"), NONE);
        ctx.region_mut(region).feats.push(Feature::Pocket { edge_id: e.id, gate: g.gate, req: g.req.clone(), label: g.label.clone(), loc, obj: ObjTpl::chest(&c) });
        if let Some(sp) = &g.spends {
            local_source(ctx, region, sp);
        }
    } else {
        let c = ctx.check(&rid, item, CheckKind::Chest, &format!("Chest in the open ({what})"), NONE);
        let n = place(ctx, region, "grove", if main { "Clearing" } else { "Hidden nook" }, &[item.to_owned()], NONE);
        ctx.node_mut(n).entry_caps = if main { caps.to_vec() } else { vec![] };
        ctx.region_mut(region).feats.push(Feature::Spot { obj: ObjTpl::chest(&c) });
    }
}
