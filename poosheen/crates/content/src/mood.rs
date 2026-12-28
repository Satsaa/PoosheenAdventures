//! Light and weather: how the world is lit through a day, and the small things that drift in the air.

use crate::{Kind, Ref, Sheds, Thing, Wanted};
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
    /// The color of what its light does not reach, and how far that goes toward it, 0 to 1: blue shadows under a red
    /// moon.
    #[serde(default)]
    pub shade: Option<(u32, f32)>,
    /// How much more than usual whatever shines by itself spills over: eyes, lamps, embers. 0 is as usual.
    #[serde(default)]
    pub kindles: f32,
    /// Light from above that moves over the land.
    #[serde(default)]
    pub veils: Option<Veils>,
    /// A magic that boils over while it lasts, and by how much: 1 is as strong as it ever is by itself.
    #[serde(default)]
    pub stirs: Option<(Ref<crate::Magic>, f32)>,
    /// Light that is there for a moment.
    #[serde(default)]
    pub flashes: Option<Flashes>,
    /// Factors on how often a place that may have it does, by what holds there. The rest is as likely as the place says.
    #[serde(default)]
    pub at: Vec<(String, f32)>,
}

/// Bands of light that wind over the land, one after the other, and wander. They have a sharp edge to the south and
/// fade to the north, as curtains do that hang over the land. Water and snow show them best.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Veils {
    /// From the sharp edge to where it fades, up to [`Veils::COLORS`] of them.
    pub colors: Vec<u32>,
    /// 1 is about as bright as a lamp close by.
    pub power: f32,
    /// Tiles from one band to the next.
    pub apart: f32,
    /// Tiles a second.
    pub wanders: f32,
}

impl Veils {
    pub const COLORS: usize = 3;
}

/// Lightning: for a moment the land is lit from one side, with hard shadows. Never more than two beats at a time and
/// then a pause, as quicker flicker is a danger to some who look.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Flashes {
    pub color: u32,
    /// As that of a sun.
    pub power: f32,
    /// Seconds from one to the next, on average.
    pub every: f32,
    /// How many of a flash come down, on average, on a square of [`Flashes::FIELD`] tiles a side.
    #[serde(default)]
    pub strikes: f32,
    /// What flies about where one came down, and how many of them.
    #[serde(default)]
    pub throws: Vec<(Ref<Particle>, f32)>,
}

impl Flashes {
    pub const FIELD: i32 = 32;
    /// The shortest pause.
    pub const PAUSE: f32 = 3.0;
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// The map: what it is seen in, whatever the weather is.
    Map,
    /// Everything under the open sky.
    Sky,
    /// Everything no sky reaches.
    Under,
    /// Places that name it, laid over the one for all that no sky reaches: it says only what is different there.
    Within,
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
    pub const fn numbers(&self) -> [Option<f32>; 10] {
        [
            self.sun_power,
            self.from,
            self.up,
            self.sky_power,
            self.shift,
            self.lamps,
            self.haze,
            self.soak,
            self.own,
            self.deep,
        ]
    }

    pub const fn colors(&self) -> [Option<u32>; 2] {
        [self.sun, self.sky]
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
        if self.shade.is_some_and(|s| !(0.0..=1.0).contains(&s.1)) {
            out.push("`shade` goes from 0 to 1".into());
        }
        if self
            .veils
            .as_ref()
            .is_some_and(|v| !(1..=Veils::COLORS).contains(&v.colors.len()) || v.apart < 1.0)
        {
            out.push(format!(
                "`veils` have 1 to {} colors and are a tile apart or more",
                Veils::COLORS
            ));
        }
        if self
            .flashes
            .as_ref()
            .is_some_and(|f| f.every < Flashes::PAUSE)
        {
            out.push(format!(
                "`flashes` come every {} seconds at most",
                Flashes::PAUSE
            ));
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
        if !matches!(self.over, Over::Event | Over::Within)
            && self.keys.iter().any(|k| says(k) != ([true; 10], [true; 2]))
        {
            out.push("only an event or the light of a place may leave fields out".into());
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
    /// Lights what is around it. For few and rare ones, as each is a lamp.
    #[serde(default)]
    pub light: Option<Shine>,
    /// What it leaves behind on its way, and how many a second. Those leave nothing themselves.
    #[serde(default)]
    pub trails: Vec<(Ref<Particle>, f32)>,
    /// What comes of it where it meets the ground: how many, and over how many seconds. Its light stays there and
    /// goes out until its life is over.
    #[serde(default)]
    pub lands: Vec<(Ref<Particle>, f32, f32)>,
    /// A thing that is seen in its place for so much of its life, 0 to 1: a paper lantern, until it is only a star.
    #[serde(default)]
    pub carries: Option<(Ref<Thing>, f32)>,
    /// There are as many of it as this magic is strong at the hour.
    #[serde(default)]
    pub of: Option<Ref<crate::Magic>>,
}

/// The light of a particle.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shine {
    pub color: u32,
    /// Tiles.
    pub reach: f32,
    pub power: f32,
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
    /// Chimneys of houses with somebody up in them.
    Chimneys,
    /// Only what others leave behind or throw up, see [`Particle::trails`], [`Particle::lands`] and
    /// [`Flashes::throws`].
    Others,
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
    /// A billow with its own light and shade, for smoke: from this many across to that many, at 32 to a tile, never
    /// more than `Shape::PUFF`. Its picture goes along with it, so it does not shimmer, and a few are enough.
    Puff(u8, u8),
}

impl Shape {
    /// Nothing in the air is wider than this many pixels, or it reads as a block.
    pub const MOST: u8 = 3;
    /// But for a puff, which is a picture and no block.
    pub const PUFF: u8 = 32;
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
        if matches!(self.shape, Shape::Puff(a, b) if a.max(b) > Shape::PUFF || a.min(b) < 4) {
            out.push(format!("a puff is 4 to {} pixels across", Shape::PUFF));
        }
        if self.life <= 0.0 || self.many < 0.0 {
            out.push("it needs a life longer than 0 and no fewer than none".into());
        }
        // Each of them is a lamp or a picture, and a screen has some five hundred tiles.
        if self.from == Origin::Air
            && self.many > 0.02
            && (self.light.is_some() || self.carries.is_some())
        {
            out.push("what lights or carries something in the air must be rarer".into());
        }
    }
}
