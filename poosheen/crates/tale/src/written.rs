//! What stands on graves, milestones and riddle stones. Dealt out like jokes ([`crate::voices`]): no two stones of a
//! world say the same, and a stone for which nothing is left has been worn smooth.

use crate::Tale;
use crate::bind::{Bound, Claim, Frame, Used};
use crate::calendar::Story;
use crate::facts::PlaceId;
use crate::people::PersonId;
use content::tale::Inscription;
use content::{Ref, Tag};
use core_::{Point, Rng, World};
use std::collections::{BTreeMap, BTreeSet};

/// Neighbors who are asked whether they had a stone put up.
const ASKED: usize = 6;
/// Tiles from a place at which a stone can still say which way things lie, as seen from that place.
const HERE: i32 = 14;

fn apart(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl Tale<'_> {
    /// By number among the things of the surface, what is written on them.
    pub fn written(&self, world: &World) -> BTreeMap<u32, String> {
        let c = self.content;
        let mut out = BTreeMap::new();
        let Some(area) = world.areas.first() else {
            return out;
        };
        let bears = |t: &[Tag], i: &Inscription| i.on.iter().any(|w| t.iter().any(|t| t.0 == w.0));
        let rng = Rng::new(self.facts.seed).fork("written");
        let mut stones: Vec<(u64, usize)> = area
            .things
            .iter()
            .enumerate()
            .filter(|(_, t)| usize::from(t.thing) < c.things.len())
            .filter(|(_, t)| {
                let tags = &c.things[Ref::new(t.thing)].tags;
                c.inscriptions.iter().any(|i| bears(tags, i.2))
            })
            .map(|(k, t)| (rng.at(t.at.x, t.at.y).next_u64(), k))
            .collect();
        stones.sort_unstable();
        let mut said: BTreeSet<(u16, usize)> = BTreeSet::new();
        for (_, k) in stones {
            let t = &area.things[k];
            let tags = &c.things[Ref::new(t.thing)].tags;
            let mut r = rng.at(t.at.x, t.at.y).fork("text");
            let mut left: Vec<(u64, Ref<Inscription>, usize)> = c
                .inscriptions
                .iter()
                .filter(|i| bears(tags, i.2))
                .flat_map(|(i, _, x)| (0..x.says.len()).map(move |n| (i, n)))
                .filter(|(i, n)| !said.contains(&(i.index, *n)))
                .map(|(i, n)| (r.next_u64(), i, n))
                .collect();
            left.sort_unstable_by_key(|l| l.0);
            let who = self.neighbors(t.at);
            let here = (0..self.facts.places.len() as PlaceId)
                .filter(|p| self.facts.places[*p as usize].within.is_none())
                .min_by_key(|p| apart(self.facts.places[*p as usize].at, t.at));
            let Some(here) = here else { break };
            let near = apart(self.facts.places[here as usize].at, t.at) <= HERE;
            let found = left.into_iter().take(8).find_map(|(_, i, n)| {
                let text = who
                    .iter()
                    .find_map(|p| self.stone(i, n, *p, here, near, &r))?;
                Some(((i.index, n), text))
            });
            if let Some((which, text)) = found {
                said.insert(which);
                out.insert(k as u32, text);
            }
        }
        out
    }

    fn neighbors(&self, at: Point) -> Vec<PersonId> {
        let far = |p: &PersonId| {
            let home = self.facts.top(self.people[*p as usize].home);
            (apart(self.facts.places[home as usize].at, at), *p)
        };
        let mut all: Vec<PersonId> = (0..self.people.len() as PersonId)
            .filter(|p| !self.people[*p as usize].family.is_empty())
            .collect();
        all.sort_by_key(far);
        // Not always the same few of a town.
        let mut r = Rng::new(self.facts.seed).fork("neighbors").at(at.x, at.y);
        let mut all: Vec<_> = all
            .into_iter()
            .take(4 * ASKED)
            .map(|p| (r.next_u64(), p))
            .collect();
        all.sort_unstable();
        all.into_iter().take(ASKED).map(|p| p.1).collect()
    }

    /// One text as somebody would have it cut, if there is what it speaks of.
    fn stone(
        &self,
        i: Ref<Inscription>,
        n: usize,
        who: PersonId,
        here: PlaceId,
        near: bool,
        rng: &Rng,
    ) -> Option<String> {
        let x = &self.content.inscriptions[i];
        let mut f = Frame(vec![("me".into(), Bound::Person(who))]);
        let r = rng.fork("found").nth(u64::from(who));
        self.bind(&x.find, &mut f, &Used::default(), &r, &mut 30, &mut |f| {
            let mut claims = Vec::new();
            let text = self.fill(&x.says[n], f, here, (0.0, &Story::default()), &mut claims);
            let shows = claims.iter().any(|c| matches!(c, Claim::Toward(..)));
            (near || !shows).then_some(text)
        })
    }
}
