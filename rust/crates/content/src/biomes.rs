//! Port of `demo/src/content/biomes.ts`.
//!
//! THE BIOME REGISTRY. One entry per biome: its look (ground, rim, scenery and densities, ponds), and
//! for the biomes a world's regions are drawn from, their names, heights, map colour and the gates
//! that feel at home there, plus what lies beneath them in the underworld.

use crate::ids::{D, T};
use crate::items::ItemId;
use canon::Canon;
pub use pcore::types::BiomeId;
use std::sync::LazyLock;

/// An overworld biome as the world plan chooses it (`BiomeDef.pick` is this without the id).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Biome {
    pub id: BiomeId,
    pub name: &'static [&'static str],
    pub elev: &'static [f64],
    pub color: &'static str,
    /** gate kinds that feel at home here get a bonus when choosing how to lock an edge */
    pub likes: &'static [ItemId],
}

/// `Omit<Biome, 'id'>`
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct BiomePick {
    pub name: &'static [&'static str],
    pub elev: &'static [f64],
    pub color: &'static str,
    pub likes: &'static [ItemId],
}

/// The underworld region below a region of a biome.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct UnderBiome {
    pub id: BiomeId,
    pub name: &'static str,
    pub color: &'static str,
}

/// A biome: how a region of it is built (`BiomeStyle`: gen/stackBase.ts, gen/stackFeatures.ts),
/// and (`BiomeDef`) where it is drawn from and what lies below it.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct BiomeDef {
    pub ground: u8,
    /** what the solid rim of the region is made of */
    pub rim: &'static [u8],
    pub rim_ground: Option<u8>,
    /** how far the rim stands above the region's ground (built walls) */
    pub rim_rise: Option<f64>,
    pub solid: &'static [u8],
    pub soft: &'static [u8],
    pub density: f64,
    pub pond: Option<u8>,
    /** a world's regions are drawn from these (in this order) */
    pub pick: Option<BiomePick>,
    /** the underworld region below a region of this biome */
    pub under: Option<UnderBiome>,
    /** share of a region's tiles that turns to lava when the world has lava */
    pub lava_share: Option<f64>,
    /** its caves run with molten rock (where the world has lava) */
    #[canon(flag)]
    pub molten: bool,
}

/// TS `BiomeStyle`: the look part of a `BiomeDef` (the same entries: `STYLES` is `BIOME_DEFS`).
pub type BiomeStyle = BiomeDef;

/// What an entry leaves out: no rim ground or rise, no pond, not drawn for the overworld, nothing
/// below it, no lava. Every entry says its own ground, rim, solid, soft and density.
const BIOME: BiomeDef = BiomeDef {
    ground: T::GRASS,
    rim: &[],
    rim_ground: None,
    rim_rise: None,
    solid: &[],
    soft: &[],
    density: 0.0,
    pond: None,
    pick: None,
    under: None,
    lava_share: None,
    molten: false,
};

use crate::items::ItemId::{BombBag, Bow, Flippers, Glove, Hookshot, Lantern, Sword};
use BiomeId::{Cavern, Crystal, Flooded, Magma};

/// Every biome by id, in the TS's key order (which is [`BiomeId`]'s: checked by a test).
pub static BIOME_DEFS: &[(BiomeId, BiomeDef)] = &[
    (
        BiomeId::Plains,
        BiomeDef {
            ground: T::GRASS,
            rim: &[D::TREE],
            solid: &[D::TREE, D::ROCK],
            soft: &[D::TUFT, D::FLOWER, D::FLOWER],
            density: 0.025,
            pick: Some(BiomePick { name: &["Pusheen Meadow", "Whisker Fields", "Sunny Commons"], elev: &[1.0], color: "#7fc866", likes: &[Sword] }),
            under: Some(UnderBiome { id: Cavern, name: "Burrow Network", color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Forest,
        BiomeDef {
            ground: T::GRASS,
            rim: &[D::TREE, D::PINE],
            solid: &[D::TREE, D::PINE],
            soft: &[D::TUFT, D::MUSHROOM],
            density: 0.08,
            pick: Some(BiomePick { name: &["Mossback Woods", "Gnawwood Thicket", "Tangle Grove"], elev: &[1.0, 2.0], color: "#3f8f52", likes: &[Sword, Lantern] }),
            under: Some(UnderBiome { id: Cavern, name: "Root Cellars", color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Mountain,
        BiomeDef {
            ground: T::STONE,
            rim: &[D::ROCK],
            solid: &[D::ROCK],
            soft: &[D::TUFT],
            density: 0.05,
            pick: Some(BiomePick { name: &["Stonepaw Crags", "Knoblin Heights", "Grumble Peaks"], elev: &[3.0, 4.0, 5.0, 6.0, 7.0], color: "#9a8f86", likes: &[Glove, BombBag, Hookshot] }),
            under: Some(UnderBiome { id: Crystal, name: "Crystal Deeps", color: "#7a6fc0" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Lake,
        BiomeDef {
            ground: T::SWAMP,
            rim: &[],
            rim_ground: Some(T::DEEP),
            solid: &[D::REED],
            soft: &[D::REED, D::TUFT],
            density: 0.03,
            pond: Some(T::WATER),
            pick: Some(BiomePick { name: &["Shellback Marsh", "Glimmer Ponds", "Reedwater"], elev: &[1.0], color: "#4a9fb8", likes: &[Flippers] }),
            under: Some(UnderBiome { id: Flooded, name: "Drowned Hollows", color: "#3d6f8a" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Desert,
        BiomeDef {
            ground: T::SAND,
            rim: &[D::ROCK, D::CACTUS],
            solid: &[D::CACTUS, D::ROCK],
            soft: &[],
            density: 0.035,
            pick: Some(BiomePick { name: &["Sunspill Dunes", "Dry Crumb Flats", "Sunbaked Reach"], elev: &[1.0, 2.0], color: "#d9b96a", likes: &[BombBag, Glove] }),
            under: Some(UnderBiome { id: Magma, name: "Ember Tunnels", color: "#b4543a" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Snow,
        BiomeDef {
            ground: T::SNOW,
            rim: &[D::PINE],
            solid: &[D::PINE, D::ROCK],
            soft: &[],
            density: 0.045,
            pick: Some(BiomePick { name: &["Frostpaw Ridge", "Cold Nap Tundra", "Shiver Shelf"], elev: &[2.0, 3.0, 4.0, 5.0, 6.0], color: "#cfe3ee", likes: &[Hookshot, Bow] }),
            under: Some(UnderBiome { id: Crystal, name: "Glacier Vault", color: "#7a6fc0" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Badlands,
        BiomeDef {
            ground: T::DIRT,
            rim: &[D::ROCK],
            solid: &[D::DEADTREE, D::ROCK],
            soft: &[D::TUFT],
            density: 0.045,
            pick: Some(BiomePick { name: &["Echo Canyon", "Rustrock Gulch", "Cracked Mesa"], elev: &[2.0, 3.0, 4.0], color: "#b8694a", likes: &[Hookshot, BombBag, Bow] }),
            under: Some(UnderBiome { id: Magma, name: "Cinder Warrens", color: "#b4543a" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Beach,
        BiomeDef {
            ground: T::SAND,
            rim: &[],
            rim_ground: Some(T::DEEP),
            solid: &[D::PALM, D::ROCK],
            soft: &[D::TUFT],
            density: 0.03,
            pick: Some(BiomePick { name: &["Saltwhisker Shore", "Seashell Strand", "Driftwood Cove"], elev: &[1.0], color: "#e6d59a", likes: &[Flippers, Glove] }),
            under: Some(UnderBiome { id: Flooded, name: "Tidal Grotto", color: "#3d6f8a" }),
            ..BIOME
        },
    ),
    // the underworld
    (
        BiomeId::Cavern,
        BiomeDef { ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::STALAG], soft: &[D::MUSHROOM], density: 0.04, lava_share: Some(0.012), ..BIOME },
    ),
    (
        BiomeId::Flooded,
        BiomeDef { ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::STALAG], soft: &[D::MUSHROOM], density: 0.02, pond: Some(T::WATER), ..BIOME },
    ),
    (
        BiomeId::Crystal,
        BiomeDef { ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::CRYSTAL, D::STALAG], soft: &[], density: 0.05, lava_share: Some(0.006), ..BIOME },
    ),
    (
        BiomeId::Magma,
        BiomeDef {
            ground: T::CAVE,
            rim: &[],
            rim_ground: Some(T::CAVEWALL),
            solid: &[D::STALAG],
            soft: &[],
            density: 0.02,
            pond: Some(T::LAVA),
            lava_share: Some(0.07),
            molten: true,
            ..BIOME
        },
    ),
    // built places: a castle stands on the screen grid inside straight stone walls; a town is a meadow with streets
    (
        BiomeId::Castle,
        BiomeDef {
            ground: T::STONE,
            rim: &[],
            rim_ground: Some(T::WALL),
            rim_rise: Some(1.0),
            solid: &[D::PILLAR],
            soft: &[D::TUFT],
            density: 0.01,
            under: Some(UnderBiome { id: Cavern, name: "Castle Catacombs", color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Town,
        BiomeDef {
            ground: T::GRASS,
            rim: &[D::TREE],
            solid: &[D::TREE],
            soft: &[D::FLOWER, D::FLOWER, D::TUFT],
            density: 0.012,
            under: Some(UnderBiome { id: Cavern, name: "Town Cellars", color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (BiomeId::Sky, BiomeDef { ground: T::CLOUD, rim: &[], rim_ground: Some(T::MIST), solid: &[D::PILLAR], soft: &[], density: 0.015, ..BIOME }),
];

/// The look of every biome, by id.
pub static STYLES: &[(BiomeId, BiomeStyle)] = BIOME_DEFS;

/// The registry entry of biome id.
pub fn biome(id: BiomeId) -> Option<&'static BiomeDef> {
    BIOME_DEFS.iter().find(|(k, _)| *k == id).map(|(_, b)| b)
}

/// `STYLES[id]`: the look of biome id.
pub fn style(id: BiomeId) -> Option<&'static BiomeStyle> {
    biome(id)
}

/// The overworld biomes a world's regions are drawn from, in their order (the first is the start's).
pub static BIOMES: LazyLock<Vec<Biome>> = LazyLock::new(|| {
    BIOME_DEFS
        .iter()
        .filter_map(|&(id, b)| b.pick.map(|p| Biome { id, name: p.name, elev: p.elev, color: p.color, likes: p.likes }))
        .collect()
});

/// What lies beneath a region of each overworld biome (in the TS's key order).
pub static UNDER_BIOMES: LazyLock<Vec<(BiomeId, UnderBiome)>> =
    LazyLock::new(|| BIOME_DEFS.iter().filter_map(|&(id, b)| b.under.map(|u| (id, u))).collect());

/// `UNDER_BIOMES[id]`
pub fn under_biome(id: BiomeId) -> Option<&'static UnderBiome> {
    UNDER_BIOMES.iter().find(|(k, _)| *k == id).map(|(_, u)| u)
}

/// Islands are regions too; they take a look from this list and a name of their own.
pub const ISLAND_BIOMES: &[BiomeId] = &[BiomeId::Beach, BiomeId::Beach, BiomeId::Forest, BiomeId::Plains, BiomeId::Desert];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_defs_follow_the_ids() {
        // one entry per biome, in BiomeId's order; the ids with no entry are the waters and wilds
        // between regions, and only those
        let with: Vec<BiomeId> = BIOME_DEFS.iter().map(|(id, _)| *id).collect();
        let in_order: Vec<BiomeId> = BiomeId::ALL.iter().copied().filter(|id| with.contains(id)).collect();
        assert_eq!(with, in_order, "BIOME_DEFS must list each biome once, in BiomeId order");
        let without: Vec<BiomeId> = BiomeId::ALL.iter().copied().filter(|id| !with.contains(id)).collect();
        assert_eq!(without, [BiomeId::River, BiomeId::Ocean, BiomeId::Range, BiomeId::Thicket, BiomeId::Wastes]);
        for &id in BiomeId::ALL.iter() {
            assert_eq!(BiomeId::from_name(id.name()), Some(id));
        }
        // what lies below a biome is a biome with a look of its own
        for (_, u) in UNDER_BIOMES.iter() {
            assert!(biome(u.id).is_some_and(|b| b.pick.is_none()), "{}", u.id);
        }
    }
}
