//! Port of `demo/src/content/creatures.ts`.
//!
//! THE CREATURE REGISTRY: the enemy kinds, where they live and what they drop (models: render/bake/creatures.ts).

use canon::Canon;

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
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
    #[canon(flag)]
    pub night: bool,
    /** only out by day */
    #[canon(flag)]
    pub day: bool,
    /** how common, relative to the others in its biome */
    pub weight: f64,
}

/// An entry with what every enemy kind must say; `night` and `day` are left out.
const fn def(id: &'static str, name: &'static str, plural: &'static str, icon: &'static str, biomes: &'static [&'static str], drops: &'static str, weight: f64) -> EnemyKind {
    EnemyKind { id, name, plural, icon, biomes, drops, night: false, day: false, weight }
}

pub static ENEMIES: &[EnemyKind] = &[
    def("knoblin", "Knoblin", "Knoblins", "♞", &["plains", "forest", "badlands", "dungeon"], "rupees", 5.0),
    def("snapjaw", "Snapjaw", "Snapjaws", "≋", &["lake", "beach", "flooded"], "rupees", 4.0),
    EnemyKind { night: true, ..def("frostmite", "Frostmite", "Frostmites", "❄", &["snow"], "arrows", 2.0) },
    def("knoblin", "Snow Knoblin", "Snow Knoblins", "♞", &["snow"], "rupees", 3.0),
    EnemyKind { day: true, ..def("dustling", "Dustling", "Dustlings", "☼", &["desert", "badlands"], "bombs", 3.0) },
    def("rockback", "Sand Rockback", "Sand Rockbacks", "◭", &["desert"], "bombs", 2.0),
    def("rockback", "Rockback", "Rockbacks", "◭", &["mountain", "crystal", "magma"], "bombs", 4.0),
    def("bat", "Cave Bat", "Cave Bats", "⌄", &["cavern", "flooded", "crystal", "magma", "cave", "dungeon"], "rupees", 4.0),
    def("puff", "Cloud Puff", "Cloud Puffs", "☁", &["sky"], "arrows", 4.0),
    def("knoblin", "Castle Guard", "Castle Guards", "♞", &["castle"], "arrows", 5.0),
    EnemyKind { night: true, ..def("wisp", "Wisp", "Wisps", "✧", &["*"], "rupees", 1.5) },
    def("pinjata", "Pinjata Poosheen", "Pinjata Poosheens", "♛", &["*"], "rupees", 0.3),
];
