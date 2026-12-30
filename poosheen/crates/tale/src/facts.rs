//! What a story needs to know of the finished world. Whoever makes the world writes this down.

use content::tale::{Event, Site};
use content::{Ability, Content, Ref};
use core_::{Dir8, Point};
use graph::grammar::{EdgeId, NodeId};
use graph::plan::{self, Bar, Gift, Plan, Worked};
use graph::solve::Trouble;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type PlaceId = u32;

/// A tile of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Spot {
    pub area: u32,
    pub at: Point,
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub seed: u64,
    pub regions: Vec<Region>,
    /// Influences at individual towns. A border town does not change its entire region.
    pub customs: BTreeMap<PlaceId, Vec<String>>,
    pub places: Vec<Place>,
    pub ways: Vec<Way>,
    /// What lies where, or is sold there, as far as getting on depends on it or people may speak of it.
    pub gifts: Vec<Lies>,
    pub start: PlaceId,
    /// Abilities had from the beginning.
    pub have: Vec<Ref<Ability>>,
    /// What whoever made the world has proven already. Without it, it is worked out from the ways.
    pub proven: Option<Proven>,
    /// How often anything happens, against what the files say. Without it, just as often.
    pub events: Option<f32>,
}

/// When places are first reached and abilities first had, in times that something new had to be found before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proven {
    /// By place. None: never.
    pub round: Vec<Option<u16>>,
    pub can: BTreeMap<Ref<Ability>, u16>,
    /// By ground, what nobody gets there without.
    pub need: Vec<BTreeSet<Ref<Ability>>>,
}

#[derive(Clone, Debug, Default)]
pub struct Region {
    pub name: String,
    /// Tags of its biome and part.
    pub words: Vec<String>,
}

/// Anywhere worth a name: a town, a pond, a cave, and every building and square of a town.
#[derive(Clone, Debug, Default)]
pub struct Place {
    /// Empty for one that is called what its sort is called: "the bakery".
    pub name: String,
    /// The first says best what it is.
    pub sorts: Vec<Ref<Site>>,
    pub region: u32,
    /// The piece of ground it lies on. All places of one can be walked between freely, and [`Way::ends`] joins them.
    pub ground: u32,
    /// The town it belongs to. Who gets to the town gets to it, and no way leads to it by itself.
    pub within: Option<PlaceId>,
    /// Where it is on the surface, or where one goes in. Directions and distances are told by it.
    pub at: Point,
    /// How many live there. More than one makes a family.
    pub beds: u8,
    /// Free tiles for people to stand on, best first. Two never share one. In a home there should be one for each bed.
    pub spots: Vec<Spot>,
    /// Other free tiles, for what a quest or an event puts there.
    pub free: Vec<Spot>,
    /// By number of the spot, what is done at it.
    pub posts: BTreeMap<u16, Post>,
    /// Outside, beside its door.
    pub step: Option<Spot>,
}

impl Place {
    /// All tiles it keeps for somebody.
    pub fn tiles(&self) -> impl Iterator<Item = &Spot> {
        self.spots.iter().chain(&self.free).chain(&self.step)
    }
}

/// What a spot is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    /// The clip of whoever has it. Empty where two talk, which they do when both are there.
    pub acts: String,
    pub facing: Dir8,
    /// The spot of the other.
    pub mate: Option<u16>,
}

/// A way between two grounds.
#[derive(Clone, Debug)]
pub struct Way {
    /// By number, as in [`Place::ground`].
    pub ends: (u32, u32),
    /// The places people know it by, one on either side.
    pub from: PlaceId,
    pub to: PlaceId,
    /// Where one steps off either side, if it is somewhere in particular.
    pub at: Option<(Spot, Spot)>,
    /// The bridge or stair it leads over, by its number among the things of its area.
    pub span: Option<u32>,
    /// Nobody speaks of it: there is nothing to call it by.
    pub quiet: bool,
    pub bar: Bar,
    /// Cannot be taken back.
    pub drop: bool,
    pub secret: bool,
    /// Sorts of way, for events that open and shut them, and for people to speak of.
    pub sorts: Vec<Ref<Site>>,
    /// Not there, until an event opens it for a while or somebody mends it for good.
    pub latent: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Lies {
    pub what: Gift,
    /// May be within a town.
    pub at: PlaceId,
    /// For sale, so it is only to be had while the shop is open.
    pub sold: bool,
}

impl Facts {
    /// How likely an event is by its file and by how much is to happen in this world.
    pub fn chance(&self, e: &Event) -> f64 {
        f64::from(e.chance) * f64::from(self.events.unwrap_or(1.0))
    }

    /// The town a place belongs to, or the place itself.
    pub fn top(&self, p: PlaceId) -> PlaceId {
        self.places[p as usize].within.unwrap_or(p)
    }

    /// The tile of somebody's place there.
    pub fn spot(&self, p: PlaceId, stand: crate::Stand) -> Option<Spot> {
        let place = &self.places[p as usize];
        match stand {
            crate::Stand::Spot(n) => place.spots.get(usize::from(n)).copied(),
            crate::Stand::Free(n) => place.free.get(usize::from(n)).copied(),
            crate::Stand::Step => place.step,
        }
    }

    pub fn post(&self, p: PlaceId, stand: crate::Stand) -> Option<&Post> {
        match stand {
            crate::Stand::Spot(n) => self.places[p as usize].posts.get(&n),
            crate::Stand::Free(_) | crate::Stand::Step => None,
        }
    }

    pub fn ground(&self, p: PlaceId) -> u32 {
        self.places[p as usize].ground
    }

    /// How many there are, those without a place among them.
    fn grounds(&self) -> u32 {
        let of = self.places.iter().map(|p| p.ground);
        let all = of.chain(self.ways.iter().flat_map(|w| [w.ends.0, w.ends.1]));
        all.max().map_or(0, |n| n + 1)
    }

    pub fn has(&self, content: &Content, p: PlaceId, word: &str) -> bool {
        carries(content, &self.places[p as usize].sorts, word)
    }

    /// By its sorts, and by the words of its region.
    pub fn suits(&self, content: &Content, p: PlaceId, word: &str) -> bool {
        self.has(content, p, word) || self.region_has(self.places[p as usize].region, word)
    }

    pub fn local(&self, home: PlaceId, word: &str) -> bool {
        self.region_has(self.places[home as usize].region, word)
            || self
                .customs
                .get(&self.top(home))
                .is_some_and(|tags| tags.iter().any(|t| t == word))
    }

    pub fn region_has(&self, region: u32, word: &str) -> bool {
        self.regions[region as usize]
            .words
            .iter()
            .any(|w| w == word)
    }

    pub fn name<'a>(&'a self, content: &'a Content, p: PlaceId) -> &'a str {
        let place = &self.places[p as usize];
        match place.sorts.first() {
            Some(s) if place.name.is_empty() => &content.sites[*s].name,
            _ => &place.name,
        }
    }

    /// In tiles, as the crow flies.
    pub fn apart(&self, a: PlaceId, b: PlaceId) -> f64 {
        let (a, b) = (self.places[a as usize].at, self.places[b as usize].at);
        libm::hypot(f64::from(a.x - b.x), f64::from(a.y - b.y))
    }

    /// What is wrong with what we were told.
    pub fn flaws(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut taken: BTreeMap<Spot, usize> = BTreeMap::new();
        for (i, p) in self.places.iter().enumerate() {
            if p.region as usize >= self.regions.len() {
                out.push(format!("place {i} lies in no region"));
            }
            let posts = crate::posts::flaws(&p.posts, p.spots.len());
            out.extend(posts.into_iter().map(|f| format!("place {i}: {f}")));
            if p.sorts.is_empty() {
                out.push(format!("place {i} is of no sort"));
            }
            if p.within
                .is_some_and(|t| self.places[t as usize].within.is_some())
            {
                out.push(format!("place {i} is within one that is within another"));
            }
            for s in p.tiles() {
                if let Some(o) = taken.insert(*s, i) {
                    out.push(format!("places {o} and {i} share {s:?}"));
                }
            }
        }
        for (i, w) in self.ways.iter().enumerate() {
            let known = |p: PlaceId| (p as usize) < self.places.len();
            if !known(w.from) || !known(w.to) {
                out.push(format!("way {i} is known by a place that is not there"));
            } else if !w.quiet && (self.ground(w.from), self.ground(w.to)) != w.ends {
                out.push(format!("way {i} does not join the places it is known by"));
            }
        }
        out
    }

    /// The world as the solver sees it, with some ways changed and some gifts gone.
    fn plan(&self, latent: &[usize], shut: &[usize], gone: &[usize]) -> Plan {
        let mut p = Plan::new();
        for i in 0..self.grounds() {
            p.add(plan::Site {
                start: i == self.ground(self.start),
                ..plan::Site::default()
            });
        }
        for (i, g) in self.gifts.iter().enumerate() {
            if !gone.contains(&i) {
                p.change(NodeId(self.ground(g.at)), |s| s.gifts.push(g.what));
            }
        }
        for (i, w) in self.ways.iter().enumerate() {
            if shut.contains(&i) || w.latent && !latent.contains(&i) {
                continue;
            }
            p.join(
                NodeId(w.ends.0),
                NodeId(w.ends.1),
                plan::Path {
                    bar: w.bar.clone(),
                    // What opens for a while may close behind one's back.
                    drop: w.drop || w.latent,
                    secret: w.secret,
                    sight: false,
                },
            );
        }
        p
    }
}

/// Whether the ways of a world that others have proven can be done without. It takes no knowledge of what lies in
/// the depths.
struct Detours<'a> {
    ways: &'a [Way],
    proven: &'a Proven,
    /// By ground, the ways that touch it and are always there.
    at: Vec<Vec<usize>>,
}

impl<'a> Detours<'a> {
    fn new(facts: &'a Facts, proven: &'a Proven) -> Self {
        let mut at = vec![Vec::new(); facts.grounds() as usize];
        for (i, w) in facts.ways.iter().enumerate() {
            if !w.latent && !w.secret {
                at[w.ends.0 as usize].push(i);
                at[w.ends.1 as usize].push(i);
            }
        }
        Self {
            ways: &facts.ways,
            proven,
            at,
        }
    }

    /// What everybody has who is on this ground, whatever they left lying on their way.
    fn have(&self, ground: u32) -> BTreeSet<Ref<Ability>> {
        let have = self.proven.need.get(ground as usize);
        have.cloned().unwrap_or_default()
    }

    /// Whether a way is gone with these: two that lead over one bridge are gone together.
    fn gone(&self, way: usize, shut: &[usize]) -> bool {
        let bridge = |i: usize| {
            let w = &self.ways[i];
            Some((w.at?.0.area, w.span?))
        };
        let own = bridge(way);
        shut.iter()
            .any(|i| *i == way || own.is_some() && bridge(*i) == own)
    }

    fn walk(&self, from: u32, to: u32, can: &BTreeSet<Ref<Ability>>, shut: &[usize]) -> bool {
        let mut seen = BTreeSet::from([from]);
        let mut next = VecDeque::from([from]);
        while let Some(g) = next.pop_front() {
            if g == to {
                return true;
            }
            for i in &self.at[g as usize] {
                let w = &self.ways[*i];
                let on = if w.ends.0 == g {
                    w.ends.1
                } else if w.drop {
                    continue;
                } else {
                    w.ends.0
                };
                if !seen.contains(&on) && !self.gone(*i, shut) && lets_by(&w.bar, can) {
                    seen.insert(on);
                    next.push_back(on);
                }
            }
        }
        false
    }

    /// Whether everybody who could take a way gets to where it leads without it, at the time they come to it. If
    /// that is so for all that are shut, there is nothing that anybody cannot do for it, in no order of things.
    fn goes_round(&self, way: usize, shut: &[usize]) -> bool {
        let w = &self.ways[way];
        let round = |a: u32, b: u32| {
            let mut can = self.have(a);
            must(&w.bar, &mut can);
            self.walk(a, b, &can, shut)
        };
        round(w.ends.0, w.ends.1) && (w.drop || round(w.ends.1, w.ends.0))
    }

    /// Whether whoever takes a way that is not always there gets back to where they came from once it is gone.
    fn leads_back(&self, way: usize, shut: &[usize]) -> bool {
        let (a, b) = self.ways[way].ends;
        self.walk(b, a, &self.have(a), shut) && self.walk(a, b, &self.have(b), shut)
    }

    /// Whether all of these may be shut and opened, in whatever order.
    fn fine(&self, open: &[usize], shut: &[usize]) -> bool {
        shut.iter().all(|i| self.goes_round(*i, shut))
            && open.iter().all(|i| self.leads_back(*i, shut))
    }
}

/// Whether these abilities are enough.
fn lets_by(bar: &Bar, can: &BTreeSet<Ref<Ability>>) -> bool {
    match bar {
        Bar::Open => true,
        Bar::Can(a) => can.contains(a),
        Bar::All(of) => of.iter().all(|b| lets_by(b, can)),
        Bar::Any(of) => of.iter().any(|b| lets_by(b, can)),
        // One cannot count on these.
        Bar::Spend(_) | Bar::Signal(_) | Bar::During(_) => false,
    }
}

/// Adds what whoever gets by has for certain.
fn must(bar: &Bar, can: &mut BTreeSet<Ref<Ability>>) {
    match bar {
        Bar::Can(a) => _ = can.insert(*a),
        Bar::All(of) => of.iter().for_each(|b| must(b, can)),
        _ => {}
    }
}

pub fn carries(content: &Content, sorts: &[Ref<Site>], word: &str) -> bool {
    let tags = |s: &Ref<Site>| content.sites[*s].tags.iter().any(|t| t.0 == word);
    sorts.iter().any(tags)
}

/// What can be reached and done, secrets aside: when, and with which abilities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// By place, how many times something new had to be found before it. None: never.
    pub round: Vec<Option<u16>>,
    pub can: BTreeMap<Ref<Ability>, u16>,
    /// The same by ground.
    grounds: Vec<Option<u16>>,
    /// Ways into places without a way out.
    traps: Vec<EdgeId>,
    wasted: usize,
}

impl Known {
    fn of(facts: &Facts, content: &Content, plan: &Plan) -> Self {
        let mut story = plan::Story::new(content);
        story.have.clone_from(&facts.have);
        let w = Worked::new(plan, &story, false);
        let grounds: Vec<_> = (0..facts.grounds())
            .map(|g| w.base.round(w.place[&NodeId(g)]))
            .collect();
        let of = |p: &Place| grounds[p.ground as usize];
        let round: Vec<_> = facts.places.iter().map(of).collect();
        let mut can: BTreeMap<_, u16> = facts.have.iter().map(|a| (*a, 0)).collect();
        for (node, site) in plan.nodes() {
            let Some(at) = w.base.round(w.place[&node]) else {
                continue;
            };
            for g in &site.gifts {
                let Gift::Item(t) = g else { continue };
                for a in content.things[*t].item.iter().flat_map(|i| &i.grants) {
                    let had = can.entry(*a).or_insert(at);
                    *had = at.min(*had);
                }
            }
        }
        let (mut traps, mut wasted) = (Vec::new(), 0);
        for t in w.solver.troubles(&w.base) {
            match t {
                Trouble::Trap(i) => {
                    traps.extend(w.way.iter().find(|(_, o)| **o == i).map(|(e, _)| *e));
                }
                Trouble::Wasted(_) => wasted += 1,
                Trouble::Unreachable(_) => {}
            }
        }
        Self {
            round,
            can,
            grounds,
            traps,
            wasted,
        }
    }

    pub fn reached(&self, p: PlaceId) -> bool {
        self.round[p as usize].is_some()
    }

    /// Whether everything that can be done in `base` can be done here, and nobody gets stuck who would not there.
    fn covers(&self, base: &Self) -> bool {
        let grounds = self.grounds.iter().zip(&base.grounds);
        grounds.into_iter().all(|(a, b)| a.is_some() || b.is_none())
            && base.can.keys().all(|a| self.can.contains_key(a))
            && self.traps.len() <= base.traps.len()
            && self.wasted <= base.wasted
    }
}

/// Which changes to the world are harmless: with all of them made at once and for good, everybody can still
/// get everywhere and back. So no event, and no number of them together, can keep anyone from anything.
#[derive(Clone, Debug)]
pub struct Harmless {
    pub base: Known,
    /// Latent ways that may open.
    pub opens: Vec<bool>,
    /// Ways that may shut.
    pub shuts: Vec<bool>,
    /// Gifts that may be missing.
    pub spares: Vec<bool>,
}

impl Harmless {
    pub fn new(facts: &Facts, content: &Content, asked: &Asked) -> Self {
        let know = |latent: &[usize], shut: &[usize], gone: &[usize]| {
            Known::of(facts, content, &facts.plan(latent, shut, gone))
        };
        let base = know(&[], &[], &[]);
        let detours = facts.proven.as_ref().map(|p| Detours::new(facts, p));
        // All at once, or if that will not do, one by one on top of those that did.
        let choose = |all: Vec<usize>, fine: &dyn Fn(&[usize]) -> bool| -> Vec<usize> {
            if fine(&all) {
                return all;
            }
            let mut out = Vec::new();
            for i in all {
                out.push(i);
                if !fine(&out) {
                    out.pop();
                }
            }
            out
        };
        let ways = |f: &dyn Fn(&Way) -> bool| -> Vec<usize> {
            let all = facts.ways.iter().enumerate();
            all.filter(|(_, w)| f(w)).map(|(i, _)| i).collect()
        };
        let any =
            |sorts: &[Ref<Site>], words: &[&str]| words.iter().any(|w| carries(content, sorts, w));
        let shut = choose(
            ways(&|w| !w.latent && any(&w.sorts, &asked.shuts)),
            &|s| match &detours {
                Some(d) => d.fine(&[], s),
                None => know(&[], s, &[]).covers(&base),
            },
        );
        // Of a world that others have proven we do not know what lies deep inside, so nothing there may be missing.
        let own = facts.proven.is_none();
        let sold = facts
            .gifts
            .iter()
            .enumerate()
            .filter(|(_, g)| own && g.sold);
        let gone = choose(sold.map(|(i, _)| i).collect(), &|g| {
            know(&[], &shut, g).covers(&base)
        });
        let open = choose(ways(&|w| w.latent), &|o| match &detours {
            Some(d) => d.fine(o, &shut),
            None => know(o, &[], &[]).covers(&base) && know(o, &shut, &gone).covers(&base),
        });
        let flags = |n: usize, of: &[usize]| (0..n).map(|i| of.contains(&i)).collect();
        let base = facts.proven.as_ref().map_or(base.clone(), |p| Known {
            // Whoever proved the world knows better when, and what is within dungeons.
            round: p.round.clone(),
            can: p.can.clone(),
            ..base
        });
        Self {
            base,
            opens: flags(facts.ways.len(), &open),
            shuts: flags(facts.ways.len(), &shut),
            spares: flags(facts.gifts.len(), &gone),
        }
    }

    /// Looks once more, at all of it together, from the facts alone. For tests.
    pub fn holds(&self, facts: &Facts, content: &Content) -> bool {
        let list = |f: &[bool]| -> Vec<usize> { (0..f.len()).filter(|i| f[*i]).collect() };
        let (o, s, g) = (list(&self.opens), list(&self.shuts), list(&self.spares));
        if let Some(p) = &facts.proven {
            return g.is_empty() && Detours::new(facts, p).fine(&o, &s);
        }
        [
            (vec![], s.clone(), g.clone()),
            (o.clone(), s, g),
            (o, vec![], vec![]),
        ]
        .iter()
        .all(|(o, s, g)| Known::of(facts, content, &facts.plan(o, s, g)).covers(&self.base))
    }
}

/// What events ask to be changed.
pub struct Asked<'c> {
    pub shuts: Vec<&'c str>,
}

impl<'c> Asked<'c> {
    pub fn new(content: &'c Content) -> Self {
        use content::tale::Change;
        let changes = content.events.iter().flat_map(|(_, _, e)| &e.changes);
        Self {
            shuts: changes
                .filter_map(|c| match c {
                    Change::Shuts(w) => Some(w.0.as_str()),
                    _ => None,
                })
                .collect(),
        }
    }
}
