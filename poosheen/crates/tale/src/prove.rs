//! Walks a quest through, hour by hour, in the world as it is: with people where they are at that time, with
//! events when they come, and with what can be had. What cannot be walked cannot be done.

use crate::Tale;
use crate::bind::AHEAD;
use crate::calendar::{Happening, Story, Time, between, hour};
use crate::facts::PlaceId;
use crate::people::{BACK, Moment, PersonId};
use crate::quests::{Deed, Done, Quest};

/// Tiles a hero covers in an hour of the day, detours counted in.
pub const PACE: f64 = 90.0;

/// Minutes looked at apart.
const STEP: f64 = 0.25;

/// Hours a talk or a deed takes.
const TAKES: f64 = 0.25;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Walk {
    /// When and where each deed is done.
    pub visits: Vec<(Time, PlaceId)>,
    /// Hours on the road.
    pub walked: f64,
}

/// What goes on, looked up a stretch at a time.
struct Ahead<'t, 'c> {
    tale: &'t Tale<'c>,
    from: Time,
    to: Time,
    on: Vec<Happening>,
    story: Story,
}

impl Ahead<'_, '_> {
    fn at(&mut self, t: Time) -> &[Happening] {
        if self.to == 0.0 || t < self.from + BACK + 1.0 || t > self.to - 1.0 {
            (self.from, self.to) = (t - BACK - 4.0, t + 72.0);
            self.on = self
                .tale
                .calendar
                .during(self.from, self.to, &self.story, self.tale.content);
        }
        &self.on
    }
}

impl Tale<'_> {
    /// Does the deeds of a quest up to one of its ends, one after the other, from a time on.
    ///
    /// # Errors
    /// What it fails at.
    pub fn walk(&self, q: &Quest, end: usize, from: Time) -> Result<Walk, String> {
        let known = self.known();
        let mut ahead = Ahead {
            tale: self,
            from: 0.0,
            to: 0.0,
            on: Vec::new(),
            story: Story::default(),
        };
        let asks = Deed {
            what: Done::Talk(q.giver),
            frame: 0,
            during: q.during,
            hours: None,
            within: None,
            needs: Vec::new(),
            says: None,
            log: None,
            questions: Vec::new(),
            reminder: None,
            handholding: None,
            objective: None,
            count: 1,
            target: None,
            optional: Vec::new(),
        };
        let start = self.people[q.giver as usize].home;
        let deeds: Vec<&Deed> = std::iter::once(&asks).chain(q.way(end)).collect();
        for d in &deeds {
            if !(d.needs.is_empty() || d.needs.iter().any(|a| known.can.contains_key(a))) {
                return Err("asks for what nobody can have".into());
            }
        }
        let mut hands = Vec::new();
        for d in &deeds {
            match d.what {
                Done::Take(t, ..) | Done::Buy(t, ..) => hands.push(t),
                Done::Give(t, _, gets) => {
                    let i = hands
                        .iter()
                        .position(|h| *h == t)
                        .ok_or("gives away what was never had")?;
                    hands.remove(i);
                    hands.extend(gets);
                }
                _ => {}
            }
        }
        let mut out = Walk::default();
        let mut led: Vec<(PersonId, PlaceId)> = Vec::new();
        let (mut now, mut at) = (from, start);
        let mut i = 0;
        // The earliest a deed may be done, put off when what comes after it must follow quickly.
        let mut not_before = vec![from; deeds.len()];
        let mut tries = 0;
        while i < deeds.len() {
            let d = deeds[i];
            // From when it is asked for, the calendar knows that somebody waits.
            let waits = match out.visits.first() {
                Some(v) if i > 0 => self.awaits(q, 0, v.0),
                _ => Vec::new(),
            };
            if waits != ahead.story.awaited {
                ahead.story.awaited = waits;
                (ahead.from, ahead.to) = (0.0, 0.0);
            }
            let latest = d.within.map(|w| now + f64::from(w));
            let done = self.earliest(d, q, now.max(not_before[i]), at, &led, &mut ahead);
            let late = match (&done, latest) {
                (Some((t, _)), Some(l)) => *t > l,
                (None, None) => return Err(format!("deed {i} cannot be done: {:?}", d.what)),
                (None, Some(_)) => true,
                _ => false,
            };
            if late {
                // Set out later from the deed before, so that this one can follow in time.
                tries += 1;
                if i == 0 || tries > 200 {
                    return Err(format!("deed {i} cannot be done in time"));
                }
                i -= 1;
                not_before[i] = out.visits[i].0 + 0.5;
                out.visits.truncate(i);
                led.retain(|l| !matches!(deeds[i].what, Done::Lead(p, _) if p == l.0));
                (now, at) = out
                    .visits
                    .last()
                    .map_or((from, start), |v| (v.0 + TAKES, v.1));
                continue;
            }
            let Some((t, place)) = done else { continue };
            if let Done::Lead(p, to) = d.what {
                led.push((p, to));
            }
            out.visits.push((t, place));
            (now, at) = (t + TAKES, place);
            i += 1;
        }
        let road = out
            .visits
            .windows(2)
            .map(|w| self.facts.apart(w[0].1, w[1].1) / PACE);
        out.walked = road.sum();
        Ok(out)
    }

    /// When and where a deed can be done at the earliest by someone who is at a place now.
    fn earliest(
        &self,
        d: &Deed,
        q: &Quest,
        now: Time,
        at: PlaceId,
        led: &[(PersonId, PlaceId)],
        ahead: &mut Ahead,
    ) -> Option<(Time, PlaceId)> {
        let known = self.known();
        let there = |p: PlaceId| now + self.facts.apart(at, p) / PACE;
        let (person, fixed) = match d.what {
            Done::Talk(p) | Done::Give(_, p, _) | Done::Pay(p, _) | Done::Buy(_, p, _) => {
                (Some(p), None)
            }
            Done::Take(_, p, _) | Done::Go(p) | Done::Beat(_, p, _) => (None, Some(p)),
            // Whoever is led walks along from where they were last spoken to.
            Done::Lead(_, p) => (None, Some(p)),
            Done::Mend(w) => (None, Some(self.facts.ways[w].from)),
        };
        if fixed.is_some_and(|p| !known.reached(p)) {
            return None;
        }
        // One that was led somewhere is there.
        let person_at = person
            .and_then(|p| led.iter().rev().find(|l| l.0 == p))
            .map(|l| l.1);
        let mut t = now;
        // Whoever only asks at certain times may have to be waited for longer: nobody is waiting yet.
        let ahead_days = if ahead.story.awaited.is_empty() {
            4 * AHEAD
        } else {
            AHEAD
        };
        let end = now + f64::from(ahead_days) * 24.0;
        while t < end {
            if let Some(e) = d.during {
                // Straight on to when it is next.
                let place = fixed
                    .or(person_at)
                    .or_else(|| person.map(|p| self.people[p as usize].home))?;
                let h = self.calendar.next(
                    e,
                    place,
                    t,
                    ahead_days,
                    &self.facts,
                    &ahead.story,
                    self.content,
                )?;
                t = t.max(h.from);
            }
            if d.hours.is_some_and(|h| !between(hour(t), h)) {
                t += STEP;
                continue;
            }
            let place = match (fixed.or(person_at), person) {
                (Some(p), _) => Some(p),
                (None, Some(p)) => {
                    let story = Story::default();
                    let m = Moment {
                        facts: &self.facts,
                        content: self.content,
                        people: &self.people,
                        quests: std::slice::from_ref(q),
                        story: &story,
                        on: ahead.at(t),
                    };
                    let w = m.whereabouts(p, t);
                    let held = q.held.iter().any(|h| h.who == p);
                    ((held || !w.asleep) && w.coming.is_none()).then_some(w.place)
                }
                _ => None,
            };
            if let Some(p) = place.filter(|p| known.reached(*p) && there(*p) <= t) {
                return Some((t, p));
            }
            t += STEP;
        }
        None
    }
}
