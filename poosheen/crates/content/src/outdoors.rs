//! What the open land is furnished with: ways across, how places show themselves, what grows, and small scenes.
//!
//! Factors by words (`at`) are multiplied for every word met, and 1 when none is. The words are tags of the biome
//! around, `"high"` and `"shore"` by the lie of the land, and what each kind says below.

use crate::{Kind, Material, Place, Ref, Shell, Tag, Thing, Wanted};
use serde::Deserialize;
use std::collections::BTreeMap;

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
    pub beside: Vec<(Ref<Thing>, f32)>,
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
    pub of: Vec<(Ref<Thing>, f32)>,
}
impl Kind for Growth {
    const FOLDER: &'static str = "growths";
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

/// Some things that belong together and tell something.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    /// What happened or happens here, or what it is good for.
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// More words: `"start"`, `"far"`, `"end"` for ground that leads nowhere else.
    #[serde(default)]
    pub at: Factors,
    #[serde(default)]
    pub only: Vec<String>,
    /// How many to a thousand tiles of such ground.
    pub often: f32,
    /// Seen from afar: keeps away from others like it, and paths lead to it.
    #[serde(default)]
    pub landmark: bool,
    /// Rows of tiles, seen from above. `.` is free ground that stays free, a space may be anything, and every other
    /// letter is explained in `key`.
    pub lay: Vec<String>,
    #[serde(default)]
    pub key: BTreeMap<char, Bit>,
    /// Ground under all of it but the spaces.
    #[serde(default)]
    pub ground: Option<Ref<Material>>,
    #[serde(default)]
    pub ruins: Vec<Ruin>,
    /// A line of these runs from its middle to another scene that has the same, or to the way that passes it.
    #[serde(default)]
    pub line: Option<Line>,
}

/// Something laid in a line through the country, so that one place leads to the next.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub of: Ref<Thing>,
    /// One in so many tiles.
    pub every: u8,
    /// Tiles it goes at most.
    pub far: u8,
}

impl Kind for Scene {
    const FOLDER: &'static str = "scenes";
    fn problems(&self, out: &mut Vec<String>) {
        for c in self.lay.iter().flat_map(|r| r.chars()) {
            if !matches!(c, ' ' | '.') && !self.key.contains_key(&c) {
                out.push(format!("'{c}' is not explained"));
            }
        }
        if self.lay.is_empty() {
            out.push("a scene needs rows".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
pub enum Bit {
    /// One of these, and how likely there is one at all.
    Any(Vec<(Ref<Thing>, f32)>, #[serde(default = "one")] f32),
    /// The same with something worth finding in it.
    Prize(Vec<(Ref<Thing>, f32)>),
    /// A foe of this country, or its champion.
    Foe,
    Champion,
    /// One of its harmless animals.
    Critter,
    /// Water of this country, a tile deep.
    Pool,
}

/// A building of a scene: where in its rows, how large, and how much of it has fallen in, in percent.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Ruin {
    pub shells: Vec<(Ref<Shell>, f32)>,
    pub at: (u8, u8),
    pub size: (u8, u8),
    #[serde(default)]
    pub ruin: (u8, u8),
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
