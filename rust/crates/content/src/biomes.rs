//! Port of `demo/src/content/biomes.ts`.
//!
//! THE BIOME REGISTRY. One entry per biome: its look (ground, rim, scenery and densities, ponds), and
//! for the biomes a world's regions are drawn from, their names, heights, map colour and the gates
//! that feel at home there, plus what lies beneath them in the underworld.

use crate::ids::{D, T};
use canon::Canon;
use std::sync::LazyLock;

/// An overworld biome as the world plan chooses it (`BiomeDef.pick` is this without the id).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Biome {
    pub id: &'static str,
    pub name: &'static [&'static str],
    pub elev: &'static [f64],
    pub color: &'static str,
    /** gate kinds that feel at home here get a bonus when choosing how to lock an edge */
    pub likes: &'static [&'static str],
}

/// `Omit<Biome, 'id'>`
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct BiomePick {
    pub name: &'static [&'static str],
    pub elev: &'static [f64],
    pub color: &'static str,
    pub likes: &'static [&'static str],
}

/// The underworld region below a region of a biome.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct UnderBiome {
    pub id: &'static str,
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

/// An entry with what every biome must say (ground, rim, solid, soft, density); the rest is left out.
const fn def(ground: u8, rim: &'static [u8], solid: &'static [u8], soft: &'static [u8], density: f64) -> BiomeDef {
    BiomeDef { ground, rim, rim_ground: None, rim_rise: None, solid, soft, density, pond: None, pick: None, under: None, lava_share: None, molten: false }
}

const fn pick(name: &'static [&'static str], elev: &'static [f64], color: &'static str, likes: &'static [&'static str]) -> Option<BiomePick> {
    Some(BiomePick { name, elev, color, likes })
}

const fn under(id: &'static str, name: &'static str, color: &'static str) -> Option<UnderBiome> {
    Some(UnderBiome { id, name, color })
}

/// Every biome by id, in the TS's key order.
pub static BIOME_DEFS: &[(&str, BiomeDef)] = &[
    (
        "plains",
        BiomeDef {
            pick: pick(&["Pusheen Meadow", "Whisker Fields", "Sunny Commons"], &[1.0], "#7fc866", &["sword"]),
            under: under("cavern", "Burrow Network", "#6b5a48"),
            ..def(T::GRASS, &[D::TREE], &[D::TREE, D::ROCK], &[D::TUFT, D::FLOWER, D::FLOWER], 0.025)
        },
    ),
    (
        "forest",
        BiomeDef {
            pick: pick(&["Mossback Woods", "Gnawwood Thicket", "Tangle Grove"], &[1.0, 2.0], "#3f8f52", &["sword", "lantern"]),
            under: under("cavern", "Root Cellars", "#6b5a48"),
            ..def(T::GRASS, &[D::TREE, D::PINE], &[D::TREE, D::PINE], &[D::TUFT, D::MUSHROOM], 0.08)
        },
    ),
    (
        "mountain",
        BiomeDef {
            pick: pick(&["Stonepaw Crags", "Knoblin Heights", "Grumble Peaks"], &[3.0], "#9a8f86", &["glove", "bombBag", "hookshot"]),
            under: under("crystal", "Crystal Deeps", "#7a6fc0"),
            ..def(T::STONE, &[D::ROCK], &[D::ROCK], &[D::TUFT], 0.05)
        },
    ),
    (
        "lake",
        BiomeDef {
            rim_ground: Some(T::DEEP),
            pond: Some(T::WATER),
            pick: pick(&["Shellback Marsh", "Glimmer Ponds", "Reedwater"], &[1.0], "#4a9fb8", &["flippers"]),
            under: under("flooded", "Drowned Hollows", "#3d6f8a"),
            ..def(T::SWAMP, &[], &[D::REED], &[D::REED, D::TUFT], 0.03)
        },
    ),
    (
        "desert",
        BiomeDef {
            pick: pick(&["Sunspill Dunes", "Dry Crumb Flats", "Sunbaked Reach"], &[1.0, 2.0], "#d9b96a", &["bombBag", "glove"]),
            under: under("magma", "Ember Tunnels", "#b4543a"),
            ..def(T::SAND, &[D::ROCK, D::CACTUS], &[D::CACTUS, D::ROCK], &[], 0.035)
        },
    ),
    (
        "snow",
        BiomeDef {
            pick: pick(&["Frostpaw Ridge", "Cold Nap Tundra", "Shiver Shelf"], &[2.0, 3.0], "#cfe3ee", &["hookshot", "bow"]),
            under: under("crystal", "Glacier Vault", "#7a6fc0"),
            ..def(T::SNOW, &[D::PINE], &[D::PINE, D::ROCK], &[], 0.045)
        },
    ),
    (
        "badlands",
        BiomeDef {
            pick: pick(&["Echo Canyon", "Rustrock Gulch", "Cracked Mesa"], &[2.0], "#b8694a", &["hookshot", "bombBag", "bow"]),
            under: under("magma", "Cinder Warrens", "#b4543a"),
            ..def(T::DIRT, &[D::ROCK], &[D::DEADTREE, D::ROCK], &[D::TUFT], 0.045)
        },
    ),
    (
        "beach",
        BiomeDef {
            rim_ground: Some(T::DEEP),
            pick: pick(&["Saltwhisker Shore", "Seashell Strand", "Driftwood Cove"], &[1.0], "#e6d59a", &["flippers", "glove"]),
            under: under("flooded", "Tidal Grotto", "#3d6f8a"),
            ..def(T::SAND, &[], &[D::PALM, D::ROCK], &[D::TUFT], 0.03)
        },
    ),
    // the underworld
    ("cavern", BiomeDef { rim_ground: Some(T::CAVEWALL), lava_share: Some(0.012), ..def(T::CAVE, &[], &[D::STALAG], &[D::MUSHROOM], 0.04) }),
    ("flooded", BiomeDef { rim_ground: Some(T::CAVEWALL), pond: Some(T::WATER), ..def(T::CAVE, &[], &[D::STALAG], &[D::MUSHROOM], 0.02) }),
    ("crystal", BiomeDef { rim_ground: Some(T::CAVEWALL), lava_share: Some(0.006), ..def(T::CAVE, &[], &[D::CRYSTAL, D::STALAG], &[], 0.05) }),
    (
        "magma",
        BiomeDef { rim_ground: Some(T::CAVEWALL), pond: Some(T::LAVA), lava_share: Some(0.07), molten: true, ..def(T::CAVE, &[], &[D::STALAG], &[], 0.02) },
    ),
    // built places: a castle stands on the screen grid inside straight stone walls; a town is a meadow with streets
    (
        "castle",
        BiomeDef {
            rim_ground: Some(T::WALL),
            rim_rise: Some(2.0),
            under: under("cavern", "Castle Catacombs", "#6b5a48"),
            ..def(T::STONE, &[], &[D::PILLAR], &[D::TUFT], 0.01)
        },
    ),
    ("town", BiomeDef { under: under("cavern", "Town Cellars", "#6b5a48"), ..def(T::GRASS, &[D::TREE], &[D::TREE], &[D::FLOWER, D::FLOWER, D::TUFT], 0.012) }),
    ("sky", BiomeDef { rim_ground: Some(T::VOID), ..def(T::CLOUD, &[], &[D::PILLAR], &[], 0.015) }),
];

/// The look of every biome, by id.
pub static STYLES: &[(&str, BiomeStyle)] = BIOME_DEFS;

/// The registry entry of biome id.
pub fn biome(id: &str) -> Option<&'static BiomeDef> {
    BIOME_DEFS.iter().find(|(k, _)| *k == id).map(|(_, b)| b)
}

/// `STYLES[id]`: the look of biome id.
pub fn style(id: &str) -> Option<&'static BiomeStyle> {
    biome(id)
}

/// The overworld biomes a world's regions are drawn from, in their order (the first is the start's).
pub static BIOMES: LazyLock<Vec<Biome>> = LazyLock::new(|| {
    BIOME_DEFS
        .iter()
        .filter_map(|(id, b)| b.pick.map(|p| Biome { id, name: p.name, elev: p.elev, color: p.color, likes: p.likes }))
        .collect()
});

/// What lies beneath a region of each overworld biome (in the TS's key order).
pub static UNDER_BIOMES: LazyLock<Vec<(&'static str, UnderBiome)>> =
    LazyLock::new(|| BIOME_DEFS.iter().filter_map(|(id, b)| b.under.map(|u| (*id, u))).collect());

/// `UNDER_BIOMES[id]`
pub fn under_biome(id: &str) -> Option<&'static UnderBiome> {
    UNDER_BIOMES.iter().find(|(k, _)| *k == id).map(|(_, u)| u)
}

/// Islands are regions too; they take a look from this list and a name of their own.
pub const ISLAND_BIOMES: &[&str] = &["beach", "beach", "forest", "plains", "desert"];
