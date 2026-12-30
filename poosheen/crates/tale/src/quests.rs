//! Side quests, grown from what the world has. A quest's file finds its people and places, its steps become
//! deeds, and where it says that something is to be come by, a file of `content/means` says how, which may in
//! turn want something else come by first: that is how chains and trades arise.

use crate::Tale;
use crate::bind::{Bound, Frame, Used};
use crate::calendar::{Story, Time};
use crate::facts::{PlaceId, Spot};
use crate::people::{PersonId, Stand};
use crate::prove::Walk;
use content::creature::Breed;
use content::tale::{Act, Before, Event, Means, Question, Step, Target, Text};
use content::{Ability, Ref, Thing};
use core_::Rng;

/// How often a sort of quest of weight 1 comes up where there are many people.
const ASKING: f64 = 1.5;

/// How many people make a world big enough for half of that.
const FEW: f64 = 60.0;

#[derive(Clone, Debug)]
pub struct Quest {
    pub shape: Ref<content::tale::Quest>,
    /// The person who asks.
    pub giver: PersonId,
    /// How they ask for it.
    pub ask: Text,
    /// Only asked for while this goes on.
    pub during: Option<Ref<Event>>,
    /// Names for the texts. The first is that of the quest, the others are those of means.
    pub frames: Vec<Frame>,
    /// People who are held somewhere until it is settled.
    pub held: Vec<Held>,
    pub deeds: Vec<Deed>,
    pub ends: Vec<Ending>,
}

/// Somebody who is not on their usual round.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub who: PersonId,
    pub place: PlaceId,
    pub stand: Stand,
    pub does: String,
    pub asleep: bool,
}

#[derive(Clone, Debug)]
pub struct Ending {
    pub deeds: Vec<Deed>,
    /// People who are somewhere else from then on.
    pub stays: Vec<Held>,
    pub thanks: PersonId,
    pub effort: f64,
    pub coins: u32,
    pub thing: Option<Ref<Thing>>,
    /// How it was proven to be possible.
    pub proof: Walk,
}

/// One thing to do.
#[derive(Clone, Debug)]
pub struct Deed {
    pub what: Done,
    /// Whose names the texts speak of: one of [`Quest::frames`].
    pub frame: usize,
    pub during: Option<Ref<Event>>,
    pub hours: Option<(f32, f32)>,
    pub within: Option<f32>,
    /// One of these.
    pub needs: Vec<Ref<Ability>>,
    pub says: Option<Text>,
    pub log: Option<Text>,
    pub questions: Vec<Question>,
    pub reminder: Option<Text>,
    pub handholding: Option<u8>,
    pub objective: Option<Text>,
    pub count: u16,
    pub target: Option<Target>,
    /// Available alongside this deed. Never part of the required walk.
    pub optional: Vec<Deed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Talk(PersonId),
    Take(Ref<Thing>, PlaceId, Spot),
    Give(Ref<Thing>, PersonId, Option<Ref<Thing>>),
    Go(PlaceId),
    Beat(Ref<Breed>, PlaceId, Spot),
    Lead(PersonId, PlaceId),
    Pay(PersonId, u32),
    Buy(Ref<Thing>, PersonId, u32),
    Mend(usize),
}

impl Quest {
    /// All deeds up to an end.
    pub fn way(&self, end: usize) -> impl Iterator<Item = &Deed> {
        self.deeds.iter().chain(&self.ends[end].deeds)
    }
}

/// A quest in the making.
struct Draft {
    frames: Vec<Frame>,
    used: Used,
}

/// How deep trades may be nested. Likelihood ends them long before; this only guards against files that
/// know nothing but trades.
const DEEPEST: u32 = 6;

/// Words that nobody has said yet. Where all were said, the deed goes without.
fn fresh(says: &[Text], said: &mut Vec<Text>, r: &mut Rng) -> Option<Text> {
    let left: Vec<&Text> = says.iter().filter(|x| !said.contains(x)).collect();
    let x = (*r.pick(&left)?).clone();
    said.push(x.clone());
    Some(x)
}

impl Tale<'_> {
    pub(crate) fn ask_around(&mut self) {
        let root = Rng::new(self.facts.seed).fork("quests");
        let mut used = Used {
            free: vec![0; self.facts.places.len()],
            ..Used::default()
        };
        let people = self.people.len() as f64;
        let many = ASKING * people / (people + FEW);
        let mut told: Vec<(u64, Ref<content::tale::Quest>)> = Vec::new();
        // The same story told twice is dull, however big the world, so a world has each once at most, and
        // more quests come from more files rather than from more tiles.
        for (q, name, x) in self.content.quests.iter() {
            let mut r = root.fork("many").fork(name);
            if r.chance(1.0 - libm::exp(-many * f64::from(x.weight))) {
                told.push((r.next_u64(), q));
            }
        }
        // In any order, for those that come first have the free choice of people.
        told.sort_unstable();
        for (i, (_, shape)) in told.into_iter().enumerate() {
            let s = &self.content.quests[shape];
            // Nobody has two favors to ask.
            let mut free = used.clone();
            free.people.extend(self.quests.iter().map(|q| q.giver));
            let (mut frame, mut budget) = (Frame::default(), 400);
            let rng = root.nth(i as u64);
            let made = self.bind(&s.find, &mut frame, &free, &rng, &mut budget, &mut |f| {
                let Some((_, Bound::Person(giver))) = f.0.first() else {
                    return None;
                };
                self.work_out(shape, *giver, f, &used, &rng)
            });
            // What fits nobody here is left out.
            if let Some((q, u)) = made {
                used = u;
                self.quests.push(q);
            }
        }
    }

    fn work_out(
        &self,
        shape: Ref<content::tale::Quest>,
        giver: PersonId,
        frame: &Frame,
        used: &Used,
        rng: &Rng,
    ) -> Option<(Quest, Used)> {
        let s = &self.content.quests[shape];
        let mut d = Draft {
            frames: vec![frame.clone()],
            used: used.clone(),
        };
        let mut held = Vec::new();
        for b in &s.before {
            let (Before::Away { who, does, .. } | Before::Abed { who, does }) = b;
            let who = frame.person(who)?;
            // Whoever is held here must not be needed by a quest made before.
            let named = |q: &Quest| {
                let mut all = q.frames.iter().flat_map(|f| &f.0);
                all.any(|n| n.1 == Bound::Person(who))
            };
            if self.quests.iter().any(named) {
                return None;
            }
            let (place, stand) = match b {
                Before::Away { at, .. } => {
                    let at = frame.place(at)?;
                    (at, Stand::Free(self.spare(at, &mut d.used)?))
                }
                Before::Abed { .. } => {
                    let me = &self.people[who as usize];
                    (me.home, me.bed)
                }
            };
            held.push(Held {
                who,
                place,
                stand,
                does: does.clone(),
                asleep: matches!(b, Before::Abed { .. }),
            });
            d.used.people.push(who);
        }
        let deeds = self.steps(&s.steps, 0, giver, 0, &mut d, &rng.fork("steps"))?;
        let during = s.during.as_ref().and_then(|e| frame.event(e));
        let mut quest = Quest {
            shape,
            giver,
            ask: rng.fork("ask").pick(&s.asks)?.clone(),
            during,
            frames: Vec::new(),
            held,
            deeds,
            ends: Vec::new(),
        };
        for (i, e) in s.ends.iter().enumerate() {
            let r = rng.fork("end").nth(i as u64);
            let deeds = self.steps(&e.steps, 0, giver, 0, &mut d, &r)?;
            // Somebody who has moved away is not asked for anything else either.
            let mut stays = Vec::new();
            for (who, at, does) in &e.stays {
                let (who, place) = (frame.person(who)?, frame.place(at)?);
                let Some(i) = self.spare(place, &mut d.used) else {
                    continue;
                };
                d.used.people.push(who);
                stays.push(Held {
                    who,
                    place,
                    stand: Stand::Free(i),
                    does: does.clone(),
                    asleep: false,
                });
            }
            quest.ends.push(Ending {
                stays,
                deeds,
                thanks: e.thanks.as_ref().map_or(Some(giver), |n| frame.person(n))?,
                effort: 0.0,
                coins: 0,
                thing: None,
                proof: Walk::default(),
            });
        }
        quest.frames.clone_from(&d.frames);
        for (i, e) in s.ends.iter().enumerate() {
            // Walked through once from the first morning. What cannot be walked is not asked for.
            let proof = self.walk(&quest, i, 8.0).ok()?;
            let effort = self.effort(&quest, i, &proof);
            let r = rng.fork("reward").nth(i as u64);
            let end = &mut quest.ends[i];
            (end.effort, end.proof) = (effort, proof);
            if e.pays > 0.0 {
                (end.coins, end.thing) =
                    self.reward(end.thanks, effort * f64::from(e.pays), &d.used, r)?;
            }
        }
        for q in quest.ends.iter().filter_map(|e| e.thing) {
            d.used.things.push(q);
        }
        Some((quest, d.used))
    }

    /// A free tile of a place that no quest has yet.
    fn spare(&self, p: PlaceId, used: &mut Used) -> Option<u16> {
        let i = used.free[p as usize];
        // One is left for what events may put there.
        let many = self.facts.places[p as usize].free.len() as u16;
        if i + 1 >= many {
            return None;
        }
        used.free[p as usize] += 1;
        Some(i)
    }

    fn steps(
        &self,
        steps: &[Step],
        frame: usize,
        who: PersonId,
        depth: u32,
        d: &mut Draft,
        rng: &Rng,
    ) -> Option<Vec<Deed>> {
        let mut out = Vec::new();
        for (i, s) in steps.iter().enumerate() {
            let rng = rng.nth(i as u64);
            let f = d.frames[frame].clone();
            // Whoever is spoken of may have asked for the thing: the last person before this step.
            let what = match &s.act {
                Act::Talk(p) => Done::Talk(f.person(p)?),
                Act::Take(t, at) => {
                    let at = f.place(at)?;
                    let i = self.spare(at, &mut d.used)?;
                    let thing = f.thing(t)?;
                    d.used.things.push(thing);
                    Done::Take(thing, at, self.facts.places[at as usize].free[i as usize])
                }
                Act::Give { what, to, gets } => {
                    let gets = match gets {
                        Some(g) => {
                            let g = f.thing(g)?;
                            d.used.things.push(g);
                            Some(g)
                        }
                        None => None,
                    };
                    Done::Give(f.thing(what)?, f.person(to)?, gets)
                }
                Act::Go(at) => {
                    let place = f.place(at)?;
                    if let Some(Target::Site(tag)) = &s.target
                        && !self.facts.has(self.content, place, &tag.0)
                    {
                        return None;
                    }
                    Done::Go(place)
                }
                Act::Beat(b, at) => {
                    let Some(Bound::Foe(b)) = f.get(b) else {
                        return None;
                    };
                    let at = f.place(at)?;
                    let i = self.spare(at, &mut d.used)?;
                    Done::Beat(b, at, self.facts.places[at as usize].free[i as usize])
                }
                Act::Lead(p, at) => Done::Lead(f.person(p)?, f.place(at)?),
                Act::Pay(p, n) => Done::Pay(f.person(p)?, *n),
                Act::Buy(t, p, n) => {
                    let thing = f.thing(t)?;
                    d.used.things.push(thing);
                    Done::Buy(thing, f.person(p)?, *n)
                }
                Act::Mend(w) => {
                    let Some(Bound::Way(w)) = f.get(w) else {
                        return None;
                    };
                    d.used.ways.push(w);
                    Done::Mend(w)
                }
                Act::Get(t) => {
                    out.extend(self.get(f.thing(t)?, frame, who, depth, d, &rng)?);
                    continue;
                }
            };
            if !(s.needs.is_empty() || s.needs.iter().any(|a| self.known().can.contains_key(a))) {
                return None;
            }
            let mut r = rng.fork("words");
            out.push(Deed {
                what,
                frame,
                during: match &s.during {
                    Some(e) => Some(f.event(e)?),
                    None => None,
                },
                hours: s.hours,
                within: s.within,
                needs: s.needs.clone(),
                says: fresh(&s.says, &mut d.used.said, &mut r),
                log: s.log.clone(),
                questions: s.questions.clone(),
                reminder: s.reminder.clone(),
                handholding: s.handholding,
                objective: s.objective.clone(),
                count: s.count,
                target: s.target.clone(),
                optional: self.steps(&s.optional, frame, who, depth, d, &rng.fork("optional"))?,
            });
        }
        Some(out)
    }

    /// Ways to come by a thing, one of `content/means` drawn after the other until one can be done here.
    fn get(
        &self,
        thing: Ref<Thing>,
        frame: usize,
        who: PersonId,
        depth: u32,
        d: &mut Draft,
        rng: &Rng,
    ) -> Option<Vec<Deed>> {
        let c = self.content;
        let mut r = rng.fork("means");
        let weigh = |m: &Means| {
            let trades = m.steps.iter().any(|s| matches!(s.act, Act::Get(_)));
            // Each trade within a trade is less likely than the one around it.
            let deep = if trades {
                libm::pow(0.45, f64::from(depth))
            } else {
                1.0
            };
            let ends = !trades || depth < DEEPEST;
            let fits = m
                .gives
                .weigh(|w| c.things[thing].tags.iter().any(|t| t.0 == w));
            if ends {
                f64::from(m.weight) * fits * deep
            } else {
                0.0
            }
        };
        let mut all: Vec<(f64, Ref<Means>)> = c
            .means
            .iter()
            .map(|(m, _, x)| (m, weigh(x)))
            .filter(|(_, w)| *w > 0.0)
            .map(|(m, w)| (libm::log(1.0 - r.unit()) / w, m))
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Nobody already in this story is asked to be somebody else in it.
        let mut others = d.used.clone();
        for f in &d.frames {
            others.people.extend(f.0.iter().filter_map(|n| match n.1 {
                Bound::Person(p) => Some(p),
                _ => None,
            }));
            others.things.extend(f.0.iter().filter_map(|n| match n.1 {
                Bound::Thing(t) => Some(t),
                _ => None,
            }));
        }
        for (_, m) in all {
            let means = &c.means[m];
            let mut f = Frame(vec![
                ("who".into(), Bound::Person(who)),
                ("it".into(), Bound::Thing(thing)),
            ]);
            let mut budget = 40;
            let r = rng.fork(c.means.name(m));
            let got = self.bind(&means.find, &mut f, &others, &r, &mut budget, &mut |f| {
                // Things of the story so far must not turn up in it a second time.
                let new = |b: &Bound| {
                    matches!(b, Bound::Thing(t) if *t != thing && others.things.contains(t)
                    && d.frames.iter().any(|x| x.0.iter().any(|n| n.1 == *b)))
                };
                if f.0.iter().any(|n| new(&n.1)) {
                    return None;
                }
                let mut own = Draft {
                    frames: d.frames.clone(),
                    used: d.used.clone(),
                };
                own.frames.push(f.clone());
                let at = own.frames.len() - 1;
                let speaks = f.0.iter().find_map(|n| match (n.0.as_str(), n.1) {
                    ("who" | "it", _) => None,
                    (_, Bound::Person(p)) => Some(p),
                    _ => None,
                });
                let deeds = self.steps(
                    &means.steps,
                    at,
                    speaks.unwrap_or(who),
                    depth + 1,
                    &mut own,
                    &r,
                )?;
                Some((deeds, own))
            });
            if let Some((deeds, own)) = got {
                *d = own;
                return Some(deeds);
            }
        }
        debug_assert!(frame < d.frames.len());
        None
    }

    /// How much is asked: ways walked, things done, fights, and nights waited for.
    fn effort(&self, q: &Quest, end: usize, walk: &Walk) -> f64 {
        let deeds: Vec<&Deed> = q.way(end).collect();
        let fights: usize = deeds
            .iter()
            .filter(|d| matches!(d.what, Done::Beat(..)))
            .map(|d| usize::from(d.count))
            .sum();
        let rare = deeds.iter().filter(|d| d.during.is_some()).count().min(2);
        let skills = deeds.iter().filter(|d| !d.needs.is_empty()).count();
        walk.walked * 0.4
            + deeds.len() as f64 * 0.25
            + fights as f64 * 1.5
            + rare as f64 * 0.8
            + skills as f64 * 0.3
    }

    fn reward(
        &self,
        from: PersonId,
        effort: f64,
        used: &Used,
        mut r: Rng,
    ) -> Option<(u32, Option<Ref<Thing>>)> {
        let c = self.content;
        let me = &self.people[from as usize];
        let weights = c.rewards.iter().map(|(_, _, x)| {
            let fair = effort >= f64::from(x.effort.0) && effort <= f64::from(x.effort.1);
            let fits = x.from.weigh(|w| me.has(c, w)) * f64::from(x.weight);
            if fair { fits } else { 0.0 }
        });
        let i = r.weighted(weights.collect::<Vec<_>>())?;
        let x = &c.rewards[Ref::new(i as u16)];
        // Round sums: people count in fives.
        let coins = libm::round(effort * f64::from(x.coins) * r.range(0.85, 1.15) / 5.0) * 5.0;
        let things = c.things.iter().map(|(t, _, thing)| {
            let again = used.things.iter().filter(|o| **o == t).count() as f64;
            let fits = x.things.weigh(|w| thing.tags.iter().any(|t| t.0 == w));
            let any = x.thing && thing.item.is_some();
            if any {
                fits * libm::pow(0.5, again)
            } else {
                0.0
            }
        });
        let thing = r
            .weighted(things.collect::<Vec<_>>())
            .map(|t| Ref::new(t as u16));
        Some((coins as u32, thing))
    }

    /// The words of a deed for a book of tasks.
    pub fn note(&self, q: &Quest, d: &Deed, now: (Time, &Story)) -> String {
        let here = self.people[q.giver as usize].home;
        if let Some(t) = &d.log {
            return self.fill(t, &q.frames[d.frame], here, now, &mut Vec::new());
        }
        self.action_text(d, true).to_string()
    }

    pub(crate) fn action_text(&self, d: &Deed, named_site: bool) -> content::tale::Phrase {
        let c = self.content;
        let who = |p: PersonId| &self.people[p as usize].given;
        let thing = |t: Ref<Thing>| c.things[t].name.to_lowercase();
        let at = |p: PlaceId| self.facts.name(c, p);
        match d.what {
            Done::Talk(p) => marked!("Talk to ", who(p), "."),
            Done::Take(t, ..) if !named_site => marked!("Find the ", thing(t), "."),
            Done::Beat(b, ..) if !named_site => {
                marked!("Beat the ", c.breeds[b].name.to_lowercase(), ".")
            }
            Done::Take(t, p, _) => marked!("Find the ", thing(t), " at ", at(p), "."),
            Done::Give(t, p, None) => marked!("Bring the ", thing(t), " to ", who(p), "."),
            Done::Give(t, p, Some(g)) => marked!(
                "Bring the ",
                thing(t),
                " to ",
                who(p),
                ", for the ",
                thing(g),
                "."
            ),
            Done::Go(p) => marked!("Go to ", at(p), "."),
            Done::Beat(b, p, _) => marked!(
                "Beat the ",
                c.breeds[b].name.to_lowercase(),
                " at ",
                at(p),
                "."
            ),
            Done::Lead(p, to) => marked!("Bring ", who(p), " to ", at(to), "."),
            Done::Pay(p, n) => marked!("Give ", who(p), " ", format!("{n} coins"), "."),
            Done::Buy(t, p, 0) => marked!("Take the ", thing(t), " from ", who(p), "."),
            Done::Buy(t, p, n) => marked!(
                "Buy the ",
                thing(t),
                " from ",
                who(p),
                " for ",
                format!("{n} coins"),
                "."
            ),
            Done::Mend(w) => {
                let w = &self.facts.ways[w];
                marked!("Mend the way from ", at(w.from), " to ", at(w.to), ".")
            }
        }
    }
}
