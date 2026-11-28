//! Port of `demo/src/core/solver.ts`.
//! Sphere search over the flat logic graph.
//!
//! Soundness rules (the things that make "no deadlock" true by construction):
//!  * Inventory only grows. Gates that take a tool, a flag or a count are permanent knowledge.
//!  * `use` requirements never count ammo. A consumable is either RENEWABLE (container owned +
//!    a source reachable whose own requirement holds) or unusable. Sources that themselves need
//!    the consumable can never bootstrap it, because the fixpoint starts from "nothing renewable".
//!  * Small keys use worst-case logic: a locked door only opens in logic when the player owns
//!    enough keys to open EVERY locked door currently in front of them, in any order.
//!
//! Edges and checks are referred to by their index in the graph's arrays where the TS holds the
//! objects themselves.

use crate::record::Record;
use crate::req::{eval_req, owned, Caps};
use crate::types::{Collected, Edge, ItemDef, ItemId, LocId, LogicGraph, Solution, Sphere};
use jsnum::{JsMap, JsSet};

#[derive(Clone, Debug, Default)]
pub struct SolveOpts<'a> {
    pub start: Option<LocId>,
    pub inv: Option<Vec<(ItemId, f64)>>,
    /** pretend these items do not exist (used for "is item X required for Y" analysis) */
    pub without: Option<&'a JsSet<ItemId>>,
    /** skip these checks */
    pub skip_checks: Option<&'a JsSet<String>>,
    /** zones that may not be entered ("is X obtainable without going in here?") */
    pub blocked: Option<&'a JsSet<LocId>>,
}

/// `e.lock` read as a truth value
fn has_lock(e: &Edge) -> bool {
    e.lock.as_deref().is_some_and(|l| !l.is_empty())
}

struct Search<'a> {
    g: &'a LogicGraph,
    items: &'a Record<ItemDef>,
    without: Option<&'a JsSet<ItemId>>,
    blocked: Option<&'a JsSet<LocId>>,
    caps: Caps,
    reach: JsSet<LocId>,
    opened: JsSet<String>,
    opened_by_scope: JsMap<String, f64>,
    /** edges by the zone they leave (both ends unless one-way) */
    out: JsMap<LocId, Vec<usize>>,
    checks_at: JsMap<LocId, Vec<usize>>,
    /** edges leaving the reached set that were not passable yet: (edge, to) */
    pend: Vec<(usize, LocId)>,
    /** unopened locked doors touching the reached set */
    locks: JsMap<String, usize>,
    /** checks in reached zones that could not be collected yet */
    pend_checks: Vec<usize>,
}

impl Search<'_> {
    fn update_renewable(&mut self) {
        let mut changed = true;
        while changed {
            changed = false;
            for s in &self.g.sources {
                if self.caps.renewable.has(s.gives.as_str()) || self.without.is_some_and(|w| w.has(s.gives.as_str())) || !self.reach.has(s.loc.as_str()) {
                    continue;
                }
                let def = self.items.get(&s.gives);
                if let Some(c) = def.and_then(|d| d.container.as_deref()).filter(|c| !c.is_empty()) {
                    if !owned(&self.caps.inv, c) {
                        continue;
                    }
                }
                if eval_req(&s.req, &self.caps, self.items) {
                    self.caps.renewable.add(s.gives.clone());
                    changed = true;
                }
            }
        }
    }

    fn enter(&mut self, u: &str, fresh: Option<&mut Vec<LocId>>) {
        self.reach.add(u.to_owned());
        if let Some(f) = fresh {
            f.push(u.to_owned());
        }
        let g = self.g;
        if let Some(es) = self.out.get(u).cloned() {
            for ei in es {
                let e = &g.edges[ei];
                let v = if e.a == u { &e.b } else { &e.a };
                if self.blocked.is_some_and(|b| b.has(v.as_str())) {
                    continue;
                }
                if has_lock(e) && !self.opened.has(e.id.as_str()) {
                    self.locks.set(e.id.clone(), ei);
                }
                if !self.reach.has(v.as_str()) {
                    self.pend.push((ei, v.clone()));
                }
            }
        }
        if let Some(cs) = self.checks_at.get(u) {
            for &c in cs {
                self.pend_checks.push(c);
            }
        }
    }

    /// grow `reach` through every edge that is passable right now; returns newly reached locs
    fn expand(&mut self) -> (Vec<LocId>, Vec<String>) {
        let mut fresh: Vec<LocId> = Vec::new();
        let mut doors: Vec<String> = Vec::new();
        let g = self.g;
        let mut progress = true;
        while progress {
            progress = false;
            self.update_renewable();
            // one sweep over the waiting edges; zones reached during the sweep append theirs to the end
            let mut keep = 0;
            let mut i = 0;
            while i < self.pend.len() {
                let p = self.pend[i].clone();
                i += 1;
                if self.reach.has(p.1.as_str()) {
                    continue;
                }
                let e = &g.edges[p.0];
                if (has_lock(e) && !self.opened.has(e.id.as_str())) || !eval_req(&e.req, &self.caps, self.items) {
                    self.pend[keep] = p;
                    keep += 1;
                    continue;
                }
                self.enter(&p.1, Some(&mut fresh));
                progress = true;
            }
            self.pend.truncate(keep);
            // worst-case small keys, per dungeon scope: a door between two reached rooms still counts,
            // because the player could spend a key on it
            let mut frontier: JsMap<String, Vec<usize>> = JsMap::new();
            for &ei in self.locks.values() {
                let e = &g.edges[ei];
                if !eval_req(&e.req, &self.caps, self.items) {
                    continue;
                }
                frontier.get_or_insert_with(e.lock.clone().unwrap(), Vec::new).push(ei);
            }
            for (scope, fs) in frontier.iter() {
                let left = self.caps.inv.get(format!("key:{scope}").as_str()).copied().unwrap_or(0.0) - self.opened_by_scope.get(scope.as_str()).copied().unwrap_or(0.0);
                if left >= fs.len() as f64 {
                    for &ei in fs {
                        let id = &g.edges[ei].id;
                        self.opened.add(id.clone());
                        self.locks.delete(id.as_str());
                        doors.push(id.clone());
                    }
                    let n = self.opened_by_scope.get(scope.as_str()).copied().unwrap_or(0.0) + fs.len() as f64;
                    self.opened_by_scope.set(scope.clone(), n);
                    progress = true;
                }
            }
        }
        (fresh, doors)
    }
}

pub fn solve(g: &LogicGraph, items: &Record<ItemDef>, opts: &SolveOpts) -> Solution {
    let inv: JsMap<ItemId, f64> = opts.inv.clone().unwrap_or_default().into_iter().collect();
    let caps = Caps { inv, renewable: JsSet::new(), any_time: Some(g.time_flows) };
    let mut done: JsSet<String> = JsSet::new();
    let mut loc_sphere: Record<f64> = Record::new();
    let mut check_sphere: Record<f64> = Record::new();
    let mut spheres: Vec<Sphere> = Vec::new();

    let mut out: JsMap<LocId, Vec<usize>> = JsMap::new();
    for (ei, e) in g.edges.iter().enumerate() {
        out.get_or_insert_with(e.a.clone(), Vec::new).push(ei);
        if e.one_way != Some(true) {
            out.get_or_insert_with(e.b.clone(), Vec::new).push(ei);
        }
    }

    // Incremental bookkeeping, so a solve costs about (edges + checks) x spheres instead of
    // rescanning the whole graph on every step. Large worlds run thousands of solves.
    let mut checks_at: JsMap<LocId, Vec<usize>> = JsMap::new();
    for (ci, c) in g.checks.iter().enumerate() {
        checks_at.get_or_insert_with(c.loc.clone(), Vec::new).push(ci);
    }
    let mut st = Search {
        g,
        items,
        without: opts.without,
        blocked: opts.blocked,
        caps,
        reach: JsSet::new(),
        opened: JsSet::new(),
        opened_by_scope: JsMap::new(),
        out,
        checks_at,
        pend: Vec::new(),
        locks: JsMap::new(),
        pend_checks: Vec::new(),
    };
    let start = opts.start.clone().unwrap_or_else(|| g.start.clone());
    st.enter(&start, None);

    for k in 0..100000 {
        let (mut locs, doors) = st.expand();
        if k == 0 {
            locs.insert(0, start.clone());
        }
        for l in &locs {
            loc_sphere.set(l.clone(), k as f64);
        }
        let mut collected: Vec<Collected> = Vec::new();
        let mut waiting: Vec<usize> = Vec::new();
        for &ci in &st.pend_checks {
            let c = &g.checks[ci];
            if opts.skip_checks.is_some_and(|s| s.has(c.id.as_str())) || opts.without.is_some_and(|w| w.has(c.item.as_str())) {
                continue;
            }
            if !eval_req(&c.req, &st.caps, items) {
                waiting.push(ci);
                continue;
            }
            done.add(c.id.clone());
            check_sphere.set(c.id.clone(), k as f64);
            collected.push(Collected { check: c.id.clone(), item: c.item.clone() });
        }
        st.pend_checks = waiting;
        for c in &collected {
            let n = st.caps.inv.get(c.item.as_str()).copied().unwrap_or(0.0) + 1.0;
            st.caps.inv.set(c.item.clone(), n);
        }
        st.update_renewable();
        if locs.is_empty() && collected.is_empty() && doors.is_empty() {
            break;
        }
        spheres.push(Sphere {
            index: k as f64,
            new_locs: locs,
            collected,
            opened: doors,
            inv: st.caps.inv.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            renewable: st.caps.renewable.iter().cloned().collect(),
        });
    }

    Solution {
        ok: st.caps.inv.get(g.goal.as_str()).copied().unwrap_or(0.0) > 0.0,
        spheres,
        loc_sphere,
        check_sphere,
        unreached_checks: g.checks.iter().filter(|c| !done.has(c.id.as_str())).map(|c| c.id.clone()).collect(),
    }
}

/// Items whose removal makes `target` unreachable: the inventory every player must hold there.
pub fn required_for(g: &LogicGraph, items: &Record<ItemDef>, target: &str, candidates: &[ItemId]) -> Vec<ItemId> {
    candidates
        .iter()
        .filter(|it| {
            let without: JsSet<ItemId> = [(*it).clone()].into_iter().collect();
            solve(g, items, &SolveOpts { without: Some(&without), ..Default::default() }).loc_sphere.get(target).is_none()
        })
        .cloned()
        .collect()
}
