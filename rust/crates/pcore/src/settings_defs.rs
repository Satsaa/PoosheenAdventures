//! The setting tables of `demo/src/core/settings.ts` (`SETTING_DEFS`, `ITEM_SETTING_DEFS` (from the
//! item registry, `crate::items`),
//! `ORDER_OPTIONS`, `HOME_OPTIONS`), in the same order and with the same text.

use crate::settings::{Basis, Density, ItemHome, ItemOrder, SettingDef, SettingKey, SettingType, SettingValue};

fn num(key: SettingKey, group: &'static str, label: &'static str, ty: SettingType, min: f64, max: f64, step: f64, def: f64, help: &'static str, keywords: &'static str) -> SettingDef {
    SettingDef { key, group, label, ty, min: Some(min), max: Some(max), step: Some(step), default: SettingValue::Num(def), help, keywords, density: None, limit: None }
}
fn flag(key: SettingKey, group: &'static str, label: &'static str, def: bool, help: &'static str, keywords: &'static str) -> SettingDef {
    SettingDef { key, group, label, ty: SettingType::Bool, min: None, max: None, step: None, default: SettingValue::Bool(def), help, keywords, density: None, limit: None }
}

/// The standard map's own land and layers, in screens: what the coverage and cave densities are 1 on.
const STANDARD_CAVES: f64 = 53.0;

impl SettingDef {
    /// A density: at 1 the world holds `standard` `things` for every `per` of `basis`. A saved
    /// record may hold up to `limit` (a count from an older record on a small map is a high density).
    fn per(mut self, basis: Basis, standard: f64, per: f64, things: &'static str, limit: f64) -> Self {
        self.density = Some(Density { basis, standard, per, things });
        self.limit = Some(limit);
        self
    }
}

/// What a setting of an older record meant, for turning it into the density that replaced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Meaning {
    /// that many of the thing in the world, whatever the map's size (a switch: one or none)
    Count,
    /// that many on a standard map and proportionally more on a larger one, never fewer
    PerStandardMap,
    /// that many of what another density gives (the medallions of the dungeons)
    ShareOf(SettingKey),
    /// a second weight on the same thing, `standard` being no change
    Times { standard: f64 },
}

/// A count, switch or weight of older records, and the density or share that replaced it.
pub struct Legacy {
    pub old: &'static str,
    /// the old setting's own range
    pub range: (f64, f64),
    pub key: SettingKey,
    pub meaning: Meaning,
}

impl Legacy {
    /// Does the old value decide the setting, in a record that does (`named`) or does not name the
    /// new one? A count stands in only where the density is missing; a second weight always applies.
    pub fn applies(&self, named: bool) -> bool {
        !named || matches!(self.meaning, Meaning::Times { .. })
    }
}

/// Every setting that was a count. In dependency order: the caves' densities are per screen of
/// cave, which the coverage sets; the seal's share is of the dungeons.
pub const LEGACY: &[Legacy] = &[
    Legacy { old: "regions", range: (1.0, 96.0), key: SettingKey::RegionDensity, meaning: Meaning::PerStandardMap },
    Legacy { old: "ridges", range: (0.0, 4.0), key: SettingKey::RidgeDensity, meaning: Meaning::Count },
    Legacy { old: "rivers", range: (0.0, 12.0), key: SettingKey::RiverWeight, meaning: Meaning::Times { standard: 2.0 } },
    Legacy { old: "islands", range: (0.0, 10.0), key: SettingKey::IslandDensity, meaning: Meaning::Count },
    Legacy { old: "castle", range: (0.0, 1.0), key: SettingKey::CastleDensity, meaning: Meaning::Count },
    Legacy { old: "town", range: (0.0, 1.0), key: SettingKey::TownDensity, meaning: Meaning::Count },
    Legacy { old: "underworldSize", range: (1.0, 512.0), key: SettingKey::UnderworldCoverage, meaning: Meaning::Count },
    Legacy { old: "underworldRegions", range: (1.0, 16.0), key: SettingKey::CaveSystemDensity, meaning: Meaning::Count },
    Legacy { old: "caveRivers", range: (0.0, 6.0), key: SettingKey::CaveRiverDensity, meaning: Meaning::Count },
    Legacy { old: "skySize", range: (1.0, 512.0), key: SettingKey::SkyCoverage, meaning: Meaning::Count },
    Legacy { old: "dungeons", range: (0.0, 24.0), key: SettingKey::DungeonDensity, meaning: Meaning::Count },
    Legacy { old: "sealMedallions", range: (0.0, 24.0), key: SettingKey::SealShare, meaning: Meaning::ShareOf(SettingKey::DungeonDensity) },
];

/// `SETTING_DEFS` with the shipped defaults (see `settings::setting_defs` for the current ones).
pub(crate) fn setting_defs_shipped() -> Vec<SettingDef> {
    use SettingKey::*;
    use SettingType::{Float, Int};
    use Basis::{Caves, Land, Map};
    vec![
        num(WorldW, "World", "World width", Int, 3.0, 64.0, 1.0, 15.0, "Overworld width in screens. One screen is 12×10 tiles. Very large worlds take a second or two to generate.", "size map columns"),
        num(WorldH, "World", "World height", Int, 3.0, 48.0, 1.0, 14.0, "Overworld height in screens.", "size map rows"),
        num(TileWidth, "World", "Width in tiles", Int, 36., 768., 1., 176., "Playground widths are 104 (compact), 176 (standard) and 224 (large).", "size columns"),
        num(TileHeight, "World", "Height in tiles", Int, 30., 480., 1., 132., "Playground heights are 80 (compact), 132 (standard) and 168 (large).", "size rows"),
        num(Levels, "Terrain", "Height limit", Int, 1., 6., 1., 6., "Maximum number of elevation levels.", "depth cliff"),
        num(Relief, "Terrain", "Relief", Float, 0., 3., 0.01, 1., "Elevation variation multiplier. Varied is 1.", "flat rugged"),
        num(North, "Terrain", "Northward rise", Float, 0., 4., 0.05, 2.4, "Bias towards higher terrain in the north.", "slope"),
        num(Shelves, "Terrain", "Walkable shelf weight", Float, 0., 3., 0.05, 2., "Frequency of ledges with connected landings.", "terrace"),
        num(RidgeDensity, "Terrain", "Ridge density", Float, 0., 4., 0.05, 0., "How many mountain ridge chains cross the land: 1 gives about one on a standard map (176×132 tiles) and proportionally more on a larger one. Zero gives none.", "range mountain chain count").per(Map, 1., 1., "ridge chains", 256.),
        num(RidgeWidth, "Terrain", "Ridge width (%)", Float, 3., 40., 0.5, 15., "Percentage of the shorter map dimension.", "mountain"),
        num(Variation, "Terrain", "Contour variation", Float, 0., 0.3, 0.01, 0.1, "How much large-scale cliff contours vary.", "warp"),
        num(Detail, "Terrain", "Small feature weight", Float, 0., 4., 0.05, 2., "Local rise and hollow density within larger landforms.", "relief"),
        flag(CliffJogs, "Terrain", "Cliff spurs and recesses", true, "Add short turns along cliff runs.", "jog"),
        flag(LocalTerraces, "Terrain", "Local terraces", true, "Place ledges locally along cliffs. Switch off for broad flanks.", "shelf"),
        flag(CliffClusters, "Terrain", "Cliff clusters", true, "Attach small landforms to cliffs. Switch off to scatter them.", "chambers"),
        num(RiverWeight, "Rivers", "River density", Float, 0., 4., 0.05, 1., "How readily water gathers into rivers: higher values let smaller catchments form streams, so there are more rivers per screen whatever the map's size. Zero disables river channels; lakes and oceans still follow the terrain.", "water flow stream waterfall count"),
        num(SeaWeight, "Ocean", "Ocean extent", Float, 0., 3., 0.05, 1., "Extent of ocean across low ground connected to a map edge.", "coast water"),
        num(RegionDensity, "World", "Region density", Float, 0.0, 4.0, 0.05, 1.0, "How finely the land is cut into regions across connected floors, cliffs and coastlines: 1 gives about 18 on a standard map (176×132 tiles), and a map of any other size gets as many per screen. Each island has at least one region.", "biomes areas count regions").per(Map, 18., 1., "regions", 64.),
        num(BeachFrequency, "World", "Beach frequency", Float, 0.0, 4.0, 0.25, 2.0, "Relative likelihood of beaches on suitable coastal terrain. Zero disables them.", "beach coast biome"),
        num(MarshFrequency, "World", "Marsh frequency", Float, 0.0, 4.0, 0.25, 0.5, "Relative likelihood of marshes on suitable freshwater lowlands. Zero disables them.", "marsh wetland biome"),
        num(BorderWobble, "World", "Border wobble", Float, 0.0, 8.0, 0.5, 4.5, "How far region borders stray from the screen grid, in tiles. 0 gives straight, blocky borders. A screen is 12×10 tiles, so more than 8 would tear small regions apart.", "warp noise organic shape"),
        num(LandCoverage, "World", "Land coverage", Float, 0.3, 1.0, 0.02, 0.8, "Bias toward exposed land. Raising this setting lifts the bed before coastlines and drainage are calculated.", "shape island coast outline rectangle ocean"),
        flag(CoastFromSeed, "World", "Coast from the seed", true, "Let natural elevations determine which edges reach the ocean. Switch off to set the landlocked probability for each edge.", "island islandiness landlocked ocean edge"),
        num(Landlocked, "World", "Landlocked", Float, 0.0, 1.0, 0.05, 0.5, "Used when the coast does not come from the seed. Each side of the map is sea with probability 1 minus this: 0 is always a full island, 1 is fully landlocked with no ocean at all.", "island islandiness coast ocean edge"),
        flag(Cliffs, "World", "High relief", true, "Use the full range of upland elevations. Switch off for gentler hills. Both settings generate terrain before regions and water.", "elevation layers cliffs flat"),
        num(Scenery, "World", "Scenery density", Float, 0.0, 5.0, 0.25, 1.0, "Multiplier for trees, rocks and ponds inside regions, including woodland canopy coverage. Also scales interior furniture and theme clutter; doorways and connecting paths stay open.", "trees rocks decoration props"),
        num(RiverWidth, "Rivers", "River width", Int, 1.0, 3.0, 1.0, 1.0, "Scales channel width. The actual width also depends on discharge and the height of the banks.", "water wide"),
        num(RiverCaves, "Caves", "River caves", Float, 0.0, 1.0, 0.05, 0.4, "Chance that a cave has a river running through it, with its treasure on the far bank. Needs the Swim Gear in the world.", "cave water place interior"),
        num(Tunnels, "Caves", "Tunnels", Float, 0.0, 1.0, 0.05, 0.3, "Chance that the way between two regions is a cave with a mouth on either side instead of a gap in the border. The gate then stands inside the cave. Shortcuts can be tunnels too.", "cave multi entrance passage two exits"),
        flag(CaveHeights, "Caves", "Cave heights", true, "Caves have floors at different heights: underworld regions sit on different levels with stairs and drops between them, tunnels climb from one mouth to the other, and cave rooms get raised ledges.", "elevation cliffs ledge stairs underworld"),
        num(CaveRiverDensity, "Caves", "Underworld river density", Float, 0.0, 4.0, 0.05, 1.0, "How many rivers run through the underworld: 1 gives about one for every 53 screens of cave (the standard map's underworld). They follow the same rules as rivers above ground: bridges at borders, the Swim Gear to enter, waterfalls where the cave floor drops.", "water stream cave underground count").per(Caves, 1., STANDARD_CAVES, "underworld rivers", 512.),
        num(Lava, "Caves", "Lava", Float, 0.0, 3.0, 0.1, 1.0, "How much lava the underworld holds: pools of every shape in the magma caves and a few in ordinary ones, lava instead of water in the pools and pits of places entered from magma caves, and an underworld river that rises there runs molten. Lava can never be crossed and never cuts a cave in two.", "magma molten fire underworld pool"),
        num(OceanSize, "Ocean", "Sea width", Int, 0.0, 16.0, 1.0, 4.0, "Adjusts how far the continental shelf drops near the map edges. A wider sea covers more of the shore.", "ocean amount water margin size"),
        num(IslandDensity, "Ocean", "Island density", Float, 0.0, 4.0, 0.05, 1.0, "How many islands out at sea are regions in their own right, with places and gates of their own: 1 gives about two on a standard map (176×132 tiles) and proportionally more on a larger one. They can only be reached over the water, which makes the Boat (or a ferry) part of the progression. Needs a sea wide enough to hold them.", "archipelago isle boat count").per(Map, 2., 1., "island regions", 256.),
        num(IslandSize, "Ocean", "Island size", Int, 2.0, 8.0, 1.0, 3.0, "Typical size of an island region, in screens.", "archipelago isle"),
        num(Docks, "Ocean", "Docks", Float, 0.0, 1.0, 0.05, 0.7, "Chance that a region on the coast gets a dock. With the Boat, every dock on the same sea is connected.", "boat pier harbour sailing port"),
        num(Ferries, "Ocean", "Ferrymen", Float, 0.0, 1.0, 0.05, 0.5, "Chance that a dock has a ferryman, who sails you to any other ferry dock on that sea for a fare, no Boat needed.", "boat merchant travel passage npc"),
        num(FerryFare, "Ocean", "Ferry fare", Int, 0.0, 999.0, 1.0, 30.0, "Rupees per crossing.", "boat price cost rupees"),
        num(Outcrops, "Ocean", "Outcrops", Int, 0.0, 16.0, 1.0, 5.0, "Reefs, sandbars and cays scattered over the open sea, per 50 screens of water. Each is grown tile by tile, so no two have the same outline. On a sea that can be sailed, some hold a chest or pots.", "islet rock sandbar treasure secret boat"),
        num(CastleDensity, "Places", "Castle density", Float, 0.0, 4.0, 0.05, 1.0, "How many castles stand in the world: 1 gives one on a standard map (176×132 tiles), so a larger map has several and a smaller one has one only now and then. A castle needs a naturally level site with room for its yard, walls, guards and keep; where the land offers no more sites there are fewer. Zero gives none.", "fortress walls blocky keep region count").per(Map, 1., 1., "castles", 256.),
        num(TownDensity, "Places", "Town density", Float, 0.0, 4.0, 0.05, 1.0, "How many regions are towns, with houses in rows along streets, a square, townsfolk and a few houses you can enter: 1 gives one on a standard map (176×132 tiles), so a larger map has several and a smaller one has one only now and then. The first is near the start; the others lie far from it and from each other. Zero gives none.", "village city houses streets region count").per(Map, 1., 1., "towns", 256.),
        num(TownHouses, "Places", "Houses per town", Int, 0.0, 24.0, 1.0, 9.0, "How many houses each town has. Built only where they fit.", "village city buildings"),
        flag(Underworld, "Layers", "Underworld", true, "A cave layer under the overworld, reached by stairs. Its caves take their theme from the land above.", "caves subworld below"),
        num(UnderworldCoverage, "Layers", "Underworld coverage", Float, 0.0, 1.0, 0.005, 0.315, "How much of the overworld's land has caves beneath it, as a share: 0.315 is 53 screens of cave under a standard map (176×132 tiles), and the same share of a map of any other size.", "caves size extent").per(Land, 1., 1., "screens of cave", 1.),
        num(CaveSystemDensity, "Layers", "Cave system density", Float, 0.0, 4.0, 0.05, 1.0, "How many separate cave systems the underworld is cut into at most: 1 allows about ten for every 53 screens of cave (the standard map's underworld). A cave system keeps at least three screens.", "caves regions count").per(Caves, 10., STANDARD_CAVES, "cave systems at most", 1024.),
        flag(Sky, "Layers", "Sky", true, "Cloud islands above the overworld, reached by a beanstalk.", "clouds islands subworld above"),
        num(SkyCoverage, "Layers", "Sky coverage", Float, 0.0, 1.0, 0.005, 0.525, "How much of the overworld's land has cloud above it, as a share: 0.525 is 88 screens of cloud over a standard map (176×132 tiles), and the same share of a map of any other size. There is a cloud island for every sixteen screens or so.", "clouds islands size extent").per(Land, 1., 1., "screens of cloud", 1.),
        num(DungeonDensity, "Progression", "Dungeon density", Float, 0.0, 4.0, 0.05, 1.0, "How many dungeons the world has: 1 gives ten on a standard map (176×132 tiles), and a map of any other size gets as many per screen. Each dungeon holds a medallion, its keys and the treasure of its dead ends, and a tool for as long as tools are left; the dungeons beyond the last tool have a medallion and treasure only. With no dungeon, the sanctum has no seal.", "temples castles count").per(Map, 10., 1., "dungeons", 256.),
        num(SealShare, "Progression", "Medallions for the seal", Float, 0.0, 1.0, 0.05, 1.0, "The share of the world's medallions that opens the final sanctum: 1 asks for every dungeon's, 0.5 for half of them, 0 for none.", "goal ending requirement fraction"),
        num(LockDensity, "Progression", "Lock density", Float, 0.0, 1.0, 0.05, 0.75, "Chance that a filler border between regions is gated. Borders on the critical path are always gated.", "gates free open"),
        num(Linearity, "Progression", "Linearity", Float, 0.0, 5.0, 0.1, 0.7, "Higher values attach new regions to the newest ones (one long chain). Lower values branch out from the start.", "depth bias chain bushy tree"),
        num(Secrets, "Progression", "Secrets", Float, 0.0, 1.0, 0.05, 0.75, "Chance per region of an optional heart piece hidden behind a tool from anywhere in the progression.", "optional hidden hearts backtracking"),
        flag(EveryToolUsed, "Progression", "Every tool opens something", true, "A tool that no gate asks for gets its own secret alcove.", "dead items unused"),
        num(DungeonRooms, "Dungeons", "Dungeon rooms", Int, 2.0, 64.0, 1.0, 26.0, "Typical number of rooms a dungeon's grid grows, before empty dead ends are pruned (see Rooms kept); each dungeon varies by one. The room grid grows to fit.", "size chambers"),
        num(SmallKeys, "Dungeons", "Small keys", Int, 0.0, 12.0, 1.0, 5.0, "Upper limit of locked doors per dungeon. Doors always chain, so no order of opening can waste a key.", "locked doors"),
        num(DungeonFloors, "Dungeons", "Dungeon floors", Int, 1.0, 5.0, 1.0, 2.0, "Upper limit of floors per dungeon. Floors lie exactly above one another and are joined by stairs; a dungeon either climbs (2F, 3F) or digs down (B1, B2).", "layers levels storeys basement tower stairs"),
        num(DungeonLoops, "Dungeons", "Dungeon loops", Float, 0.0, 1.0, 0.05, 0.5, "Chance that two neighbouring rooms on the same side of every locked door get an extra doorway.", "cycles shortcuts"),
        num(DungeonKeep, "Dungeons", "Rooms kept", Float, 0.0, 1.0, 0.05, 0.6, "Least share of a dungeon's grown rooms that stays built. An empty dead-end room behind an open door is pruned (the room is not built) unless that would leave fewer rooms than this.", "prune dead ends size corridor"),
        num(DungeonRupeeRooms, "Dungeons", "Rupee rooms", Float, 0.0, 1.0, 0.05, 0.35, "Share of the empty dead-end rooms behind an open door that keep rupee pots instead of being pruned. Dead ends behind a locked door, a tool gate or a cleared-room seal always hold treasure.", "prune dead ends pots treasure"),
        num(DarkPassages, "Dungeons", "Dark passages", Float, 0.0, 1.0, 0.05, 0.3, "Chance that a dungeon of ordinary gloom has a dark wing: a stretch of pitch-dark rooms, reached once the light is owned. Each biome scales it by its gloom (none in bright meadows and on beaches, most in deep caverns and catacombs), and a gloomier dungeon has a bigger wing. Without the light the player turns back at its mouth; with it the rooms are lit like any other.", "lantern darkness light unlit rooms"),
        num(Shortcuts, "Loops", "Shortcuts and ledges", Float, 0.0, 1.0, 0.05, 0.75, "Chance that two touching regions the tree did not connect get a gated shortcut, or a one-way ledge if heights differ.", "cycles loops"),
        flag(Ledges, "Loops", "One-way ledges", true, "Allow drops from high ground. Each one is checked so it can never trap the player.", "softlock drops jump"),
        num(ExtraStairs, "Loops", "Extra stairs", Float, 0.0, 1.0, 0.05, 0.85, "Chance that each further cave system or cloud island also connects straight to the land above or below it.", "underworld sky shortcuts"),
        flag(FavorQuest, "Quests & NPCs", "Guard favor quest", true, "A required side quest: fetch an item, earn a flag, and a guard opens a border.", "npc flag fetch"),
        flag(TradeQuest, "Quests & NPCs", "Trade chain", true, "Three NPCs trade up to the Big Wallet. When off, the wallet becomes a hidden chest.", "npc optional side quest wallet"),
        flag(CatnipQuest, "Quests & NPCs", "Catnip collection", true, "An optional quest: three catnip sprigs hidden in three different regions, brought to a sleepy cat in town for a heart.", "npc optional side quest collect heart"),
        flag(LullabyQuest, "Quests & NPCs", "Watchcat's lullaby", true, "An optional quest: learn a lullaby from a night owl, find a pillow, and sing a watchcat to sleep. Its guarded alcove then opens for good.", "npc optional side quest night alcove heart"),
        flag(Merchant, "Quests & NPCs", "Travelling peddler", true, "An NPC that follows the player's progress and is a moving ammo source. Needs at least one tool in the world to follow.", "npc dynamic shop moving"),
        flag(TimeFlows, "Time", "Time passes on its own", true, "On: day and night alternate, so anything tied to the time of day only means waiting, and the Sun Dial just skips the wait. Off: it stays day until the Sun Dial is found, which makes night doors and night-only things real locks.", "day night clock sundial"),
        flag(TimeDoors, "Time", "Sun and moon doors", true, "The Sun Dial can lock borders and dungeon rooms with doors that only open at night (moon doors) or only by day (sun doors).", "day night gate lock"),
        num(TimeChests, "Time", "Moonlit and sunlit chests", Float, 0.0, 1.0, 0.05, 0.3, "Chance that a secret chest only shows itself at night, or only by day.", "day night secret treasure"),
        num(TimeCreatures, "Time", "Day and night creatures", Float, 0.0, 3.0, 0.25, 1.0, "How common creatures are that only come out at night (wisps, frostmites) or only by day (dustlings). 0 removes them.", "day night enemies wisps"),
        num(TimeNpcs, "Time", "NPCs that keep hours", Float, 0.0, 1.0, 0.05, 0.5, "Chance that each NPC who can keep hours does: the peddler packs up at dusk, traders may be early birds or night owls.", "day night schedule shop"),
        flag(TimeShop, "Time", "Village shop closes at night", false, "The shop only sells by day. Free refills elsewhere keep every ammo gate passable.", "day night store hours"),
        num(Enemies, "Enemies", "Enemy density", Float, 0.0, 4.0, 0.25, 1.0, "How many enemies roam regions and dungeon rooms. Beating them is a renewable source of rupees and ammo, and some dungeon doors stay sealed until their room is cleared.", "monsters creatures foes combat"),
        num(Village, "Quests & NPCs", "Village houses", Int, 0.0, 12.0, 1.0, 3.0, "Extra houses around the start, so home looks like a village. Houses are built from tiles in different shapes.", "buildings town home"),
        num(PriceBombs, "Economy", "Bomb price", Int, 0.0, 999.0, 1.0, 20.0, "Rupees per refill at shops. A price above the wallet capacity makes the shelf unusable, and the checks will say so.", "shop cost rupees"),
        num(PriceArrows, "Economy", "Arrow price", Int, 0.0, 999.0, 1.0, 10.0, "Rupees per refill at shops.", "shop cost rupees"),
        num(PriceHeart, "Economy", "Shop heart price", Int, 0.0, 999.0, 1.0, 200.0, "Above the base wallet (99) this needs the Big Wallet.", "shop cost rupees wallet"),
        num(PricePeddlerHeart, "Economy", "Peddler heart price", Int, 0.0, 999.0, 1.0, 80.0, "The travelling peddler sells one heart piece.", "shop cost rupees merchant"),
        num(MaxAttempts, "Advanced", "Generation attempts", Int, 1.0, 50.0, 1.0, 47.0, "If the tile pass cannot fit a feature, the world is regenerated from a derived seed, up to this many times.", "retry"),
        // (last, so the random-settings suite draws every older setting as before)
        num(Grottos, "Places", "Grottos", Float, 0.0, 1.0, 0.05, 0.5, "Chance that a quiet spot with nothing to find (a cheap dead end, a region without a check) gets a hole in the ground dropping into a one-room grotto with a small reward. 0 turns grottos off.", "holes caves filler rupees hidden"),
    ]
}


/// `{ value, label, help }` of `ORDER_OPTIONS` / `HOME_OPTIONS`.
pub struct OptionDef<V> {
    pub value: V,
    pub label: &'static str,
    pub help: &'static str,
}

/// `ORDER_OPTIONS`
pub const ORDER_OPTIONS: [OptionDef<ItemOrder>; 4] = [
    OptionDef { value: ItemOrder::Start, label: "Start", help: "The Elder hands it over at the start" },
    OptionDef { value: ItemOrder::Early, label: "Early", help: "Tends to come first" },
    OptionDef { value: ItemOrder::Any, label: "Any", help: "Shuffled freely" },
    OptionDef { value: ItemOrder::Late, label: "Late", help: "Tends to come last" },
];
/// `HOME_OPTIONS`
pub const HOME_OPTIONS: [OptionDef<ItemHome>; 3] = [
    OptionDef { value: ItemHome::Any, label: "Anywhere", help: "Loose or in a dungeon" },
    OptionDef { value: ItemHome::Overworld, label: "Loose", help: "A chest, cave or alcove, never a dungeon treasure" },
    OptionDef { value: ItemHome::Dungeon, label: "Dungeon", help: "A dungeon treasure when a dungeon is free" },
];
