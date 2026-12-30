//! What dungeons, temples, caves and houses are made from: sorts of places, themes, what rooms are for,
//! and the ideas whole places are built around.

use crate::storeys::Climb;
use crate::{
    Ability, Do, Find, Hollow, Kind, Lives, Material, Mood, Ref, Role, Rule, Tag, Thing, Wanted,
};
use serde::Deserialize;
use std::collections::BTreeMap;

/// A sort of place one goes into.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub tags: Vec<Tag>,
    pub build: Built,
    /// Narrowest and widest, then shallowest and deepest, that a cell of the plan is, in tiles. Rooms take
    /// one cell or several.
    pub cells: ((u8, u8), (u8, u8)),
    /// How often what is left is answered on the right.
    #[serde(default)]
    pub symmetric: f32,
    /// How many chances the plan gets to grow at the usual size.
    #[serde(default)]
    pub grows: f32,
    /// Weight of leaving things as they are, each time.
    #[serde(default = "rest")]
    pub rest: f32,
    /// Factors on plan rules by their tags. Rules with none of these tags do not take part.
    #[serde(default)]
    pub rules: Vec<(Wanted, f32)>,
    /// How likely two rooms that touch, far apart by foot, get a quick way back between them.
    #[serde(default)]
    pub shortcuts: f32,
    /// How readily the land makes use of it, by what for: `"first"` for the first find of all, `"key"` for what opens
    /// the way on, `"end"` where all of it leads, `"secret"`, `"reward"`. Tags of the country around are factors.
    #[serde(default)]
    pub found: Vec<(String, f32)>,
    /// Put into every room of it, after what the room is for: mushrooms wherever one goes in a mushroom hollow.
    #[serde(default)]
    pub puts: Vec<Put>,
    /// How much lies about in groups, see [`crate::Cluster`]: 1 for a cave nobody ever cleared, 0 where somebody
    /// sweeps.
    #[serde(default)]
    pub littered: f32,
    /// How its rooms are cut out of the rock, unless theme or room say so. Only for caverns.
    #[serde(default)]
    pub hollow: Option<Hollow>,
    /// Its own light, one of these by weight, whatever its theme is.
    #[serde(default)]
    pub moods: Vec<(Ref<Mood>, f32)>,
    /// How likely the way goes up where it has to leave a floor. Else it goes down.
    #[serde(default = "half")]
    pub up: f32,
    /// How likely a room is reached from the floor above or below, though there is space beside the one before it.
    #[serde(default)]
    pub stairs: f32,
    /// What joins its floors within the rooms, by weight, unless the shell of the house says so. Where nothing is given it is
    /// stairs behind a wall, or a hatch and a ladder.
    #[serde(default)]
    pub climbs: Vec<(Climb, f32)>,
}
impl Kind for Place {
    const FOLDER: &'static str = "places";
    fn problems(&self, out: &mut Vec<String>) {
        let ((a, b), (c, d)) = self.cells;
        if a < 4 || c < 4 || a > b || c > d {
            out.push("cells are 4 tiles or more, the smaller number first".into());
        }
        self.hollow.iter().for_each(|h| h.problems(out));
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Built {
    /// Laid out by hands: straight walls, one tile deep.
    Halls,
    /// Grown: chambers and winding passages in rock.
    Cavern,
    /// Fills the ground plan it is given.
    Home,
}

/// What a place is made of and what stands about in it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub tags: Vec<Tag>,
    /// Tags of places it suits. Any one is enough.
    pub of: Vec<Wanted>,
    /// How well it goes with a biome, by the biome's tags. Factors, 1 when none is met.
    #[serde(default)]
    pub at: Vec<(String, f32)>,
    #[serde(default = "one")]
    pub weight: f32,
    /// One of each is taken for a whole place, by weight.
    pub floor: Vec<(Ref<Material>, f32)>,
    pub wall: Vec<(Ref<Material>, f32)>,
    /// For floors that stand out: daises, carpets, borders.
    pub accent: Vec<(Ref<Material>, f32)>,
    pub liquid: Vec<(Ref<Material>, f32)>,
    /// Share of gaps in the floor that have no bottom rather than something in them.
    #[serde(default = "half")]
    pub chasms: f32,
    /// Chance of trying a scattering of pits before a room's usual ground.
    #[serde(default)]
    pub fractured: f32,
    /// Chance that the entire interior lies in deep shade, apart from the mouth.
    #[serde(default)]
    pub blackout: f32,
    #[serde(deserialize_with = "crate::picks")]
    pub lamps: Vec<(Ref<Thing>, f32)>,
    /// What glows by itself in dark corners.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub glow: Vec<(Ref<Thing>, f32)>,
    /// Stands in rows and corners.
    #[serde(deserialize_with = "crate::picks")]
    pub pillars: Vec<(Ref<Thing>, f32)>,
    /// Lies about where nobody tidied up.
    #[serde(deserialize_with = "crate::picks")]
    pub clutter: Vec<(Ref<Thing>, f32)>,
    /// Splits rooms up.
    pub divider: Ref<Thing>,
    pub bridge: Ref<Thing>,
    /// Up to raised floors.
    pub stairs: Ref<Thing>,
    /// Light where no lamp reaches, from and to.
    pub dim: (f32, f32),
    /// How far a tile of a room may be from a lamp, as a share of how far that lamp reaches. Lamps are set until none is
    /// farther, or there is no room for more. Left out, corners may be dark.
    #[serde(default)]
    pub darkest: Option<f32>,
    /// The color of that light and what drifts in it, one of these by weight. None for the one all have.
    #[serde(default)]
    pub moods: Vec<(Ref<Mood>, f32)>,
    /// Put into every room, after what the room is for.
    #[serde(default)]
    pub puts: Vec<Put>,
    /// Other grounds that lie about on its floor.
    #[serde(default)]
    pub patches: Vec<(Ref<Material>, f32)>,
    /// How rooms are cut out of the rock, unless the room says so. Only for caverns.
    #[serde(default)]
    pub hollow: Option<Hollow>,
    /// Factors on ideas and puzzle parts by their tags.
    #[serde(default)]
    pub likes: Vec<(String, f32)>,
    /// Tags of what lurks here.
    #[serde(default)]
    pub foes: Vec<String>,
    /// First words of names: "Sunken" makes the Sunken Temple.
    pub words: Vec<String>,
}
impl Kind for Theme {
    const FOLDER: &'static str = "themes";
    fn problems(&self, out: &mut Vec<String>) {
        for (what, none) in [
            ("floor", self.floor.is_empty()),
            ("wall", self.wall.is_empty()),
            ("accent", self.accent.is_empty()),
            ("liquid", self.liquid.is_empty()),
            ("lamps", self.lamps.is_empty()),
            ("pillars", self.pillars.is_empty()),
            ("words", self.words.is_empty()),
        ] {
            if none {
                out.push(format!("{what} is empty"));
            }
        }
        for (name, p) in [("fractured", self.fractured), ("blackout", self.blackout)] {
            if !(0.0..=1.0).contains(&p) {
                out.push(format!("{name} must be a probability"));
            }
        }
        self.hollow.iter().for_each(|h| h.problems(out));
    }
}

/// What a room is for, and so how it looks.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Purpose {
    pub name: String,
    /// Why it is there, as a sentence.
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Words of a plan it can stand for: "hub", "key", "boss", "sleep".
    pub serves: Vec<Tag>,
    /// Factors by tags of the place, its theme and its biome. 1 when none is met.
    #[serde(default)]
    pub at: Vec<Lives>,
    /// Only where one of these tags is met.
    #[serde(default)]
    pub only: Vec<Wanted>,
    #[serde(default = "one")]
    pub weight: f32,
    /// 0 a rest, 1 as hard as it gets.
    #[serde(default)]
    pub tension: f32,
    /// Cells it takes, least and most.
    #[serde(default = "small")]
    pub cells: (u8, u8),
    pub outlines: Vec<(Outline, f32)>,
    #[serde(default)]
    pub lay: Vec<(Feature, f32)>,
    /// How likely its two sides mirror each other.
    #[serde(default = "half")]
    pub symmetric: f32,
    /// How likely it is pitch dark.
    #[serde(default)]
    pub dark: f32,
    /// How many of the theme's lamps, 1 for the usual few.
    #[serde(default = "one")]
    pub lit: f32,
    /// How likely it gets the theme's accent for a floor.
    #[serde(default)]
    pub accent: f32,
    /// How readily what lies here is kept by a puzzle, by a fight, or by nothing but the way there.
    #[serde(default = "guards")]
    pub guard: (f32, f32, f32),
    #[serde(default)]
    pub puts: Vec<Put>,
    /// Tiles of floor for each set piece after the first. 0 for never more than one.
    #[serde(default)]
    pub pieces: f32,
    /// How many foes wait here, 1 for the usual few.
    #[serde(default)]
    pub foes: f32,
    /// One stronger than the rest rules here, and what lies here is had only over him.
    #[serde(default)]
    pub lord: Option<Role>,
    /// A factor on how much lies about: 0 for a room kept tidy.
    #[serde(default = "one")]
    pub littered: f32,
    /// How it is cut out of the rock, if that matters to it: a fight needs a hall.
    #[serde(default)]
    pub hollow: Option<Hollow>,
    /// Factors on what leads up or down to it from the next floor: an attic has a ladder.
    #[serde(default)]
    pub climbs: Vec<(Climb, f32)>,
}
impl Kind for Purpose {
    const FOLDER: &'static str = "rooms";
    fn problems(&self, out: &mut Vec<String>) {
        if self.outlines.is_empty() || self.cells.0 == 0 || self.cells.0 > self.cells.1 {
            out.push("a room needs an outline and a number of cells".into());
        }
        if self.serves.is_empty() {
            out.push("a room that serves nothing is never built".into());
        }
        self.hollow.iter().for_each(|h| h.problems(out));
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    Rect,
    /// A rectangle with its corners cut off.
    Octagon,
    Ell,
    Tee,
    Cross,
    /// Around a core one cannot enter.
    Ring,
    /// A row of cells.
    Long,
}

/// What the ground of a room does.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Plain,
    /// A basin in the middle.
    Pool,
    /// Two basins with an aisle between them.
    Pools,
    /// Water, lava or nothing along both sides.
    Canals,
    /// Only narrow ways lead over a gap from door to door.
    Causeway,
    /// What matters lies on an island with a bridge to it.
    Island,
    /// What matters stands on a raised floor with stairs up.
    Dais,
    /// Runs through from wall to wall, with a bridge.
    Stream,
    /// Puddles and pits wherever they came to be.
    Broken,
}

/// Something put into a room.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Put {
    pub what: What,
    pub at: Spot,
    /// How likely each of the possible places is used, or how likely the one there is.
    #[serde(default = "one")]
    pub many: f32,
    /// So many are there in any case, if there is room.
    #[serde(default)]
    pub least: u8,
    /// What comes with each, so many tiles east and south of it.
    #[serde(default)]
    pub with: Vec<(Ref<Thing>, (i8, i8))>,
}

/// Who lives in a home, as far as one sees it by their rooms.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Household {
    pub name: String,
    pub about: String,
    /// Set pieces ask for these: what is only to be found with such people.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Tags of the place, its use, its town and the country, of which one must be met. Any home when empty.
    #[serde(default)]
    pub of: Vec<Wanted>,
    /// Factors by the same tags. 1 when none is met.
    #[serde(default)]
    pub at: Vec<Lives>,
    #[serde(default = "one")]
    pub weight: f32,
    /// How much lies about where it was dropped: 0 nothing, 1 one can hardly walk.
    #[serde(default)]
    pub mess: f32,
    /// What does. Without it, what the theme has for that.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub drops: Vec<(Ref<Thing>, f32)>,
    /// What they have, by the word a room serves. `"any"` is every room. It gets its place before what such rooms
    /// have anyway.
    #[serde(default)]
    pub rooms: Vec<(String, Vec<Put>)>,
}
impl Kind for Household {
    const FOLDER: &'static str = "households";
    fn problems(&self, out: &mut Vec<String>) {
        if !(0.0..=1.0).contains(&self.mess) {
            out.push("mess is 0 to 1".into());
        }
    }
    fn together(all: &crate::Set<Self>, out: &mut Vec<(String, String)>) {
        if all.iter().next().is_some() && all.iter().all(|(_, _, h)| !h.of.is_empty()) {
            out.push((
                Self::FOLDER.into(),
                "one household has to suit any home".into(),
            ));
        }
    }
}

/// Things that belong together in a room, as a drawing: an altar with its candles, a table left in a hurry. It is
/// put down as a whole where there is room for all of it, or not at all.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Setpiece {
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Words of the plan that rooms with it serve.
    pub serves: Vec<Wanted>,
    /// Factors by tags of the place, its theme, its biome and the household.
    #[serde(default)]
    pub at: Vec<Lives>,
    /// Only where one of these tags is met.
    #[serde(default)]
    pub only: Vec<Wanted>,
    #[serde(default = "one")]
    pub weight: f32,
    #[serde(default)]
    pub place: Lie,
    /// Rows of tiles, seen from above. `.` is ground that stays free, a space may be anything, and every other letter
    /// is explained in `key`. What is set into walls goes into a row of its own above the one by the wall.
    pub lay: Vec<String>,
    /// What lies flat beneath all that, in the same tiles and letters: a rug under a table.
    #[serde(default)]
    pub under: Vec<String>,
    pub key: BTreeMap<char, What>,
}
impl Kind for Setpiece {
    const FOLDER: &'static str = "setpieces";
    fn problems(&self, out: &mut Vec<String>) {
        for c in self.lay.iter().chain(&self.under).flat_map(|r| r.chars()) {
            if !matches!(c, ' ' | '.') && !self.key.contains_key(&c) {
                out.push(format!("'{c}' is not explained"));
            }
        }
        if self.lay.is_empty() || self.serves.is_empty() {
            out.push("a set piece needs rows and rooms to be in".into());
        }
    }
}

/// Where in a room something lies as a whole.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lie {
    /// As near to the middle as there is room.
    #[default]
    Middle,
    /// With its first row at the north wall, near the middle of that.
    Head,
    /// Wherever there is room.
    Anywhere,
}

#[derive(Deserialize, Debug, Clone)]
pub enum What {
    Things(#[serde(deserialize_with = "crate::picks")] Vec<(Ref<Thing>, f32)>),
    Lamp,
    Glow,
    Pillar,
    Clutter,
    /// The accent as ground, under what stands there.
    Accent,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// Against the middle of the north wall.
    Head,
    Middle,
    Corners,
    /// Along the north wall, where one sees the fronts of things.
    North,
    /// In the north wall itself, where nothing lies behind it. For things that are set into walls.
    Wall,
    /// Along the west and east walls.
    Sides,
    /// In a grid with this many tiles from one to the next. Rooms with two alike halves keep an aisle.
    Rows(u8, u8),
    /// On both sides of each door.
    Doors,
    Strewn,
    /// Along any wall, whichever way it faces.
    Edge,
    /// Away from all walls.
    Open,
    /// By the edge of water or a drop.
    Shore,
    /// In the water.
    Afloat,
    /// Around what matters most in the room.
    Around,
    /// From the door to the head, as a carpet lies.
    Aisle,
}

/// Why somebody made or needs a place.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    /// Something in it is needed to get on.
    Progress,
    /// It joins places.
    Passage,
    /// Somebody wants something from it.
    Quest,
    /// Found by the curious.
    Secret,
    Refuge,
    /// Something lives here that does not like visitors.
    Lair,
    Home,
    Trade,
}

/// What a whole place is about: its plan in the rough, from its start `in` to its `end` along `way`, and what
/// everything in it turns on.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Idea {
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Tags of places it suits. Any one is enough.
    pub of: Vec<Wanted>,
    pub why: Vec<Why>,
    #[serde(default = "one")]
    pub weight: f32,
    pub turns_on: Hinge,
    pub steps: Vec<Do>,
    /// What words of the plan mean here.
    #[serde(default)]
    pub beats: Vec<Beat>,
    /// Factors on puzzle parts by their tags.
    #[serde(default)]
    pub parts: Vec<(String, f32)>,
    /// Factors on what the ground does.
    #[serde(default)]
    pub grounds: Vec<(Feature, f32)>,
    /// Tags wanted of its lord and what goes before him.
    #[serde(default)]
    pub foes: Vec<String>,
}
impl Kind for Idea {
    const FOLDER: &'static str = "ideas";
    fn problems(&self, out: &mut Vec<String>) {
        self.as_rule().problems(out);
    }
}
impl Idea {
    /// Its steps as a rule for a plan of only a start, an end and a way.
    pub fn as_rule(&self) -> Rule {
        Rule {
            name: self.name.clone(),
            about: self.about.clone(),
            tags: Vec::new(),
            find: vec![
                Find::Start("in".into()),
                Find::Goal("end".into()),
                Find::Way {
                    way: "way".into(),
                    from: "in".into(),
                    to: "end".into(),
                    open: None,
                },
            ],
            weight: 1.0,
            minds: Vec::new(),
            then: self.steps.clone(),
        }
    }
}

/// A step in how an idea is taught: shown safely, made harder, turned around, mixed, examined.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Beat {
    /// The word the plan's places carry.
    pub word: String,
    /// Why such a room is there, as a sentence.
    pub says: String,
    /// How hard its puzzle is, 0 to 1. Without it the room keeps nothing behind one.
    #[serde(default)]
    pub hard: Option<f32>,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Hinge {
    /// The treasure found within, granting one of these, or whatever it is when none is named.
    Treasure(Vec<Ref<Ability>>),
    /// Something the player can do already: one of these, or anything when none is named.
    Held(Vec<Ref<Ability>>),
    /// The state of the whole place. Each signal of the plan's steps moves it on for good, and this is what
    /// changes wherever the signal is asked for.
    State(Ref<Thing>),
    /// Nothing in particular.
    Nothing,
}

const fn one() -> f32 {
    1.0
}
const fn half() -> f32 {
    0.5
}
const fn rest() -> f32 {
    1.0
}
const fn small() -> (u8, u8) {
    (1, 2)
}
const fn guards() -> (f32, f32, f32) {
    (1.0, 1.0, 1.0)
}
