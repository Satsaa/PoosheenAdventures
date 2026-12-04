//! Port of `demo/src/core/view.ts`.
//! What the world looks like after sphere k of the solver's playthrough. Pure function of World.

use crate::record::Record;
use crate::req::{eval_req, Caps};
use crate::types::{DimId, GateKind, ItemKey, LocId, ObjKind, Phase, Req, World};
use canon::{Canon, CV};
use indexmap::IndexSet;
use std::collections::HashSet;

/// Day runs from 6:00 to 18:00.
pub fn phase_at(hours: f64) -> Phase {
    if (6.0..18.0).contains(&hours) {
        Phase::Day
    } else {
        Phase::Night
    }
}

/// Like evalReq, but a time requirement only holds in its own phase (when `phase` is known).
pub fn eval_now(req: &Req, caps: &Caps, world: &World, phase: Option<Phase>) -> bool {
    match req {
        Req::Time { phase: p } => eval_req(req, caps, &world.items) && (phase.is_none() || phase == Some(*p)),
        Req::All { of } => of.iter().all(|r| eval_now(r, caps, world, phase)),
        Req::Any { of } => of.iter().any(|r| eval_now(r, caps, world, phase)),
        _ => eval_req(req, caps, &world.items),
    }
}

/// The sets keep the order their members were added in: dumps write them in that order.
#[derive(Clone, Debug)]
pub struct WorldState {
    pub sphere: f64,
    /** time of day, 0..24 */
    pub hours: f64,
    pub phase: Phase,
    pub reachable: IndexSet<LocId>,
    pub fresh: IndexSet<LocId>,
    pub inv: Record<f64>,
    pub renewable: IndexSet<ItemKey>,
    /** map object ids: opened chests, cleared gates, unlocked doors */
    pub done: IndexSet<String>,
    /** map object ids of NPC stages that are not the active one */
    pub hidden: IndexSet<String>,
    /** active stage index per npc id; -1 while the NPC has not appeared */
    pub npc_stage: Record<f64>,
    /** items picked up in exactly this sphere */
    pub gained: Vec<ItemKey>,
    /**
     * The dark chambers (dimension, room index) whose light is not owned yet: drawn pitch black,
     * and nothing in them is shown. (Derived from the world, so dumps leave it out.)
     */
    pub unlit: IndexSet<(DimId, usize)>,
}

impl WorldState {
    /// Tile (x, y) of `dim` is in a chamber still too dark to see.
    pub fn unlit_at(&self, dim: &crate::types::Dimension, x: f64, y: f64) -> bool {
        dim.dark_xy(x, y).is_some_and(|d| self.unlit.contains(&(dim.id.clone(), d.room)))
    }
}

fn set_cv(s: &IndexSet<String>) -> CV {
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
    let k = (sol.spheres.len() as f64 - 1.0).min(k).max(0.0);
    // (`sol.spheres[k]`: undefined past the end, and for a k that is not an integer)
    let sp = if k.fract() == 0.0 { sol.spheres.get(k as usize) } else { None };
    let inv = sp.map(|s| s.inv.clone()).unwrap_or_default();
    let caps = Caps {
        inv: inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(),
        renewable: sp.map(|s| s.renewable.iter().cloned().collect()).unwrap_or_default(),
        any_time: Some(world.graph.time_flows),
    };
    let mut reachable: IndexSet<LocId> = IndexSet::new();
    let mut fresh: IndexSet<LocId> = IndexSet::new();
    for (loc, &s) in sol.loc_sphere.entries() {
        let s = s as f64;
        if s <= k {
            reachable.insert(loc.clone());
        }
        if s == k {
            fresh.insert(loc.clone());
        }
    }
    let mut done: IndexSet<String> = IndexSet::new();
    for (check, &s) in sol.check_sphere.entries() {
        if s as f64 <= k {
            done.insert(format!("o.{check}"));
        }
    }
    // spheres.slice(0, k + 1)
    let end = ((k + 1.0).trunc() as usize).min(sol.spheres.len());
    let unlocked: HashSet<&str> = sol.spheres[..end].iter().flat_map(|s| s.opened.iter().map(String::as_str)).collect();
    for e in &world.graph.edges {
        let open = if e.lock.as_deref().is_some_and(|l| !l.is_empty()) {
            unlocked.contains(e.id.as_str())
        } else {
            e.gate != GateKind::Open
                && e.gate != GateKind::Ledge
                && e.gate != GateKind::Portal
                && e.gate != GateKind::Shore
                && e.gate != GateKind::Waterfall
                && eval_req(&e.req, &caps, &world.items)
        };
        if open {
            done.insert(format!("g.{}", e.id));
        }
    }
    let mut hidden: IndexSet<String> = IndexSet::new();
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
                hidden.insert(format!("o.{}.{i}", n.id));
            }
        }
    }
    // dark chambers: until their light is owned, nothing in them can be seen
    let mut unlit: IndexSet<(DimId, usize)> = IndexSet::new();
    for d in &world.dims {
        for dr in d.dark.iter().flatten() {
            if !eval_req(&dr.lit_by, &caps, &world.items) {
                unlit.insert((d.id.clone(), dr.room));
            }
        }
    }
    // night creatures, moonlit chests, day-time stalls, whatever stands in the dark
    for d in &world.dims {
        for o in &d.objects {
            // (a chamber's doorway, and a thing standing in one: their edge's gate is open)
            if (d.wall_door(o).is_some() || o.kind == ObjKind::Gate)
                && o.edge_id.as_ref().is_some_and(|id| done.contains(&format!("g.{id}")))
                && o.req.as_ref().is_none_or(|req| eval_now(req, &caps, world, Some(phase))) {
                done.insert(o.id.clone());
            }
            let dark = || d.dark_xy(o.x, o.y).is_some_and(|dr| unlit.contains(&(d.id.clone(), dr.room)));
            if o.phase.is_some_and(|p| p != phase) || dark() {
                hidden.insert(o.id.clone());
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
        unlit,
    }
}
