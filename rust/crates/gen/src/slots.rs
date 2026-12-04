//! Slots: every dead end the topology makes is a slot, and no slot is left empty.
//!
//! A dead end is a node of a lock graph with one connection that holds nothing (no payload; the
//! caller says what else counts) and is not where the graph is entered. [`census`] lists them once
//! a lock graph is built, before anything is placed, with what it costs to reach each one. The
//! callers then fill every slot, the reward scaled to that cost:
//!  * a dungeon ([`rank_rooms`]) gives a slot behind a key door, a tool gate or a long detour a heart
//!    piece, one behind a cleared-room seal a rupee chest, keeps a share of the cheap ones (an open
//!    door, no detour) as rooms with rupee pots, and prunes the rest: the room is never built.
//!    Pruning repeats, as taking a leaf away can leave its parent an empty dead end.
//!  * a region cannot be pruned (its land is real): a costly one gets a heart piece, a cheap one
//!    rupees (`logic_places::fill_region_slots`).
//!
//! The slots stay on `Ctx::slots`, so later passes can ask which slots of a scope hold treasure and
//! what they cost. [`final_dead_ends`] asks the same question of the finished logic graph, for the
//! lint that holds every world to it.

use indexmap::{IndexMap, IndexSet};
use pcore::rng::Rng;
use pcore::types::{BiomeId, GateKind, HKind, HNode, LocId, LogicGraph, Npc, Req};

use content::ItemId;
use pcore::req::NONE;
use pcore::types::CheckKind;

use crate::blueprint::{Ctx, Feature, ObjTpl, RegionId};
use crate::lockgraph::LockGraphOutput;

/// A dead end of at least this many empty nodes in a row (counted from the slot back to the
/// first node that leads somewhere) is a long detour: it earns treasure even behind open doors.
pub const LONG_DETOUR: u32 = 3;

/// What it costs to reach a slot, cheapest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cost {
    /// an open door or border, and no detour to speak of
    Free,
    /// open, but a long walk through empty nodes ([`LONG_DETOUR`])
    Detour,
    /// a door sealed until the room before it is cleared of enemies
    Seal,
    /// a tool gate (or a sea crossing, a time-of-day door)
    Tool,
    /// a small-key door (or the boss door)
    Key,
}

impl Cost {
    /// The treasure a slot of this cost earns: a heart piece behind a lock or a tool, a chest of
    /// rupees behind a seal or at the end of a long detour, none for a free one.
    pub fn treasure(self) -> Option<SlotFill> {
        match self {
            Cost::Key | Cost::Tool => Some(SlotFill::Heart),
            Cost::Seal | Cost::Detour => Some(SlotFill::RupeeChest),
            Cost::Free => None,
        }
    }
    /// The cost of a slot whose only edge has this gate, `detour` empty nodes from the way on.
    pub fn of(gate: GateKind, detour: u32) -> Cost {
        match gate {
            GateKind::Open if detour >= LONG_DETOUR => Cost::Detour,
            GateKind::Open => Cost::Free,
            GateKind::Foes => Cost::Seal,
            GateKind::Locked | GateKind::Bossdoor => Cost::Key,
            _ => Cost::Tool,
        }
    }
}

/// What a slot was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotFill {
    /// not decided yet (a region slot between the census and `fill_region_slots`)
    Open,
    /// it held something by the time it was filled (a region with a secret, a source, an NPC...)
    Held,
    /// a heart piece in a chest
    Heart,
    /// a chest of rupees
    RupeeChest,
    /// a renewable rupee source: pots in a room, tall grass in a region
    Rupees,
    /// a dungeon room that is not built at all
    Pruned,
}

impl SlotFill {
    /// a one-off reward a player walks in for (rather than a refill, or nothing)
    pub fn is_treasure(self) -> bool {
        matches!(self, SlotFill::Heart | SlotFill::RupeeChest)
    }
}

/// One dead end of a lock graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// the graph it belongs to: a dungeon's id, or a stacked world's (`over`, `under`, `sky`)
    pub scope: String,
    /// the node: a room's loc, or a region's id
    pub node: String,
    /// the node its only edge comes from
    pub parent: String,
    /// that edge's gate and requirement
    pub gate: GateKind,
    pub req: Req,
    /// edges between the graph's entry and the node, and locked doors among them
    pub tier: u32,
    pub lock_depth: u32,
    /// empty nodes in a row from this one back to the first that leads somewhere (1: a lone leaf).
    /// A slot never lies on the way to anything; this says how far off the way it is.
    pub detour: u32,
    pub cost: Cost,
    pub fill: SlotFill,
}

/// The lock graph's tree as parent links and live child counts, for walking it while it is pruned.
struct Tree<'a> {
    lg: &'a LockGraphOutput,
    /// node -> index of the edge it was attached by
    up: IndexMap<&'a str, usize>,
    kids: IndexMap<&'a str, usize>,
}

impl<'a> Tree<'a> {
    fn new(lg: &'a LockGraphOutput) -> Self {
        let mut up = IndexMap::new();
        let mut kids: IndexMap<&str, usize> = lg.order.iter().map(|n| (n.as_str(), 0)).collect();
        for (i, e) in lg.edges.iter().enumerate() {
            up.insert(e.b.as_str(), i);
            *kids.entry(e.a.as_str()).or_default() += 1;
        }
        Tree { lg, up, kids }
    }
    fn parent(&self, n: &str) -> Option<&'a str> {
        self.up.get(n).map(|&i| self.lg.edges[i].a.as_str())
    }
    /// empty nodes in a row from `n` up to the first that is held or branches (`n` itself counted)
    fn detour(&self, n: &str, held: &dyn Fn(&str) -> bool) -> u32 {
        let mut d = 1;
        let mut at = n;
        while let Some(p) = self.parent(at) {
            if held(p) || self.kids[p] != 1 || self.parent(p).is_none() {
                break;
            }
            d += 1;
            at = p;
        }
        d
    }
    fn slot(&self, scope: &str, n: &'a str, held: &dyn Fn(&str) -> bool) -> Slot {
        let e = &self.lg.edges[self.up[n]];
        let detour = self.detour(n, held);
        Slot {
            scope: scope.into(),
            node: n.into(),
            parent: e.a.clone(),
            gate: e.gate,
            req: e.req.clone(),
            tier: self.lg.tier.get(n).copied().unwrap_or(0),
            lock_depth: self.lg.lock_depth.get(n).copied().unwrap_or(0),
            detour,
            cost: Cost::of(e.gate, detour),
            fill: SlotFill::Open,
        }
    }
    /// the live leaves that are not held, in attachment order
    fn empty_leaves(&self, held: &dyn Fn(&str) -> bool, gone: &IndexSet<String>) -> Vec<&'a str> {
        self.lg.order.iter().map(String::as_str).filter(|n| self.up.contains_key(n) && !gone.contains(*n) && self.kids[n] == 0 && !held(n)).collect()
    }
}

/// The dead ends of a lock graph: every node attached by one edge, with nothing attached behind
/// it, that `held` does not claim (the entry is never a slot). In attachment order, unfilled.
pub fn census(scope: &str, lg: &LockGraphOutput, held: &dyn Fn(&str) -> bool) -> Vec<Slot> {
    let t = Tree::new(lg);
    t.empty_leaves(held, &IndexSet::new()).into_iter().map(|n| t.slot(scope, n, held)).collect()
}

/// How a dungeon's rooms are ranked: the least rooms it keeps, and the share of cheap slots that
/// keep rupee pots instead of being pruned.
pub struct RoomRules {
    pub keep: usize,
    pub rupee_share: f64,
}

/// Fill or prune every dead end of a dungeon's room graph, until none is left empty. `held` says
/// which rooms hold something already (a payload). Returns every slot it decided, pruned ones
/// included, in the order decided; the rooms to build are the graph's minus the pruned.
pub fn rank_rooms(rng: &mut Rng, scope: &str, lg: &LockGraphOutput, held: &dyn Fn(&str) -> bool, rules: &RoomRules) -> Vec<Slot> {
    let mut t = Tree::new(lg);
    let mut gone: IndexSet<String> = IndexSet::new();
    let mut filled: IndexSet<String> = IndexSet::new();
    let mut out: Vec<Slot> = Vec::new();
    loop {
        let full = |n: &str| held(n) || filled.contains(n);
        let leaves = t.empty_leaves(&full, &gone);
        if leaves.is_empty() {
            break;
        }
        // (the slots of one round are judged on the graph as the round found it)
        let slots: Vec<Slot> = leaves.iter().map(|n| t.slot(scope, n, &full)).collect();
        for mut s in slots {
            s.fill = match s.cost.treasure() {
                Some(t) => t,
                None if rng.chance(rules.rupee_share) || lg.order.len() - gone.len() <= rules.keep => SlotFill::Rupees,
                None => SlotFill::Pruned,
            };
            if s.fill == SlotFill::Pruned {
                gone.insert(s.node.clone());
                *t.kids.get_mut(s.parent.as_str()).unwrap() -= 1;
            } else {
                filled.insert(s.node.clone());
            }
            out.push(s);
        }
    }
    out
}

/// Fill the region slots of every stacked world, once everything else is placed: a region cannot
/// be pruned, so a costly one without a chest gets one ([`Cost::treasure`]) and a cheap one that
/// holds nothing at all gets tall grass with rupees in it. A region "holds" what its own zones
/// hold (checks, sources, NPCs) and whatever leads on from it (an entrance, stairs, a pier on the
/// way to an island, a gated alcove).
pub fn fill_region_slots(ctx: &mut Ctx) {
    for k in 0..ctx.slots.len() {
        if ctx.slots[k].fill != SlotFill::Open {
            continue;
        }
        let (scope, node, cost) = (ctx.slots[k].scope.clone(), ctx.slots[k].node.clone(), ctx.slots[k].cost);
        let Some(si) = ctx.stacks.iter().position(|st| st.id == scope) else { continue };
        let Some(idx) = ctx.stacks[si].regions.iter().position(|r| r.id == node) else { continue };
        let region = RegionId { stack: si, idx };
        let zones = region_zones(ctx, region);
        let chest = ctx.checks.iter().any(|c| zones.contains(&c.loc));
        let parent = ctx.slots[k].parent.clone();
        // (a tunnel is a way through, not somewhere to go: the one that carries the slot's own edge
        // leads nowhere new)
        let elsewhere = |ctx: &Ctx, ii: usize| {
            let it = &ctx.interiors[ii];
            let mouths: Vec<&String> = std::iter::once(&it.entrance_edge).chain(it.exits.iter().flatten().map(|x| &x.edge_id)).collect();
            it.exits.is_none() || ctx.edges.iter().filter(|e| mouths.contains(&&e.id)).any(|e| e.a != node && e.a != parent)
        };
        let leads_on = ctx.region(region).feats.iter().any(|f| match f {
            Feature::Entrance { interior, .. } => elsewhere(ctx, *interior),
            Feature::Vertical { optional: None | Some(false), .. } | Feature::Pocket { .. } => true,
            Feature::Dock { edge_id, .. } => edge_id.is_some(),
            _ => false,
        });
        let holds = chest || leads_on || ctx.sources.iter().any(|s| s.loc == node) || ctx.npcs.iter().any(|n| n.stages.iter().any(|s| s.loc == node));
        // (a grotto holds what the spot has earned, in a place of its own)
        let grotto = |ctx: &mut Ctx, earns: Option<ItemId>| crate::grottos::roll(ctx, region, "slot").is_some_and(|mut rng| crate::grottos::dig(ctx, &mut rng, region, earns).is_some());
        let fill = match cost.treasure() {
            Some(t) if !chest => {
                let (item, what) = if t == SlotFill::Heart { (ItemId::Heart, "heart piece") } else { (ItemId::Rupees, "rupees") };
                if !grotto(ctx, Some(item)) {
                    let c = ctx.check(&node, item, CheckKind::Chest, &format!("Chest at the end of the way ({what})"), NONE);
                    crate::regions::place(ctx, region, "grove", "Hidden nook", &[item.key()], NONE);
                    ctx.region_mut(region).feats.push(Feature::Spot { obj: ObjTpl::chest(&c) });
                }
                t
            }
            _ if !holds => {
                if !grotto(ctx, None) {
                    crate::regions::local_source(ctx, region, ItemId::Rupees);
                }
                SlotFill::Rupees
            }
            _ => SlotFill::Held,
        };
        ctx.slots[k].fill = fill;
    }
}

/// The zones a region holds: its own and those of every place in it.
pub(crate) fn region_zones(ctx: &Ctx, region: RegionId) -> IndexSet<String> {
    let mut zones: IndexSet<String> = IndexSet::new();
    let mut stack = vec![ctx.region(region).hnode];
    while let Some(h) = stack.pop() {
        zones.extend(ctx.node(h).locs.iter().cloned());
        stack.extend(ctx.node(h).children.iter().copied());
    }
    zones
}

/// The zones that are water, not places: sea, river and lake surfaces, entered only from their
/// shores or over the sea. A pond is no dead end a player walks into expecting something.
pub fn water_surfaces(g: &LogicGraph, tree: &HNode) -> IndexSet<LocId> {
    let mut wet: IndexSet<&str> = IndexSet::new();
    let mut stack = vec![tree];
    while let Some(n) = stack.pop() {
        if n.kind == HKind::Region && matches!(n.meta.biome, Some(BiomeId::Ocean | BiomeId::River | BiomeId::Lake)) {
            wet.insert(n.id.as_str());
        }
        stack.extend(n.children.iter());
    }
    let dry: IndexSet<&str> = g.edges.iter().filter(|e| !matches!(e.gate, GateKind::Shore | GateKind::Waterfall | GateKind::Dock)).flat_map(|e| [e.a.as_str(), e.b.as_str()]).collect();
    g.locs.iter().filter(|l| wet.contains(l.hnode.as_str()) && !dry.contains(l.id.as_str())).map(|l| l.id.clone()).collect()
}

/// The zones of a finished logic graph that are dead ends: joined to exactly one other zone (by
/// any edge, either way), not the start and not a water surface.
pub fn final_leaves(g: &LogicGraph, tree: &HNode) -> Vec<LocId> {
    let mut nbrs: IndexMap<&str, IndexSet<&str>> = g.locs.iter().map(|l| (l.id.as_str(), IndexSet::new())).collect();
    for e in &g.edges {
        if e.a == e.b {
            continue;
        }
        if let Some(s) = nbrs.get_mut(e.a.as_str()) {
            s.insert(e.b.as_str());
        }
        if let Some(s) = nbrs.get_mut(e.b.as_str()) {
            s.insert(e.a.as_str());
        }
    }
    let water = water_surfaces(g, tree);
    nbrs.iter().filter(|(z, n)| n.len() == 1 && **z != g.start && !water.contains(**z)).map(|(z, _)| (*z).to_owned()).collect()
}

/// The dead ends of a finished logic graph ([`final_leaves`]) that are empty: no check, source or
/// NPC stage in them.
pub fn final_dead_ends(g: &LogicGraph, npcs: &[Npc], tree: &HNode) -> Vec<LocId> {
    let mut held: IndexSet<&str> = IndexSet::new();
    held.extend(g.checks.iter().map(|c| c.loc.as_str()));
    held.extend(g.sources.iter().map(|s| s.loc.as_str()));
    held.extend(npcs.iter().flat_map(|n| n.stages.iter().map(|s| s.loc.as_str())));
    final_leaves(g, tree).into_iter().filter(|z| !held.contains(z.as_str())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lockgraph::LockEdge;

    /// a lock graph from `(parent, child, gate)` edges, entered at "e"
    fn graph(edges: &[(&str, &str, GateKind)]) -> LockGraphOutput {
        let mut order = vec!["e".to_owned()];
        order.extend(edges.iter().map(|(_, b, _)| (*b).to_owned()));
        let edges = edges
            .iter()
            .map(|(a, b, g)| LockEdge { a: (*a).into(), b: (*b).into(), req: NONE, gate: *g, lock: None, spends: None, label: String::new(), sea: None })
            .collect();
        LockGraphOutput { edges, order, tier: Default::default(), assign: Default::default(), caps_at: Default::default(), lock_depth: Default::default(), unused: vec![] }
    }

    fn fills(slots: &[Slot]) -> Vec<(&str, SlotFill)> {
        slots.iter().map(|s| (s.node.as_str(), s.fill)).collect()
    }

    use GateKind::{Bush, Foes, Locked, Open};

    #[test]
    fn the_census_lists_empty_leaves_with_their_cost() {
        // e - a - b - c (a chain of open rooms), e -locked- k, e -bush- t, a - h (held)
        let lg = graph(&[("e", "a", Open), ("a", "b", Open), ("b", "c", Open), ("e", "k", Locked), ("e", "t", Bush), ("a", "h", Open), ("e", "f", Foes)]);
        let held = |n: &str| n == "h";
        let s = census("d", &lg, &held);
        let got: Vec<(&str, Cost, u32)> = s.iter().map(|s| (s.node.as_str(), s.cost, s.detour)).collect();
        // c is two empty rooms from a (which branches): not yet a long detour
        assert_eq!(got, vec![("c", Cost::Free, 2), ("k", Cost::Key, 1), ("t", Cost::Tool, 1), ("f", Cost::Seal, 1)]);
        assert!(s.iter().all(|s| s.fill == SlotFill::Open));
    }

    #[test]
    fn a_long_empty_walk_earns_a_chest() {
        let lg = graph(&[("e", "x", Open), ("x", "a", Open), ("a", "b", Open), ("b", "c", Open)]);
        let s = census("d", &lg, &|n| n == "x");
        assert_eq!((s[0].node.as_str(), s[0].detour, s[0].cost), ("c", 3, Cost::Detour));
        assert_eq!(s[0].cost.treasure(), Some(SlotFill::RupeeChest));
    }

    #[test]
    fn ranking_never_prunes_a_gated_room_and_leaves_no_empty_leaf() {
        let lg = graph(&[("e", "a", Open), ("a", "b", Open), ("e", "k", Locked), ("k", "c", Open), ("e", "f", Foes), ("e", "t", Bush), ("e", "p", Open)]);
        let held = |n: &str| n == "p";
        let rules = RoomRules { keep: 1, rupee_share: 0.0 };
        let s = rank_rooms(&mut Rng::new(1), "d", &lg, &held, &rules);
        // b then a pruned (a became an empty leaf), c pruned, which leaves k a key-door slot: a heart
        assert_eq!(fills(&s), vec![("b", SlotFill::Pruned), ("c", SlotFill::Pruned), ("f", SlotFill::RupeeChest), ("t", SlotFill::Heart), ("a", SlotFill::Pruned), ("k", SlotFill::Heart)]);
        let gone: IndexSet<&str> = s.iter().filter(|s| s.fill == SlotFill::Pruned).map(|s| s.node.as_str()).collect();
        for e in &lg.edges {
            if e.gate != Open {
                assert!(!gone.contains(e.b.as_str()), "{} behind a {:?} door was pruned", e.b, e.gate);
            }
        }
        // what is left: every leaf is held or filled
        let kept: Vec<&str> = lg.order.iter().map(String::as_str).filter(|n| !gone.contains(n)).collect();
        for n in &kept {
            let leaf = *n != "e" && !lg.edges.iter().any(|e| e.a == *n && !gone.contains(e.b.as_str()));
            assert!(!leaf || held(n) || s.iter().any(|s| s.node == *n && s.fill != SlotFill::Pruned), "{n} left empty");
        }
    }

    #[test]
    fn ranking_keeps_the_least_rooms_asked_for() {
        // a star of five open rooms: with keep 4 of 6, two are pruned and the rest get rupees
        let lg = graph(&[("e", "a", Open), ("e", "b", Open), ("e", "c", Open), ("e", "d", Open), ("e", "g", Open)]);
        let s = rank_rooms(&mut Rng::new(7), "d", &lg, &|_| false, &RoomRules { keep: 4, rupee_share: 0.0 });
        let pruned = s.iter().filter(|s| s.fill == SlotFill::Pruned).count();
        assert_eq!(pruned, 2);
        assert!(s.iter().all(|s| matches!(s.fill, SlotFill::Pruned | SlotFill::Rupees)));
        // and all of them, with a share of 1
        let s = rank_rooms(&mut Rng::new(7), "d", &lg, &|_| false, &RoomRules { keep: 1, rupee_share: 1.0 });
        assert!(s.iter().all(|s| s.fill == SlotFill::Rupees));
    }

    #[test]
    fn ranking_is_deterministic() {
        let lg = graph(&[("e", "a", Open), ("a", "b", Open), ("e", "c", Open), ("c", "d", Open), ("c", "g", Open), ("e", "h", Open)]);
        let rules = RoomRules { keep: 2, rupee_share: 0.5 };
        let runs: Vec<Vec<Slot>> = (0..3).map(|_| rank_rooms(&mut Rng::new(42), "d", &lg, &|_| false, &rules)).collect();
        assert_eq!(runs[0], runs[1]);
        assert_eq!(runs[1], runs[2]);
    }
}
