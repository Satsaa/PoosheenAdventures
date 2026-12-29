//! Caves, dungeons, temples and houses.
//!
//! [`build`] turns a [`Brief`] into an [`Inside`]:
//! 1. [`scheme`] draws the idea the place is about and grows its plan by rules, sound at every step.
//! 2. [`cast`] says what each room of the plan is for.
//! 3. [`lord`] chooses who rules a room, and with that what room it has to be.
//! 4. [`lattice`] lays the rooms out wall to wall.
//! 5. [`walls`] and [`cave`] cut them out of the dark.
//! 6. [`ground`], [`gates`], [`trials`], [`arena`], [`furnish`], [`lamps`] and [`cluster`] make them what they are for.
//! 7. [`check`] proves the finished tiles, knowing nothing of the plan's promises.

mod arena;
mod brief;
mod cast;
mod cave;
mod check;
mod climbs;
mod cluster;
mod furnish;
mod gates;
mod ground;
mod lamps;
mod lattice;
pub mod laws;
mod lord;
mod make;
mod scheme;
mod setpiece;
mod tell;
mod trials;
mod walls;

pub use brief::{Brief, Entrance, Mouth, plot_of};
pub use check::Verdict;

use content::{Content, Idea, Purpose, Ref, Role, Theme, Thing};
use core_::{Area, Grown, Link, Point};
use graph::plan::{Bar, Gift, Plan};
use graph::puzzle::Puzzle;

/// A finished place.
#[derive(Clone)]
pub struct Inside {
    pub name: String,
    pub idea: Ref<Idea>,
    pub theme: Ref<Theme>,
    /// Its floors.
    pub areas: Vec<Area>,
    /// Between its own floors, by their numbers here, and from each door to its counterpart on the other side of the
    /// wall. Such a pair is one door: what opens one end opens the other.
    pub links: Vec<Link>,
    /// Where each entrance of the brief comes out, in the same order.
    pub doors: Vec<Threshold>,
    /// By the number of their place in the plan, in the order one gets to them.
    pub rooms: Vec<Room>,
    pub ways: Vec<Way>,
    pub riddles: Vec<Riddle>,
    pub treasures: Vec<Treasure>,
    /// Who should live here, for the builder of creatures.
    pub foes: Vec<Slot>,
    pub signals: Vec<Signal>,
    /// Where what has no mark of its own was put to use, by its own floors.
    pub stood: Vec<content::Stood>,
    pub verdict: Verdict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Threshold {
    pub area: u32,
    /// Where one stands on arriving.
    pub at: Point,
    /// The tile that leads out. `None` when there is no way back.
    pub out: Option<Point>,
}

#[derive(Clone, Debug)]
pub struct Room {
    /// Its place in the plan.
    pub node: u32,
    pub purpose: Ref<Purpose>,
    pub area: u32,
    /// Whole tiles of its floor before anything was done to it, in map order.
    pub tiles: Vec<Point>,
    /// Where what matters in it is.
    pub focus: Point,
    /// Words of the plan it stands for.
    pub words: Vec<String>,
    pub gifts: Vec<Gift>,
    /// How far along it is, 0 at the entrance to 1 at the end.
    pub depth: f32,
    /// On the shortest way to the end.
    pub critical: bool,
    pub tension: f32,
    /// Pitch dark, whatever the rest of its floor is.
    pub dark: bool,
    /// Why it is here.
    pub reasons: Vec<String>,
}

/// A way between two rooms.
#[derive(Clone, Debug)]
pub struct Way {
    /// Rooms by their place in the plan.
    pub from: u32,
    pub to: u32,
    pub area: u32,
    /// The tiles through the wall: a door at each end, set on the wall there, and rock between. All of it is floor where
    /// one hollow of a cave goes over into the next. Empty for stairs.
    pub tiles: Vec<Point>,
    pub bar: Bar,
    /// Only from the first to the second.
    pub one_way: bool,
    pub secret: bool,
    /// Only a view through a grate.
    pub sight: bool,
}

/// A puzzle and where it is. Its signals count from `signal` in [`Inside::signals`]. Solved once, it stays so.
#[derive(Clone, Debug)]
pub struct Riddle {
    pub node: u32,
    pub area: u32,
    /// The tile of the area where the puzzle's room begins.
    pub corner: Point,
    pub signal: u32,
    pub puzzle: Puzzle,
    pub solution: Vec<String>,
}

/// Something to be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Treasure {
    pub node: u32,
    pub area: u32,
    /// The thing it lies in, by its number in the area.
    pub inside: u32,
    pub item: Ref<Thing>,
    /// It only shows once this signal is given.
    pub signal: Option<u32>,
}

/// An enemy to be made.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub node: u32,
    pub area: u32,
    pub at: Point,
    pub rank: Role,
    /// Tags wanted of its species, most wanted first.
    pub wants: Vec<String>,
    /// 0 harmless to 1 deadly.
    pub strength: f32,
    /// What the fight should turn on, if the place is about something the player can do.
    pub about: Option<Ref<content::Ability>>,
    /// Open floor around it, in tiles.
    pub arena: (u16, u16),
    /// The signal given when all with the same are gone.
    pub signal: Option<u32>,
    /// Who it is, where the room was made for somebody.
    pub who: Option<Grown>,
}

/// What tells whom: numbers of things in their areas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signal {
    pub sources: Vec<(u32, u32)>,
    pub hearers: Vec<(u32, u32)>,
    /// In words, for people.
    pub about: String,
}

/// Builds a place. The same brief and seed always give the same one.
pub fn build(brief: &Brief, content: &Content, seed: u64) -> Inside {
    make::build(brief, content, seed).0
}

/// As [`build`], with the plan it was made from, to see how that came about.
pub fn build_with_plan(brief: &Brief, content: &Content, seed: u64) -> (Inside, Plan) {
    make::build(brief, content, seed)
}
