//! What goes on when. Every question is answered from the seed for just that time: nothing is stepped through.
//!
//! Each event draws for itself, for each day and each place it can be at. It may give way to events that come
//! before it in [`order`], and may be brought about by them. Those never depend on it, so looking back always
//! ends after a few days.

use crate::facts::{Facts, PlaceId, carries};
use content::tale::{At, Event, Follows, Phase, Season, Suits, WEEK, When, order};
use content::{Content, Ref};
use core_::Rng;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Hours since the first midnight.
pub type Time = f64;

pub const fn day(t: Time) -> u32 {
    (t / 24.0) as u32
}

pub fn hour(t: Time) -> f32 {
    (t - f64::from(day(t)) * 24.0) as f32
}

/// Whether an hour lies between two, round midnight if need be.
pub fn between(hour: f32, (from, to): (f32, f32)) -> bool {
    if from <= to {
        (from..to).contains(&hour)
    } else {
        hour >= from || hour < to
    }
}

/// What has come to pass, and when. This is all of a played game that the tale needs to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Story {
    /// Words left behind by quests.
    pub since: BTreeMap<String, Time>,
    /// Quests settled: when, and by which end.
    pub settled: BTreeMap<u32, (Time, usize)>,
    /// Events that somebody waits for.
    pub awaited: Vec<Awaited>,
}

/// While a quest waits for an event, that event is likelier where the quest needs it: a promise made to a
/// player is kept within days, however rare the thing is otherwise. What has been is not changed by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Awaited {
    pub quest: u32,
    pub event: Ref<Event>,
    pub place: PlaceId,
    pub from: Time,
    /// Once the quest is settled.
    pub to: Option<Time>,
}

/// The least chance, on each day that suits, of an event somebody waits for.
const AWAITED: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    World,
    Region(u32),
    Place(PlaceId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Happening {
    pub event: Ref<Event>,
    pub scope: Scope,
    pub from: Time,
    pub to: Time,
    /// For what is drawn about it.
    pub seed: u64,
}

impl Happening {
    pub fn on(&self, t: Time) -> bool {
        (self.from..self.to).contains(&t)
    }
}

type Drawn = Rc<Vec<Happening>>;

/// Answers of one question, so that nothing is drawn twice.
type Memo = RefCell<BTreeMap<(usize, u32), Drawn>>;

pub struct Calendar {
    /// See [`order`].
    order: Vec<Ref<Event>>,
    /// By event as in `order`: where it can be, and its chance there.
    scopes: Vec<Vec<(Scope, f64)>>,
    /// By event: those that bring it about.
    causes: Vec<Vec<(usize, Follows)>>,
    /// By event: those it gives way to.
    yields: Vec<Vec<usize>>,
    /// The region of each place.
    regions: Vec<u32>,
    /// By event: its chance a day where nothing speaks for or against it.
    usual: Vec<f64>,
    seed: Rng,
}

/// Whole days that this many hours reach into.
fn days(hours: f32) -> u32 {
    libm::ceilf(hours / 24.0).max(0.0) as u32
}

impl Calendar {
    /// # Panics
    /// If an event brings itself about, which reading the content rules out.
    pub fn new(facts: &Facts, content: &Content) -> Self {
        let all = &content.events;
        let order = order(all).expect("checked while reading");
        let rank = |r: Ref<Event>| order.iter().position(|o| *o == r).unwrap_or(0);
        let scopes = order.iter().map(|r| places(&all[*r], facts, content));
        let causes = order.iter().map(|r| {
            let own = all[*r].follows.iter().map(|f| (rank(f.event), f.clone()));
            let others = all.iter().flat_map(|(o, _, e)| {
                let calls = e.calls.iter().filter(|c| c.event == *r);
                calls.map(move |c| (rank(o), c.clone()))
            });
            own.chain(others).collect()
        });
        let clash = |a: &Event, b: &Event| {
            let shuns = |a: &Event, b: &Event| {
                a.never_with
                    .iter()
                    .any(|w| b.tags.iter().any(|t| t.0 == w.0))
            };
            shuns(a, b) || shuns(b, a)
        };
        let yields = order.iter().enumerate().map(|(i, r)| {
            (0..i)
                .filter(|j| clash(&all[*r], &all[order[*j]]))
                .collect()
        });
        Self {
            usual: order.iter().map(|r| facts.chance(&all[*r])).collect(),
            scopes: scopes.collect(),
            causes: causes.collect(),
            yields: yields.collect(),
            order: order.clone(),
            regions: facts.places.iter().map(|p| p.region).collect(),
            seed: Rng::new(facts.seed).fork("calendar"),
        }
    }

    fn touch(&self, a: Scope, b: Scope) -> bool {
        match (a, b) {
            (Scope::World, _) | (_, Scope::World) => true,
            (Scope::Region(a), Scope::Region(b)) | (Scope::Place(a), Scope::Place(b)) => a == b,
            (Scope::Region(r), Scope::Place(p)) | (Scope::Place(p), Scope::Region(r)) => {
                self.regions[p as usize] == r
            }
        }
    }

    /// Whether there is anywhere it could be.
    pub fn may_be(&self, event: Ref<Event>) -> bool {
        let k = self.order.iter().position(|o| *o == event);
        k.is_some_and(|k| !self.scopes[k].is_empty())
    }

    /// Whether it is felt at a place.
    pub fn covers(&self, scope: Scope, facts: &Facts, p: PlaceId) -> bool {
        match scope {
            // A market on the square is there for the whole town.
            Scope::Place(at) => at == p || facts.top(at) == facts.top(p),
            _ => self.touch(scope, Scope::Place(p)),
        }
    }

    /// Whether an event that never comes by itself may come of this one, over however many others.
    fn brings(&self, k: usize, event: Ref<Event>, c: &Content) -> bool {
        // Causes come earlier in the order, so this ends.
        let Some(e) = self.order.iter().position(|o| *o == event) else {
            return false;
        };
        c.events[event].chance == 0.0
            && self.causes[e]
                .iter()
                .any(|(j, _)| *j == k || self.brings(k, self.order[*j], c))
    }

    /// Those of the event that begin with this day's draw, before any gives way.
    fn wanted(&self, k: usize, d: u32, story: &Story, c: &Content, memo: &Memo) -> Vec<Happening> {
        let e = &c.events[self.order[k]];
        let own = self.seed.fork(c.events.name(self.order[k]));
        // From the day after it was asked for, so that nothing changes behind anybody's back.
        let start = f64::from(d) * 24.0;
        let waits = |scope: Scope| {
            story.awaited.iter().any(|a| {
                let own = a.event == self.order[k];
                (own || self.brings(k, a.event, c))
                    && a.from < start
                    && a.to.is_none_or(|t| t > start)
                    && self.touch(scope, Scope::Place(a.place))
            })
        };
        let likely = |scope: Scope, chance: f64| {
            if waits(scope) {
                chance.max(AWAITED)
            } else {
                chance
            }
        };
        let mut out = Vec::new();
        let mut add = |scope: Scope, r: &mut Rng, chance: f64, from: &dyn Fn(&mut Rng) -> Time| {
            if !r.chance(chance) {
                return;
            }
            let from = from(r);
            let to = from + r.range(f64::from(e.lasts.0), f64::from(e.lasts.1));
            if from >= 0.0 && suits(e, day(from), from, story) {
                out.push(Happening {
                    event: self.order[k],
                    scope,
                    from,
                    to,
                    seed: r.next_u64(),
                });
            }
        };
        if e.chance > 0.0 && might(e, d, story) {
            let today = own.nth(u64::from(d));
            for (scope, chance) in &self.scopes[k] {
                let mut r = today.nth(number(*scope));
                add(*scope, &mut r, likely(*scope, *chance), &|r| {
                    let start = r.range(f64::from(e.starts.0), f64::from(e.starts.1));
                    f64::from(d) * 24.0 + start
                });
            }
        }
        for (n, (cause, f)) in self.causes[k].iter().enumerate() {
            let before = &c.events[self.order[*cause]];
            let back = days(before.starts.1 + before.lasts.1 + f.after.1) + 2;
            for from in d.saturating_sub(back)..=d {
                for h in self.begin(*cause, from, story, c, memo).iter() {
                    for (scope, chance) in &self.scopes[k] {
                        let here = match (h.scope, *scope) {
                            (Scope::World, _) => true,
                            (a, b) => self.touch(a, b),
                        };
                        let mut r = Rng::new(h.seed).fork("then").nth(n as u64);
                        let mut r2 = r.nth(number(*scope)).nth(u64::from(self.order[k].index));
                        let after = r.range(f64::from(f.after.0), f64::from(f.after.1));
                        let mut at = (h.to + after).max(h.from);
                        let (first, last) = e.starts;
                        if e.chance == 0.0 && last - first < 24.0 && !between(hour(at), e.starts) {
                            // It has hours of its own, and waits for them.
                            at += f64::from((first - hour(at)).rem_euclid(24.0))
                                + r.range(0.0, f64::from(last - first));
                        }
                        if here && day(at) == d {
                            // How well it goes with the place still counts.
                            let fits = if e.chance > 0.0 {
                                chance / self.usual[k]
                            } else {
                                *chance
                            };
                            let chance = likely(*scope, f64::from(f.chance) * fits);
                            add(*scope, &mut r2, chance, &|_| at);
                        }
                    }
                }
            }
        }
        out
    }

    /// Those that begin with this day's draw.
    fn begin(&self, k: usize, d: u32, story: &Story, c: &Content, memo: &Memo) -> Drawn {
        if let Some(found) = memo.borrow().get(&(k, d)) {
            return found.clone();
        }
        let mut out = self.wanted(k, d, story, c, memo);
        out.retain(|h| {
            !self.yields[k]
                .iter()
                .any(|o| self.meets(h, *o, story, c, memo))
        });
        let out = Rc::new(out);
        memo.borrow_mut().insert((k, d), out.clone());
        out
    }

    fn meets(&self, h: &Happening, o: usize, story: &Story, c: &Content, memo: &Memo) -> bool {
        let (from, to) = self.window(o, h.from, h.to, c);
        (from..=to).any(|d| {
            let met = self.begin(o, d, story, c, memo);
            let clash =
                |x: &Happening| x.from < h.to && h.from < x.to && self.touch(x.scope, h.scope);
            met.iter().any(clash)
        })
    }

    /// The days on which one must have been drawn to go on in this time.
    fn window(&self, k: usize, from: Time, to: Time, c: &Content) -> (u32, u32) {
        let e = &c.events[self.order[k]];
        let back = days(e.starts.1.max(24.0) + e.lasts.1);
        (day(from.max(0.0)).saturating_sub(back), day(to.max(0.0)))
    }

    /// Everything that goes on at some time between two, by when it begins.
    pub fn during(&self, from: Time, to: Time, story: &Story, content: &Content) -> Vec<Happening> {
        let memo = Memo::default();
        let mut out = Vec::new();
        for k in 0..self.order.len() {
            let (a, b) = self.window(k, from, to, content);
            for d in a..=b {
                let all = self.begin(k, d, story, content, &memo);
                out.extend(all.iter().filter(|h| h.from < to && h.to > from).cloned());
            }
        }
        out.sort_by(|a, b| {
            a.from
                .total_cmp(&b.from)
                .then(a.event.cmp(&b.event))
                .then(a.scope.cmp(&b.scope))
        });
        out
    }

    /// When an event is next felt at a place, from a time on, looking this many days ahead. One that goes on
    /// already counts.
    pub fn next(
        &self,
        event: Ref<Event>,
        at: PlaceId,
        from: Time,
        ahead: u32,
        facts: &Facts,
        story: &Story,
        content: &Content,
    ) -> Option<Happening> {
        let k = self.order.iter().position(|o| *o == event)?;
        let felt = |s: Scope| self.covers(s, facts, at);
        if !self.scopes[k].iter().any(|(s, _)| felt(*s)) {
            return None;
        }
        let memo = Memo::default();
        let (first, _) = self.window(k, from, from, content);
        let mut best: Option<Happening> = None;
        for d in first..=day(from) + ahead {
            // One drawn later can still begin sooner, but not before its own day.
            if best.as_ref().is_some_and(|b| b.from <= f64::from(d) * 24.0) {
                break;
            }
            for h in self.begin(k, d, story, content, &memo).iter() {
                let sooner = best.as_ref().is_none_or(|b| h.from < b.from);
                if h.to > from && felt(h.scope) && sooner {
                    best = Some(h.clone());
                }
            }
        }
        best
    }

    /// Chances the event had in these days, how many were drawn, and how many of those gave way. For tests.
    pub fn tally(&self, event: Ref<Event>, days: u32, content: &Content) -> (f64, usize, usize) {
        let Some(k) = self.order.iter().position(|o| *o == event) else {
            return (0.0, 0, 0);
        };
        let (story, memo) = (Story::default(), Memo::default());
        let e = &content.events[event];
        let sum: f64 = self.scopes[k].iter().map(|(_, c)| c).sum();
        let (mut mean, mut drawn, mut came) = (0.0, 0, 0);
        for d in 0..days {
            if e.chance > 0.0 && might(e, d, &story) {
                mean += sum;
            }
            drawn += self.wanted(k, d, &story, content, &memo).len();
            came += self.begin(k, d, &story, content, &memo).len();
        }
        (mean, drawn, drawn - came)
    }
}

fn number(s: Scope) -> u64 {
    match s {
        Scope::World => 0,
        Scope::Region(r) => 1 << 32 | u64::from(r),
        Scope::Place(p) => 2 << 32 | u64::from(p),
    }
}

/// Whether the day suits. `at` is when it would begin, for what must have come to pass by then.
fn suits(e: &Event, d: u32, at: Time, story: &Story) -> bool {
    suits_day(&e.when, d, at, story)
}

/// Whether some moment of the day may suit.
fn might(e: &Event, d: u32, story: &Story) -> bool {
    let day = f64::from(d) * 24.0;
    suits_day(&e.when, d, day, story) || suits_day(&e.when, d, day + 48.0, story)
}

pub fn suits_day(when: &[When], d: u32, at: Time, story: &Story) -> bool {
    when.iter().all(|w| match w {
        When::Moon(p) => p.contains(&Phase::of(d)),
        When::Season(s) => s.contains(&Season::of(d)),
        When::Week(w) => w.contains(&(d % WEEK)),
        When::Days(a, b) => (*a..=*b).contains(&(d % content::tale::SEASON)),
        When::After(n) => d >= *n,
        When::Until(w) => story.since.get(&w.0).is_none_or(|t| *t > at),
        When::Since(w) => story.since.get(&w.0).is_some_and(|t| *t <= at),
    })
}

fn places(e: &Event, facts: &Facts, content: &Content) -> Vec<(Scope, f64)> {
    // A likely place cannot be more than certain.
    let chance = |w: f64| {
        let own = if e.chance > 0.0 { facts.chance(e) } else { 1.0 };
        (w * own).min(1.0)
    };
    match &e.at {
        At::World => vec![(Scope::World, chance(1.0))],
        At::Regions(s) => (0..facts.regions.len() as u32)
            .map(|r| {
                (
                    Scope::Region(r),
                    chance(s.weigh(|w| facts.region_has(r, w))),
                )
            })
            .filter(|(_, c)| *c > 0.0)
            .collect(),
        At::Places(s) => (0..facts.places.len() as u32)
            .map(|p| (Scope::Place(p), chance(place_weight(s, facts, content, p))))
            .filter(|(_, c)| *c > 0.0)
            .collect(),
    }
}

/// What a place must be is said of the place itself; what it must not be and what is liked, of its region too.
pub fn place_weight(s: &Suits, facts: &Facts, content: &Content, p: PlaceId) -> f64 {
    let own = |w: &str| carries(content, &facts.places[p as usize].sorts, w);
    if !s.any.is_empty() && !s.any.iter().any(|w| own(&w.0)) {
        return 0.0;
    }
    s.weigh(|w| facts.suits(content, p, w))
}
