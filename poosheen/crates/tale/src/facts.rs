//! What a story needs to know of the finished world. Whoever makes the world writes this down.

use content::tale::Site;
use content::{Ability, Content, Ref};
use core_::Point;
use graph::grammar::{EdgeId, NodeId};
use graph::plan::{self, Bar, Gift, Plan, Worked};
use graph::solve::Trouble;
use std::collections::BTreeMap;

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
    pub places: Vec<Place>,
    pub ways: Vec<Way>,
    /// What lies where, or is sold there, as far as getting on depends on it or people may speak of it.
    pub gifts: Vec<Lies>,
    pub start: PlaceId,
    /// Abilities had from the beginning.
    pub have: Vec<Ref<Ability>>,
    /// What whoever made the world has proven already. Without it, it is worked out from the ways.
    pub proven: Option<Proven>,
}

/// When places are first reached and abilities first had, in times that something new had to be found before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proven {
    /// By place. None: never.
    pub round: Vec<Option<u16>>,
    pub can: BTreeMap<Ref<Ability>, u16>,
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
}

/// A way between two places that are not within others.
#[derive(Clone, Debug)]
pub struct Way {
    pub from: PlaceId,
    pub to: PlaceId,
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
    /// The town a place belongs to, or the place itself.
    pub fn top(&self, p: PlaceId) -> PlaceId {
        self.places[p as usize].within.unwrap_or(p)
    }

    pub fn has(&self, content: &Content, p: PlaceId, word: &str) -> bool {
        carries(content, &self.places[p as usize].sorts, word)
    }

    /// By its sorts, and by the words of its region.
    pub fn suits(&self, content: &Content, p: PlaceId, word: &str) -> bool {
        self.has(content, p, word) || self.region_has(self.places[p as usize].region, word)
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
            if p.sorts.is_empty() {
                out.push(format!("place {i} is of no sort"));
            }
            if p.within
                .is_some_and(|t| self.places[t as usize].within.is_some())
            {
                out.push(format!("place {i} is within one that is within another"));
            }
            for s in p.spots.iter().chain(&p.free) {
                if let Some(o) = taken.insert(*s, i) {
                    out.push(format!("places {o} and {i} share {s:?}"));
                }
            }
        }
        for (i, w) in self.ways.iter().enumerate() {
            if [w.from, w.to]
                .iter()
                .any(|p| self.places[*p as usize].within.is_some())
            {
                out.push(format!("way {i} leads to a place within another"));
            }
        }
        out
    }

    /// The world as the solver sees it, with some ways changed and some gifts gone.
    fn plan(&self, latent: &[usize], shut: &[usize], gone: &[usize]) -> Plan {
        let mut p = Plan::new();
        for i in 0..self.places.len() as u32 {
            p.add(plan::Site {
                start: i == self.top(self.start),
                ..plan::Site::default()
            });
        }
        for (i, g) in self.gifts.iter().enumerate() {
            if !gone.contains(&i) {
                p.change(NodeId(self.top(g.at)), |s| s.gifts.push(g.what));
            }
        }
        for (i, w) in self.ways.iter().enumerate() {
            if shut.contains(&i) || w.latent && !latent.contains(&i) {
                continue;
            }
            p.join(
                NodeId(w.from),
                NodeId(w.to),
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
    /// Ways into places without a way out.
    traps: Vec<EdgeId>,
    wasted: usize,
}

impl Known {
    fn of(facts: &Facts, content: &Content, plan: &Plan) -> Self {
        let mut story = plan::Story::new(content);
        story.have.clone_from(&facts.have);
        let w = Worked::new(plan, &story, false);
        let n = facts.places.len() as u32;
        let round: Vec<_> = (0..n)
            .map(|p| w.base.round(w.place[&NodeId(facts.top(p))]))
            .collect();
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
            traps,
            wasted,
        }
    }

    pub fn reached(&self, p: PlaceId) -> bool {
        self.round[p as usize].is_some()
    }

    /// Whether everything that can be done in `base` can be done here, and nobody gets stuck who would not there.
    fn covers(&self, base: &Self) -> bool {
        let places = self.round.iter().zip(&base.round);
        places.into_iter().all(|(a, b)| a.is_some() || b.is_none())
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
        if let Some(p) = &facts.proven {
            // Nobody told which ways and wares it hangs on, so none of them is touched.
            return Self {
                base: Known {
                    round: p.round.clone(),
                    can: p.can.clone(),
                    traps: Vec::new(),
                    wasted: 0,
                },
                opens: vec![false; facts.ways.len()],
                shuts: vec![false; facts.ways.len()],
                spares: vec![false; facts.gifts.len()],
            };
        }
        let base = know(&[], &[], &[]);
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
        let shut = choose(ways(&|w| !w.latent && any(&w.sorts, &asked.shuts)), &|s| {
            know(&[], s, &[]).covers(&base)
        });
        let sold = facts.gifts.iter().enumerate().filter(|(_, g)| g.sold);
        let gone = choose(sold.map(|(i, _)| i).collect(), &|g| {
            know(&[], &shut, g).covers(&base)
        });
        let open = choose(ways(&|w| w.latent), &|o| {
            know(o, &[], &[]).covers(&base) && know(o, &shut, &gone).covers(&base)
        });
        let flags = |n: usize, of: &[usize]| (0..n).map(|i| of.contains(&i)).collect();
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
