//! The quest binder: binds a quest template's roles (`content/src/quests.rs`) to regions with the
//! seed, and makes what the template asks for: the quest's items, its checks, its NPCs and their
//! stages, the alcove its flag opens, and the quest record.
//!
//! A progression quest becomes payloads in the plan's sequence (`plan.rs`): the lock graph puts its
//! steps in order and each step is realised in the region it lands in (`realise_step`). Any other
//! quest is optional and is bound once the world exists (`bind_free`), in registry order, from the
//! NPC stream.
//!
//! Nothing is missable: an NPC never moves (stage 1 stands where stage 0 did, and stage 0's place is
//! free, see the `npc` lint), every check stays open once its needs are met, and needs only grow.

use content::{gate_for, validate_quest, Hours, ItemId, Outcome, QuestTemplate, Role, Site, Thing, NPC_NAMES, QUESTS};
use pcore::req::{all, at, has, NONE};
use pcore::rng::Rng;
use pcore::settings::GenSettings;
use pcore::types::{CheckKind, ItemDef, ItemKey, ItemKind, Npc, Phase, Quest, QuestStep, Req};

use crate::blueprint::{Ctx, PId, Payload, PayloadData, PayloadKind, RegionId};
use crate::places::{alcove, place_item, stage_at};
use crate::regions::place;

/// One copy of a step, where it went.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundStep {
    pub check: String,
    pub who: Option<String>,
    pub region: RegionId,
}

/// A template bound to a world: its items, and per step the copies placed.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundQuest {
    pub t: &'static QuestTemplate,
    pub items: Vec<ItemKey>,
    pub steps: Vec<Vec<BoundStep>>,
    /// the check in the alcove the quest's flag opens
    pub alcove: Option<String>,
}

impl BoundQuest {
    pub fn new(t: &'static QuestTemplate, items: Vec<ItemKey>) -> Self {
        Self { t, items, steps: vec![vec![]; t.steps.len()], alcove: None }
    }
}

/// The template's setting is on.
pub fn quest_on(s: &GenSettings, t: &QuestTemplate) -> bool {
    s.get(t.setting).bool()
}

fn key(items: &[ItemKey], th: Thing) -> ItemKey {
    match th {
        Thing::Made(k) => items[k].clone(),
        Thing::Item(id) => id.key(),
    }
}

/// The items a template makes, in its order. A name is drawn only where there is a choice.
pub fn define_items(ctx: &mut Ctx, rng: &mut Rng, t: &QuestTemplate) -> Vec<ItemKey> {
    t.items
        .iter()
        .map(|it| {
            let &(name, icon) = if it.names.len() > 1 { rng.pick(it.names) } else { &it.names[0] };
            ctx.item(ItemDef { id: it.id.into(), name: name.into(), kind: it.kind, icon: icon.into(), color: t.color.into(), container: None, base_cap: None, upgrades: None })
        })
        .collect()
}

fn needs_req(t: &QuestTemplate, items: &[ItemKey], si: usize) -> Req {
    all(t.steps[si].needs.iter().map(|&(th, n)| has(key(items, th), Some(n))).collect())
}

/// The payload of a progression quest's step.
pub fn step_payload(id: String, items: &[ItemKey], ti: usize, si: usize) -> Payload {
    let t = &QUESTS[ti];
    let needs = needs_req(t, items, si);
    let data = PayloadData { fixed: Some(true), quest: Some((ti, si)), ..Default::default() };
    Payload { needs: (needs != NONE).then_some(needs), data: Some(data), ..Payload::new(id, PayloadKind::Quest, vec![key(items, t.steps[si].gives)]) }
}

/// NPC names nobody in the world has yet (all of them again once they run out).
fn free_names(ctx: &Ctx) -> Vec<&'static str> {
    let free: Vec<&str> = NPC_NAMES.iter().copied().filter(|n| !ctx.npcs.iter().any(|p| p.name == *n)).collect();
    if free.is_empty() {
        NPC_NAMES.to_vec()
    } else {
        free
    }
}

/// What a step's text patterns are filled in with.
struct Words {
    who: String,
    place: String,
    gives: String,
    needs: String,
    n: u32,
}

impl Words {
    fn new(ctx: &Ctx, t: &QuestTemplate, items: &[ItemKey], si: usize, who: &str, region: RegionId) -> Self {
        let st = &t.steps[si];
        let name = |th: Thing| ctx.items.get(&key(items, th)).map_or_else(String::new, |d| d.name.clone());
        Words {
            who: who.into(),
            place: ctx.region(region).name.clone(),
            gives: name(st.gives),
            needs: st.needs.iter().map(|&(th, _)| name(th)).collect::<Vec<_>>().join(" and "),
            n: st.needs.first().map_or(1, |&(_, n)| n),
        }
    }
    fn fill(&self, pat: &str) -> String {
        pat.replace("{who}", &self.who).replace("{where}", &self.place).replace("{gives}", &self.gives).replace("{needs}", &self.needs).replace("{n}", &self.n.to_string())
    }
}

/// An NPC step: the NPC, standing in `region` (out only at `phase`), and the check it offers.
/// `camp`: a progression step's brief, for the hierarchy node of its camp. Returns the check.
#[allow(clippy::too_many_arguments)]
fn npc_step(ctx: &mut Ctx, t: &QuestTemplate, items: &[ItemKey], si: usize, region: RegionId, who: &str, phase: Option<Phase>, camp: Option<&[ItemKey]>) -> String {
    let step = &t.steps[si];
    let gives = key(items, step.gives);
    let needs = needs_req(t, items, si);
    let creq = match phase {
        Some(ph) => all(vec![needs.clone(), at(ph)]),
        None => needs.clone(),
    };
    let words = Words::new(ctx, t, items, si, who, region);
    let rid = ctx.region(region).id.clone();
    let c = ctx.check(&rid, &gives, CheckKind::Npc, &words.fill(step.label), creq);
    if let Some(caps) = camp {
        let node = place(ctx, region, "npc", &format!("{who}'s camp"), std::slice::from_ref(&gives), needs.clone());
        ctx.node_mut(node).entry_caps = caps.to_vec();
    }
    // the NPC moves on to its second line once the gift is the player's; a gift there are many of
    // (a heart piece) cannot tell, so then it moves on once the player could make the trade
    let after = if ctx.items.get(&gives).map(|d| d.kind) == Some(ItemKind::Collectible) { needs } else { has(&gives, None) };
    let stages = [stage_at(ctx, region, NONE, &words.fill(step.before), vec![c.id.clone()]), stage_at(ctx, region, after, &words.fill(step.after), vec![])]
        .into_iter()
        .map(|mut st| {
            st.phase = phase;
            st
        })
        .collect();
    let id = if t.npcs() == 1 { t.id.to_owned() } else { format!("{}{si}", t.id) };
    ctx.npcs.push(Npc { id, name: who.into(), role: t.npc.role.into(), icon: t.npc.icon.into(), color: t.color.into(), stages });
    c.id
}

/// The check `place_item` just made.
fn last_check(ctx: &Ctx) -> String {
    ctx.checks.last().expect("place_item makes a check").id.clone()
}

/// A progression quest's step, in the region the lock graph gave it.
pub fn realise_step(ctx: &mut Ctx, rng: &mut Rng, region: RegionId, p: PId) -> Result<(), String> {
    let pl = ctx.payloads[p].clone();
    let (ti, si) = pl.data.as_ref().and_then(|d| d.quest).ok_or("a quest payload names no quest step")?;
    let t = &QUESTS[ti];
    let caps = pl.caps.clone().unwrap_or_default();
    let b = ctx.bound.iter().position(|b| b.t.id == t.id).ok_or_else(|| format!("quest {} was not planned", t.id))?;
    let items = ctx.bound[b].items.clone();
    let bs = match t.steps[si].role {
        Role::Hidden => {
            place_item(ctx, rng, region, &pl.provides[0], &caps, true, false);
            BoundStep { check: last_check(ctx), who: None, region }
        }
        Role::Npc => {
            let free = free_names(ctx);
            let who = free[rng.int(free.len())];
            let check = npc_step(ctx, t, &items, si, region, who, None, Some(&caps));
            BoundStep { check, who: Some(who.into()), region }
        }
        Role::Scatter(_) => return Err(format!("quest {}: a progression step is one place", t.id)),
    };
    ctx.bound[b].steps[si].push(bs);
    Ok(())
}

/// A region holding this many things per screen (×1000, counting one for what is added) has no room
/// for an optional quest's NPC or alcove: the tile pass would not fit it.
pub const CROWDED: usize = 4000;

/// How crowded a region is: its features and NPCs, plus the one about to be added, per screen (×1000).
pub fn crowding(ctx: &Ctx, r: RegionId) -> usize {
    let reg = ctx.region(r);
    let things = reg.feats.len() + ctx.npcs.iter().filter(|n| n.stages.iter().any(|s| s.loc == reg.id)).count();
    (things + 1) * 1000 / reg.screens.max(1)
}

/// An optional quest, bound once the world exists: `roomy` are the regions that can hold things.
/// It is left out (`Ok(false)`) when the world has too few uncrowded regions for the distinct
/// sites it asks for; the registry item it would give is then hidden in a chest (see
/// [`orphaned_gifts`]).
pub fn bind_free(ctx: &mut Ctx, rng: &mut Rng, t: &'static QuestTemplate, roomy: &[RegionId], town: Option<RegionId>, time_ok: bool) -> Result<bool, String> {
    validate_quest(t)?;
    // a tool a step asks for must be one this world holds
    for (si, st) in t.steps.iter().enumerate() {
        for &(th, _) in st.needs {
            if let Thing::Item(id) = th {
                if !t.steps[..si].iter().any(|o| o.gives == th) && !ctx.checks.iter().any(|c| c.item == id.key()) {
                    return Err(format!("quest {}: step {si} needs the {}, which this world does not hold", t.id, id.def().name));
                }
            }
        }
    }
    if roomy.is_empty() {
        return Err(format!("quest {}: no region can hold it", t.id));
    }
    let time_npcs = ctx.settings.time_npcs;
    let hours: Vec<Option<Phase>> = t
        .steps
        .iter()
        .map(|st| match st.hours {
            Hours::Always => None,
            Hours::Keeps if time_ok && rng.chance(time_npcs * 0.6) => Some(if rng.chance(0.5) { Phase::Night } else { Phase::Day }),
            Hours::Keeps => None,
            Hours::Only(ph) => time_ok.then_some(ph),
        })
        .collect();
    let names: Vec<&str> = if t.npcs() > 0 { rng.shuffle(&free_names(ctx)).into_iter().take(t.npcs()).collect() } else { vec![] };

    // sites: distinct regions in the order of one shuffle, leaving out crowded ones (they hold
    // nothing more) and the town where the quest has a step there (it holds its own NPCs)
    let shuffled = rng.shuffle(roomy);
    let town = town.filter(|r| roomy.contains(r));
    let wants_town = t.steps.iter().any(|st| st.site == Site::Town) || matches!(t.outcome, Outcome::Opens { holds: Some((_, Site::Town)), .. });
    let open: Vec<RegionId> = shuffled.into_iter().filter(|&r| !(wants_town && town == Some(r)) && crowding(ctx, r) < CROWDED).collect();
    let own = |site: Site| site == Site::Region || (site == Site::Town && town.is_none());
    let mut wanted: usize = t.steps.iter().filter(|st| own(st.site)).map(|st| if let Role::Scatter(n) = st.role { n as usize } else { 1 }).sum();
    if let Outcome::Opens { holds: Some((_, site)), .. } = t.outcome {
        wanted += usize::from(own(site));
    }
    if open.len() < wanted {
        return Ok(false);
    }
    let mut next = open.into_iter();
    let mut site_of = |site: Site, n: u32, sites: &[Vec<RegionId>]| -> Vec<RegionId> {
        match (site, town) {
            (Site::With(k), _) => sites[k].clone(),
            (Site::Town, Some(r)) => vec![r],
            _ => (0..n).map(|_| next.next().expect("counted above")).collect(),
        }
    };
    let mut sites: Vec<Vec<RegionId>> = Vec::new();
    for st in t.steps {
        let n = if let Role::Scatter(n) = st.role { n } else { 1 };
        let s = site_of(st.site, n, &sites);
        sites.push(s);
    }
    let holds = match t.outcome {
        Outcome::Opens { holds: Some((th, site)), label, .. } => Some((th, site_of(site, 1, &sites)[0], label)),
        _ => None,
    };
    let items = define_items(ctx, rng, t);
    let mut bq = BoundQuest::new(t, items.clone());
    let mut k = 0;
    for (si, st) in t.steps.iter().enumerate() {
        for &r in &sites[si] {
            let bs = match st.role {
                Role::Npc => {
                    let who = names[k % names.len()];
                    k += 1;
                    let check = npc_step(ctx, t, &items, si, r, who, hours[si], None);
                    BoundStep { check, who: Some(who.into()), region: r }
                }
                Role::Hidden | Role::Scatter(_) => {
                    // behind anything the player owns on arrival: a cave, a tool's alcove, a chest in the open
                    let caps = ctx.node(ctx.region(r).hnode).entry_caps.clone();
                    place_item(ctx, rng, r, key(&items, st.gives), &caps, false, false);
                    BoundStep { check: last_check(ctx), who: None, region: r }
                }
            };
            bq.steps[si].push(bs);
        }
    }
    // the shut thing the flag opens stands from the start, whether or not the quest is done
    if let (Some((th, r, label)), Some(flag)) = (holds, t.flag()) {
        let g = gate_for(flag).ok_or_else(|| format!("quest {}: its flag opens nothing", t.id))?;
        let it = key(&items, th);
        let what = ctx.items.get(&it).map_or_else(String::new, |d| d.name.clone());
        bq.alcove = Some(alcove(ctx, r, &it, &g, None, &format!("{label} ({what})")).id);
    }
    ctx.bound.push(bq);
    Ok(true)
}

/// Registry items that only a quest left unbound (off, or with no room in this world) would give,
/// and no bound quest gives: the world still needs them (the Big Wallet buys the shop's heart
/// piece), so they are hidden in a chest.
pub fn orphaned_gifts(ctx: &Ctx) -> Vec<ItemId> {
    let given = |id: ItemId| ctx.bound.iter().flat_map(|b| b.t.steps).any(|st| st.gives == Thing::Item(id));
    QUESTS
        .iter()
        .filter(|t| !ctx.bound.iter().any(|b| b.t.id == t.id))
        .flat_map(|t| t.steps)
        .filter_map(|st| match st.gives {
            Thing::Item(id) if id.def().kind != ItemKind::Collectible && !given(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// The quest records of every bound template, in the order they were bound.
pub fn record_quests(ctx: &mut Ctx) -> Result<(), String> {
    for b in ctx.bound.clone() {
        let t = b.t;
        let mut steps = Vec::new();
        let mut last_who = String::new();
        for (si, st) in t.steps.iter().enumerate() {
            if b.steps[si].is_empty() {
                return Err(format!("quest {}: step {si} was never placed", t.id));
            }
            for bs in &b.steps[si] {
                let words = Words::new(ctx, t, &b.items, si, bs.who.as_deref().unwrap_or(""), bs.region);
                if let Some(w) = &bs.who {
                    last_who = w.clone();
                }
                steps.push(QuestStep { text: words.fill(st.text), req: needs_req(t, &b.items, si), check: Some(bs.check.clone()) });
            }
        }
        let gift = key(&b.items, t.steps[t.steps.len() - 1].gives);
        let reward = match t.outcome {
            Outcome::Reward => gift,
            Outcome::Opens { text, holds, .. } => {
                steps.push(QuestStep { text: text.into(), req: has(&gift, None), check: b.alcove.clone() });
                holds.map_or(gift, |(th, _)| key(&b.items, th))
            }
        };
        ctx.quests.push(Quest { id: format!("q.{}", t.id), name: t.name.replace("{who}", &last_who), main: false, reward, steps });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use canon::serde_json::{json, Value};
    use content::{NpcLook, QuestItem, QuestStepDef};
    use pcore::settings::{normalize_settings, SettingKey};

    const STEP: QuestStepDef = QuestStepDef {
        role: Role::Npc,
        site: Site::Region,
        needs: &[],
        gives: Thing::Made(0),
        hours: Hours::Always,
        before: "before",
        after: "after",
        label: "{who}'s test",
        text: "{who} gives the {gives}",
    };
    const ITEMS: &[QuestItem] = &[QuestItem { id: "quest:test", kind: ItemKind::Quest, names: &[("Test", "?")] }];
    const TEMPLATE: QuestTemplate = QuestTemplate {
        id: "test",
        name: "Test",
        setting: SettingKey::TradeQuest,
        progression: false,
        color: "#fff",
        npc: NpcLook { role: "Test", icon: "?" },
        items: ITEMS,
        steps: &[STEP],
        outcome: Outcome::Reward,
    };
    static FINE: QuestTemplate = TEMPLATE;
    /// its only step needs an item nothing gives
    static NOTHING_GIVES: QuestTemplate = QuestTemplate { steps: &[QuestStepDef { needs: &[(Thing::Made(1), 1)], ..STEP }], ..TEMPLATE };
    /// it needs a tool, which a world can be made without
    static NEEDS_LANTERN: QuestTemplate = QuestTemplate { steps: &[QuestStepDef { needs: &[(Thing::Item(ItemId::Lantern), 1)], ..STEP }], ..TEMPLATE };

    fn bind(t: &'static QuestTemplate, settings: Value) -> Result<bool, String> {
        let mut bp = crate::logic::build_blueprint(7, &normalize_settings(Some(&settings))).unwrap();
        let roomy: Vec<RegionId> = bp.ctx.stacks.iter().enumerate().flat_map(|(stack, st)| (0..st.regions.len()).map(move |idx| RegionId { stack, idx })).collect();
        let checks = bp.ctx.checks.len();
        let r = bind_free(&mut bp.ctx, &mut Rng::new(1), t, &roomy, None, true);
        if r.is_err() {
            assert_eq!(bp.ctx.checks.len(), checks, "a rejected template leaves nothing behind");
        }
        r
    }

    #[test]
    fn an_impossible_template_is_rejected_by_the_binder() {
        assert!(bind(&NOTHING_GIVES, json!({})).unwrap_err().contains("needs"));
        assert!(bind(&NEEDS_LANTERN, json!({ "items": { "lantern": { "enabled": false } } })).unwrap_err().contains("Lantern"));
        // the same template binds in a world that has the tool
        assert!(bind(&NEEDS_LANTERN, json!({})).unwrap());
        assert!(bind(&FINE, json!({})).unwrap());
    }
}
