//! Light and weather: how the world is lit through a day, and the small things that drift in the air.

use crate::{Kind, Ref, Sheds, Wanted};
use serde::Deserialize;

/// A mood of light. One that covers a place is a whole day of looks; an event is laid over it and says
/// only what it changes.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Mood {
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub over: Over,
    /// Looks at hours of the day, in order. Between two of them everything glides, round midnight too.
    pub keys: Vec<Key>,
    /// Particles that come with it, and how many of them: 1 is the particle's own density.
    #[serde(default)]
    pub brings: Vec<(Ref<Particle>, f32)>,
    /// How wet it leaves the ground under the open sky, 0 to 1: puddles, rings on water, a dark shine.
    #[serde(default)]
    pub wets: f32,
    /// How much of all that lies open it covers with snow, 0 to 1.
    #[serde(default)]
    pub whitens: f32,
    /// A magic that boils over while it lasts, and by how much: 1 is as strong as it ever is by itself.
    #[serde(default)]
    pub stirs: Option<(Ref<crate::Magic>, f32)>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// Everything under the open sky.
    Sky,
    /// Everything no sky reaches.
    Under,
    /// Within four walls where somebody lives.
    Home,
    /// Switched on by an event or the weather, over either.
    Event,
}

/// The light at an hour. Colors are `0xRRGGBB`. What falls on level ground, `sky` and `sun` with their powers and
/// the sun's height, is the color everything is seen in: white in all is plain daylight. How `sun_power` compares
/// with `sky_power` is how strongly shapes are modelled.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Key {
    /// 0 to 24.
    pub at: f32,
    /// The sun or the moon, whichever is up.
    pub sun: Option<u32>,
    pub sun_power: Option<f32>,
    /// Where it stands: degrees clockwise from north, and degrees above the horizon.
    pub from: Option<f32>,
    pub up: Option<f32>,
    /// Light from everywhere.
    pub sky: Option<u32>,
    pub sky_power: Option<f32>,
    /// Thin light on the edges that turn away from the viewer.
    pub rim: Option<u32>,
    pub rim_power: Option<f32>,
    /// Steps along every ramp.
    pub shift: Option<f32>,
    /// How bright lamps burn.
    pub lamps: Option<f32>,
    /// How much the air around a lamp shows.
    pub haze: Option<f32>,
    /// How far light shows its own color on what has none of it, 0 to 1. Under a red light of 0 grass is black.
    pub soak: Option<f32>,
    /// How much of its own hue everything keeps on top of what the light leaves of it, 0 to 1. A red moon with some
    /// of it is red all over, and grass, water and stone can still be told apart.
    pub own: Option<f32>,
    /// How far the land steps back into dusk behind those who stand on it, 0 to 1. Lamps and patches of sun bring it
    /// out again.
    pub deep: Option<f32>,
}

impl Key {
    /// Everything said, in one order: numbers, then colors.
    pub const fn numbers(&self) -> [Option<f32>; 11] {
        [
            self.sun_power,
            self.from,
            self.up,
            self.sky_power,
            self.rim_power,
            self.shift,
            self.lamps,
            self.haze,
            self.soak,
            self.own,
            self.deep,
        ]
    }

    pub const fn colors(&self) -> [Option<u32>; 3] {
        [self.sun, self.sky, self.rim]
    }
}

impl Kind for Mood {
    const FOLDER: &'static str = "moods";

    fn problems(&self, out: &mut Vec<String>) {
        for v in [self.wets, self.whitens] {
            if !(0.0..=1.0).contains(&v) {
                out.push("`wets` and `whitens` go from 0 to 1".into());
            }
        }
        if self.keys.is_empty() {
            out.push("a mood needs at least one key".into());
        }
        if self.keys.windows(2).any(|k| k[0].at >= k[1].at)
            || self.keys.iter().any(|k| !(0.0..24.0).contains(&k.at))
        {
            out.push("keys must go forward through the hours 0 to 24".into());
        }
        // Gliding from a value to nothing has no meaning, so all keys of a mood speak about the same.
        let says = |k: &Key| {
            (
                k.numbers().map(|n| n.is_some()),
                k.colors().map(|c| c.is_some()),
            )
        };
        if self.keys.windows(2).any(|k| says(&k[0]) != says(&k[1])) {
            out.push("every key of a mood must set the same fields".into());
        }
        if self.over != Over::Event && self.keys.iter().any(|k| says(k) != ([true; 11], [true; 3]))
        {
            out.push("only an event may leave fields out".into());
        }
    }
}

/// Something small in the air: a mote, a snowflake, an ember. Sizes and speeds are in tiles and seconds.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Particle {
    pub name: String,
    pub from: Origin,
    /// How many are there at a time, on average, per tile or per thing they come from.
    pub many: f32,
    /// Seconds each lasts.
    pub life: f32,
    /// How high above the ground it starts, from and to.
    #[serde(default)]
    pub starts: (f32, f32),
    /// How far around its origin it starts.
    #[serde(default)]
    pub spread: f32,
    /// East, south, up, per second.
    #[serde(default)]
    pub moves: (f32, f32, f32),
    /// How differently each one moves, as a share of `moves`.
    #[serde(default)]
    pub varies: f32,
    /// Pulled down, tiles per second per second.
    #[serde(default)]
    pub falls: f32,
    /// The share of its way back to the middle of its origin that it goes during its life: flames come to a point.
    #[serde(default)]
    pub gathers: f32,
    /// Goes round the middle of its origin so many times a second, at the distance it started from. Less than 0 is
    /// the other way round.
    #[serde(default)]
    pub turns: f32,
    /// Strays this far to the sides, this many times a second.
    #[serde(default)]
    pub strays: (f32, f32),
    #[serde(default)]
    pub shape: Shape,
    /// One after the other over its life, each held.
    #[serde(default)]
    pub colors: Vec<u32>,
    /// The same as steps, 0 to 6, of the ramp of the mark it comes from, so that it has its color. Only for
    /// what comes from marks, which may have `colors` instead.
    #[serde(default)]
    pub tones: Vec<u8>,
    /// 0 is lit like the ground, 1 gives off its own light.
    #[serde(default)]
    pub glows: f32,
    /// Times a second it goes out and on again.
    #[serde(default)]
    pub blinks: f32,
    /// When it is about, from one hour to another, round midnight if need be. Always, if left out.
    #[serde(default)]
    pub hours: Option<(f32, f32)>,
    /// Which sort of place: under the sky, under the ground, or either.
    #[serde(default)]
    pub place: Place,
    /// Comes only with a mood that brings it.
    #[serde(default)]
    pub brought: bool,
    /// There are as many of it as this magic is strong at the hour.
    #[serde(default)]
    pub of: Option<Ref<crate::Magic>>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Origin {
    /// Anywhere over ground.
    Air,
    /// Anywhere over liquid.
    Liquid,
    /// Things that shed `fire` and whose light is at least this unsteady.
    Flames(f32),
    /// Marks that shed this, see [`crate::model::Skin::sheds`]: `Mark("fire")`. All lengths are in halves of the
    /// width of the mark, and `many` is for one that is a tile wide: smaller ones have fewer, by their area.
    Mark(Sheds),
    /// Things that carry a tag.
    Things(Wanted),
    /// The foot of falls.
    Falls,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Any,
    Sky,
    Under,
}

/// Shapes are given in pixels of the world, since that is what they are made of.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Dot,
    /// A dot with four dim neighbours.
    Spark,
    /// A line along its way, this many pixels long.
    Streak(u8),
    /// Two pixels that turn over as they go.
    Flake,
    /// A few pixels, each its own shade: from this many across to that many, never more than `Shape::MOST`. What
    /// should look bigger is made of more of them.
    Fleck(u8, u8),
}

impl Shape {
    /// Nothing in the air is wider than this many pixels, or it reads as a block.
    pub const MOST: u8 = 3;
}

impl Kind for Particle {
    const FOLDER: &'static str = "particles";

    fn problems(&self, out: &mut Vec<String>) {
        if !matches!(self.from, Origin::Mark(_)) && !self.tones.is_empty() {
            out.push("tones are for what comes from marks".into());
        }
        if self.tones.is_empty() && self.colors.is_empty() {
            out.push("it needs a color".into());
        }
        if self.tones.iter().any(|t| *t > 6) {
            out.push("a ramp has tones 0 to 6".into());
        }
        if matches!(self.shape, Shape::Fleck(a, b) if a.max(b) > Shape::MOST || a.min(b) == 0) {
            out.push(format!(
                "a fleck is 1 to {} pixels across; use more of them instead",
                Shape::MOST
            ));
        }
        if self.life <= 0.0 || self.many < 0.0 {
            out.push("it needs a life longer than 0 and no fewer than none".into());
        }
    }
}
