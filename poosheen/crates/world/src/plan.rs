//! What leads where, and why: the way of the whole adventure over the land there is.
//!
//! From the start outward, in stages. A stage opens ground until there is enough of it to roam, then hides in the
//! ground just opened what will open the next. Which ability that is follows from what waits beyond: the frontier is
//! weighed for every ability not had yet, by what it lets one build there and by what it opens all by itself. When
//! no ground is left that is worth reaching, the last stage leads to the end.
//!
//! Every way is put on the land the moment it is chosen, so that nothing is planned that has no room. What the
//! player surely has at each place comes from the solver, never from the stage it was made in.

use crate::build::apart;
use crate::field::{Between, Field, Gap, NONE, Neck, Zone, asks, ends};
use crate::slant;
use content::{
    Ability, Content, Crossing, Front, Lay, Over, Place, Ref, Stands, Thing, Why, weigh,
};
use core_::{Dir8, Placed, Point, Rng};
use graph::solve::{Bits, Got, Lock, Problem, Solution, Solver};
use pact::Use;
use std::collections::{BTreeMap, BTreeSet};

type Can = Ref<Ability>;

/// Why a way is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Route,
    /// The way back from where one could be stuck.
    Back,
    Shortcut,
    Reward,
    /// Not far from one that a flood takes.
    Second,
}

impl Purpose {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::Back => "back",
            Self::Shortcut => "shortcut",
            Self::Reward => "reward",
            Self::Second => "second",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Way {
    pub from: u32,
    pub to: u32,
    pub needs: Vec<Can>,
    pub back: bool,
    /// None for ground that lets one go by itself.
    pub built: Option<Built>,
}

#[derive(Clone, Debug)]
pub struct Built {
    pub kind: Ref<Crossing>,
    pub purpose: Purpose,
    pub field: usize,
    pub at: Point,
    /// Its other end, for what one walks over.
    pub over: Option<Point>,
}

/// Whether not everybody on the one ground has all that those on the other do.
fn less(judged: &Judged, a: u32, b: u32) -> bool {
    match (&judged.sure[a as usize], &judged.sure[b as usize]) {
        (Some(x), Some(y)) => (0..crate::stuck::ROOM).any(|f| y.has(f) && !x.has(f)),
        _ => false,
    }
}

/// Where a bridge could go, straight or along the diagonals of tiles.
#[derive(Clone, Copy, Debug)]
enum Room {
    Straight(Gap),
    /// In this field.
    Slanted(usize, slant::Slant),
}

impl Room {
    const fn ends(&self) -> [Point; 2] {
        match self {
            Self::Straight(g) => [g.a, g.b],
            Self::Slanted(_, s) => [s.a, s.b],
        }
    }
    /// In tiles.
    fn long(&self) -> u8 {
        match self {
            Self::Straight(g) => g.len,
            Self::Slanted(_, s) => (f32::from(s.long) * 0.71 + 0.5) as u8,
        }
    }
}

/// Where a place shows itself.
#[derive(Clone, Debug)]
pub struct Site {
    pub field: usize,
    pub zone: u32,
    /// The tile one goes in by, and the one before it.
    pub door: Point,
    pub front: Point,
    /// Where a road to it ends: the same, or where what lies before it begins.
    pub gate: Point,
    pub look: Ref<Front>,
    pub hole: Option<bool>,
    pub needs: Vec<Can>,
}

/// A place to be built below, with what the land wants of it.
#[derive(Clone, Debug)]
pub struct Delve {
    pub place: Ref<Place>,
    pub why: Why,
    pub sites: Vec<Site>,
    pub holds: Vec<Ref<Thing>>,
    pub secret: bool,
    /// Where all of it leads.
    pub end: bool,
    pub tags: Vec<String>,
    pub plot: Vec<(i32, i32, i32, i32)>,
}

pub struct Plan<'c> {
    pub content: &'c Content,
    pub settings: crate::Settings,
    pub rng: Rng,
    pub fields: Vec<Field>,
    pub zones: Vec<Zone>,
    pub necks: Vec<Neck>,
    pub gaps: BTreeMap<(u32, u32), Vec<Gap>>,
    pub ways: Vec<Way>,
    /// Where zones of a field go over into each other by themselves, but for no whole tile.
    pub joints: Vec<(usize, Point, Point)>,
    pub delves: Vec<Delve>,
    /// Ways that carry one from a tile to another far off, and what they ask for.
    pub ends: Vec<Jump>,
    /// Where one arrives in the sky: the largest island of each group.
    pub landfall: Vec<u32>,
    pub start: Point,
    pub home: u32,
    /// The stage each zone was opened in.
    pub stage: Vec<Option<u16>>,
    pub stages: u16,
    /// What was found in each stage, in order.
    pub keys: Vec<(Can, Ref<Thing>)>,
    /// Tiles something important is at, by zone, for spreading and for paths.
    pub anchors: Vec<Vec<Point>>,
    /// Houses of towns: the number of the delve and that of the town.
    pub homes: Vec<(usize, u32)>,
    /// What was laid out before entrances.
    pub courts: Vec<crate::scenes::Staged>,
    /// Keepsakes that stand somewhere already.
    pub kept: crate::scenes::Kept,
    /// Words of each zone, as they hold at its heart.
    pub said: Vec<Vec<String>>,
    /// Necks that are shut.
    pub shut: BTreeSet<u32>,
    /// If there are any, what is built begins on one of these.
    pub(crate) only: Option<BTreeSet<Point>>,
    pub(crate) dead: BTreeSet<(u16, u32, u32, u16)>,
    /// See [`Plan::far_pairs`]; worked out when first asked for.
    pub(crate) far: std::sync::OnceLock<Vec<(u32, u32, f32)>>,
    /// See [`Plan::docks`]; worked out when first asked for.
    pub(crate) docks: std::sync::OnceLock<Vec<BTreeSet<(usize, u32)>>>,
}

/// A field and a tile of it, twice, and what it takes.
pub type Jump = ((usize, Point), (usize, Point), Vec<Can>);

/// What the solver says of the plan as it is.
pub struct Judged {
    pub solver: Solver,
    pub base: Solution,
    pub sure: Vec<Option<Bits>>,
}

struct Option_ {
    kind: Ref<Crossing>,
    bar: Option<Ref<Thing>>,
    from: u32,
    to: u32,
    weight: f64,
}

/// Tiles of new ground a stage opens, about.
const STAGE: f64 = 5200.0;
/// Ground smaller than this is a ledge: worth a treasure, not a journey.
pub const LEDGE: usize = 90;

impl<'c> Plan<'c> {
    /// Tiles of new ground a stage opens, about: the longer the tale, the sooner one has to find something.
    fn stride(&self) -> f64 {
        STAGE / f64::from(self.settings.tale.max(0.1))
    }

    /// How much longer the way around has to be for another one: where there are to be many, less will do.
    fn worth_it(&self, tiles: u32) -> u32 {
        (tiles as f32 / self.settings.roads.max(1.0)) as u32
    }

    pub fn size(&self, z: u32) -> usize {
        self.zones[z as usize].tiles.len()
    }

    pub fn zone_of(&self, field: usize, p: Point) -> u32 {
        self.fields[field].zone_at(p)
    }

    pub fn put(&mut self, field: usize, thing: Ref<Thing>, at: Point, seed: u64) -> usize {
        let kind = &self.content.things[thing];
        let f = &mut self.fields[field];
        let level = f.level(at);
        f.area.things.push(Placed {
            thing: thing.index,
            at,
            level,
            facing: Dir8::S,
            span: (u16::from(kind.size.0), u16::from(kind.size.1)),
            seed,
            role: None,
        });
        f.area.things.len() - 1
    }

    /// The plan as places, ways and facts. Facts are the numbers of abilities.
    pub fn problem(&self) -> Problem {
        let mut p = Problem {
            start: self.home,
            ..Problem::default()
        };
        for _ in 0..self.zones.len() + self.delves.len() {
            p.place();
        }
        let lock = |needs: &[Can]| {
            let each = needs.iter().map(|a| Lock::fact(u32::from(a.index)));
            each.fold(Lock::open(), |l, n| l.and(&n))
        };
        for w in &self.ways {
            // What goes through a place is said by the place itself.
            let by_place = w.built.as_ref().is_some_and(|b| self.through(b.kind));
            let l = if by_place {
                Lock::never()
            } else {
                lock(&w.needs)
            };
            p.way(w.from, w.to, l, w.back);
        }
        for (i, d) in self.delves.iter().enumerate() {
            let me = (self.zones.len() + i) as u32;
            for s in &d.sites {
                p.way(s.zone, me, lock(&s.needs), s.hole != Some(false));
            }
            for t in &d.holds {
                for a in self.content.things[*t].item.iter().flat_map(|i| &i.grants) {
                    p.give(me, Got::Fact(u32::from(a.index)), Lock::open());
                }
            }
        }
        p
    }

    pub fn judge(&self) -> Judged {
        let solver = Solver::new(self.problem());
        let base = solver.solve();
        let sure = solver.certain(&base);
        Judged { solver, base, sure }
    }

    fn known(&self, sure: &Bits) -> Vec<Can> {
        let all = (0..self.content.abilities.len() as u16).filter(|a| sure.has(u32::from(*a)));
        all.map(Ref::new).collect()
    }

    /// Zones by groups among which one gets about with no more than what everybody there has for sure: a new way
    /// within one lets nobody in earlier, and strands nobody. None for ground out of reach.
    pub fn peers(&self, judged: &Judged) -> Vec<Option<u32>> {
        let n = self.zones.len();
        let around: Vec<Vec<bool>> = land::par::map(n, |z| {
            let Some(sure) = &judged.sure[z] else {
                return Vec::new();
            };
            self.spread_from(z as u32, &self.known(sure), false)
        });
        let mut out: Vec<Option<u32>> = vec![None; n];
        for z in 0..n {
            if judged.sure[z].is_none() || out[z].is_some() {
                continue;
            }
            for y in z..n {
                if judged.sure[y] == judged.sure[z] && around[z][y] && around[y][z] {
                    out[y] = Some(z as u32);
                }
            }
        }
        out
    }

    /// Zones reached with these abilities, going from the start.
    fn reach(&self, have: &[Can]) -> Vec<bool> {
        self.spread(have, false)
    }

    /// Or, `back`, those one gets to the start from.
    fn spread(&self, have: &[Can], back: bool) -> Vec<bool> {
        self.spread_from(self.home, have, back)
    }

    fn spread_from(&self, from: u32, have: &[Can], back: bool) -> Vec<bool> {
        let n = self.zones.len();
        let mut out: Vec<Vec<u32>> = vec![Vec::new(); n + self.delves.len()];
        let free = |needs: &[Can]| needs.iter().all(|a| have.contains(a));
        let mut join = |a: u32, b: u32, both: bool| {
            let (a, b) = if back { (b, a) } else { (a, b) };
            out[a as usize].push(b);
            if both {
                out[b as usize].push(a);
            }
        };
        for w in self.ways.iter().filter(|w| free(&w.needs)) {
            join(w.from, w.to, w.back);
        }
        for (i, d) in self.delves.iter().enumerate() {
            for s in d.sites.iter().filter(|s| free(&s.needs)) {
                join(s.zone, (n + i) as u32, s.hole != Some(false));
            }
        }
        let mut seen = vec![false; out.len()];
        seen[from as usize] = true;
        let mut open = vec![from];
        while let Some(z) = open.pop() {
            for y in &out[z as usize] {
                if !seen[*y as usize] {
                    seen[*y as usize] = true;
                    open.push(*y);
                }
            }
        }
        seen.truncate(n);
        seen
    }

    /// Zones one can walk to from the start with nothing in hand, and back from.
    pub fn around_home(&self) -> Vec<u32> {
        let (to, back) = (self.spread(&[], false), self.spread(&[], true));
        (0..to.len() as u32)
            .filter(|z| to[*z as usize] && back[*z as usize])
            .collect()
    }

    fn area_of(&self, seen: &[bool]) -> f64 {
        let zones = self.zones.iter().zip(seen).filter(|(_, s)| **s);
        zones.map(|(z, _)| z.tiles.len() as f64).sum()
    }

    /// Goes through all stages.
    pub fn grow(&mut self, progress: &mut dyn FnMut(f32) -> bool) -> Option<()> {
        let whole: f64 = self
            .zones
            .iter()
            .map(|z| z.tiles.len())
            .filter(|n| *n >= LEDGE)
            .map(|n| n as f64)
            .sum();
        // Also in a small land there is something to look for.
        let wished = (whole / self.stride()).max(2.0) as u16;
        let mut have: Vec<Can> = Vec::new();
        // What the last find lets one do: some do more than one thing.
        let mut key: Vec<Can> = Vec::new();
        let mut before = vec![false; self.zones.len()];
        let mut stage = 0;
        loop {
            let mut rng = self.rng.fork("stage").nth(u64::from(stage));
            let budget = self.stride() * rng.range(0.6, 1.4) * if stage == 0 { 0.6 } else { 1.0 };
            let mut used = false;
            loop {
                let seen = self.reach(&have);
                self.way_back(&have, &seen, &mut rng);
                let fresh: Vec<bool> = seen.iter().zip(&before).map(|(s, b)| *s && !b).collect();
                let left = budget - self.area_of(&fresh);
                if left <= 0.0 && (used || key.is_empty()) {
                    break;
                }
                let Some(o) = self.widen(&have, &key, &seen, left, !used, &mut rng) else {
                    break;
                };
                used |= key.iter().any(|k| self.ways[o].needs.contains(k));
            }
            let seen = self.reach(&have);
            for (z, s) in seen.iter().enumerate() {
                if *s && self.stage[z].is_none() {
                    self.stage[z] = Some(stage);
                }
            }
            if !progress((f32::from(stage + 1) / f32::from(wished)).min(1.0)) {
                return None;
            }
            let next = self.next_key(&have, &seen, stage + 1 < wished, &mut rng);
            let holds = next.map(|a| self.item_for(a, &mut rng));
            // The last find has to be used for something, if only to get at the next.
            let bar = self.lock_of(&key).filter(|_| !used);
            let hidden = self.hide(holds.flatten(), stage, bar, &before, &seen, &mut rng);
            self.stages = stage + 1;
            let (Some(_), Some(Some(t)), true) = (next, holds, hidden) else {
                if next.is_some() {
                    // Nowhere to hide it: the way ends here.
                    self.hide(None, stage, None, &vec![false; seen.len()], &seen, &mut rng);
                }
                return Some(());
            };
            let grants = self.content.things[t].item.iter().flat_map(|i| &i.grants);
            key = grants.copied().filter(|a| !have.contains(a)).collect();
            self.keys.extend(key.iter().map(|a| (*a, t)));
            have.extend(&key);
            before = seen;
            stage += 1;
        }
    }

    /// Ground entered by a leap one cannot take back gets a way back, with what is had by then.
    fn way_back(&mut self, have: &[Can], seen: &[bool], rng: &mut Rng) {
        for _ in 0..self.zones.len() {
            let home = self.spread(have, true);
            let Some(stuck) = (0..seen.len()).find(|z| {
                seen[*z] && !home[*z] && !self.dead.contains(&(u16::MAX, *z as u32, 0, 0))
            }) else {
                return;
            };
            let pairs = |a: u32, b: u32| {
                let ok = |z: u32, y: u32| z == stuck as u32 && home[y as usize];
                ok(a, b) || ok(b, a)
            };
            // Best with what everybody has who gets there. Not all that is had by now has to be: something may lie
            // where one finds it early.
            let sure = self.judge().sure[stuck].as_ref().map(|s| self.known(s));
            let mut built = None;
            for hand in sure.iter().map(Vec::as_slice).chain([have]) {
                if built.is_none() {
                    let options = self.options(hand, Purpose::Back, pairs);
                    built = self.build_one(options, Purpose::Back, rng);
                }
            }
            if built.is_none() {
                // Told to the solver of the finished map, which will not call it reachable for sure.
                self.dead.insert((u16::MAX, stuck as u32, 0, 0));
            }
        }
    }

    /// Whoever leaps down somewhere with less than they could have by then gets out as well.
    pub fn mend(&mut self) {
        let mut rng = self.rng.fork("mend");
        let mut hopeless: BTreeSet<u32> = BTreeSet::new();
        for _ in 0..self.zones.len() {
            let lost = crate::stuck::stuck(&self.problem(), u32::MAX);
            let next = lost
                .iter()
                .find(|l| (l.1 as usize) < self.zones.len() && !hopeless.contains(&l.1));
            let Some((_, z, had)) = next else { return };
            let had: Vec<Can> = had.iter().map(|f| Ref::new(*f as u16)).collect();
            let home = self.spread(&had, true);
            // From here, or from wherever one still gets to.
            let mut on = vec![false; self.zones.len()];
            on[*z as usize] = true;
            loop {
                let more: Vec<u32> = self
                    .ways
                    .iter()
                    .filter(|w| w.needs.iter().all(|a| had.contains(a)))
                    .flat_map(|w| [(w.from, w.to, true), (w.to, w.from, w.back)])
                    .filter(|(a, b, open)| *open && on[*a as usize] && !on[*b as usize])
                    .map(|w| w.1)
                    .collect();
                if more.is_empty() {
                    break;
                }
                more.iter().for_each(|z| on[*z as usize] = true);
            }
            let options = self.options(&had, Purpose::Back, |a, b| {
                let ok = |z: u32, y: u32| on[z as usize] && home[y as usize];
                ok(a, b) || ok(b, a)
            });
            if self.build_one(options, Purpose::Back, &mut rng).is_none()
                && !self.unbar(&had, |z, y| on[z as usize] && home[y as usize])
            {
                hopeless.insert(*z);
            }
        }
    }

    /// Where there is no room for another way back, the one there is asks for nothing any more. Whether that was done.
    fn unbar(&mut self, had: &[Can], leads: impl Fn(u32, u32) -> bool) -> bool {
        let content = self.content;
        let found = self.ways.iter().position(|w| {
            let own = |b: &Built| asks(content, &content.crossings[b.kind].lay, None);
            let ours =
                |b: &Built| b.purpose == Purpose::Back && own(b).iter().all(|a| had.contains(a));
            w.built.as_ref().is_some_and(ours)
                && w.needs.iter().any(|a| !had.contains(a))
                && (leads(w.from, w.to) || w.back && leads(w.to, w.from))
        });
        let Some(i) = found else { return false };
        let Some((field, at, kind)) = self.ways[i].built.as_ref().map(|b| (b.field, b.at, b.kind))
        else {
            return false;
        };
        let own = asks(content, &content.crossings[kind].lay, None);
        let bar: Vec<Can> = (self.ways[i].needs.iter().copied())
            .filter(|a| !own.contains(a))
            .collect();
        let f = &mut self.fields[field];
        let mut free = Vec::new();
        f.area.things.retain(|t| {
            let ours = crate::build::apart(t.at, at) <= 2
                && content.things[Ref::new(t.thing)].solid
                && asks(content, &[], Some(Ref::new(t.thing))) == bar;
            if ours {
                free.push(t.at);
            }
            !ours
        });
        if free.is_empty() {
            return false;
        }
        // One that stood in a door leaves the wall as it was.
        for p in free {
            if f.zone_at(p) != NONE {
                f.set(p, Use::Keep);
            }
        }
        self.ways[i].needs = own;
        for s in self.delves.iter_mut().flat_map(|d| &mut d.sites) {
            if s.field == field && s.front == at {
                s.needs.clear();
            }
        }
        true
    }

    /// Everything that could be built between pairs of zones, with only these abilities asked for.
    fn options(
        &self,
        have: &[Can],
        why: Purpose,
        pairs: impl Fn(u32, u32) -> bool,
    ) -> Vec<Option_> {
        let mut out = Vec::new();
        for (kind, _, c) in self.content.crossings.iter() {
            // Nobody digs a cave, or fills a pond with stars, for a ledge, unless somebody sits there for good.
            let least = if why == Purpose::Back { 9 } else { LEDGE };
            let grand = self.through(kind) || matches!(c.over, Over::Apart(..) | Over::Sky);
            let pairs =
                |a: u32, b: u32| pairs(a, b) && !(grand && self.size(a).min(self.size(b)) < least);
            let bars: Vec<(Option<Ref<Thing>>, f32)> = c
                .lay
                .iter()
                .find_map(|l| match l {
                    Lay::Bar(of) => Some(of.iter().map(|(t, w)| (Some(*t), *w)).collect()),
                    _ => None,
                })
                .unwrap_or_else(|| vec![(None, 1.0)]);
            for (bar, share) in bars {
                let needs = asks(self.content, &c.lay, bar);
                if !needs.iter().all(|a| have.contains(a)) {
                    continue;
                }
                let mut add = |from: u32, to: u32, near: f64| {
                    let dead = self.dead.contains(&(
                        kind.index,
                        from,
                        to,
                        bar.map_or(u16::MAX, |b| b.index),
                    ));
                    let near = near
                        * if near > 0.0 && !dead {
                            self.fit(c, from, to, why)
                        } else {
                            0.0
                        };
                    if near > 0.0 {
                        out.push(Option_ {
                            kind,
                            bar,
                            from,
                            to,
                            weight: f64::from(c.weight * share) * near,
                        });
                    }
                };
                // What goes by water needs the same water on both sides.
                let afloat = c.lay.iter().any(|l| match l {
                    Lay::Ends(t, lead) => {
                        lead.is_some() && self.content.things[*t].stands == Stands::Liquid
                    }
                    _ => false,
                });
                let docks = |a: u32, b: u32| {
                    let of = self.docks();
                    !of[a as usize].is_disjoint(&of[b as usize])
                };
                match c.over {
                    Over::Apart(least, most) => {
                        for (a, b, far) in self.far_pairs() {
                            if (least..=most).contains(far)
                                && pairs(*a, *b)
                                && (!afloat || docks(*a, *b))
                            {
                                add(*a, *b, 0.12);
                            }
                        }
                    }
                    Over::Sky => {
                        for a in 0..self.zones.len() as u32 {
                            for b in &self.landfall {
                                if !self.fields[self.zones[a as usize].field].sky && pairs(a, *b) {
                                    // The higher, the nearer to the sky.
                                    let high = f64::from(self.zones[a as usize].level.max(0));
                                    add(a, *b, 0.05 * (1.0 + high));
                                }
                            }
                        }
                    }
                    over => {
                        for ((a, b), gaps) in &self.gaps {
                            // Where the ground itself joins them, only what is done there matters: anything
                            // else would be walked past.
                            let joined = over != Over::Neck
                                && gaps.iter().any(|g| matches!(g.over, Between::Neck(n) if !self.shut.contains(&n)));
                            if a != b && !joined && pairs(*a, *b) {
                                let n = gaps.iter().filter(|g| fits(over, g)).count();
                                add(*a, *b, (n as f64 / 4.0).min(1.0));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// How well a crossing goes with the country. Not at all where a word it asks for does not hold.
    pub(crate) fn fit(&self, c: &Crossing, from: u32, to: u32, why: Purpose) -> f64 {
        let words = &self.said[from.min(to) as usize];
        let pair = (from.min(to), from.max(to));
        let has = |w: &str| {
            words.iter().any(|x| x == w)
                || w == why.word()
                || w == "start" && self.keys.is_empty()
                || w == "far" && self.keys.len() >= 5
                || w == "wide"
                    && self
                        .gaps
                        .get(&pair)
                        .is_some_and(|g| g.iter().filter(|g| fits(c.over, g)).all(|g| g.len > 6))
        };
        // Its own magic is asked for where it would stand, not at the heart of the country.
        let f = &self.fields[self.zones[from as usize].field];
        let there = |g: &Gap| fits(c.over, g) && f.enchanted(self.content, &c.only, g.a);
        let land = |w: &str| content::magic::of_land(self.content, w).is_some();
        let lands = c.only.iter().any(|w| land(w));
        if lands && !self.gaps.get(&pair).is_some_and(|g| g.iter().any(there)) {
            return 0.0;
        }
        if c.only.iter().all(|w| land(w) || has(w)) {
            weigh(&c.at, has)
        } else {
            0.0
        }
    }

    /// For each zone the waters a dock could be built out into from it, if nothing else stood there.
    fn docks(&self) -> &[BTreeSet<(usize, u32)>] {
        self.docks.get_or_init(|| {
            let mut out = vec![BTreeSet::new(); self.zones.len()];
            for (k, f) in self.fields.iter().enumerate().filter(|f| !f.1.sky) {
                let waters = crate::field::bodies(&f.area);
                for (z, zone) in self.zones.iter().enumerate().filter(|z| z.1.field == k) {
                    // Only what lies at an edge can lie by the water.
                    for p in zone.tiles.iter().filter(|p| f.room_at(**p) <= 1) {
                        if let Some(d) = f.dock(*p, |_| true) {
                            out[z].insert((k, waters[f.area.index(p.step(d))]));
                        }
                    }
                }
            }
            out
        })
    }

    /// For each pair of large zones how far they are apart.
    fn far_pairs(&self) -> &[(u32, u32, f32)] {
        self.far.get_or_init(|| self.measure())
    }

    fn measure(&self) -> Vec<(u32, u32, f32)> {
        let large: Vec<u32> = (0..self.zones.len() as u32)
            .filter(|z| self.size(*z) >= 9)
            .collect();
        land::par::gather(large.len(), |i, out| {
            let a = &large[i];
            for b in &large[i + 1..] {
                let (y, z) = (&self.zones[*a as usize], &self.zones[*b as usize]);
                if y.field != z.field {
                    continue;
                }
                let d = |p: Point, q: Point| libm::hypotf((p.x - q.x) as f32, (p.y - q.y) as f32);
                // From the hearts to the nearest tile of the other, sampled.
                let near = |t: &Zone, p: Point| {
                    let step = (t.tiles.len() / 60).max(1);
                    let each = t.tiles.iter().step_by(step);
                    each.min_by(|s, u| d(**s, p).total_cmp(&d(**u, p)))
                        .copied()
                        .unwrap_or(p)
                };
                let p = near(y, z.heart);
                let q = near(z, p);
                out.push((*a, *b, d(near(y, q), q)));
            }
        })
    }

    /// Opens one more zone. Gives the number of the way there.
    fn widen(
        &mut self,
        have: &[Can],
        key: &[Can],
        seen: &[bool],
        left: f64,
        teach: bool,
        rng: &mut Rng,
    ) -> Option<usize> {
        let sure = self.judge().sure;
        let after = |z: u32| {
            key.first().is_none_or(|k| {
                sure[z as usize]
                    .as_ref()
                    .is_some_and(|s| s.has(u32::from(k.index)))
            })
        };
        let budget = left.max(self.stride() * 0.15);
        let mut all = self.options(have, Purpose::Route, |a, b| {
            let (sa, sb) = (seen[a as usize], seen[b as usize]);
            sa != sb && self.size(if sa { b } else { a }) >= LEDGE
        });
        all.retain_mut(|o| {
            if seen[o.to as usize] {
                std::mem::swap(&mut o.from, &mut o.to);
            }
            let bar = o.bar;
            let needs = asks(self.content, &self.content.crossings[o.kind].lay, bar);
            let new = key.iter().any(|k| needs.contains(k));
            // From ground that was open before, only the newest find opens anything, or it would have been
            // open before as well.
            if !new && !after(o.from) {
                return false;
            }
            let much = self.size(o.to) as f64 / budget;
            o.weight *= 1.0 / (0.4 + much * much);
            o.weight *= match (new, needs.is_empty()) {
                (true, _) => {
                    if teach {
                        6.0
                    } else {
                        1.2
                    }
                }
                (false, true) => 1.0,
                (false, false) => 0.7,
            };
            o.weight > 0.0
        });
        self.build_one(all, Purpose::Route, rng)
    }

    /// Draws among options until one has room on the land.
    fn build_one(&mut self, mut all: Vec<Option_>, why: Purpose, rng: &mut Rng) -> Option<usize> {
        while let Some(i) = rng.weighted(all.iter().map(|o| o.weight)) {
            let o = all.swap_remove(i);
            if self.cross(o.kind, o.bar, o.from, o.to, why, rng) {
                return Some(self.ways.len() - 1);
            }
            let (a, b) = (o.from.min(o.to), o.from.max(o.to));
            self.dead
                .insert((o.kind.index, a, b, o.bar.map_or(u16::MAX, |b| b.index)));
        }
        None
    }

    /// The ability to be found next: one that opens about as much as a stage wants, by what can be built with it at
    /// the frontier and by what it opens by itself.
    fn next_key(&self, have: &[Can], seen: &[bool], more: bool, rng: &mut Rng) -> Option<Can> {
        let now = self.area_of(seen);
        let left = self
            .zones
            .iter()
            .zip(seen)
            .any(|(z, s)| !s && z.tiles.len() >= LEDGE);
        if !left && !more {
            return None;
        }
        // Stages there still is ground for.
        let ahead = (self.zones.iter().zip(seen))
            .filter(|(z, s)| !**s && z.tiles.len() >= LEDGE)
            .map(|(z, _)| z.tiles.len() as f64)
            .sum::<f64>()
            / self.stride();
        let mut weights = Vec::new();
        for (a, _, _) in self.content.abilities.iter() {
            let grants = |t: &Thing| t.item.as_ref().is_some_and(|i| i.grants.contains(&a));
            if have.contains(&a) || !self.content.things.iter().any(|t| grants(t.2)) {
                weights.push(0.0);
                continue;
            }
            let mut with = have.to_vec();
            with.push(a);
            let leak = (self.area_of(&self.reach(&with)) - now) / self.stride();
            // What only it can open.
            let options = self.options(&with, Purpose::Route, |x, y| {
                let (sx, sy) = (seen[x as usize], seen[y as usize]);
                sx != sy && self.size(if sx { y } else { x }) >= LEDGE
            });
            let mut beyond: Vec<u32> = options
                .iter()
                .filter(|o| {
                    asks(self.content, &self.content.crossings[o.kind].lay, o.bar).contains(&a)
                })
                .map(|o| if seen[o.to as usize] { o.from } else { o.to })
                .collect();
            beyond.sort_unstable();
            beyond.dedup();
            let gates = self
                .gates()
                .iter()
                .any(|(t, _)| asks(self.content, &[], Some(*t)).contains(&a));
            let opens = beyond.len() as f64;
            let useful = if left {
                opens.min(3.0) / 3.0 + if leak > 0.02 { 1.0 } else { 0.0 }
            } else {
                f64::from(u8::from(gates))
            };
            // What opens half the world at once is better found late: the more lies ahead, the worse it would be.
            let flood = if leak > 1.6 {
                libm::pow(1.6 / leak, (1.0 + ahead / 2.5).min(4.0))
            } else {
                1.0
            };
            // Whatever comes with others has the chances of all these.
            let with = self.content.things.iter().filter(|t| grants(t.2));
            let with = with.map(|t| t.2.item.as_ref().map_or(1, |i| i.grants.len()));
            weights.push(useful * flood / with.min().unwrap_or(1) as f64);
        }
        rng.weighted(weights).map(|i| Ref::new(i as u16))
    }

    fn item_for(&self, a: Can, rng: &mut Rng) -> Option<Ref<Thing>> {
        let all: Vec<Ref<Thing>> = self
            .content
            .things
            .iter()
            .filter(|(_, _, t)| t.item.as_ref().is_some_and(|i| i.grants.contains(&a)))
            // What has a look of its own rather than none.
            .filter(|(_, _, t)| !t.models.is_empty() || t.item.is_some())
            .map(|t| t.0)
            .collect();
        rng.pick(&all).copied()
    }

    /// Everything crossings are barred with.
    pub fn gates(&self) -> Vec<(Ref<Thing>, f32)> {
        let mut out: BTreeMap<Ref<Thing>, f32> = BTreeMap::new();
        for (_, _, c) in self.content.crossings.iter() {
            for l in &c.lay {
                if let Lay::Bar(of) = l {
                    for (t, w) in of {
                        *out.entry(*t).or_default() += w * c.weight;
                    }
                }
            }
        }
        out.into_iter()
            .filter(|(t, _)| self.content.things[*t].gate.is_some())
            .collect()
    }

    /// Puts what opens the next stage, or the end of all, into a place far from where this stage began.
    fn hide(
        &mut self,
        what: Option<Ref<Thing>>,
        stage: u16,
        bar: Option<Can>,
        before: &[bool],
        seen: &[bool],
        rng: &mut Rng,
    ) -> bool {
        let role = match (what, stage) {
            (None, _) => "end",
            (_, 0) => "first",
            _ => "key",
        };
        let steps = self.steps();
        let end = role == "end";
        // What a door asks for is what makes a place late. The ground it stands on may have been open since the first
        // day: one has gone by it many a time, and wondered.
        let found = self.keys.last().map(|k| k.1);
        let last: Vec<Can> = (self.keys.iter().rev())
            .take_while(|k| end && Some(k.1) == found)
            .map(|k| k.0)
            .collect();
        let last = self.lock_of(&last);
        let mut zones: Vec<(u32, f64)> = (0..self.zones.len() as u32)
            .filter(|z| seen[*z as usize] && self.size(*z) >= 40)
            .map(|z| {
                let fresh = match before[z as usize] {
                    true if last.is_none() => 0.02,
                    _ => 1.0,
                };
                let far = 1.0 + f64::from(steps[z as usize].min(30));
                let size = (self.size(z) as f64 / 600.0).min(1.5) + 0.2;
                let empty = 1.0 / (1.0 + self.delves_in(z) as f64);
                // All far from the start, islands would take most of it.
                let sky = !end && self.fields[self.zones[z as usize].field].sky;
                (z, fresh * far * size * empty * if sky { 0.25 } else { 1.0 })
            })
            .collect();
        if end {
            self.share_out(&mut zones);
        }
        // Where the last of all fits nowhere as it should be, it makes do with what others have.
        let mut again = if end { zones.clone() } else { Vec::new() };
        let mut look = role;
        loop {
            let Some(i) = rng.weighted(zones.iter().map(|z| z.1)) else {
                if again.is_empty() {
                    break;
                }
                zones = std::mem::take(&mut again);
                look = "key";
                continue;
            };
            let (z, _) = zones.swap_remove(i);
            let words = self.words(z);
            let Some(place) = self.place_for(role, &words, rng) else {
                return false;
            };
            if let Some(mut s) = self.site(z, place, look, rng) {
                let late = last.filter(|_| before[z as usize]);
                if let Some(a) = bar.or(late) {
                    self.bar_door(&mut s, a, rng);
                }
                let why = if what.is_some() {
                    Why::Progress
                } else {
                    Why::Lair
                };
                let tags = self.door_words(z, s.front);
                self.delves.push(Delve {
                    place,
                    why,
                    sites: vec![s],
                    holds: what.into_iter().collect(),
                    secret: false,
                    end: what.is_none(),
                    tags,
                    plot: Vec::new(),
                });
                return true;
            }
        }
        false
    }

    /// The first of these that a door can be shut with.
    fn lock_of(&self, of: &[Can]) -> Option<Can> {
        of.iter().copied().find(|a| self.locks(*a))
    }

    /// How many ways and doors ask for an ability so far, but for those the land itself has.
    pub fn asked(&self, a: Can) -> usize {
        let ways = self.ways.iter().filter(|w| w.built.is_some());
        let doors = self.delves.iter().flat_map(|d| &d.sites);
        ways.filter(|w| w.needs.contains(&a)).count()
            + doors.filter(|s| s.needs.contains(&a)).count()
    }

    /// How welcome one more way or door is that asks for these: the less they are asked for, the more.
    pub fn wanting(&self, needs: &[Can]) -> f64 {
        let least = needs.iter().map(|a| self.asked(*a)).min();
        least.map_or(1.0, |n| 6.0 / (1.0 + n as f64))
    }

    /// Whether anything keeps a door shut that only this opens.
    pub fn locks(&self, a: Can) -> bool {
        let gates = self.gates();
        let mut gates = gates.iter();
        gates.any(|(t, _)| asks(self.content, &[], Some(*t)) == [a])
    }

    /// Every sort of country is a scene of its own: a wide one, or one in many pieces, counts for little more than
    /// another, so that worlds of the same few countries still differ in where they end.
    fn share_out(&self, zones: &mut [(u32, f64)]) {
        let of = |z: u32| {
            let zone = &self.zones[z as usize];
            let a = &self.fields[zone.field].area;
            // From below the whole sky is one place.
            if self.fields[zone.field].sky {
                return None;
            }
            let region = a.owner[a.index(zone.heart)][0];
            a.regions.get(usize::from(region)).map(|r| r.biome)
        };
        let mut sums: BTreeMap<Option<u16>, f64> = BTreeMap::new();
        for (z, w) in zones.iter() {
            *sums.entry(of(*z)).or_default() += w;
        }
        for (z, w) in zones {
            let sum = sums[&of(*z)];
            if sum > 0.0 {
                *w *= libm::pow(sum, 0.15) / sum;
            }
        }
    }

    pub fn delves_in(&self, z: u32) -> usize {
        let sites = self.delves.iter().flat_map(|d| &d.sites);
        sites.filter(|s| s.zone == z).count()
    }

    pub fn words(&self, z: u32) -> Vec<String> {
        self.said[z as usize].clone()
    }

    /// One stretch of level ground can cross into a different habitat. The
    /// theme and inhabitants below take their cue from the actual entrance.
    pub(crate) fn door_words(&self, z: u32, at: Point) -> Vec<String> {
        let zone = &self.zones[z as usize];
        let f = &self.fields[zone.field];
        let local = |p| {
            f.habitat(p)
                .filter(|r| f.area.regions[usize::from(*r)].parent.is_some())
        };
        if local(at) == local(zone.heart) {
            self.words(z)
        } else {
            f.words(self.content, at)
        }
    }

    /// How far along the way something behind one of these doors is, 0 at the start to 1 at the very end: by the ground
    /// that is reached first, and by what its door asks for. Ground open since the first day may well have a door on it
    /// that opens on the last.
    pub fn along(&self, d: &Delve) -> f32 {
        if d.end {
            return 1.0;
        }
        let found = |a: &Can| {
            let key = self.keys.iter().position(|k| k.0 == *a)?;
            let items: BTreeSet<_> = self.keys[..=key].iter().map(|k| k.1).collect();
            Some(items.len() as u16)
        };
        let late = d.sites.iter().filter_map(|s| {
            let ground = self.stage[s.zone as usize]?;
            Some(s.needs.iter().filter_map(found).fold(ground, u16::max))
        });
        self.share(late.min().unwrap_or(0))
    }

    /// The same of what is reached in a stage.
    pub fn share(&self, stage: u16) -> f32 {
        (f32::from(stage) / f32::from(self.stages.max(2) - 1)).min(1.0)
    }

    /// How hard a place below is, 0 to 1. Where people live there is no such thing.
    pub fn hard(&self, d: &Delve) -> Option<f32> {
        let lived = matches!(d.why, Why::Home | Why::Trade);
        (!lived).then(|| self.along(d))
    }

    pub fn place_for(&self, role: &str, words: &[String], rng: &mut Rng) -> Option<Ref<Place>> {
        let weights = self.content.places.iter().map(|(_, _, p)| {
            let own = p.found.iter().find(|f| f.0 == role).map_or(0.0, |f| f.1);
            f64::from(own) * weigh(&p.found, |w| words.iter().any(|x| x == w))
        });
        let weights: Vec<f64> = weights.collect();
        rng.weighted(weights).map(|i| Ref::new(i as u16))
    }

    /// What stands in a door in the place of something else that asks for the same, if that looks wrong there.
    pub fn at_door(&self, bar: Ref<Thing>, field: usize, at: Point, rng: &mut Rng) -> Ref<Thing> {
        let doors = |t: Ref<Thing>| {
            self.content.things[t]
                .gate
                .as_ref()
                .is_some_and(|g| g.doors)
        };
        if doors(bar) {
            return bar;
        }
        let gates = self.door_bars(&asks(self.content, &[], Some(bar)), field, at);
        rng.weighted(gates.iter().map(|g| f64::from(g.1)))
            .map_or(bar, |i| gates[i].0)
    }

    /// What may stand in a door there and asks for just this.
    fn door_bars(&self, needs: &[Can], field: usize, at: Point) -> Vec<(Ref<Thing>, f32)> {
        let words = self.fields[field].words(self.content, at);
        self.gates()
            .into_iter()
            .filter(|(t, _)| asks(self.content, &[], Some(*t)) == needs)
            .filter(|(t, _)| {
                self.content.things[*t]
                    .gate
                    .as_ref()
                    .is_some_and(|g| g.doors)
            })
            // What lives somewhere bars no doors elsewhere.
            .filter(|(t, _)| {
                let lives = &self.content.things[*t].lives;
                lives.is_empty() || lives.iter().any(|l| words.contains(&l.at.0))
            })
            .collect()
    }

    /// Something stands in a door that only this ability gets out of the way.
    pub fn bar_door(&mut self, s: &mut Site, a: Can, rng: &mut Rng) {
        let gates = self.door_bars(&[a], s.field, s.front);
        if s.hole.is_some() {
            return;
        }
        if let Some(i) = rng.weighted(gates.iter().map(|g| f64::from(g.1))) {
            self.put(s.field, gates[i].0, s.door, rng.next_u64());
            s.needs = vec![a];
        }
    }

    /// Ways from the start to each zone, counted in zones.
    pub fn steps(&self) -> Vec<u32> {
        let mut out = vec![u32::MAX; self.zones.len()];
        out[self.home as usize] = 0;
        let mut front = vec![self.home];
        let mut n = 0;
        while !front.is_empty() {
            n += 1;
            let mut next = Vec::new();
            // Ground may also go on into the next by itself.
            let open = |w: &&Way| w.built.is_some() || w.needs.is_empty();
            for w in self.ways.iter().filter(open) {
                for (a, b) in [(w.from, w.to), (w.to, w.from)] {
                    if front.contains(&a) && out[b as usize] == u32::MAX {
                        out[b as usize] = n;
                        next.push(b);
                    }
                }
            }
            front = next;
        }
        out
    }

    /// Bridges where the way around a river is long, and not far from many a one that high water takes another.
    pub fn bridge(&mut self) {
        /// Tiles of ground there are to a bridge, about.
        const EACH: f64 = 1300.0;
        /// The way around has to be this much longer.
        const ROUND: u32 = 32;
        const OFTEN: f64 = 0.75;
        let round = self.worth_it(ROUND);
        let have: Vec<Can> = self.keys.iter().map(|k| k.0).collect();
        let mut rng = self.rng.fork("bridges");
        // What stands between two zones already, first.
        let mut low: Vec<usize> = (0..self.ways.len())
            .filter(|i| {
                self.ways[*i]
                    .built
                    .as_ref()
                    .is_some_and(|b| self.low(b.kind))
            })
            .collect();
        let seen = self.reach(&have);
        let rooms = self.rooms();
        // Between two grounds only where neither lets one in earlier than the other.
        let peers = self.peers(&self.judge());
        let even = |(a, b): (u32, u32)| {
            a == b || peers[a as usize].is_some() && peers[a as usize] == peers[b as usize]
        };
        let rooms_here: Vec<(u32, u32)> = rooms
            .keys()
            .copied()
            .filter(|p| even(*p) && seen[p.0 as usize] && seen[p.1 as usize])
            .collect();
        for _ in 0..rng.poisson(self.area_of(&seen) / EACH * f64::from(self.settings.roads)) {
            let far = self.walk_from(&have, true);
            let mut near: BTreeMap<(u32, u32), Vec<Room>> = BTreeMap::new();
            for pair in &rooms_here {
                let room = &rooms[pair];
                let k = self.zones[pair.0 as usize].field;
                let of = |p: Point| far[k][self.fields[k].area.index(p)];
                let long = |r: &&Room| {
                    let [a, b] = r.ends();
                    let d = of(a).abs_diff(of(b));
                    // What the walk did not get to, by a way that needs more than feet, has no number.
                    (round..20_000).contains(&d)
                };
                let long: Vec<Room> = room.iter().filter(long).copied().collect();
                if !long.is_empty() {
                    near.insert(*pair, long);
                }
            }
            let Some(i) = rng.weighted(near.values().map(|t| t.len() as f64)) else {
                break;
            };
            let Some(((a, b), room)) = near.into_iter().nth(i) else {
                break;
            };
            if let Some(w) = self.span(a, b, &room, Purpose::Shortcut, &mut rng)
                && self.ways[w]
                    .built
                    .as_ref()
                    .is_some_and(|b| self.low(b.kind))
            {
                low.push(w);
            }
        }
        for i in low {
            let (from, to) = (self.ways[i].from, self.ways[i].to);
            let same = |w: &&Way| {
                from != to
                    && w.built.is_some()
                    && [(w.from, w.to), (w.to, w.from)].contains(&(from, to))
            };
            if !rng.chance(OFTEN) || self.ways.iter().filter(same).count() > 1 {
                continue;
            }
            let Some(Built {
                at,
                over: Some(over),
                ..
            }) = self.ways[i].built.clone()
            else {
                continue;
            };
            let room = rooms
                .get(&(from.min(to), from.max(to)))
                .into_iter()
                .flatten();
            // Along the same water: both ends lie about as far from those of the first.
            let along = room.filter(|r| {
                let [a, b] = r.ends().map(|p| apart(p, at).min(apart(p, over)));
                (9..=40).contains(&a) && (9..=40).contains(&b) && a.abs_diff(b) <= 8
            });
            // Nor where a few steps lead around a pond.
            let k = self.zones[from as usize].field;
            let along = along.filter(|r| !self.near_by_foot(k, r.ends()));
            let room: Vec<Room> = along.copied().collect();
            self.span(from, to, &room, Purpose::Second, &mut rng);
        }
    }

    /// All room there is for bridges over water, by the zones on either side.
    fn rooms(&self) -> BTreeMap<(u32, u32), Vec<Room>> {
        /// Steps across a diagonal one.
        const WIDE: u16 = 2;
        const LONG: i32 = 18;
        let mut out: BTreeMap<(u32, u32), Vec<Room>> = BTreeMap::new();
        for (pair, gaps) in &self.gaps {
            let water = gaps.iter().filter(|g| g.over == Between::Water);
            out.entry(*pair)
                .or_default()
                .extend(water.map(|g| Room::Straight(*g)));
        }
        for (k, f) in self.fields.iter().enumerate() {
            for s in slant::slants(f, WIDE, LONG) {
                let (a, b) = (f.zone_at(s.a), f.zone_at(s.b));
                out.entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(Room::Slanted(k, s));
            }
        }
        out
    }

    /// Whether one gets from one of these tiles to the other in a few steps on the same ground.
    fn near_by_foot(&self, field: usize, [a, b]: [Point; 2]) -> bool {
        const FEW: u32 = 24;
        let f = &self.fields[field];
        if f.zone_at(a) != f.zone_at(b) {
            return false;
        }
        let mut seen = BTreeSet::from([a]);
        let mut rim = vec![a];
        for _ in 0..FEW {
            let mut next = Vec::new();
            for q in rim.iter().flat_map(|p| Dir8::CARDINAL.map(|d| p.step(d))) {
                if f.zone_at(q) == f.zone_at(a) && seen.insert(q) {
                    next.push(q);
                }
            }
            rim = next;
        }
        seen.contains(&b)
    }

    /// Whether high water takes it.
    fn low(&self, k: Ref<Crossing>) -> bool {
        self.content.crossings[k].tags.iter().any(|t| t.0 == "low")
    }

    /// A bridge anybody can use, somewhere there is room for one.
    fn span(
        &mut self,
        from: u32,
        to: u32,
        room: &[Room],
        why: Purpose,
        rng: &mut Rng,
    ) -> Option<usize> {
        let mut all = Vec::new();
        for (kind, _, c) in self.content.crossings.iter() {
            let spans = c.lay.iter().all(|l| matches!(l, Lay::Span(..)));
            let Over::Water(least, most) = c.over else {
                continue;
            };
            if !spans || !asks(self.content, &c.lay, None).is_empty() {
                continue;
            }
            let fits = room.iter().filter(|r| (least..=most).contains(&r.long()));
            let (straight, slanted): (Vec<Room>, Vec<Room>) =
                fits.partition(|r| matches!(r, Room::Straight(_)));
            let again = if why == Purpose::Second && self.low(kind) {
                0.3
            } else {
                1.0
            };
            let weight = f64::from(c.weight) * again * self.fit(c, from, to, why);
            for of in [straight, slanted] {
                all.push((kind, weight * (of.len() as f64 / 4.0).min(1.0), of));
            }
        }
        while let Some(i) = rng.weighted(all.iter().map(|o| o.1)) {
            let (kind, _, of) = all.swap_remove(i);
            let done = if of.iter().any(|r| matches!(r, Room::Straight(_))) {
                self.only = Some(of.iter().map(|r| r.ends()[0]).collect());
                let done = self.cross(kind, None, from, to, why, rng);
                self.only = None;
                done
            } else {
                self.lean(kind, &of, why, rng)
            };
            if done {
                return Some(self.ways.len() - 1);
            }
        }
        None
    }

    /// Lays a diagonal bridge in one of these places.
    fn lean(&mut self, kind: Ref<Crossing>, room: &[Room], why: Purpose, rng: &mut Rng) -> bool {
        const TRIES: usize = 8;
        let thing = self.content.crossings[kind]
            .lay
            .iter()
            .find_map(|l| match l {
                Lay::Span(t, _) => Some(*t),
                _ => None,
            });
        let Some(thing) = thing else { return false };
        for _ in 0..TRIES {
            let Some(Room::Slanted(field, s)) = rng.pick(room).copied() else {
                return false;
            };
            let f = &self.fields[field];
            let (a, b) = (f.zone_at(s.a), f.zone_at(s.b));
            let close =
                |z: u32, p: Point| self.anchors[z as usize].iter().any(|q| apart(*q, p) < 4);
            // Something may have come there since.
            let still = slant::slant(f, s.at, s.dir, s.wide, i32::from(s.long)) == Some(s);
            if !still || close(a, s.a) || close(b, s.b) {
                continue;
            }
            // Nor may it cross another, or begin behind a castle.
            let lies = slant::tiles(s.at, s.dir, (s.long, s.wide), false);
            let (crossed, behind) = (f.crossed(self.content), f.behind(self.content));
            if lies.iter().any(|p| crossed.contains(p))
                || s.banks().iter().any(|p| behind.contains(p))
            {
                continue;
            }
            let level = f.level(s.a);
            self.fields[field].area.things.push(core_::Placed {
                thing: thing.index,
                at: s.at,
                level,
                facing: s.dir,
                span: (s.long, s.wide),
                seed: rng.next_u64(),
                role: None,
            });
            for p in s.banks() {
                if self.fields[field].use_at(p) == Use::Free {
                    self.fields[field].set(p, Use::Keep);
                }
            }
            self.anchor(a, s.a);
            self.anchor(b, s.b);
            let built = Built {
                kind,
                purpose: why,
                field,
                at: s.a,
                over: Some(s.b),
            };
            self.ways.push(Way {
                from: a,
                to: b,
                needs: Vec::new(),
                back: true,
                built: Some(built),
            });
            return true;
        }
        false
    }

    /// Shortcuts: where two places near each other are far apart by foot, and saving that is worth something.
    pub fn shorten(&mut self) {
        let have: Vec<Can> = self.keys.iter().map(|k| k.0).collect();
        let mut rng = self.rng.fork("shortcuts");
        let seen = self.reach(&have);
        let chances = rng.poisson(self.area_of(&seen) / 2600.0 * f64::from(self.settings.roads));
        for _ in 0..chances {
            let far = self.walk_from_start(&have);
            let of = |f: usize, p: Point| far[f][self.fields[f].area.index(p)];
            let judged = self.judge();
            // What each pair would save.
            let mut saves: BTreeMap<(u32, u32), f64> = BTreeMap::new();
            for (pair, gaps) in &self.gaps {
                if !seen[pair.0 as usize] || !seen[pair.1 as usize] || pair.0 == pair.1 {
                    continue;
                }
                let f = self.zones[pair.0 as usize].field;
                let most = gaps
                    .iter()
                    .filter(|g| !matches!(g.over, Between::Neck(_)))
                    .map(|g| of(f, g.a).abs_diff(of(f, g.b)))
                    .filter(|d| *d < u32::MAX / 2)
                    .max()
                    .unwrap_or(0);
                if most >= self.worth_it(90) {
                    saves.insert(*pair, f64::from(most.min(400)));
                }
            }
            // One for each pair of grounds: a long wall would get them all along.
            for w in &self.ways {
                if w.built
                    .as_ref()
                    .is_some_and(|b| b.purpose == Purpose::Shortcut)
                {
                    saves.remove(&(w.from.min(w.to), w.from.max(w.to)));
                }
            }
            let mut all =
                self.options(&have, Purpose::Shortcut, |a, b| saves.contains_key(&(a, b)));
            all.retain_mut(|o| {
                let c = &self.content.crossings[o.kind];
                if matches!(c.over, Over::Apart(..) | Over::Sky | Over::Neck) {
                    return false;
                }
                let one_way = o.bar.is_some_and(|b| self.one_way(b));
                let needs = asks(self.content, &c.lay, o.bar);
                // It must not let anyone in earlier, nor to where they could not leave: with what everybody has on
                // one side and what it asks for, one gets to the other and home from there without it.
                let lets = |from: u32, to: u32| {
                    let Some(sure) = &judged.sure[from as usize] else {
                        return false;
                    };
                    let mut had = self.known(sure);
                    had.extend(&needs);
                    self.spread(&had, false)[to as usize] && self.spread(&had, true)[to as usize]
                };
                let (there, back) = (lets(o.from, o.to), lets(o.to, o.from));
                // One comes from the far side of a bolt. The bar stands where one has less.
                if one_way && !back && there || !one_way && less(&judged, o.to, o.from) {
                    std::mem::swap(&mut o.from, &mut o.to);
                }
                let safe = if one_way {
                    there || back
                } else {
                    there && back
                };
                let open = needs.is_empty() && !one_way;
                o.weight *= saves[&(o.from.min(o.to), o.from.max(o.to))]
                    * libm::sqrt(self.wanting(&needs).max(1.0))
                    * if one_way {
                        2.0
                    } else if open {
                        0.6
                    } else {
                        1.0
                    };
                safe
            });
            if self.build_one(all, Purpose::Shortcut, &mut rng).is_none() {
                break;
            }
        }
    }

    pub fn one_way(&self, t: Ref<Thing>) -> bool {
        self.content.things[t].tags.iter().any(|t| t.0 == "one-way")
    }

    /// Ways to ledges that nothing leads to yet, for what may lie there, and to larger ground that was left over: with
    /// everything in hand there may be one now. Gives those that can be got to.
    pub fn ledges(&mut self) -> Vec<u32> {
        /// How many of them something comes of.
        const OFTEN: f64 = 0.75;
        let have: Vec<Can> = self.keys.iter().map(|k| k.0).collect();
        let mut rng = self.rng.fork("ledges");
        let mut out = Vec::new();
        for z in 0..self.zones.len() as u32 {
            let large = self.size(z) >= LEDGE;
            if self.size(z) < 9 || large && self.stage[z as usize].is_some() {
                continue;
            }
            let seen = self.reach(&have);
            if !seen[z as usize] {
                if !large && !rng.chance(OFTEN) {
                    continue;
                }
                let mut all = self.options(&have, Purpose::Reward, |a, b| {
                    a == z && seen[b as usize] || b == z && seen[a as usize]
                });
                all.retain_mut(|o| {
                    if o.from == z {
                        std::mem::swap(&mut o.from, &mut o.to);
                    }
                    let c = &self.content.crossings[o.kind];
                    let needs = asks(self.content, &c.lay, o.bar);
                    o.weight *= if needs.is_empty() {
                        0.3
                    } else {
                        self.wanting(&needs)
                    };
                    let near = !matches!(c.over, Over::Apart(..) | Over::Sky);
                    (near || large) && !o.bar.is_some_and(|b| self.one_way(b))
                });
                if self.build_one(all, Purpose::Reward, &mut rng).is_none() {
                    continue;
                }
            }
            let seen = self.reach(&have);
            self.way_back(&have, &seen, &mut rng);
            if self.stage[z as usize].is_none() {
                self.stage[z as usize] = Some(self.stages.saturating_sub(1));
            }
            out.push(z);
        }
        out
    }

    /// Steps from the start to every tile, by the ways built, with these abilities.
    pub fn walk_from_start(&self, have: &[Can]) -> Vec<Vec<u32>> {
        self.walk_from(have, false)
    }

    /// The same; `all`: also on ground feet do not get to, in numbers of its own, far from all others.
    fn walk_from(&self, have: &[Can], all: bool) -> Vec<Vec<u32>> {
        /// More steps than any walk has.
        const APART: u32 = 60_000;
        let mut far: Vec<Vec<u32>> = self
            .fields
            .iter()
            .map(|f| vec![u32::MAX; f.area.tiles.len()])
            .collect();
        let mut jumps: BTreeMap<(usize, Point), Vec<(usize, Point)>> = BTreeMap::new();
        for w in &self.ends {
            if w.2.iter().all(|a| have.contains(a)) {
                jumps.entry(w.0).or_default().push(w.1);
                jumps.entry(w.1).or_default().push(w.0);
            }
        }
        for d in &self.delves {
            for (i, a) in d.sites.iter().enumerate() {
                for b in &d.sites[i + 1..] {
                    jumps
                        .entry((a.field, a.front))
                        .or_default()
                        .push((b.field, b.front));
                    jumps
                        .entry((b.field, b.front))
                        .or_default()
                        .push((a.field, a.front));
                }
            }
        }
        for w in self
            .ways
            .iter()
            .filter(|w| w.needs.iter().all(|a| have.contains(a)))
        {
            if let Some(Built {
                field,
                at,
                over: Some(over),
                ..
            }) = &w.built
            {
                jumps
                    .entry((*field, *at))
                    .or_default()
                    .push((*field, *over));
                jumps
                    .entry((*field, *over))
                    .or_default()
                    .push((*field, *at));
            }
        }
        for (k, a, b) in &self.joints {
            jumps.entry((*k, *a)).or_default().push((*k, *b));
            jumps.entry((*k, *b)).or_default().push((*k, *a));
        }
        for (_, n) in self
            .necks
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.shut.contains(&(*i as u32)))
        {
            let [a, b] = crate::field::ends(n);
            jumps.entry((n.field, a)).or_default().push((n.field, b));
            jumps.entry((n.field, b)).or_default().push((n.field, a));
        }
        let mut open = std::collections::VecDeque::from([(0usize, self.start)]);
        far[0][self.fields[0].area.index(self.start)] = 0;
        let mut rest = self.zones.iter().zip(1u32..).filter(|_| all);
        loop {
            while let Some((f, p)) = open.pop_front() {
                let field = &self.fields[f];
                let n = far[f][field.area.index(p)] + 1;
                let z = field.zone_at(p);
                let mut go = |g: usize, q: Point| {
                    let i = self.fields[g].area.index(q);
                    if far[g][i] == u32::MAX {
                        far[g][i] = n;
                        open.push_back((g, q));
                    }
                };
                for d in Dir8::CARDINAL {
                    let q = p.step(d);
                    if z != NONE && field.zone_at(q) == z {
                        go(f, q);
                    }
                }
                for (g, q) in jumps.get(&(f, p)).into_iter().flatten() {
                    go(*g, *q);
                }
            }
            let new = rest
                .by_ref()
                .find(|(z, _)| far[z.field][self.fields[z.field].area.index(z.heart)] == u32::MAX);
            let Some((z, i)) = new else { break };
            far[z.field][self.fields[z.field].area.index(z.heart)] = (i % 60_000) * APART;
            open.push_back((z.field, z.heart));
        }
        far
    }
}

pub fn fits(over: Over, g: &Gap) -> bool {
    match (over, g.over) {
        (Over::Wall(a, b), Between::Wall(t)) => (a..=b).contains(&t),
        (Over::Water(a, b), Between::Water) | (Over::Void(a, b), Between::Void) => {
            (a..=b).contains(&g.len)
        }
        (Over::Neck, Between::Neck(_)) => true,
        _ => false,
    }
}

/// Adds the ways over necks to the gaps, and the ways the land leaves open there: a neck nobody shuts is open.
pub fn neck_gaps(fields: &[Field], necks: &[Neck], gaps: &mut BTreeMap<(u32, u32), Vec<Gap>>) {
    for (i, n) in necks.iter().enumerate() {
        let [a, b] = ends(n);
        let f = &fields[n.field];
        let (y, z) = (f.zone_at(a), f.zone_at(b));
        if y == NONE || z == NONE || y == z {
            continue;
        }
        let dir = if a.x == b.x { Dir8::S } else { Dir8::E };
        gaps.entry((y.min(z), y.max(z))).or_default().push(Gap {
            a,
            b,
            dir,
            over: Between::Neck(i as u32),
            len: n.lane.len() as u8,
        });
    }
}

impl Plan<'_> {
    /// Whether a crossing is a place one goes through.
    pub fn through(&self, kind: Ref<Crossing>) -> bool {
        let lay = &self.content.crossings[kind].lay;
        lay.iter().any(|l| matches!(l, Lay::Through(_)))
    }
}
