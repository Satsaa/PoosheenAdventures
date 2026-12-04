//! Name pools: people and quest things, and the name sets of the waters and of the places that are
//! not regions (see `naming.rs`; a region's names are in its biome's registry entry).

use crate::items::ItemId;
use crate::naming::NameSet;

// (Toud is the Elder, so the name is not in the pool)
pub const NPC_NAMES: &[&str] = &["Bober", "Nibbles", "Tutel", "Monke", "Hanko", "Mimsy", "Old Purrl", "Biscuit", "Mochi", "Pudding", "Tofu", "Noodle", "Pickles", "Dumpling"];
pub const QUEST_ITEMS: &[(&str, &str)] =
    &[("Lost Mitten", "🧤"), ("Honey Jar", "🍯"), ("Polished Shell", "🐚"), ("Lucky Acorn", "🌰"), ("Warm Scarf", "🧣"), ("Brass Bell", "🔔")];

/// Names of what lies outside the land, by FILL kind (1 ocean, 2 range, 3 thicket, 4 wastes).
pub const FILLER_NAMES: &[(i8, NameSet)] = &[
    (
        1,
        NameSet {
            stems: &["Saucer", "Milkwater", "Tuna", "Sardine", "Mackerel", "Bluefin", "Whitecap", "Purring", "Drowsy", "Minnow", "Herring", "Silverfin", "Snoozing", "Mermew"],
            forms: &["The {} Sea", "{} Deep", "{} Reach", "The {} Blue", "{} Sound", "{} Waters"],
            whole: &["The Long Blue", "The Big Bath"],
        },
    ),
    (
        2,
        NameSet {
            stems: &["Grumble", "Scratchpost", "Hackle", "Snarl", "Tall Tail", "Spiky", "Frown", "Bristle"],
            forms: &["The {} Wall", "{} Spires", "The {} Range", "{} Teeth"],
            whole: &["The Cold Shoulders"],
        },
    ),
    (
        3,
        NameSet {
            stems: &["Tangle", "Hairball", "Bramble", "Burr", "Thistle", "Snag", "Prickle", "Nettle"],
            forms: &["The {} Thicket", "{} Hedge", "The {} Wilds", "{}wall"],
            whole: &["Bramblehold"],
        },
    ),
    (
        4,
        NameSet {
            stems: &["Litterbox", "Dry Dish", "Dustbunny", "Scorch", "Crumb", "Parch", "Hot Plate", "Empty Bowl"],
            forms: &["The {} Flats", "{} Wastes", "The {} Barrens", "{} Expanse"],
            whole: &[],
        },
    ),
];

/// `FILLER_NAMES[kind]`
pub fn filler_names(kind: i8) -> Option<&'static NameSet> {
    FILLER_NAMES.iter().find(|(k, _)| *k == kind).map(|(_, n)| n)
}

/// Lakes on the map.
pub const LAKE_NAMES: NameSet = NameSet {
    stems: &[
        "Saucer", "Minnow", "Lily", "Glimmer", "Dewdrop", "Mirror", "Goldfish", "Ripple", "Froggy", "Paddle", "Moonbowl", "Snooze", "Tadpole", "Teacup",
        "Puddlepaw", "Whiskerdip",
    ],
    forms: &["{} Lake", "{} Mere", "{} Pond", "{} Pool", "{} Tarn", "{} Water"],
    whole: &["Milk Bowl", "The Cat's Bath"],
};

/// Rivers: one stem per river; each stretch of it takes another form ("Whisker River", "Whisker Falls").
pub const RIVER_NAMES: NameSet = NameSet {
    stems: &[
        "Purrling", "Whisker", "Catnap", "Yarnwind", "Biscuit", "Tumble", "Silvertail", "Babble", "Trickle", "Ribbon", "Lazy Paw", "Sardine", "Dozy",
        "Mew", "Swish", "Pounce", "Fishbone", "Lapping", "Minnow", "Paddle", "Splashpaw", "Gurgle", "Wiggletail", "Ripple", "Pebblepurr",
        "Dewdrop", "Kipper", "Glimmer", "Saucerspill", "Tadpole", "Drowsy", "Wander", "Fernwash", "Moonlap", "Tickle", "Puddlejump",
        "Otter", "Cream", "Bubble", "Sniffle",
    ],
    forms: &["{} River", "{} Brook", "{} Creek", "{} Run", "{} Stream", "{} Falls", "{} Rapids", "{} Shallows", "{} Bend", "{} Pools", "{} Reach"],
    whole: &["Whiskerwater", "The Long Lap"],
};

/// Rivers underground.
pub const CAVE_RIVER_NAMES: NameSet = NameSet {
    stems: &["Blindfish", "Echo", "Coldwater", "Sunless", "Gloom", "Drip", "Hush", "Inkwell", "Shiver", "Whisper", "Glowworm", "Midnight"],
    forms: &["{} Run", "{} Stream", "{} Seep", "{} Brook", "{} Channel", "{} Sump", "{} Trickle"],
    whole: &["The Drip", "The Sunless Lap", "Gloomwater"],
};

/// Side caves: named after their region (or the tool they hold) in one of these forms.
pub const CAVE_FORMS: &[&str] = &["{} Cave", "{} Den", "{} Hollow", "{} Burrow", "{} Hidey-hole", "{} Cubby"];
/// a cave in the dark, that needs a light
pub const DARK_CAVE_FORMS: &[&str] = &["{} Dark Cave", "{} Gloomhole", "{} Blackden", "{} Night Cave"];
/// a cave with a river through it
pub const RIVER_CAVE_FORMS: &[&str] = &["{} River Cave", "{} Spring Cave", "{} Wellspring", "{} Sump"];
/// the castle's keep, after the castle's stem
pub const KEEP_FORMS: &[&str] = &["{} Great Hall", "{} Throne Room", "{} Royal Hall", "{} Hall of Naps"];

/// Whether a place's name is one of [`KEEP_FORMS`] (no dungeon form ends like one).
pub fn is_keep_name(name: &str) -> bool {
    KEEP_FORMS.iter().any(|f| name.ends_with(&f[2..]))
}

/// Stems for a place named after the tool found inside it ("Lamplight Catacomb", "Paddlepaw Shrine").
pub const TOOL_STEMS: &[(ItemId, &[&str])] = &[
    (ItemId::Sword, &["Pounce", "Sharpclaw", "Brightclaw"]),
    (ItemId::Glove, &["Mitten", "Strongpaw", "Heavypaw"]),
    (ItemId::BombBag, &["Kaboom", "Boomtail", "Fizzlewick"]),
    (ItemId::Bow, &["Arrowtail", "Featherflight", "Quiverpaw"]),
    (ItemId::Flippers, &["Paddlepaw", "Splashtail", "Webtoe"]),
    (ItemId::Hookshot, &["Grapple", "Yarnhook", "Longreach"]),
    (ItemId::Lantern, &["Lamplight", "Glowwhisker", "Candlepaw"]),
    (ItemId::Sundial, &["Sundial", "Dawnpurr", "Moonwhisker"]),
    (ItemId::Boat, &["Anchor", "Sailtail", "Driftpaw"]),
];

/// `TOOL_STEMS[item]`: the stems of a place named after the item inside, if it is a tool
pub fn tool_stems(item: &str) -> Option<&'static [&'static str]> {
    TOOL_STEMS.iter().find(|(id, _)| id.name() == item).map(|(_, s)| *s)
}

/// Words that tell apart two places that would otherwise share a name ("Little Tangle Grove"), in
/// the order they are tried. A name is never told apart by a number.
pub const NAME_QUALIFIERS: &[&str] = &[
    "Upper", "Lower", "Little", "Greater", "Old", "Far", "Hidden", "Quiet", "Misty", "Windy", "Sleepy", "Lost", "Inner", "Outer", "Mossy",
    "Sunny", "Hollow", "Silent", "Golden", "Shady",
];

/// The `k`-th way to tell `base` apart from others of its name: a qualifier before it (after a
/// leading "The"), two once every single one is taken.
pub fn qualified(base: &str, k: usize) -> String {
    let n = NAME_QUALIFIERS.len();
    let q = if k < n { NAME_QUALIFIERS[k].to_owned() } else { format!("{} {}", NAME_QUALIFIERS[(k / n - 1) % n], NAME_QUALIFIERS[k % n]) };
    match base.strip_prefix("The ") {
        Some(rest) => format!("The {q} {rest}"),
        None => format!("{q} {base}"),
    }
}

pub const FERRY_NAMES: &[&str] = &["Salty", "Old Barnacle", "Captain Purr", "Driftwood", "Skipper Mew"];

pub const TOWN_LINES: &[&str] = &[
    "Lovely day for a nap in the square.",
    "They say the castle guards never sleep. Imagine.",
    "My cousin sailed out to the islands and came back with a tan.",
    "If you find a yarn ball, somebody around here knits.",
    "The caves under the border? Quicker than the road, if you are not afraid of the dark.",
    "I counted the stairs in the old temple once. Lost count on the second floor down.",
];
