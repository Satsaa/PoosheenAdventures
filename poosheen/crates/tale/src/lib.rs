//! Gives a finished world its time, its events, its people and their quests.
//!
//! [`Facts`] is what a tale needs to know of the world, in plain types. [`Tale::tell`] works out everybody and
//! everything they want. After that all is questions: [`Tale::now`] says what goes on at a time,
//! [`Tale::whereabouts`] where somebody is, [`Tale::says`] what they say. No answer depends on what was asked
//! before. What a player has done is a [`Story`], which the asker keeps.

// Small generated sentences alternate plain text and important values.
// Authored sentences get the same treatment from their template slots.
macro_rules! marked {
    ($head:expr, $($value:expr, $tail:expr),+ $(,)?) => {{
        let mut words = content::tale::Phrase::from($head);
        $(
            words.append(&content::tale::Phrase::important($value));
            words.push_str($tail);
        )+
        words
    }};
}

mod bind;
pub mod calendar;
mod dialogue;
pub mod facts;
mod guidance;
mod homes;
mod notes;
mod path;
pub mod people;
mod play;
mod posts;
pub mod prove;
pub mod quests;
pub mod real;
mod say;
pub mod sketch;
mod threads;
mod voices;
mod wet;
mod wild;
mod written;

pub use bind::{Bound, Claim, Frame};
pub use calendar::{Awaited, Calendar, Happening, Scope, Story, Time, day, hour};
pub use dialogue::Preview;
pub use facts::{Facts, Lies, Place, PlaceId, Post, Region, Spot, Way};
pub use path::Paths;
pub use people::{Person, PersonId, Stand, Stay, Whereabouts};
pub use play::Play;
pub use prove::Walk;
pub use quests::{Deed, Done, Ending, Held, Quest};
pub use say::Said;

use content::creature::{Breed, Variant};
use content::tale::{Change, Event, Trading};
use content::{Content, Mood, Ref, Role, Thing};
use core_::Rng;
use facts::{Asked, Harmless, Known, carries};
use people::{BACK, Moment};
use std::collections::BTreeMap;

pub struct Tale<'c> {
    pub content: &'c Content,
    pub facts: Facts,
    pub harmless: Harmless,
    pub calendar: Calendar,
    pub people: Vec<Person>,
    pub quests: Vec<Quest>,
    pets: Vec<notes::Pet>,
    pub(crate) hunts: Vec<(u16, Spot)>,
    voices: voices::Voices<'c>,
    /// Who lives where.
    towns: BTreeMap<PlaceId, Vec<PersonId>>,
}

/// What goes on at a moment.
#[derive(Clone, Debug, Default)]
pub struct Now {
    /// With how strongly it is felt, 0 to 1, as it comes and goes.
    pub on: Vec<(Happening, f32)>,
    /// What is about to come, and which of its signs can be seen.
    pub signs: Vec<(Happening, usize)>,
    /// What ended within the last day.
    pub over: Vec<Happening>,
}

impl Now {
    pub fn is_on(&self, e: Ref<Event>, felt: impl Fn(Scope) -> bool) -> bool {
        self.on.iter().any(|(h, _)| h.event == e && felt(h.scope))
    }
}

/// Something an event puts into the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub what: Shows,
    pub place: PlaceId,
    pub spot: Spot,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shows {
    Thing(Ref<Thing>),
    Creature(Ref<Breed>, Role, Option<Ref<Variant>>),
}

/// How a shop is changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub open: bool,
    pub prices: f32,
    /// Tags of what is sold out, and of what there is besides.
    pub without: Vec<String>,
    pub with: Vec<String>,
}

impl<'c> Tale<'c> {
    fn pet_of(&self, owner: PersonId) -> Option<&notes::Pet> {
        self.pets
            .binary_search_by_key(&owner, |pet| pet.owner)
            .ok()
            .map(|n| &self.pets[n])
    }

    /// Works out who lives in the world and what they ask for.
    pub fn tell(facts: Facts, content: &'c Content) -> Self {
        let harmless = Harmless::new(&facts, content, &Asked::new(content));
        let calendar = Calendar::new(&facts, content);
        let people = people::settle(&facts, &harmless.base, content);
        let mut tale = Self {
            content,
            facts,
            harmless,
            calendar,
            people,
            quests: Vec::new(),
            pets: Vec::new(),
            hunts: Vec::new(),
            voices: voices::Voices::default(),
            towns: BTreeMap::new(),
        };
        tale.towns = voices::towns(&tale);
        tale.ask_around();
        tale.voices = tale.deal();
        tale
    }

    pub const fn known(&self) -> &Known {
        &self.harmless.base
    }

    pub fn now(&self, t: Time, story: &Story) -> Now {
        let all = self
            .calendar
            .during(t - 24.0, t + 48.0, story, self.content);
        self.now_of(all, t)
    }

    /// The same, from what goes on from a day before to two days after.
    pub(crate) fn now_of(&self, all: impl IntoIterator<Item = Happening>, t: Time) -> Now {
        let mut out = Now::default();
        for h in all {
            let e = &self.content.events[h.event];
            if h.on(t) {
                let edge = (t - h.from).min(h.to - t) as f32;
                let strength = if e.fades > 0.0 {
                    (edge / e.fades).min(1.0)
                } else {
                    1.0
                };
                out.on.push((h, strength));
            } else if h.to <= t {
                if h.to > t - 24.0 {
                    out.over.push(h);
                }
            } else {
                // The sign nearest to it.
                let before = (h.from - t) as f32;
                let seen = e
                    .signs
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.before >= before);
                if let Some((i, _)) = seen.min_by(|a, b| a.1.before.total_cmp(&b.1.before)) {
                    out.signs.push((h, i));
                }
            }
        }
        out
    }

    /// What lies over the light at a place, for the renderer: moods and their strength.
    pub fn moods(&self, now: &Now, p: PlaceId) -> Vec<(Ref<Mood>, f32)> {
        let events = &self.content.events;
        let on = now.on.iter().filter(|(h, _)| self.felt(h.scope, p));
        let on = on.filter_map(|(h, s)| events[h.event].mood.map(|(m, by)| (m, by * s)));
        let signs = now.signs.iter().filter(|(h, _)| self.felt(h.scope, p));
        let signs = signs.filter_map(|(h, i)| events[h.event].signs[*i].mood);
        signs.chain(on).collect()
    }

    pub(crate) fn changes<'a>(
        &'a self,
        now: &'a Now,
    ) -> impl Iterator<Item = (&'a Happening, &'a Change)> {
        now.on.iter().flat_map(|(h, _)| {
            self.content.events[h.event]
                .changes
                .iter()
                .map(move |c| (h, c))
        })
    }

    /// Whether a way is there and not shut by what goes on. Its bar is another matter.
    pub fn open(&self, way: usize, now: &Now, story: &Story) -> bool {
        let w = &self.facts.ways[way];
        let mended = story.settled.iter().any(|(q, (_, end))| {
            let q = &self.quests[*q as usize];
            q.way(*end).any(|d| d.what == Done::Mend(way))
        });
        let here = |h: &Happening| self.felt(h.scope, w.from) || self.felt(h.scope, w.to);
        let asked = |f: &dyn Fn(&Change) -> Option<&str>| {
            self.changes(now)
                .any(|(h, c)| here(h) && f(c).is_some_and(|x| carries(self.content, &w.sorts, x)))
        };
        if w.latent {
            return mended
                || self.harmless.opens[way]
                    && asked(&|c| match c {
                        Change::Opens(w) => Some(&w.0),
                        _ => None,
                    });
        }
        !(self.harmless.shuts[way]
            && asked(&|c| match c {
                Change::Shuts(w) => Some(&w.0),
                _ => None,
            }))
    }

    /// Things and creatures that are there only because of what goes on.
    pub fn shown(&self, now: &Now) -> Vec<Shown> {
        let c = self.content;
        let mut out = Vec::new();
        // Quests take from the front, events from the back.
        let mut left: Vec<usize> = self.facts.places.iter().map(|p| p.free.len()).collect();
        for q in &self.quests {
            let stays = q.ends.iter().flat_map(|e| &e.stays);
            for h in q.held.iter().chain(stays) {
                let p = h.place;
                if let Stand::Free(i) = h.stand {
                    left[p as usize] = left[p as usize]
                        .min(self.facts.places[p as usize].free.len() - i as usize - 1);
                }
            }
            let ends = q.ends.iter().flat_map(|e| &e.deeds);
            for d in q.deeds.iter().chain(ends) {
                if let Done::Take(_, p, s) | Done::Beat(_, p, s) = d.what {
                    let free = &self.facts.places[p as usize].free;
                    let i = free.iter().position(|f| *f == s).unwrap_or(0);
                    left[p as usize] = left[p as usize].min(free.len() - i - 1);
                }
            }
        }
        for (n, (h, change)) in self.changes(now).enumerate() {
            let (many, alone, at) = match change {
                Change::Appear {
                    many, alone, at, ..
                } => (*many, *alone, at),
                Change::Shows { many, at, .. } => (*many, false, at),
                _ => continue,
            };
            let own = match h.scope {
                Scope::Place(p) => Some(p),
                _ => None,
            };
            let only = own
                .into_iter()
                .chain(0..self.facts.places.len() as u32)
                .filter(|_| alone)
                .find(|p| {
                    calendar::place_weight(at, &self.facts, c, *p) > 0.0
                        && left[*p as usize] > 0
                        && self.felt(h.scope, *p)
                });
            for p in 0..self.facts.places.len() as u32 {
                let place = &self.facts.places[p as usize];
                let fits = calendar::place_weight(at, &self.facts, c, p);
                if fits <= 0.0 || left[p as usize] == 0 || !self.felt(h.scope, p) {
                    continue;
                }
                let mut r = Rng::new(h.seed).nth(u64::from(p)).nth(n as u64);
                let come = if alone {
                    usize::from(only == Some(p))
                } else {
                    r.poisson(f64::from(many) * fits)
                };
                for _ in 0..come {
                    let what = match change {
                        Change::Appear {
                            breed,
                            rank,
                            variant,
                            ..
                        } => Shows::Creature(*breed, *rank, *variant),
                        Change::Shows { what, .. } => {
                            let all: Vec<_> = c
                                .things
                                .iter()
                                .filter(|x| x.2.tags.iter().any(|t| t.0 == what.0))
                                .map(|x| x.0)
                                .collect();
                            match r.pick(&all) {
                                Some(t) => Shows::Thing(*t),
                                None => continue,
                            }
                        }
                        _ => continue,
                    };
                    if left[p as usize] == 0 {
                        break;
                    }
                    left[p as usize] -= 1;
                    out.push(Shown {
                        what,
                        place: p,
                        spot: place.free[place.free.len() - 1 - taken(&out, p)],
                        seed: r.next_u64(),
                    });
                }
            }
        }
        out
    }

    /// How the creatures of a place are changed: how many times as many, and words to pick and grow them by.
    pub fn creatures<'a>(&'a self, now: &'a Now, p: PlaceId) -> (f32, Vec<&'a str>) {
        let mut out = (1.0, Vec::new());
        for (h, c) in self.changes(now) {
            if let Change::Creatures { many, words } = c
                && self.felt(h.scope, p)
            {
                out.0 *= many;
                out.1.extend(words.iter().map(String::as_str));
            }
        }
        out
    }

    /// How a shop fares. One that sells what is needed to get on never lacks it.
    pub fn shop(&self, now: &Now, p: PlaceId) -> Shop {
        let mut out = Shop {
            open: true,
            prices: 1.0,
            without: Vec::new(),
            with: Vec::new(),
        };
        let needed = |tag: Option<&str>| {
            self.facts
                .gifts
                .iter()
                .zip(&self.harmless.spares)
                .any(|(g, spare)| {
                    let graph::plan::Gift::Item(t) = g.what else {
                        return false;
                    };
                    let tagged = |w: &str| self.content.things[t].tags.iter().any(|x| x.0 == w);
                    g.sold && g.at == p && !spare && tag.is_none_or(tagged)
                })
        };
        for (h, c) in self.changes(now) {
            let Change::Shops { at, how } = c else {
                continue;
            };
            if !self.felt(h.scope, p) || at.weigh(|w| self.facts.suits(self.content, p, w)) <= 0.0 {
                continue;
            }
            match how {
                Trading::Closed => out.open &= needed(None),
                Trading::Without(w) if !needed(Some(&w.0)) => out.without.push(w.0.clone()),
                Trading::Without(_) => {}
                Trading::With(w) => out.with.push(w.0.clone()),
                Trading::Prices(f) => out.prices *= f,
            }
        }
        out
    }

    /// Where somebody is. For many at once, make one [`Moment`] and ask that.
    pub fn whereabouts(&self, p: PersonId, t: Time, story: &Story) -> Whereabouts {
        let on = self.around(t, story);
        self.moment(&on, story).whereabouts(p, t)
    }

    /// What goes on close enough to a time to matter for where people are.
    pub fn around(&self, t: Time, story: &Story) -> Vec<Happening> {
        self.calendar
            .during(t - BACK - 1.0, t + 1.0, story, self.content)
    }

    pub fn moment<'a>(&'a self, on: &'a [Happening], story: &'a Story) -> Moment<'a> {
        Moment {
            facts: &self.facts,
            content: self.content,
            people: &self.people,
            quests: &self.quests,
            story,
            on,
        }
    }

    /// Notes down that a quest was taken on. What it waits for will not be long.
    pub fn accept(&self, quest: u32, t: Time, story: &mut Story) {
        story
            .awaited
            .extend(self.awaits(&self.quests[quest as usize], quest, t));
    }

    pub(crate) fn awaits(&self, q: &Quest, quest: u32, t: Time) -> Vec<Awaited> {
        let mut out: Vec<Awaited> = Vec::new();
        for d in q.deeds.iter().chain(q.ends.iter().flat_map(|e| &e.deeds)) {
            let Some(event) = d.during else { continue };
            let place = match d.what {
                Done::Take(_, p, _) | Done::Go(p) | Done::Beat(_, p, _) | Done::Lead(_, p) => p,
                Done::Mend(w) => self.facts.ways[w].from,
                Done::Talk(p) | Done::Give(_, p, _) | Done::Pay(p, _) | Done::Buy(_, p, _) => {
                    self.people[p as usize].home
                }
            };
            if !out.iter().any(|a| a.event == event && a.place == place) {
                out.push(Awaited {
                    quest,
                    event,
                    place,
                    from: t,
                    to: None,
                });
            }
        }
        out
    }

    /// Notes down that a quest was settled by one of its ends.
    pub fn settle(&self, quest: u32, end: usize, t: Time, story: &mut Story) {
        story.settled.insert(quest, (t, end));
        for a in &mut story.awaited {
            if a.quest == quest && a.to.is_none() {
                a.to = Some(t);
            }
        }
        let shape = &self.content.quests[self.quests[quest as usize].shape];
        for w in &shape.ends[end].leaves {
            story.since.entry(w.0.clone()).or_insert(t);
        }
    }
}

fn taken(out: &[Shown], p: PlaceId) -> usize {
    out.iter().filter(|s| s.place == p).count()
}
