//! Who lives where, whose kin they are, what they do, and where they are at any hour.

use crate::calendar::{Happening, Story, Time, day};
use crate::facts::{Facts, Known, PlaceId};
use crate::quests::Held;
use crate::{Quest, Scope, posts};
use content::creature::{Breed, Kit};
use content::tale::{Age, Change, Figure, Goes, Kin, Looks, Pronoun, Trade, Turn, Where};
use content::{Content, Ref, Role, Thing, Wanted};
use core_::Rng;
use std::collections::{BTreeMap, BTreeSet};

pub type PersonId = u32;

#[derive(Clone, Debug)]
pub struct Person {
    pub given: String,
    /// Empty for those who need none.
    pub family: String,
    pub pronoun: Pronoun,
    pub age: Age,
    pub looks: Looks,
    pub kit: Option<Ref<Kit>>,
    /// Which member of the breed they are.
    pub seed: u64,
    pub trade: Option<Ref<Trade>>,
    pub figure: Option<Ref<Figure>>,
    pub home: PlaceId,
    /// Their own tile at home, kept free for them whether they are in or not.
    pub bed: Stand,
    pub work: Option<PlaceId>,
    pub kin: Vec<(Kin, PersonId)>,
    pub wants: Option<String>,
    /// By hour. The last one lasts round midnight until the first.
    pub round: Vec<Stay>,
}

/// What the speaker calls the other person.
pub(crate) fn relation(kin: Kin, other: &Person) -> &'static str {
    let names = match kin {
        Kin::Partner => ["wife", "husband", "spouse"],
        Kin::Sweetheart => ["girlfriend", "boyfriend", "sweetheart"],
        Kin::Parent => ["mother", "father", "parent"],
        Kin::Child => ["daughter", "son", "child"],
        Kin::Sibling => ["sister", "brother", "sibling"],
        Kin::Grandparent => ["grandmother", "grandfather", "grandparent"],
        Kin::Grandchild => ["granddaughter", "grandson", "grandchild"],
    };
    names[other.pronoun as usize]
}

/// Where somebody stands from an hour on, and what they do there.
#[derive(Clone, Debug, PartialEq)]
pub struct Stay {
    pub from: f32,
    pub place: PlaceId,
    pub stand: Stand,
    pub does: String,
    pub asleep: bool,
    /// The clip that shows it, if it is one of those that not everybody does everywhere.
    pub acts: Option<String>,
}

/// One of the tiles of a place, which nobody else has at that time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand {
    /// Of [`Place::spots`](crate::Place::spots). In a home, the number of the bed when there are fewer tiles.
    Spot(u16),
    /// Of [`Place::free`](crate::Place::free).
    Free(u16),
    /// Outside, beside its door: [`Place::step`](crate::Place::step).
    Step,
}

/// Where somebody is at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Whereabouts {
    pub place: PlaceId,
    pub stand: Stand,
    pub does: String,
    pub asleep: bool,
    /// See [`Stay::acts`].
    pub acts: Option<String>,
    /// Still on the way from there, and what share of it is behind them.
    pub coming: Option<(PlaceId, Stand, f32)>,
    /// If so, when they set out and when they are there.
    pub walks: Option<(Time, Time)>,
}

/// Tiles a person strolls in an hour of the day: a tile and a half a second when a day takes twelve minutes.
pub const STROLL: f64 = 45.0;

/// Hours nobody is longer on the road.
const LONGEST: f64 = 1.5;

/// Hours looked back on for when somebody was sent somewhere.
pub const BACK: f64 = 24.0;

/// Hours just before and just after a change.
const BLINK: f64 = 1e-4;

impl Person {
    pub fn full(&self) -> String {
        if self.family.is_empty() {
            self.given.clone()
        } else {
            format!("{} {}", self.given, self.family)
        }
    }

    pub fn has(&self, content: &Content, word: &str) -> bool {
        let trade = self.trade.iter().flat_map(|t| &content.trades[*t].tags);
        let figure = self.figure.iter().flat_map(|f| &content.figures[*f].tags);
        let breed = match self.looks {
            Looks::Breed(b) => &content.breeds[b].tags[..],
            Looks::Thing(_) => &[],
        };
        trade.chain(figure).chain(breed).any(|t| t.0 == word)
    }

    /// Whether it is among what they have for sale.
    pub fn sells(&self, content: &Content, what: &Thing) -> bool {
        let sells = match (self.trade, self.figure) {
            (Some(t), _) => &content.trades[t].sells[..],
            (_, Some(f)) => &content.figures[f].sells,
            _ => &[],
        };
        sells.iter().any(|w| what.tags.iter().any(|t| t.0 == w.0))
    }

    /// Where the usual round has them at an hour of the day. It is taken as exactly as [`Moment::turns`] does: rounded,
    /// one would be somewhere else a moment before one set out.
    pub fn usual(&self, hour: Time) -> &Stay {
        let i = self.round.iter().rposition(|s| f64::from(s.from) <= hour);
        &self.round[i.unwrap_or(self.round.len() - 1)]
    }
}

/// Which tiles are taken when.
#[derive(Default)]
struct Seats(BTreeMap<(PlaceId, u16), Vec<(f32, f32)>>);

impl Seats {
    /// A free one from an hour to another, round midnight if need be. One with a post for what they do if there is any,
    /// and none that is for something else.
    fn take(
        &mut self,
        facts: &Facts,
        p: PlaceId,
        from: f32,
        to: f32,
        acts: Option<&str>,
    ) -> Option<Stand> {
        let place = &facts.places[p as usize];
        let many = place.spots.len().max(usize::from(place.beds)) as u16;
        let parts = parts(from, to);
        let free = |s: &u16| self.is_free((p, *s), &parts);
        let suits = |s: &u16| match place.posts.get(s).map(|p| &p.acts[..]) {
            Some(own) if Some(own) == acts => Some(0),
            // Whoever is busy leaves the pairs to those who are not.
            None | Some("") => Some(1 + u8::from(acts.is_some() && place.posts.contains_key(s))),
            Some(_) => None,
        };
        let all = (0..many).filter(free).filter_map(|s| Some((suits(&s)?, s)));
        let (_, s) = all.min()?;
        self.0.entry((p, s)).or_default().extend(parts);
        Some(Stand::Spot(s))
    }

    /// One where just that is done, and none if there is no such.
    fn take_post(
        &mut self,
        facts: &Facts,
        p: PlaceId,
        from: f32,
        to: f32,
        acts: &str,
    ) -> Option<Stand> {
        let posts = &facts.places[p as usize].posts;
        let parts = parts(from, to);
        let mut fits = posts.iter().filter(|(_, q)| q.acts == acts).map(|q| *q.0);
        let s = fits.find(|s| self.is_free((p, *s), &parts))?;
        self.0.entry((p, s)).or_default().extend(parts);
        Some(Stand::Spot(s))
    }

    /// The tile beside a door, if there is one that nobody else has.
    fn take_step(&mut self, facts: &Facts, p: PlaceId, from: f32, to: f32) -> Option<Stand> {
        facts.places[p as usize].step?;
        let parts = parts(from, to);
        // No spot has this number.
        let key = (p, u16::MAX);
        if !self.is_free(key, &parts) {
            return None;
        }
        self.0.entry(key).or_default().extend(parts);
        Some(Stand::Step)
    }

    fn is_free(&self, key: (PlaceId, u16), parts: &[(f32, f32)]) -> bool {
        let mut taken = self.0.get(&key).into_iter().flatten();
        taken.all(|a| parts.iter().all(|b| a.1 <= b.0 || b.1 <= a.0))
    }
}

/// From an hour to another, in two parts if midnight is in between.
fn parts(from: f32, to: f32) -> Vec<(f32, f32)> {
    if from < to {
        vec![(from, to)]
    } else {
        vec![(from, 24.0), (0.0, to)]
    }
}

/// Everybody, settled in.
pub fn settle(facts: &Facts, known: &Known, content: &Content) -> Vec<Person> {
    let root = Rng::new(facts.seed).fork("people");
    let mut seats = Seats::default();
    let mut out = Vec::new();
    figures(
        facts,
        known,
        content,
        &root.fork("figures"),
        &mut seats,
        &mut out,
    );
    let mut towns: BTreeMap<PlaceId, Vec<PlaceId>> = BTreeMap::new();
    for p in 0..facts.places.len() as u32 {
        if known.reached(p) {
            towns.entry(facts.top(p)).or_default().push(p);
        }
    }
    let mut called = BTreeMap::new();
    for p in &out {
        *called.entry(p.given.clone()).or_insert(0) += 1;
    }
    for (town, places) in &towns {
        let rng = root.fork("town").nth(u64::from(*town));
        let homes = places
            .iter()
            .filter(|p| facts.places[**p as usize].beds > 0);
        let first = out.len();
        for home in homes {
            household(
                *home,
                facts,
                content,
                &rng,
                &mut called,
                &mut seats,
                &mut out,
            );
        }
        employ(
            &mut out[first..],
            places,
            facts,
            known,
            content,
            &rng.fork("work"),
        );
        for (i, p) in out[first..].iter_mut().enumerate() {
            let mut r = rng.fork("round").nth(i as u64);
            let Some(t) = p.trade else { continue };
            let t = &content.trades[t];
            p.wants = r.pick(&t.wants).cloned();
            let bed = p.bed;
            p.round = plan_day(
                &t.round, p.home, bed, p.work, facts, known, content, &mut seats, &mut r,
            );
        }
    }
    out
}

fn figures(
    facts: &Facts,
    known: &Known,
    content: &Content,
    rng: &Rng,
    seats: &mut Seats,
    out: &mut Vec<Person>,
) {
    for (figure, name, f) in content.figures.iter() {
        let mut rng = rng.fork(name);
        let weight = |p: u32| {
            if !known.reached(p) {
                return 0.0;
            }
            // Someone there is only one of should not live where nobody comes by.
            let late = f64::from(known.round[p as usize].unwrap_or(0));
            crate::calendar::place_weight(&f.lives, facts, content, p)
                * if f.many.is_none() {
                    1.0 / (1.0 + late)
                } else {
                    1.0
                }
        };
        let n = facts.places.len() as u32;
        let homes: Vec<u32> = match f.many {
            None => rng
                .weighted((0..n).map(weight))
                .map(|p| p as u32)
                .into_iter()
                .collect(),
            Some(many) => (0..n)
                .flat_map(|p| {
                    let k = rng.nth(u64::from(p)).poisson(f64::from(many) * weight(p));
                    std::iter::repeat_n(p, k)
                })
                .collect(),
        };
        for (i, home) in homes.into_iter().enumerate() {
            let mut r = rng.fork("one").nth(i as u64);
            let Some(bed) = seats.take(facts, home, 0.0, 24.0, None) else {
                continue;
            };
            let round = plan_day(
                &f.round, home, bed, None, facts, known, content, seats, &mut r,
            );
            let breed = match f.looks {
                Looks::Breed(b) => Some(b),
                Looks::Thing(_) => None,
            };
            let mut called = BTreeMap::new();
            let given = match f.many {
                None => f.name.clone(),
                Some(_) => name_for(breed, f.pronoun, content, &mut r, &mut called)
                    .0
                    .unwrap_or_else(|| f.name.clone()),
            };
            out.push(Person {
                given,
                family: String::new(),
                pronoun: f.pronoun,
                age: Age::Grown,
                looks: f.looks,
                kit: f.kit,
                seed: r.next_u64(),
                trade: None,
                figure: Some(figure),
                home,
                bed,
                work: None,
                kin: Vec::new(),
                wants: r.pick(&f.wants).cloned(),
                round,
            });
        }
    }
}

/// Fills a home: a family with one of them for each bed, or not quite.
fn household(
    home: PlaceId,
    facts: &Facts,
    content: &Content,
    rng: &Rng,
    called: &mut BTreeMap<String, u32>,
    seats: &mut Seats,
    out: &mut Vec<Person>,
) {
    let mut r = rng.fork("home").nth(u64::from(home));
    let beds = facts.places[home as usize].beds;
    let taken = out.iter().filter(|p| p.home == home).count();
    let more = (1..beds.saturating_sub(taken as u8))
        .filter(|_| r.chance(0.8))
        .count();
    if taken >= usize::from(beds) {
        return;
    }
    let breed = |r: &mut Rng| {
        // Each town has its habits: some sorts of folk are common there and others are not.
        let weight = |(b, _, x): (Ref<Breed>, &str, &Breed)| {
            if !x.ranks.contains(&Role::Folk) {
                return 0.0;
            }
            let habit = rng.fork("folk").nth(u64::from(b.index)).range(-1.0, 1.0);
            f64::from(x.fit.weight) * libm::exp(habit)
        };
        let all: Vec<f64> = content.breeds.iter().map(weight).collect();
        r.weighted(all).map(|i| Ref::<Breed>::new(i as u16))
    };
    let Some(mut own) = breed(&mut r) else { return };
    let first = out.len() as u32;
    let mut family = None;
    // Who they are to the first of the house.
    let mut roles: Vec<(Option<Kin>, Age)> = Vec::new();
    for i in 0..=more {
        let parents = roles.iter().filter(|r| r.0 == Some(Kin::Parent)).count();
        let role = if i == 0 {
            (
                None,
                if more < 2 && r.chance(0.25) {
                    Age::Old
                } else {
                    Age::Grown
                },
            )
        } else if i == 1 && r.chance(0.7) {
            (Some(Kin::Partner), roles[0].1)
        } else if roles[0].1 == Age::Old {
            (Some(Kin::Sibling), Age::Old)
        } else {
            match r.weighted([6.0, 2.5, 1.0]) {
                Some(0) => (Some(Kin::Child), Age::Young),
                Some(1) if parents < 2 => (Some(Kin::Parent), Age::Old),
                _ => (Some(Kin::Sibling), Age::Grown),
            }
        };
        roles.push(role);
    }
    // Decide after the whole family is known. A couple raising children here stays married.
    if roles.get(1).is_some_and(|r| r.0 == Some(Kin::Partner))
        && !roles.iter().any(|r| r.0 == Some(Kin::Child))
        && r.fork("dating").chance(0.35)
    {
        roles[1].0 = Some(Kin::Sweetheart);
    }
    let kin = kinships(&roles);
    for (i, (role, age)) in roles.iter().enumerate() {
        let looks = match role {
            // Love does not mind the ears.
            Some(Kin::Partner | Kin::Sweetheart) if r.chance(0.3) => breed(&mut r).unwrap_or(own),
            _ => own,
        };
        let Some(bed) = seats.take(facts, home, 0.0, 24.0, None) else {
            break;
        };
        let mut pronoun = match r.weighted([1.0, 1.0, 0.08]) {
            Some(0) => Pronoun::She,
            Some(1) => Pronoun::He,
            _ => Pronoun::They,
        };
        let (given, named) = name_for(Some(looks), pronoun, content, &mut r, called);
        let surname = if *role == Some(Kin::Sweetheart) {
            named
        } else {
            if family.is_none() {
                family = named;
            }
            family.clone()
        };
        if given.is_none() {
            pronoun = Pronoun::They;
        }
        out.push(Person {
            given: given.unwrap_or_else(|| content.breeds[looks].name.clone()),
            family: surname.unwrap_or_default(),
            pronoun,
            age: *age,
            looks: Looks::Breed(looks),
            kit: None,
            seed: r.next_u64(),
            trade: None,
            figure: None,
            home,
            bed,
            work: None,
            kin: kin[i]
                .iter()
                .map(|(k, o)| (*k, first + *o as u32))
                .collect(),
            wants: None,
            round: vec![Stay {
                from: 0.0,
                place: home,
                stand: bed,
                does: String::new(),
                asleep: false,
                acts: None,
            }],
        });
        if i == 0 {
            own = looks;
        }
    }
    // Whoever found no bed is nobody's kin.
    let n = out.len() as u32;
    for p in &mut out[first as usize..] {
        p.kin.retain(|k| k.1 < n);
    }
}

/// Who everybody is to everybody else, from what they are to the first.
fn kinships(roles: &[(Option<Kin>, Age)]) -> Vec<Vec<(Kin, usize)>> {
    // What `b` is to `a`.
    let to = |a: Option<Kin>, b: Option<Kin>| -> Option<Kin> {
        use Kin::{Child, Grandchild, Grandparent, Parent, Partner, Sibling, Sweetheart};
        Some(match (a, b) {
            (None, Some(k)) => k,
            (Some(Child), None | Some(Partner)) => Parent,
            (Some(Parent), None | Some(Sibling)) => Child,
            (Some(Partner), None) | (Some(Parent), Some(Parent)) => Partner,
            (Some(Sweetheart), None) => Sweetheart,
            (Some(Sibling), None | Some(Sibling)) | (Some(Child), Some(Child)) => Sibling,
            (Some(Sibling), Some(Parent)) => Parent,
            (Some(Partner), Some(Child)) => Child,
            (Some(Child), Some(Parent)) => Grandparent,
            (Some(Parent), Some(Child)) => Grandchild,
            _ => return None,
        })
    };
    let each = |a: usize| {
        let others = (0..roles.len()).filter(|b| *b != a);
        others
            .filter_map(|b| to(roles[a].0, roles[b].0).map(|k| (k, b)))
            .collect()
    };
    (0..roles.len()).map(each).collect()
}

/// A given name not much used yet, and a family name.
fn name_for(
    breed: Option<Ref<Breed>>,
    pronoun: Pronoun,
    content: &Content,
    r: &mut Rng,
    called: &mut BTreeMap<String, u32>,
) -> (Option<String>, Option<String>) {
    let weights: Vec<f64> = content
        .names
        .iter()
        .map(|(_, _, n)| {
            let own = n.breeds.iter().find(|(b, _)| Some(*b) == breed);
            let fits = if n.breeds.is_empty() {
                1.0
            } else {
                own.map_or(0.0, |b| b.1)
            };
            f64::from(n.weight * fits)
        })
        .collect();
    let pick = |r: &mut Rng, list: &dyn Fn(&content::tale::Naming) -> Vec<String>| {
        let all: Vec<(String, f64)> = content
            .names
            .iter()
            .zip(&weights)
            .flat_map(|((_, _, n), w)| {
                let l = list(n);
                let each = w / l.len().max(1) as f64;
                l.into_iter().map(move |x| (x, each))
            })
            .collect();
        (all, r.next_u64())
    };
    let (given, seed) = pick(r, &|n| {
        let own = match pronoun {
            Pronoun::She => &n.she[..],
            Pronoun::He => &n.he[..],
            Pronoun::They => &[],
        };
        own.iter().chain(&n.any).cloned().collect()
    });
    let used = |n: &String| f64::from(called.get(n).copied().unwrap_or(0));
    let weights = given.iter().map(|(n, w)| w * libm::pow(0.02, used(n)));
    let given = Rng::new(seed)
        .weighted(weights.collect::<Vec<_>>())
        .map(|i| given[i].0.clone());
    if let Some(g) = &given {
        *called.entry(g.clone()).or_insert(0) += 1;
    }
    let (family, seed) = pick(r, &|n| {
        let (a, b) = &n.family;
        a.iter()
            .flat_map(|a| b.iter().map(move |b| format!("{a}{b}")))
            .collect()
    });
    let family = Rng::new(seed)
        .weighted(family.iter().map(|f| f.1).collect::<Vec<_>>())
        .map(|i| family[i].0.clone());
    (given, family)
}

/// Gives everybody something to do: workplaces find somebody first, the others do what the land offers.
fn employ(
    folk: &mut [Person],
    places: &[PlaceId],
    facts: &Facts,
    known: &Known,
    content: &Content,
    rng: &Rng,
) {
    let mut had: BTreeMap<Ref<Trade>, u32> = BTreeMap::new();
    let suits = |t: &Trade, p: PlaceId| {
        let (region, town) = (facts.places[p as usize].region, facts.top(p));
        let has = |w: &str| facts.region_has(region, w) || facts.has(content, town, w);
        f64::from(t.weight) * t.suits.weigh(has)
    };
    let dressed = |p: &mut Person, t: Ref<Trade>, r: &mut Rng| {
        let wears = &content.trades[t].wears;
        let fits: Vec<_> = wears.iter().filter(|w| w.1.contains(&p.pronoun)).collect();
        let (kit, who) = match r.pick(&fits) {
            Some(w) => (w.0, &w.1),
            None => (wears[0].0, &wears[0].1),
        };
        debug_assert!(!who.is_empty());
        p.kit = Some(kit);
        p.trade = Some(t);
    };
    let wears = |p: &Person, t: &Trade| t.wears.iter().any(|w| w.1.contains(&p.pronoun));
    for place in places
        .iter()
        .filter(|p| facts.places[**p as usize].within.is_some())
    {
        let mut r = rng.nth(u64::from(*place));
        let trades: Vec<f64> = content
            .trades
            .iter()
            .map(|(_, _, t)| {
                let here = t.works.iter().any(|w| facts.has(content, *place, &w.0));
                f64::from(u8::from(here && t.age == Age::Grown)) * suits(t, *place)
            })
            .collect();
        let Some(t) = r.weighted(trades).map(|i| Ref::<Trade>::new(i as u16)) else {
            continue;
        };
        // One to run it, and now and then a second to help.
        for _ in 0..1 + usize::from(r.chance(0.3)) {
            let ready: Vec<f64> = folk
                .iter()
                .map(|p| {
                    let free = p.age == Age::Grown && p.trade.is_none();
                    let lives = if p.home == *place { 50.0 } else { 1.0 };
                    let fits = if wears(p, &content.trades[t]) {
                        1.0
                    } else {
                        0.001
                    };
                    if free { lives * fits } else { 0.0 }
                })
                .collect();
            if let Some(i) = r.weighted(ready) {
                dressed(&mut folk[i], t, &mut r);
                folk[i].work = Some(*place);
                *had.entry(t).or_insert(0) += 1;
            }
        }
    }
    let keepers = posts::keepers(content);
    // How many of a town's lights somebody with such a round could keep.
    let keeps = |t: &Trade, town: PlaceId| {
        let own: BTreeSet<&str> = t.round.iter().filter_map(|t| t.acts.as_deref()).collect();
        let own: Vec<&&str> = own.intersection(&keepers).collect();
        let here = (0..facts.places.len() as u32).filter(|p| facts.top(*p) == town);
        let posts = here.flat_map(|p| facts.places[p as usize].posts.values());
        let many = posts.filter(|p| own.iter().any(|o| **o == p.acts)).count();
        (!own.is_empty()).then_some(many as f64)
    };
    for (i, p) in folk.iter_mut().enumerate() {
        if p.trade.is_some() {
            continue;
        }
        let mut r = rng.fork("free").nth(i as u64);
        let options: Vec<(f64, Option<PlaceId>)> = content
            .trades
            .iter()
            .map(|(t, _, trade)| {
                let none = (0.0, None);
                if trade.age != p.age || !wears(p, trade) {
                    return none;
                }
                let work = if trade.works.is_empty() {
                    None
                } else {
                    // Workplaces in town have who they need.
                    match nearest(&trade.works, p.home, facts, known, content)
                        .iter()
                        .find(|w| {
                            let place = &facts.places[**w as usize];
                            place.within.is_none() || place.spots.len() > 2 && place.beds == 0
                        }) {
                        Some(w) => Some(*w),
                        None => return none,
                    }
                };
                let many = f64::from(had.get(&t).copied().unwrap_or(0));
                let spare = trade
                    .works
                    .is_empty()
                    .then(|| keeps(trade, facts.top(p.home)));
                let share = match spare.flatten() {
                    // As many as there is something to keep for, and hardly any more.
                    Some(all) => (KEEN * (all - many)).max(0.05),
                    None => 1.0 / (1.0 + many * 0.6),
                };
                (suits(trade, p.home) * share, work)
            })
            .collect();
        let Some(t) = r.weighted(options.iter().map(|o| o.0).collect::<Vec<_>>()) else {
            continue;
        };
        let t_ref = Ref::<Trade>::new(t as u16);
        dressed(p, t_ref, &mut r);
        p.work = options[t].1;
        *had.entry(t_ref).or_insert(0) += 1;
    }
}

/// How much rather somebody keeps a light that nobody keeps yet than does anything else.
const KEEN: f64 = 3.0;

/// Share of the people who are up long after the others.
const OWLS: f64 = 0.22;

/// How far people go out of town for their daily doings, in tiles.
const ABROAD: f64 = 90.0;

/// Places with one of the words, those in town first, then those outside that belong to nobody.
fn nearest(
    words: &[Wanted],
    from: PlaceId,
    facts: &Facts,
    known: &Known,
    content: &Content,
) -> Vec<PlaceId> {
    let town = facts.top(from);
    let mut out: Vec<(bool, f64, PlaceId)> = (0..facts.places.len() as u32)
        .filter(|p| known.reached(*p) && words.iter().any(|w| facts.has(content, *p, &w.0)))
        .filter_map(|p| {
            let place = &facts.places[p as usize];
            let ours = facts.top(p) == town;
            let away = facts.apart(from, p);
            // Out of doors, not in some other town, and not in a home of somebody else.
            let open = ours || place.within.is_none() && place.beds == 0 && away < ABROAD;
            let early = known.round[p as usize] <= known.round[from as usize];
            (open && (ours || early)).then_some((!ours, away, p))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    out.into_iter().map(|o| o.2).collect()
}

fn plan_day(
    turns: &[Turn],
    home: PlaceId,
    bed: Stand,
    work: Option<PlaceId>,
    facts: &Facts,
    known: &Known,
    content: &Content,
    seats: &mut Seats,
    r: &mut Rng,
) -> Vec<Stay> {
    // Some are early birds. All of the day moves along, so its order stays.
    let shift = r.range(-0.4, 0.4) as f32;
    let at: Vec<f32> = turns
        .iter()
        .map(|t| (t.from + shift).rem_euclid(24.0))
        .collect();
    let mut out: Vec<Stay> = Vec::new();
    for (i, t) in turns.iter().enumerate() {
        let (from, to) = (at[i], at[(i + 1) % at.len()]);
        let options = match &t.at {
            Where::Home | Where::Door => Vec::new(),
            Where::Work => work.into_iter().collect(),
            Where::Near(words) => {
                let mut near = nearest(words, home, facts, known, content);
                near.truncate(4);
                // Not everybody goes to the nearest.
                if near.len() > 1 && r.chance(0.4) {
                    let k = r.below(near.len());
                    near.swap(0, k);
                }
                near.retain(|p| facts.places[*p as usize].beds == 0 || *p == home);
                near
            }
        };
        // What is done at a thing is done where there is one, even if that is a little further.
        let post = t.acts.as_deref().and_then(|a| {
            let mut out = options.iter().filter(|p| **p != home);
            out.find_map(|p| Some((*p, seats.take_post(facts, *p, from, to, a)?)))
        });
        let seat = post.or_else(|| {
            options.into_iter().find_map(|p| {
                if p == home {
                    return Some((p, bed));
                }
                seats
                    .take(facts, p, from, to, t.acts.as_deref())
                    .map(|s| (p, s))
            })
        });
        let stays = matches!(t.at, Where::Home);
        let seat = seat.or_else(|| match (&t.at, &t.acts) {
            // In the chair, if there is one.
            (Where::Home, Some(a)) => seats.take_post(facts, home, from, to, a).map(|s| (home, s)),
            (Where::Home, None) => None,
            (Where::Door, _) => work.into_iter().chain([home]).find_map(|p| {
                let step = seats.take_step(facts, p, from, to)?;
                Some((p, step))
            }),
            _ => None,
        });
        // Whoever finds no room where they wanted to be looks on from their own door.
        let looks_on = seat.is_none() && !stays;
        let step = if looks_on {
            seats.take_step(facts, home, from, to)
        } else {
            None
        };
        let (place, stand) = seat.unwrap_or((home, step.unwrap_or(bed)));
        // Not all go to bed when they come home, and some never when they should.
        let mut late = r.range(-0.4, 2.6).max(0.0) as f32;
        if r.chance(OWLS) {
            late += r.range(1.0, 2.5) as f32;
        }
        let wait = (to - from).rem_euclid(24.0);
        let from = if t.asleep && stays && late > 0.2 && late < wait * 0.5 {
            out.push(Stay {
                from,
                place,
                stand,
                does: "sits up a little longer".into(),
                asleep: false,
                acts: None,
            });
            (from + late).rem_euclid(24.0)
        } else {
            from
        };
        out.push(Stay {
            from,
            place,
            stand,
            does: if looks_on {
                "looks on from the door".into()
            } else {
                t.does.clone()
            },
            asleep: t.asleep,
            acts: t.acts.clone().filter(|_| seat.is_some()),
        });
    }
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// Where everybody is, by the usual round, by what goes on and by the quests that hold them somewhere.
pub struct Moment<'a> {
    pub facts: &'a Facts,
    pub content: &'a Content,
    pub people: &'a [Person],
    pub quests: &'a [Quest],
    pub story: &'a Story,
    /// What goes on around that time.
    pub on: &'a [Happening],
}

impl Moment<'_> {
    /// Held somewhere by a quest, or gone to live there since it was settled.
    fn held(&self, p: PersonId, t: Time) -> Option<&Held> {
        self.quests.iter().enumerate().find_map(|(i, q)| {
            let list = match self.story.settled.get(&(i as u32)) {
                Some((since, end)) if *since <= t => &q.ends[*end].stays,
                _ => &q.held,
            };
            list.iter().find(|h| h.who == p)
        })
    }

    /// Without regard to the time it takes to get there.
    fn stands(&self, p: PersonId, t: Time) -> Stay {
        let me = &self.people[p as usize];
        if let Some(h) = self.held(p, t) {
            return Stay {
                from: 0.0,
                place: h.place,
                stand: h.stand,
                does: h.does.clone(),
                asleep: h.asleep,
                acts: None,
            };
        }
        let usual = me.usual(t - f64::from(day(t)) * 24.0);
        let town = self.facts.top(me.home);
        let home = |does: &str| Stay {
            from: usual.from,
            place: me.home,
            stand: me.bed,
            does: does.into(),
            asleep: usual.asleep,
            acts: None,
        };
        for h in self.on.iter().filter(|h| h.on(t)) {
            let here = match h.scope {
                Scope::World => true,
                Scope::Region(r) => self.facts.places[town as usize].region == r,
                Scope::Place(at) => self.facts.top(at) == town,
            };
            if !here {
                continue;
            }
            for c in &self.content.events[h.event].changes {
                let Change::Folk { who, goes, does } = c else {
                    continue;
                };
                let called = |q: &Person| who.weigh(|w| q.has(self.content, w)) > 0.0;
                let mine = called(me);
                match goes {
                    Goes::Home if mine => {
                        return if usual.place == me.home {
                            usual.clone()
                        } else {
                            home(does)
                        };
                    }
                    Goes::Home => return usual.clone(),
                    Goes::To(words) => {
                        let place = (0..self.facts.places.len() as u32).find(|q| {
                            let place = &self.facts.places[*q as usize];
                            self.facts.top(*q) == town
                                && place.beds == 0
                                && !place.spots.is_empty()
                                && words.iter().any(|w| self.facts.has(self.content, *q, &w.0))
                        });
                        let Some(place) = place else { continue };
                        if !mine {
                            // Nobody stays in the way of the crowd.
                            return if usual.place == place && me.home != place {
                                home(does)
                            } else {
                                usual.clone()
                            };
                        }
                        // Who lives there keeps their tile.
                        if me.home == place {
                            return usual.clone();
                        }
                        let lives = self.people.iter().filter(|q| q.home == place);
                        let kept: Vec<Stand> = lives.map(|q| q.bed).collect();
                        let goers = self.people[..p as usize]
                            .iter()
                            .enumerate()
                            .filter(|(i, q)| {
                                self.facts.top(q.home) == town
                                    && q.home != place
                                    && called(q)
                                    && self.held(*i as u32, t).is_none()
                            })
                            .count();
                        let spots = self.facts.places[place as usize].spots.len() as u16;
                        let mut free = (0..spots).map(Stand::Spot).filter(|s| !kept.contains(s));
                        return if let Some(stand) = free.nth(goers) {
                            Stay {
                                place,
                                stand,
                                // Even who would be in bed by now.
                                asleep: false,
                                ..home(does)
                            }
                        } else {
                            home("watches from the window")
                        };
                    }
                }
            }
        }
        usual.clone()
    }

    /// Whoever set out goes all the way, and only then looks where they are wanted by now.
    pub fn whereabouts(&self, p: PersonId, t: Time) -> Whereabouts {
        let turns = self.turns(p, t);
        let now = |at: Time| self.stands(p, (at + BLINK).min(t));
        let there = |w: Stay, coming, walks: Option<(Time, Time)>| Whereabouts {
            place: w.place,
            stand: w.stand,
            does: w.does,
            asleep: w.asleep && walks.is_none(),
            acts: w.acts,
            coming,
            walks,
        };
        let Some(&first) = turns.first() else {
            return there(self.stands(p, t), None, None);
        };
        let mut from = self.stands(p, first - BLINK);
        let mut at = first;
        loop {
            let to = now(at);
            if (to.place, to.stand) == (from.place, from.stand) {
                match turns.iter().find(|e| **e > at) {
                    Some(next) => at = *next,
                    None => return there(self.stands(p, t), None, None),
                }
                continue;
            }
            // Nobody is on the road forever, however far it is.
            let takes = (self.far(&from, &to) / STROLL).clamp(0.05, LONGEST);
            if t < at + takes {
                let share = ((t - at) / takes) as f32;
                let coming = Some((from.place, from.stand, share));
                return there(to, coming, Some((at, at + takes)));
            }
            at += takes;
            from = to;
        }
    }

    /// When somebody was sent elsewhere up to a time, the first of them at a moment they had surely arrived before.
    fn turns(&self, p: PersonId, t: Time) -> Vec<Time> {
        let midnight = f64::from(day(t)) * 24.0;
        let round = self.people[p as usize].round.iter();
        let round = round.map(|s| f64::from(s.from));
        let round = round.flat_map(|h| [midnight + h, midnight + h - 24.0]);
        let edges = self.on.iter().flat_map(|h| [h.from, h.to]);
        let settled = self.story.settled.values().map(|s| s.0);
        let mut edges: Vec<Time> = round
            .chain(edges)
            .chain(settled)
            .filter(|e| *e <= t && *e > (t - BACK).max(BLINK))
            .collect();
        edges.sort_by(f64::total_cmp);
        edges.dedup();
        let mut out: Vec<Time> = Vec::new();
        for e in edges.into_iter().rev() {
            // On the way when they were sent off, and then on this one.
            if out.last().copied().unwrap_or(t) - e >= 2.0 * LONGEST {
                break;
            }
            let (a, b) = (
                self.stands(p, e - BLINK),
                self.stands(p, (e + BLINK).min(t)),
            );
            if (a.place, a.stand) != (b.place, b.stand) {
                out.push(e);
            }
        }
        out.reverse();
        out
    }

    /// Tiles between two places to stand, as the crow flies.
    fn far(&self, a: &Stay, b: &Stay) -> f64 {
        let spot = |s: &Stay| self.facts.spot(s.place, s.stand);
        match (spot(a), spot(b)) {
            (Some(x), Some(y)) if x.area == y.area => {
                libm::hypot(f64::from(x.at.x - y.at.x), f64::from(x.at.y - y.at.y))
            }
            _ => self.facts.apart(a.place, b.place),
        }
    }
}
