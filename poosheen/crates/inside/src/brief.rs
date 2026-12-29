//! What is asked for.

use content::storeys::Climb;
use content::{Ability, Content, Place, Ref, Theme, Thing, Tier, Why};
use core_::{Building, Dir8, Point};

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
    /// How hard it is to get to, 0 to 1. Its looks and its lords lean on that.
    pub hard: Option<f32>,
    /// What came of that for its looks, whose word counts among the tags.
    pub tier: Option<Ref<Tier>>,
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
    /// What joins its floors, by weight, where the house has a say in it.
    pub climbs: Vec<(Climb, f32)>,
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
            hard: None,
            tier: None,
            threat: 0.4,
            have: Vec::new(),
            maybe: Vec::new(),
            holds: Vec::new(),
            size: 1.0,
            plot: Vec::new(),
            climbs: Vec::new(),
        }
    }

    pub(crate) fn has_word(&self, content: &Content, word: &str) -> bool {
        self.tags.iter().any(|t| t == word)
            || self.tier.is_some_and(|t| content.tiers.name(t) == word)
            || content.places[self.place].tags.iter().any(|t| t.0 == word)
    }
}

/// A way in from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entrance {
    /// Where it is on the surface, or on the island of the sky.
    pub at: Point,
    /// Which of those it is on. Only ways in from the same one lie in some direction from each other.
    pub field: u32,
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
            field: 0,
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

/// The ground plan of what stands within a building of the surface, for [`Brief::plot`]. Rooms need more floor
/// than their outside shows, so two of its tiles in a row become `grow` of them.
pub fn plot_of(building: &Building, grow: i32) -> Vec<(i32, i32, i32, i32)> {
    let (w, h) = (i32::from(building.w), i32::from(building.h));
    let mut open: Vec<(i32, i32, i32, i32)> = Vec::new();
    let mut done = Vec::new();
    for y in 0..h {
        let mut runs = Vec::new();
        let mut x = 0;
        while x < w {
            let from = x;
            while x < w && building.cell(x, y) != 0 {
                x += 1;
            }
            if x > from {
                runs.push((from, x - from));
            }
            x += 1;
        }
        // A run like the one above it makes that rectangle longer.
        let (on, off): (Vec<_>, Vec<_>) =
            open.into_iter().partition(|r| runs.contains(&(r.0, r.2)));
        done.extend(off);
        open = on.iter().map(|r| (r.0, r.1, r.2, r.3 + 1)).collect();
        for (x, wide) in runs {
            if !on.iter().any(|r| (r.0, r.2) == (x, wide)) {
                open.push((x, y, wide, 1));
            }
        }
    }
    done.extend(open);
    // Its edges grow, so that pieces that touched still do.
    let edge = |e: i32| e * grow / 2;
    done.iter()
        .map(|r| {
            let (x, y) = (edge(r.0), edge(r.1));
            (x, y, edge(r.0 + r.2) - x, edge(r.1 + r.3) - y)
        })
        .collect()
}
