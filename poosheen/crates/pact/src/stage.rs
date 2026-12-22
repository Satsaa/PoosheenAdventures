//! What happens in a world as time goes by, for whoever shows it. They ask for an hour and an area, and need not
//! know who tells it.

use content::{Mood, Ref};
use core_::{Placed, Point, Tile};
use std::sync::Arc;

/// Hours since the first midnight.
pub type Time = f64;

/// Tells what is to be seen. The same question always has the same answer.
pub trait Stage: Send + Sync {
    /// What is seen in an area from a time on.
    fn act(&self, area: u32, t: Time) -> Act;
    /// How the light is changed at a tile, and how strongly. Asked for every picture.
    fn moods(&self, area: u32, at: Point, t: Time) -> Vec<(Ref<Mood>, f32)>;
    /// Everything that can happen, whether it does now or not.
    fn events(&self) -> Vec<Event>;
    /// Those of the events that go on at a tile, by their number.
    fn on(&self, area: u32, at: Point, t: Time) -> Vec<usize>;
    /// When and where an event next comes after a time: here if it does so soon, else wherever.
    fn next(&self, event: usize, area: u32, at: Point, t: Time) -> Option<(Time, u32, Point)>;
    /// What is known of one of those an act named, if it is somebody with a life of their own.
    fn person(&self, _actor: u64, _t: Time) -> Option<Person> {
        None
    }
    /// The day in words: "day 12 of spring, full moon".
    fn date(&self, t: Time) -> String;
}

/// Somebody as others would tell of them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Person {
    pub name: String,
    /// "Baker".
    pub calling: String,
    pub about: String,
    /// What they do just now, and where.
    pub does: String,
    pub at: String,
    /// What they would say, first what matters most.
    pub says: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Of its entry in the content.
    pub name: String,
    /// "Blood moon".
    pub title: String,
}

/// What is seen in an area for a while.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Act {
    /// Nothing but the walking changes between these two.
    pub from: Time,
    pub until: Time,
    pub actors: Vec<Actor>,
    /// Things of the area, by their number, that are not there: gone elsewhere, under water, or played by an actor.
    /// In order.
    pub hides: Arc<Vec<u32>>,
    /// Tiles that are otherwise now. The same list as long as nothing about them changes.
    pub ground: Arc<Vec<(Point, Tile)>>,
}

/// Somebody or something that is not simply part of the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    /// The same one at another time has the same.
    pub id: u64,
    /// Where it stands, or where its way ends.
    pub placed: Placed,
    pub asleep: bool,
    pub walk: Option<Walk>,
}

/// Along tiles that touch, at an even pace.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    pub from: Time,
    pub to: Time,
    /// From where it starts, or comes into the area, to where it stops, or leaves it.
    pub tiles: Arc<Vec<(Point, i8)>>,
    /// It is not here before and after.
    pub passes: bool,
}
