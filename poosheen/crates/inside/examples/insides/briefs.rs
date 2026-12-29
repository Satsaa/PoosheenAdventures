//! Things a world would ask for.

use content::{Content, Why};
use core_::{Dir8, Point};
use pa_inside::{Brief, Entrance, Mouth};

/// Names of briefs that [`brief`] knows.
pub const ALL: [&str; 20] = [
    "dungeon", "temple", "castle", "tower", "crypt", "ruin", "wing", "road", "cell", "cave",
    "tunnel", "den", "great", "sea", "hole", "house", "family", "shop", "inn", "books",
];

pub fn brief(content: &Content, name: &str, seed: u64) -> Brief {
    let n = seed as usize;
    let place = |p: &str| {
        content
            .places
            .find(p)
            .unwrap_or_else(|| panic!("no place {p}"))
    };
    let can = |a: &[&str]| {
        a.iter()
            .filter_map(|a| content.abilities.find(a))
            .collect::<Vec<_>>()
    };
    let thing = |t: &str| {
        content
            .things
            .find(t)
            .unwrap_or_else(|| panic!("no thing {t}"))
    };
    let exit = |x: i32, mouth: Mouth, first: bool| Entrance {
        at: Point::new(x, 0),
        field: 0,
        facing: Dir8::S,
        mouth,
        first,
    };
    let treasures = [
        "hook",
        "swim-ring",
        "maple-leaf",
        "hammer",
        "lantern",
        "gloves",
        "fire-rod",
        "shovel",
        "bomb",
        "ocarina",
        "sword",
        "slingshot",
    ];
    let around = [
        vec!["wooded", "grass"],
        vec!["hot", "dry"],
        vec!["cold", "high"],
        vec!["sand", "dry"],
        vec!["shore", "water"],
        vec!["magic", "high"],
        vec!["grass", "path"],
    ];
    let mut b = match name {
        "dungeon" | "temple" | "castle" | "tower" | "crypt" | "ruin" => {
            let mut b = Brief::new(place(name), Why::Progress);
            b.holds = vec![thing(treasures[n % treasures.len()]), thing("heart-piece")];
            b.have = can(&["cut", "lift"][..n % 3]);
            b
        }
        "wing" => {
            let mut b = Brief::new(place("temple"), Why::Quest);
            b.holds = vec![thing("heart-piece")];
            b.have = can(&["cut", "grapple", "light"]);
            b.entrances.push(exit(20, Mouth::Door, false));
            b
        }
        "road" => {
            let mut b = Brief::new(place("ruin"), Why::Passage);
            b.entrances.push(exit(40, Mouth::Door, true));
            b
        }
        "cell" => Brief::new(place("ruin"), Why::Secret),
        "cave" => Brief::new(
            place("cave"),
            [Why::Secret, Why::Refuge, Why::Quest, Why::Home][n % 4],
        ),
        "tunnel" => {
            let mut b = Brief::new(place("cave"), Why::Passage);
            b.entrances.push(exit(30, Mouth::Door, true));
            b.have = can(&["glide"]);
            b
        }
        "den" => {
            let mut b = Brief::new(place("cave"), Why::Lair);
            b.holds = vec![thing("odd-trinket")];
            b.threat = 0.7;
            b
        }
        "great" => {
            let mut b = Brief::new(place("great-cave"), Why::Progress);
            b.holds = vec![thing(treasures[n % treasures.len()])];
            b.entrances.push(exit(30, Mouth::Hole { lift: true }, true));
            b
        }
        "sea" => {
            let mut b = Brief::new(place("sea-cave"), Why::Secret);
            b.entrances[0].mouth = Mouth::Dive;
            b.have = can(&["float", "dive"]);
            b.tags = vec!["shore".into()];
            b
        }
        "hole" => {
            let mut b = Brief::new(place("cave"), Why::Secret);
            b.entrances = vec![
                exit(0, Mouth::Hole { lift: false }, true),
                exit(12, Mouth::Door, false),
            ];
            b
        }
        _ => {
            let (p, why) = match name {
                "shop" => ("shop", Why::Trade),
                "inn" => ("inn", Why::Trade),
                "books" => ("hall-of-books", Why::Home),
                _ => (
                    ["house", "workshop"][n % 2 * usize::from(name == "house")],
                    Why::Home,
                ),
            };
            let mut b = Brief::new(place(p), why);
            b.threat = 0.0;
            b.plot = match n % 4 {
                _ if matches!(name, "inn" | "books") => vec![(0, 0, 18, 14)],
                0 => vec![(0, 0, 12, 9)],
                1 => vec![(0, 0, 15, 7), (0, 7, 8, 6)],
                2 => vec![(0, 0, 9, 13)],
                _ => vec![(0, 0, 14, 12)],
            };
            b
        }
    };
    b.tags
        .extend(around[n % around.len()].iter().map(|s| (*s).to_owned()));
    b
}
