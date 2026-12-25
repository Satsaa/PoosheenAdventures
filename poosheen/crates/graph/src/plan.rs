//! The plan of a dungeon, or of the whole land: places, ways, what bars them, and what lies where.
//!
//! It grows by the rules in `content/rules` ([`grow`]), by Rust rules, or both. Data rules are checked
//! after every step: a step that would let someone get stuck, that puts something needed behind a secret,
//! or that bars a way nobody needs to take is undone. So a plan is sound at every moment.

use crate::grammar::{self, Declined, EdgeId, Graph, Item, Match, NodeId, Outcome, Rule};
use crate::solve::{Got, Lock, Place, Problem, Solution, Solver, Step, Trouble, WayId};
use content::{Ability, By, Content, Do, Find, Hour, Need, Ref, Sense, Thing, Uses};
use core_::Rng;
use core_::wire::Wire;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Site {
    pub words: Vec<String>,
    pub start: bool,
    pub goal: bool,
    pub gifts: Vec<Gift>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    Item(Ref<Thing>),
    /// Something to do here that is noticed elsewhere: a switch, a fight, a favour.
    Signal(u32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub bar: Bar,
    /// Cannot be taken back.
    pub drop: bool,
    /// Easily missed, so nothing needed lies behind it.
    pub secret: bool,
    /// Only a view.
    pub sight: bool,
}

/// What a way asks for: [`Need`] with the signal it listens to.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Bar {
    #[default]
    Open,
    Can(Ref<Ability>),
    Spend(String),
    Signal(u32),
    During(Hour),
    All(Vec<Self>),
    Any(Vec<Self>),
}

impl Wire for Bar {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Open => out.push(0),
            Self::Can(a) => {
                out.push(1);
                a.put(out);
            }
            Self::Spend(t) => {
                out.push(2);
                t.put(out);
            }
            Self::Signal(n) => {
                out.push(3);
                n.put(out);
            }
            Self::During(h) => out.push(if *h == Hour::Day { 4 } else { 5 }),
            Self::All(of) => {
                out.push(6);
                of.put(out);
            }
            Self::Any(of) => {
                out.push(7);
                of.put(out);
            }
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::get(from)? {
            0 => Self::Open,
            1 => Self::Can(Wire::get(from)?),
            2 => Self::Spend(Wire::get(from)?),
            3 => Self::Signal(Wire::get(from)?),
            4 => Self::During(Hour::Day),
            5 => Self::During(Hour::Night),
            6 => Self::All(Wire::get(from)?),
            7 => Self::Any(Wire::get(from)?),
            _ => return None,
        })
    }
}

impl Wire for Gift {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Item(t) => {
                out.push(0);
                t.put(out);
            }
            Self::Signal(n) => {
                out.push(1);
                n.put(out);
            }
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::get(from)? {
            0 => Self::Item(Wire::get(from)?),
            1 => Self::Signal(Wire::get(from)?),
            _ => return None,
        })
    }
}

impl Bar {
    pub fn from_need(need: &Need, signal: u32) -> Self {
        let each = |n: &[Need]| n.iter().map(|n| Self::from_need(n, signal)).collect();
        match need {
            Need::Can(a) => Self::Can(*a),
            Need::Spend(t) => Self::Spend(t.0.clone()),
            Need::During(h) => Self::During(*h),
            Need::Signal => Self::Signal(signal),
            Need::All(n) => Self::All(each(n)),
            Need::Any(n) => Self::Any(each(n)),
        }
    }

    fn asks(&self, out: &mut Vec<String>) {
        match self {
            Self::Spend(t) => out.push(t.clone()),
            Self::All(b) | Self::Any(b) => b.iter().for_each(|b| b.asks(out)),
            _ => {}
        }
    }

    pub fn describe(&self, content: &Content) -> String {
        let each = |b: &[Self], by: &str| {
            b.iter()
                .map(|b| b.describe(content))
                .collect::<Vec<_>>()
                .join(by)
        };
        match self {
            Self::Open => "open".into(),
            Self::Can(a) => content.abilities[*a].name.clone(),
            Self::Spend(t) => t.clone(),
            Self::Signal(n) => format!("signal {n}"),
            Self::During(Hour::Day) => "daylight".into(),
            Self::During(Hour::Night) => "night".into(),
            Self::All(b) => each(b, " and "),
            Self::Any(b) => each(b, " or "),
        }
    }
}

pub type Plan = Graph<Site, Path>;

/// A plan with only a start, a goal and an open way between them.
pub fn seed() -> Plan {
    let mut p = Plan::new();
    let a = p.add(Site {
        start: true,
        ..Site::default()
    });
    let b = p.add(Site {
        goal: true,
        ..Site::default()
    });
    p.join(a, b, Path::default());
    p
}

pub type Fits<'c> = dyn Fn(EdgeId, &Bar) -> f64 + 'c;
pub type Offers<'c> = dyn Fn(Ref<Thing>) -> f64 + 'c;

/// What the rules know besides the plan.
pub struct Story<'c> {
    pub content: &'c Content,
    /// Abilities had before the start.
    pub have: Vec<Ref<Ability>>,
    /// Factors on rules by their tags. 0 switches them off: `("grows", 0.0)` for a plan whose places are
    /// given by the land.
    pub likes: Vec<(String, f64)>,
    /// Whether a way can physically carry a bar, and how well. For ways the land already has.
    pub fits: Option<&'c Fits<'c>>,
    /// How ready an item is to be the next new one. Everything counts the same without it.
    pub offers: Option<&'c Offers<'c>>,
}

impl<'c> Story<'c> {
    pub const fn new(content: &'c Content) -> Self {
        Self {
            content,
            have: Vec::new(),
            likes: Vec::new(),
            fits: None,
            offers: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Name<'a> {
    Can(Ref<Ability>),
    Supply(&'a str),
    Signal(u32),
}

/// A plan as the solver sees it.
pub struct Worked {
    pub solver: Solver,
    pub base: Solution,
    pub place: BTreeMap<NodeId, Place>,
    pub way: BTreeMap<EdgeId, WayId>,
    abilities: BTreeMap<Ref<Ability>, u32>,
    names: Vec<String>,
    kinds: Vec<String>,
}

impl Worked {
    /// Reads a plan. Without `secrets`, hidden ways do not count.
    pub fn new(plan: &Plan, story: &Story, secrets: bool) -> Self {
        let content = story.content;
        let mut asked = Vec::new();
        plan.edges().for_each(|(_, e)| e.data.bar.asks(&mut asked));
        asked.sort();
        asked.dedup();
        let mut facts: BTreeMap<Name, u32> = BTreeMap::new();
        let mut names = Vec::new();
        let mut fact = |n| {
            *facts.entry(n).or_insert_with(|| {
                names.push(match n {
                    Name::Can(a) => content.abilities[a].name.clone(),
                    Name::Supply(t) => t.to_owned(),
                    Name::Signal(n) => format!("signal {n}"),
                });
                names.len() as u32 - 1
            })
        };
        let scarce = |t: &str| {
            content.things.iter().any(|(_, _, th)| {
                th.tags.iter().any(|x| x.0 == t)
                    && th.item.as_ref().is_some_and(|i| i.uses == Uses::Once)
            })
        };
        let kind = |t: &str| asked.iter().position(|a| a == t).unwrap_or(0) as u32;
        let mut p = Problem::default();
        let mut place = BTreeMap::new();
        for a in &story.have {
            let f = fact(Name::Can(*a));
            p.have.push(f);
        }
        for (n, site) in plan.nodes() {
            let at = p.place();
            place.insert(n, at);
            if site.start {
                p.start = at;
            }
            for g in &site.gifts {
                match g {
                    Gift::Signal(s) => {
                        let f = fact(Name::Signal(*s));
                        p.give(at, Got::Fact(f), Lock::open());
                    }
                    Gift::Item(t) => {
                        let thing = &content.things[*t];
                        let Some(item) = &thing.item else { continue };
                        for a in &item.grants {
                            let f = fact(Name::Can(*a));
                            p.give(at, Got::Fact(f), Lock::open());
                        }
                        // One thing pays for one lock, so only the first word asked for counts.
                        if let Some(t) = thing.tags.iter().find(|t| asked.contains(&t.0)) {
                            let got = if item.uses == Uses::Once {
                                Got::Token(kind(&t.0))
                            } else {
                                Got::Fact(fact(Name::Supply(&asked[kind(&t.0) as usize])))
                            };
                            p.give(at, got, Lock::open());
                        }
                    }
                }
            }
        }
        fn lock<'a>(
            b: &'a Bar,
            fact: &mut impl FnMut(Name<'a>) -> u32,
            scarce: &impl Fn(&str) -> bool,
            kind: &impl Fn(&str) -> u32,
        ) -> Lock {
            match b {
                Bar::Open => Lock::open(),
                Bar::Can(a) => Lock::fact(fact(Name::Can(*a))),
                Bar::Signal(s) => Lock::fact(fact(Name::Signal(*s))),
                Bar::Spend(t) if scarce(t) => Lock::spend(kind(t)),
                Bar::Spend(t) => Lock::fact(fact(Name::Supply(t))),
                Bar::During(h) => Lock::hour(*h),
                Bar::All(of) => of
                    .iter()
                    .fold(Lock::open(), |l, b| l.and(&lock(b, fact, scarce, kind))),
                Bar::Any(of) => of
                    .iter()
                    .fold(Lock::never(), |l, b| l.or(lock(b, fact, scarce, kind))),
            }
        }
        let mut way = BTreeMap::new();
        for (e, edge) in plan.edges() {
            let d = &edge.data;
            if d.sight || d.secret && !secrets {
                continue;
            }
            let l = lock(&d.bar, &mut fact, &scarce, &kind);
            way.insert(e, p.way(place[&edge.from], place[&edge.to], l, !d.drop));
        }
        let abilities = facts
            .iter()
            .filter_map(|(n, f)| match n {
                Name::Can(a) => Some((*a, *f)),
                _ => None,
            })
            .collect();
        let solver = Solver::new(p);
        Self {
            base: solver.solve(),
            solver,
            place,
            way,
            abilities,
            names,
            kinds: asked,
        }
    }

    fn node(&self, p: Place) -> NodeId {
        self.place
            .iter()
            .find(|(_, q)| **q == p)
            .map_or(NodeId(u32::MAX), |(n, _)| *n)
    }

    fn edge(&self, w: WayId) -> EdgeId {
        self.way
            .iter()
            .find(|(_, q)| **q == w)
            .map_or(EdgeId(u32::MAX), |(e, _)| *e)
    }

    /// The places had before a way is taken, with the abilities had by then.
    pub fn before(&self, way: EdgeId) -> (Vec<NodeId>, Vec<Ref<Ability>>) {
        let without = self.solver.if_shut(&self.base, self.way[&way]);
        let places = self
            .place
            .iter()
            .filter(|(_, p)| without.reached(**p))
            .map(|(n, _)| *n)
            .collect();
        let can = self
            .abilities
            .iter()
            .filter(|(_, f)| without.has(**f))
            .map(|(a, _)| *a)
            .collect();
        (places, can)
    }

    /// The abilities everybody has on arriving at each place, whichever way they came: what a room may count
    /// on. Nothing for places nobody gets to.
    pub fn surely(&self) -> BTreeMap<NodeId, Vec<Ref<Ability>>> {
        let certain = self.solver.certain(&self.base);
        self.place
            .iter()
            .map(|(n, p)| {
                let had = certain[*p as usize].as_ref();
                let can = |f: &u32| had.is_some_and(|h| h.has(*f));
                let all = self.abilities.iter().filter(|(_, f)| can(f));
                (*n, all.map(|(a, _)| *a).collect())
            })
            .collect()
    }

    /// The way to a place in words, places by number.
    pub fn walk(&self, plan: &Plan, content: &Content, goal: NodeId) -> Option<Vec<String>> {
        let steps = self.solver.walk(&self.base, *self.place.get(&goal)?)?;
        let mut at = self.solver.problem().start;
        let mut out = Vec::new();
        for s in steps {
            out.push(match s {
                Step::Go(ways) => {
                    let mut text = "go".to_owned();
                    for w in ways {
                        let way = &self.solver.problem().ways[w as usize];
                        at = if way.from == at { way.to } else { way.from };
                        text += &format!(" {}", self.node(at).0);
                    }
                    text
                }
                Step::Take(Got::Fact(f), p) => {
                    format!("get {} at {}", self.names[f as usize], self.node(p).0)
                }
                Step::Take(Got::Token(k), p) => {
                    format!("get {} at {}", self.kinds[k as usize], self.node(p).0)
                }
                Step::Open(w, _) => {
                    let e = plan.edge(self.edge(w))?;
                    format!(
                        "open the way {}-{} with {}",
                        e.from.0,
                        e.to.0,
                        e.data.bar.describe(content)
                    )
                }
                Step::Wait(h) => format!("wait for {h:?}").to_lowercase(),
            });
        }
        Some(out)
    }
}

/// What is wrong with a plan. See the module.
pub fn flaws(plan: &Plan, story: &Story) -> Vec<String> {
    let mut out = Vec::new();
    // Without secrets, everything not behind one must work.
    let plain = Worked::new(plan, story, false);
    let hidden = plan
        .edges()
        .any(|(_, e)| e.data.secret)
        .then(|| Worked::new(plan, story, true));
    let behind = |n: NodeId| {
        hidden
            .as_ref()
            .is_some_and(|h| h.base.reached(h.place[&n]) && !plain.base.reached(plain.place[&n]))
    };
    let mut report = |w: &Worked, also: bool| {
        for t in w.solver.troubles(&w.base) {
            match t {
                Trouble::Unreachable(p) => {
                    let n = w.node(p);
                    // Behind a secret is where it should be, unless it is the goal.
                    if also || plan.get(n).is_some_and(|s| s.goal) || !only_secret(plan, n) {
                        out.push(format!("nobody gets to {}", n.0));
                    }
                }
                Trouble::Trap(e) => out.push(format!("way {} leads into a trap", w.edge(e).0)),
                Trouble::Wasted(e) => {
                    out.push(format!("what opens way {} can be wasted", w.edge(e).0));
                }
            }
        }
    };
    report(&plain, false);
    if let Some(h) = &hidden {
        report(h, true);
    }
    for (e, edge) in plan.edges() {
        if edge.data.bar != Bar::Open && !edge.data.secret && !edge.data.sight {
            let g = plain.solver.guards(&plain.base, plain.way[&e]);
            if g.is_empty() && !behind(edge.to) && !behind(edge.from) {
                out.push(format!("one can walk around the bar on way {}", e.0));
            }
        }
    }
    out
}

/// Whether a place is cut off once hidden ways are not counted.
fn only_secret(plan: &Plan, n: NodeId) -> bool {
    let Some((start, _)) = plan.nodes().find(|(_, s)| s.start) else {
        return false;
    };
    let d = plan.distances(start, |e| !e.data.secret && !e.data.sight);
    d[n.0 as usize] == u32::MAX
}

/// By the number of each place that lies between two others: how many are in a row there with nothing branching off.
/// 0 for all others. The start is where one chooses to go in, so it is part of no row.
pub fn rows(plan: &Plan) -> Vec<u32> {
    let mut beside: BTreeMap<NodeId, Vec<NodeId>> =
        plan.nodes().map(|(n, _)| (n, Vec::new())).collect();
    for (_, e) in plan.edges().filter(|(_, e)| !e.data.sight) {
        for (a, b) in [(e.from, e.to), (e.to, e.from)] {
            if let Some(of) = beside.get_mut(&a).filter(|of| a != b && !of.contains(&b)) {
                of.push(b);
            }
        }
    }
    let start = plan.nodes().find(|(_, s)| s.start).map(|(n, _)| n);
    let thin = |n: &NodeId| beside[n].len() <= 2 && Some(*n) != start;
    let mut out = vec![0; beside.keys().last().map_or(0, |n| n.0 as usize + 1)];
    let mut seen = BTreeSet::new();
    for n in beside.keys().filter(|n| thin(n)) {
        if !seen.insert(*n) {
            continue;
        }
        let mut row = vec![*n];
        let mut i = 0;
        while let Some(at) = row.get(i) {
            let next = beside[at].iter().filter(|m| thin(m) && seen.insert(**m));
            let next: Vec<NodeId> = next.copied().collect();
            row.extend(next);
            i += 1;
        }
        for m in row.iter().filter(|m| beside[m].len() == 2) {
            out[m.0 as usize] = row.len() as u32;
        }
    }
    out
}

/// What a rule from a file looks at, worked out once for all its matches.
#[derive(Default)]
struct View {
    depth: Vec<u32>,
    deepest: f64,
    hurdles: f64,
    near: BTreeMap<String, Vec<u32>>,
    rows: Vec<u32>,
}

/// A rule of `content/rules` at work.
pub struct DataRule<'c> {
    rule: &'c content::Rule,
    places: Vec<&'c str>,
    ways: Vec<&'c str>,
    view: RefCell<View>,
}

impl<'c> DataRule<'c> {
    pub fn new(rule: &'c content::Rule) -> Self {
        let (mut places, mut ways): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
        for f in &rule.find {
            match f {
                Find::Place(p, _) | Find::Start(p) | Find::Goal(p) => note(&mut places, p),
                Find::Way { way, from, to, .. } => {
                    note(&mut places, from);
                    note(&mut places, to);
                    note(&mut ways, way);
                }
                _ => {}
            }
        }
        Self {
            rule,
            places,
            ways,
            view: RefCell::default(),
        }
    }

    fn place(&self, m: &Match, name: &str) -> NodeId {
        self.places
            .iter()
            .position(|p| *p == name)
            .map_or(NodeId(u32::MAX), |i| m.nodes[i])
    }

    fn look(&self, plan: &Plan) -> View {
        let walk = |n| plan.distances(n, |e| !e.data.sight);
        let start = plan.nodes().find(|(_, s)| s.start).map(|(n, _)| n);
        let depth = start.map(walk).unwrap_or_default();
        let deepest = depth.iter().filter(|d| **d != u32::MAX).max().copied();
        let (mut all, mut barred) = (0.0, 0.0);
        for (_, e) in plan.edges() {
            all += 1.0;
            barred += f64::from(u8::from(e.data.bar != Bar::Open));
        }
        let mut near = BTreeMap::new();
        for (s, _) in &self.rule.minds {
            if let Sense::Near(_, word) = s {
                let mut best = vec![u32::MAX; depth.len()];
                for (n, _) in plan.nodes().filter(|(_, s)| s.words.contains(&word.0)) {
                    for (b, d) in best.iter_mut().zip(walk(n)) {
                        *b = d.min(*b);
                    }
                }
                near.insert(word.0.clone(), best);
            }
        }
        View {
            depth,
            deepest: f64::from(deepest.unwrap_or(0).max(1)),
            hurdles: barred / f64::max(all, 1.0),
            near,
            rows: if self.rule.find.iter().any(|f| matches!(f, Find::Row(..))) {
                rows(plan)
            } else {
                Vec::new()
            },
        }
    }

    /// All ways to give the names of `find[i..]` something in the plan.
    fn bind(
        &self,
        plan: &Plan,
        i: usize,
        nodes: &mut Vec<Option<NodeId>>,
        edges: &mut Vec<Option<EdgeId>>,
        out: &mut Vec<Match>,
    ) {
        let Some(f) = self.rule.find.get(i) else {
            out.push(Match {
                nodes: nodes.iter().flatten().copied().collect(),
                edges: edges.iter().flatten().copied().collect(),
            });
            return;
        };
        let slot = |n: &str| self.places.iter().position(|p| *p == n).unwrap_or(0);
        let mut with = |p: &str, n: NodeId, nodes: &mut Vec<Option<NodeId>>, edges: &mut _| {
            let k = slot(p);
            match nodes[k] {
                Some(m) if m == n => self.bind(plan, i + 1, nodes, edges, out),
                None if !nodes.contains(&Some(n)) => {
                    nodes[k] = Some(n);
                    self.bind(plan, i + 1, nodes, edges, out);
                    nodes[k] = None;
                }
                _ => {}
            }
        };
        match f {
            Find::Place(p, words) => {
                for (n, s) in plan.nodes() {
                    if words.iter().all(|w| s.words.contains(&w.0)) {
                        with(p, n, nodes, edges);
                    }
                }
            }
            Find::Start(p) => {
                for (n, _) in plan.nodes().filter(|(_, s)| s.start) {
                    with(p, n, nodes, edges);
                }
            }
            Find::Goal(p) => {
                for (n, _) in plan.nodes().filter(|(_, s)| s.goal) {
                    with(p, n, nodes, edges);
                }
            }
            Find::Way {
                way,
                from,
                to,
                open,
            } => {
                let k = self.ways.iter().position(|w| w == way).unwrap_or(0);
                let (a, b) = (slot(from), slot(to));
                for (e, x) in plan.edges() {
                    let free = x.data.bar == Bar::Open && !x.data.secret;
                    // One only drops down has no door that could be shut.
                    let other = |o: bool| o != free || o && x.data.drop;
                    if x.data.sight || open.is_some_and(other) || edges.contains(&Some(e)) {
                        continue;
                    }
                    let fits = |old: Option<NodeId>, n: NodeId, other: usize| match old {
                        Some(o) => o == n,
                        None => !nodes
                            .iter()
                            .enumerate()
                            .any(|(j, o)| j != other && *o == Some(n)),
                    };
                    if x.from == x.to || !fits(nodes[a], x.from, a) || !fits(nodes[b], x.to, b) {
                        continue;
                    }
                    let old = (nodes[a], nodes[b], edges[k]);
                    (nodes[a], nodes[b], edges[k]) = (Some(x.from), Some(x.to), Some(e));
                    self.bind(plan, i + 1, nodes, edges, out);
                    (nodes[a], nodes[b], edges[k]) = old;
                }
            }
            Find::Apart(a, b, least) => {
                if let (Some(a), Some(b)) = (nodes[slot(a)], nodes[slot(b)])
                    && plan.distances(a, |e| !e.data.sight)[b.0 as usize] >= *least
                {
                    self.bind(plan, i + 1, nodes, edges, out);
                }
            }
            Find::Row(p, least) => {
                let long = |n: NodeId| self.view.borrow().rows[n.0 as usize] >= *least;
                if nodes[slot(p)].is_some_and(long) {
                    self.bind(plan, i + 1, nodes, edges, out);
                }
            }
            // Asked of the solver in `matches`, once for all.
            Find::Before(..) => self.bind(plan, i + 1, nodes, edges, out),
        }
    }
}

fn note<'a>(all: &mut Vec<&'a str>, name: &'a str) {
    if !all.contains(&name) {
        all.push(name);
    }
}

impl<'s> Rule<Site, Path, Story<'s>> for DataRule<'_> {
    fn name(&self) -> &str {
        &self.rule.name
    }

    fn matches(&self, plan: &Plan, story: &Story<'s>) -> Vec<Match> {
        if self.liking(story) <= 0.0 {
            return Vec::new();
        }
        self.view.replace(self.look(plan));
        let mut out = Vec::new();
        self.bind(
            plan,
            0,
            &mut vec![None; self.places.len()],
            &mut vec![None; self.ways.len()],
            &mut out,
        );
        for f in &self.rule.find {
            if let Find::Before(p, w) = f {
                let worked = Worked::new(plan, story, false);
                let k = self.ways.iter().position(|x| x == w).unwrap_or(0);
                let mut known: BTreeMap<EdgeId, Vec<NodeId>> = BTreeMap::new();
                out.retain(|m| {
                    worked.way.contains_key(&m.edges[k])
                        && known
                            .entry(m.edges[k])
                            .or_insert_with(|| worked.before(m.edges[k]).0)
                            .contains(&self.place(m, p))
                });
            }
        }
        out
    }

    fn weight(&self, plan: &Plan, story: &Story<'s>, m: &Match) -> f64 {
        let view = self.view.borrow();
        let mut sum = 0.0;
        for (s, k) in &self.rule.minds {
            let value = match s {
                Sense::Depth(p) => {
                    f64::from(view.depth[self.place(m, p).0 as usize].min(1 << 20)) / view.deepest
                }
                Sense::Ways(p) => plan.at(self.place(m, p)).count() as f64,
                Sense::Near(p, w) => {
                    let d = view.near[&w.0][self.place(m, p).0 as usize];
                    1.0 / (1.0 + f64::from(d))
                }
                Sense::Holds(p) => plan
                    .get(self.place(m, p))
                    .map_or(0.0, |s| s.gifts.len() as f64),
                Sense::Hurdles => view.hurdles,
            };
            sum += value * f64::from(*k);
        }
        f64::from(self.rule.weight) * self.liking(story) * libm::exp(sum)
    }

    fn replace(
        &self,
        plan: &mut Plan,
        story: &Story<'s>,
        m: &Match,
        rng: &mut Rng,
    ) -> Result<(), Declined> {
        let mut places: BTreeMap<&str, NodeId> = self
            .places
            .iter()
            .copied()
            .zip(m.nodes.iter().copied())
            .collect();
        let mut ways: BTreeMap<&str, EdgeId> = self
            .ways
            .iter()
            .copied()
            .zip(m.edges.iter().copied())
            .collect();
        for d in &self.rule.then {
            let site = |words: &[content::Tag]| Site {
                words: words.iter().map(|w| w.0.clone()).collect(),
                ..Site::default()
            };
            match d {
                Do::Add(p, words) => {
                    places.insert(p, plan.add(site(words)));
                }
                Do::Split { way, place, words } => {
                    let e = plan
                        .edge(ways[way.as_str()])
                        .ok_or("the way is gone")?
                        .clone();
                    let n = plan.add(site(words));
                    places.insert(place, n);
                    plan.cut(ways[way.as_str()]);
                    let near = Path {
                        drop: e.data.drop,
                        secret: e.data.secret,
                        ..Path::default()
                    };
                    plan.join(e.from, n, near);
                    ways.insert(way, plan.join(n, e.to, e.data));
                }
                Do::Join {
                    from,
                    to,
                    way,
                    drop,
                } => {
                    let path = Path {
                        drop: *drop,
                        ..Path::default()
                    };
                    let e = plan.join(places[from.as_str()], places[to.as_str()], path);
                    if let Some(w) = way {
                        ways.insert(w, e);
                    }
                }
                Do::Cut(w) => plan.cut(ways[w.as_str()]),
                Do::Hide(w) => plan.change_edge(ways[w.as_str()], |p| p.secret = true),
                Do::Mark(p, words) => plan.change(places[p.as_str()], |s| {
                    for w in words {
                        if !s.words.contains(&w.0) {
                            s.words.push(w.0.clone());
                        }
                    }
                }),
                Do::Show(a, b) => {
                    let view = Path {
                        sight: true,
                        ..Path::default()
                    };
                    plan.join(places[a.as_str()], places[b.as_str()], view);
                }
                Do::Put(p, tag) => {
                    let item = draw_item(story, rng, |t| t.tags.iter().any(|x| x.0 == tag.0))
                        .ok_or_else(|| format!("no item is \"{}\"", tag.0))?;
                    plan.change(places[p.as_str()], |s| s.gifts.push(Gift::Item(item)));
                }
                Do::Lock {
                    way,
                    by: By::Like(other),
                    ..
                } => {
                    let bar = plan.edge(ways[other.as_str()]).map(|e| e.data.bar.clone());
                    let bar = bar.ok_or("the other way is gone")?;
                    plan.change_edge(ways[way.as_str()], |p| p.bar = bar);
                }
                Do::Lock { way, by, key } => {
                    let key = key.as_ref().map(|k| places[k.as_str()]);
                    lock(plan, story, ways[way.as_str()], by, key, rng)?;
                }
            }
        }
        Ok(())
    }

    fn commit(&self, plan: &Plan, story: &mut Story<'s>, _: &Match) -> Result<(), Declined> {
        match flaws(plan, story).into_iter().next() {
            Some(f) => Err(f.into()),
            None => Ok(()),
        }
    }
}

impl DataRule<'_> {
    fn liking(&self, story: &Story) -> f64 {
        story
            .likes
            .iter()
            .filter(|(t, _)| self.rule.tags.iter().any(|x| x.0 == *t))
            .map(|(_, f)| f)
            .product()
    }
}

fn draw_item(story: &Story, rng: &mut Rng, fits: impl Fn(&Thing) -> bool) -> Option<Ref<Thing>> {
    let all: Vec<(Ref<Thing>, f64)> = story
        .content
        .things
        .iter()
        .filter(|(_, _, t)| t.item.is_some() && fits(t))
        .map(|(r, _, _)| (r, story.offers.map_or(1.0, |o| o(r))))
        .collect();
    rng.weighted(all.iter().map(|a| a.1)).map(|i| all[i].0)
}

/// Bars a way and sees to it that what opens it is had before.
fn lock(
    plan: &mut Plan,
    story: &Story,
    way: EdgeId,
    by: &By,
    key: Option<NodeId>,
    rng: &mut Rng,
) -> Result<(), Declined> {
    let worked = Worked::new(plan, story, false);
    if !worked.way.contains_key(&way) {
        return Err("only a plain way can be barred".into());
    }
    if plan.edge(way).is_some_and(|e| e.data.drop) {
        return Err("what one drops down has its own bolt".into());
    }
    let (before, can) = worked.before(way);
    let signals = plan
        .nodes()
        .flat_map(|(_, s)| &s.gifts)
        .filter_map(|g| match g {
            Gift::Signal(n) => Some(*n + 1),
            Gift::Item(_) => None,
        })
        .max()
        .unwrap_or(0);
    let (bar, gift) = match by {
        By::Key(tag) => {
            let item = draw_item(story, rng, |t| {
                t.tags.iter().any(|x| x.0 == tag.0)
                    && t.item.as_ref().is_some_and(|i| i.uses == Uses::Once)
            })
            .ok_or_else(|| format!("nothing used up is \"{}\"", tag.0))?;
            (Bar::Spend(tag.0.clone()), Some(Gift::Item(item)))
        }
        By::Signal => (Bar::Signal(signals), Some(Gift::Signal(signals))),
        By::Hour(h) => (Bar::During(*h), None),
        By::Like(_) => return Err("which way it is like is not known here".into()),
        By::Held => {
            // What has barred less so far is more welcome.
            let uses = |a: Ref<Ability>| {
                plan.edges()
                    .filter(|(_, e)| e.data.bar == Bar::Can(a))
                    .count() as f64
            };
            let fit = |a: &Ref<Ability>| story.fits.map_or(1.0, |f| f(way, &Bar::Can(*a)));
            let weights: Vec<f64> = can
                .iter()
                .map(|a| fit(a) / (1.0 + 2.0 * uses(*a)))
                .collect();
            let a = can[rng.weighted(weights).ok_or("no ability is had by then")?];
            (Bar::Can(a), None)
        }
        By::New => {
            let had = |a: &Ref<Ability>| {
                story.have.contains(a)
                    || plan.nodes().flat_map(|(_, s)| &s.gifts).any(|g| {
                        matches!(g, Gift::Item(t) if story.content.things[*t]
                            .item
                            .as_ref()
                            .is_some_and(|i| i.grants.contains(a)))
                    })
            };
            let fit = |a: &Ref<Ability>| story.fits.map_or(1.0, |f| f(way, &Bar::Can(*a)));
            let item = draw_item(story, rng, |t| {
                t.item.as_ref().is_some_and(|i| {
                    i.grants.iter().any(|a| fit(a) > 0.0) && !i.grants.iter().any(had)
                })
            })
            .ok_or("there is nothing new left to find")?;
            let grants: Vec<Ref<Ability>> = story.content.things[item]
                .item
                .iter()
                .flat_map(|i| i.grants.iter().copied())
                .collect();
            let a = grants[rng.weighted(grants.iter().map(fit)).unwrap_or(0)];
            (Bar::Can(a), Some(Gift::Item(item)))
        }
    };
    if story.fits.is_some_and(|f| f(way, &bar) <= 0.0) {
        return Err(format!("the way cannot carry {}", bar.describe(story.content)).into());
    }
    if let Some(g) = gift {
        let at = match key {
            Some(k) if before.contains(&k) => k,
            Some(_) => return Err("what opens it would lie behind it".into()),
            None => {
                let tail = plan.edge(way).ok_or("the way is gone")?.from;
                let far = plan.distances(tail, |e| !e.data.sight);
                // Out of the way, at an end, and where nothing lies yet.
                let weight = |n: &NodeId| {
                    let d = f64::from(far[n.0 as usize].min(12));
                    let end = plan.at(*n).filter(|(_, e)| !e.data.sight).count() < 2;
                    let holds = plan.get(*n).map_or(0, |s| s.gifts.len()) as f64;
                    let worth = d * if end { 3.0 } else { 1.0 } / (1.0 + 3.0 * holds);
                    // Reaching the goal is the end of it, so nothing is fetched from there.
                    if plan.get(*n).is_some_and(|s| s.goal) {
                        0.0
                    } else {
                        worth
                    }
                };
                // With no good place for it, leaving the way open is likelier than a key on the doorstep.
                let worth: f64 = before.iter().map(weight).sum();
                if rng.chance(libm::exp(-worth)) {
                    return Err("there is no good place for what opens it".into());
                }
                before[rng
                    .weighted(before.iter().map(weight))
                    .ok_or("nothing lies before it")?]
            }
        };
        plan.change(at, |s| s.gifts.push(g));
    }
    plan.change_edge(way, |p| p.bar = bar);
    Ok(())
}

/// Grows a plan by every rule of the content. `chances` comes from a density; see [`grammar::grow`].
pub fn grow(plan: &mut Plan, story: &mut Story, rng: &Rng, chances: usize, rest: f64) {
    let content = story.content;
    let rules: Vec<DataRule> = content
        .rules
        .iter()
        .map(|(_, _, r)| DataRule::new(r))
        .collect();
    let rules: Vec<&dyn Rule<Site, Path, Story>> = rules.iter().map(|r| r as _).collect();
    grammar::grow(plan, &rules, story, rng, chances, rest);
}

/// "Why is this here", as sentences.
pub fn why(plan: &Plan, item: Item) -> Vec<String> {
    plan.why(item)
        .iter()
        .filter(|d| d.outcome == Outcome::Applied)
        .map(|d| {
            let places: Vec<_> = d.at.nodes.iter().map(|n| n.0.to_string()).collect();
            format!(
                "{} at {} (weight {:.2} of {:.2}, against {} others)",
                d.rule,
                places.join(", "),
                d.weight,
                d.total,
                d.rivals.saturating_sub(1)
            )
        })
        .collect()
}

/// A plan as text.
pub fn describe(plan: &Plan, content: &Content) -> String {
    let mut out = String::new();
    for (n, s) in plan.nodes() {
        let gifts: Vec<String> = s
            .gifts
            .iter()
            .map(|g| match g {
                Gift::Item(t) => content.things[*t].name.clone(),
                Gift::Signal(k) => format!("signal {k}"),
            })
            .collect();
        let role = match (s.start, s.goal) {
            (true, _) => " start",
            (_, true) => " goal",
            _ => "",
        };
        out += &format!("{}{role} {:?} holds {gifts:?}\n", n.0, s.words);
        for (_, e) in plan.at(n).filter(|(_, e)| e.from == n) {
            let d = &e.data;
            let how = [(d.drop, " drop"), (d.secret, " secret"), (d.sight, " view")];
            let how: String = how.iter().filter(|h| h.0).map(|h| h.1).collect();
            out += &format!("   -> {}{how} {}\n", e.to.0, d.bar.describe(content));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grown(content: &Content, seed: u64) -> (Plan, Story<'_>) {
        let mut plan = super::seed();
        let mut story = Story::new(content);
        let rng = Rng::new(seed);
        let chances = rng.fork("size").poisson(22.0);
        grow(&mut plan, &mut story, &rng, chances, 1.0);
        (plan, story)
    }

    #[test]
    fn grown_plans_are_sound_and_can_be_walked() {
        let content = crate::known();
        let (mut used, mut declined) = (BTreeMap::<String, u32>::new(), BTreeMap::<_, u32>::new());
        for seed in 0..300 {
            let (plan, story) = grown(&content, seed);
            assert_eq!(flaws(&plan, &story), Vec::<String>::new(), "seed {seed}");
            let w = Worked::new(&plan, &story, true);
            for (n, _) in plan.nodes() {
                assert!(w.walk(&plan, &content, n).is_some(), "seed {seed} to {n:?}");
            }
            for d in plan.history() {
                match d.outcome {
                    Outcome::Applied => *used.entry(d.rule.clone()).or_default() += 1,
                    Outcome::Declined(ref r) => {
                        let why: String = r.0.chars().filter(|c| !c.is_ascii_digit()).collect();
                        *declined.entry((d.rule.clone(), why)).or_default() += 1;
                    }
                    Outcome::Rested => {}
                }
            }
        }
        println!("{used:?}, declined {declined:#?}");
        for (_, _, r) in content.rules.iter() {
            assert!(used.contains_key(&r.name), "{} is never used", r.name);
        }
    }

    /// What bars a way would take the place of what keeps one from going back through it.
    #[test]
    fn what_one_drops_down_is_never_barred() {
        let content = crate::known();
        let mut drops = 0;
        for seed in 0..300 {
            let (plan, _) = grown(&content, seed);
            for (e, x) in plan.edges().filter(|(_, x)| x.data.drop) {
                drops += 1;
                assert_eq!(x.data.bar, Bar::Open, "seed {seed}: way {}", e.0);
            }
        }
        assert!(drops > 0);
    }

    #[test]
    fn every_end_has_a_reason() {
        let content = crate::known();
        for seed in 0..300 {
            let (plan, _) = grown(&content, seed);
            for (n, s) in plan.nodes() {
                let ends = plan.at(n).filter(|(_, e)| !e.data.sight).count() < 2;
                assert!(
                    !ends || s.start || s.goal || !s.gifts.is_empty(),
                    "seed {seed}: nothing at {}\n{}",
                    n.0,
                    describe(&plan, &content)
                );
            }
        }
    }

    #[test]
    fn same_seed_same_plan() {
        let content = crate::known();
        for seed in 0..40 {
            let text = |s| describe(&grown(&content, s).0, &content);
            assert_eq!(text(seed), text(seed));
        }
    }

    #[test]
    fn long_rows_are_known_and_can_be_broken_up() {
        let content = Content::embedded().unwrap();
        let row = || {
            let mut plan = super::seed();
            let first: Vec<EdgeId> = plan.edges().map(|e| e.0).collect();
            first.into_iter().for_each(|e| plan.cut(e));
            let (mut at, goal) = (NodeId(0), NodeId(1));
            for _ in 0..5 {
                let n = plan.add(Site::default());
                plan.join(at, n, Path::default());
                at = n;
            }
            plan.join(at, goal, Path::default());
            plan
        };
        let known = rows(&row());
        // The last one is part of the row, but nothing is to branch off from an end.
        assert_eq!((known[0], known[1], known[2]), (0, 0, 6));
        let of = content.rules.iter().map(|r| r.2);
        let of = of.filter(|r| r.tags.iter().any(|t| t.0 == "branches"));
        let rules: Vec<DataRule> = of.map(DataRule::new).collect();
        let rules: Vec<&dyn Rule<Site, Path, Story>> = rules.iter().map(|r| r as _).collect();
        for seed in 0..20 {
            let mut plan = row();
            let mut story = Story::new(&content);
            grammar::finish(&mut plan, &rules, &mut story, &Rng::new(seed));
            assert!(rows(&plan).iter().all(|n| *n < 4), "seed {seed}");
            assert_eq!(flaws(&plan, &story), Vec::<String>::new(), "seed {seed}");
        }
    }

    #[test]
    fn what_the_land_cannot_carry_is_not_asked_of_it() {
        let content = crate::known();
        let only = |_: EdgeId, b: &Bar| f64::from(u8::from(matches!(b, Bar::Can(_))));
        for seed in 0..60 {
            let mut plan = super::seed();
            let mut story = Story::new(&content);
            story.fits = Some(&only);
            grow(&mut plan, &mut story, &Rng::new(seed), 20, 1.0);
            assert!(
                plan.edges()
                    .all(|(_, e)| matches!(e.data.bar, Bar::Open | Bar::Can(_)))
            );
        }
    }

    #[test]
    fn a_new_ability_and_its_item_find_their_way_into_plans() {
        let content = Content::embedded_with(&[
            ("abilities/whistle.ron", r#"(name: "Whistle", aim: 5)"#),
            (
                "things/tin_whistle.ron",
                r#"(name: "Tin whistle", item: (grants: ["whistle"]))"#,
            ),
        ])
        .unwrap();
        let whistle = Bar::Can(content.abilities.find("whistle").unwrap());
        let gates = (0..200)
            .filter(|s| {
                grown(&content, *s)
                    .0
                    .edges()
                    .any(|(_, e)| e.data.bar == whistle)
            })
            .count();
        assert!(gates > 3, "{gates}");
    }
}
