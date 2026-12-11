//! Port of `demo/src/gen/plan.ts`.
//! Top of the hierarchy: decide the progression order and what each world must contain.
//! Children receive this as a brief (ordered payloads + guaranteed caps) and never report back
//! anything the parent has to react to.

use indexmap::IndexSet;
use content::{validate_quest, ItemId, PROGRESSION_TOOLS, QUESTS};
use pcore::req::has;
use pcore::rng::Rng;
use pcore::settings::{ItemHome, ItemOrder};
use pcore::types::ItemKey;

use crate::blueprint::{Ctx, PId, Payload, PayloadData, PayloadKind, SubWorld};
use crate::quests::{define_items, quest_on, step_payload, BoundQuest};

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /** enabled tools in the order the player is meant to find them (gifts first) */
    pub tools: Vec<ItemKey>,
    /** medallions the seal asks for */
    pub medallions: u32,
    pub dungeons: u32,
    /** how many leading payloads the Elder hands over in the start region */
    pub gifts: usize,
    pub over: Vec<PId>,
}

fn order_bias(o: ItemOrder) -> f64 {
    match o {
        ItemOrder::Start => 0.0,
        ItemOrder::Early => -0.6,
        ItemOrder::Any => 0.0,
        ItemOrder::Late => 0.6,
    }
}

/// `world_seed`: the world's own seed, the same on every attempt, which settles how many dungeons
/// the dungeon density gives this world (`pcore::settings::count`).
///
/// What a dungeon holds: its medallion (the boss), its keys, the treasure the slot census puts in
/// its dead ends, and a tool. Tools are few and each exists once, so they go to the dungeons the
/// item settings name first and then to others for as long as tools are left; a dungeon beyond the
/// last tool has its medallion and treasure only. The seal asks for a share of the medallions that
/// exist, so it can always be opened however many dungeons the map's size gives.
pub fn make_plan(rng: &mut Rng, ctx: &mut Ctx, world_seed: u32) -> Result<Plan, String> {
    let s = ctx.settings.clone();
    let dungeons = pcore::settings::count(&s, pcore::settings::SettingKey::DungeonDensity, world_seed);
    let mut pid = 0;
    let mut next_id = || {
        let id = format!("p{pid}");
        pid += 1;
        id
    };
    let add = |ctx: &mut Ctx, p: Payload| {
        ctx.payloads.push(p);
        ctx.payloads.len() - 1
    };
    let item = |ctx: &mut Ctx, id: String, it: &str, data: Option<PayloadData>| add(ctx, Payload { data, ..Payload::new(id, PayloadKind::Item, vec![it.to_owned()]) });
    let dungeon = |ctx: &mut Ctx, id: String, tool: Option<ItemKey>| {
        let provides = match &tool {
            Some(t) => vec![t.clone(), ItemId::Medallion.key()],
            None => vec![ItemId::Medallion.key()],
        };
        add(ctx, Payload { data: Some(PayloadData { tool: Some(tool), ..Default::default() }), ..Payload::new(id, PayloadKind::Dungeon, provides) })
    };
    let plain = |ctx: &Ctx, p: PId| {
        let p = &ctx.payloads[p];
        (p.kind == PayloadKind::Item || p.kind == PayloadKind::Dungeon) && p.data.as_ref().and_then(|d| d.fixed) != Some(true)
    };
    let setting = |t: &str| s.items.get(t);

    // 1. item settings decide which tools exist and roughly when they show up
    let enabled: Vec<&str> = PROGRESSION_TOOLS.iter().filter(|&&t| setting(t.name()).and_then(|x| x.enabled) != Some(false) && (t != ItemId::Boat || ctx.has_ocean)).map(|t| t.name()).collect();
    let starters: Vec<&str> = enabled.iter().copied().filter(|&t| setting(t).and_then(|x| x.order) == Some(ItemOrder::Start)).collect();
    let mut keyed: Vec<(&str, f64)> = enabled
        .iter()
        .copied()
        .filter(|t| !starters.contains(t))
        .map(|t| (t, rng.next() + order_bias(setting(t).and_then(|x| x.order).unwrap_or(ItemOrder::Any))))
        .collect();
    keyed.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut rest: Vec<ItemKey> = keyed.into_iter().map(|x| x.0.to_owned()).collect();
    // the Elder always hands over something, so the first gate has a key
    let gifts: Vec<ItemKey> = if !starters.is_empty() {
        starters.iter().map(|t| t.to_string()).collect()
    } else if !rest.is_empty() {
        vec![rest.remove(0)]
    } else {
        vec![ItemId::Heart.key()]
    };

    // 2. which tools are dungeon treasure
    let home = |t: &str| setting(t).and_then(|x| x.home);
    let wants: Vec<ItemKey> = rest.iter().filter(|t| home(t) == Some(ItemHome::Dungeon)).cloned().collect();
    let free_tools: Vec<ItemKey> = rest.iter().filter(|t| home(t).unwrap_or(ItemHome::Any) == ItemHome::Any).cloned().collect();
    let free = rng.shuffle(&free_tools);
    let treasure: IndexSet<ItemKey> = wants.into_iter().chain(free).take(dungeons as usize).collect();

    // 3. the sequence, in tool order
    let mut seq: Vec<PId> = Vec::new();
    for t in &rest {
        let p = if treasure.contains(t) { dungeon(ctx, next_id(), Some(t.clone())) } else { item(ctx, next_id(), t, None) };
        seq.push(p);
    }
    for _ in treasure.len()..dungeons as usize {
        let at = rng.range(seq.len().min(1) as i32, seq.len() as i32) as usize;
        let d = dungeon(ctx, next_id(), None);
        seq.insert(at, d);
    }
    // progression quests: their steps go into the sequence together, in step order
    for (ti, t) in QUESTS.iter().enumerate().filter(|(_, t)| t.progression && quest_on(&s, t)) {
        validate_quest(t)?;
        let items = define_items(ctx, rng, t);
        let at = rng.range(0, seq.len() as i32) as usize;
        let steps: Vec<PId> = (0..t.steps.len()).map(|si| add(ctx, step_payload(next_id(), &items, ti, si))).collect();
        seq.splice(at..at, steps);
        ctx.bound.push(BoundQuest::new(t, items));
    }

    // 4. hand a stretch of the sequence to each stacked world. To the overworld a sub-world is an
    //    opaque bundle, exactly like a dungeon is.
    let mut wrap = |ctx: &mut Ctx, rng: &mut Rng, seq: &mut Vec<PId>, world: SubWorld, want: f64, from: f64, to: f64| {
        let cands: Vec<usize> = (0..seq.len()).filter(|&i| plain(ctx, seq[i])).collect();
        let inner: Vec<PId>;
        let at: usize;
        if !cands.is_empty() {
            let k = ((cands.len() - 1) as f64).min((cands.len() as f64 * (from + rng.next() * (to - from))).floor());
            at = cands[k as usize];
            let mut end = at;
            while end < seq.len() && ((end - at) as f64) < want && plain(ctx, seq[end]) {
                end += 1;
            }
            inner = seq.drain(at..end).collect();
        } else {
            at = seq.len();
            inner = vec![item(ctx, next_id(), ItemId::Heart.name(), None)];
        }
        let provides: Vec<ItemKey> = inner.iter().flat_map(|&p| ctx.payloads[p].provides.clone()).collect();
        let data = PayloadData { world: Some(world), inner: Some(inner), fixed: Some(true), ..Default::default() };
        let p = add(ctx, Payload { data: Some(data), ..Payload::new(next_id(), PayloadKind::Portal, provides) });
        seq.insert(at, p);
    };
    // (a layer larger than the standard map's holds proportionally more of the sequence)
    if s.underworld {
        let want = (f64::from(rng.range(2, 3)) * pcore::settings::layer_scale(&s, pcore::settings::SettingKey::UnderworldCoverage)).round();
        wrap(ctx, rng, &mut seq, SubWorld::Under, want, 0.15, 0.6);
    }
    if s.sky {
        let want = (f64::from(rng.range(1, 2)) * pcore::settings::layer_scale(&s, pcore::settings::SettingKey::SkyCoverage)).round();
        wrap(ctx, rng, &mut seq, SubWorld::Sky, want, 0.6, 1.0);
    }

    // dungeons are numbered in the order the player meets them
    fn number(ctx: &mut Ctx, ps: &[PId], dn: &mut u32) {
        for &p in ps {
            match ctx.payloads[p].kind {
                PayloadKind::Dungeon => {
                    *dn += 1;
                    ctx.payloads[p].data.as_mut().unwrap().scope = Some(format!("d{dn}"));
                }
                PayloadKind::Portal => {
                    let inner = ctx.payloads[p].data.as_ref().unwrap().inner.clone().unwrap();
                    number(ctx, &inner, dn);
                }
                _ => {}
            }
        }
    }
    let mut dn = 0;
    number(ctx, &seq, &mut dn);

    // (a share of whole medallions: the nearest whole number of them)
    let medallions = ((s.seal_share * f64::from(dungeons)).round() as u32).min(dungeons);
    let mut over: Vec<PId> = Vec::new();
    for g in &gifts {
        over.push(item(ctx, next_id(), g, Some(PayloadData { gift: Some(true), fixed: Some(true), ..Default::default() })));
    }
    over.extend(seq);
    let needs = if medallions > 0 { Some(has(ItemId::Medallion, Some(medallions))) } else { None };
    over.push(add(ctx, Payload { needs, terminal: Some(true), ..Payload::new(next_id(), PayloadKind::Sanctum, vec![ItemId::Victory.key()]) }));
    let mut tools: Vec<ItemKey> = gifts.iter().filter(|g| *g != ItemId::Heart).cloned().collect();
    tools.extend(rest);
    Ok(Plan { tools, medallions, dungeons, gifts: gifts.len(), over })
}
