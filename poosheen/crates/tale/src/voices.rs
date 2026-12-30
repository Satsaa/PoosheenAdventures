//! Who tells which joke. A world has more people than there are good lines, and a line heard twice is a line
//! heard once too often, so lines are dealt out like cards: each has one teller. What is only information has
//! a plain form besides, which anybody may say who knows it.

use crate::Tale;
use crate::bind::{Bound, Frame, Used};
use crate::people::{Person, PersonId};
use content::tale::{Find, Lines, Text};
use content::{Content, Ref};
use core_::Rng;
use std::collections::BTreeMap;

/// How many people are asked whether a line is true of them.
const ASKED: usize = 12;

#[derive(Clone, Debug, Default)]
pub struct Voices<'c> {
    /// By person, of their trade or their character.
    pub own: Vec<Vec<&'c Text>>,
    /// By person, which text of which lines.
    pub lines: Vec<Vec<(Ref<Lines>, usize)>>,
}

impl<'c> Tale<'c> {
    /// Check geography both when assigning personal stories and when drawing shared remarks.
    pub(crate) fn voice_weight(&self, x: &Lines, p: &Person) -> f64 {
        x.who.weigh(|w| p.has(self.content, w))
            * x.local
                .as_ref()
                .map_or(1.0, |s| s.weigh(|w| self.facts.local(p.home, w)))
    }

    pub(crate) fn deal(&self) -> Voices<'c> {
        let c: &'c Content = self.content;
        let rng = Rng::new(self.facts.seed).fork("voices");
        let mut out = Voices {
            own: vec![Vec::new(); self.people.len()],
            lines: vec![Vec::new(); self.people.len()],
        };
        let callings = c.trades.iter().map(|(t, name, x)| {
            let is = move |p: &Person| p.trade == Some(t);
            (name, &x.says, Box::new(is) as Box<dyn Fn(&Person) -> bool>)
        });
        let figures = c.figures.iter().map(|(f, name, x)| {
            let is = move |p: &Person| p.figure == Some(f);
            (name, &x.says, Box::new(is) as Box<dyn Fn(&Person) -> bool>)
        });
        for (name, says, is) in callings.chain(figures) {
            let who = (0..self.people.len()).filter(|p| is(&self.people[*p]));
            let who = shuffled(who, &rng.fork("own").fork(name));
            if who.is_empty() {
                continue;
            }
            for (i, x) in says.iter().enumerate() {
                out.own[who[i % who.len()]].push(x);
            }
        }
        for (l, name, x) in c.lines.iter() {
            let suits: Vec<f64> = self
                .people
                .iter()
                .map(|p| self.voice_weight(x, p))
                .collect();
            for i in 0..x.says.len() {
                let mut r = rng.fork("lines").fork(name).nth(i as u64);
                // Whoever has much to say already leaves it to others.
                let mut tries: Vec<(f64, usize)> = suits
                    .iter()
                    .enumerate()
                    .filter(|w| *w.1 > 0.0)
                    .map(|(p, w)| {
                        let has = out.own[p].len() + 2 * out.lines[p].len();
                        let w = w / libm::pow(1.0 + has as f64, 3.0);
                        (libm::log(1.0 - r.unit()) / w, p)
                    })
                    .collect();
                tries.sort_by(|a, b| b.0.total_cmp(&a.0));
                let mut tries = tries.into_iter().take(ASKED);
                if let Some((_, p)) = tries.find(|(_, p)| self.true_of(x, *p as PersonId)) {
                    out.lines[p].push((l, i));
                }
            }
        }
        out
    }

    /// Whether somebody has whom or what a line speaks of. What comes and goes counts as had.
    fn true_of(&self, l: &Lines, p: PersonId) -> bool {
        if l.find.iter().any(|f| matches!(f, Find::Event(..))) {
            return true;
        }
        let mut f = Frame(vec![("me".into(), Bound::Person(p))]);
        let rng = Rng::new(self.facts.seed).fork("true").nth(u64::from(p));
        let none = Used::default();
        self.bind(&l.find, &mut f, &none, &rng, &mut 30, &mut |_| Some(()))
            .is_some()
    }

    /// Which of so many texts about a matter somebody tells, among those of their town who may.
    pub(crate) fn tells(
        &self,
        p: PersonId,
        many: usize,
        matter: Rng,
        may: impl Fn(PersonId) -> bool,
    ) -> Vec<usize> {
        let town = self.facts.top(self.people[p as usize].home);
        let all = self.towns.get(&town).into_iter().flatten().copied();
        let who = if may(p) {
            shuffled(all.filter(|o| may(*o)), &matter.nth(u64::from(town)))
        } else {
            Vec::new()
        };
        // Whoever lives alone has nobody to have heard it from.
        let me = who.iter().position(|o| *o == p).filter(|_| who.len() > 1);
        let step = who.len().max(1);
        me.map_or_else(Vec::new, |i| (i..many).step_by(step).collect())
    }
}

/// By the town they live in.
pub fn towns(tale: &Tale) -> BTreeMap<u32, Vec<PersonId>> {
    let mut out: BTreeMap<u32, Vec<PersonId>> = BTreeMap::new();
    for (i, p) in tale.people.iter().enumerate() {
        out.entry(tale.facts.top(p.home))
            .or_default()
            .push(i as PersonId);
    }
    out
}

fn shuffled<T>(all: impl IntoIterator<Item = T>, rng: &Rng) -> Vec<T> {
    let mut r = rng.fork("shuffled");
    let mut all: Vec<(u64, T)> = all.into_iter().map(|x| (r.next_u64(), x)).collect();
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}
