//! Where people live: kinds of settlements, what their buildings are for, what lies around these, what
//! lines the streets, and the roads between.
//!
//! Likelihoods are of the kind "one for so many homes", so a town twice as large has twice as much.

use crate::{Content, Kind, Material, Ref, Shell, Tag, Thing, Wanted};
use serde::Deserialize;

/// What a place is like, each 0 to 1. Used with a factor: above 0 it is sought, below 0 shunned.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    /// Close to a river or lake.
    Water,
    /// Close to the sea.
    Coast,
    /// Close to where a river can be crossed.
    Crossing,
    /// Higher ground around it.
    Shelter,
    /// Level ground around it that things grow on.
    Farmland,
    /// Level ground of any sort.
    Room,
    /// Higher than what is around.
    View,
    /// Far up.
    High,
    /// Cliffs close by.
    Cliffs,
    Warm,
    Wet,
    /// In the middle of things rather than at the end of the world.
    Trade,
    /// Inside a settlement: close to its middle.
    Middle,
    /// Inside a settlement: right at a street.
    Street,
    /// Inside a settlement: close to buildings already there.
    Company,
}

/// A kind of settlement.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Settlement {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default = "one")]
    pub weight: f32,
    /// What it is called: `{}` is a word of the country it lies in.
    pub names: Vec<String>,
    #[serde(default)]
    pub likes: Vec<(Sense, f32)>,
    /// Lies only in country with one of these tags. Anywhere when empty.
    #[serde(default)]
    pub only: Vec<Wanted>,
    /// How much more or less readily it lies in country with a tag.
    #[serde(default)]
    pub country: Vec<(Wanted, f32)>,
    /// How many homes it usually has, and how much that differs: 0.5 makes half and double nothing special.
    pub homes: (f32, f32),
    /// Tiles it likes to keep from others.
    #[serde(default = "apart")]
    pub apart: f32,
    /// How much of it has fallen in, in percent, from and to. Nobody lives in a settlement with this.
    #[serde(default)]
    pub ruin: Option<(u8, u8)>,
    /// How it builds: tags of shells, with weights.
    pub builds: Vec<(Wanted, f32)>,
    pub streets: Streets,
    #[serde(default)]
    pub squares: Vec<(Square, f32)>,
    /// What homes it has.
    pub lives: Vec<(Ref<Use>, f32)>,
    /// What else it has.
    #[serde(default)]
    pub has: Vec<Has>,
    #[serde(default)]
    pub plots: Vec<(Ref<Plot>, f32)>,
    #[serde(default)]
    pub walls: Option<Walls>,
    /// Docks for every ten homes, where there is water for them.
    #[serde(default)]
    pub docks: f32,
}
impl Kind for Settlement {
    const FOLDER: &'static str = "settlements";
    fn problems(&self, out: &mut Vec<String>) {
        if self.names.is_empty() || self.names.iter().any(|n| !n.contains("{}")) {
            out.push("names need a {} for the word of the country".into());
        }
        if self.lives.is_empty() || self.builds.is_empty() {
            out.push("a settlement needs homes and a way to build".into());
        }
        if self.homes.0 <= 0.0 {
            out.push("a settlement has homes".into());
        }
        if self.walls.is_some_and(|w| !(0.0..=1.0).contains(&w.breach)) {
            out.push("walls.breach is a chance from 0 to 1".into());
        }
        if self.ruin.is_some_and(|(a, b)| a > b || b > 95) {
            out.push("ruin goes from less to more, up to 95 percent".into());
        }
    }
}

/// What sets one settlement apart from others of its kind: what its people are proud of, live by or put up with.
/// It adds to what the kind says. Its tags become words of the place, so dressings, homes and rooms can ask for
/// them too.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Character {
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default = "one")]
    pub weight: f32,
    /// Tags of settlements it is for. Any one is enough, and any will do when empty.
    #[serde(default)]
    pub of: Vec<Wanted>,
    /// How much more or less readily in country with a tag.
    #[serde(default)]
    pub country: Vec<(Wanted, f32)>,
    /// How much better or worse off people are than elsewhere, and how much more or less care they take: -1 to 1.
    #[serde(default)]
    pub wealth: f32,
    #[serde(default)]
    pub care: f32,
    /// Each of these is added to the kind's own.
    #[serde(default)]
    pub builds: Vec<(Wanted, f32)>,
    #[serde(default)]
    pub lives: Vec<(Ref<Use>, f32)>,
    #[serde(default)]
    pub has: Vec<Has>,
    #[serde(default)]
    pub plots: Vec<(Ref<Plot>, f32)>,
    /// Squares it has instead of the kind's own, if any are given and the kind has one at all.
    #[serde(default)]
    pub squares: Vec<(Square, f32)>,
    /// What stands about here and nowhere else.
    #[serde(default)]
    pub dress: Vec<Dressing>,
}
impl Kind for Character {
    const FOLDER: &'static str = "characters";
    fn problems(&self, out: &mut Vec<String>) {
        for d in &self.dress {
            d.problems(out);
        }
        if self.wealth.abs() > 1.0 || self.care.abs() > 1.0 {
            out.push("wealth and care are changed by -1 to 1".into());
        }
    }
}
impl Character {
    /// A kind of settlement as it is with this character.
    pub fn shape(&self, kind: &Settlement) -> Settlement {
        let mut k = kind.clone();
        k.tags.extend(self.tags.iter().cloned());
        k.builds.extend(self.builds.iter().cloned());
        k.lives.extend(&self.lives);
        // What is there anyway only becomes likelier.
        for h in &self.has {
            match k.has.iter_mut().find(|o| o.what == h.what) {
                Some(o) if o.likely < h.likely => *o = *h,
                Some(_) => {}
                None => k.has.push(*h),
            }
        }
        k.plots.extend(&self.plots);
        if !k.squares.is_empty() && !self.squares.is_empty() {
            k.squares.clone_from(&self.squares);
        }
        k
    }
}

/// Something a settlement has beside homes.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Has {
    pub what: Ref<Use>,
    /// How likely there is a first one. What is certain, 1, makes the place what it is: it only lies where there
    /// is room for that.
    #[serde(default = "one")]
    pub likely: f32,
    /// Homes for each more. 0 for never more than one.
    #[serde(default)]
    pub per: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Streets {
    pub main: Vec<(Ref<Road>, f32)>,
    pub side: Vec<(Ref<Road>, f32)>,
    /// Straight and square, 1, or as it came, 0.
    #[serde(default = "half")]
    pub order: f32,
    /// House beside house, 1, or far apart, 0.
    #[serde(default = "half")]
    pub close: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Square {
    pub shape: Shape,
    /// Tiles along it, from and to.
    pub wide: (u8, u8),
    pub deep: (u8, u8),
    /// What it is paved with. Without it, as the main street is.
    #[serde(default)]
    pub ground: Option<Ref<Material>>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rectangle,
    /// A rectangle without its corners.
    Octagon,
}

/// Walls around a settlement, and towers at their corners and gates.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Walls {
    pub wall: Ref<Shell>,
    pub tower: Ref<Shell>,
    /// Chance of a single walkable breach in a straight stretch, per walled settlement.
    #[serde(default)]
    pub breach: f32,
    /// How many tiles along the wall ground has to stay higher than all about for its top to be as high over it as
    /// elsewhere. Where it is less, the wall is lower there.
    #[serde(default = "rise")]
    pub rise: u8,
    #[serde(default)]
    pub water: Wade,
    #[serde(default = "one")]
    pub likely: f32,
}

/// How far walls go over water, under which they have arches. Where one does not, it ends at the shore with a tower,
/// and the water keeps that side.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields, default)]
pub struct Wade {
    /// So many tiles in a row are always built, as over a stream or a river.
    pub free: u8,
    /// With every so many tiles more it is half as likely.
    pub half: f32,
}

impl Default for Wade {
    fn default() -> Self {
        Self { free: 5, half: 2.5 }
    }
}

impl Wade {
    /// How likely a wall goes on over so many tiles of water.
    pub fn likely(&self, tiles: usize) -> f64 {
        let more = tiles.saturating_sub(usize::from(self.free)) as f64;
        libm::exp2(-more / f64::from(self.half.max(0.1)))
    }
}

const fn rise() -> u8 {
    5
}

/// What a building is for.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Use {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Tag of the shells it can have. Of these the settlement prefers those it builds with.
    pub built: Wanted,
    pub wide: (u8, u8),
    pub deep: (u8, u8),
    #[serde(default = "single")]
    pub floors: (u8, u8),
    #[serde(default = "plain")]
    pub plans: Vec<(Plan, f32)>,
    /// Where in the settlement it wants to be.
    #[serde(default)]
    pub likes: Vec<(Sense, f32)>,
    /// Tiles it keeps from any water.
    #[serde(default = "dry")]
    pub bank: u8,
    /// What stands beside its door, and how likely.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub front: Vec<(Ref<Thing>, f32)>,
    /// What is set into its wall over the door, such as the sails of a mill.
    #[serde(default)]
    pub wall: Option<Ref<Thing>>,
    /// What lies beside or behind it, and how likely.
    #[serde(default)]
    pub yard: Vec<(Ref<Plot>, f32)>,
    /// How many live in it.
    #[serde(default)]
    pub home: (u8, u8),
    /// Who works in it: a word for what they are, and how many from and to.
    #[serde(default)]
    pub work: Vec<(String, u8, u8)>,
    /// Whether anyone may walk in and buy, sleep, pray.
    #[serde(default)]
    pub open: bool,
    /// Every settlement that has one of these has it as well, so many times as often. So a new building is one file.
    #[serde(default)]
    pub like: Vec<(Ref<Self>, f32)>,
}
impl Kind for Use {
    const FOLDER: &'static str = "uses";
    fn problems(&self, out: &mut Vec<String>) {
        let turned = |(a, b): (u8, u8)| a > b;
        if [self.wide, self.deep, self.floors, self.home]
            .into_iter()
            .any(turned)
        {
            out.push("measures go from less to more".into());
        }
        if self.wide.0 < 3 || self.deep.0 < 2 || self.wide.1 > 24 || self.deep.1 > 24 {
            out.push("a building is 3 to 24 tiles wide and 2 to 24 deep".into());
        }
        if self.floors.0 == 0 {
            out.push("a building has a floor".into());
        }
    }
}

impl Content {
    /// Gives settlements the buildings that are `like` those they have, by their kind or by their character.
    pub(crate) fn settle(&mut self) {
        let kinds = self.settlements.entries.iter_mut();
        let own = self.characters.entries.iter_mut();
        let kinds = kinds.map(|s| (&mut s.lives, &mut s.has));
        for (lives, has) in kinds.chain(own.map(|c| (&mut c.lives, &mut c.has))) {
            for (this, _, new) in self.uses.iter() {
                for &(of, part) in &new.like {
                    let home = lives.iter().find(|l| l.0 == of).map(|l| l.1);
                    if !lives.iter().any(|l| l.0 == this) {
                        lives.extend(home.map(|often| (this, often * part)));
                    }
                    let other = has.iter().find(|h| h.what == of).copied();
                    if !has.iter().any(|h| h.what == this) {
                        has.extend(other.map(|h| Has {
                            what: this,
                            // Only what is named there makes a settlement what it is.
                            likely: (h.likely * part).min(0.99),
                            ..h
                        }));
                    }
                }
            }
        }
    }
}

/// How a footprint is cut from its lot.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Rectangle,
    /// One corner left out.
    Ell,
    /// Wings at both ends.
    Wings,
    /// A nave with arms.
    Cross,
    /// A porch before a wider house.
    Tee,
    /// Corners cut along diagonals.
    Cut,
    /// Cut as near to a circle as it goes.
    Round,
}

/// A piece of ground put to a use: a garden, field, graveyard, pen, or market.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Plot {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub wide: (u8, u8),
    pub deep: (u8, u8),
    /// What it is laid with, inside the border. Without it, as the land is.
    #[serde(default)]
    pub ground: Option<Ref<Material>>,
    /// What stands around it. There is always a way in.
    #[serde(default)]
    #[serde(deserialize_with = "crate::picks")]
    pub border: Vec<(Ref<Thing>, f32)>,
    #[serde(default)]
    pub rows: Vec<Row>,
    /// Local factors on how often a household or town plants this kind of plot.
    #[serde(default)]
    pub country: Vec<(Wanted, f32)>,
    #[serde(default)]
    pub likes: Vec<(Sense, f32)>,
}
impl Kind for Plot {
    const FOLDER: &'static str = "plots";
    fn problems(&self, out: &mut Vec<String>) {
        if self.wide.0 < 2
            || self.deep.0 < 2
            || self.wide.0 > self.wide.1
            || self.deep.0 > self.deep.1
        {
            out.push("a plot is 2 tiles or more each way, from less to more".into());
        }
        if self.rows.iter().any(|r| r.every.0 == 0 || r.every.1 == 0) {
            out.push("rows stand 1 tile apart or more".into());
        }
    }
}

/// Things standing in rows within a plot.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Row {
    #[serde(deserialize_with = "crate::picks")]
    pub things: Vec<(Ref<Thing>, f32)>,
    /// Tiles from one to the next, east and south.
    #[serde(default = "each")]
    pub every: (u8, u8),
    /// Share of the places that are taken.
    #[serde(default = "one")]
    pub share: f32,
    /// Whether a row is all of one thing.
    #[serde(default)]
    pub alike: bool,
}

/// A way to make a road or street.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Road {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    pub ground: Ref<Material>,
    pub wide: u8,
    /// How much travel it takes for a road between places to be made like this. Streets do not ask.
    #[serde(default)]
    pub travel: f32,
    /// How much more or less readily in country with a tag. A road without any suits everywhere.
    #[serde(default)]
    pub country: Vec<(Wanted, f32)>,
    /// What takes it over water and up walls.
    #[serde(deserialize_with = "crate::picks")]
    pub bridges: Vec<(Ref<Thing>, f32)>,
    #[serde(deserialize_with = "crate::picks")]
    pub stairs: Vec<(Ref<Thing>, f32)>,
}
impl Kind for Road {
    const FOLDER: &'static str = "roads";
    fn problems(&self, out: &mut Vec<String>) {
        if !(1..=4).contains(&self.wide) {
            out.push("a road is 1 to 4 tiles wide".into());
        }
        if self.bridges.is_empty() || self.stairs.is_empty() {
            out.push("a road needs bridges and stairs".into());
        }
    }
}

/// What is put along streets, at doors, on squares and beside roads.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Dressing {
    pub name: String,
    #[serde(deserialize_with = "crate::picks")]
    pub things: Vec<(Ref<Thing>, f32)>,
    pub at: Spot,
    /// For places along something: tiles from one to the next on average. For single places: how many
    /// places there are for each one that has it.
    pub every: f32,
    /// How many of them stand together, from and to.
    #[serde(default = "single")]
    pub group: (u8, u8),
    /// How many of one thing there may be close together, whatever else put them there. What grows is not counted.
    #[serde(default = "pair")]
    pub alike: u8,
    /// For what lies in water at a dock: how many tiles of water there must be for each.
    #[serde(default)]
    pub room: u16,
    /// More of it where people are rich, and where they take care: factors as e^(this x (0 to 1 less a half)).
    #[serde(default)]
    pub rich: f32,
    #[serde(default)]
    pub care: f32,
    /// Where it is found: tags of settlements, uses, roads and biomes, with factors. The first that is there
    /// counts, and `else` where none is.
    #[serde(default)]
    pub suits: Vec<(Wanted, f32)>,
    #[serde(default = "one", rename = "else")]
    pub other: f32,
}
impl Kind for Dressing {
    const FOLDER: &'static str = "dressings";
    fn problems(&self, out: &mut Vec<String>) {
        if self.every <= 0.0 {
            out.push("every is more than 0".into());
        }
        if self.group.0 == 0 || self.group.0 > self.group.1 {
            out.push("a group is one or more".into());
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Beside a street, not before a door.
    Street,
    /// Along the main streets, now on one side and now on the other, always as far from one to the next.
    Avenue,
    /// At the foot of a front wall, or beside it if it would hide a window.
    Front,
    /// Right beside the door of a house that somebody lives in.
    Door,
    /// Beside a house.
    Side,
    /// Behind a house, half hidden by it.
    Back,
    /// The middle of a square. Only one kind of thing gets it.
    Heart,
    /// About a square, with room to walk around.
    Square,
    /// In all corners of a square, or in none.
    Corner,
    /// Where ways part.
    Fork,
    /// At water in a settlement.
    Shore,
    /// On open ground between the houses.
    Green,
    /// Both sides of a gate or where a road comes in.
    Gate,
    /// Beside a road between places.
    Road,
    /// On land where a dock begins, or in the water right beside it, as the thing stands.
    Dock,
}

const fn one() -> f32 {
    1.0
}
const fn half() -> f32 {
    0.5
}
const fn apart() -> f32 {
    60.0
}
const fn pair() -> u8 {
    2
}
const fn dry() -> u8 {
    2
}
const fn single() -> (u8, u8) {
    (1, 1)
}
const fn each() -> (u8, u8) {
    (1, 1)
}
fn plain() -> Vec<(Plan, f32)> {
    vec![(Plan::Rectangle, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::Wade;

    #[test]
    fn a_wall_seldom_goes_on_over_a_lake() {
        let wade = Wade::default();
        assert!((wade.likely(4) - 1.0).abs() < 1e-9, "a river");
        assert!((0.1..0.5).contains(&wade.likely(10)), "a pond");
        assert!(wade.likely(25) < 0.01, "a lake");
        assert!((5..40).all(|n| wade.likely(n + 1) < wade.likely(n)));
    }
}
