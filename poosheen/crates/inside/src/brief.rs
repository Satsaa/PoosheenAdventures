//! What is asked for.

use content::{Ability, Content, Place, Ref, Theme, Thing, Why};
use core_::{Dir8, Point};

/// Everything the world knows of a place before it exists.
#[derive(Clone, Debug)]
pub struct Brief {
    pub place: Ref<Place>,
    pub why: Why,
    /// At least one. The first is where the player surely comes from.
    pub entrances: Vec<Entrance>,
    /// Tags of the biome and part around it.
    pub tags: Vec<String>,
    /// Drawn to suit place and biome when not given.
    pub theme: Option<Ref<Theme>>,
    /// 0 harmless to 1 deadly.
    pub threat: f32,
    /// What the player surely has on arriving for the first time.
    pub have: Vec<Ref<Ability>>,
    /// What they may have by then. It must not break anything.
    pub maybe: Vec<Ref<Ability>>,
    /// What must be found within, the most important first.
    pub holds: Vec<Ref<Thing>>,
    /// 1 is usual, 2 has twice the rooms on average.
    pub size: f32,
    /// The ground plan of a home, as rectangles of tiles (x, y, w, h) that touch.
    pub plot: Vec<(i32, i32, i32, i32)>,
}

impl Brief {
    /// A brief with one door and nothing special about it.
    pub fn new(place: Ref<Place>, why: Why) -> Self {
        Self {
            place,
            why,
            entrances: vec![Entrance::door(Point::default())],
            tags: Vec::new(),
            theme: None,
            threat: 0.4,
            have: Vec::new(),
            maybe: Vec::new(),
            holds: Vec::new(),
            size: 1.0,
            plot: Vec::new(),
        }
    }

    pub(crate) fn has_word(&self, content: &Content, word: &str) -> bool {
        self.tags.iter().any(|t| t == word)
            || content.places[self.place].tags.iter().any(|t| t.0 == word)
    }
}

/// A way in from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entrance {
    /// Where it is on the surface.
    pub at: Point,
    /// The way it looks there. Doors look south.
    pub facing: Dir8,
    pub mouth: Mouth,
    /// Whether the player may come in here before having been inside. If not, it is only found as a way out,
    /// and the plan may rest on that.
    pub first: bool,
}

impl Entrance {
    pub const fn door(at: Point) -> Self {
        Self {
            at,
            facing: Dir8::S,
            mouth: Mouth::Door,
            first: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    /// In a wall that faces south.
    Door,
    /// Drops you in. `lift` is a beam of light that carries you back up; without it there is no way back here.
    Hole { lift: bool },
    /// Down through water.
    Dive,
}
