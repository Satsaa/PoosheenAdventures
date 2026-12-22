//! What people say at a moment: of a favor they need, of what goes on or is about to, of their trade, and of
//! what they know. What they know is looked up in the world while they speak, so it is true.

use crate::Tale;
use crate::bind::{Bound, Claim, Frame, Used};
use crate::calendar::{Story, Time, between, day, hour, suits_day};
use crate::people::PersonId;
use content::tale::{Text, YEAR};
use core_::Rng;

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub claims: Vec<Claim>,
    /// The quest it is about.
    pub quest: Option<u32>,
}

impl Tale<'_> {
    /// What somebody has to say, first what matters most. Stays the same for some hours.
    pub fn says(&self, p: PersonId, t: Time, story: &Story) -> Vec<Said> {
        let c = self.content;
        let me = &self.people[p as usize];
        let here = me.home;
        if self.whereabouts(p, t, story).asleep {
            return Vec::new();
        }
        let mut rng = Rng::new(self.facts.seed)
            .fork("says")
            .nth(u64::from(p))
            .nth((t / 4.0) as u64);
        let mut out: Vec<Said> = Vec::new();
        let on = self.now(t, story);
        let mut add = |text: &Text, f: &Frame, quest: Option<u32>| {
            let mut claims = Vec::new();
            let text = self.fill(text, f, here, t, &mut claims);
            out.push(Said {
                text,
                claims,
                quest,
            });
        };
        // Quests: those one asks for, and those one hears of.
        let mut heard = Vec::new();
        for (i, q) in self.quests.iter().enumerate() {
            let shape = &c.quests[q.shape];
            let f = &q.frames[0];
            let asked = q.during.is_none_or(|e| on.is_on(e, |s| self.felt(s, here)));
            match story.settled.get(&(i as u32)) {
                None if q.giver == p && asked => {
                    if let Some(x) = rng.fork("asks").pick(&shape.asks) {
                        add(x, f, Some(i as u32));
                    }
                }
                None => {
                    let near =
                        self.facts.top(self.people[q.giver as usize].home) == self.facts.top(here);
                    // Not by those it is about.
                    let own = f.0.iter().any(|n| n.1 == Bound::Person(p));
                    if near && !own && asked {
                        heard.extend(shape.rumours.iter().map(|x| (x, f, i as u32)));
                    }
                }
                Some((_, end))
                    if self.facts.top(self.people[q.giver as usize].home)
                        == self.facts.top(here) =>
                {
                    heard.extend(shape.ends[*end].later.iter().map(|x| (x, f, i as u32)));
                }
                Some(_) => {}
            }
        }
        // What goes on, what was, and what is coming.
        let mut news: Vec<(&Text, Frame)> = Vec::new();
        for (h, _) in on.on.iter().filter(|(h, _)| self.felt(h.scope, here)) {
            let f = Frame(vec![("event".into(), Bound::Event(h.event))]);
            news.extend(c.events[h.event].says.iter().map(|x| (x, f.clone())));
        }
        for (h, s) in on.signs.iter().filter(|(h, _)| self.felt(h.scope, here)) {
            let f = Frame(vec![("event".into(), Bound::Event(h.event))]);
            news.extend(
                c.events[h.event].signs[*s]
                    .says
                    .iter()
                    .map(|x| (x, f.clone())),
            );
        }
        if news.is_empty() {
            for h in on.over.iter().filter(|h| self.felt(h.scope, here)) {
                let f = Frame(vec![("event".into(), Bound::Event(h.event))]);
                news.extend(c.events[h.event].after.iter().map(|x| (x, f.clone())));
            }
        }
        // Neighbors take turns, so that a street does not speak with one mouth.
        let turn = p as usize + (t / 24.0) as usize;
        if !news.is_empty() && rng.chance(0.7) {
            let (x, f) = &news[turn % news.len()];
            add(x, f, None);
        }
        if rng.chance(0.5)
            && let Some((x, f, i)) = rng.pick(&heard)
        {
            add(x, f, Some(*i));
        }
        // Their own, and what everybody might say.
        let own = Frame(vec![("me".into(), Bound::Person(p))]);
        let trade = me.trade.iter().flat_map(|t| &c.trades[*t].says);
        let figure = me.figure.iter().flat_map(|f| &c.figures[*f].says);
        let says: Vec<&Text> = trade.chain(figure).collect();
        if let Some(x) = rng.pick(&says) {
            add(x, &own, None);
        }
        let weights: Vec<f64> = c
            .lines
            .iter()
            .map(|(_, _, l)| {
                let time = l.hours.is_none_or(|h| between(hour(t), h))
                    && suits_day(&l.when, day(t), t, story);
                let who = l.who.weigh(|w| me.has(c, w));
                if time { who * f64::from(l.weight) } else { 0.0 }
            })
            .collect();
        // A few, for not every line finds something to speak of here.
        let mut tries: Vec<(f64, usize)> = weights
            .iter()
            .enumerate()
            .filter(|w| *w.1 > 0.0)
            .map(|(i, w)| (libm::log(1.0 - rng.unit()) / w, i))
            .collect();
        tries.sort_by(|a, b| b.0.total_cmp(&a.0));
        let used = Used {
            soon: Some((t, here)),
            ..Used::default()
        };
        let mut many = 0;
        for (_, i) in tries.into_iter().take(10) {
            let l = &c.lines[content::Ref::new(i as u16)];
            let mut f = own.clone();
            let mut budget = 30;
            // The same people know the same things all year.
            let r = Rng::new(self.facts.seed)
                .fork("knows")
                .nth(u64::from(p))
                .nth(i as u64);
            let r = r.nth(u64::from(day(t) % YEAR / 3));
            let got = self.bind(&l.find, &mut f, &used, &r, &mut budget, &mut |f| {
                let x = &l.says[turn % l.says.len()];
                let mut claims = Vec::new();
                let text = self.fill(x, f, here, t, &mut claims);
                claims.extend(self.found(&l.find, f));
                Some(Said {
                    text,
                    claims,
                    quest: None,
                })
            });
            if let Some(s) = got {
                out.push(s);
                many += 1;
                if many == 2 {
                    break;
                }
            }
        }
        out
    }

    /// What is claimed just by having been found.
    fn found(&self, finds: &[content::tale::Find], f: &Frame) -> Vec<Claim> {
        use content::tale::Find;
        let mut out = Vec::new();
        for x in finds {
            match x {
                Find::Thing(n, w) => {
                    if let (Some(t), Some(p)) =
                        (f.thing(n), w.lies.as_ref().and_then(|l| f.place(l)))
                    {
                        out.push(Claim::Lies(t, p));
                    }
                }
                Find::Person(n, w) => {
                    if let (Some(p), Some((k, Some(o)))) =
                        (f.person(n), w.kin.as_ref().map(|(k, o)| (*k, f.person(o))))
                    {
                        out.push(Claim::Kin(o, k, p));
                    }
                }
                _ => {}
            }
        }
        out
    }
}
