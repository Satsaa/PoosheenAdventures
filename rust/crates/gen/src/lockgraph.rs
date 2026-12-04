//! Port of `demo/src/gen/lockgraph.ts`.
//! Generic forward lock-and-key builder. The SAME routine builds the region graph of a world,
//! and the room graph of a dungeon; only nodes, candidate adjacencies and payloads differ.
//!
//! Solvable by construction: nodes are attached one at a time, and an edge may only be locked
//! with something the player already owns at that moment. Payloads (what a node must contain)
//! are consumed in the order the parent decided, so the progression order is fixed up front.
//!
//! `Payload` is in `blueprint.rs` (it lives in the payload arena); the payloads are passed by id.

use content::gate_for;
use pcore::req::{at, NONE};
use pcore::rng::Rng;
use pcore::types::{GateKind, ItemKey, Phase, Req};
use std::collections::{HashMap, HashSet, VecDeque};

use crate::blueprint::{PId, Payload};

#[derive(Clone, Debug, PartialEq)]
pub struct LockEdge {
    pub a: String,
    pub b: String,
    pub req: Req,
    pub gate: GateKind,
    pub lock: Option<String>,
    pub spends: Option<ItemKey>,
    pub label: String,
    /** not a border between neighbours but a crossing of open sea, dock to dock */
    pub sea: Option<bool>,
}

/// `likes(a, b)`: items whose gate fits the border between two nodes
pub type Likes<'a> = &'a dyn Fn(&str, &str) -> Vec<ItemKey>;

pub struct LockGraphInput<'a> {
    pub nodes: Vec<String>,
    pub entry: String,
    pub candidates: Vec<(String, String)>,
    /** items owned on entry; usable as gates */
    pub entry_caps: Vec<ItemKey>,
    pub payloads: Vec<PId>,
    pub entry_payloads: usize,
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
    pub sea_needs: Option<ItemKey>,
    pub sea_req: Option<Req>,
    /** items that are placed like any other but never lock an edge */
    pub no_gate: Option<HashSet<ItemKey>>,
    /** nodes too small to hold anything: attached like any other, but never given a payload */
    pub barren: Option<HashSet<String>>,
    /**
     * Where a dark passage (`content::is_passage`) can be built between two nodes; with none it
     * can be built anywhere. A passage gate is a stretch of passage, not a thing in a gap, so it is
     * only put where one fits.
     */
    pub passage_ok: Option<Fits<'a>>,
}

/// `fits(a, b)`: whether something can be built between two nodes
pub type Fits<'a> = &'a dyn Fn(&str, &str) -> bool;

impl LockGraphInput<'_> {
    /// the fields every caller sets; the rest are left out
    pub fn new(nodes: Vec<String>, entry: String, candidates: Vec<(String, String)>, entry_caps: Vec<ItemKey>, payloads: Vec<PId>, entry_payloads: usize, free_chance: f64) -> Self {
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
            passage_ok: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LockGraphOutput {
    pub edges: Vec<LockEdge>,
    pub order: Vec<String>,
    /** number of edges between the entry and each node */
    pub tier: HashMap<String, u32>,
    pub assign: HashMap<String, Vec<PId>>,
    pub caps_at: HashMap<String, Vec<ItemKey>>,
    /** number of locked doors between the entry and each node */
    pub lock_depth: HashMap<String, u32>,
    pub unused: Vec<(String, String)>,
}

#[derive(Clone)]
struct Opt {
    p: String,
    c: String,
    sea: bool,
}

pub fn build_lock_graph(rng: &mut Rng, inp: &LockGraphInput, payloads: &mut [Payload]) -> LockGraphOutput {
    let mut have: Vec<ItemKey> = inp.entry_caps.clone();
    let mut pending: Vec<ItemKey> = Vec::new(); // freshly obtained items that have not locked anything yet
    let mut queue: VecDeque<PId> = inp.payloads.iter().copied().collect();
    let mut assign: HashMap<String, Vec<PId>> = inp.nodes.iter().map(|n| (n.clone(), Vec::new())).collect();
    let mut tier = HashMap::from([(inp.entry.clone(), 0)]);
    let mut lock_depth = HashMap::from([(inp.entry.clone(), 0)]);
    let mut caps_at = HashMap::from([(inp.entry.clone(), have.clone())]);
    let mut sealed: HashSet<String> = HashSet::new();
    let mut placed = HashSet::from([inp.entry.clone()]);
    let mut order = vec![inp.entry.clone()];
    let mut edges: Vec<LockEdge> = Vec::new();
    // the candidate pairs that became edges, either way round
    let mut used: HashSet<(String, String)> = HashSet::new();
    let key_item = inp.lock_scope.as_ref().map(|s| format!("key:{s}")).unwrap_or_default();
    let mut max_lock = 0;
    let no_gate = |it: &str| inp.no_gate.as_ref().is_some_and(|s| s.contains(it));
    let barren = |n: &str| inp.barren.as_ref().is_some_and(|s| s.contains(n));
    let passage_item = |it: &str| gate_for(it).is_some_and(|g| content::is_passage(g.gate));
    let passage_ok = |a: &str, b: &str| inp.passage_ok.is_none_or(|f| f(a, b));

    let mut give = |node: &str, n: usize, queue: &mut VecDeque<PId>, have: &mut Vec<ItemKey>, pending: &mut Vec<ItemKey>, sealed: &mut HashSet<String>| {
        for _ in 0..n {
            let Some(p) = queue.pop_front() else { break };
            payloads[p].caps = Some(have.clone());
            assign.get_mut(node).unwrap().push(p);
            if payloads[p].terminal == Some(true) {
                sealed.insert(node.to_owned());
            }
            for it in payloads[p].provides.clone() {
                have.push(it.clone());
                if it == key_item || (gate_for(&it).is_some() && !no_gate(&it)) {
                    pending.push(it);
                }
            }
        }
    };
    give(&inp.entry, inp.entry_payloads, &mut queue, &mut have, &mut pending, &mut sealed);

    let key = |a: &str, b: &str| if a < b { (a.to_owned(), b.to_owned()) } else { (b.to_owned(), a.to_owned()) };
    let options = |placed: &HashSet<String>, sealed: &HashSet<String>, have: &[ItemKey]| {
        let mut out: Vec<Opt> = Vec::new();
        for (a, b) in &inp.candidates {
            if placed.contains(a) && !placed.contains(b) && !sealed.contains(a) {
                out.push(Opt { p: a.clone(), c: b.clone(), sea: false });
            } else if placed.contains(b) && !placed.contains(a) && !sealed.contains(b) {
                out.push(Opt { p: b.clone(), c: a.clone(), sea: false });
            }
        }
        // the sea opens up once the player can sail it
        if let Some(sc) = &inp.sea_candidates {
            if inp.sea_needs.as_ref().is_none_or(|n| n.is_empty() || have.contains(n)) {
                for (a, b) in sc {
                    if placed.contains(a) && !placed.contains(b) && !sealed.contains(a) {
                        out.push(Opt { p: a.clone(), c: b.clone(), sea: true });
                    } else if placed.contains(b) && !placed.contains(a) && !sealed.contains(b) {
                        out.push(Opt { p: b.clone(), c: a.clone(), sea: true });
                    }
                }
            }
        }
        out
    };
    // the latest node that can hold a payload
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
            give(&at_node, 1, &mut queue, &mut have, &mut pending, &mut sealed);
            continue;
        }
        let roomy = opts.iter().any(|o| !barren(&o.c));
        let remaining = inp.nodes.iter().filter(|n| !placed.contains(*n) && !barren(n)).count();
        let ql = queue.len();
        let progress = roomy && ql > 0 && (ql >= remaining || rng.chance(ql as f64 / remaining as f64 + 0.25));
        if progress {
            opts.retain(|o| !barren(&o.c));
        }

        let mut gate_item: Option<ItemKey> = None;
        if progress && !pending.is_empty() {
            let g = pending.remove(0);
            if g == key_item {
                // key doors must chain: a new lock only goes behind every earlier lock
                let deep: Vec<Opt> = opts.iter().filter(|o| lock_depth[&o.p] == max_lock).cloned().collect();
                if !deep.is_empty() {
                    opts = deep;
                    gate_item = Some(g);
                }
            } else if passage_item(&g) && inp.passage_ok.is_some() {
                // a dark passage only goes where one fits; with nowhere for it yet, it waits its turn
                let fit: Vec<Opt> = opts.iter().filter(|o| !o.sea && passage_ok(&o.p, &o.c)).cloned().collect();
                if fit.is_empty() {
                    pending.push(g);
                } else {
                    opts = fit;
                    gate_item = Some(g);
                }
            } else {
                gate_item = Some(g);
            }
        }
        let bias = inp.depth_bias.unwrap_or(1.0);
        let opt = rng.weighted(&opts, |o| {
            let mut w = if progress { 1.0 + f64::from(tier[&o.p]) * bias } else { 1.5 };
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
                let pool: Vec<ItemKey> = have.iter().filter(|it| **it != key_item && gate_for(it).is_some() && !no_gate(it) && (!passage_item(it) || passage_ok(&op, &oc))).cloned().collect();
                if !pool.is_empty() {
                    let likes = inp.likes.map(|l| l(&op, &oc)).unwrap_or_default();
                    let index_of = |it: &ItemKey| pool.iter().position(|x| x == it).unwrap() as f64;
                    gate_item = Some(rng.weighted(&pool, |it| (1.0 + index_of(it)) * if likes.contains(it) { 3.0 } else { 1.0 }).clone());
                }
            }
            let mut g = gate_item.as_deref().and_then(gate_for);
            // the Sun Dial's doors come in two kinds: some wait for the moon, some for the sun
            if g.as_ref().is_some_and(|g| g.gate == GateKind::Moon) && rng.chance(0.35) {
                g = Some(content::GateSpec { gate: GateKind::Sun, req: at(Phase::Day), spends: None, label: "Sun door".into() });
            }
            edge = match g {
                Some(g) => LockEdge { a: op.clone(), b: oc.clone(), req: g.req, gate: g.gate, lock: None, spends: g.spends, label: g.label, sea: None },
                None => LockEdge { a: op.clone(), b: oc.clone(), req: NONE, gate: GateKind::Open, lock: None, spends: None, label: "Open path".into(), sea: None },
            };
        }
        let has_lock = edge.lock.is_some();
        edges.push(edge);
        used.insert(key(&op, &oc));
        placed.insert(oc.clone());
        order.push(oc.clone());
        let t = tier[&op] + 1;
        tier.insert(oc.clone(), t);
        let ld = lock_depth[&op] + u32::from(has_lock);
        lock_depth.insert(oc.clone(), ld);
        max_lock = max_lock.max(ld);
        caps_at.insert(oc.clone(), have.clone());
        if progress {
            // spread what is left over the nodes still to come (all of it when none are)
            let n = if remaining == 0 { ql } else { ql.div_ceil(remaining) };
            give(&oc, n, &mut queue, &mut have, &mut pending, &mut sealed);
        }
    }
    if !queue.is_empty() {
        let at_node = last_roomy(&order).unwrap_or_else(|| order[order.len() - 1].clone());
        let n = queue.len();
        give(&at_node, n, &mut queue, &mut have, &mut pending, &mut sealed);
    }

    let unused = inp.candidates.iter().filter(|(a, b)| placed.contains(a) && placed.contains(b) && !used.contains(&key(a, b))).cloned().collect();
    LockGraphOutput { edges, order, tier, assign, caps_at, lock_depth, unused }
}
