//! Port of `demo/src/gen/npcs.ts`.
//! Dynamic NPCs, simplified to something the solver can reason about:
//!   an NPC is a list of stages; the active stage is the LAST one whose `when` holds.
//! `when` only reads the player's inventory/flags, which never shrink, so NPCs only ever move
//! forward. Anything an NPC offers is carried into later stages, so nothing becomes missable.
//! The validator checks one extra rule: when a stage activates, its zone is already reachable.
//!
//! The Elder and the peddler follow the player's progress (the medallions, the tools), so they are
//! code here. Side quests are templates in `content/src/quests.rs`, bound by `quests.rs`.

use content::ItemId;
use indexmap::IndexSet;
use content::{gate_for, QUESTS};
use pcore::req::{all, at, has, use_, NONE};
use pcore::rng::Rng;
use pcore::types::{CheckKind, ItemKey, Npc, ObjKind, Phase, Quest, QuestStep};

use crate::blueprint::{Ctx, Feature, ObjTpl, RegionId};
use crate::places::{place_item, stage_at};
use crate::plan::Plan;
use crate::quests::{bind_free, crowding, orphaned_gifts, quest_on, record_quests, CROWDED};

pub fn add_npcs(ctx: &mut Ctx, rng: &mut Rng, plan: &Plan, regions: &[RegionId], start: RegionId, town: Option<RegionId>) -> Result<(), String> {
    let region_of = |ctx: &Ctx, loc: &str| {
        regions
            .iter()
            .copied()
            .find(|&r| {
                let id = &ctx.region(r).id;
                loc == id || loc.starts_with(&format!("{id}."))
            })
            .unwrap_or(start)
    };

    // --- Elder: main quest guide. Stays home, then walks to the sanctum once it can be opened.
    let elder = ctx.npcs.iter().position(|n| n.id == "elder").unwrap();
    let sanctum = region_of(ctx, &ctx.item_home.get(ItemId::Victory.name()).unwrap().clone());
    let m = plan.medallions;
    if m > 0 {
        if m > 1 {
            let st = stage_at(ctx, start, has(ItemId::Medallion, None), &format!("One medallion already! {} more and the seal will break.", m - 1), vec![]);
            ctx.npcs[elder].stages.push(st);
        }
        // he only leaves once the player can follow: everything that could gate the way there is owned
        let mut need = vec![has(ItemId::Medallion, Some(m))];
        need.extend(ctx.sanctum_caps.iter().filter(|c| gate_for(c).is_some() || *c == ItemId::Boat).map(|c| has(c, None)));
        let st = stage_at(ctx, sanctum, all(need), "The seal is broken. Baddie is inside, eating everything. Go!", vec![]);
        ctx.npcs[elder].stages.push(st);
    }
    let mut steps = vec![QuestStep { text: "Receive the Elder's gift".into(), req: NONE, check: ctx.npcs[elder].stages[0].offers.first().cloned() }];
    steps.extend(ctx.checks.iter().filter(|c| c.item == ItemId::Medallion).map(|c| QuestStep { text: format!("Win a medallion: {}", c.label), req: NONE, check: Some(c.id.clone()) }));
    if m > 0 {
        steps.push(QuestStep { text: format!("Break the seal ({m} medallion{})", if m > 1 { "s" } else { "" }), req: has(ItemId::Medallion, Some(m)), check: None });
    }
    steps.push(QuestStep { text: "Defeat Baddie".into(), req: NONE, check: Some(ctx.checks.iter().find(|c| c.item == ItemId::Victory).unwrap().id.clone()) });
    ctx.quests.insert(0, Quest { id: "q.main".into(), name: "The Sealed Sanctum".into(), main: true, reward: ItemId::Victory.key(), steps });

    // --- Travelling merchant: follows the player's progress and is a moving ammo source.
    let s = ctx.settings.clone();
    // up to three stops, spread over however many tools this world has
    let t = &plan.tools;
    let picks: Vec<usize> = if t.len() >= 6 { vec![1, 3, 5] } else { vec![1.min(t.len().saturating_sub(1)), t.len() >> 1, t.len().saturating_sub(1)] };
    let stops: Vec<ItemKey> = if s.merchant && !t.is_empty() {
        let mut uniq: Vec<usize> = picks.into_iter().collect::<IndexSet<usize>>().iter().copied().collect();
        uniq.sort();
        uniq.into_iter().map(|i| t[i].clone()).collect()
    } else {
        vec![]
    };
    let time_ok = s.time_flows || plan.tools.iter().any(|x| x == ItemId::Sundial);
    // the peddler packs up at dusk; traders may be early birds or night owls
    let day_only = time_ok && rng.chance(s.time_npcs);
    let by_day = || if day_only { at(Phase::Day) } else { NONE };
    if !stops.is_empty() {
        let mut merchant = Npc { id: "merchant".into(), name: "Pawdrick the Peddler".into(), role: "Travelling shop".into(), icon: "$".into(), color: "#ff9f6b".into(), stages: vec![] };
        let home0 = ctx.item_home.get(&stops[0]).unwrap().clone();
        let r0 = ctx.region(region_of(ctx, &home0)).id.clone();
        let heart = ctx.check(&r0, ItemId::Heart, CheckKind::Shop, "Peddler's heart piece", all(vec![has(&stops[0], None), by_day(), use_(ItemId::Rupees, Some(s.price_peddler_heart))]));
        for (i, tool) in stops.iter().enumerate() {
            let home = ctx.item_home.get(tool).unwrap().clone();
            let r = region_of(ctx, &home);
            let rid = ctx.region(r).id.clone();
            let when = has(tool, None);
            // every stage re-offers the same stock, so the supply never disappears from logic
            for ammo in [ItemId::Bombs, ItemId::Arrows] {
                let label = format!("Peddler ({})", ctx.items.get(ammo.name()).unwrap().name);
                ctx.source(&rid, ammo, &label, all(vec![when.clone(), by_day(), use_(ItemId::Rupees, Some(10))]));
            }
            let line = format!("Fresh stock! I heard you found the {}, so I followed you here.", ctx.items.get(tool).unwrap().name);
            let mut st = stage_at(ctx, r, when, &line, if i == 0 { vec![heart.id.clone()] } else { vec![] });
            st.phase = if day_only { Some(Phase::Day) } else { None };
            merchant.stages.push(st);
        }
        ctx.npcs.push(merchant);
    }

    // --- Side quests: the optional templates, bound in registry order; then every bound quest's record.
    let roomy: Vec<RegionId> = regions.iter().copied().filter(|&r| !ctx.region(r).barren).collect();
    for t in QUESTS {
        if !t.progression && quest_on(&s, t) {
            bind_free(ctx, rng, t, &roomy, town, time_ok)?;
        }
    }
    // what a quest left out would have given is hidden in a chest instead
    for it in orphaned_gifts(ctx) {
        let open: Vec<RegionId> = roomy.iter().copied().filter(|&r| crowding(ctx, r) < CROWDED).collect();
        let r = *rng.pick(if open.is_empty() { &roomy } else { &open });
        let tools: Vec<ItemKey> = rng.shuffle(&plan.tools).into_iter().take(2).collect();
        place_item(ctx, rng, r, it, &tools, false, false);
    }
    record_quests(ctx)?;

    // one map object per stage; the UI shows whichever stage is active
    let mut objs: Vec<(RegionId, ObjTpl)> = Vec::new();
    for n in &ctx.npcs {
        for (i, st) in n.stages.iter().enumerate() {
            let r = *regions.iter().find(|&&q| ctx.region(q).id == st.loc).unwrap();
            let obj = ObjTpl { npc_id: Some(n.id.clone()), stage: Some(i), icon: Some(n.icon.clone()), ..ObjTpl::new(format!("o.{}.{i}", n.id), ObjKind::Npc, format!("{} ({})", n.name, n.role)) };
            objs.push((r, obj));
        }
    }
    for (r, obj) in objs {
        ctx.region_mut(r).feats.push(Feature::Spot { obj });
    }
    Ok(())
}
