//! What people say at a moment: of a favor they need, of what goes on or is about to, of their trade, and of
//! what they know. What they know is looked up in the world while they speak, so it is true.

use crate::Tale;
use crate::bind::{Bound, Claim, Frame, Used};
use crate::calendar::{Happening, Story, Time, between, day, hour, suits_day};
use crate::people::PersonId;
use content::tale::{Lines, Text, YEAR};
use core_::Rng;

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: content::tale::Phrase,
    pub claims: Vec<Claim>,
    /// The quest it is about.
    pub quest: Option<u32>,
    /// Only information, which others may give in the same words.
    pub plain: bool,
}

impl<'c> Tale<'c> {
    /// What somebody has to say, first what matters most. Stays the same for some hours.
    pub fn says(&self, p: PersonId, t: Time, story: &Story) -> Vec<Said> {
        let c: &'c content::Content = self.content;
        let me = &self.people[p as usize];
        let here = me.home;
        if self.whereabouts(p, t, story).asleep {
            return Vec::new();
        }
        let seed = Rng::new(self.facts.seed).fork("says");
        let mut rng = seed.nth(u64::from(p)).nth((t / 4.0) as u64);
        let mut out: Vec<Said> = Vec::new();
        let on = self.now(t, story);
        let mut add = |text: &Text, f: &Frame, quest: Option<u32>| {
            let mut claims = Vec::new();
            let text = self.phrase(text, f, here, (t, story), &mut claims);
            out.push(Said {
                text,
                claims,
                quest,
                plain: false,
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
                    add(&q.ask, f, Some(i as u32));
                }
                settled => {
                    let near =
                        self.facts.top(self.people[q.giver as usize].home) == self.facts.top(here);
                    let told: &[Text] = match settled {
                        Some((_, end)) => &shape.ends[*end].later,
                        None if asked => &shape.rumours,
                        None => &[],
                    };
                    if near && !told.is_empty() {
                        // Not by those it is about.
                        let may = |o| !f.0.iter().any(|n| n.1 == Bound::Person(o));
                        let matter = seed.fork("heard").nth(i as u64);
                        let mine = self.tells(p, told.len(), matter, may);
                        heard.extend(mine.into_iter().map(|k| (&told[k], f, i as u32)));
                    }
                }
            }
        }
        // What goes on, what was, and what is coming.
        let mut news: Vec<(&Text, Frame)> = Vec::new();
        let mut tell = |h: &Happening, all: &'c [Text], about: &str| {
            let matter = seed.fork(about).fork(c.events.name(h.event));
            for k in self.tells(p, all.len(), matter, |_| true) {
                let f = Frame(vec![("event".into(), Bound::Event(h.event))]);
                news.push((&all[k], f));
            }
        };
        for (h, _) in on.on.iter().filter(|(h, _)| self.felt(h.scope, here)) {
            tell(h, &c.events[h.event].says, "on");
        }
        for (h, s) in on.signs.iter().filter(|(h, _)| self.felt(h.scope, here)) {
            tell(h, &c.events[h.event].signs[*s].says, "signs");
        }
        for h in on.over.iter().filter(|h| self.felt(h.scope, here)) {
            tell(h, &c.events[h.event].after, "over");
        }
        if let Some((x, f)) = rng.pick(&news) {
            add(x, f, None);
        }
        let rumour = rng.pick(&heard);
        if let Some((x, f, i)) = rumour {
            add(x, f, Some(*i));
        }
        // Their own, and what everybody might say.
        let own = Frame(vec![("me".into(), Bound::Person(p))]);
        let trade = rng.pick(&self.voices.own[p as usize]);
        if let Some(x) = trade {
            add(x, &own, None);
        }
        // The resident can lead with local life, after their request and any current news.
        // Leave the rumour and their own topic available even when that happens.
        let opening = out.len() - usize::from(rumour.is_some()) - usize::from(trade.is_some());
        let mine = &self.voices.lines[p as usize];
        let mut local = Vec::new();
        // A few, for not every line finds something to speak of here.
        let mut tries: Vec<(f64, content::Ref<Lines>, &Text, bool)> = Vec::new();
        for (l, _, x) in c.lines.iter() {
            let time =
                x.hours.is_none_or(|h| between(hour(t), h)) && suits_day(&x.when, day(t), t, story);
            let who = self.voice_weight(x, me) * f64::from(x.weight);
            if !time || who <= 0.0 {
                continue;
            }
            let jokes: Vec<&Text> = mine
                .iter()
                .filter(|m| m.0 == l)
                .map(|m| &x.says[m.1])
                .collect();
            // The same subject should not come up on every visit to the same person.
            if x.local.is_some() {
                let plain = jokes.is_empty() || (!x.plain.is_empty() && rng.chance(0.3));
                let text = if plain {
                    rng.pick(&x.plain)
                } else {
                    rng.pick(&jokes).copied()
                };
                if let Some(text) = text {
                    local.push((who, l, text, plain));
                }
                continue;
            }
            // Whoever has a joke would rather tell it.
            let (text, keen) = match rng.pick(&jokes) {
                Some(x) => (Some(*x), 8.0),
                None => (rng.pick(&x.plain), 1.0),
            };
            if let Some(text) = text {
                let w = libm::log(1.0 - rng.unit()) / (who * keen);
                tries.push((w, l, text, jokes.is_empty()));
            }
        }
        tries.sort_by(|a, b| b.0.total_cmp(&a.0));
        // One typical local subject has about two chances in three to open a quiet chat.
        // Border towns can draw from both sides, but only one such subject per turn.
        if let Some(i) = rng.weighted(local.iter().map(|x| x.0).chain([0.55]))
            && let Some(topic) = local.get(i)
        {
            tries.insert(0, *topic);
        }
        let used = Used {
            soon: Some((t, here, story.clone())),
            ..Used::default()
        };
        let mut many = 0;
        for (_, i, x, plain) in tries.into_iter().take(10) {
            let l = &c.lines[i];
            let mut f = own.clone();
            let mut budget = 30;
            // The same people know the same things, and a joke is always about the same people.
            let r = Rng::new(self.facts.seed)
                .fork("knows")
                .nth(u64::from(p))
                .fork(c.lines.name(i));
            let r = if plain {
                r.nth(u64::from(day(t) % YEAR / 3))
            } else {
                r
            };
            let got = self.bind(&l.find, &mut f, &used, &r, &mut budget, &mut |f| {
                let mut claims = Vec::new();
                let text = self.phrase(x, f, here, (t, story), &mut claims);
                claims.extend(self.found(&l.find, f));
                Some(Said {
                    text,
                    claims,
                    quest: None,
                    plain,
                })
            });
            if let Some(s) = got {
                if l.local.is_some() {
                    out.insert(opening, s);
                } else {
                    out.push(s);
                }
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
