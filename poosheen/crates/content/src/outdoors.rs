//! What the open land is furnished with: ways across, how places show themselves, and what grows.
//!
//! Factors by words (`at`) are multiplied for every word met, and 1 when none is. The words are tags of the biome
//! around, `"high"` and `"shore"` by the lie of the land, and what each kind says below.

use crate::{Content, Kind, Place, Ref, Scene, Shell, Tag, Thing, Wanted};
use serde::Deserialize;

pub type Factors = Vec<(String, f32)>;

/// The weight something gets where these words hold.
pub fn weigh(at: &[(String, f32)], has: impl Fn(&str) -> bool) -> f64 {
    at.iter()
        .filter(|(w, _)| has(w))
        .map(|(_, f)| f64::from(*f))
        .product()
}

/// A way from one piece of ground to another. What it asks of the player follows from what it is made of.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Crossing {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub over: Over,
    /// More words: why it is there (`"route"`, `"shortcut"`, `"reward"`, `"back"`), `"start"` where the
    /// adventure begins, `"far"` toward its end, `"wide"` over more than 6 tiles.
    #[serde(default)]
    pub at: Factors,
    /// Only where all of these words hold.
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(default = "one")]
    pub weight: f32,
    pub lay: Vec<Lay>,
}
impl Kind for Crossing {
    const FOLDER: &'static str = "crossings";
    fn problems(&self, out: &mut Vec<String>) {
        if self.lay.is_empty() {
            out.push("a crossing has to be made of something".into());
        }
    }
}

/// What lies between.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Over {
    /// A wall this many tiers high, from and to.
    Wall(u8, u8),
    /// Water this many tiles wide.
    Water(u8, u8),
    /// Nothing at all, this many tiles wide.
    Void(u8, u8),
    /// A narrow place in level ground, shut from side to side.
    Neck,
    /// Two places on the same level or not, this far from each other as the crow flies.
    Apart(f32, f32),
    /// From the land up to the islands above.
    Sky,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Lay {
    /// A span from one side to the other, this many tiles wide.
    Span(Ref<Thing>, (u8, u8)),
    /// One of these stands wherever one sets foot on it. All that stand there have the same.
    Bar(Vec<(Ref<Thing>, f32)>),
    /// One of these, on the near side, or on both.
    Bank(Ref<Thing>, bool),
    /// The place is filled up with these.
    Fill(Vec<(Ref<Thing>, f32)>),
    /// Through the ground, by such a place with an entrance on either side.
    Through(Vec<(Ref<Place>, f32)>),
    /// One of these on either side, and who steps on one comes out at the other. By the water's edge or in the
    /// water, if that is where the thing stands; a second thing leads out to it.
    Ends(Ref<Thing>, Option<Ref<Thing>>),
}

/// How a place shows itself to whoever stands before it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Front {
    #[serde(default)]
    pub about: String,
    /// Tags of places it is for. Any one is enough.
    pub of: Vec<Wanted>,
    /// More words: tags of the place, and what it is there for: `"first"`, `"key"`, `"end"`, `"way"`, `"secret"` or
    /// `"reward"`.
    #[serde(default)]
    pub at: Factors,
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(default = "one")]
    pub weight: f32,
    pub build: Setting,
    /// On both sides of the way in, two tiles from it.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub beside: Vec<(Ref<Thing>, f32)>,
    /// More of them, further out and along the wall, so many on each side: what says from afar what sort of place it is.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub flanks: Vec<(Ref<Thing>, f32)>,
    #[serde(default)]
    pub flanked: (u8, u8),
    /// Set into the wall over the way in, as the sails of a mill are.
    #[serde(default)]
    pub over: Option<Ref<Thing>>,
    /// What one walks through toward it, where there is room: a scene, the middle of whose first row lies before the
    /// door, and whose last row a road may come to.
    #[serde(default)]
    pub court: Vec<(Ref<Scene>, f32)>,
}
impl Kind for Front {
    const FOLDER: &'static str = "fronts";
}

#[derive(Deserialize, Debug, Clone)]
pub enum Setting {
    /// In a wall that looks south and runs straight for so many tiles.
    Wall(Ref<Thing>, u8),
    /// A building, from and to so many tiles wide and deep, with so many floors, and fallen in to so many percent.
    House {
        shells: Vec<(Ref<Shell>, f32)>,
        wide: (u8, u8),
        deep: (u8, u8),
        floors: (u8, u8),
        #[serde(default)]
        ruin: (u8, u8),
    },
    /// A hole one drops into. A beam lifts one back up, or not.
    Hole(Ref<Thing>, bool),
    /// A large thing with the way in at the middle of its foot.
    Body(Ref<Thing>),
}

/// Something that grows or lies about by itself.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Growth {
    #[serde(default)]
    pub about: String,
    /// More words: the tags of the ground it stands on.
    pub at: Factors,
    /// Only where one of these words holds, if there are any.
    #[serde(default)]
    pub only: Vec<String>,
    /// Never where one of these does.
    #[serde(default)]
    pub never: Vec<String>,
    /// How many to a tile where it is at its thickest.
    pub thick: f32,
    /// Share of the ground it takes in stands, and how many tiles those are across.
    #[serde(default = "everywhere")]
    pub stands: (f32, f32),
    /// Share of a stand's ground that is left bare in small gaps. It is the thicker between them.
    #[serde(default = "gaps")]
    pub gaps: f32,
    /// Factors for what is within three tiles. Those for a road and a wall's foot hold beside it only, that for a home
    /// further.
    #[serde(default)]
    pub near: Vec<(Near, f32)>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub of: Vec<(Ref<Thing>, f32)>,
    /// Species with these tags as well, one for each: the same one all over a country, and another in the next and in
    /// another world. A tag that is there twice gives two.
    #[serde(default)]
    pub kin: Vec<(Wanted, f32)>,
    /// Those species have this tag too: burnt ones, but only trees.
    #[serde(default)]
    pub among: Option<Wanted>,
}
impl Growth {
    /// Everything that may grow here in some country or other: first the things it names, then all species of its tags.
    pub fn could(&self, content: &Content) -> Vec<Ref<Thing>> {
        let mut out: Vec<Ref<Thing>> = self.of.iter().map(|o| o.0).collect();
        for (tag, _) in &self.kin {
            for t in content.species(&tag.0) {
                if self.takes(&content.things[t]) && !out.contains(&t) {
                    out.push(t);
                }
            }
        }
        out
    }

    /// Whether a species has the tag that all of them must have.
    fn takes(&self, thing: &Thing) -> bool {
        let among = |w: &Wanted| thing.tags.iter().any(|t| t.0 == w.0);
        self.among.as_ref().is_none_or(among)
    }

    /// What grows here in a country of this ground: all things it names, and one species for each tag, by `rng`.
    pub fn sorts(
        &self,
        content: &Content,
        ground: &[Tag],
        rng: &core_::Rng,
    ) -> Vec<(Ref<Thing>, f32)> {
        let mut out = self.of.clone();
        for (k, (tag, much)) in self.kin.iter().enumerate() {
            let before = self.kin[..k].iter().filter(|o| o.0 == *tag).count();
            let lives = |t: &Ref<Thing>| {
                let thing = &content.things[*t];
                let habitat = thing.habitat.as_ref();
                self.takes(thing)
                    && habitat.is_none_or(|h| h.fit(ground, None) > 0.0)
                    && !out.iter().any(|o| o.0 == *t)
            };
            // By their names, so that a plan more changes no choice but where it is chosen.
            let own = rng.fork(&tag.0).nth(before as u64);
            let luck = |t: Ref<Thing>| own.fork(content.things.name(t)).unit();
            let best = content
                .species(&tag.0)
                .filter(lives)
                .map(|t| (luck(t), t))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, t)) = best {
                out.push((t, *much));
            }
        }
        out
    }
}
impl Content {
    /// Everything that was grown from a plan and carries this tag. What has a guise that keeps apart is only among them
    /// if the tag is that guise's own.
    pub fn species(&self, tag: &str) -> impl Iterator<Item = Ref<Thing>> {
        let own = move |t: &Thing| {
            let mut worn = t.guises.iter().map(|g| &self.guises[*g]);
            t.nature.is_some()
                && t.tags.iter().any(|t| t.0 == tag)
                && worn.all(|g| !g.apart || g.tags.iter().any(|t| t == tag))
        };
        self.things.iter().filter(move |t| own(t.2)).map(|t| t.0)
    }
}
impl Kind for Growth {
    const FOLDER: &'static str = "growths";
}

/// What lies across a river from bank to bank, however wide that is there.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Blockage {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// More words: the tags of the ground on its bank.
    #[serde(default)]
    pub at: Factors,
    /// Only where one of these words holds, if there are any.
    #[serde(default)]
    pub only: Vec<String>,
    /// Never where one of these does.
    #[serde(default)]
    pub never: Vec<String>,
    /// How many to a hundred tiles of river that have room for one.
    pub often: f32,
    /// The fewest and the most tiles of water from bank to bank.
    pub wide: (u8, u8),
    /// One of these is on every tile from bank to bank. They face down the river, and reach over the sides of their
    /// tiles far enough to touch the next one across a corner as well. So their models have `front: 0`.
    pub of: Vec<(Ref<Thing>, f32)>,
    /// What the water has brought: how many of each, on the tiles just above it.
    #[serde(default)]
    pub above: Vec<(Ref<Thing>, f32)>,
    /// What is on the ground at its ends, and how many of each.
    #[serde(default)]
    pub banks: Vec<(Ref<Thing>, f32)>,
}
impl Kind for Blockage {
    const FOLDER: &'static str = "blockages";
    fn problems(&self, out: &mut Vec<String>) {
        if self.of.is_empty() {
            out.push("there is nothing in it".into());
        }
        if self.wide.0 == 0 || self.wide.0 > self.wide.1 {
            out.push("`wide` goes from 1 or more to no less than that".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Near {
    Water,
    /// Where a wall rises behind it.
    Foot,
    /// Any wall or drop.
    Edge,
    /// Where people walk.
    Way,
    /// Around a house that still stands, twelve tiles far.
    Home,
    /// Where this magic lies on the ground: as much as there is of it, and nothing without.
    Magic(Ref<crate::Magic>),
}

const fn one() -> f32 {
    1.0
}
const fn gaps() -> f32 {
    0.3
}
const fn everywhere() -> (f32, f32) {
    (1.0, 0.0)
}
