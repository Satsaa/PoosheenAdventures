//! Port of `demo/src/gen/lockgraph.ts`.
//! Generic forward lock-and-key builder. The SAME routine builds the region graph of a world,
//! and the room graph of a dungeon; only nodes, candidate adjacencies and payloads differ.
//!
//! Solvable by construction: nodes are attached one at a time, and an edge may only be locked
//! with something the player already owns at that moment. Payloads (what a node must contain)
//! are consumed in the order the parent decided, so the progression order is fixed up front.
//!
//! `Payload` is in `blueprint.rs` (it lives in the payload arena); the payloads are passed by id.

use jsnum::{math, JsMap, JsSet};
use pcore::pending::content::gate_for;
use pcore::req::{at, NONE};
use pcore::rng::Rng;
use pcore::types::{GateKind, ItemId, Phase, Req};

use crate::blueprint::{PId, Payload};

#[derive(Clone, Debug, PartialEq)]
pub struct LockEdge {
    pub a: String,
    pub b: String,
    pub req: Req,
    pub gate: GateKind,
    pub lock: Option<String>,
    pub spends: Option<ItemId>,
    pub label: String,
    /** not a border between neighbours but a crossing of open sea, dock to dock */
    pub sea: Option<bool>,
}

/// `likes(a, b)`: items whose gate fits the border between two nodes
pub type Likes<'a> = &'a dyn Fn(&str, &str) -> Vec<ItemId>;

pub struct LockGraphInput<'a> {
    pub nodes: Vec<String>,
    pub entry: String,
    pub candidates: Vec<(String, String)>,
    /** items owned on entry; usable as gates */
    pub entry_caps: Vec<ItemId>,
    pub payloads: Vec<PId>,
    pub entry_payloads: f64,
    /** chance that a filler edge has no gate at all */
    pub free_chance: f64,
    /** dungeon scope: `key:<scope>` items lock doors */
    pub lock_scope: Option<String>,
    /** theme affinity: items whose gate fits the border between two nodes */
    pub likes: Option<Likes<'a>>,
    /** higher = longer chains, lower = bushier */
    pub depth_bias: Option<f64>,
    /**
     * Pairs joined over water (an island and a coastal region on the same sea). They can only be
     * used once `seaNeeds` is owned; with no such item they are open from the start (a ferry).
     */
    pub sea_candidates: Option<Vec<(String, String)>>,
    pub sea_needs: Option<ItemId>,
    pub sea_req: Option<Req>,
    /** items that are placed like any other but never lock an edge */
    pub no_gate: Option<JsSet<ItemId>>,
    /** nodes too small to hold anything: attached like any other, but never given a payload */
    pub barren: Option<JsSet<String>>,
}

impl LockGraphInput<'_> {
    /// the fields every caller sets; the rest are left out
    pub fn new(nodes: Vec<String>, entry: String, candidates: Vec<(String, String)>, entry_caps: Vec<ItemId>, payloads: Vec<PId>, entry_payloads: f64, free_chance: f64) -> Self {
        Self {
            nodes,
            entry,
            candidates,
            entry_caps,
            payloads,
            entry_payloads,
            free_chance,
            lock_scope: None,
            likes: None,
            depth_bias: None,
            sea_candidates: None,
            sea_needs: None,
            sea_req: None,
            no_gate: None,
            barren: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LockGraphOutput {
    pub edges: Vec<LockEdge>,
    pub order: Vec<String>,
    pub tier: JsMap<String, f64>,
    pub assign: JsMap<String, Vec<PId>>,
    pub caps_at: JsMap<String, Vec<ItemId>>,
    /** number of locked doors between the entry and each node */
    pub lock_depth: JsMap<String, f64>,
    pub unused: Vec<(String, String)>,
}

struct Opt {
    p: String,
    c: String,
    sea: bool,
}

pub fn build_lock_graph(rng: &mut Rng, inp: &LockGraphInput, payloads: &mut [Payload]) -> LockGraphOutput {
    let mut have: Vec<ItemId> = inp.entry_caps.clone();
    let mut pending: Vec<ItemId> = Vec::new(); // freshly obtained items that have not locked anything yet
    let mut queue: std::collections::VecDeque<PId> = inp.payloads.iter().copied().collect();
    let mut assign: JsMap<String, Vec<PId>> = inp.nodes.iter().map(|n| (n.clone(), Vec::new())).collect();
    let mut tier: JsMap<String, f64> = JsMap::new();
    tier.set(inp.entry.clone(), 0.0);
    let mut lock_depth: JsMap<String, f64> = JsMap::new();
    lock_depth.set(inp.entry.clone(), 0.0);
    let mut caps_at: JsMap<String, Vec<ItemId>> = JsMap::new();
    caps_at.set(inp.entry.clone(), have.clone());
    let mut sealed: JsSet<String> = JsSet::new();
    let mut placed: JsSet<String> = JsSet::new();
    placed.add(inp.entry.clone());
    let mut order = vec![inp.entry.clone()];
    let mut edges: Vec<LockEdge> = Vec::new();
    let mut used: JsSet<String> = JsSet::new();
    let key_item = inp.lock_scope.as_ref().map(|s| format!("key:{s}")).unwrap_or_default();
    let mut max_lock = 0.0;
    let no_gate = |it: &str| inp.no_gate.as_ref().is_some_and(|s| s.has(it));
    let barren = |n: &str| inp.barren.as_ref().is_some_and(|s| s.has(n));

    let mut give = |node: &str, n: f64, queue: &mut std::collections::VecDeque<PId>, have: &mut Vec<ItemId>, pending: &mut Vec<ItemId>, sealed: &mut JsSet<String>| {
        let mut i = 0.0;
        while i < n && !queue.is_empty() {
            let p = queue.pop_front().unwrap();
            payloads[p].caps = Some(have.clone());
            assign.get_mut(node).unwrap().push(p);
            if payloads[p].terminal == Some(true) {
                sealed.add(node.to_owned());
            }
            for it in payloads[p].provides.clone() {
                have.push(it.clone());
                if it == key_item || (gate_for(&it).is_some() && !no_gate(&it)) {
                    pending.push(it);
                }
            }
            i += 1.0;
        }
    };
    give(&inp.entry, inp.entry_payloads, &mut queue, &mut have, &mut pending, &mut sealed);

    let key = |a: &str, b: &str| if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") };
    let options = |placed: &JsSet<String>, sealed: &JsSet<String>, have: &[ItemId]| {
        let mut out: Vec<Opt> = Vec::new();
        for (a, b) in &inp.candidates {
            if placed.has(a) && !placed.has(b) && !sealed.has(a) {
                out.push(Opt { p: a.clone(), c: b.clone(), sea: false });
            } else if placed.has(b) && !placed.has(a) && !sealed.has(b) {
                out.push(Opt { p: b.clone(), c: a.clone(), sea: false });
            }
        }
        // the sea opens up once the player can sail it
        if let Some(sc) = &inp.sea_candidates {
            if inp.sea_needs.as_ref().is_none_or(|n| n.is_empty() || have.contains(n)) {
                for (a, b) in sc {
                    if placed.has(a) && !placed.has(b) && !sealed.has(a) {
                        out.push(Opt { p: a.clone(), c: b.clone(), sea: true });
                    } else if placed.has(b) && !placed.has(a) && !sealed.has(b) {
                        out.push(Opt { p: b.clone(), c: a.clone(), sea: true });
                    }
                }
            }
        }
        out
    };
    // `[...order].reverse().find((n) => !inp.barren?.has(n))`
    let last_roomy = |order: &[String]| order.iter().rev().find(|n| !barren(n)).cloned();

    while placed.len() < inp.nodes.len() {
        let mut opts = options(&placed, &sealed, &have);
        if opts.is_empty() {
            // only sealed parents left: unseal rather than leave nodes detached
            sealed.clear();
            opts = options(&placed, &sealed, &have);
        }
        if opts.is_empty() {
            // what is left lies across the sea and the player cannot sail yet: hand out the next
            // payload on land instead, until the Boat turns up
            if queue.is_empty() {
                break;
            }
            let at_node = last_roomy(&order).unwrap_or_else(|| order[0].clone());
            give(&at_node, 1.0, &mut queue, &mut have, &mut pending, &mut sealed);
            continue;
        }
        let roomy: Vec<usize> = (0..opts.len()).filter(|&i| !barren(&opts[i].c)).collect();
        let remaining = inp.nodes.iter().filter(|n| !placed.has(*n) && !barren(n)).count() as f64;
        let ql = queue.len() as f64;
        let progress = !roomy.is_empty() && !queue.is_empty() && (ql >= remaining || rng.chance(ql / remaining + 0.25));
        if progress {
            let keep: JsSet<usize> = roomy.into_iter().collect();
            opts = opts.into_iter().enumerate().filter(|(i, _)| keep.has(i)).map(|x| x.1).collect();
        }

        let mut gate_item: Option<ItemId> = None;
        if progress && !pending.is_empty() {
            let g = pending.remove(0);
            if g == key_item {
                // key doors must chain: a new lock only goes behind every earlier lock
                let deep: Vec<Opt> = opts.iter().filter(|o| lock_depth.get(&o.p).copied() == Some(max_lock)).map(|o| Opt { p: o.p.clone(), c: o.c.clone(), sea: o.sea }).collect();
                if !deep.is_empty() {
                    opts = deep;
                    gate_item = Some(g);
                }
            } else {
                gate_item = Some(g);
            }
        }
        let bias = inp.depth_bias.unwrap_or(1.0);
        let opt = rng.weighted(&opts, |o| {
            let t = *tier.get(&o.p).unwrap();
            let mut w = if progress { 1.0 + t * bias } else { 1.5 };
            if let (Some(g), Some(likes)) = (&gate_item, inp.likes) {
                if likes(&o.p, &o.c).contains(g) {
                    w *= 3.0;
                }
            }
            w
        });
        let (op, oc, osea) = (opt.p.clone(), opt.c.clone(), opt.sea);

        let edge: LockEdge;
        if osea {
            // a sea crossing is its own kind of lock; whatever item was waiting to lock a border waits on
            if let Some(g) = gate_item.take() {
                pending.insert(0, g);
            }
            edge = LockEdge { a: op.clone(), b: oc.clone(), req: inp.sea_req.clone().unwrap_or(NONE), gate: GateKind::Dock, lock: None, spends: None, label: "Sea crossing".into(), sea: Some(true) };
        } else if gate_item.as_deref() == Some(key_item.as_str()) && !key_item.is_empty() {
            edge = LockEdge { a: op.clone(), b: oc.clone(), req: NONE, gate: GateKind::Locked, lock: inp.lock_scope.clone(), spends: None, label: "Locked door".into(), sea: None };
        } else {
            if gate_item.is_none() && !rng.chance(inp.free_chance) {
                let pool: Vec<ItemId> = have.iter().filter(|it| **it != key_item && gate_for(it).is_some() && !no_gate(it)).cloned().collect();
                if !pool.is_empty() {
                    let likes = inp.likes.map(|l| l(&op, &oc)).unwrap_or_default();
                    let index_of = |it: &ItemId| pool.iter().position(|x| x == it).unwrap() as f64;
                    gate_item = Some(rng.weighted(&pool, |it| (1.0 + index_of(it)) * if likes.contains(it) { 3.0 } else { 1.0 }).clone());
                }
            }
            let mut g = gate_item.as_deref().and_then(gate_for);
            // the Sun Dial's doors come in two kinds: some wait for the moon, some for the sun
            if g.as_ref().is_some_and(|g| g.gate == GateKind::Moon) && rng.chance(0.35) {
                g = Some(pcore::pending::content::GateSpec { gate: GateKind::Sun, req: at(Phase::Day), spends: None, label: "Sun door".into() });
            }
            edge = match g {
                Some(g) => LockEdge { a: op.clone(), b: oc.clone(), req: g.req, gate: g.gate, lock: None, spends: g.spends, label: g.label, sea: None },
                None => LockEdge { a: op.clone(), b: oc.clone(), req: NONE, gate: GateKind::Open, lock: None, spends: None, label: "Open path".into(), sea: None },
            };
        }
        let has_lock = edge.lock.is_some();
        edges.push(edge);
        used.add(key(&op, &oc));
        placed.add(oc.clone());
        order.push(oc.clone());
        let t = *tier.get(&op).unwrap() + 1.0;
        tier.set(oc.clone(), t);
        let ld = *lock_depth.get(&op).unwrap() + if has_lock { 1.0 } else { 0.0 };
        lock_depth.set(oc.clone(), ld);
        max_lock = math::max(max_lock, ld);
        caps_at.set(oc.clone(), have.clone());
        if progress {
            let n = math::max(1.0, math::ceil(queue.len() as f64 / remaining));
            give(&oc, n, &mut queue, &mut have, &mut pending, &mut sealed);
        }
    }
    if !queue.is_empty() {
        let at_node = last_roomy(&order).unwrap_or_else(|| order[order.len() - 1].clone());
        let n = queue.len() as f64;
        give(&at_node, n, &mut queue, &mut have, &mut pending, &mut sealed);
    }

    let unused = inp.candidates.iter().filter(|(a, b)| placed.has(a) && placed.has(b) && !used.has(&key(a, b))).cloned().collect();
    LockGraphOutput { edges, order, tier, assign, caps_at, lock_depth, unused }
}
