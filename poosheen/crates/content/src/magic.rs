//! Kinds of magic: what one of them looks like, writes like, sounds like and does to a country.
//!
//! One file in `magics/` is all it takes. What a magic *brings* (stones, trees, a storm, a tower) is made from the
//! patterns in `wrought/`, once for each magic: see [`crate::wrought`].

use crate::script::Script;
use crate::{Content, Factors, Kind, Ref, Set, Thing};
use core_::{Area, Point};
use ron::value::RawValue;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Magic {
    pub name: String,
    pub about: String,
    pub colors: Colors,
    pub script: Script,
    /// What of it shows in the ground around its sources.
    #[serde(default)]
    pub veil: Veil,
    /// How strong it is from hour to hour, 0 to 1. Between two hours it glides, round midnight too. Always 1 without.
    #[serde(default)]
    pub wakes: Vec<(f32, f32)>,
    /// How much of it goes with the moon: 1 is nothing at all at new moon, 0 does not care.
    #[serde(default)]
    pub moon: f32,
    /// How likely a country has it, where 1 is as likely as none at all, and what it likes there.
    pub often: f32,
    #[serde(default)]
    pub at: Factors,
    /// What one would hear, from far away and close by, for whoever makes the sounds.
    pub hums: (String, String),
    /// Whatever the patterns in `wrought/` ask for by name and this magic has otherwise than `wrought/words.ron`.
    #[serde(default)]
    pub words: BTreeMap<String, Box<RawValue>>,
}

/// `0xRRGGBB`. All shades are worked out from these.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    /// Its one color that shines.
    pub glow: u32,
    pub stone: u32,
    pub leaf: u32,
}

/// Light in the ground. Veins run through it, and rings go out from the source, one after the other.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields, default)]
pub struct Veil {
    /// How much of the veins shows, 0 to 1, and how many tiles there are between them.
    pub veins: f32,
    pub wide: f32,
    /// Rings between the source and where its magic ends.
    pub rings: f32,
    /// How often in a second a ring sets out. Less than 0 is inward.
    pub beats: f32,
    /// Tiles a second the veins creep.
    pub creeps: f32,
}

impl Default for Veil {
    fn default() -> Self {
        Self {
            veins: 0.6,
            wide: 1.6,
            rings: 1.5,
            beats: 0.12,
            creeps: 0.05,
        }
    }
}

/// Magic that comes from a thing and lies on what is around it.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Aura {
    pub of: Ref<Magic>,
    /// Tiles until nothing of it is left.
    pub reach: f32,
    #[serde(default = "one")]
    pub power: f32,
}

impl Magic {
    /// How strong it is, 0 to 1, so many hours after the first midnight.
    pub fn strength(&self, time: f64) -> f32 {
        let hour = time.rem_euclid(24.0) as f32;
        let n = self.wakes.len();
        let by_hour = match n {
            0 => 1.0,
            _ => {
                let after = self.wakes.iter().position(|w| w.0 > hour).unwrap_or(0);
                let (a, b) = (self.wakes[(after + n - 1) % n], self.wakes[after]);
                let gap = (b.0 - a.0).rem_euclid(24.0);
                let t = if gap > 0.0 {
                    (hour - a.0).rem_euclid(24.0) / gap
                } else {
                    0.0
                };
                a.1 + (b.1 - a.1) * t
            }
        };
        let round = f64::from(crate::tale::MOON);
        // The moon is full in the middle of its round, at the midnight of that day.
        let turn = (time / 24.0).rem_euclid(round) / round;
        let full = 0.5 - 0.5 * libm::cos(turn * std::f64::consts::TAU) as f32;
        by_hour * (1.0 - self.moon * (1.0 - full))
    }
}

impl Kind for Magic {
    const FOLDER: &'static str = "magics";

    fn problems(&self, out: &mut Vec<String>) {
        self.script.problems(out);
        let share = |v: f32| (0.0..=1.0).contains(&v);
        if !share(self.moon) || !share(self.veil.veins) || self.often < 0.0 {
            out.push("`moon` and `veins` go from 0 to 1, and `often` from 0".into());
        }
        if self.wakes.windows(2).any(|w| w[0].0 >= w[1].0)
            || self
                .wakes
                .iter()
                .any(|w| !(0.0..24.0).contains(&w.0) || !share(w.1))
        {
            out.push("wakes goes forward through the hours 0 to 24, with strengths 0 to 1".into());
        }
        if self.veil.wide <= 0.0 {
            out.push("veins are more than 0 tiles apart".into());
        }
    }
}

/// How much magic lies on each tile of an area, 0 to 255, and of which kind. Empty where there is none at all.
pub fn auras(area: &Area, things: &Set<Thing>) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    for t in &area.things {
        if usize::from(t.thing) >= things.len() {
            continue;
        }
        let thing = &things[Ref::new(t.thing)];
        let Some(a) = &thing.aura else { continue };
        if out.is_empty() {
            out = vec![(0, 0); area.tiles.len()];
        }
        let mid = |at: i32, size: u8| at as f32 + f32::from(size) / 2.0;
        let (x, y) = (mid(t.at.x, thing.size.0), mid(t.at.y, thing.size.1));
        let r = a.reach.ceil() as i32 + 1;
        for ty in t.at.y - r..=t.at.y + r + i32::from(thing.size.1) {
            for tx in t.at.x - r..=t.at.x + r + i32::from(thing.size.0) {
                let p = Point::new(tx, ty);
                if !area.has(p) {
                    continue;
                }
                let far = libm::hypotf(tx as f32 + 0.5 - x, ty as f32 + 0.5 - y);
                let much = a.power * (1.0 - far / a.reach).clamp(0.0, 1.0);
                let much = (much.min(1.0) * 255.0) as u8;
                let known = &mut out[area.index(p)];
                // The stronger one has the ground.
                if much > known.0 {
                    *known = (much, a.of.index as u8);
                }
            }
        }
    }
    out
}

/// The word that a country with this magic carries, for whatever asks where it is.
pub fn land_word(content: &Content, of: Ref<Magic>) -> String {
    format!("{}-land", content.magics.name(of))
}

/// The magic that such a word is about.
pub fn of_land(content: &Content, word: &str) -> Option<Ref<Magic>> {
    content.magics.find(word.strip_suffix("-land")?)
}

const fn one() -> f32 {
    1.0
}
