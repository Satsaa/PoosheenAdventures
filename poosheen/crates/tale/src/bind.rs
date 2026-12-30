//! Finding people, places and things of the world that fit what a file asks for, and telling of them by name.

use crate::Tale;
use crate::calendar::{Awaited, Scope, Story, Time, place_weight};
use crate::facts::{PlaceId, carries};
use crate::people::{PersonId, relation};
use content::creature::Breed;
use content::tale::{Event, Find, Kin, Spot, Suits, Text, Who};
use content::{Ref, Thing};
use core_::Rng;
use graph::plan::{Bar, Gift};

/// What a name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Person(PersonId),
    Place(PlaceId),
    Thing(Ref<Thing>),
    Event(Ref<Event>),
    Foe(Ref<Breed>),
    /// Of [`Facts::ways`](crate::Facts::ways).
    Way(usize),
    Hurdle(usize),
}

/// The names a text can speak of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame(pub Vec<(String, Bound)>);

impl Frame {
    pub fn get(&self, name: &str) -> Option<Bound> {
        self.0.iter().find(|n| n.0 == name).map(|n| n.1)
    }
    pub fn person(&self, name: &str) -> Option<PersonId> {
        match self.get(name) {
            Some(Bound::Person(p)) => Some(p),
            _ => None,
        }
    }
    pub fn place(&self, name: &str) -> Option<PlaceId> {
        match self.get(name) {
            Some(Bound::Place(p)) => Some(p),
            _ => None,
        }
    }
    pub fn thing(&self, name: &str) -> Option<Ref<Thing>> {
        match self.get(name) {
            Some(Bound::Thing(t)) => Some(t),
            _ => None,
        }
    }
    pub fn event(&self, name: &str) -> Option<Ref<Event>> {
        match self.get(name) {
            Some(Bound::Event(e)) => Some(e),
            _ => None,
        }
    }
    fn holds(&self, b: Bound) -> bool {
        self.0.iter().any(|n| n.1 == b)
    }
}

/// Something true that was said, so that it can be checked against the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Claim {
    /// The second lies in this direction from the first. None: right here.
    Toward(PlaceId, PlaceId, Option<&'static str>),
    /// The world has this thing there.
    Lies(Ref<Thing>, PlaceId),
    /// It comes to this place in this many days, counted in midnights.
    Comes(Ref<Event>, PlaceId, Time, u32),
    /// The second is this to the first.
    Kin(PersonId, Kin, PersonId),
    /// This way asks for something.
    Barred(usize),
}

/// What quests have laid their hands on already.
#[derive(Clone, Debug, Default)]
pub struct Used {
    pub people: Vec<PersonId>,
    /// By place, how many of its free tiles are taken.
    pub free: Vec<u16>,
    pub things: Vec<Ref<Thing>>,
    pub ways: Vec<usize>,
    /// Words that were said. Nothing is told twice in one world.
    pub said: Vec<Text>,
    /// Somebody speaks at this time and place, after what has come to pass: only events that come there soon are worth
    /// a word.
    pub soon: Option<(Time, PlaceId, Story)>,
}

/// Days ahead that people can tell.
const TELLS: f64 = 9.0;

/// Days looked ahead for an event a quest needs.
pub const AHEAD: u32 = 2 * content::tale::YEAR;

impl Tale<'_> {
    /// Whether the event comes to this place when somebody waits for it.
    pub(crate) fn comes(&self, e: Ref<Event>, p: PlaceId) -> bool {
        let story = Story {
            awaited: vec![Awaited {
                quest: 0,
                event: e,
                place: p,
                from: 0.0,
                to: None,
            }],
            ..Story::default()
        };
        self.calendar
            .next(e, p, 0.0, AHEAD, &self.facts, &story, self.content)
            .is_some()
    }

    fn person_weight(&self, w: &Who, suits: &Suits, f: &Frame, used: &Used, p: PersonId) -> f64 {
        let me = &self.people[p as usize];
        if used.people.contains(&p) || f.holds(Bound::Person(p)) || !self.known().reached(me.home) {
            return 0.0;
        }
        let town = |n: &String| {
            f.person(n)
                .map(|o| self.facts.top(self.people[o as usize].home))
        };
        let own = self.facts.top(me.home);
        if w.town.as_ref().is_some_and(|n| town(n) != Some(own))
            || w.elsewhere.as_ref().is_some_and(|n| town(n) == Some(own))
        {
            return 0.0;
        }
        if w.single
            && me
                .kin
                .iter()
                .any(|k| matches!(k.0, Kin::Partner | Kin::Sweetheart))
        {
            return 0.0;
        }
        if let Some((kin, n)) = &w.kin {
            let other = f.person(n).map(|o| &self.people[o as usize]);
            if !other.is_some_and(|o| o.kin.contains(&(*kin, p))) {
                return 0.0;
            }
        }
        if let Some(o) = w.stranger.as_ref().and_then(|n| f.person(n)) {
            let other = &self.people[o as usize];
            if other.home == me.home || other.kin.iter().any(|k| k.1 == p) {
                return 0.0;
            }
        }
        if let Some(t) = w.sells.as_ref().and_then(|n| f.thing(n))
            && !me.sells(self.content, &self.content.things[t])
        {
            return 0.0;
        }
        let near = f.0.iter().find_map(|(_, b)| match b {
            Bound::Person(o) => Some(self.people[*o as usize].home),
            _ => None,
        });
        suits.weigh(|w| me.has(self.content, w))
            * w.local.weigh(|tag| self.facts.local(me.home, tag))
            * near.map_or(1.0, |n| self.near(n, me.home))
    }

    /// Closer is likelier, and so is what can be got to as early.
    fn near(&self, a: PlaceId, b: PlaceId) -> f64 {
        let late = |p: PlaceId| f64::from(self.known().round[p as usize].unwrap_or(0));
        let gap = (late(b) - late(a)).max(0.0);
        libm::exp(-self.facts.apart(a, b) / 120.0) * libm::pow(0.6, gap) + 1e-9
    }

    fn place_fits(&self, s: &Spot, suits: &Suits, f: &Frame, p: PlaceId) -> f64 {
        let place = &self.facts.places[p as usize];
        if !self.known().reached(p) || f.holds(Bound::Place(p)) {
            return 0.0;
        }
        let person = |n: &Option<String>| n.as_ref().and_then(|n| f.person(n));
        if let Some(o) = person(&s.work) {
            return if self.people[o as usize].work == Some(p) {
                1.0
            } else {
                0.0
            };
        }
        if let Some(o) = person(&s.home) {
            return if self.people[o as usize].home == p {
                1.0
            } else {
                0.0
            };
        }
        if let Some(o) = person(&s.town) {
            if self.facts.top(self.people[o as usize].home) != self.facts.top(p) {
                return 0.0;
            }
        } else if place.within.is_some() && place.beds > 0 {
            // Nobody sends one to a stranger's home for nothing.
            return 0.0;
        }
        let from = s
            .near
            .as_ref()
            .and_then(|n| f.get(n))
            .or_else(|| f.0.first().map(|x| x.1));
        let near = match from {
            Some(Bound::Person(o)) => self.near(self.people[o as usize].home, p),
            Some(Bound::Place(o)) => self.near(o, p),
            _ => 1.0,
        };
        near * place_weight(suits, &self.facts, self.content, p)
    }

    fn way_fits(&self, s: &Spot, suits: &Suits, f: &Frame, i: usize) -> f64 {
        let w = &self.facts.ways[i];
        let known = self.known();
        if !known.reached(w.from) || !known.reached(w.to) {
            return 0.0;
        }
        let from = s
            .near
            .as_ref()
            .and_then(|n| f.get(n))
            .or_else(|| f.0.first().map(|x| x.1));
        let near = match from {
            Some(Bound::Person(o)) => self.near(self.people[o as usize].home, w.from),
            Some(Bound::Place(o)) => self.near(o, w.from),
            _ => 1.0,
        };
        near * suits.weigh(|x| carries(self.content, &w.sorts, x))
    }

    /// Everything that goes by this name here, and how well.
    pub(crate) fn candidates(&self, find: &Find, f: &Frame, used: &Used) -> Vec<(Bound, f64)> {
        let c = self.content;
        let mut out: Vec<(Bound, f64)> = match find {
            Find::Person(_, w) => {
                let suits = w.suits();
                (0..self.people.len() as u32)
                    .map(|p| (Bound::Person(p), self.person_weight(w, &suits, f, used, p)))
                    .collect()
            }
            Find::Place(_, s) => {
                let suits = s.suits();
                (0..self.facts.places.len() as u32)
                    .map(|p| (Bound::Place(p), self.place_fits(s, &suits, f, p)))
                    .collect()
            }
            Find::Thing(_, w) => {
                let suits = w.suits();
                let there = w.lies.as_ref().and_then(|n| f.place(n));
                let lies = |t: Ref<Thing>| {
                    let at = |p| {
                        self.facts
                            .gifts
                            .iter()
                            .any(|g| g.what == Gift::Item(t) && g.at == p)
                    };
                    w.lies.is_none() || there.is_some_and(at)
                };
                c.things
                    .iter()
                    .filter(|(t, _, x)| x.item.is_some() && lies(*t))
                    .map(|(t, _, x)| {
                        let again = used.things.iter().filter(|o| **o == t).count() as f64;
                        let fresh = if w.lies.is_some() {
                            1.0
                        } else {
                            libm::pow(0.15, again)
                        };
                        let fits = suits.weigh(|w| x.tags.iter().any(|t| t.0 == w));
                        (Bound::Thing(t), fits * fresh)
                    })
                    .collect()
            }
            Find::Event(_, s) => c
                .events
                .iter()
                .map(|(e, _, x)| {
                    (
                        Bound::Event(e),
                        s.weigh(|w| x.tags.iter().any(|t| t.0 == w)),
                    )
                })
                .collect(),
            Find::Foe(_, s) => c
                .breeds
                .iter()
                .map(|(b, _, x)| (Bound::Foe(b), s.weigh(|w| x.tags.iter().any(|t| t.0 == w))))
                .collect(),
            Find::Way(_, s) => {
                let suits = s.suits();
                let free = |i: &usize| {
                    let w = &self.facts.ways[*i];
                    w.latent && !w.quiet && self.harmless.opens[*i] && !used.ways.contains(i)
                };
                (0..self.facts.ways.len())
                    .filter(free)
                    .map(|i| (Bound::Way(i), self.way_fits(s, &suits, f, i)))
                    .collect()
            }
            Find::Hurdle(_, s) => {
                let suits = s.suits();
                let barred = |i: &usize| {
                    let w = &self.facts.ways[*i];
                    !w.latent && !w.secret && !w.quiet && w.bar != Bar::Open
                };
                (0..self.facts.ways.len())
                    .filter(barred)
                    .map(|i| (Bound::Hurdle(i), self.way_fits(s, &suits, f, i)))
                    .collect()
            }
        };
        out.retain(|(b, w)| *w > 0.0 && !f.holds(*b));
        out
    }

    /// Checks too dear to make for every candidate.
    fn stands_up(
        &self,
        find: &Find,
        b: Bound,
        f: &Frame,
        soon: Option<&(Time, PlaceId, Story)>,
    ) -> bool {
        match (find, b) {
            (Find::Event(..), Bound::Event(e)) => soon.is_none_or(|(now, here, story)| {
                let next = self
                    .calendar
                    .next(e, *here, *now, 10, &self.facts, story, self.content);
                next.is_some_and(|h| h.from > *now && h.from < *now + TELLS * 24.0)
            }),
            (Find::Place(_, s), Bound::Place(p)) => {
                let under = s.under.as_ref().and_then(|n| f.event(n));
                under.is_none_or(|e| self.comes(e, p))
            }
            _ => true,
        }
    }

    /// Gives names to things that fit, all of them together, and lets `done` say whether they will do.
    /// Likely ones are looked at first, and what does not lead on is left for the next.
    pub(crate) fn bind<T>(
        &self,
        finds: &[Find],
        frame: &mut Frame,
        used: &Used,
        rng: &Rng,
        budget: &mut u32,
        done: &mut dyn FnMut(&Frame) -> Option<T>,
    ) -> Option<T> {
        let Some((find, rest)) = finds.split_first() else {
            return done(frame);
        };
        let name = match find {
            Find::Person(n, _) | Find::Place(n, _) | Find::Thing(n, _) | Find::Event(n, _) => n,
            Find::Foe(n, _) | Find::Way(n, _) | Find::Hurdle(n, _) => n,
        };
        let mut r = rng.fork(name);
        let mut all: Vec<(f64, Bound)> = self
            .candidates(find, frame, used)
            .into_iter()
            // Sorted by this, each comes first as often as its weight says.
            .map(|(b, w)| (libm::log(1.0 - r.unit()) / w, b))
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (i, (_, b)) in all.into_iter().take(12).enumerate() {
            if *budget == 0 {
                return None;
            }
            *budget -= 1;
            if !self.stands_up(find, b, frame, used.soon.as_ref()) {
                continue;
            }
            frame.0.push((name.clone(), b));
            let got = self.bind(rest, frame, used, &rng.nth(i as u64), budget, done);
            if got.is_some() {
                return got;
            }
            frame.0.pop();
        }
        None
    }

    // Telling.

    /// The words of a text, as somebody at `here` says them at a time. What it claims is added to `claims`.
    pub fn fill(
        &self,
        t: &Text,
        f: &Frame,
        here: PlaceId,
        (now, story): (Time, &Story),
        claims: &mut Vec<Claim>,
    ) -> String {
        t.fill(|name, field| match f.get(name) {
            Some(b) => self.word(f, b, field, here, (now, story), claims),
            None => format!("<{name}>"),
        })
    }

    pub(crate) fn phrase(
        &self,
        t: &Text,
        f: &Frame,
        here: PlaceId,
        now: (Time, &Story),
        claims: &mut Vec<Claim>,
    ) -> content::tale::Phrase {
        t.phrase(|name, field| match f.get(name) {
            Some(b) => self.word(f, b, field, here, now, claims),
            None => format!("<{name}>"),
        })
    }

    fn way_to(&self, here: PlaceId, p: PlaceId, claims: &mut Vec<Claim>) -> String {
        let d = self.direction(here, p);
        claims.push(Claim::Toward(here, p, d));
        d.map_or_else(|| "right here".into(), |d| format!("{d} of here"))
    }

    /// None within the same town, or for what lies in the same spot.
    pub(crate) fn direction(&self, a: PlaceId, b: PlaceId) -> Option<&'static str> {
        let same = self.facts.top(a) == self.facts.top(b);
        let (a, b) = (
            self.facts.places[a as usize].at,
            self.facts.places[b as usize].at,
        );
        if same || a == b {
            return None;
        }
        let (x, y) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        let eighth = libm::round(libm::atan2(x, -y) / std::f64::consts::FRAC_PI_4) as i32;
        let words = [
            "north",
            "north-east",
            "east",
            "south-east",
            "south",
            "south-west",
            "west",
            "north-west",
        ];
        Some(words[eighth.rem_euclid(8) as usize])
    }

    fn word(
        &self,
        frame: &Frame,
        b: Bound,
        field: &str,
        here: PlaceId,
        (now, story): (Time, &Story),
        claims: &mut Vec<Claim>,
    ) -> String {
        let c = self.content;
        let place = |p: PlaceId| self.facts.name(c, p).to_owned();
        match b {
            Bound::Person(p) => {
                let me = &self.people[p as usize];
                let by = |s: [&str; 3]| s[me.pronoun as usize].to_owned();
                match field {
                    "" => me.given.clone(),
                    "full" => me.full(),
                    "family" => me.family.clone(),
                    "relation" => frame
                        .person("me")
                        .and_then(|speaker| {
                            self.people[speaker as usize].kin.iter().find(|k| k.1 == p)
                        })
                        .map_or_else(|| me.given.clone(), |&(k, _)| relation(k, me).to_owned()),
                    "they" => by(["she", "he", "they"]),
                    "them" => by(["her", "him", "them"]),
                    "their" => by(["her", "his", "their"]),
                    "are" => by(["is", "is", "are"]),
                    "have" => by(["has", "has", "have"]),
                    "s" => by(["s", "s", ""]),
                    "trade" => self.calling(p),
                    "town" => place(self.facts.top(me.home)),
                    "home" => place(me.home),
                    "wants" => me.wants.clone().unwrap_or_else(|| "a quiet day".into()),
                    _ => self.way_to(here, me.home, claims),
                }
            }
            Bound::Place(p) => match field {
                "" => place(p),
                "region" => self.facts.regions[self.facts.places[p as usize].region as usize]
                    .name
                    .clone(),
                "riddle" => self.riddle(p).unwrap_or_default(),
                _ => self.way_to(here, p, claims),
            },
            Bound::Thing(t) => c.things[t].name.to_lowercase(),
            Bound::Foe(b) => c.breeds[b].name.to_lowercase(),
            Bound::Event(e) if field == "days" => {
                let next = self
                    .calendar
                    .next(e, here, now, AHEAD, &self.facts, story, c);
                let Some(h) = next else {
                    return "one day".into();
                };
                let days = crate::calendar::day(h.from).saturating_sub(crate::calendar::day(now));
                claims.push(Claim::Comes(e, here, now, days));
                match days {
                    0 => "today".into(),
                    1 => "tomorrow".into(),
                    7 => "in a week".into(),
                    n => format!("in {} days", number(n)),
                }
            }
            Bound::Event(e) => {
                let e = &c.events[e];
                let by = |one: &str, many: &str| if e.many { many } else { one }.to_owned();
                match field {
                    "s" => by("s", ""),
                    "are" => by("is", "are"),
                    "they" => by("it", "they"),
                    "them" => by("it", "them"),
                    _ => e.called.clone(),
                }
            }
            Bound::Way(i) => {
                let w = &self.facts.ways[i];
                let name = w.sorts.first().map_or("the way", |s| &c.sites[*s].name);
                format!("{name} from {} to {}", place(w.from), place(w.to))
            }
            Bound::Hurdle(i) => {
                let w = &self.facts.ways[i];
                claims.push(Claim::Barred(i));
                match field {
                    "from" => place(w.from),
                    "to" => place(w.to),
                    "way" => self.way_to(here, w.from, claims),
                    _ => self.asked(&w.bar),
                }
            }
        }
    }

    /// What somebody is called by others: "baker".
    pub fn calling(&self, p: PersonId) -> String {
        let me = &self.people[p as usize];
        let c = self.content;
        let trade = me.trade.map(|t| c.trades[t].name.clone());
        trade
            .or_else(|| me.figure.map(|f| c.figures[f].name.clone()))
            .unwrap_or_default()
    }

    fn riddle(&self, p: PlaceId) -> Option<String> {
        let sorts = &self.facts.places[p as usize].sorts;
        let all: Vec<_> = sorts
            .iter()
            .flat_map(|s| &self.content.sites[*s].riddles)
            .collect();
        let mut r = Rng::new(self.facts.seed).fork("riddle").nth(u64::from(p));
        r.pick(&all).map(|s| (*s).clone())
    }

    /// What a way asks for, as people put it.
    fn asked(&self, bar: &Bar) -> String {
        let c = self.content;
        let list =
            |b: &[Bar], by: &str| b.iter().map(|b| self.asked(b)).collect::<Vec<_>>().join(by);
        match bar {
            Bar::Open => "nothing".into(),
            Bar::Can(a) => {
                let gives = |t: &Thing| t.item.as_ref().is_some_and(|i| i.grants.contains(a));
                let all: Vec<_> = c.things.iter().filter(|x| gives(x.2)).collect();
                // The one the world has, for there may be several that would do.
                let here = all
                    .iter()
                    .find(|x| self.facts.gifts.iter().any(|g| g.what == Gift::Item(x.0)));
                match here.or_else(|| all.first()) {
                    Some((_, _, t)) => article(&t.name.to_lowercase()),
                    None => format!("the knack to {}", c.abilities[*a].name.to_lowercase()),
                }
            }
            Bar::Spend(t) => format!("a {}", t.replace('-', " ")),
            Bar::Signal(_) => "something done elsewhere first".into(),
            Bar::During(content::Hour::Day) => "daylight".into(),
            Bar::During(content::Hour::Night) => "the night".into(),
            Bar::All(b) => list(b, " and "),
            Bar::Any(b) => list(b, " or "),
        }
    }

    /// Whether an event with this scope is felt at a place.
    pub fn felt(&self, scope: Scope, p: PlaceId) -> bool {
        self.calendar.covers(scope, &self.facts, p)
    }
}

fn number(n: u32) -> String {
    let words = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    words
        .get(n as usize)
        .map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// With "a" or "an", or without for what there are always several of.
fn article(name: &str) -> String {
    if name.ends_with('s') && !name.ends_with("ss") {
        name.into()
    } else if content::tale::vowel(name) {
        format!("an {name}")
    } else {
        format!("a {name}")
    }
}
