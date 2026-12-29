//! What items are made of when nobody drew them. A thing that is an item and names no model gets several looks from
//! here: a [`Craft`] says how such a thing is built, [`Piece`]s go in its sockets, and [`Stuff`]s cover it.
//!
//! All of it is chosen by words, as creatures are: those of the item's name, tags and abilities, then what [`Trait`]s
//! make of them ("ember" means fire, "worn" means old), then what every choice adds. So a file with nothing but a
//! name is enough, and a new blade or metal shows up on all that it suits.

use crate::creature::{Fit, N3, Sketch, SkinSketch};
use crate::formula::Word;
use crate::model::{Track, V3};
use crate::{Ability, Kind, Light, Model, Ref};
use serde::Deserialize;

/// What an item says about its making. Everything may be left out.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Make {
    /// Chosen by its words when not said, and known for every made item once content is read.
    pub craft: Option<Ref<Craft>>,
    /// Besides those of its name, tags and abilities.
    pub words: Vec<Word>,
    /// How many looks it has; each one of it that lies somewhere has one of them. 3 when not said.
    pub looks: u8,
    /// By part played, one of these.
    pub stuffs: Vec<(Word, Vec<Ref<Stuff>>)>,
    /// By slot, one of these, and never none.
    pub pieces: Vec<(Word, Vec<Ref<Piece>>)>,
    /// Where dials like to be, 0 to 1. `fine` and `age` are dials of every item.
    pub leans: Vec<(Word, f32)>,
    /// What went into each look, by folder and number. Known once content is read.
    #[serde(skip)]
    pub of: Vec<(Ref<Model>, Used)>,
}

/// What something is made with: folders, and numbers in them.
pub type Used = Vec<(&'static str, u16)>;

/// How a sort of item is built. Its sketch is drawn upright, facing south, in tiles. Formulas know its dials, `fine`
/// and `age` from 0 to 1, and every word the item has as 1.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Craft {
    /// What it is, in a line or two, for the encyclopedia.
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    /// How big, as a factor.
    #[serde(default = "same")]
    pub size: (f32, f32),
    #[serde(default = "half")]
    pub front: f32,
    /// Degrees it is turned when it lies about, not when it is held. Whichever way, it rests on the ground.
    #[serde(default)]
    pub lies: V3,
    #[serde(default)]
    pub hold: Hold,
    /// Where light catches on it now and then.
    #[serde(default)]
    pub glint: N3,
    pub sketch: Sketch,
    /// What moves on it, if there is a reason for it. Its own root is `root`.
    #[serde(default)]
    pub tracks: Vec<Track>,
}
impl Kind for Craft {
    const FOLDER: &'static str = "crafts";
    fn problems(&self, out: &mut Vec<String>) {
        plain(&self.sketch, out);
    }
}

/// How it sits in a hand: see [`crate::model::Grip`].
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Hold {
    pub at: N3,
    pub turn: V3,
    pub upright: bool,
    /// Its size there, as a factor.
    pub size: f32,
}
impl Default for Hold {
    fn default() -> Self {
        Self {
            at: N3::default(),
            turn: [-18.0, -24.0, 0.0],
            upright: false,
            size: 1.0,
        }
    }
}

/// Something for a socket of a craft: a blade, a guard, a stopper, a stone in its setting, what glows about it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub slot: Word,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    pub sketch: Sketch,
    #[serde(default)]
    pub tracks: Vec<Track>,
}
impl Kind for Piece {
    const FOLDER: &'static str = "pieces";
    fn problems(&self, out: &mut Vec<String>) {
        plain(&self.sketch, out);
    }
}

/// What something is made of, as it looks: a metal, a wood, a glass and what is in it. Each item has one stuff for each
/// part played, so all that is `metal` on a sword is the same metal.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stuff {
    /// The names of skins it can be.
    pub plays: Vec<Word>,
    #[serde(default)]
    pub fit: Fit,
    #[serde(default)]
    pub words: Vec<Word>,
    pub skin: SkinSketch,
}
impl Kind for Stuff {
    const FOLDER: &'static str = "stuffs";
    fn problems(&self, out: &mut Vec<String>) {
        if self.skin.ramp.is_none() && self.skin.any.is_empty() {
            out.push("a stuff has a ramp, or any of some".into());
        }
    }
}

/// What words mean for how an item looks: its element, its age, how well it is made.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Trait {
    /// Any of these words brings it.
    pub of: Vec<Word>,
    /// What it adds to them.
    #[serde(default)]
    pub words: Vec<Word>,
    #[serde(default)]
    pub leans: Vec<(Word, f32)>,
    /// What a weapon or wand with it does.
    #[serde(default)]
    pub does: Vec<Ref<Ability>>,
    /// What an item with it shines like, if its file says nothing else.
    #[serde(default)]
    pub light: Option<Light>,
}
impl Kind for Trait {
    const FOLDER: &'static str = "traits";
}

/// Items have no left and right side of their own and no gait, so some of what a sketch can say means nothing here.
fn plain(s: &Sketch, out: &mut Vec<String>) {
    s.problems(out);
    let bone =
        |b: &crate::creature::BoneSketch| b.both || b.phase.is_some() || !b.follows.is_empty();
    if !(s.limbs.is_empty() && s.grips.is_empty()) {
        out.push("an item has no limbs, and who holds it knows where".into());
    }
    if s.bones.iter().any(bone) || s.sockets.iter().any(|s| s.both || s.side.is_some()) {
        out.push("an item has no sides: mirror its parts instead".into());
    }
}

const fn same() -> (f32, f32) {
    (1.0, 1.0)
}
const fn half() -> f32 {
    0.6
}
