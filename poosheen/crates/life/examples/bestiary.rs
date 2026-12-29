//! Pictures of creatures, to be looked at.
//!
//! `bestiary <what> [folder] [--px 32] [--times 2] [--seed 1] [--only a,b] [--many 8] [--tags cold,open]
//! [--clip walk] [--rank enemy]`
//!
//! Content is read from the folder that `CONTENT` names, or else from that of the workspace.
//!
//! What: `plans` (a row for each body plan), `regions` (ten countries, each species with members and
//! relatives), `ranks` (critter to boss at their own size), `views` (from all sides), `clips` (strips),
//! `attacks` (whole attacks), `sleep` (eyes open and shut), `breeds`, `folk`, `bosses` and `minibosses` (each phase),
//! `lineup` (many of them side by side), `bare` (great ones with the largest smooth patches, ringed), `blows` (three
//! drawings of each attack of a great one), `asked` (each entry of `--with attacks/bite,coats/snow` on whatever plans can
//! have it: an attack as every other drawing from windup to recovery, all else as fronts of `--many`), `speed`, `costs` (what a drawing of a boss of each plan takes),
//! `compare` (`--with name:plan:rank:number:folder/feature,...`, which `views` knows as well: each one's head enlarged and the whole of it, named
//! after `--name`; a later run with other content cuts out the same place).

use art::preview::{Canvas, Lamp, Rgb, Sky};
use art::{Baker, Bitmap, Palette};
use content::{Content, Hour, Kind, Model, Role, Set};
use core_::Rng;
use core_::geom::Dir8;
use pa_life::{Asks, Circumstances, Creature, Species, judge, region};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

struct Args {
    what: String,
    out: PathBuf,
    px: u16,
    times: usize,
    seed: u64,
    only: Vec<String>,
    many: u64,
    tags: Vec<String>,
    night: bool,
    /// Of `clips`, only this one.
    clip: Option<String>,
    /// Of `views` and `clips`.
    rank: Role,
    /// Of `asked`: folder and name.
    with: Vec<String>,
    /// Of `compare`: which of the pictures these are.
    name: String,
}

fn args() -> Args {
    let mut words = std::env::args().skip(1);
    let mut a = Args {
        what: words.next().unwrap_or_else(|| "plans".into()),
        out: PathBuf::from("out/life"),
        px: 32,
        times: 2,
        seed: 1,
        only: Vec::new(),
        many: 8,
        tags: Vec::new(),
        night: false,
        clip: None,
        rank: Role::Enemy,
        with: Vec::new(),
        name: "now".into(),
    };
    let list = |s: String| s.split(',').map(str::to_owned).collect();
    while let Some(w) = words.next() {
        let mut next = || words.next().expect("a value after the option");
        match w.as_str() {
            "--px" => a.px = next().parse().expect("pixels a tile"),
            "--times" => a.times = next().parse().expect("a whole number"),
            "--seed" => a.seed = next().parse().expect("a whole number"),
            "--many" => a.many = next().parse().expect("a whole number"),
            "--only" => a.only = list(next()),
            "--tags" => a.tags = list(next()),
            "--with" => a.with = list(next()),
            "--clip" => a.clip = Some(next()),
            "--rank" => {
                a.rank = match next().as_str() {
                    "critter" => Role::Critter,
                    "enemy" => Role::Enemy,
                    "miniboss" => Role::Miniboss,
                    "boss" => Role::Boss,
                    what => panic!("no rank called {what}"),
                }
            }
            "--name" => a.name = next(),
            "--night" => a.night = true,
            _ => a.out = w.into(),
        }
    }
    a
}

/// Countries as the land has them, with the color of their ground.
const LANDS: [(&str, &[&str], Rgb); 12] = [
    ("meadow", &["open", "settled"], [0.42, 0.66, 0.31]),
    ("forest", &["forest", "trees"], [0.27, 0.50, 0.30]),
    ("desert", &["dry", "hot", "open"], [0.88, 0.72, 0.45]),
    ("tundra", &["cold", "open"], [0.84, 0.90, 0.96]),
    ("marsh", &["wet", "bog"], [0.36, 0.44, 0.30]),
    ("mountain", &["high", "cold", "rocky"], [0.55, 0.53, 0.62]),
    ("beach", &["shore", "hot", "beach"], [0.94, 0.84, 0.62]),
    ("volcano", &["hot", "rocky", "fire"], [0.33, 0.24, 0.30]),
    ("cave", &["cave", "dark", "rocky"], [0.33, 0.30, 0.42]),
    ("lake", &["wet", "open", "water"], [0.30, 0.52, 0.72]),
    ("ruin", &["ruin", "dungeon", "dark"], [0.46, 0.43, 0.50]),
    ("taiga", &["forest", "cold", "trees"], [0.36, 0.50, 0.42]),
];

fn save(canvas: &Canvas, times: usize, path: &Path) {
    let file = BufWriter::new(File::create(path).expect("a file to write"));
    let mut e = png::Encoder::new(file, (canvas.w * times) as u32, (canvas.h * times) as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut w| w.write_image_data(&canvas.bytes(times)))
        .expect("a picture");
    println!("{}", path.display());
}

/// Land as it lies in the world by day: it recedes, whatever stands on it does not.
const DUSK: Rgb = [0.40, 0.42, 0.56];

/// Rows of drawings, each row on its own ground.
struct Sheet {
    rows: Vec<(Vec<Bitmap>, Rgb)>,
}

impl Sheet {
    const fn new() -> Self {
        Self { rows: Vec::new() }
    }

    fn row(&mut self, of: Vec<Bitmap>, ground: Rgb) {
        let ground = std::array::from_fn(|k| ground[k] * DUSK[k]);
        self.rows.push((of, ground));
    }

    fn draw(&self, palette: &Palette, px: u16, night: bool) -> Canvas {
        let gap = 6;
        let sizes: Vec<(i32, i32, i32)> = self
            .rows
            .iter()
            .map(|(r, _)| {
                let w =
                    r.iter().map(|b| i32::from(b.w) + gap).sum::<i32>() + gap + i32::from(px) / 2;
                let up = r.iter().map(|b| b.pivot.y).max().unwrap_or(0);
                let down = r
                    .iter()
                    .map(|b| i32::from(b.h) - b.pivot.y)
                    .max()
                    .unwrap_or(0);
                (w, up, down)
            })
            .collect();
        let w = sizes.iter().map(|s| s.0).max().unwrap_or(1);
        let h: i32 = sizes.iter().map(|s| s.1 + s.2 + gap).sum();
        let mut c = Canvas::new(w as usize, h as usize, [0.0; 3]);
        let mut y = 0;
        for ((_, ground), s) in self.rows.iter().zip(&sizes) {
            for j in y..y + s.1 + s.2 + gap {
                for i in 0..w {
                    let spot = ((i / 3 * 7919 + j / 2 * 104_729) ^ (i / 3 * j / 2 * 31)) % 23 == 0;
                    let shade = if spot && (i + j) % 3 != 0 { 0.92 } else { 1.0 };
                    c.pixels[(j * w + i) as usize] = ground.map(|v| v * shade);
                }
            }
            y += s.1 + s.2 + gap;
        }
        let mut lamps = Vec::new();
        let sky = if night { Sky::NIGHT } else { Sky::DAY };
        if night {
            let p = f32::from(px);
            for j in 0..=(h / i32::from(px) / 5) {
                for i in 0..=(w / i32::from(px) / 7) {
                    lamps.push(Lamp {
                        at: [(i as f32 * 7.0 + 3.0) * p, (j as f32 * 5.0 + 2.0) * p, p],
                        reach: p * 4.5,
                        color: [0.95, 0.66, 0.30],
                    });
                }
            }
        }
        c.light(&sky, &lamps);
        let mut y = 0;
        for ((row, _), s) in self.rows.iter().zip(&sizes) {
            let mut x = gap;
            for b in row {
                c.put(b, x + b.pivot.x, y + s.1 + gap / 2, palette, &sky, &lamps);
                x += i32::from(b.w) + gap;
            }
            y += s.1 + s.2 + gap;
        }
        c
    }
}

fn front(m: &Model, px: u16) -> Bitmap {
    Baker::new(m, px).bake("idle", 0, Dir8::S)
}

fn circumstances(tags: &[&str], rank: Role, threat: f32) -> Circumstances {
    Circumstances {
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        rank,
        threat,
        ..Circumstances::default()
    }
}

/// An entry somebody wants to see, by folder and name.
fn entry(of: &str, content: &Content) -> (&'static str, u16) {
    fn among<T: Kind>(set: &Set<T>, name: &str) -> Option<(&'static str, u16)> {
        let one = set.iter().find(|(_, n, _)| *n == name)?;
        Some((T::FOLDER, one.0.index))
    }
    let (folder, name) = of.split_once('/').expect("a folder and a name");
    match folder {
        "attacks" => among(&content.attacks, name),
        "coats" => among(&content.coats, name),
        "features" => among(&content.features, name),
        "showdowns" => among(&content.showdowns, name),
        _ => panic!("nothing to ask for in {folder}"),
    }
    .unwrap_or_else(|| panic!("no {of}"))
}

fn main() {
    let a = args();
    let root = std::env::var_os("CONTENT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
        PathBuf::from,
    );
    let content = Content::folder(&root).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let palette = Palette::new(&content.ramps);
    std::fs::create_dir_all(&a.out).expect("a folder to write to");
    let wanted = |n: &str| a.only.is_empty() || a.only.iter().any(|o| o == n);
    let rng = Rng::new(a.seed);
    let mut sheet = Sheet::new();
    let own: Vec<&str> = a.tags.iter().map(String::as_str).collect();
    let land = |rng: &mut Rng| {
        let l = LANDS[rng.below(LANDS.len())];
        if own.is_empty() {
            (l.1, l.2)
        } else {
            (&own[..], l.2)
        }
    };
    let plans = || content.plans.iter().filter(|(_, n, _)| wanted(n));
    let breeds = || content.breeds.iter().filter(|(_, n, _)| wanted(n));
    let mut name = a.what.clone();
    match a.what.as_str() {
        "plans" => {
            for (r, n, p) in plans() {
                let mut names = Vec::new();
                let row = (0..a.many)
                    .map(|i| {
                        let mut rng = rng.fork(n).nth(i);
                        // A country it can live in.
                        let mut l = land(&mut rng);
                        for _ in 0..30 {
                            if circumstances(l.0, Role::Enemy, 0.4).words().weigh(&p.fit) > 0.0 {
                                break;
                            }
                            l = land(&mut rng);
                        }
                        let c = circumstances(l.0, Role::Enemy, 0.4);
                        let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                        names.push(m.name.clone());
                        front(&m.model, a.px)
                    })
                    .collect();
                println!("{n}: {}", names.join(" | "));
                sheet.row(row, LANDS[0].2);
            }
        }
        "regions" => {
            for (n, tags, ground) in LANDS.iter().filter(|l| wanted(l.0)) {
                for (k, rank) in [Role::Enemy, Role::Critter].into_iter().enumerate() {
                    let mut c = circumstances(tags, rank, 0.4);
                    c.hour = (a.night).then_some(Hour::Night);
                    let mut row = Vec::new();
                    let mut names = Vec::new();
                    let many = if k == 0 { 4.0 } else { 2.0 };
                    for s in region(&c, many, rng.fork(n).nth(k as u64).next_u64(), &content) {
                        let members = if k == 0 { 2 } else { 1 };
                        let first = s.member(0, &content);
                        names.push(first.name.clone());
                        row.push(front(&first.model, a.px));
                        row.extend((1..members).map(|i| front(&s.member(i, &content).model, a.px)));
                        if k == 0
                            && let Some(v) = s.relative(&mut rng.fork(&first.name), &content)
                        {
                            row.push(front(&v.member(2, &content).model, a.px));
                        }
                    }
                    println!("{n} {rank:?}: {}", names.join(" | "));
                    sheet.row(row, *ground);
                }
            }
        }
        "variants" => {
            for (r, n, _) in plans() {
                let mut rng = rng.fork(n);
                let l = land(&mut rng);
                let c = circumstances(l.0, Role::Enemy, 0.5);
                let s = Species::new(r, &c, rng.next_u64(), &content);
                let mut row: Vec<_> = (0..3)
                    .map(|i| front(&s.member(i, &content).model, a.px))
                    .collect();
                let mut names = vec![s.member(0, &content).name];
                for (v, ..) in content.variants.iter() {
                    let m = s.varied(v, &content).member(0, &content);
                    names.push(m.name.clone());
                    row.push(front(&m.model, a.px));
                }
                println!("{n}: {}", names.join(" | "));
                sheet.row(row, l.1);
            }
        }
        "ranks" => {
            for (r, n, _) in plans() {
                let mut rng = rng.fork(n);
                let l = land(&mut rng);
                let seed = rng.next_u64();
                let row = [Role::Critter, Role::Enemy, Role::Miniboss, Role::Boss]
                    .into_iter()
                    .map(|rank| {
                        let c = circumstances(l.0, rank, 0.5);
                        let m = Species::new(r, &c, seed, &content).member(0, &content);
                        println!("{n} {rank:?}: {} ({:.1} tall)", m.name, m.tall);
                        front(&m.model, a.px)
                    })
                    .collect();
                sheet.row(row, l.1);
            }
        }
        "views" => {
            // One asked for: from all sides, then asleep, hurt, dazed and on its way.
            for asked in &a.with {
                let (m, _, ground) = one(asked, &a, &content);
                let baker = Baker::new(&m.model, a.px);
                let sides = (0..8).map(|v| baker.bake("idle", 0, Dir8::S.turn(-v)));
                sheet.row(sides.collect(), ground);
                let some = [("sleep", 0), ("hurt", 1), ("stunned", 0), ("walk", 0)];
                let some = some.into_iter().chain((1..5).map(|i| ("walk", i)));
                sheet.row(
                    some.map(|(c, f)| baker.bake(c, f, Dir8::S)).collect(),
                    ground,
                );
            }
            for (r, n, _) in plans().filter(|_| a.with.is_empty()) {
                let mut rng = rng.fork(n);
                let l = land(&mut rng);
                let c = circumstances(l.0, a.rank, 0.4);
                let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                let baker = Baker::new(&m.model, a.px);
                let row = (0..8)
                    .map(|v| baker.bake("idle", 0, Dir8::S.turn(-v)))
                    .collect();
                println!("{n}: {}", m.name);
                sheet.row(row, l.1);
            }
        }
        "clips" => {
            for (r, n, _) in plans() {
                let mut rng = rng.fork(n);
                let l = land(&mut rng);
                let c = circumstances(l.0, a.rank, 0.4);
                let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                strips(&mut sheet, &m, &a, l.1);
                name = format!("clips-{n}");
            }
            for (r, n, b) in breeds().filter(|_| !a.only.is_empty()) {
                let c = circumstances(&["open"], b.ranks[0], 0.4);
                let m =
                    Species::of_breed(r, &c, rng.fork(n).next_u64(), &content).member(0, &content);
                strips(&mut sheet, &m, &a, LANDS[0].2);
                name = format!("clips-{n}");
            }
        }
        "attacks" => {
            // Each attack once, by the first creature that does it: windup, strike, recovery.
            let mut had = Vec::new();
            let tries = plans().flat_map(|(r, n, p)| (0..24).map(move |i| (r, n, p, i)));
            for (r, n, p, i) in tries {
                let mut rng = rng.fork(n).nth(i);
                let l = land(&mut rng);
                let rank = [Role::Enemy, Role::Enemy, Role::Miniboss][i as usize % 3];
                let c = circumstances(l.0, rank, 0.5);
                if c.words().weigh(&p.fit) <= 0.0 {
                    continue;
                }
                let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                for s in &m.strikes {
                    if had.contains(&(s.name.clone(), r))
                        || had.iter().filter(|h| h.0 == s.name).count() > 1
                    {
                        continue;
                    }
                    had.push((s.name.clone(), r));
                    println!("{}: {}", s.name, m.name);
                    let baker = Baker::new(&m.model, a.px);
                    let clips = [&s.windup, &s.clip, &s.recover];
                    let row = clips.iter().flat_map(|c| baker.strip(c, Dir8::SE));
                    sheet.row(row.collect(), l.1);
                }
            }
        }
        "asked" => {
            for of in &a.with {
                let ask = entry(of, &content);
                for (r, n, p) in plans() {
                    let mut row = Vec::new();
                    let mut ground = LANDS[0].2;
                    for i in 0..a.many * 6 {
                        let mut rng = rng.fork(n).nth(i);
                        let l = land(&mut rng);
                        let mut c = circumstances(l.0, a.rank, 0.6);
                        if c.words().weigh(&p.fit) <= 0.0 {
                            continue;
                        }
                        c.asks = Asks([Some(ask), None]);
                        let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                        let had = m.from.iter().any(|f| (f.folder, f.entry) == ask);
                        let name = of.split_once('/').map(|x| x.1);
                        let blow = m.strikes.iter().find(|s| {
                            let known = content.attacks.iter().find(|x| Some(x.1) == name);
                            ask.0 == "attacks" && known.is_some_and(|x| x.2.name == s.name)
                        });
                        if let Some(s) = blow {
                            println!("{of}, {n}: {} ({:.1} tall)", m.name, m.tall);
                            let baker = Baker::new(&m.model, a.px);
                            let clips = [&s.windup, &s.clip, &s.recover];
                            let all = clips.iter().flat_map(|c| baker.strip(c, Dir8::SE));
                            sheet.row(all.step_by(2).collect(), l.1);
                            break;
                        }
                        if had && (row.len() as u64) < a.many {
                            println!("{of}, {n}: {}", m.name);
                            row.push(front(&m.model, a.px));
                            ground = l.1;
                        }
                    }
                    if !row.is_empty() {
                        sheet.row(row, ground);
                    }
                }
            }
        }
        "sleep" => {
            // Awake, asleep, hurt and dazed, four of each plan.
            for (r, n, _) in plans() {
                let mut row = Vec::new();
                for i in 0..a.many.min(4) {
                    let mut rng = rng.fork(n).nth(i);
                    let l = land(&mut rng);
                    let c = circumstances(l.0, Role::Enemy, 0.4);
                    let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                    let baker = Baker::new(&m.model, a.px);
                    let some = [("idle", 0), ("sleep", 0), ("hurt", 1), ("stunned", 0)];
                    row.extend(some.map(|(clip, f)| baker.bake(clip, f, Dir8::S)));
                }
                sheet.row(row, LANDS[0].2);
            }
        }
        "bare" => {
            let mut all = Vec::new();
            for (r, n, _) in plans() {
                for i in 0..a.many {
                    let mut rng = rng.fork(n).nth(i);
                    let l = land(&mut rng);
                    for rank in [Role::Miniboss, Role::Boss] {
                        let c = circumstances(l.0, rank, 0.5);
                        let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                        let forms = m.stage.iter().flat_map(|s| &s.forms);
                        let forms = forms.map(|f| f.as_ref().and_then(|f| m.model.formed(f)));
                        for (k, f) in forms.enumerate() {
                            let model = f.unwrap_or_else(|| m.model.clone());
                            for view in [Dir8::S, Dir8::SE] {
                                let bare = judge::bare(&model, a.px, view, &judge::SPARED);
                                let part = &model.parts[bare.part.min(model.parts.len() - 1)];
                                let what = format!(
                                    "{:4.1}% {:4.1} px: {n} {i} {rank:?} {k} {view:?}, {} {:?}, {}",
                                    bare.share * 100.0,
                                    bare.far,
                                    part.bone,
                                    part.shape,
                                    m.name
                                );
                                all.push((bare, what, model.clone(), view, l.1));
                            }
                        }
                    }
                }
            }
            all.sort_by(|a, b| b.0.share.total_cmp(&a.0.share));
            println!("{} drawings", all.len());
            for (_, what, ..) in &all {
                println!("{what}");
            }
            let worst: Vec<_> = all.iter().take(24).collect();
            for some in worst.chunks(6) {
                let row = some.iter().map(|(bare, _, model, view, _)| {
                    let mut b = Baker::new(model, a.px).bake("idle", 0, *view);
                    for k in 0..90 {
                        let (s, c) = (k as f32 * 4.0f32.to_radians()).sin_cos();
                        let at = |v: i32, by: f32| v + (by * bare.far).round() as i32;
                        let (x, y) = (at(bare.at.0, c), at(bare.at.1, s));
                        let (x, y) = (x + b.pivot.x, y + b.pivot.y);
                        if let Some(t) = b.get_mut(x, y) {
                            *t = art::Texel::default();
                        }
                    }
                    b
                });
                sheet.row(row.collect(), LANDS[0].2);
            }
        }
        "blows" => {
            for (r, n, _) in plans() {
                let mut rng = rng.fork(n);
                let l = land(&mut rng);
                let c = circumstances(l.0, a.rank, 0.5);
                let m = Species::new(r, &c, rng.next_u64(), &content).member(0, &content);
                let baker = Baker::new(&m.model, a.px);
                println!("{n}: {}", m.name);
                for s in m.strikes.iter().take(a.many as usize) {
                    println!("  {}", s.name);
                    let clips = [&s.windup, &s.clip, &s.recover].into_iter();
                    let clips = clips.filter_map(|c| Some((c, m.model.clips.get(c)?.frames / 2)));
                    let row = clips.map(|(c, f)| baker.bake(c, f, Dir8::SE));
                    sheet.row(row.collect(), l.1);
                }
            }
        }
        "compare" => return compare(&a, &content, &palette),
        "speed" => return speed(&content, &palette),
        "costs" => {
            for (r, n, _) in plans() {
                costs(r, n, &content);
            }
            return;
        }
        "breeds" => {
            for (r, n, b) in breeds() {
                for rank in &b.ranks {
                    let c = circumstances(&["open"], *rank, 0.4);
                    let s = Species::of_breed(r, &c, rng.fork(n).next_u64(), &content);
                    let mut names = Vec::new();
                    let row = (0..a.many)
                        .map(|i| {
                            let m = s.member(i, &content);
                            names.push(m.name.clone());
                            front(&m.model, a.px)
                        })
                        .collect();
                    println!("{n} {rank:?}: {}", names.join(" | "));
                    sheet.row(row, LANDS[0].2);
                    if !a.only.is_empty() {
                        let first = s.member(0, &content);
                        sheet.row(phases(&first, a.px), LANDS[0].2);
                        let baker = Baker::new(&first.model, a.px);
                        let all = (0..8)
                            .map(|v| baker.bake("idle", 0, Dir8::S.turn(-v)))
                            .collect();
                        sheet.row(all, LANDS[0].2);
                        let kin = s.variants(&content);
                        let kin = kin
                            .iter()
                            .map(|v| front(&v.member(1, &content).model, a.px));
                        sheet.row(kin.collect(), LANDS[0].2);
                    }
                }
            }
        }
        "folk" => {
            let folk: Vec<_> = breeds()
                .filter(|(.., b)| b.ranks.contains(&Role::Folk))
                .collect();
            let c = circumstances(&["open", "settled"], Role::Folk, 0.0);
            for j in 0..4 {
                let row = (0..a.many)
                    .filter_map(|i| {
                        let mut rng = rng.fork("folk").nth(j * 1000 + i);
                        let k = rng.weighted(folk.iter().map(|f| f64::from(f.2.fit.weight)))?;
                        let s = Species::of_breed(folk[k].0, &c, rng.next_u64(), &content);
                        Some(front(&s.member(i, &content).model, a.px))
                    })
                    .collect();
                sheet.row(row, LANDS[0].2);
            }
        }
        // Many great ones side by side, as they are first met: no two may be taken for each other.
        "lineup" => {
            for (k, rank) in [Role::Boss, Role::Miniboss].into_iter().enumerate() {
                for j in 0..3 {
                    let mut row = Vec::new();
                    for i in 0..a.many {
                        let mut rng = rng.fork("lineup").nth(j * 100 + i);
                        let l = land(&mut rng);
                        let c = circumstances(l.0, rank, 0.6);
                        let some: Vec<_> = plans()
                            .map(|(r, _, p)| (r, c.words().weigh(&p.fit)))
                            .collect();
                        let Some(k) = rng.weighted(some.iter().map(|s| s.1)) else {
                            continue;
                        };
                        let s = Species::new(some[k].0, &c, rng.next_u64(), &content);
                        let m = s.member(0, &content);
                        println!("{rank:?}: {} ({:.1} tall)", m.name, m.tall);
                        row.push(front(&m.model, a.px));
                    }
                    sheet.row(row, LANDS[(j as usize * 2 + k * 7) % LANDS.len()].2);
                }
            }
        }
        "bosses" | "minibosses" => {
            for i in 0..a.many {
                let mut rng = rng.fork("boss").nth(i);
                let l = land(&mut rng);
                let rank = if a.what == "bosses" {
                    Role::Boss
                } else {
                    Role::Miniboss
                };
                let c = circumstances(l.0, rank, 0.6);
                let some: Vec<_> = plans()
                    .map(|(r, _, p)| (r, c.words().weigh(&p.fit)))
                    .collect();
                let Some(k) = rng.weighted(some.iter().map(|s| s.1)) else {
                    continue;
                };
                let m = Species::new(some[k].0, &c, rng.next_u64(), &content).member(0, &content);
                sheet.row(phases(&m, a.px), l.1);
            }
        }
        what => panic!("nothing called {what}"),
    }
    save(
        &sheet.draw(&palette, a.px, a.night),
        a.times,
        &a.out.join(format!("{name}-{}.png", a.px)),
    );
}

/// A creature asked for as name:plan:rank:number:feature, whether it has that feature, and the color of its ground.
fn one(asked: &str, a: &Args, content: &Content) -> (Creature, bool, Rgb) {
    let of: Vec<&str> = asked.split(':').collect();
    let rank = match of[2] {
        "boss" => Role::Boss,
        "miniboss" => Role::Miniboss,
        "critter" => Role::Critter,
        _ => Role::Enemy,
    };
    let plan = content.plans.iter().find(|p| p.1 == of[1]).expect("a plan");
    let mut rng = Rng::new(a.seed)
        .fork(of[1])
        .nth(of[3].parse().expect("a number"));
    let l = LANDS[rng.below(LANDS.len())];
    let mut c = circumstances(l.1, rank, 0.6);
    if let Some(feature) = of.get(4) {
        c.asks = Asks([Some(entry(feature, content)), None]);
    }
    let m = Species::new(plan.0, &c, rng.next_u64(), content).member(0, content);
    let had = m
        .from
        .iter()
        .any(|f| Some((f.folder, f.entry)) == c.asks.0[0]);
    (m, had, l.2)
}

/// Some creatures one by one: all of it as large as in the game, and its head enlarged, for the same picture to be made
/// with other content. Asked for as name:plan:rank:number:feature.
fn compare(a: &Args, content: &Content, palette: &Palette) {
    let how = &a.name;
    let bare = |m: &Model| {
        let mut m = m.clone();
        m.marks.retain(|k| k.glint.is_none() && k.look.is_none());
        m
    };
    for asked in &a.with {
        let name = asked.split(':').next().expect("a name");
        let (m, had, ground) = one(asked, a, content);
        let b = front(&m.model, a.px);
        // Where its head was in the first of these pictures.
        let kept = a.out.join(format!("{}.at", name));
        let spot = std::fs::read_to_string(&kept).unwrap_or_else(|_| {
            let blind = front(&bare(&m.model), a.px);
            let [mut x, mut y] = [[i32::MAX, i32::MIN]; 2];
            for j in 0..i32::from(b.h) {
                for i in 0..i32::from(b.w) {
                    let at = (i - b.pivot.x, j - b.pivot.y);
                    let old = blind.get(at.0 + blind.pivot.x, at.1 + blind.pivot.y);
                    if b.get(i, j) != old {
                        x = [x[0].min(at.0), x[1].max(at.0)];
                        y = [y[0].min(at.1), y[1].max(at.1)];
                    }
                }
            }
            let eyes = m
                .model
                .marks
                .iter()
                .filter(|k| k.keep && (k.glint.is_some() || k.look.is_some()));
            let bones: Vec<&String> = eyes.map(|k| k.on.as_ref().unwrap_or(&k.bone)).collect();
            let wide = m.model.parts.iter().filter(|p| bones.contains(&&p.bone));
            let wide = wide.map(|p| match p.shape {
                content::model::Shape::Ball(r) => r,
                content::model::Shape::Egg(h) | content::model::Shape::Box(h, _) => h[0],
                _ => 0.0,
            });
            let wide = wide.fold(0.0, f32::max) * 2.0 * f32::from(a.px) * m.model.size;
            let s = format!(
                "{} {} {}",
                (x[0] + x[1]) / 2,
                (y[0] + y[1]) / 2,
                wide.round()
            );
            std::fs::write(&kept, &s).expect("a file to write");
            s
        });
        let n: Vec<i32> = spot
            .split(' ')
            .map(|v| v.parse().expect("a number"))
            .collect();
        println!("{}|{}|{}|{had}|{}x{}", name, m.name, n[2], b.w, b.h);
        let side = (n[2] * 3 / 2).max(24);
        let gap = side / 2 + 4;
        let (px, py) = (b.pivot.x + gap, b.pivot.y + gap);
        let mut sheet = Canvas::new(
            (i32::from(b.w) + gap * 2) as usize,
            (i32::from(b.h) + gap * 2) as usize,
            std::array::from_fn(|k| ground[k] * DUSK[k]),
        );
        let sky = if a.night { Sky::NIGHT } else { Sky::DAY };
        sheet.light(&sky, &[]);
        sheet.put(&b, px, py, palette, &sky, &[]);
        let cut = |x: i32, y: i32, w: i32, h: i32| {
            let mut c = Canvas::new(w as usize, h as usize, [0.0; 3]);
            for j in 0..h {
                for i in 0..w {
                    let (x, y) = ((x + i).max(0) as usize, (y + j).max(0) as usize);
                    let from = x.min(sheet.w - 1) + y.min(sheet.h - 1) * sheet.w;
                    c.pixels[(i + j * w) as usize] = sheet.pixels[from];
                }
            }
            c
        };
        let file = |what: &str| a.out.join(format!("{}-{how}-{what}.png", name));
        let head = cut(px + n[0] - side / 2, py + n[1] - side / 2, side, side);
        save(&head, (480 / side).max(1) as usize, &file("head"));
        let edge = gap - 6;
        let (w, h) = (i32::from(b.w) + 12, i32::from(b.h) + 12);
        save(&cut(edge, edge, w, h), 1, &file("whole"));
    }
}

/// How long things take, on one thread.
fn speed(content: &Content, palette: &Palette) {
    let time = |what: &str, n: u32, mut each: Box<dyn FnMut(u64) + '_>| {
        let start = std::time::Instant::now();
        (0..u64::from(n)).for_each(&mut each);
        println!(
            "{what}: {:.3} ms",
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(n)
        );
    };
    let plans: Vec<_> = content.plans.iter().map(|p| p.0).collect();
    for rank in [Role::Enemy, Role::Boss] {
        let c = circumstances(&["open"], rank, 0.5);
        let some: Vec<_> = (0..150)
            .map(|i| Species::new(plans[i % plans.len()], &c, i as u64, content))
            .collect();
        time(
            &format!("grow, {rank:?}"),
            3000,
            Box::new(|i| {
                std::hint::black_box(some[i as usize % some.len()].member(i, content));
            }),
        );
        let grown: Vec<_> = some.iter().map(|s| s.member(0, content)).collect();
        time(
            &format!("bake a drawing at 32, {rank:?}"),
            300,
            Box::new(|i| {
                std::hint::black_box(front(&grown[i as usize % grown.len()].model, 32));
            }),
        );
        if rank == Role::Enemy {
            time(
                "look, for scoring",
                150,
                Box::new(|i| {
                    let m = &grown[i as usize % grown.len()].model;
                    std::hint::black_box(pa_life::judge::look(m, palette));
                }),
            );
        }
    }
    let c = circumstances(&["open", "forest"], Role::Enemy, 0.5);
    time(
        "a region with 5 species, each the best of 4",
        20,
        Box::new(|i| {
            std::hint::black_box(region(&c, 5.0, i, content));
        }),
    );
}

/// Of some bosses of a plan, each at its quickest, as other work on the machine only ever adds to it.
fn costs(plan: content::Ref<content::creature::Plan>, name: &str, content: &Content) {
    let c = circumstances(&["open"], Role::Boss, 0.5);
    let all = (0..12).map(|i| {
        let m = Species::new(plan, &c, i, content).member(0, content);
        let once = |_| {
            let start = std::time::Instant::now();
            std::hint::black_box(front(&m.model, 32));
            start.elapsed().as_secs_f64() * 1000.0
        };
        (0..5).map(once).fold(f64::MAX, f64::min)
    });
    let mut all: Vec<f64> = all.collect();
    all.sort_by(f64::total_cmp);
    println!("{name}: {:.1} ms, at most {:.1}", all[6], all[11]);
}

fn phases(m: &Creature, px: u16) -> Vec<Bitmap> {
    println!("{} ({:.1} tall)", m.name, m.tall);
    let Some(s) = &m.stage else {
        return vec![front(&m.model, px)];
    };
    s.phases
        .iter()
        .zip(&s.forms)
        .map(|(p, f)| {
            println!("    {}: {}", p.name, p.about);
            let formed = f.as_ref().and_then(|f| m.model.formed(f));
            front(formed.as_ref().unwrap_or(&m.model), px)
        })
        .collect()
}

fn strips(sheet: &mut Sheet, m: &Creature, a: &Args, ground: Rgb) {
    let px = a.px;
    println!(
        "{}: {:?} {:.2} tiles/s",
        m.name, m.going.moves, m.going.speed
    );
    let baker = Baker::new(&m.model, px);
    let asked = |c: &str| a.clip.as_ref().is_none_or(|o| o == c);
    for clip in m.model.clips.keys().filter(|c| asked(c)) {
        println!("  {clip}");
        sheet.row(baker.strip(clip, Dir8::S), ground);
    }
    if asked("walk") {
        sheet.row(baker.strip("walk", Dir8::E), ground);
    }
    for s in m.strikes.iter().filter_map(|s| s.shot.as_ref()) {
        sheet.row(Baker::new(s, px).strip("idle", Dir8::S), ground);
    }
}
