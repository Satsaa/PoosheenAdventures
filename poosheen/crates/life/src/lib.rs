//! Builds creatures and their movements.
//!
//! A [`Species`] is a design: a way of life, and everything that follows from it. Its members are grown from it
//! one by one, each a [`Creature`]: a model with clips, and what the game needs to know. All of it is chosen
//! among the files of `content/{plans,ways,features,coats,hides,gaits,acts,attacks,variants,kits,breeds,
//! showdowns}`, by how well they fit; see [`content::creature`] for what they say.
//!
//! Formulas in sketches know: `rank` (0 critter, 1 enemy or folk, 2 miniboss, 3 boss), `threat`, the dials and
//! `lets` of the sketch and of those it is fixed to, `side`, `i` and `n`, in features `hx hy hz`, and in what
//! clips bring along `tall` and `wide`. Tracks also know `phase`.

mod body;
mod creature;
mod design;
mod detail;
mod examples;
mod grow;
mod horn;
pub mod judge;
mod limbs;
mod motion;
pub mod shift;
mod species;

pub use content::Words;
pub use creature::{Chosen, Creature, Going, Stage, Strike};
pub use design::Asks;
pub use examples::{COUNTRIES, Entry, examples};
pub use species::{
    Circumstances, Species, best_of, burrows, local_enemy, pack_density, pack_threat, packs,
    plan_for, rank_word, region,
};

use content::creature::Plan;
use content::{Content, Ref};

/// One creature of a plan. For more of its kind, keep the [`Species`].
pub fn grow(plan: Ref<Plan>, c: &Circumstances, seed: u64, content: &Content) -> Creature {
    Species::new(plan, c, seed, content).member(0, content)
}

/// The creature the map speaks of.
pub fn creature(g: &core_::Grown, content: &Content) -> Option<Creature> {
    Some(Species::of(g, content)?.member(g.member, content))
}
