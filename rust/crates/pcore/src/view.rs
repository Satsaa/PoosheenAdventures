//! Port of `demo/src/core/view.ts`.
//! What the world looks like after sphere k of the solver's playthrough. Pure function of World.

use crate::record::Record;
use crate::req::{eval_req, Caps};
use crate::types::{GateKind, ItemId, LocId, Phase, World};
use canon::{Canon, CV};
use jsnum::{math, JsSet};

/// Day runs from 6:00 to 18:00.
pub fn phase_at(hours: f64) -> Phase {
    if (6.0..18.0).contains(&hours) {
        Phase::Day
    } else {
        Phase::Night
    }
}

#[derive(Clone, Debug)]
pub struct WorldState {
    pub sphere: f64,
    /** time of day, 0..24 */
    pub hours: f64,
    pub phase: Phase,
    pub reachable: JsSet<LocId>,
    pub fresh: JsSet<LocId>,
    pub inv: Record<f64>,
    pub renewable: JsSet<ItemId>,
    /** map object ids: opened chests, cleared gates, unlocked doors */
    pub done: JsSet<String>,
    /** map object ids of NPC stages that are not the active one */
    pub hidden: JsSet<String>,
    /** active stage index per npc id; -1 while the NPC has not appeared */
    pub npc_stage: Record<f64>,
    /** items picked up in exactly this sphere */
    pub gained: Vec<ItemId>,
}

fn set_cv(s: &JsSet<String>) -> CV {
    CV::Set(s.iter().map(|x| CV::Str(x.clone())).collect())
}

impl Canon for WorldState {
    fn to_cv(&self) -> CV {
        CV::Obj(vec![
            ("sphere".into(), self.sphere.to_cv()),
            ("hours".into(), self.hours.to_cv()),
            ("phase".into(), self.phase.to_cv()),
            ("reachable".into(), set_cv(&self.reachable)),
            ("fresh".into(), set_cv(&self.fresh)),
            ("inv".into(), self.inv.to_cv()),
            ("renewable".into(), set_cv(&self.renewable)),
            ("done".into(), set_cv(&self.done)),
            ("hidden".into(), set_cv(&self.hidden)),
            ("npcStage".into(), self.npc_stage.to_cv()),
            ("gained".into(), self.gained.to_cv()),
        ])
    }
    fn from_cv(_: &canon::serde_json::Value) -> canon::Result<Self> {
        Err("WorldState is not read back".into())
    }
}

/// `stateAt(world, k, hours = 10)`
pub fn state_at(world: &World, k: f64, hours: f64) -> WorldState {
    let phase = phase_at(hours);
    let sol = &world.solution;
    let k = math::max(0.0, math::min(sol.spheres.len() as f64 - 1.0, k));
    // (`sol.spheres[k]`: undefined past the end, and for a k that is not an integer)
    let sp = if k.fract() == 0.0 { sol.spheres.get(k as usize) } else { None };
    let inv = sp.map(|s| s.inv.clone()).unwrap_or_default();
    let caps = Caps {
        inv: inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(),
        renewable: sp.map(|s| s.renewable.iter().cloned().collect()).unwrap_or_default(),
        any_time: Some(world.graph.time_flows),
    };
    let mut reachable: JsSet<LocId> = JsSet::new();
    let mut fresh: JsSet<LocId> = JsSet::new();
    for (loc, &s) in sol.loc_sphere.entries() {
        if s <= k {
            reachable.add(loc.clone());
        }
        if s == k {
            fresh.add(loc.clone());
        }
    }
    let mut done: JsSet<String> = JsSet::new();
    for (check, &s) in sol.check_sphere.entries() {
        if s <= k {
            done.add(format!("o.{check}"));
        }
    }
    // spheres.slice(0, k + 1)
    let end = (math::trunc(k + 1.0) as usize).min(sol.spheres.len());
    let unlocked: JsSet<String> = sol.spheres[..end].iter().flat_map(|s| s.opened.iter().cloned()).collect();
    for e in &world.graph.edges {
        let open = if e.lock.as_deref().is_some_and(|l| !l.is_empty()) {
            unlocked.has(e.id.as_str())
        } else {
            e.gate != GateKind::Open
                && e.gate != GateKind::Ledge
                && e.gate != GateKind::Portal
                && e.gate != GateKind::Shore
                && e.gate != GateKind::Waterfall
                && eval_req(&e.req, &caps, &world.items)
        };
        if open {
            done.add(format!("g.{}", e.id));
        }
    }
    let mut hidden: JsSet<String> = JsSet::new();
    let mut npc_stage: Record<f64> = Record::new();
    for n in &world.npcs {
        let mut active = -1.0; // -1: this NPC has not appeared yet
        for (i, st) in n.stages.iter().enumerate() {
            if eval_req(&st.when, &caps, &world.items) {
                active = i as f64;
            }
        }
        npc_stage.set(n.id.clone(), active);
        // an NPC that keeps hours is simply not out at the wrong time of day
        for (i, st) in n.stages.iter().enumerate() {
            if i as f64 != active || st.phase.is_some_and(|p| p != phase) {
                hidden.add(format!("o.{}.{i}", n.id));
            }
        }
    }
    // night creatures, moonlit chests, day-time stalls
    for d in &world.dims {
        for o in &d.objects {
            if o.phase.is_some_and(|p| p != phase) {
                hidden.add(o.id.clone());
            }
        }
    }
    WorldState {
        sphere: k,
        hours,
        phase,
        reachable,
        fresh,
        inv,
        renewable: caps.renewable,
        done,
        hidden,
        npc_stage,
        gained: sp.map(|s| s.collected.iter().map(|c| c.item.clone()).collect()).unwrap_or_default(),
    }
}
