//! Puzzle rooms as text: `cargo run -p pa_graph --example puzzles -- [first seed] [how many]`, each with its
//! solution, or `survey N` for how N of them turn out.

use content::{Content, Trigger};
use core_::{Point, Rng};
use pa_graph::puzzle::{Ask, Ground, Kit, Puzzle, Room};
use std::collections::BTreeMap;
use std::time::Instant;

const ROOMS: [&str; 5] = [
    "######G########\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
    "############\n#..........#\n#..........#\n#..........#\n#..........#\nI..........G\n#..........#\n#..........#\n#..........#\n############",
    "#########G###\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#####I#######",
    "##################\n#................#\n#................#\n#................#\n#................#\nO................G\n#................#\n#................#\n#................#\n#................#\n########I#########",
    "###############\n#.............#\n#.............#\n#......G......#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
];

fn asked(content: &Content, seed: u64) -> (Room, Ask, Rng) {
    let rng = Rng::new(seed);
    let mut r = rng.fork("ask");
    let have = content.abilities.iter().filter(|_| r.chance(0.4));
    let ask = Ask {
        have: have.map(|a| a.0).collect(),
        maybe: vec![],
        difficulty: r.unit() as f32,
        theme: vec![],
    };
    (Room::parse(ROOMS[seed as usize % ROOMS.len()]), ask, rng)
}

fn survey(kit: &Kit, content: &Content, many: u64) {
    let (mut made, mut worst, mut total) = (0, 0.0f64, 0.0);
    let mut twists: BTreeMap<String, u32> = BTreeMap::new();
    let mut things: BTreeMap<String, u32> = BTreeMap::new();
    let mut hard = Vec::new();
    let mut worths = Vec::new();
    for seed in 0..many {
        let (room, ask, rng) = asked(content, seed);
        let start = Instant::now();
        let p = kit.compose(&room, &ask, &rng);
        let took = start.elapsed().as_secs_f64() * 1e3;
        total += took;
        worst = worst.max(took);
        let Some(p) = p else { continue };
        made += 1;
        for t in &p.twists {
            *twists.entry(t.clone()).or_default() += 1;
        }
        let mut kinds: Vec<_> = p.parts.iter().map(|p| p.thing).collect();
        kinds.sort();
        kinds.dedup();
        for t in kinds {
            *things.entry(content.things[t].name.clone()).or_default() += 1;
        }
        if ask.difficulty > 0.3 {
            hard.push((p.proof.luck, p.proof.fooled, p.proof.steps));
        }
        worths.push(p.worth);
    }
    println!(
        "{made} of {many}, {:.1} ms each, {worst:.1} at worst",
        total / many as f64
    );
    let n = hard.len() as f32;
    println!(
        "above 0.3: luck over 0.1 in {:.0}%, obvious plan fails in {:.0}%, steps {:.1}",
        100.0 * hard.iter().filter(|h| h.0 > 0.1).count() as f32 / n,
        100.0 * hard.iter().filter(|h| h.1 > 0.3).count() as f32 / n,
        hard.iter().map(|h| h.2 as f32).sum::<f32>() / n
    );
    worths.sort_by(f32::total_cmp);
    let d: Vec<f32> = (1..10).map(|i| worths[i * worths.len() / 10]).collect();
    println!("worth {d:.1?}\n{twists:?}\n{things:?}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let kit = Kit::new(&content);
    if args.first().is_some_and(|a| a == "survey") {
        return survey(&kit, &content, number(1, 500));
    }
    let first = number(0, 0);
    for seed in first..first + number(1, 16) {
        let (room, mut ask, rng) = asked(&content, seed);
        // Some tag to see more of.
        ask.theme.extend(args.get(2).map(|t| (t.clone(), 30.0)));
        match kit.compose(&room, &ask, &rng) {
            Some(p) => println!(
                "== {seed}, difficulty {:.2}\n{}",
                ask.difficulty,
                text(&p, &content)
            ),
            None => println!("== {seed}: nothing fits\n"),
        }
    }
}

fn text(p: &Puzzle, content: &Content) -> String {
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
