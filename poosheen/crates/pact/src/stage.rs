//! What happens in a world as time goes by, for whoever shows it. They ask for an hour and an area, and need not
//! know who tells it.

pub use crate::journal::*;
use content::{Mood, Ref};
use core_::{Dir8, Placed, Point, Tile};
use std::sync::Arc;

/// Hours since the first midnight.
pub type Time = f64;

/// Tells what is to be seen. The same question always has the same answer.
pub trait Stage: Send + Sync {
    /// An isolated dialogue preview, queried only when the journal is in use.
    fn journal(&self, _req: &JournalRequest) -> Journal {
        Journal::default()
    }
    /// What is seen in an area from a time on.
    fn act(&self, area: u32, t: Time) -> Act;
    /// Animals and foes: where each of those that may be seen in a box of tiles is, and what it does. Asked for every
    /// picture. An act does not name them.
    fn roam(&self, _area: u32, _now: &Clock, _from: Point, _to: Point, _out: &mut Vec<Pose>) {}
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
    /// What is written on a thing of an area, by its number there.
    fn written(&self, _area: u32, _thing: u32) -> Option<String> {
        None
    }
    /// What there is to do beside the way of the adventure, and what happens to the ways of the land. For people who
    /// look at how a world hangs together: whoever plays it finds out by themselves.
    fn errands(&self) -> Vec<Errand> {
        Vec::new()
    }
    /// The day in words: "day 12 of spring, full moon".
    fn date(&self, t: Time) -> String;
}

/// A quest, or an event that changes where one gets to.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Errand {
    pub title: String,
    /// "quest", "event".
    pub sort: String,
    pub about: String,
    /// In order, if there is one.
    pub stops: Vec<Stop>,
}

/// Where an [`Errand`] touches the land.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stop {
    pub says: String,
    pub at: (u32, Point),
    /// The other side, if it is about a way.
    pub over: Option<(u32, Point)>,
    /// One of these abilities is asked for.
    pub needs: Vec<String>,
}

/// A moment as what lives by itself knows it. Whoever watches may hold the hour, and nature goes on all the same: it
/// breathes, walks and fights by `seconds`, and only sleeps by the hour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub hour: Time,
    pub seconds: f64,
    /// Hours that pass in a second. 0 while the hour is held.
    pub pace: f64,
}

impl Clock {
    /// The hour at another second.
    pub fn at(&self, seconds: f64) -> Time {
        self.hour + (seconds - self.seconds) * self.pace
    }
}

/// Who a [`Pose`] is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Whose {
    /// One of the things of the area, by its number there.
    Thing(u32),
    /// Somebody who is not on the map.
    Actor(u64),
}

/// Somebody or something at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub whose: Whose,
    /// As in [`Placed`], and so is its seed.
    pub thing: u16,
    pub seed: u64,
    /// The tile it stands on, and on the way from one to the next what lies between.
    pub at: (f32, f32),
    pub level: i8,
    /// Tiles above the ground. Only what flies off by itself, a stone or a spell.
    pub up: f32,
    pub facing: Dir8,
    /// By the name its model has for it. After an `@` comes the form it has, or what it sends flying: `walk@phase-2`,
    /// `idle@shot-1`.
    pub clip: Arc<str>,
    /// How much of the clip is over, 0 to 1. Without it goes round by itself.
    pub part: Option<f32>,
    /// Whether it is there at all these days. Who comes or goes does not do so before one's eyes.
    pub there: bool,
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
    /// The tile they come home to, and its area.
    pub home: (u32, Point),
    /// What they would say, first what matters most.
    pub says: Vec<content::tale::Phrase>,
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
    /// By building of the area, how much of it is awake: 0 where all sleep or are out, 1 with everybody at home and up.
    pub homes: Vec<f32>,
}

/// Somebody or something that is not simply part of the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    /// The same one at another time has the same.
    pub id: u64,
    /// Where it stands, or where its way ends.
    pub placed: Placed,
    /// The items in it or on it, by their numbers in the content.
    pub holds: Vec<u16>,
    pub asleep: bool,
    /// What it does where it stands, by the name of a clip of its model. Its idle, or its sleep, if left out.
    pub clip: Option<Arc<str>>,
    pub walk: Option<Walk>,
}

/// Along tiles that touch, at an even pace.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    pub from: Time,
    pub to: Time,
    /// From where it starts, or comes into the area, to where it stops, or leaves it.
    pub tiles: Arc<Vec<(Point, i8)>>,
    /// It is not here after. Before, it never is.
    pub passes: bool,
}
