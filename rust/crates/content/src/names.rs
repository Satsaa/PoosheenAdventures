//! Port of `demo/src/content/names.ts`.
//!
//! Name pools: places, people, quest things.

pub const DUNGEON_NAMES: &[&str] = &["Temple of Naps", "Baddie Keep", "Hollow Bellows", "Catacomb of Crumbs", "Yarnspire"];
// (Toud is the Elder, so the name is not in the pool)
pub const NPC_NAMES: &[&str] = &["Bober", "Nibbles", "Tutel", "Monke", "Hanko", "Mimsy", "Old Purrl", "Biscuit", "Mochi", "Pudding", "Tofu", "Noodle", "Pickles", "Dumpling"];
pub const QUEST_ITEMS: &[(&str, &str)] =
    &[("Lost Mitten", "🧤"), ("Honey Jar", "🍯"), ("Polished Shell", "🐚"), ("Lucky Acorn", "🌰"), ("Warm Scarf", "🧣"), ("Brass Bell", "🔔")];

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
/// Names of what lies outside the land, by FILL kind (1 ocean, 2 range, 3 thicket, 4 wastes).
pub const FILLER_NAMES: &[(i8, &[&str])] = &[
    (1, &["The Saucer Sea", "Milkwater Deep", "Tuna Reach", "The Long Blue"]),
    (2, &["The Grumble Wall", "Scratchpost Spires", "The Cold Shoulders"]),
    (3, &["The Tanglewall", "Hairball Thicket", "Bramblehold"]),
    (4, &["The Empty Bowl", "Litterbox Flats", "The Dry Dish"]),
];

/// `FILLER_NAMES[kind]`
pub fn filler_names(kind: i8) -> Option<&'static [&'static str]> {
    FILLER_NAMES.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n)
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
