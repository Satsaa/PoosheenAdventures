//! What items are found in or shown on. Nothing worth taking lies on bare ground: whoever puts an item into the world
//! asks [`Content::holder`] for a thing that suits it and the place, and puts that. Which things there are, what they
//! are for and where they stand is all in their files, under `holds`.

use crate::{Content, Factors, Ref, Thing, Uses, Wanted, weigh};
use core_::Rng;
use serde::Deserialize;

/// How much an item is worth to whoever finds it. Great ones are given great places.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Worth {
    /// Bread, tools, honey.
    Plain,
    /// A treasure, a key.
    Fine,
    /// What one goes a long way for, and has for good.
    Great,
}

/// Can contain an item, or have it lie on top for all to see.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Holder {
    /// Tags of the items it is for, and how much. Unsaid, it is for any.
    #[serde(default)]
    pub takes: Vec<(Wanted, f32)>,
    /// From the least that is put there to the most.
    #[serde(default = "all")]
    pub worth: (Worth, Worth),
    /// Items lie on it to be seen, for whoever comes to that place. Otherwise it is opened first.
    #[serde(default)]
    pub shown: bool,
    /// A mechanism can keep it shut until something is done.
    #[serde(default)]
    pub locks: bool,
    /// Tiles from the ground to where items lie on it, or to its rim.
    pub top: f32,
    /// How much more often it is chosen where these words hold: tags of the country, the scene, the place, the room.
    #[serde(default)]
    pub at: Factors,
    /// Only where one of these words holds.
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(default = "one")]
    pub weight: f32,
    /// What is in one that merely stands about.
    #[serde(default)]
    pub usual: Option<Usual>,
}

const fn all() -> (Worth, Worth) {
    (Worth::Plain, Worth::Great)
}
const fn one() -> f32 {
    1.0
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Usual {
    /// Items with one of these tags, as likely as each other.
    pub any: Vec<Wanted>,
    /// How often there is anything at all.
    pub chance: f32,
    /// From how many to how many.
    #[serde(default = "single")]
    pub many: (u8, u8),
}
const fn single() -> (u8, u8) {
    (1, 1)
}

impl Holder {
    /// How readily it is used for an item, wherever it stands: 0 if it is not for such ones.
    pub fn takes(&self, item: &Thing) -> f64 {
        if !(self.worth.0..=self.worth.1).contains(&item.worth()) {
            return 0.0;
        }
        if self.takes.is_empty() {
            return 1.0;
        }
        let of = self.takes.iter().filter(|(w, _)| item.is(w)).map(|t| t.1);
        f64::from(of.fold(0.0, f32::max))
    }

    pub(crate) fn problems(&self, solid: bool, out: &mut Vec<String>) {
        if self.worth.0 > self.worth.1 {
            out.push("worth goes from the least to the most".into());
        }
        if self.shown && self.locks {
            out.push("what lies there for all to see is not locked up".into());
        }
        if !solid {
            out.push("one stands beside what holds something, so it has to be solid".into());
        }
        if let Some(u) = &self.usual
            && (u.many.0 == 0 || u.many.0 > u.many.1)
        {
            out.push("how many there are in it goes from at least one to more".into());
        }
    }
}

impl Thing {
    /// What it is worth as a find: what its file says, or else by what it is.
    pub fn worth(&self) -> Worth {
        let Some(i) = &self.item else {
            return Worth::Plain;
        };
        i.worth.unwrap_or_else(|| {
            let kept = i.uses == Uses::Kept;
            if kept && !i.grants.is_empty() {
                Worth::Great
            } else if i.uses == Uses::Once || self.tags.iter().any(|t| t.0 == "treasure") {
                Worth::Fine
            } else {
                Worth::Plain
            }
        })
    }

    fn is(&self, w: &Wanted) -> bool {
        self.tags.iter().any(|t| t.0 == w.0)
    }
}

/// Where a holder is wanted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seat {
    /// In the middle of a place, where one looks first.
    Middle,
    /// Somewhere in it.
    Aside,
    /// Where everybody is to see it at once: only what shows its item will do.
    Shown,
    /// Out of reach until something is done: only what can be kept shut will do.
    Shut,
}

impl Content {
    /// How well a thing suits an item there: 0 for one that does not. It takes one tile, for that is all there may be.
    pub fn suits(
        &self,
        holder: Ref<Thing>,
        item: Ref<Thing>,
        seat: Seat,
        has: impl Fn(&str) -> bool,
    ) -> f64 {
        let (t, item) = (&self.things[holder], &self.things[item]);
        let Some(h) = &t.holds else { return 0.0 };
        let out = t.size != (1, 1)
            || !(h.only.is_empty() || h.only.iter().any(|w| has(w)))
            || seat == Seat::Shown && !h.shown
            || seat == Seat::Shut && !h.locks;
        if out {
            return 0.0;
        }
        // The middle of a place is for what is worth looking at.
        let seen = match (seat, h.shown, item.worth()) {
            (Seat::Middle, true, Worth::Great) => 12.0,
            (Seat::Middle, true, Worth::Fine) => 2.5,
            (Seat::Aside, true, _) => 0.4,
            _ => 1.0,
        };
        f64::from(h.weight) * h.takes(item) * weigh(&h.at, has) * seen
    }

    /// Something to put an item in or on. `None` only if no file is for such an item at all.
    pub fn holder(
        &self,
        item: Ref<Thing>,
        seat: Seat,
        has: impl Fn(&str) -> bool,
        rng: &mut Rng,
    ) -> Option<Ref<Thing>> {
        let all = self.things.iter();
        let fits = all.map(|(r, _, _)| self.suits(r, item, seat, &has));
        rng.weighted(fits.collect::<Vec<_>>())
            .map(|i| Ref::new(i as u16))
    }

    /// What is in a thing that nobody put anything into, by its seed. Never what one needs, what is kept for good, or
    /// what lives somewhere else.
    pub fn usual(&self, holder: Ref<Thing>, seed: u64) -> Vec<Ref<Thing>> {
        let holds = self.things[holder].holds.as_ref();
        let Some(u) = holds.and_then(|h| h.usual.as_ref()) else {
            return Vec::new();
        };
        let mut rng = Rng::new(seed).fork("usual");
        if !rng.chance(f64::from(u.chance)) {
            return Vec::new();
        }
        let common = |t: &Thing| {
            t.worth() < Worth::Great
                && t.lives.is_empty()
                && t.item.as_ref().is_some_and(|i| i.uses != Uses::Once)
        };
        let all: Vec<Ref<Thing>> = self
            .things
            .iter()
            .filter(|(_, _, t)| common(t) && u.any.iter().any(|w| t.is(w)))
            .map(|t| t.0)
            .collect();
        let many = u.many.0 + rng.below(usize::from(u.many.1 - u.many.0) + 1) as u8;
        (0..many).filter_map(|_| rng.pick(&all).copied()).collect()
    }
}
