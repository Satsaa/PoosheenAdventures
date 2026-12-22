//! A gallery of puzzle rooms: `cargo run -p pa_graph --example puzzles -- [first seed] [how many]`. Prints each
//! with its solution and writes `out/puzzles-<seed>.png`, four to a row. With `survey` and a number it tells
//! instead what becomes of that many rooms.

use content::{Content, Effect};
use core_::{Dir8, Point, Rng};
use graph::puzzle::{Ask, Ground, Kit, Puzzle, Room, SKETCHES};
use pa_graph as graph;
use std::collections::BTreeMap;
use std::time::Instant;

const ROOMS: [&str; 4] = [
    "######G########\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
    "############\n#..........#\n#..........#\n#..........#\n#..........#\nI..........G\n#..........#\n#..........#\n#..........#\n############",
    "#########G###\n#......#....#\n#......#....#\n#......#....#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#####I#######",
    "##################\n#................#\n#................#\n#................#\n#................#\nO................G\n#................#\n#................#\n#................#\n#................#\n#................#\n########I#########",
];

/// What becomes of many sketches, and how long they take.
fn survey(kit: &Kit, content: &Content, many: u64) {
    let mut tally: BTreeMap<String, (u32, f64)> = BTreeMap::new();
    let mut parts: BTreeMap<&str, u32> = BTreeMap::new();
    let (mut rooms, mut time, mut worst) = (0, 0.0, 0.0f64);
    let (mut steps, mut luck, mut turned) = (Vec::new(), 0.0, 0);
    for seed in 0..many {
        let (room, ask, rng) = asked(content, seed);
        for i in 0..SKETCHES {
            let clock = Instant::now();
            let r = kit.sketch(&room, &ask, rng.nth(i));
            let t = clock.elapsed().as_secs_f64() * 1e3;
            let e = tally
                .entry(r.map_or_else(|d| format!("{d:?}"), |_| "good".into()))
                .or_default();
            *e = (e.0 + 1, e.1 + t);
        }
        let clock = Instant::now();
        let p = kit.compose(&room, &ask, &rng);
        let t = clock.elapsed().as_secs_f64() * 1e3;
        time += t;
        worst = worst.max(t);
        if let Some(p) = p {
            rooms += 1;
            steps.push(p.proof.steps);
            luck += p.proof.luck;
            turned += u32::from(p.parts.iter().any(|x| x.hears.is_some_and(|h| !h.1)));
            let mut names: Vec<&str> = p
                .parts
                .iter()
                .map(|x| content.things[x.thing].name.as_str())
                .collect();
            names.sort_unstable();
            names.dedup();
            names
                .into_iter()
                .for_each(|n| *parts.entry(n).or_default() += 1);
        }
    }
    for (k, (n, t)) in tally {
        println!("{n:6} {k:22} {:.2} ms each", t / f64::from(n));
    }
    steps.sort_unstable();
    println!(
        "{rooms} of {many} rooms, {:.1} ms each, {worst:.1} ms at worst",
        time / many as f64
    );
    println!(
        "steps {:?}, luck {:.2}",
        (1..10)
            .map(|i| steps[steps.len() * i / 10])
            .collect::<Vec<_>>(),
        luck / rooms as f32
    );
    println!("{turned} with one signal opening and shutting\n{parts:?}");
}

fn asked(content: &Content, seed: u64) -> (Room, Ask, Rng) {
    let rng = Rng::new(seed);
    let mut r = rng.fork("ask");
    let have = content
        .abilities
        .iter()
        .filter(|_| r.chance(0.45))
        .map(|a| a.0)
        .collect();
    let ask = Ask {
        have,
        difficulty: r.unit() as f32,
        ..Ask::default()
    };
    (Room::parse(ROOMS[seed as usize % ROOMS.len()]), ask, rng)
}

fn main() {
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut args = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<u64>().ok());
    let first = args.next().unwrap_or(0);
    let many = args.next().unwrap_or(8);
    let kit = Kit::new(&content);
    if std::env::args().any(|a| a == "survey") {
        return survey(&kit, &content, first.max(1));
    }
    let mut shown = Vec::new();
    for seed in first..first + many {
        let (room, ask, rng) = asked(&content, seed);
        let clock = Instant::now();
        let puzzle = kit.compose(&room, &ask, &rng);
        let took = clock.elapsed();
        println!("== {seed}: difficulty {:.2}, {took:?}", ask.difficulty);
        let Some(p) = puzzle else {
            println!("nothing fits");
            continue;
        };
        let names: Vec<&str> = p
            .have
            .iter()
            .map(|a| content.abilities[*a].name.as_str())
            .collect();
        println!("with {}", names.join(", "));
        println!("{}", text(&p, &content));
        for (i, s) in p.solution(&content).iter().enumerate() {
            println!("{:3}. {s}", i + 1);
        }
        println!(
            "{} steps, {} states, {:.0}% dead, {:.0}% by luck\n",
            p.proof.steps,
            p.proof.states,
            p.proof.dead * 100.0,
            p.proof.luck * 100.0
        );
        shown.push(p);
    }
    std::fs::create_dir_all("out").expect("a folder to write to");
    let path = format!("out/puzzles-{first}.png");
    std::fs::write(&path, gallery(&shown, &content)).expect("writing the picture");
    println!("{path}");
}

/// The room in letters, with a key to them.
fn text(p: &Puzzle, content: &Content) -> String {
    let mut rows: Vec<Vec<char>> = (0..p.room.h)
        .map(|y| {
            (0..p.room.w)
                .map(|x| match p.room.at(Point::new(x, y)) {
                    Ground::Wall => '#',
                    Ground::Floor => '.',
                    Ground::Void => ' ',
                    Ground::Liquid => '~',
                })
                .collect()
        })
        .collect();
    let mut put = |q: Point, c: char| rows[q.y as usize][q.x as usize] = c;
    put(p.room.entrance, 'I');
    put(p.room.goal, 'G');
    let mut letters: BTreeMap<u16, char> = BTreeMap::new();
    for part in &p.parts {
        let next = (b'a' + letters.len() as u8) as char;
        let c = *letters.entry(part.thing.index).or_insert(next);
        let c = if part.firm { c.to_ascii_uppercase() } else { c };
        part.tiles.iter().for_each(|t| put(*t, c));
        put(part.at, c);
    }
    let mut out: Vec<String> = rows.into_iter().map(|r| r.into_iter().collect()).collect();
    for (t, c) in letters {
        let r = content::Ref::new(t);
        out.push(format!("  {c} {}", content.things[r].name));
    }
    for part in p
        .parts
        .iter()
        .filter(|p| p.hears.is_some() || p.tells.is_some())
    {
        out.push(format!(
            "  {} at {},{} hears {:?} tells {:?} turn {}",
            content.things[part.thing].name,
            part.at.x,
            part.at.y,
            part.hears.map(|h| h.0),
            part.tells,
            part.turn
        ));
    }
    out.join("\n")
}

const T: i32 = 20;

struct Canvas {
    w: i32,
    h: i32,
    px: Vec<[u8; 3]>,
}

impl Canvas {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        for y in y.max(0)..(y + h).min(self.h) {
            for x in x.max(0)..(x + w).min(self.w) {
                self.px[(y * self.w + x) as usize] = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
            }
        }
    }
    fn disc(&mut self, x: i32, y: i32, r: i32, c: u32) {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    self.rect(x + dx, y + dy, 1, 1, c);
                }
            }
        }
    }
    fn line(&mut self, x: i32, y: i32, dx: i32, dy: i32, n: i32, c: u32) {
        for i in 0..n {
            self.rect(x + dx * i, y + dy * i, 2, 2, c);
        }
    }
}

fn gallery(all: &[Puzzle], content: &Content) -> Vec<u8> {
    let cols = 4.min(all.len().max(1));
    let (cw, ch) = (18 * T + 14, 13 * T);
    let rows = all.len().div_ceil(cols).max(1);
    let mut c = Canvas {
        w: cols as i32 * cw,
        h: rows as i32 * ch,
        px: Vec::new(),
    };
    c.px = vec![[24, 20, 32]; (c.w * c.h) as usize];
    for (i, p) in all.iter().enumerate() {
        let (ox, oy) = ((i % cols) as i32 * cw + 6, (i / cols) as i32 * ch + 6);
        room(&mut c, p, content, ox, oy);
    }
    png(&c)
}

/// Colors of the signals, so that one sees what is wired to what.
const WIRES: [u32; 6] = [0xff5050, 0x40a0ff, 0xffd040, 0x60e070, 0xd070ff, 0xff9040];

fn room(c: &mut Canvas, p: &Puzzle, content: &Content, ox: i32, oy: i32) {
    for y in 0..p.room.h {
        for x in 0..p.room.w {
            let q = Point::new(x, y);
            let color = match p.room.at(q) {
                Ground::Wall => 0x5a5068,
                Ground::Floor => 0xc8b890,
                Ground::Void => 0x100c18,
                Ground::Liquid => 0x3070c0,
            };
            c.rect(ox + x * T, oy + y * T, T - 1, T - 1, color);
        }
    }
    let mark = |c: &mut Canvas, q: Point, color| {
        c.rect(ox + q.x * T, oy + q.y * T, T - 1, T - 1, color);
    };
    mark(c, p.room.entrance, 0x70c070);
    mark(c, p.room.goal, 0xffe060);
    for part in &p.parts {
        let thing = &content.things[part.thing];
        let m = thing.mechanism.as_ref();
        let does = |f: &dyn Fn(&Effect) -> bool| m.is_some_and(|m| m.does.iter().any(f));
        let wire = part.hears.map(|h| h.0).or(part.tells);
        let wire = wire.map_or(0x303038, |w| WIRES[w as usize % WIRES.len()]);
        for t in part.tiles.iter().filter(|_| part.hears.is_some()) {
            c.rect(ox + t.x * T + 7, oy + t.y * T + 7, 5, 5, wire);
        }
        let (x, y) = (ox + part.at.x * T, oy + part.at.y * T);
        let (mx, my) = (x + T / 2 - 1, y + T / 2 - 1);
        if does(&|e| matches!(e, Effect::Crumbles { .. })) {
            c.rect(
                x + 1,
                y + 1,
                T - 3,
                T - 3,
                if part.firm { 0xa89870 } else { 0x907058 },
            );
            c.line(x + 4, y + 4, 1, 1, 8, 0x605040);
        } else if does(&|e| matches!(e, Effect::Opens)) || thing.gate.is_some() {
            for i in 0..4 {
                c.rect(x + 2 + i * 4, y + 1, 2, T - 3, wire);
            }
        } else if does(&|e| matches!(e, Effect::Slides(_))) {
            c.rect(x + 2, y + 2, T - 5, T - 5, 0x8080a0);
            c.rect(x + 5, y + 5, T - 11, T - 11, 0xa0a0c0);
        } else if does(&|e| matches!(e, Effect::Carried(_))) {
            c.disc(mx, my, 6, 0xb05030);
            c.disc(mx, my, 3, 0x502010);
        } else if does(&|e| matches!(e, Effect::Launches(_))) {
            for d in Dir8::CARDINAL {
                let (dx, dy) = d.delta();
                c.disc(mx + dx * 5, my + dy * 5, 3, 0xff80c0);
            }
            c.disc(mx, my, 3, 0xffff80);
        } else if does(&|e| matches!(e, Effect::Reflects)) {
            c.rect(x + 1, y + 1, T - 3, T - 3, 0x90a0a8);
            // As it stands: a stroke like a slash when set.
            let (sx, dx) = if part.set {
                (x + T - 5, -1)
            } else {
                (x + 3, 1)
            };
            c.line(sx, y + 3, dx, 1, 12, 0xffffff);
        } else if does(&|e| matches!(e, Effect::Shines)) {
            c.disc(mx, my, 6, 0xfff080);
            let (dx, dy) = part.facing.delta();
            c.line(mx, my, dx, dy, 14, 0xffffff);
        } else if does(&|e| matches!(e, Effect::Tells)) {
            c.rect(x + 3, y + 5, T - 7, T - 10, 0xe0e0d0);
        } else if m.is_some_and(|m| {
            m.on.iter()
                .any(|t| matches!(t, content::Trigger::Weight(_)))
        }) {
            c.rect(x + 2, y + 2, T - 5, T - 5, 0x404048);
            c.rect(x + 4, y + 4, T - 9, T - 9, wire);
        } else if part.tells.is_some() {
            c.disc(mx, my, 7, 0x202028);
            c.disc(mx, my, 5, wire);
            for i in 0..i32::from(part.turn) {
                c.rect(x + 2 + i * 4, y + T - 4, 2, 2, 0x000000);
            }
        } else if part.hears.is_none() {
            c.disc(mx, my, 6, 0x705030);
        }
    }
}

/// Bits as deflate wants them.
#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    hold: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.hold |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.hold as u8);
            self.hold >>= 8;
            self.n -= 8;
        }
    }
    /// A symbol of the fixed code, most significant bit first.
    fn symbol(&mut self, s: u32) {
        let (code, n) = match s {
            0..=143 => (0x30 + s, 8),
            144..=255 => (0x190 + s - 144, 9),
            256..=279 => (s - 256, 7),
            _ => (0xc0 + s - 280, 8),
        };
        self.put(code.reverse_bits() >> (32 - n), n);
    }
}

/// Flat pictures are mostly the row above again, so looking there and just before is all it does.
fn deflate(raw: &[u8], row: usize) -> Vec<u8> {
    let mut b = Bits::default();
    b.put(0b011, 3);
    let mut i = 0;
    while i < raw.len() {
        let run = |d: usize| {
            if d > i || d > 32768 {
                return 0;
            }
            (0..(raw.len() - i).min(258))
                .take_while(|k| raw[i + k] == raw[i + k - d])
                .count()
        };
        let (n, d) = [(run(3), 3), (run(row), row)]
            .into_iter()
            .max()
            .unwrap_or((0, 1));
        // Only the length with a code of its own, and lengths up to ten, which need no more bits.
        let n = if n >= 258 { 258 } else { n.min(10) };
        if n < 3 {
            b.symbol(u32::from(raw[i]));
            i += 1;
            continue;
        }
        b.symbol(if n == 258 { 285 } else { 254 + n as u32 });
        let d = d as u32 - 1;
        let (code, extra) = if d < 4 {
            (d, 0)
        } else {
            let top = d.ilog2();
            (2 * top + (d >> (top - 1) & 1), top - 1)
        };
        b.put(code.reverse_bits() >> 27, 5);
        b.put(d & ((1 << extra) - 1), extra);
        i += n;
    }
    b.symbol(256);
    b.put(0, 7);
    b.out
}

fn png(c: &Canvas) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in c.px.chunks(c.w as usize) {
        raw.push(0);
        row.iter().for_each(|p| raw.extend(p));
    }
    let mut z = vec![0x78, 1];
    z.extend(deflate(&raw, c.w as usize * 3 + 1));
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + u32::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc = u32::MAX;
        for x in kind.iter().chain(data) {
            crc ^= u32::from(*x);
            for _ in 0..8 {
                crc = crc >> 1 ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
            }
        }
        out.extend(kind);
        out.extend(data);
        out.extend((!crc).to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend((c.w as u32).to_be_bytes());
    head.extend((c.h as u32).to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}
