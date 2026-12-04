//! Port of `demo/src/content/biomes.ts`.
//!
//! THE BIOME REGISTRY. One entry per biome: its look (ground, rim, scenery and densities, ponds), and
//! for the biomes a world's regions are drawn from, their names, heights, map colour and the gates
//! that feel at home there, plus what lies beneath them in the underworld.

use crate::ids::{D, T};
use crate::items::ItemId;
use crate::naming::NameSet;
use canon::Canon;
pub use pcore::types::BiomeId;
use std::sync::LazyLock;

/// An overworld biome as the world plan chooses it (`BiomeDef.pick` is this without the id).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Biome {
    pub id: BiomeId,
    pub names: NameSet,
    pub elev: &'static [f64],
    pub color: &'static str,
    /** gate kinds that feel at home here get a bonus when choosing how to lock an edge */
    pub likes: &'static [ItemId],
}

/// `Omit<Biome, 'id'>`
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct BiomePick {
    pub elev: &'static [f64],
    pub color: &'static str,
    pub likes: &'static [ItemId],
}

/// The underworld region below a region of a biome.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct UnderBiome {
    pub id: BiomeId,
    /** named after what lies above: the caves below a forest are not the ones below a town */
    pub names: NameSet,
    pub color: &'static str,
}

/// Contiguous scenery with clearings and trails. Coverage is a threshold on smooth noise,
/// not a chance per tree: the trees inside a stand occupy adjacent tiles.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Canopy {
    pub props: &'static [u8],
    /// Fraction of the noise range covered at scenery = 1 (0 disables it).
    pub coverage: f64,
    /// Size in tiles of the masses and natural glades.
    pub scale: f64,
    /// Minimum open radius around objects and region anchors, in tiles.
    pub clearing_radius: f64,
    /// Minimum open radius beside reserved routes, in tiles.
    pub trail_radius: f64,
}

/// A biome: how a region of it is built (`BiomeStyle`: gen/stackBase.ts, gen/stackFeatures.ts),
/// and (`BiomeDef`) where it is drawn from and what lies below it.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct BiomeDef {
    /// Palettes, encounters, motifs and furnishings inherited by places in this region.
    pub interior: crate::interior_themes::InteriorTheme,
    pub ground: u8,
    /** what the solid rim of the region is made of */
    pub rim: &'static [u8],
    pub rim_ground: Option<u8>,
    /** how far the rim stands above the region's ground (built walls) */
    pub rim_rise: Option<f64>,
    pub solid: &'static [u8],
    pub soft: &'static [u8],
    pub density: f64,
    /// Replaces isolated solid scattering with stands; soft ground cover still uses `soft`.
    pub canopy: Option<Canopy>,
    pub pond: Option<u8>,
    /** what a region of this biome is called (the underworld's are in `under`, after what lies above) */
    pub names: Option<NameSet>,
    /** the forms of a dungeon's name in a region of this biome; its stem is the tool inside, or the region's */
    pub dungeons: &'static [&'static str],
    /** a world's regions are drawn from these (in this order) */
    pub pick: Option<BiomePick>,
    /** the underworld region below a region of this biome */
    pub under: Option<UnderBiome>,
    /** share of a region's tiles that turns to lava when the world has lava */
    pub lava_share: Option<f64>,
    /** its caves run with molten rock (where the world has lava) */
    #[canon(flag)]
    pub molten: bool,
    /** how gloomy its dungeons and caves are: how likely one of them is dark inside, and how much
     * of a dark dungeon is dark (0: never, a bright place; 1: as the "Dark passages" setting
     * says; more: darker) */
    pub gloom: f64,
}

/// TS `BiomeStyle`: the look part of a `BiomeDef` (the same entries: `STYLES` is `BIOME_DEFS`).
pub type BiomeStyle = BiomeDef;

/// What an entry leaves out: no rim ground or rise, no pond, not drawn for the overworld, nothing
/// below it, no lava. Every entry says its own ground, rim, solid, soft and density.
const BIOME: BiomeDef = BiomeDef {
    interior: crate::interior_themes::MEADOW,
    ground: T::GRASS,
    rim: &[],
    rim_ground: None,
    rim_rise: None,
    solid: &[],
    soft: &[],
    density: 0.0,
    canopy: None,
    pond: None,
    names: None,
    dungeons: &["{} Temple", "{} Catacomb", "{} Hollow", "{} Halls"],
    pick: None,
    under: None,
    lava_share: None,
    molten: false,
    gloom: 0.0,
};

use crate::items::ItemId::{BombBag, Bow, Flippers, Glove, Hookshot, Lantern, Sword};
use BiomeId::{Cavern, Crystal, Flooded, Magma};

/// Every biome by id, in the TS's key order (which is [`BiomeId`]'s: checked by a test).
pub static BIOME_DEFS: &[(BiomeId, BiomeDef)] = &[
    (
        BiomeId::Plains,
        BiomeDef {
            interior: crate::interior_themes::MEADOW,
            names: Some(NameSet { stems: &["Pusheen", "Whisker", "Sunny", "Buttercup", "Clover", "Dandelion", "Tabby", "Purrwind", "Daisy", "Honeypaw", "Butterfly", "Snoozy", "Breezy", "Mewdow"], forms: &["{} Meadow", "{} Fields", "{} Commons", "{} Downs", "{} Green", "{} Pastures", "{} Lea"], whole: &["Pusheen Meadow"] }),
            dungeons: &["{} Temple", "{} Barrow", "{} Old Mill", "{} Sun Shrine"],
            ground: T::GRASS,
            rim: &[D::TREE],
            solid: &[D::TREE, D::ROCK],
            soft: &[D::TUFT, D::FLOWER, D::FLOWER],
            density: 0.025,
            pick: Some(BiomePick { elev: &[1.0], color: "#7fc866", likes: &[Sword] }),
            under: Some(UnderBiome { id: Cavern, names: NameSet { stems: &["Molehill", "Wormwhisker", "Dustmouse", "Snufflenose", "Earthpaw", "Pebblepaw", "Gopher"], forms: &["{} Network", "{} Tunnels", "{} Warren", "{} Burrows"], whole: &["Burrow Network"] }, color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Forest,
        BiomeDef {
            interior: crate::interior_themes::WOODLAND,
            names: Some(NameSet { stems: &["Mossback", "Gnawwood", "Tangle", "Acorn", "Owlhoot", "Pinecone", "Fernpaw", "Hushwhisker", "Bramble", "Snuffle", "Toadstool", "Nutmeg", "Shadowtail", "Barkscratch"], forms: &["{} Woods", "{} Thicket", "{} Grove", "{} Forest", "{} Wildwood", "{} Copse"], whole: &["Mossback Woods"] }),
            dungeons: &["{} Temple", "{} Tree Hollow", "{} Root Shrine", "{} Treehouse"],
            ground: T::GRASS,
            rim: &[D::TREE, D::PINE],
            solid: &[D::TREE, D::PINE],
            soft: &[D::TUFT, D::MUSHROOM],
            density: 0.08,
            canopy: Some(Canopy { props: &[D::TREE, D::TREE, D::TREE, D::PINE], coverage: 0.96, scale: 9.0, clearing_radius: 1.5, trail_radius: 0.75 }),
            pick: Some(BiomePick { elev: &[1.0, 2.0], color: "#3f8f52", likes: &[Sword, Lantern] }),
            under: Some(UnderBiome { id: Cavern, names: NameSet { stems: &["Taproot", "Toadstool", "Woodlouse", "Mossy", "Rootknot", "Mushroom", "Beetle"], forms: &["{} Cellars", "{} Hollows", "{} Tunnels", "{} Caves"], whole: &["Root Cellars"] }, color: "#6b5a48" }),
            gloom: 0.8,
            ..BIOME
        },
    ),
    (
        BiomeId::Mountain,
        BiomeDef {
            interior: crate::interior_themes::HIGHLAND,
            names: Some(NameSet { stems: &["Stonepaw", "Knoblin", "Grumble", "Hissback", "Boulder", "Clawtop", "Granite", "Craggy", "Highwhisker", "Scramble", "Thunderpaw", "Flint", "Pebbletoe", "Gruff"], forms: &["{} Crags", "{} Heights", "{} Peaks", "{} Tor", "{} Ridge", "{} Bluffs", "{} Fells"], whole: &["Knoblin Heights"] }),
            dungeons: &["{} Spire", "{} Halls", "{} Peak Temple", "{} Mine"],
            ground: T::STONE,
            rim: &[D::ROCK],
            solid: &[D::ROCK],
            soft: &[D::TUFT],
            density: 0.05,
            pick: Some(BiomePick { elev: &[3.0, 4.0, 5.0, 6.0, 7.0], color: "#9a8f86", likes: &[Glove, BombBag, Hookshot] }),
            under: Some(UnderBiome { id: Crystal, names: NameSet { stems: &["Crystal", "Glitter", "Geode", "Amethyst", "Sparkle", "Prism", "Quartz", "Gemstone"], forms: &["{} Deeps", "{} Caverns", "{} Halls", "{} Vault"], whole: &[] }, color: "#7a6fc0" }),
            gloom: 1.2,
            ..BIOME
        },
    ),
    (
        BiomeId::Lake,
        BiomeDef {
            interior: crate::interior_themes::WETLAND,
            names: Some(NameSet { stems: &["Shellback", "Glimmer", "Reedy", "Froggy", "Lilypad", "Puddle", "Soggy", "Croak", "Dewpaw", "Mudpaw", "Cattail", "Drizzle", "Newt", "Squelch"], forms: &["{} Marsh", "{} Ponds", "{} Fen", "{} Bog", "{} Mire", "{} Wetlands"], whole: &["Reedwater"] }),
            dungeons: &["{} Water Shrine", "{} Sunken Temple", "{} Stilt Hall", "{} Bog Temple"],
            ground: T::SWAMP,
            rim: &[],
            rim_ground: Some(T::DEEP),
            solid: &[D::REED],
            soft: &[D::REED, D::TUFT],
            density: 0.03,
            pond: Some(T::WATER),
            pick: Some(BiomePick { elev: &[1.0], color: "#4a9fb8", likes: &[Flippers] }),
            under: Some(UnderBiome { id: Flooded, names: NameSet { stems: &["Drowned", "Dripping", "Soggy", "Puddlepaw", "Sunken", "Wetwhisker", "Mossdrip"], forms: &["{} Hollows", "{} Grotto", "{} Pools", "{} Sumps"], whole: &[] }, color: "#3d6f8a" }),
            gloom: 0.8,
            ..BIOME
        },
    ),
    (
        BiomeId::Desert,
        BiomeDef {
            interior: crate::interior_themes::ARID,
            names: Some(NameSet { stems: &["Sunspill", "Crumb", "Sunbaked", "Sandybottom", "Dusty", "Scorchpaw", "Tumbleweed", "Mirage", "Cactus", "Sizzle", "Saffron", "Kibble", "Warmbelly", "Sandcastle"], forms: &["{} Dunes", "{} Flats", "{} Reach", "{} Sands", "{} Barrens", "{} Wastes"], whole: &["Dry Crumb Flats"] }),
            dungeons: &["{} Tomb", "{} Sand Temple", "{} Pyramid", "{} Oasis Shrine"],
            ground: T::SAND,
            rim: &[D::ROCK, D::CACTUS],
            solid: &[D::CACTUS, D::ROCK],
            soft: &[],
            density: 0.035,
            pick: Some(BiomePick { elev: &[1.0, 2.0], color: "#d9b96a", likes: &[BombBag, Glove] }),
            under: Some(UnderBiome { id: Magma, names: NameSet { stems: &["Ember", "Smoulder", "Hotpaw", "Ashen", "Glowcoal", "Toasty", "Kindle"], forms: &["{} Tunnels", "{} Warrens", "{} Vents", "{} Furnace"], whole: &[] }, color: "#b4543a" }),
            gloom: 1.2,
            ..BIOME
        },
    ),
    (
        BiomeId::Snow,
        BiomeDef {
            interior: crate::interior_themes::FROST,
            names: Some(NameSet { stems: &["Frostpaw", "Cold Nap", "Shiver", "Snowball", "Icicle", "Chilly", "Mittenfrost", "Sleet", "Whitewhisker", "Frosty", "Snowpounce", "Hailstone", "Brrrr", "Fluffcoat"], forms: &["{} Ridge", "{} Tundra", "{} Shelf", "{} Snowfields", "{} Drifts", "{} Glacier"], whole: &["Cold Nap Tundra"] }),
            dungeons: &["{} Ice Palace", "{} Frost Halls", "{} Igloo", "{} Snow Temple"],
            ground: T::SNOW,
            rim: &[D::PINE],
            solid: &[D::PINE, D::ROCK],
            soft: &[],
            density: 0.045,
            canopy: Some(Canopy { props: &[D::PINE], coverage: 0.40, scale: 7.0, clearing_radius: 3.0, trail_radius: 1.0 }),
            pick: Some(BiomePick { elev: &[2.0, 3.0, 4.0, 5.0, 6.0], color: "#cfe3ee", likes: &[Hookshot, Bow] }),
            under: Some(UnderBiome { id: Crystal, names: NameSet { stems: &["Glacier", "Frostbite", "Rime", "Hoarfrost", "Shiverstone", "Snowglobe", "Icecap"], forms: &["{} Vault", "{} Caverns", "{} Halls", "{} Deeps"], whole: &[] }, color: "#7a6fc0" }),
            gloom: 0.5,
            ..BIOME
        },
    ),
    (
        BiomeId::Badlands,
        BiomeDef {
            interior: crate::interior_themes::EMBER,
            names: Some(NameSet { stems: &["Echo", "Rustrock", "Cracked", "Hiss", "Dry Bone", "Rattle", "Redclaw", "Scratch", "Clatter", "Brittle", "Grit", "Sunscorch", "Coyote", "Tumblerock"], forms: &["{} Canyon", "{} Gulch", "{} Mesa", "{} Buttes", "{} Badlands", "{} Gorge"], whole: &["Echo Canyon"] }),
            dungeons: &["{} Fort", "{} Bone Pit", "{} Cliff Temple", "{} Hideout"],
            ground: T::DIRT,
            rim: &[D::ROCK],
            solid: &[D::DEADTREE, D::ROCK],
            soft: &[D::TUFT],
            density: 0.045,
            pick: Some(BiomePick { elev: &[2.0, 3.0, 4.0], color: "#b8694a", likes: &[Hookshot, BombBag, Bow] }),
            under: Some(UnderBiome { id: Magma, names: NameSet { stems: &["Cinder", "Brimstone", "Scorch", "Sulphur", "Charpaw", "Firetail", "Blaze"], forms: &["{} Warrens", "{} Pits", "{} Tunnels", "{} Vents"], whole: &[] }, color: "#b4543a" }),
            gloom: 1.0,
            ..BIOME
        },
    ),
    (
        BiomeId::Beach,
        BiomeDef {
            interior: crate::interior_themes::COAST,
            names: Some(NameSet { stems: &["Saltwhisker", "Seashell", "Driftwood", "Sandpaw", "Crabclaw", "Tidepool", "Pebble", "Seafoam", "Sunnyside", "Barnacle", "Gull", "Clamshell", "Sandflea", "Starfish"], forms: &["{} Shore", "{} Strand", "{} Cove", "{} Beach", "{} Bay", "{} Sands"], whole: &["Driftwood Cove"] }),
            dungeons: &["{} Tide Temple", "{} Lighthouse", "{} Shell Shrine", "{} Wreck"],
            ground: T::SAND,
            rim: &[],
            rim_ground: Some(T::DEEP),
            solid: &[D::PALM, D::ROCK],
            soft: &[D::TUFT],
            density: 0.03,
            pick: Some(BiomePick { elev: &[1.0], color: "#e6d59a", likes: &[Flippers, Glove] }),
            under: Some(UnderBiome { id: Flooded, names: NameSet { stems: &["Tidal", "Brine", "Kelp", "Pearl", "Saltdrip", "Clam", "Urchin"], forms: &["{} Grotto", "{} Caves", "{} Pools", "{} Hollows"], whole: &[] }, color: "#3d6f8a" }),
            ..BIOME
        },
    ),
    // the underworld
    (
        BiomeId::Cavern,
        BiomeDef {
            interior: crate::interior_themes::CAVERN, dungeons: &["{} Catacomb", "{} Burrow Temple", "{} Deep Halls", "{} Old Mine"], ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::STALAG], soft: &[D::MUSHROOM], density: 0.04, lava_share: Some(0.012), gloom: 2.5, ..BIOME },
    ),
    (
        BiomeId::Flooded,
        BiomeDef {
            interior: crate::interior_themes::WETLAND, dungeons: &["{} Sunken Halls", "{} Drowned Temple", "{} Water Vault", "{} Echo Shrine"], ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::STALAG], soft: &[D::MUSHROOM], density: 0.02, pond: Some(T::WATER), gloom: 2.0, ..BIOME },
    ),
    (
        BiomeId::Crystal,
        BiomeDef {
            interior: crate::interior_themes::GEM, dungeons: &["{} Crystal Halls", "{} Geode Temple", "{} Glimmer Vault", "{} Prism Shrine"], ground: T::CAVE, rim: &[], rim_ground: Some(T::CAVEWALL), solid: &[D::CRYSTAL, D::STALAG], soft: &[], density: 0.05, lava_share: Some(0.006), gloom: 0.6, ..BIOME },
    ),
    (
        BiomeId::Magma,
        BiomeDef {
            interior: crate::interior_themes::EMBER,
            dungeons: &["{} Forge", "{} Ember Temple", "{} Lava Halls", "{} Furnace"],
            ground: T::CAVE,
            rim: &[],
            rim_ground: Some(T::CAVEWALL),
            solid: &[D::STALAG],
            soft: &[],
            density: 0.02,
            pond: Some(T::LAVA),
            lava_share: Some(0.07),
            molten: true,
            gloom: 0.3,
            ..BIOME
        },
    ),
    // built places: a castle stands on the screen grid inside straight stone walls; a town is a meadow with streets
    (
        BiomeId::Castle,
        BiomeDef {
            interior: crate::interior_themes::CIVIC,
            names: Some(NameSet { stems: &["Grumblepaw", "Hiss", "Clawstone", "Fluffington", "Scratchmore", "Bristleback", "Snarlwick", "Pounceguard", "Velvetpaw", "Tallwhisker", "Hairball", "Growlmoor"], forms: &["Castle {}", "Fort {}", "{} Keep", "{} Castle", "{} Citadel"], whole: &["The Scratching Post", "Castle Grumblepaw"] }),
            ground: T::STONE,
            rim: &[],
            rim_ground: Some(T::WALL),
            rim_rise: Some(1.0),
            solid: &[D::PILLAR],
            soft: &[D::TUFT],
            density: 0.01,
            under: Some(UnderBiome { id: Cavern, names: NameSet { stems: &["Royal", "Old Crown", "Throne", "Knightly", "Banner", "Dungeon"], forms: &["{} Catacombs", "{} Cellars", "{} Vaults", "{} Crypts"], whole: &["Castle Catacombs"] }, color: "#6b5a48" }),
            gloom: 1.5,
            ..BIOME
        },
    ),
    (
        BiomeId::Town,
        BiomeDef {
            interior: crate::interior_themes::CIVIC,
            names: Some(NameSet { stems: &["Mew", "Purrl", "Whisker", "Kibble", "Mitten", "Tabby", "Tuna", "Yarn", "Catmint", "Paw", "Snooze", "Biscuit"], forms: &["{}ton", "{}ington", "{}by", "{} Cross", "{}ford", "{}wick", "{}bury"], whole: &["Nappington", "Purrlington", "Mewton"] }),
            ground: T::GRASS,
            rim: &[D::TREE],
            solid: &[D::TREE],
            soft: &[D::FLOWER, D::FLOWER, D::TUFT],
            density: 0.012,
            under: Some(UnderBiome { id: Cavern, names: NameSet { stems: &["Cheese", "Jam", "Pantry", "Larder", "Pickle", "Teapot"], forms: &["{} Cellars", "{} Tunnels", "{} Vaults", "{} Storerooms"], whole: &["Town Cellars"] }, color: "#6b5a48" }),
            ..BIOME
        },
    ),
    (
        BiomeId::Sky,
        BiomeDef {
            interior: crate::interior_themes::CLOUD,
            ground: T::CLOUD,
            rim: &[],
            rim_ground: Some(T::MIST),
            solid: &[D::PILLAR],
            soft: &[],
            density: 0.015,
            names: Some(NameSet { stems: &["Cloudnap", "Highpurr", "Fluffcloud", "Puffpaw", "Mistwhisker", "Dandelion", "Featherfall", "Snoozebeam", "Moonbeam", "Starnap", "Skypurr", "Downy", "Cottonball", "Drifting"], forms: &["{} Isle", "{} Terrace", "{} Heights", "{} Drift", "{} Shelf", "{} Gardens"], whole: &[] }),
            dungeons: &["{} Cloud Palace", "{} Sky Temple", "{} Wind Tower", "{} Rainbow Halls"],
            ..BIOME
        },
    ),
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
        .filter_map(|&(id, b)| b.pick.map(|p| Biome { id, names: b.names.expect("a biome regions are drawn from has names"), elev: p.elev, color: p.color, likes: p.likes }))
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
    fn canopies_are_valid_solid_art_and_spacing() {
        let mut count = 0;
        for (_, biome) in BIOME_DEFS {
            if let Some(c) = biome.canopy {
                count += 1;
                assert!((0.0..=1.0).contains(&c.coverage));
                assert!(c.scale > 0.0 && c.clearing_radius >= c.trail_radius && c.trail_radius > 0.0);
                assert!(!c.props.is_empty());
                assert!(c.props.iter().all(|&id| crate::prop(id).is_some_and(|p| p.solid && p.model.is_some())));
            }
        }
        assert!(count >= 2, "canopy is shared biome data");
    }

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
