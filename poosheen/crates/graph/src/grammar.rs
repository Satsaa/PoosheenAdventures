//! A graph that rules rewrite.
//!
//! A [`Rule`] finds matches, weighs each in its surroundings, replaces, and may still decline when it
//! sees the result. Declining takes back that one replacement and nothing else: the opportunity stays
//! unused, which is a fine outcome. Every draw is kept as a [`Decision`], and every node and edge knows
//! the decisions that made and changed it, so [`Graph::why`] can tell its story.

use core_::Rng;
use std::borrow::Cow;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EdgeId(pub u32);

#[derive(Clone, Debug)]
pub struct Edge<E> {
    pub from: NodeId,
    pub to: NodeId,
    pub data: E,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Node(NodeId),
    Edge(EdgeId),
}

#[derive(Clone)]
enum Undo<N, E> {
    AddedNode,
    AddedEdge,
    Node(NodeId, N),
    Edge(EdgeId, Edge<E>),
    /// With its places in the lists of its ends, so that taking back restores the order too.
    CutEdge(EdgeId, Edge<E>, usize, usize),
    CutNode(NodeId, N),
}

/// Ids stay valid for good; removed ones are never given out again.
#[derive(Clone)]
pub struct Graph<N, E> {
    nodes: Vec<Option<N>>,
    edges: Vec<Option<Edge<E>>>,
    links: Vec<Vec<EdgeId>>,
    undo: Vec<Undo<N, E>>,
    history: Vec<Decision>,
    /// What each decision made or changed, in order.
    touched: Vec<(Item, u32)>,
    deciding: bool,
}

/// A moment to go back to.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    undo: usize,
    touched: usize,
}

impl<N, E> Default for Graph<N, E> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            links: Vec::new(),
            undo: Vec::new(),
            history: Vec::new(),
            touched: Vec::new(),
            deciding: false,
        }
    }
}

impl<N: Clone, E: Clone> Graph<N, E> {
    pub fn new() -> Self {
        Self::default()
    }

    fn touch(&mut self, item: Item) {
        // The decision being carried out is recorded once it is over, so its number is the next one.
        // What the caller laid down beforehand has no decision behind it.
        if self.deciding {
            self.touched.push((item, self.history.len() as u32));
        }
    }

    pub fn add(&mut self, data: N) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Some(data));
        self.links.push(Vec::new());
        self.undo.push(Undo::AddedNode);
        self.touch(Item::Node(id));
        id
    }

    /// # Panics
    /// When an end does not exist.
    pub fn join(&mut self, from: NodeId, to: NodeId, data: E) -> EdgeId {
        assert!(self.get(from).is_some() && self.get(to).is_some());
        let id = EdgeId(self.edges.len() as u32);
        self.edges.push(Some(Edge { from, to, data }));
        self.links[from.0 as usize].push(id);
        if from != to {
            self.links[to.0 as usize].push(id);
        }
        self.undo.push(Undo::AddedEdge);
        self.touch(Item::Edge(id));
        id
    }

    pub fn cut(&mut self, id: EdgeId) {
        let Some(e) = self.edges[id.0 as usize].take() else {
            return;
        };
        let mut unlink = |n: NodeId| {
            let l = &mut self.links[n.0 as usize];
            let i = l.iter().position(|x| *x == id).unwrap_or(l.len());
            if i < l.len() {
                l.remove(i);
            }
            i
        };
        let (a, b) = (unlink(e.from), unlink(e.to));
        self.undo.push(Undo::CutEdge(id, e, a, b));
        self.touch(Item::Edge(id));
    }

    /// Removes a node and every edge at it.
    pub fn remove(&mut self, id: NodeId) {
        for e in self.links[id.0 as usize].clone() {
            self.cut(e);
        }
        if let Some(n) = self.nodes[id.0 as usize].take() {
            self.undo.push(Undo::CutNode(id, n));
            self.touch(Item::Node(id));
        }
    }

    /// # Panics
    /// When the node does not exist.
    pub fn change(&mut self, id: NodeId, f: impl FnOnce(&mut N)) {
        let n = self.nodes[id.0 as usize].as_mut().expect("a removed node");
        self.undo.push(Undo::Node(id, n.clone()));
        f(n);
        self.touch(Item::Node(id));
    }

    /// # Panics
    /// When the edge does not exist.
    pub fn change_edge(&mut self, id: EdgeId, f: impl FnOnce(&mut E)) {
        let e = self.edges[id.0 as usize].as_mut().expect("a removed edge");
        self.undo.push(Undo::Edge(id, e.clone()));
        f(&mut e.data);
        self.touch(Item::Edge(id));
    }

    pub fn get(&self, id: NodeId) -> Option<&N> {
        self.nodes.get(id.0 as usize)?.as_ref()
    }

    pub fn edge(&self, id: EdgeId) -> Option<&Edge<E>> {
        self.edges.get(id.0 as usize)?.as_ref()
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &N)> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| Some((NodeId(i as u32), n.as_ref()?)))
    }

    pub fn edges(&self) -> impl Iterator<Item = (EdgeId, &Edge<E>)> {
        self.edges
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Some((EdgeId(i as u32), e.as_ref()?)))
    }

    /// Edges at a node, whichever way they go, in the order they were made.
    pub fn at(&self, id: NodeId) -> impl Iterator<Item = (EdgeId, &Edge<E>)> {
        self.links[id.0 as usize]
            .iter()
            .filter_map(|e| Some((*e, self.edge(*e)?)))
    }

    /// Steps from a node to every other by edges that `pass`, either way. `u32::MAX` where none leads.
    pub fn distances(&self, from: NodeId, pass: impl Fn(&Edge<E>) -> bool) -> Vec<u32> {
        let mut d = vec![u32::MAX; self.nodes.len()];
        d[from.0 as usize] = 0;
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(n) = queue.pop_front() {
            for (_, e) in self.at(n) {
                let o = if e.from == n { e.to } else { e.from };
                if d[o.0 as usize] == u32::MAX && pass(e) {
                    d[o.0 as usize] = d[n.0 as usize] + 1;
                    queue.push_back(o);
                }
            }
        }
        d
    }

    pub const fn mark(&self) -> Mark {
        Mark {
            undo: self.undo.len(),
            touched: self.touched.len(),
        }
    }

    /// Takes back everything since a mark.
    pub fn undo(&mut self, to: Mark) {
        while self.undo.len() > to.undo {
            match self.undo.pop() {
                Some(Undo::AddedNode) => {
                    self.nodes.pop();
                    self.links.pop();
                }
                Some(Undo::AddedEdge) => {
                    let id = EdgeId(self.edges.len() as u32 - 1);
                    if let Some(Some(e)) = self.edges.pop() {
                        self.links[e.from.0 as usize].retain(|x| *x != id);
                        self.links[e.to.0 as usize].retain(|x| *x != id);
                    }
                }
                Some(Undo::Node(id, n)) | Some(Undo::CutNode(id, n)) => {
                    self.nodes[id.0 as usize] = Some(n);
                }
                Some(Undo::Edge(id, e)) => self.edges[id.0 as usize] = Some(e),
                Some(Undo::CutEdge(id, e, a, b)) => {
                    if e.from != e.to {
                        self.links[e.to.0 as usize].insert(b, id);
                    }
                    self.links[e.from.0 as usize].insert(a, id);
                    self.edges[id.0 as usize] = Some(e);
                }
                None => break,
            }
        }
        self.touched.truncate(to.touched);
    }

    pub fn history(&self) -> &[Decision] {
        &self.history
    }

    /// The decisions that led to something: those that made or changed it, and those behind what they were
    /// made from. Oldest first.
    pub fn why(&self, item: Item) -> Vec<&Decision> {
        let mut steps = BTreeSet::new();
        // Only what came before a decision can explain it, so each looks strictly further back.
        let mut open = vec![(item, u32::MAX)];
        while let Some((it, before)) = open.pop() {
            for (_, s) in self.touched.iter().filter(|(t, s)| *t == it && *s < before) {
                if let Some(d) = self.history.get(*s as usize)
                    && steps.insert(*s)
                {
                    open.extend(d.at.nodes.iter().map(|n| (Item::Node(*n), *s)));
                    open.extend(d.at.edges.iter().map(|e| (Item::Edge(*e), *s)));
                }
            }
        }
        steps.iter().map(|s| &self.history[*s as usize]).collect()
    }
}

/// Where a rule applies: the nodes and edges it found, in the rule's own order.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Match {
    pub nodes: Vec<NodeId>,
    pub edges: Vec<EdgeId>,
}

/// Why a rule left things as they were.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Declined(pub Cow<'static, str>);

impl From<&'static str> for Declined {
    fn from(s: &'static str) -> Self {
        Self(s.into())
    }
}
impl From<String> for Declined {
    fn from(s: String) -> Self {
        Self(s.into())
    }
}

pub trait Rule<N, E, C> {
    fn name(&self) -> &str;

    fn matches(&self, g: &Graph<N, E>, ctx: &C) -> Vec<Match>;

    /// How likely this match is, against all others of all rules. 0 rules it out.
    fn weight(&self, _g: &Graph<N, E>, _ctx: &C, _m: &Match) -> f64 {
        1.0
    }

    /// # Errors
    /// When it does not fit after all. What was changed is taken back.
    fn replace(
        &self,
        g: &mut Graph<N, E>,
        ctx: &C,
        m: &Match,
        rng: &mut Rng,
    ) -> Result<(), Declined>;

    /// Looks at the result, and does what must follow outside the graph. Only here may `ctx` change, and
    /// only when not declining.
    ///
    /// # Errors
    /// When the result is not wanted. The replacement is taken back.
    fn commit(&self, _g: &Graph<N, E>, _ctx: &mut C, _m: &Match) -> Result<(), Declined> {
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    Applied,
    Declined(Declined),
    /// Leaving things alone was drawn.
    Rested,
}

#[derive(Clone, Debug)]
pub struct Decision {
    /// Name of the rule, empty when resting.
    pub rule: String,
    pub at: Match,
    pub weight: f32,
    /// Weight of all that could have happened instead, this included.
    pub total: f32,
    pub rivals: u32,
    pub outcome: Outcome,
}

/// Draws `chances` times among everything the rules could do, against `rest`, the weight of doing
/// nothing. Take `chances` from a density, with [`Rng::poisson`]. A declined draw uses up its chance.
pub fn grow<N: Clone, E: Clone, C>(
    g: &mut Graph<N, E>,
    rules: &[&dyn Rule<N, E, C>],
    ctx: &mut C,
    rng: &Rng,
    chances: usize,
    rest: f64,
) {
    for i in 0..chances {
        draw(g, rules, ctx, rng.nth(i as u64), rest, &BTreeSet::new());
    }
}

/// Applies rules until none has anything left to try: for turning every sketched thing into a real one.
/// Rules must use up what they match. What was declined once at a place is not asked again there.
pub fn finish<N: Clone, E: Clone, C>(
    g: &mut Graph<N, E>,
    rules: &[&dyn Rule<N, E, C>],
    ctx: &mut C,
    rng: &Rng,
) {
    let mut refused = BTreeSet::new();
    for i in 0.. {
        match draw(g, rules, ctx, rng.nth(i), 0.0, &refused) {
            Some((r, m, false)) => {
                refused.insert((r, m));
            }
            Some(_) => {}
            None => return,
        }
    }
}

/// Applies one of the rules once, going on to the next that could be when one is declined. Whether any was.
pub fn once<N: Clone, E: Clone, C>(
    g: &mut Graph<N, E>,
    rules: &[&dyn Rule<N, E, C>],
    ctx: &mut C,
    rng: &Rng,
) -> bool {
    let mut refused = BTreeSet::new();
    for i in 0.. {
        match draw(g, rules, ctx, rng.nth(i), 0.0, &refused) {
            Some((_, _, true)) => return true,
            Some((r, m, false)) => _ = refused.insert((r, m)),
            None => break,
        }
    }
    false
}

fn draw<N: Clone, E: Clone, C>(
    g: &mut Graph<N, E>,
    rules: &[&dyn Rule<N, E, C>],
    ctx: &mut C,
    mut rng: Rng,
    rest: f64,
    refused: &BTreeSet<(usize, Match)>,
) -> Option<(usize, Match, bool)> {
    let mut all: Vec<(usize, Match, f64)> = Vec::new();
    for (i, r) in rules.iter().enumerate() {
        for m in r.matches(g, ctx) {
            let w = r.weight(g, ctx, &m);
            if w > 0.0 && w.is_finite() && !refused.contains(&(i, m.clone())) {
                all.push((i, m, w));
            }
        }
    }
    let total: f64 = all.iter().map(|a| a.2).sum::<f64>() + rest;
    let rivals = all.len() as u32;
    let k = rng.weighted(all.iter().map(|a| a.2).chain([rest]))?;
    let mut decision = Decision {
        rule: String::new(),
        at: Match::default(),
        weight: rest as f32,
        total: total as f32,
        rivals,
        outcome: Outcome::Rested,
    };
    if k == all.len() {
        g.history.push(decision);
        return None;
    }
    let (i, m, w) = all.swap_remove(k);
    let mark = g.mark();
    g.deciding = true;
    let done = rules[i]
        .replace(g, ctx, &m, &mut rng)
        .and_then(|()| rules[i].commit(g, ctx, &m));
    g.deciding = false;
    decision.rule = rules[i].name().to_owned();
    decision.at = m.clone();
    decision.weight = w as f32;
    let ok = done.is_ok();
    decision.outcome = match done {
        Ok(()) => Outcome::Applied,
        Err(d) => {
            g.undo(mark);
            Outcome::Declined(d)
        }
    };
    g.history.push(decision);
    Some((i, m, ok))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Split;
    impl Rule<u32, (), u32> for Split {
        fn name(&self) -> &'static str {
            "split"
        }
        fn matches(&self, g: &Graph<u32, ()>, _: &u32) -> Vec<Match> {
            g.edges()
                .map(|(e, _)| Match {
                    nodes: vec![],
                    edges: vec![e],
                })
                .collect()
        }
        fn replace(
            &self,
            g: &mut Graph<u32, ()>,
            _: &u32,
            m: &Match,
            rng: &mut Rng,
        ) -> Result<(), Declined> {
            let e = g.edge(m.edges[0]).ok_or("gone")?.clone();
            g.cut(m.edges[0]);
            let n = g.add(rng.below(10) as u32);
            g.join(e.from, n, ());
            g.join(n, e.to, ());
            Ok(())
        }
        fn commit(&self, g: &Graph<u32, ()>, made: &mut u32, _: &Match) -> Result<(), Declined> {
            if g.nodes().last().is_some_and(|(_, n)| *n < 5) {
                return Err("too small".into());
            }
            *made += 1;
            Ok(())
        }
    }

    fn show(g: &Graph<u32, ()>) -> String {
        let links: Vec<_> = g
            .nodes()
            .map(|(n, d)| (n, *d, g.at(n).map(|e| e.0).collect::<Vec<_>>()))
            .collect();
        let edges: Vec<_> = g.edges().map(|(i, e)| (i, e.from, e.to)).collect();
        format!("{links:?} {edges:?}")
    }

    #[test]
    fn undo_restores_everything() {
        let mut g = Graph::new();
        let n: Vec<_> = (0..5).map(|i| g.add(i)).collect();
        let e: Vec<_> = (0..5).map(|i| g.join(n[i], n[(i + 2) % 5], ())).collect();
        let before = show(&g);
        let mark = g.mark();
        g.cut(e[1]);
        g.change(n[2], |x| *x = 9);
        let k = g.add(7);
        g.join(k, n[0], ());
        g.remove(n[0]);
        g.join(n[3], n[3], ());
        assert_ne!(show(&g), before);
        g.undo(mark);
        assert_eq!(show(&g), before);
    }

    #[test]
    fn declined_steps_leave_no_trace_but_their_reason() {
        let run = |seed| {
            let mut g = Graph::new();
            let (a, b) = (g.add(0), g.add(0));
            g.join(a, b, ());
            let mut made = 0;
            grow(&mut g, &[&Split], &mut made, &Rng::new(seed), 40, 0.1);
            (g, made)
        };
        for seed in 0..50 {
            let (g, made) = run(seed);
            assert_eq!(g.nodes().count() as u32, 2 + made);
            assert!(g.nodes().skip(2).all(|(_, n)| *n >= 5));
            assert!(
                g.history()
                    .iter()
                    .any(|d| matches!(d.outcome, Outcome::Declined(_)))
            );
            assert_eq!(show(&g), show(&run(seed).0));
            for (n, _) in g.nodes().skip(2) {
                let why = g.why(Item::Node(n));
                assert!(!why.is_empty() && why.iter().all(|d| d.outcome == Outcome::Applied));
            }
        }
    }
}
