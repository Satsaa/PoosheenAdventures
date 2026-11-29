//! Port of `demo/src/gen/plan.ts`.
//! Top of the hierarchy: decide the progression order and what each world must contain.
//! Children receive this as a brief (ordered payloads + guaranteed caps) and never report back
//! anything the parent has to react to.

use indexmap::IndexSet;
use content::{ItemId, PROGRESSION_TOOLS, QUEST_ITEMS};
use pcore::req::has;
use pcore::rng::Rng;
use pcore::settings::{ItemHome, ItemOrder};
use pcore::types::{ItemDef, ItemKey, ItemKind};

use crate::blueprint::{Ctx, PId, Payload, PayloadData, PayloadKind, SubWorld};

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

pub fn make_plan(rng: &mut Rng, ctx: &mut Ctx) -> Plan {
    let s = ctx.settings.clone();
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
    let treasure: IndexSet<ItemKey> = wants.into_iter().chain(free).take(s.dungeons as usize).collect();

    // 3. the sequence, in tool order
    let mut seq: Vec<PId> = Vec::new();
    for t in &rest {
        let p = if treasure.contains(t) { dungeon(ctx, next_id(), Some(t.clone())) } else { item(ctx, next_id(), t, None) };
        seq.push(p);
    }
    for _ in treasure.len()..s.dungeons as usize {
        let at = rng.range(seq.len().min(1) as i32, seq.len() as i32) as usize;
        let d = dungeon(ctx, next_id(), None);
        seq.insert(at, d);
    }
    if s.favor_quest {
        let &(name, icon) = rng.pick(QUEST_ITEMS);
        let q = ctx.item(ItemDef { id: "quest:favor".into(), name: name.into(), kind: ItemKind::Quest, icon: icon.into(), color: "#f0c674".into(), container: None, base_cap: None, upgrades: None });
        let flag = ctx.item(ItemDef { id: "flag:favor".into(), name: "Guard's Trust".into(), kind: ItemKind::Flag, icon: "⚑".into(), color: "#f0c674".into(), container: None, base_cap: None, upgrades: None });
        let at = rng.range(0, seq.len() as i32) as usize;
        let fixed = || Some(PayloadData { fixed: Some(true), ..Default::default() });
        let a = item(ctx, next_id(), &q, fixed());
        let b = add(ctx, Payload { needs: Some(has(&q, None)), data: fixed(), ..Payload::new(next_id(), PayloadKind::Favor, vec![flag]) });
        seq.splice(at..at, [a, b]);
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
    if s.underworld {
        let want = f64::from(rng.range(2, 3));
        wrap(ctx, rng, &mut seq, SubWorld::Under, want, 0.15, 0.6);
    }
    if s.sky {
        let want = f64::from(rng.range(1, 2));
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

    let medallions = s.seal_medallions.min(s.dungeons);
    let mut over: Vec<PId> = Vec::new();
    for g in &gifts {
        over.push(item(ctx, next_id(), g, Some(PayloadData { gift: Some(true), fixed: Some(true), ..Default::default() })));
    }
    over.extend(seq);
    let needs = if medallions > 0 { Some(has(ItemId::Medallion, Some(medallions))) } else { None };
    over.push(add(ctx, Payload { needs, terminal: Some(true), ..Payload::new(next_id(), PayloadKind::Sanctum, vec![ItemId::Victory.key()]) }));
    let mut tools: Vec<ItemKey> = gifts.iter().filter(|g| *g != ItemId::Heart).cloned().collect();
    tools.extend(rest);
    Plan { tools, medallions, dungeons: s.dungeons, gifts: gifts.len(), over }
}
