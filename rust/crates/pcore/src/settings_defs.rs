//! The setting tables of `demo/src/core/settings.ts` (`SETTING_DEFS`, `ITEM_SETTING_DEFS`,
//! `ORDER_OPTIONS`, `HOME_OPTIONS`), in the same order and with the same text.

use crate::settings::{ItemField, ItemHome, ItemOrder, ItemSetting, ItemSettingDef, SettingDef, SettingType, SettingValue};

fn num(key: &'static str, group: &'static str, label: &'static str, ty: SettingType, min: f64, max: f64, step: f64, def: f64, help: &'static str, keywords: &'static str) -> SettingDef {
    SettingDef { key, group, label, ty, min: Some(min), max: Some(max), step: Some(step), default: SettingValue::Num(def), help, keywords }
}
fn flag(key: &'static str, group: &'static str, label: &'static str, def: bool, help: &'static str, keywords: &'static str) -> SettingDef {
    SettingDef { key, group, label, ty: SettingType::Bool, min: None, max: None, step: None, default: SettingValue::Bool(def), help, keywords }
}

/// `SETTING_DEFS` with the shipped defaults (see `settings::setting_defs` for the current ones).
pub(crate) fn setting_defs_shipped() -> Vec<SettingDef> {
    use SettingType::{Float, Int};
    vec![
        num("worldW", "World", "World width", Int, 3.0, 64.0, 1.0, 51.0, "Overworld width in screens. One screen is 12×10 tiles. Very large worlds take a second or two to generate.", "size map columns"),
        num("worldH", "World", "World height", Int, 3.0, 48.0, 1.0, 38.0, "Overworld height in screens.", "size map rows"),
        num("regions", "World", "Regions", Int, 1.0, 96.0, 1.0, 21.0, "How many biomes the overworld is split into. Limited by the map size, the border wobble and the river width, so each region keeps room for its places.", "biomes areas count"),
        num("borderWobble", "World", "Border wobble", Float, 0.0, 8.0, 0.5, 4.5, "How far region borders stray from the screen grid, in tiles. 0 gives straight, blocky borders. A screen is 12×10 tiles, so more than 8 would tear small regions apart.", "warp noise organic shape"),
        num("landCoverage", "World", "Land coverage", Float, 0.3, 1.0, 0.02, 0.8, "Share of the map rectangle that is land. Below 1 the world gets an irregular outline, with open sea or mountain ranges filling the rest. 1 fills the whole rectangle.", "shape island coast outline rectangle ocean"),
        flag("coastFromSeed", "World", "Coast from the seed", true, "Each seed decides how landlocked its world is: a low value gives a full island, a high value a world whose land runs on past the map edge on every side. Off uses the value below instead.", "island islandiness landlocked ocean edge"),
        num("landlocked", "World", "Landlocked", Float, 0.0, 1.0, 0.05, 0.5, "Used when the coast does not come from the seed. Each side of the map is sea with probability 1 minus this: 0 is always a full island, 1 is fully landlocked with no ocean at all.", "island islandiness coast ocean edge"),
        flag("cliffs", "World", "Height differences", true, "Regions sit at different heights, which makes cliffs, stairs and one-way ledges. Off puts everything on one level.", "elevation layers cliffs flat"),
        num("scenery", "World", "Scenery density", Float, 0.0, 5.0, 0.25, 1.0, "Multiplier for trees, rocks and ponds inside regions. Scenery can never block a path.", "trees rocks decoration props"),
        num("rivers", "Rivers", "Rivers", Int, 0.0, 12.0, 1.0, 2.0, "How many rivers cross the overworld. They flow downhill along the lines between screens, follow region borders or cut straight through a region, and drop over waterfalls where the land steps down.", "water stream waterfall"),
        num("riverWidth", "Rivers", "River width", Int, 1.0, 3.0, 1.0, 1.0, "Half-width of the water band: 1 gives a river two tiles wide, 3 gives six.", "water wide"),
        num("riverCaves", "Caves", "River caves", Float, 0.0, 1.0, 0.05, 0.4, "Chance that a cave has a river running through it, with its treasure on the far bank. Needs the Swim Gear in the world.", "cave water place interior"),
        num("tunnels", "Caves", "Tunnels", Float, 0.0, 1.0, 0.05, 0.3, "Chance that the way between two regions is a cave with a mouth on either side instead of a gap in the border. The gate then stands inside the cave. Shortcuts can be tunnels too.", "cave multi entrance passage two exits"),
        flag("caveHeights", "Caves", "Cave heights", true, "Caves have floors at different heights: underworld regions sit on different levels with stairs and drops between them, tunnels climb from one mouth to the other, and cave rooms get raised ledges.", "elevation cliffs ledge stairs underworld"),
        num("caveRivers", "Caves", "Underworld rivers", Int, 0.0, 6.0, 1.0, 1.0, "Rivers that run through the underworld. They follow the same rules as rivers above ground: bridges at borders, the Swim Gear to enter, waterfalls where the cave floor drops.", "water stream cave underground"),
        num("lava", "Caves", "Lava", Float, 0.0, 3.0, 0.1, 1.0, "How much lava the underworld holds: pools of every shape in the magma caves and a few in ordinary ones, lava instead of water in the pools and pits of places entered from magma caves, and an underworld river that rises there runs molten. Lava can never be crossed and never cuts a cave in two.", "magma molten fire underworld pool"),
        num("oceanSize", "Ocean", "Sea width", Int, 0.0, 16.0, 1.0, 4.0, "Screens of open sea added beyond the land on every side that is sea. The map grows by this much on those sides; the land keeps the size set under World.", "ocean amount water margin size"),
        num("islands", "Ocean", "Island regions", Int, 0.0, 10.0, 1.0, 2.0, "Islands out at sea that are regions in their own right, with places and gates of their own. They can only be reached over the water, which makes the Boat (or a ferry) part of the progression. Needs a sea wide enough to hold them.", "archipelago isle boat"),
        num("islandSize", "Ocean", "Island size", Int, 2.0, 8.0, 1.0, 3.0, "Typical size of an island region, in screens.", "archipelago isle"),
        num("docks", "Ocean", "Docks", Float, 0.0, 1.0, 0.05, 0.7, "Chance that a region on the coast gets a dock. With the Boat, every dock on the same sea is connected.", "boat pier harbour sailing port"),
        num("ferries", "Ocean", "Ferrymen", Float, 0.0, 1.0, 0.05, 0.5, "Chance that a dock has a ferryman, who sails you to any other ferry dock on that sea for a fare, no Boat needed.", "boat merchant travel passage npc"),
        num("ferryFare", "Ocean", "Ferry fare", Int, 0.0, 999.0, 1.0, 30.0, "Rupees per crossing.", "boat price cost rupees"),
        num("outcrops", "Ocean", "Outcrops", Int, 0.0, 16.0, 1.0, 5.0, "Reefs, sandbars and cays scattered over the open sea, per 50 screens of water. Each is grown tile by tile, so no two have the same outline. On a sea that can be sailed, some hold a chest or pots.", "islet rock sandbar treasure secret boat"),
        flag("castle", "Places", "Castle", true, "One region is a castle: straight walls on the screen grid instead of a wobbly border, towers on the corners, a paved yard, guards, and the Sealed Sanctum as its keep when the sanctum is above ground.", "fortress walls blocky keep region"),
        flag("town", "Places", "Town", true, "One region near the start is a town: houses in rows along streets, a square, townsfolk, and a few houses you can enter.", "village city houses streets region"),
        num("townHouses", "Places", "Town houses", Int, 0.0, 24.0, 1.0, 9.0, "How many houses the town has. Built only where they fit.", "village city buildings"),
        flag("underworld", "Layers", "Underworld", true, "A cave layer under the overworld, reached by stairs. Its caves take their theme from the land above.", "caves subworld below"),
        num("underworldSize", "Layers", "Underworld size", Int, 1.0, 512.0, 1.0, 53.0, "How many screens of cave exist.", "caves"),
        num("underworldRegions", "Layers", "Underworld regions", Int, 1.0, 16.0, 1.0, 10.0, "Upper limit for separate cave systems.", "caves"),
        flag("sky", "Layers", "Sky", true, "Cloud islands above the overworld, reached by a beanstalk.", "clouds islands subworld above"),
        num("skySize", "Layers", "Sky size", Int, 1.0, 512.0, 1.0, 88.0, "How many screens of cloud exist.", "clouds islands"),
        num("dungeons", "Progression", "Dungeons", Int, 0.0, 24.0, 1.0, 10.0, "Each dungeon holds a medallion and, if a tool is left, a tool. With none, the sanctum has no seal.", "temples castles count"),
        num("sealMedallions", "Progression", "Medallions for the seal", Int, 0.0, 24.0, 1.0, 10.0, "How many medallions open the final sanctum. Never more than there are dungeons.", "goal ending requirement"),
        num("lockDensity", "Progression", "Lock density", Float, 0.0, 1.0, 0.05, 0.75, "Chance that a filler border between regions is gated. Borders on the critical path are always gated.", "gates free open"),
        num("linearity", "Progression", "Linearity", Float, 0.0, 5.0, 0.1, 0.7, "Higher values attach new regions to the newest ones (one long chain). Lower values branch out from the start.", "depth bias chain bushy tree"),
        num("secrets", "Progression", "Secrets", Float, 0.0, 1.0, 0.05, 0.75, "Chance per region of an optional heart piece hidden behind a tool from anywhere in the progression.", "optional hidden hearts backtracking"),
        flag("everyToolUsed", "Progression", "Every tool opens something", true, "A tool that no gate asks for gets its own secret alcove.", "dead items unused"),
        num("dungeonRooms", "Dungeons", "Dungeon rooms", Int, 2.0, 64.0, 1.0, 26.0, "Typical room count; each dungeon varies by one. The room grid grows to fit.", "size chambers"),
        num("smallKeys", "Dungeons", "Small keys", Int, 0.0, 12.0, 1.0, 5.0, "Upper limit of locked doors per dungeon. Doors always chain, so no order of opening can waste a key.", "locked doors"),
        num("dungeonFloors", "Dungeons", "Dungeon floors", Int, 1.0, 5.0, 1.0, 2.0, "Upper limit of floors per dungeon. Floors lie exactly above one another and are joined by stairs; a dungeon either climbs (2F, 3F) or digs down (B1, B2).", "layers levels storeys basement tower stairs"),
        num("dungeonLoops", "Dungeons", "Dungeon loops", Float, 0.0, 1.0, 0.05, 0.5, "Chance that two neighbouring rooms on the same side of every locked door get an extra doorway.", "cycles shortcuts"),
        num("shortcuts", "Loops", "Shortcuts and ledges", Float, 0.0, 1.0, 0.05, 0.75, "Chance that two touching regions the tree did not connect get a gated shortcut, or a one-way ledge if heights differ.", "cycles loops"),
        flag("ledges", "Loops", "One-way ledges", true, "Allow drops from high ground. Each one is checked so it can never trap the player.", "softlock drops jump"),
        num("extraStairs", "Loops", "Extra stairs", Float, 0.0, 1.0, 0.05, 0.85, "Chance that each further cave system or cloud island also connects straight to the land above or below it.", "underworld sky shortcuts"),
        flag("favorQuest", "Quests & NPCs", "Guard favor quest", true, "A required side quest: fetch an item, earn a flag, and a guard opens a border.", "npc flag fetch"),
        flag("tradeQuest", "Quests & NPCs", "Trade chain", true, "Three NPCs trade up to the Big Wallet. When off, the wallet becomes a hidden chest.", "npc optional side quest wallet"),
        flag("merchant", "Quests & NPCs", "Travelling peddler", true, "An NPC that follows the player's progress and is a moving ammo source. Needs at least one tool in the world to follow.", "npc dynamic shop moving"),
        flag("timeFlows", "Time", "Time passes on its own", true, "On: day and night alternate, so anything tied to the time of day only means waiting, and the Sun Dial just skips the wait. Off: it stays day until the Sun Dial is found, which makes night doors and night-only things real locks.", "day night clock sundial"),
        flag("timeDoors", "Time", "Sun and moon doors", true, "The Sun Dial can lock borders and dungeon rooms with doors that only open at night (moon doors) or only by day (sun doors).", "day night gate lock"),
        num("timeChests", "Time", "Moonlit and sunlit chests", Float, 0.0, 1.0, 0.05, 0.3, "Chance that a secret chest only shows itself at night, or only by day.", "day night secret treasure"),
        num("timeCreatures", "Time", "Day and night creatures", Float, 0.0, 3.0, 0.25, 1.0, "How common creatures are that only come out at night (wisps, frostmites) or only by day (dustlings). 0 removes them.", "day night enemies wisps"),
        num("timeNpcs", "Time", "NPCs that keep hours", Float, 0.0, 1.0, 0.05, 0.5, "Chance that each NPC who can keep hours does: the peddler packs up at dusk, traders may be early birds or night owls.", "day night schedule shop"),
        flag("timeShop", "Time", "Village shop closes at night", false, "The shop only sells by day. Free refills elsewhere keep every ammo gate passable.", "day night store hours"),
        num("enemies", "Enemies", "Enemy density", Float, 0.0, 4.0, 0.25, 1.0, "How many enemies roam regions and dungeon rooms. Beating them is a renewable source of rupees and ammo, and some dungeon doors stay sealed until their room is cleared.", "monsters creatures foes combat"),
        num("village", "Quests & NPCs", "Village houses", Int, 0.0, 12.0, 1.0, 3.0, "Extra houses around the start, so home looks like a village. Houses are built from tiles in different shapes.", "buildings town home"),
        num("priceBombs", "Economy", "Bomb price", Int, 0.0, 999.0, 1.0, 20.0, "Rupees per refill at shops. A price above the wallet capacity makes the shelf unusable, and the checks will say so.", "shop cost rupees"),
        num("priceArrows", "Economy", "Arrow price", Int, 0.0, 999.0, 1.0, 10.0, "Rupees per refill at shops.", "shop cost rupees"),
        num("priceHeart", "Economy", "Shop heart price", Int, 0.0, 999.0, 1.0, 200.0, "Above the base wallet (99) this needs the Big Wallet.", "shop cost rupees wallet"),
        num("pricePeddlerHeart", "Economy", "Peddler heart price", Int, 0.0, 999.0, 1.0, 80.0, "The travelling peddler sells one heart piece.", "shop cost rupees merchant"),
        num("maxAttempts", "Advanced", "Generation attempts", Int, 1.0, 50.0, 1.0, 47.0, "If the tile pass cannot fit a feature, the world is regenerated from a derived seed, up to this many times.", "retry"),
    ]
}

fn tool(id: &'static str, help: &'static str) -> ItemSettingDef {
    ItemSettingDef { id, fields: vec![ItemField::Enabled, ItemField::Order, ItemField::Home], default: ItemSetting { enabled: Some(true), order: Some(ItemOrder::Any), home: Some(ItemHome::Any), cap: None }, cap_range: None, help }
}
fn cap(id: &'static str, cap: f64, lo: f64, hi: f64, help: &'static str) -> ItemSettingDef {
    ItemSettingDef { id, fields: vec![ItemField::Cap], default: ItemSetting { enabled: None, order: None, home: None, cap: Some(cap) }, cap_range: Some((lo, hi)), help }
}

/// `ITEM_SETTING_DEFS`
pub fn item_setting_defs() -> Vec<ItemSettingDef> {
    vec![
        tool("sword", "Cuts thorn bushes."),
        tool("glove", "Lifts heavy boulders."),
        tool("bombBag", "Lets you carry bombs, which blast cracked rock."),
        tool("bow", "Lets you carry arrows, which hit eye switches."),
        tool("flippers", "Lets you enter rivers and swim along them, wade through deep-water gates and cross underground rivers. Without it in the world, rivers are plain barriers."),
        tool("hookshot", "Crosses chasms."),
        tool("lantern", "Lights pitch-dark passages and caves."),
        tool("boat", "Sails the open sea from any dock: every dock on the same sea becomes one hop away. Islands and the sandbars and cays out at sea can only be reached with it (or by ferry). Left out of worlds that have no sea."),
        ItemSettingDef { default: ItemSetting { enabled: Some(true), order: Some(ItemOrder::Early), home: Some(ItemHome::Any), cap: None }, ..tool("sundial", "Sets the time of day at will, so nothing tied to day or night means waiting. Where time stands still it is the only way to reach the night.") },
        cap("bombs", 10.0, 1.0, 999.0, "Carried in the Bomb Bag. Never counted by the logic: renewable or unusable."),
        cap("arrows", 30.0, 1.0, 999.0, "Carried with the Bow."),
        cap("rupees", 99.0, 1.0, 9999.0, "Base wallet capacity. Prices above it need the Big Wallet."),
        cap("wallet", 300.0, 1.0, 9999.0, "Rupee capacity once the Big Wallet is owned."),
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
