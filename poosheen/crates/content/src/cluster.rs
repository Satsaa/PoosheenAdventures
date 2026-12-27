//! What lies and stands together in rooms nobody furnished: a few stalagmites round a great one, a nest with the
//! bones of what was carried there, a circle of mushrooms on moss. One file is one such group; rooms take whatever
//! suits them, so a new file is found in every place its words fit.

use crate::creature::Fit;
use crate::{Kind, Lives, Material, Ref, Spot, Tag, Wanted, What};
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Tags of places, themes, rooms or the country around. Any one is enough.
    #[serde(default)]
    pub only: Vec<Wanted>,
    /// It is what a lord leaves behind, and only in the room of one with such words: its kind, its way of life, what
    /// its fight is about, what its attacks do.
    #[serde(default)]
    pub traces: Option<Fit>,
    /// Factors by the same tags, 1 when none is met.
    #[serde(default)]
    pub at: Vec<Lives>,
    #[serde(default = "one")]
    pub weight: f32,
    /// Where its middle may be.
    pub by: Vec<(Spot, f32)>,
    /// What the ground is around its middle.
    #[serde(default)]
    pub bed: Option<Bed>,
    /// The first is what it is about: where that finds no room there is nothing at all.
    pub things: Vec<Few>,
    /// At most one in a whole place: what tells a story tells it once.
    #[serde(default)]
    pub once: bool,
}

impl Kind for Cluster {
    const FOLDER: &'static str = "clusters";
    fn problems(&self, out: &mut Vec<String>) {
        if self.by.is_empty() || self.only.is_empty() == self.traces.is_none() {
            out.push("it needs places to be in: `by`, and either `only` or `traces`".into());
        }
        if self.things.is_empty() && self.bed.is_none() {
            out.push("there is nothing in it".into());
        }
        let turned = |(a, b): (u8, u8)| a > b;
        if self.things.iter().any(|s| turned(s.many) || turned(s.far))
            || self
                .bed
                .iter()
                .any(|b| turned(b.wide) || turned(b.deep) || b.wide.0 < 2 || b.deep.0 < 2)
        {
            out.push("the smaller number comes first, and ground is 2 tiles wide or more".into());
        }
    }
}

/// So many of something, so many tiles from the middle.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Few {
    pub what: What,
    #[serde(default = "single")]
    pub many: (u8, u8),
    #[serde(default)]
    pub far: (u8, u8),
}

/// A patch of other ground, wider than deep or not, never with straight sides only.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Bed {
    pub of: Of,
    pub wide: (u8, u8),
    pub deep: (u8, u8),
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// This ground.
    Is(Ref<Material>),
    /// One of the theme's `patches`.
    Patch,
    /// A basin of the theme's liquid.
    Liquid,
}

/// How a room was cut out of the rock, where nobody built it. Each number is drawn between its two for each room.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields, default)]
pub struct Hollow {
    /// The share of its ground that the main hollow is wide and deep: near 1 a hall, 0.3 a widening of the way.
    pub roomy: (f32, f32),
    /// Smaller hollows that lean on it, for every sixty tiles of ground.
    pub chambers: (f32, f32),
    /// How many tiles the ways between them are wide.
    pub ways: (u8, u8),
    /// How far these stray from the straight line, as a share of the room.
    pub winds: f32,
}

impl Default for Hollow {
    fn default() -> Self {
        Self {
            roomy: (0.45, 0.75),
            chambers: (0.6, 1.6),
            ways: (3, 4),
            winds: 0.25,
        }
    }
}

impl Hollow {
    pub fn problems(&self, out: &mut Vec<String>) {
        let share = 0.0..=1.0;
        if !share.contains(&self.roomy.0)
            || !share.contains(&self.roomy.1)
            || !share.contains(&self.winds)
            || self.roomy.0 > self.roomy.1
            || self.chambers.0 > self.chambers.1
            || self.ways.0 > self.ways.1
            || self.ways.0 < 3
        {
            out.push(
                "a hollow: shares are 0 to 1, the smaller number comes first, ways are 3 wide or more"
                    .into(),
            );
        }
    }
}

const fn one() -> f32 {
    1.0
}
const fn single() -> (u8, u8) {
    (1, 1)
}
