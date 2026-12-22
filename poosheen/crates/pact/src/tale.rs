//! People, quests, events.

use crate::Spot;
use content::{Ability, Content, Ref, Thing};
use core_::{Grown, Placed, Point, World};

pub struct TaleAsk<'a> {
    pub content: &'a Content,
    /// Finished but for its people.
    pub world: &'a World,
    /// Everything known by name or worth a word, in the order one can first get there.
    pub facts: &'a [Fact],
    /// Where the towns say somebody could be, and free spots inside houses, each in its area.
    pub spots: &'a [(u32, Spot)],
    pub seed: u64,
}

/// A place in the finished world and what is proven about it.
#[derive(Clone, Debug)]
pub struct Fact {
    pub area: u32,
    /// Where one stands. For an inside: where one comes in.
    pub at: Point,
    pub what: What,
    pub name: String,
    /// Tags of its biome, part, theme.
    pub tags: Vec<String>,
    /// How many times something new had to be found before one can be here. 0 is open from the start.
    pub round: u16,
    /// What everybody has who gets here, whichever way they came. Nothing that needs more may be asked of them here.
    pub have: Vec<Ref<Ability>>,
    /// Easily missed: hint at it, never need it.
    pub secret: bool,
    /// What can be taken here.
    pub holds: Vec<Ref<Thing>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// Where everything begins.
    Start,
    /// The number of the town among the settlements.
    Town(u32),
    /// A house somebody lives or works in, with its town.
    Home(u32),
    Dungeon,
    Cave,
    /// Seen from afar.
    Landmark,
    /// A little scene.
    Scene,
    Region,
    /// The lair of a miniboss or boss, by its number in [`World::grown`].
    Lair(u32),
}

#[derive(Clone, Debug, Default)]
pub struct TaleGive {
    /// People and things to put in, each in its area. One in [`TaleGive::grown`] is placed as number
    /// `content.grown(world.grown.len() + i)`.
    pub things: Vec<(u32, Placed)>,
    /// Those made by `life`, from [`core_::Grown`].
    pub grown: Vec<Grown>,
}
