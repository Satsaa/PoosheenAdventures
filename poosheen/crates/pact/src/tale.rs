//! People, quests, events.

use crate::Spot;
use content::{Ability, Content, Crossing, Ref, Thing};
use core_::{Grown, Placed, Point, World};

pub struct TaleAsk<'a> {
    pub content: &'a Content,
    /// Finished but for its people.
    pub world: &'a World,
    /// Everything known by name or worth a word, in the order one can first get there.
    pub facts: &'a [Fact],
    /// What joins the grounds, and where they nearly touch.
    pub ways: &'a [Way],
    /// Where the towns say somebody could be, and free spots inside houses, each in its area.
    pub spots: &'a [(u32, Spot)],
    pub seed: u64,
    /// How often anything happens, 1 being usual.
    pub events: f32,
}

/// Between two grounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// By number, as in [`Fact::ground`].
    pub grounds: (u32, u32),
    /// Where one leaves one of them and comes to the other, each in its area. Unknown for ground that simply lets
    /// those by who can.
    pub at: Option<[(u32, Point); 2]>,
    /// All of them are needed.
    pub needs: Vec<Ref<Ability>>,
    pub back: bool,
    pub made: Made,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// The land is like that.
    Land,
    /// Somebody built or grew it: as what, if the plan of the adventure asked for it, and its number in the area's
    /// things if it is one that is walked over.
    Built(Option<Ref<Crossing>>, Option<u32>),
    /// Not a way: water one could throw a bridge over, so many tiles of it.
    Gap(u8),
}

/// A place in the finished world and what is proven about it.
#[derive(Clone, Debug)]
pub struct Fact {
    pub area: u32,
    /// Where one stands. For an inside: where one comes in.
    pub at: Point,
    pub what: What,
    /// The piece of ground it lies on, or that one goes in from: all of it can be walked without any [`Way`].
    pub ground: Option<u32>,
    pub name: String,
    /// What sort of place it is, in words: "Graveyard" of one that is called Nine Wives.
    pub sort: String,
    /// Tags of its biome, part, theme.
    pub tags: Vec<String>,
    /// How many times something new had to be found before one can be here. 0 is open from the start.
    pub round: u16,
    /// What everybody has who gets here, whichever way they came. Nothing that needs more may be asked of them here.
    pub have: Vec<Ref<Ability>>,
    /// What nobody is on its ground without. Of what they have, they may have left lying what is not here.
    pub need: Vec<Ref<Ability>>,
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
    /// For [`World::notes`].
    pub notes: Vec<u8>,
}
