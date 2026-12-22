//! Settlements and roads.

use content::{Content, Material, Place, Ref};
use core_::{Area, Building, Placed, Point};

/// What may be done with a tile.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Use {
    /// Not ground, or taken by something else. Nothing may be put, paved or built here.
    #[default]
    Taken,
    /// Must stay free to walk on, such as the tile before a door or a stair. May be paved.
    Keep,
    /// Whole level dry ground, free for anything.
    Free,
}

pub struct TownAsk<'a> {
    pub content: &'a Content,
    /// Tiles, regions (`owner`), and the crossings and entrances so far as things.
    pub area: &'a Area,
    /// By tile, in the order of `area.tiles`.
    pub uses: &'a [Use],
    /// Where people should live. `world` chose these for the plan; how they grow is `town`'s matter.
    pub settlements: &'a [Settlement],
    /// Places worth a road or a path, settlements not among them.
    pub stops: &'a [Stop],
    /// Stairs and bridges anyone can take. A road can lead over them and no other way from one level or bank to
    /// another.
    pub passes: &'a [Pass],
    pub seed: u64,
}

#[derive(Clone, Debug)]
pub struct Settlement {
    /// A free tile around which it grows. There is room for its size on the level around it, as far as there is any.
    pub at: Point,
    /// How many households are expected: 1 a lonely farm, 6 a hamlet, 15 a village, 40 a town.
    pub homes: f32,
    /// Tags of the biome and part it lies in, and of why it is there: `"settled"`, `"shore"`, `"start"`.
    pub tags: Vec<String>,
    /// 0 lived in, 1 long abandoned.
    pub ruin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// The tile where a road would end: before a door, at a dock, beside a landmark.
    pub at: Point,
    /// How much it is walked to: 1 a dungeon or town everybody knows, 0.3 a cave. Secrets are not among the stops.
    pub weight: f32,
}

/// Goes both ways and asks for nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    /// The last tiles of ground on either side.
    pub from: Point,
    pub to: Point,
    /// Tiles.
    pub wide: u8,
    /// Its number in `area.things`.
    pub thing: u32,
}

#[derive(Clone, Debug, Default)]
pub struct TownGive {
    /// New ground: a tile, its triangles (a bit each by [`core_::Tri`]) and what they are now made of. Only
    /// materials change, never form or level.
    pub ground: Vec<(Point, u8, Ref<Material>)>,
    pub buildings: Vec<Building>,
    /// Fences, wells, stalls, lamps, signs, field crops. Not people.
    pub things: Vec<Placed>,
    pub doors: Vec<Door>,
    /// In the order of the ask.
    pub towns: Vec<Town>,
    pub roads: Vec<Road>,
    pub spots: Vec<Spot>,
}

/// A house one can go into. `world` has the inside built and joins the two.
#[derive(Clone, Debug)]
pub struct Door {
    /// Its number in [`TownGive::buildings`].
    pub building: u32,
    /// The tile of the building that is the door, in the area.
    pub at: Point,
    /// What it is: house, shop, inn, workshop.
    pub place: Ref<Place>,
    /// Its rooms on the ground, as rectangles (x, y, w, h) that touch, in tiles of the inside. Not bound to the
    /// building's size outside.
    pub plot: Vec<(i32, i32, i32, i32)>,
    pub town: u32,
}

#[derive(Clone, Debug)]
pub struct Town {
    pub name: String,
    /// The place where people meet.
    pub middle: Point,
    /// Everything that belongs to it, as (x, y, w, h).
    pub bounds: (i32, i32, i32, i32),
    pub tags: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Road {
    /// Whole tiles it covers.
    pub tiles: Vec<Point>,
    pub weight: f32,
}

/// Where somebody could be, and what they would do there: `"stall"`, `"well"`, `"bench"`, `"field"`, `"door"`.
#[derive(Clone, Debug)]
pub struct Spot {
    pub at: Point,
    pub what: String,
    pub town: u32,
}
