//! Port of the enemy half of `demo/src/content/creatures.ts`.
//!
//! THE ENEMY REGISTRY: the enemy kinds ([`ENEMIES`]), the creature each is drawn as (see
//! ./creatures.rs), where they live and what they drop.

use crate::creatures::CreatureId;
use crate::items::ItemId;
use canon::serde_json::Value;
use canon::{Canon, CV};
use pcore::types::{BiomeId, PlaceStyle};

type Rgb = [f64; 3];

/// Where an enemy kind lives: written as its name (`"*"`, a biome's, a place style's).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Where {
    /// `"*"`: every region, whatever its biome
    AnyBiome,
    /// regions of this biome
    Biome(BiomeId),
    /// the interiors of this style (a dungeon's rooms)
    Place(PlaceStyle),
}

impl Where {
    pub const fn name(self) -> &'static str {
        match self {
            Where::AnyBiome => "*",
            Where::Biome(b) => b.name(),
            Where::Place(p) => p.name(),
        }
    }
    /// Biomes first, then place styles (no biome and style share a name: checked by a test).
    pub fn from_name(s: &str) -> Option<Where> {
        if s == "*" {
            return Some(Where::AnyBiome);
        }
        BiomeId::from_name(s).map(Where::Biome).or_else(|| PlaceStyle::from_name(s).map(Where::Place))
    }
}

impl Canon for Where {
    fn to_cv(&self) -> CV {
        CV::Str(self.name().to_owned())
    }
    fn from_cv(v: &Value) -> canon::Result<Self> {
        let s = String::from_cv(v)?;
        Where::from_name(&s).ok_or_else(|| format!("no such place to live: {s}"))
    }
}

/// A light a creature carries, at (x, y, ground + dz) where it stands: radius, colour, pulse.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct CarriedLight {
    pub dz: f64,
    pub r: f64,
    pub c: Rgb,
    pub pulse: f64,
}

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct EnemyKind {
    /** what it is drawn as (and its id on the map) */
    #[canon(rename = "id")]
    pub creature: CreatureId,
    pub name: &'static str,
    pub plural: &'static str,
    pub icon: &'static str,
    /** where it lives */
    #[canon(rename = "biomes")]
    pub lives: &'static [Where],
    /** what beating it tends to drop (a renewable source) */
    pub drops: ItemId,
    /** only out at night */
    #[canon(flag)]
    pub night: bool,
    /** only out by day */
    #[canon(flag)]
    pub day: bool,
    /** how common, relative to the others in its biome */
    pub weight: f64,
    /** the light it carries on the map, if any */
    pub light: Option<CarriedLight>,
}

impl EnemyKind {
    /// Whether it roams the regions of this biome.
    pub fn roams(&self, biome: BiomeId) -> bool {
        self.lives.iter().any(|&w| w == Where::Biome(biome) || w == Where::AnyBiome)
    }
    /// Whether it haunts the interiors of this style.
    pub fn haunts(&self, style: PlaceStyle) -> bool {
        self.lives.contains(&Where::Place(style))
    }
}

/// What an enemy kind leaves out: out day and night, carrying no light. Every entry says its own
/// creature, names, icon, home, drop and weight.
const ENEMY: EnemyKind = EnemyKind {
    creature: CreatureId::Generic,
    name: "",
    plural: "",
    icon: "",
    lives: &[],
    drops: ItemId::Rupees,
    night: false,
    day: false,
    weight: 0.0,
    light: None,
};

use pcore::types::BiomeId::{Badlands, Beach, Castle, Cavern, Crystal, Desert, Flooded, Forest, Lake, Magma, Mountain, Plains, Sky, Snow};
use CreatureId as C;
use ItemId::{Arrows, Bombs, Rupees};
use Where::{AnyBiome, Biome, Place};

/// Every enemy kind, in the TS's order (the order a region's pool is drawn from).
pub static ENEMIES: &[EnemyKind] = &[
    EnemyKind {
        creature: C::Knoblin,
        name: "Knoblin",
        plural: "Knoblins",
        icon: "♞",
        lives: &[Biome(Plains), Biome(Forest), Biome(Badlands), Place(PlaceStyle::Dungeon)],
        drops: Rupees,
        weight: 5.0,
        ..ENEMY
    },
    EnemyKind { creature: C::Snapjaw, name: "Snapjaw", plural: "Snapjaws", icon: "≋", lives: &[Biome(Lake), Biome(Beach), Biome(Flooded)], drops: Rupees, weight: 4.0, ..ENEMY },
    EnemyKind { creature: C::Frostmite, name: "Frostmite", plural: "Frostmites", icon: "❄", lives: &[Biome(Snow)], drops: Arrows, night: true, weight: 2.0, ..ENEMY },
    EnemyKind { creature: C::Knoblin, name: "Snow Knoblin", plural: "Snow Knoblins", icon: "♞", lives: &[Biome(Snow)], drops: Rupees, weight: 3.0, ..ENEMY },
    EnemyKind { creature: C::Dustling, name: "Dustling", plural: "Dustlings", icon: "☼", lives: &[Biome(Desert), Biome(Badlands)], drops: Bombs, day: true, weight: 3.0, ..ENEMY },
    EnemyKind { creature: C::Rockback, name: "Sand Rockback", plural: "Sand Rockbacks", icon: "◭", lives: &[Biome(Desert)], drops: Bombs, weight: 2.0, ..ENEMY },
    EnemyKind { creature: C::Rockback, name: "Rockback", plural: "Rockbacks", icon: "◭", lives: &[Biome(Mountain), Biome(Crystal), Biome(Magma)], drops: Bombs, weight: 4.0, ..ENEMY },
    EnemyKind {
        creature: C::Bat,
        name: "Cave Bat",
        plural: "Cave Bats",
        icon: "⌄",
        // (no interior is cave-styled yet that draws from this: the TS lists it all the same)
        lives: &[Biome(Cavern), Biome(Flooded), Biome(Crystal), Biome(Magma), Place(PlaceStyle::Cave), Place(PlaceStyle::Dungeon)],
        drops: Rupees,
        weight: 4.0,
        ..ENEMY
    },
    EnemyKind { creature: C::Puff, name: "Cloud Puff", plural: "Cloud Puffs", icon: "☁", lives: &[Biome(Sky)], drops: Arrows, weight: 4.0, ..ENEMY },
    EnemyKind { creature: C::Knoblin, name: "Castle Guard", plural: "Castle Guards", icon: "♞", lives: &[Biome(Castle)], drops: Arrows, weight: 5.0, ..ENEMY },
    EnemyKind {
        creature: C::Wisp,
        name: "Wisp",
        plural: "Wisps",
        icon: "✧",
        lives: &[AnyBiome],
        drops: Rupees,
        night: true,
        weight: 1.5,
        light: Some(CarriedLight { dz: 0.7, r: 2.6, c: [0.4, 0.9, 1.4], pulse: 2.0 }),
        ..ENEMY
    },
    EnemyKind { creature: C::Pinjata, name: "Pinjata Poosheen", plural: "Pinjata Poosheens", icon: "♛", lives: &[AnyBiome], drops: Rupees, weight: 0.3, ..ENEMY },
];

/// The enemy kind with this id (the first entry of it: entries of one kind share its model and light).
pub fn enemy_kind(id: &str) -> Option<&'static EnemyKind> {
    ENEMIES.iter().find(|e| e.creature.name() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheres_round_trip() {
        // no biome and place style share a name, so a name is one place to live
        for b in BiomeId::ALL {
            assert_eq!(PlaceStyle::from_name(b.name()), None, "{b}");
        }
        let all = std::iter::once(Where::AnyBiome).chain(BiomeId::ALL.iter().map(|&b| Where::Biome(b))).chain(PlaceStyle::ALL.iter().map(|&p| Where::Place(p)));
        for w in all {
            assert_eq!(Where::from_name(w.name()), Some(w));
            assert_eq!(Where::from_cv(&Value::String(w.name().to_owned())), Ok(w));
        }
        assert_eq!(Where::from_name("nowhere"), None);
    }

    #[test]
    fn every_enemy_kind_is_somewhere() {
        for e in ENEMIES {
            assert!(!e.lives.is_empty() && e.weight > 0.0 && !e.name.is_empty(), "{}", e.name);
        }
        assert!(enemy_kind("wisp").and_then(|e| e.light).is_some());
        assert_eq!(enemy_kind("knoblin").map(|e| e.name), Some("Knoblin"));
    }
}
