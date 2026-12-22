//! What both examples ask for, and rooms as text.

use content::{Content, Trigger};
use core_::{Point, Rng};
use pa_graph::puzzle::{Ask, Ground, Puzzle, Room};

const ROOMS: [&str; 5] = [
    "######G########\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
    "############\n#..........#\n#..........#\n#..........#\n#..........#\nI..........G\n#..........#\n#..........#\n#..........#\n############",
    "#########G###\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#####I#######",
    "##################\n#................#\n#................#\n#................#\n#................#\nO................G\n#................#\n#................#\n#................#\n#................#\n########I#########",
    "###############\n#.............#\n#.............#\n#......G......#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
];

pub fn asked(content: &Content, seed: u64) -> (Room, Ask, Rng) {
    let rng = Rng::new(seed);
    let mut r = rng.fork("ask");
    let have = content.abilities.iter().filter(|_| r.chance(0.4));
    let ask = Ask {
        have: have.map(|a| a.0).collect(),
        maybe: vec![],
        difficulty: r.unit() as f32,
        theme: vec![],
        effort: None,
    };
    (Room::parse(ROOMS[seed as usize % ROOMS.len()]), ask, rng)
}

pub fn text(p: &Puzzle, content: &Content) -> String {
    let mut rows: Vec<Vec<char>> = (0..p.room.h)
        .map(|y| {
            (0..p.room.w)
                .map(|x| match p.room.at(Point::new(x, y)) {
                    Ground::Wall => '#',
                    Ground::Floor => '.',
                    Ground::Void => ' ',
                    Ground::Liquid => '~',
                    Ground::Ledge => '^',
                    Ground::Cliff => '%',
                })
                .collect()
        })
        .collect();
    let mut keys = Vec::new();
    for part in &p.parts {
        let t = &content.things[part.thing];
        let c = if t.solid && part.group == 63 && t.mechanism.is_none() {
            if t.low { '=' } else { '#' }
        } else {
            let c = (b'a' + keys.len().min(25) as u8) as char;
            let what: Vec<String> = [
                part.hears
                    .map(|(n, on)| format!("{} {n}", if on { "on" } else { "off" })),
                part.tells.map(|n| format!("gives {n}")),
                (!part.shows.is_empty()).then(|| format!("shows {:?}", part.shows)),
                t.mechanism
                    .as_ref()
                    .filter(|m| m.ordered)
                    .map(|_| format!("sign {}", part.mark)),
                part.firm.then(|| "holds".to_owned()),
                part.set.then(|| "set".to_owned()),
                t.mechanism.as_ref().and_then(|m| {
                    m.on.iter().find_map(|t| match t {
                        Trigger::Weight(w) => Some(format!("weight {w}")),
                        _ => None,
                    })
                }),
            ]
            .into_iter()
            .flatten()
            .collect();
            keys.push(format!("{c} {} ({})", t.name, what.join(", ")));
            c
        };
        for q in part.tiles.iter().chain([&part.at]) {
            if rows[q.y as usize][q.x as usize] != '~' || part.tiles.len() < 5 {
                rows[q.y as usize][q.x as usize] = c;
            }
        }
    }
    rows[p.room.entrance.y as usize][p.room.entrance.x as usize] = 'I';
    let g = &mut rows[p.room.goal.y as usize][p.room.goal.x as usize];
    if *g == '.' || *g == '^' {
        *g = 'G';
    }
    let map: Vec<String> = rows.iter().map(|r| r.iter().collect()).collect();
    let have: Vec<_> = p
        .have
        .iter()
        .map(|a| content.abilities[*a].name.as_str())
        .collect();
    let r = &p.proof;
    let mut out = format!(
        "with {}\n{}\n{}\n",
        have.join(", "),
        map.join("\n"),
        keys.join("; ")
    );
    for (i, l) in p.solution(content).iter().enumerate() {
        out += &format!("  {}. {l}\n", i + 1);
    }
    out + &format!(
        "twists: {}\nworth {:.1}, {} steps (obvious {}, fails {:.0}%), again {}, undone {}, luck {:.0}%, {} states\n",
        p.twists.join(" > "),
        p.worth,
        r.steps,
        r.obvious,
        r.fooled * 100.0,
        r.again,
        r.undone,
        r.luck * 100.0,
        r.states
    )
}
