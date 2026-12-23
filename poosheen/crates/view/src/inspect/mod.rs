//! How a world hangs together, for looking at: its places, the ways between them, what bars each, and what lies where.
//!
//! [`read`] writes this down when a world is made, and does no more than copy what its makers know. Everything that
//! takes thought is worked out when somebody looks: the solver's order and what rests on what ([`Net::walk`],
//! [`Net::without`]), what is weak ([`weak`]) and a picture without tangles ([`lay`]).

mod lay;
mod read;
mod weak;

pub use lay::{Band, Card, Lay, Line};
pub use weak::{Sort as Weakness, Weak};

use content::Hour;
use core_::{Point, wire, wire::Wire};
use graph::solve::{Clause, Event, Got, Lock, Problem, Solution, Solver};
use pact::stage::Errand;
use serde::Serialize;

/// A tile of an area.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Spot {
    pub area: u32,
    pub x: i32,
    pub y: i32,
}

impl From<(u32, Point)> for Spot {
    fn from((area, at): (u32, Point)) -> Self {
        Self {
            area,
            x: at.x,
            y: at.y,
        }
    }
}

/// How a [`Key`] opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Had for good.
    #[default]
    Kept,
    /// One is used up on each way.
    Spent,
    /// Comes by itself, by day or by night.
    Day,
    Night,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Kept, Self::Spent, Self::Day, Self::Night];
}

impl Wire for Kind {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Self::ALL.get(usize::from(u8::get(from)?)).copied()
    }
}

/// Anything a way can ask for: an ability, a small key, a lever, the night.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Key {
    pub name: String,
    /// "ability", "supply", "signal", "hour". Whoever shows it must not mind one never heard of.
    pub sort: String,
    pub about: String,
    pub kind: Kind,
}

/// Something at a place.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Find {
    pub name: String,
    pub sort: String,
    pub about: String,
    /// Numbers of keys that one has from then on.
    pub gives: Vec<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Node {
    pub name: String,
    pub sort: String,
    /// Tags of the country, or words of the plan.
    pub words: Vec<String>,
    /// Sentences.
    pub about: Vec<String>,
    /// The region or floor, by number.
    pub group: u32,
    pub at: Option<Spot>,
    /// Tiles.
    pub size: u32,
    pub finds: Vec<Find>,
    /// Lies on this other one and leads nowhere else.
    pub on: Option<u32>,
    /// The number of its own net in [`Nets::inner`].
    pub inside: Option<u32>,
}

/// A way between two places.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Way {
    pub from: u32,
    pub to: u32,
    pub name: String,
    /// What for, in a word.
    pub why: String,
    /// What stands in it, by name.
    pub bars: Vec<String>,
    /// Any one of these opens it, each with all of its keys. None at all: never open.
    pub asks: Vec<Vec<u32>>,
    pub back: bool,
    pub secret: bool,
    /// Only a view.
    pub sight: bool,
    /// The lie of the land lets one by here, and nobody meant it to be a way.
    pub land: bool,
    pub at: Option<Spot>,
    pub over: Option<Spot>,
    /// How many there are just like it.
    pub many: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Group {
    pub name: String,
    pub words: Vec<String>,
}

/// Which place each tile of an area belongs to: row by row, the place and how many tiles on.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Ground {
    pub area: u32,
    pub w: i32,
    pub h: i32,
    pub runs: Vec<(u32, u32)>,
}

impl Ground {
    /// Tiles of no place.
    pub const NONE: u32 = u32::MAX;
}

/// Places and what joins them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Net {
    pub name: String,
    pub about: String,
    pub start: u32,
    pub nodes: Vec<Node>,
    pub ways: Vec<Way>,
    pub keys: Vec<Key>,
    /// Had from the beginning.
    pub have: Vec<u32>,
    pub groups: Vec<Group>,
    pub grounds: Vec<Ground>,
    /// Where the finished map lets somebody in with less than was planned, and what they may lack.
    pub loose: Vec<(u32, Vec<u32>)>,
    /// What the proof found wrong.
    pub troubles: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Nets {
    pub world: Net,
    /// Of places one goes into, with their first areas and how many they have.
    pub inner: Vec<Net>,
    pub areas: Vec<(u32, u32)>,
}

wire! {
    Spot { area, x, y }
    Key { name, sort, about, kind }
    Find { name, sort, about, gives }
    Node { name, sort, words, about, group, at, size, finds, on, inside }
    Way { from, to, name, why, bars, asks, back, secret, sight, land, at, over, many }
    Group { name, words }
    Ground { area, w, h, runs }
    Net { name, about, start, nodes, ways, keys, have, groups, grounds, loose, troubles }
    Nets { world, inner, areas }
}

/// Something to be picked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Node(u32),
    Way(u32),
    Key(u32),
}

/// One thing the solver finds out, in the order it does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Step {
    /// How many times something new had to be found before.
    pub round: u16,
    pub node: Option<u32>,
    /// The way that led there, or was opened.
    pub way: Option<u32>,
    pub key: Option<u32>,
}

/// A net as the solver sees it.
pub struct Walk {
    pub solver: Solver,
    pub base: Solution,
    pub steps: Vec<Step>,
}

impl Walk {
    pub fn round(&self, node: u32) -> Option<u16> {
        self.base.round(node)
    }
}

/// Where a quest or an event touches the net.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Tie {
    pub title: String,
    pub sort: String,
    pub about: String,
    pub stops: Vec<Touch>,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Touch {
    pub says: String,
    pub node: Option<u32>,
    pub way: Option<u32>,
    pub at: Spot,
    pub needs: Vec<String>,
}

impl Net {
    /// Places, ways and keys keep their numbers, whatever is taken away.
    pub fn problem(&self, gone: Option<What>) -> Problem {
        let mut p = Problem {
            start: self.start,
            ..Problem::default()
        };
        self.nodes.iter().for_each(|_| _ = p.place());
        let had = |k: &&u32| gone != Some(What::Key(**k));
        p.have = self.have.iter().filter(had).copied().collect();
        let ask = |k: u32| match self.keys[k as usize].kind {
            Kind::Kept => Lock::fact(k),
            Kind::Spent => Lock::spend(k),
            Kind::Day => Lock::hour(Hour::Day),
            Kind::Night => Lock::hour(Hour::Night),
        };
        for (i, w) in self.ways.iter().enumerate() {
            let shut = w.sight || gone == Some(What::Way(i as u32));
            let cut = [w.from, w.to].iter().any(|n| gone == Some(What::Node(*n)));
            let lock = if shut || cut {
                Lock(Vec::<Clause>::new())
            } else {
                let any = w.asks.iter().map(|all| {
                    let each = all.iter().map(|k| ask(*k));
                    each.fold(Lock::open(), |l, k| l.and(&k))
                });
                any.fold(Lock(Vec::new()), Lock::or)
            };
            p.way(w.from, w.to, lock, w.back);
        }
        for (i, n) in self.nodes.iter().enumerate() {
            for k in n.finds.iter().flat_map(|f| &f.gives).filter(had) {
                let got = match self.keys[*k as usize].kind {
                    Kind::Kept => Got::Fact(*k),
                    Kind::Spent => Got::Token(*k),
                    Kind::Day | Kind::Night => continue,
                };
                p.give(i as u32, got, Lock::open());
            }
        }
        p
    }

    pub fn walk(&self) -> Walk {
        let solver = Solver::new(self.problem(None));
        let base = solver.solve();
        let steps = base
            .events()
            .map(|(round, e)| {
                let (node, way, key) = match e {
                    Event::Reached { place, by } => (Some(place), by, None),
                    Event::Got {
                        got: Got::Fact(k) | Got::Token(k),
                        at,
                    } => (Some(at), None, Some(k)),
                    Event::Spent { way, clause } => {
                        let asks = &self.ways[way as usize].asks;
                        let of = asks.get(clause as usize).into_iter().flatten();
                        let spent = of
                            .copied()
                            .find(|k| self.keys[*k as usize].kind == Kind::Spent);
                        (None, Some(way), spent)
                    }
                };
                Step {
                    round,
                    node,
                    way,
                    key,
                }
            })
            .collect();
        Walk {
            solver,
            base,
            steps,
        }
    }

    /// The places nobody gets to any more once something is gone.
    pub fn without(&self, base: &Solution, what: What) -> Vec<u32> {
        let left = Solver::new(self.problem(Some(what))).solve();
        (0..self.nodes.len() as u32)
            .filter(|n| base.reached(*n) && !left.reached(*n))
            .collect()
    }

    /// The place a tile belongs to.
    fn node_at(&self, nets: &Nets, (area, at): (u32, Point)) -> Option<u32> {
        if let Some(g) = self.grounds.iter().find(|g| g.area == area) {
            // Whoever stands beside something is on the ground nearest to it.
            let ring =
                (0..4_i32).flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))));
            return ring
                .map(|(x, y)| Point::new(at.x + x, at.y + y))
                .filter(|p| (0..g.w).contains(&p.x) && (0..g.h).contains(&p.y))
                .find_map(|p| {
                    let mut left = (p.y * g.w + p.x) as u32;
                    let run = g.runs.iter().find(|(_, n)| {
                        let here = left < *n;
                        left = left.saturating_sub(*n);
                        here
                    });
                    run.map(|r| r.0).filter(|n| *n != Ground::NONE)
                });
        }
        let inner = nets
            .areas
            .iter()
            .position(|(first, many)| (*first..first + many).contains(&area))?;
        let own = |n: &Node| n.inside == Some(inner as u32);
        self.nodes.iter().position(own).map(|n| n as u32)
    }

    /// Quests and events by the places and ways they touch.
    pub fn ties(&self, nets: &Nets, errands: Vec<Errand>) -> Vec<Tie> {
        let way = |a: (u32, Point), b: (u32, Point)| {
            let same = |w: &Way| {
                [(w.at, w.over), (w.over, w.at)].contains(&(Some(a.into()), Some(b.into())))
            };
            self.ways.iter().position(same).map(|w| w as u32)
        };
        let touch = |s: pact::stage::Stop| Touch {
            node: self.node_at(nets, s.at),
            way: s.over.and_then(|o| way(s.at, o)),
            says: s.says,
            at: s.at.into(),
            needs: s.needs,
        };
        let tie = |e: Errand| Tie {
            title: e.title,
            sort: e.sort,
            about: e.about,
            stops: e.stops.into_iter().map(touch).collect(),
        };
        errands.into_iter().map(tie).collect()
    }
}

#[cfg(test)]
mod tests;
