//! Climate, height, walls, water and regions: from a seed to a surface, tile by tile.
//!
//! [`make`] runs the steps in order, each a function of the ones before it and of its own stream of
//! randomness. [`check`] holds any surface against the terrain rules.

pub mod check;
pub mod knowledge;
pub mod measure;
pub mod relief;
pub mod settings;
pub mod water;

mod bits;
mod climate;
mod contour;
mod country;
mod finish;
mod names;
mod noise;
pub mod par;
mod path;
mod regions;
mod rough;
mod spans;
mod surface;

pub use check::{Breach, Rule, check};
pub use climate::Climate;
pub use knowledge::{Between, NO_PATCH, Patch, Patches, Touch};
pub use relief::Run;
pub use settings::Settings;
pub use water::{Drop, End, Lake, River};

use content::Content;
use core_::{Area, Rng};

/// The finished surface and what is known about it.
pub struct Land {
    pub settings: Settings,
    /// Tiles, owners and regions. Parts come first in `area.regions`, each with its region as parent.
    /// The sea has no owner.
    pub area: Area,
    /// Every straight stretch of wall, by its toe, from north to south.
    pub runs: Vec<Run>,
    pub lakes: Vec<Lake>,
    /// Main rivers before those that join them, so [`End::River`] always points back.
    pub rivers: Vec<River>,
    pub patches: Patches,
    pub climate: Climate,
    inland: noise::Field,
}

impl Land {
    /// Tiles to the coast, roughly. 0 at sea.
    pub fn inland(&self, p: core_::Point) -> f32 {
        self.inland.at(p.x as f32 + 0.5, p.y as f32 + 0.5)
    }

    /// Whether a tile of land has the sea beside it.
    pub fn coast(&self, p: core_::Point) -> bool {
        let sea = |q| {
            self.area.tile(q).is_some() && self.area.owner[self.area.index(q)].contains(&u16::MAX)
        };
        self.area.tile(p).is_some()
            && self.area.owner[self.area.index(p)]
                .iter()
                .any(|o| *o != u16::MAX)
            && (sea(p) || core_::Dir8::CARDINAL.iter().any(|d| sea(p.step(*d))))
    }
}

/// Told what is being done and how far the whole is, 0 to 1. Answers whether to go on.
pub type Progress<'a> = &'a mut dyn FnMut(&str, f32) -> bool;

/// Makes the land of a seed, or nothing when `progress` said to stop.
pub fn make(seed: u64, settings: Settings, content: &Content, progress: Progress) -> Option<Land> {
    let s = settings.sane();
    let rng = Rng::new(seed).fork("land");
    let mut step = |word: &str, from: f32, to: f32, t: f32| progress(word, from + (to - from) * t);

    if !step("Raising the land", 0.0, 0.0, 0.0) {
        return None;
    }
    let mut rough = rough::make(&rng.fork("rough"), &s);
    if !step("Laying the climate", 0.08, 0.08, 0.0) {
        return None;
    }
    let air = climate::make(&rng.fork("climate"), &s, &rough);
    let country = country::make(&rng.fork("country"), &s, content, &rough, &air);
    let height = country::shaped(&rng.fork("shape"), &s, &rough, &country);
    let mut relief = relief::make(&rng.fork("relief"), &s, &rough.shore, &height, &mut |t| {
        step("Cutting cliffs", 0.12, 0.45, t)
    })?;
    // Only the way to the sea is asked for from here on.
    for spent in [&mut rough.shore, &mut rough.height, &mut rough.rugged] {
        *spent = noise::Field::spent();
    }
    let mut area = surface::tiles("Surface", s.w, s.h, &relief);
    let givens = water::Givens {
        settings: &s,
        rough: &rough,
        height: &height,
        air: &air,
        country: &country,
        relief: &relief,
    };
    let water = water::make(&rng.fork("water"), &givens, &mut area, &mut |t| {
        step("Letting the rivers run", 0.48, 0.68, t)
    })?;
    let givens = regions::Givens {
        settings: &s,
        content,
        rough: &rough,
        air: &air,
        country: &country,
        relief: &relief,
        wet: &water.wet,
    };
    regions::make(&rng.fork("regions"), &givens, &mut area, &mut |t| {
        step("Drawing borders", 0.68, 0.9, t)
    })?;
    relief.tiers = Vec::new();
    if !step("Sounding the depths", 0.9, 0.9, 0.0) {
        return None;
    }
    finish::make(
        &rng.fork("finish"),
        &s,
        content,
        &mut area,
        &height,
        &relief,
        &country,
        &water,
    );
    if !step("Surveying", 0.95, 0.95, 0.0) {
        return None;
    }
    drop((height, country, water.wet, water.ponds));
    let patches = knowledge::patches(&area, &relief.runs);
    step("Done", 1.0, 1.0, 0.0).then_some(Land {
        settings: s,
        area,
        runs: relief.runs,
        lakes: water.lakes,
        rivers: water.rivers,
        patches,
        climate: air,
        inland: rough.inland,
    })
}
