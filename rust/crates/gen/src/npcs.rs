//! Port of `demo/src/gen/npcs.ts`.
//! Dynamic NPCs, simplified to something the solver can reason about:
//!   an NPC is a list of stages; the active stage is the LAST one whose `when` holds.
//! `when` only reads the player's inventory/flags, which never shrink, so NPCs only ever move
//! forward. Anything an NPC offers is carried into later stages, so nothing becomes missable.
//! The validator checks one extra rule: when a stage activates, its zone is already reachable.

use content::ItemId;
use indexmap::IndexSet;
use content::{gate_for, NPC_NAMES};
use pcore::req::{all, at, has, use_, NONE};
use pcore::rng::Rng;
use pcore::types::{CheckKind, ItemDef, ItemKey, ItemKind, Npc, ObjKind, Phase, Quest, QuestStep, Req};

use crate::blueprint::{Ctx, Feature, ObjTpl, RegionId};
use crate::places::stage_at;
use crate::plan::Plan;

pub fn add_npcs(ctx: &mut Ctx, rng: &mut Rng, plan: &Plan, regions: &[RegionId], start: RegionId) {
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
    let hours: Vec<Option<Phase>> = (0..3)
        .map(|_| {
            if time_ok && rng.chance(s.time_npcs * 0.6) {
                Some(if rng.chance(0.5) { Phase::Night } else { Phase::Day })
            } else {
                None
            }
        })
        .collect();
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

    // --- Trade chain: three static NPCs, an optional quest whose reward unlocks the pricey shop shelf.
    if s.trade_quest {
        let free_names: Vec<&str> = NPC_NAMES.iter().copied().filter(|n| !ctx.npcs.iter().any(|p| p.name == *n)).collect();
        let names: Vec<&str> = rng.shuffle(&free_names).into_iter().take(3).collect();
        let roomy: Vec<RegionId> = regions.iter().copied().filter(|&r| !ctx.region(r).barren).collect();
        let spots: Vec<RegionId> = rng.shuffle(&roomy).into_iter().take(3).collect();
        let quest_item = |id: &str, name: &str, icon: &str| ItemDef { id: id.into(), name: name.into(), kind: ItemKind::Quest, icon: icon.into(), color: "#ff9fd0".into(), container: None, base_cap: None, upgrades: None };
        let t1 = ctx.item(quest_item("quest:trade1", "Yarn Ball", "◍"));
        let t2 = ctx.item(quest_item("quest:trade2", "Knitted Hat", "◓"));
        let gives: [(ItemKey, Req, &str, &str); 3] = [
            (t1.clone(), NONE, "Take this yarn. Someone out there knits.", "I hope the yarn found its knitter."),
            (t2.clone(), has(&t1, None), "I would trade for a Yarn Ball.", "Yarn! I finally finished the hat. It is yours now."),
            (ItemId::Wallet.key(), has(&t2, None), "I would trade for a Knitted Hat.", "What a hat. Keep my big wallet, I never filled it anyway."),
        ];
        let mut steps = Vec::new();
        for (i, (item, req, before, after)) in gives.into_iter().enumerate() {
            let r = spots[i % spots.len()];
            let rid = ctx.region(r).id.clone();
            let keeps = hours[i];
            let who = names.get(i).copied().unwrap_or("undefined");
            let creq = match keeps {
                Some(ph) => all(vec![req.clone(), at(ph)]),
                None => req.clone(),
            };
            let c = ctx.check(&rid, &item, CheckKind::Npc, &format!("{who}'s trade"), creq);
            let stages = [stage_at(ctx, r, NONE, before, vec![c.id.clone()]), stage_at(ctx, r, has(&item, None), after, vec![])]
                .into_iter()
                .map(|mut st| {
                    st.phase = keeps;
                    st
                })
                .collect();
            ctx.npcs.push(Npc { id: format!("trade{i}"), name: who.into(), role: "Trade chain".into(), icon: "☻".into(), color: "#ff9fd0".into(), stages });
            let text = format!("{who} in {} gives the {}", ctx.region(r).name, ctx.items.get(&item).unwrap().name);
            steps.push(QuestStep { text, req, check: Some(c.id) });
        }
        ctx.quests.push(Quest { id: "q.trade".into(), name: "Yarn for a Wallet".into(), main: false, reward: ItemId::Wallet.key(), steps });
    }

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
}
