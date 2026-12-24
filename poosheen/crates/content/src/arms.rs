//! What a weapon is worth and what a wand costs, when its file does not say. An item whose name has the word of an
//! [`Arm`] in it is of that sort, and gets from it what it leaves open. It is filled in while content is read, so
//! whoever asks finds all of it on the [`Item`].

use crate::craft::{gather, names};
use crate::formula::Word;
use crate::{Ability, Content, Item, Kind, Ref, Thing, Uses};
use serde::Deserialize;

/// Magic comes back by itself up to here, wherever one is and however little one has. What a plan counts on never
/// costs more, so that nobody is left before a door with an empty wand.
pub const WELLS_UP: u8 = 2;

/// A sort of weapon or wand.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Arm {
    /// Words that name one.
    pub of: Vec<Word>,
    /// As an [`Item`] has them.
    pub reach: f32,
    pub speed: f32,
    pub strength: f32,
    #[serde(default)]
    pub does: Vec<Ref<Ability>>,
    /// For all that do not say what using them costs.
    #[serde(default)]
    pub uses: Uses,
}
impl Kind for Arm {
    const FOLDER: &'static str = "arms";
}

impl Content {
    /// What a thing teaches whoever finds it, and what they need to have for that.
    pub fn teaches(&self, t: Ref<Thing>) -> (&[Ref<Ability>], &[Ref<Ability>]) {
        let grants = |t: Ref<Thing>| -> &[Ref<Ability>] {
            self.things[t].item.as_ref().map_or(&[], |i| &i.grants)
        };
        let with = self.things[t].item.as_ref().and_then(|i| i.with);
        (grants(t), with.map_or(&[], grants))
    }

    /// The sort of weapon a thing is: what its name says last counts first.
    pub fn arm_of(&self, name: &str, thing: &Thing) -> Option<&Arm> {
        let sort = |w: &crate::Words| {
            let mut all = self.arms.iter();
            all.find(|a| a.2.of.iter().any(|o| w.has(o))).map(|a| a.2)
        };
        names(name, thing).iter().find_map(sort)
    }

    /// Fills in what weapons and wands do not say themselves, and looks after what plans count on.
    pub(crate) fn arm(&mut self, problems: &mut Vec<String>) {
        let all: Vec<Ref<Thing>> = self.things.iter().map(|(r, ..)| r).collect();
        for r in all {
            let (name, thing) = (self.things.name(r), &self.things[r]);
            let Some(mut item) = thing.item.clone() else {
                continue;
            };
            if let Some(arm) = self.arm_of(name, thing) {
                item.reach = item.reach.or(Some(arm.reach));
                item.speed = item.speed.or(Some(arm.speed));
                item.strength = item.strength.or(Some(arm.strength));
                if item.uses == Uses::Kept {
                    item.uses = arm.uses;
                }
                let told = gather(self, name, thing).1;
                let told = told.iter().flat_map(|t| &self.traits[*t].does);
                for a in arm.does.iter().chain(told) {
                    if !item.does.contains(a) && !item.grants.contains(a) {
                        item.does.push(*a);
                    }
                }
            }
            let wrong = self.unsafe_to_count_on(&item);
            problems.extend(wrong.map(|p| format!("things/{name}.ron: {p}")));
            self.things[r].item = Some(item);
        }
    }

    fn unsafe_to_count_on(&self, item: &Item) -> Option<&'static str> {
        let plain = |t: Ref<Thing>| self.things[t].item.as_ref();
        if let Uses::Spends(t) = item.uses
            && plain(t).is_none_or(|i| i.uses != Uses::Refills)
        {
            return Some("what it spends is no item that `Refills`");
        }
        if let Some(t) = item.with
            && plain(t).is_none_or(|i| i.grants.is_empty() || i.with.is_some())
        {
            return Some("what it goes with teaches nothing by itself");
        }
        if item.grants.is_empty() {
            return None;
        }
        match item.uses {
            Uses::Once | Uses::Breaks(_) => Some("what teaches something may not be gone for good"),
            Uses::Magic(n) if n > WELLS_UP => {
                Some("what teaches something may not cost more magic than comes back by itself")
            }
            _ => None,
        }
    }
}
