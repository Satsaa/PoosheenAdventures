//! TEMPORARY port of `demo/src/core/content.ts`, as it is today (it is being restructured into
//! registries; see `pending`).
//! The premade set: items, the gates they open, biomes. Seeds pick order and variations.

use crate::req::{at, has, use_};
use crate::types::{GateKind, ItemDef, ItemId, ItemKind, Phase, Req, Upgrade};

fn def(id: &str, name: &str, kind: ItemKind, icon: &str, color: &str) -> ItemDef {
    ItemDef { id: id.into(), name: name.into(), kind, icon: icon.into(), color: color.into(), container: None, base_cap: None, upgrades: None }
}

/// `BASE_ITEMS`
pub fn base_items() -> Vec<ItemDef> {
    use ItemKind::*;
    vec![
        def("sword", "Sword", Tool, "⚔", "#e8e4d8"),
        def("glove", "Lifting Skill", Skill, "✊", "#e0a35c"),
        def("bombBag", "Bomb Bag", Tool, "◉", "#6f8fd8"),
        def("bow", "Bow", Tool, "➶", "#c9a36a"),
        def("flippers", "Swim Gear", Tool, "≈", "#4fc4d8"),
        def("hookshot", "Hookshot", Tool, "⚓", "#b9c2cc"),
        def("lantern", "Lantern", Tool, "✦", "#ffcf5a"),
        def("sundial", "Sun Dial", Tool, "◐", "#ffd98a"),
        def("boat", "Boat", Tool, "⛵", "#8fd0ff"),
        def("wallet", "Big Wallet", Tool, "▣", "#7ed87e"),
        ItemDef { container: Some("bombBag".into()), base_cap: Some(10.0), ..def("bombs", "Bombs", Consumable, "●", "#6f8fd8") },
        ItemDef { container: Some("bow".into()), base_cap: Some(30.0), ..def("arrows", "Arrows", Consumable, "↟", "#c9a36a") },
        ItemDef {
            base_cap: Some(99.0),
            upgrades: Some(vec![Upgrade { item: "wallet".into(), cap: 300.0 }]),
            ..def("rupees", "Rupees", Consumable, "◆", "#5fe08a")
        },
        def("medallion", "Medallion", Collectible, "✪", "#ffb347"),
        def("heart", "Heart Piece", Collectible, "♥", "#ff6b81"),
        def("flag:victory", "Victory", Flag, "★", "#fff2a8"),
    ]
}

/// Tools that can be shuffled into the progression order.
pub const PROGRESSION_TOOLS: &[&str] = &["sword", "glove", "bombBag", "bow", "flippers", "hookshot", "lantern", "sundial", "boat"];

/// Things that can beat an enemy, best first.
pub const WEAPONS: &[&str] = &["sword", "bow", "bombBag"];

#[derive(Clone, Debug, PartialEq)]
pub struct GateSpec {
    pub gate: GateKind,
    pub req: Req,
    /** consumable spent by this gate, if any: a local source must be offered nearby */
    pub spends: Option<ItemId>,
    pub label: String,
}

fn spec(gate: GateKind, req: Req, spends: Option<&str>, label: &str) -> GateSpec {
    GateSpec { gate, req, spends: spends.map(str::to_owned), label: label.into() }
}

/// `GATES[item]`: how an owned item can lock an edge.
pub fn gates(item: &str) -> Option<GateSpec> {
    use GateKind::*;
    Some(match item {
        "sword" => spec(Bush, has("sword", None), None, "Thorn bushes"),
        "glove" => spec(Boulder, has("glove", None), None, "Heavy boulder"),
        "bombBag" => spec(Cracked, use_("bombs", None), Some("bombs"), "Cracked rock"),
        "bow" => spec(Eye, use_("arrows", None), Some("arrows"), "Eye switch gate"),
        "flippers" => spec(Water, has("flippers", None), None, "Deep water"),
        "hookshot" => spec(Chasm, has("hookshot", None), None, "Chasm"),
        "lantern" => spec(Dark, has("lantern", None), None, "Pitch-dark passage"),
        // free where time passes by itself (just wait for dusk); a real lock where it stands still
        "sundial" => spec(Moon, at(Phase::Night), None, "Moon door"),
        _ => return None,
    })
}

pub fn gate_for(item: &str) -> Option<GateSpec> {
    if let Some(g) = gates(item) {
        return Some(g);
    }
    if item.starts_with("bigkey:") {
        return Some(spec(GateKind::Bossdoor, has(item, None), None, "Boss door"));
    }
    if item.starts_with("flag:favor") {
        return Some(spec(GateKind::Guard, has(item, None), None, "Guard post"));
    }
    None
}

#[derive(Clone, Debug)]
pub struct Biome {
    pub id: &'static str,
    pub name: &'static [&'static str],
    pub elev: &'static [f64],
    pub color: &'static str,
    /** gate kinds that feel at home here get a bonus when choosing how to lock an edge */
    pub likes: &'static [&'static str],
}

const fn biome(id: &'static str, name: &'static [&'static str], elev: &'static [f64], color: &'static str, likes: &'static [&'static str]) -> Biome {
    Biome { id, name, elev, color, likes }
}

pub const BIOMES: &[Biome] = &[
    biome("plains", &["Pusheen Meadow", "Whisker Fields", "Sunny Commons"], &[1.0], "#7fc866", &["sword"]),
    biome("forest", &["Mossback Woods", "Gnawwood Thicket", "Tangle Grove"], &[1.0, 2.0], "#3f8f52", &["sword", "lantern"]),
    biome("mountain", &["Stonepaw Crags", "Knoblin Heights", "Grumble Peaks"], &[3.0], "#9a8f86", &["glove", "bombBag", "hookshot"]),
    biome("lake", &["Shellback Marsh", "Glimmer Ponds", "Reedwater"], &[1.0], "#4a9fb8", &["flippers"]),
    biome("desert", &["Sunspill Dunes", "Dry Crumb Flats", "Sunbaked Reach"], &[1.0, 2.0], "#d9b96a", &["bombBag", "glove"]),
    biome("snow", &["Frostpaw Ridge", "Cold Nap Tundra", "Shiver Shelf"], &[2.0, 3.0], "#cfe3ee", &["hookshot", "bow"]),
    biome("badlands", &["Echo Canyon", "Rustrock Gulch", "Cracked Mesa"], &[2.0], "#b8694a", &["hookshot", "bombBag", "bow"]),
    biome("beach", &["Saltwhisker Shore", "Seashell Strand", "Driftwood Cove"], &[1.0], "#e6d59a", &["flippers", "glove"]),
];

#[derive(Clone, Debug)]
pub struct UnderBiome {
    pub id: &'static str,
    pub name: &'static str,
    pub color: &'static str,
}

/// `UNDER_BIOMES[above]`
pub fn under_biomes(above: &str) -> Option<UnderBiome> {
    let (id, name, color) = match above {
        "lake" => ("flooded", "Drowned Hollows", "#3d6f8a"),
        "beach" => ("flooded", "Tidal Grotto", "#3d6f8a"),
        "mountain" => ("crystal", "Crystal Deeps", "#7a6fc0"),
        "snow" => ("crystal", "Glacier Vault", "#7a6fc0"),
        "desert" => ("magma", "Ember Tunnels", "#b4543a"),
        "badlands" => ("magma", "Cinder Warrens", "#b4543a"),
        "forest" => ("cavern", "Root Cellars", "#6b5a48"),
        "plains" => ("cavern", "Burrow Network", "#6b5a48"),
        "castle" => ("cavern", "Castle Catacombs", "#6b5a48"),
        "town" => ("cavern", "Town Cellars", "#6b5a48"),
        _ => return None,
    };
    Some(UnderBiome { id, name, color })
}

pub const DUNGEON_NAMES: &[&str] = &["Temple of Naps", "Baddie Keep", "Hollow Bellows", "Catacomb of Crumbs", "Yarnspire"];
// (Toud is the Elder, so the name is not in the pool)
pub const NPC_NAMES: &[&str] = &["Bober", "Nibbles", "Tutel", "Monke", "Hanko", "Mimsy", "Old Purrl", "Biscuit"];
pub const QUEST_ITEMS: &[(&str, &str)] =
    &[("Lost Mitten", "🧤"), ("Honey Jar", "🍯"), ("Polished Shell", "🐚"), ("Lucky Acorn", "🌰"), ("Warm Scarf", "🧣"), ("Brass Bell", "🔔")];

#[derive(Clone, Debug)]
pub struct EnemyKind {
    pub id: &'static str,
    pub name: &'static str,
    pub plural: &'static str,
    pub icon: &'static str,
    /** biomes it lives in; '*' = anywhere */
    pub biomes: &'static [&'static str],
    /** what beating it tends to drop (a renewable source) */
    pub drops: &'static str,
    /** only out at night */
    pub night: bool,
    /** only out by day */
    pub day: bool,
    /** how common, relative to the others in its biome */
    pub weight: f64,
}

const fn enemy(
    id: &'static str,
    name: &'static str,
    plural: &'static str,
    icon: &'static str,
    biomes: &'static [&'static str],
    drops: &'static str,
    night: bool,
    day: bool,
    weight: f64,
) -> EnemyKind {
    EnemyKind { id, name, plural, icon, biomes, drops, night, day, weight }
}

pub const ENEMIES: &[EnemyKind] = &[
    enemy("knoblin", "Knoblin", "Knoblins", "♞", &["plains", "forest", "badlands", "dungeon"], "rupees", false, false, 5.0),
    enemy("snapjaw", "Snapjaw", "Snapjaws", "≋", &["lake", "beach", "flooded"], "rupees", false, false, 4.0),
    enemy("frostmite", "Frostmite", "Frostmites", "❄", &["snow"], "arrows", true, false, 2.0),
    enemy("knoblin", "Snow Knoblin", "Snow Knoblins", "♞", &["snow"], "rupees", false, false, 3.0),
    enemy("dustling", "Dustling", "Dustlings", "☼", &["desert", "badlands"], "bombs", false, true, 3.0),
    enemy("rockback", "Sand Rockback", "Sand Rockbacks", "◭", &["desert"], "bombs", false, false, 2.0),
    enemy("rockback", "Rockback", "Rockbacks", "◭", &["mountain", "crystal", "magma"], "bombs", false, false, 4.0),
    enemy("bat", "Cave Bat", "Cave Bats", "⌄", &["cavern", "flooded", "crystal", "magma", "cave", "dungeon"], "rupees", false, false, 4.0),
    enemy("puff", "Cloud Puff", "Cloud Puffs", "☁", &["sky"], "arrows", false, false, 4.0),
    enemy("knoblin", "Castle Guard", "Castle Guards", "♞", &["castle"], "arrows", false, false, 5.0),
    enemy("wisp", "Wisp", "Wisps", "✧", &["*"], "rupees", true, false, 1.5),
    enemy("pinjata", "Pinjata Poosheen", "Pinjata Poosheens", "♛", &["*"], "rupees", false, false, 0.3),
];

/// Islands are regions too; they take a look from this list and a name of their own.
pub const ISLAND_BIOMES: &[&str] = &["beach", "beach", "forest", "plains", "desert"];
pub const ISLAND_NAMES: &[&str] = &[
    "Tuna Cay",
    "Sardine Isle",
    "Catnip Atoll",
    "Whisker Key",
    "Saucer Isle",
    "Kibble Rock",
    "Mackerel Isle",
    "Yarnball Atoll",
    "Nap Island",
    "Anchovy Cay",
    "Purrl Island",
    "Hairball Holm",
];

/// `FILLER_NAMES[kind]`: names of what lies outside the land, by FILL kind (1 ocean, 2 range,
/// 3 thicket, 4 wastes).
pub fn filler_names(kind: i8) -> &'static [&'static str] {
    match kind {
        1 => &["The Saucer Sea", "Milkwater Deep", "Tuna Reach", "The Long Blue"],
        2 => &["The Grumble Wall", "Scratchpost Spires", "The Cold Shoulders"],
        3 => &["The Tanglewall", "Hairball Thicket", "Bramblehold"],
        4 => &["The Empty Bowl", "Litterbox Flats", "The Dry Dish"],
        _ => panic!("no filler names for kind {kind}"),
    }
}
pub const FERRY_NAMES: &[&str] = &["Salty", "Old Barnacle", "Captain Purr", "Driftwood", "Skipper Mew"];

/// Regions that are built rather than grown.
pub const CASTLE_NAMES: &[&str] = &["Castle Grumblepaw", "Fort Hiss", "Clawstone Keep", "Castle Fluffington", "The Scratching Post"];
pub const TOWN_NAMES: &[&str] = &["Mewton", "Purrlington", "Whiskerby", "Tabby Cross", "Nappington", "Kibbleford"];
pub const TOWN_LINES: &[&str] = &[
    "Lovely day for a nap in the square.",
    "They say the castle guards never sleep. Imagine.",
    "My cousin sailed out to the islands and came back with a tan.",
    "If you find a yarn ball, somebody around here knits.",
    "The caves under the border? Quicker than the road, if you are not afraid of the dark.",
    "I counted the stairs in the old temple once. Lost count on the second floor down.",
];
