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
//! `rigs` (limbs and grips over the drawings: green holds, yellow is 3 % off its length, red 8 %, and a thin red line goes
//! from a hand to what it should hold; `--with features/maul,attacks/smash` asks for those), `numbers` (how well they hold),
//! `prints` (a number for each creature and each thing that is another one as soon as any pose or drawing of it is: what a
//! change that should not be seen has to leave as it was),
//! `mips` (fixed 32-pixel source grain at --px, with half-step biases through +2),
//! `layers` (material taps and eye stamps for the interactive comparison, one clip per file),
//! `history` (four texture taps with and without a previous colour match),
//! `filter` (two rows of the same walk, point vs bilinear relief, with brightness reversals),
//! `rig` (three views of a walk or --clip blow, all rotation and position settings),
//! `snap` (the same SE clip for several eye angle steps with position snapping on and off),
//! `turn` (one strip per direction, centred on the head, with `--many` pixels per cell and `--with` as below),
//! `compare` (`--with name:plan:rank:number:folder/feature,...`, which `views` knows as well: each one's head enlarged and the whole of it, named
//! after `--name`; `reel` knows them too: its walk, how it stands and that attack, each drawing in a cell of its own, as it
//! was with the content of `--before` above and as it is below, over ground that passes; `--clip act:sweep` draws that act of it, and `name:model:poosheen:0.5:lantern` is a model made
//! by hand that goes half a tile in one round of its walk, with that item in its hand); a later run with other content cuts out the same place).

#[path = "bestiary/history.rs"]
mod history;
#[path = "bestiary/layers.rs"]
mod layers;
#[path = "../tests/measure/mod.rs"]
mod measure;

use art::pose::{Camera, pose, time};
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
    /// Of `reel`: the folder of the content as it was.
    before: Option<PathBuf>,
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
        before: None,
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
            "--before" => a.before = Some(next().into()),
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

    const GAP: i32 = 6;

    /// Of each row: how wide it is, and how far it goes up and down from where its drawings stand.
    fn sizes(&self, px: u16) -> Vec<(i32, i32, i32)> {
        let gap = Self::GAP;
        self.rows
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
            .collect()
    }

    /// Where the pivot of each drawing is on the picture, row by row.
    fn places(&self, px: u16) -> Vec<Vec<(i32, i32)>> {
        let mut y = 0;
        let rows = self.rows.iter().zip(self.sizes(px));
        rows.map(|((row, _), (_, up, down))| {
            let mut x = Self::GAP;
            let at = row.iter().map(|b| {
                let own = (x + b.pivot.x, y + up + Self::GAP / 2);
                x += i32::from(b.w) + Self::GAP;
                own
            });
            let at = at.collect();
            y += up + down + Self::GAP;
            at
        })
        .collect()
    }

    fn draw(&self, palette: &Palette, px: u16, night: bool) -> Canvas {
        let (gap, sizes) = (Self::GAP, self.sizes(px));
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
        "hides" => among(&content.hides, name),
        "features" => among(&content.features, name),
        "kits" => among(&content.kits, name),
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
        "layers" => {
            let clip = a.clip.as_deref().unwrap_or("idle");
            for asked in &a.with {
                let (m, _, _) = one(asked, &a, &content, false);
                let name = asked.split(':').next().unwrap();
                layers::write(
                    &m.model,
                    clip,
                    a.px,
                    &palette,
                    &a.out.join(format!("{name}.bin")),
                );
            }
            return;
        }
        "history" => {
            let clip = a.clip.as_deref().unwrap_or("walk");
            for asked in &a.with {
                let (m, _, _) = one(asked, &a, &content, false);
                let name = asked.split(':').next().unwrap();
                let baker = Baker::reference(&m.model, a.px).paced(2.).grain_density(32);
                history::render(
                    &baker,
                    clip,
                    &palette,
                    name,
                    m.model.clips[clip].seconds,
                    &a.out,
                );
            }
            return;
        }
        "filter" | "mips" => {
            // Same material and pose in each pair. A brief brightness reversal
            // on a solid pixel is a proxy for shimmer, not motion compensation.
            for asked in &a.with {
                let (m, matched, _) = one(asked, &a, &content, false);
                let name = asked.split(':').next().unwrap();
                eprintln!(
                    "{name} matched={matched}, grains {:?}",
                    m.model
                        .skins
                        .iter()
                        .filter_map(|s| s.grain)
                        .collect::<Vec<_>>()
                );
                let clip = a.clip.as_deref().unwrap_or("walk");
                let mips = a.what == "mips";
                let density = if mips { 32 } else { a.px };
                let baker = || {
                    Baker::reference(&m.model, a.px)
                        .paced(2.0)
                        .grain_density(density)
                };
                let mut rows = vec![baker(), baker().filtered()];
                if mips {
                    // Keep the trilinear rows in their original order. At
                    // fractional zoom the nearest mip may never occur as
                    // an exact level in that sequence. Bake it just once.
                    let zoom = (f32::from(density) / f32::from(a.px)).log2();
                    let biases = (-2..=4).map(|half| half as f32 * 0.5);
                    let mut levels = vec![0.0];
                    for bias in biases.clone() {
                        let lod = (zoom + bias).clamp(0.0, 3.0);
                        if lod > 0.0 {
                            rows.push(baker().trilinear(bias));
                            levels.push(lod);
                        }
                    }
                    let mut indices = Vec::new();
                    for bias in biases {
                        let level = (zoom + bias).round().clamp(0.0, 3.0);
                        let index = levels.iter().position(|&l| l == level).unwrap_or_else(|| {
                            levels.push(level);
                            rows.push(baker().bilinear(bias));
                            levels.len() - 1
                        });
                        indices.push((index + 1).to_string());
                    }
                    println!("BILINEAR {name} {}", indices.join(" "));
                }
                let row_count = rows.len();
                let mut stats = Vec::new();
                let mut both = None;
                let mut reference = Vec::new();
                for (i, b) in rows.into_iter().enumerate() {
                    let start = std::time::Instant::now();
                    let frames = b.strip(clip, Dir8::SE);
                    let ms = start.elapsed().as_millis();
                    let (w, h, n) = (frames[0].w as usize, frames[0].h as usize, frames.len());
                    let c = both.get_or_insert_with(|| {
                        Canvas::new(w * n, h * row_count, [0.14, 0.135, 0.22])
                    });
                    for (f, bmp) in frames.iter().enumerate() {
                        assert_eq!((bmp.w as usize, bmp.h as usize), (w, h));
                        c.put(
                            bmp,
                            (f * w) as i32 + bmp.pivot.x,
                            (i * h) as i32 + bmp.pivot.y,
                            &palette,
                            &Sky::DAY,
                            &[],
                        );
                    }
                    let (mut jumps, mut eligible) = (0, 0);
                    for f in 1..n - 1 {
                        for p in 0..w * h {
                            let t = frames[f].texels[p];
                            if t.cover != art::Cover::Full
                                || [f - 1, f + 1].iter().any(|&j| {
                                    let other = frames[j].texels[p];
                                    other.cover != t.cover || other.ramp != t.ramp
                                })
                            {
                                continue;
                            }
                            eligible += 1;
                            let light = |j| {
                                let [r, g, b] = c.pixels[(i * h + p / w) * c.w + j * w + p % w];
                                0.213 * r + 0.715 * g + 0.072 * b
                            };
                            let here = light(f);
                            let (a, b) = (here - light(f - 1), here - light(f + 1));
                            if a * b > 0.0 && a.abs().min(b.abs()) >= 0.08 {
                                jumps += 1;
                            }
                        }
                    }
                    let ids = frames
                        .iter()
                        .flat_map(|b| b.texels.iter().map(|t| (t.ramp, t.cover)))
                        .collect::<Vec<_>>();
                    if i == 0 {
                        reference = ids;
                    } else {
                        assert!(reference == ids, "changed material or coverage");
                    }
                    stats.push((jumps, eligible, ms));
                    if i + 1 == row_count {
                        if mips {
                            let seconds = m.model.clips[clip].seconds;
                            let counts = stats
                                .iter()
                                .map(|(j, _, t)| format!("{j} {t}"))
                                .collect::<Vec<_>>()
                                .join(" ");
                            println!("MIPS {name} {w} {h} {n} {seconds} {eligible} {counts}");
                        } else {
                            println!(
                                "FILTER {name} {w} {h} {n} {} {} {} {} {} {}",
                                m.model.clips[clip].seconds,
                                stats[0].0,
                                jumps,
                                eligible,
                                stats[0].2,
                                ms
                            );
                        }
                        save(c, a.times, &a.out.join(format!("{name}.png")));
                    }
                }
            }
            return;
        }
        "turn" | "snap" => {
            // Centre each view on the same joint, even while the head turns or bobs.
            let sky = if a.night { Sky::NIGHT } else { Sky::DAY };
            for asked in &a.with {
                let (m, _, _) = one(asked, &a, &content, false);
                let name = asked.split(':').next().expect("name");
                let clip = a.clip.as_deref().unwrap_or("idle");
                let track = &m.model.clips[clip];
                let camera = Camera::new(&m.model, a.px);
                let eye = m
                    .model
                    .marks
                    .iter()
                    .find(|m| m.look.is_some() || m.glint.is_some());
                let on = eye.map_or("head", |e| e.on.as_ref().unwrap_or(&e.bone).as_str());
                let bone = art::pose::bone(&m.model, on);
                println!(
                    "{name}: {} on {on}, {:?}",
                    m.name,
                    eye.map(|e| (e.at, e.look))
                );
                let size = a.many as usize;
                let variants: Vec<_> = if a.what == "snap" {
                    [0, 5, 10, 15, 20, 25, 30, 35, 40, 45]
                        .into_iter()
                        .flat_map(|step| [false, true].map(|snap| (Dir8::SE, step, snap)))
                        .collect()
                } else {
                    (0..8).map(|o| (Dir8::S.turn(-o), 0, false)).collect()
                };
                for (view, step, snap) in variants {
                    let baker = Baker::reference(&m.model, a.px).eye_snap(step as f32, snap);
                    let mut strip =
                        Canvas::new(size * usize::from(track.frames), size, [0.14, 0.135, 0.22]);
                    for f in 0..track.frames {
                        let j = pose(
                            &m.model,
                            track,
                            time(track.once, track.frames, f),
                            view,
                            camera,
                        );
                        let [x, y] = camera
                            .flat(j[bone].at)
                            .map(|p| (p * camera.px).round() as i32);
                        let mut cell = Canvas::new(size, size, [0.14, 0.135, 0.22]);
                        let half = size as i32 / 2;
                        cell.put(
                            &baker.bake(clip, f, view),
                            half - x,
                            half - y,
                            &palette,
                            &sky,
                            &[],
                        );
                        for row in 0..size {
                            let at = row * strip.w + usize::from(f) * size;
                            strip.pixels[at..at + size]
                                .copy_from_slice(&cell.pixels[row * size..row * size + size]);
                        }
                    }
                    let file = if a.what == "snap" {
                        format!("{name}-{step}-{}.png", u8::from(snap))
                    } else {
                        format!("{name}-{view:?}.png")
                    };
                    save(&strip, a.times, &a.out.join(file));
                }
            }
            return;
        }
        "views" => {
            // One asked for: from all sides, then asleep, hurt, dazed and on its way.
            for asked in &a.with {
                let (m, _, ground) = one(asked, &a, &content, false);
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
        "reel" | "rig" => return reel(&a, &content, &palette),
        "rigs" => return rigs(&a, &content, &palette),
        "numbers" => return println!("{}", measure::survey(&content, a.many as usize)),
        "prints" => return prints(&a, &content),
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
/// What the last part of a name asks for, `a/b+c/d`. Where it is another entry than it was, both are said: `a/old>a/new`.
fn asks(of: &str, content: &Content, old: bool) -> Asks {
    let mut all = of.split('+').map(|w| {
        let mut both = w.split('>');
        let first = both.next().expect("an entry");
        entry(
            if old {
                first
            } else {
                both.next().unwrap_or(first)
            },
            content,
        )
    });
    Asks([all.next(), all.next()])
}

/// `old` where it is asked of what was before.
fn one(asked: &str, a: &Args, content: &Content, old: bool) -> (Creature, bool, Rgb) {
    let of: Vec<&str> = asked.split(':').collect();
    if of[1] == "model" {
        // One made by hand, in the place of somebody, on ground that goes as fast as its feet do on it.
        let (mut c, had, ground) = one("somebody:bear:folk:1", a, content, old);
        let own = content.models.find(of[2]).expect("a model");
        c.model = content.models[own].member(0).clone();
        // What is in its hand.
        if let Some(held) = of.get(4) {
            let held = content.models.find(held).expect("a model");
            c.model = c.model.wearing("hand", &content.models[held]);
        }
        c.name = of[2].to_owned();
        c.strikes.clear();
        c.going.stride = of.get(3).map_or(0.5, |s| s.parse().expect("tiles"));
        let n = c
            .model
            .clips
            .get("walk")
            .map_or(8, |w| usize::from(w.frames));
        c.going.pace = vec![1.0 / n as f32; n];
        return (c, had, ground);
    }
    let rank = match of[2] {
        "boss" => Role::Boss,
        "miniboss" => Role::Miniboss,
        "critter" => Role::Critter,
        "folk" => Role::Folk,
        _ => Role::Enemy,
    };
    let asked = of.get(4).map_or(Asks::default(), |w| asks(w, content, old));
    if let Some((breed, _, _)) = content
        .breeds
        .iter()
        .find(|(_, n, b)| *n == of[1] && b.ranks.contains(&rank))
    {
        let mut c = circumstances(&["open", "settled"], rank, 0.0);
        c.asks = asked;
        let mut rng = Rng::new(a.seed)
            .fork(of[1])
            .nth(of[3].parse().expect("a number"));
        let s = Species::of_breed(breed, &c, rng.next_u64(), content);
        return (s.member(0, content), true, LANDS[0].2);
    }
    let plan = content.plans.iter().find(|p| p.1 == of[1]).expect("a plan");
    let mut rng = Rng::new(a.seed)
        .fork(of[1])
        .nth(of[3].parse().expect("a number"));
    let l = LANDS[rng.below(LANDS.len())];
    let mut c = circumstances(l.1, rank, 0.6);
    c.asks = asked;
    let m = Species::new(plan.0, &c, rng.next_u64(), content).member(0, content);
    let had = m
        .from
        .iter()
        .any(|f| Some((f.folder, f.entry)) == c.asks.0[0]);
    (m, had, l.2)
}

const GREEN: Rgb = [0.35, 1.0, 0.45];
const YELLOW: Rgb = [1.0, 0.9, 0.2];
const RED: Rgb = [1.0, 0.15, 0.15];
const WHITE: Rgb = [1.0; 3];

/// The walk of each plan seen from the side with its limbs over it, and the blows that are done with hands.
fn rigs(a: &Args, content: &Content, palette: &Palette) {
    let asks = Asks(std::array::from_fn(|i| {
        a.with.get(i).map(|w| entry(w, content))
    }));
    let mut sheet = Sheet::new();
    let mut over: Vec<Vec<Vec<Stroke>>> = Vec::new();
    for (r, n, p) in content.plans.iter() {
        if !a.only.is_empty() && !a.only.iter().any(|o| o == n) {
            continue;
        }
        // The first that can live there, and has what was asked for.
        let found = (0..a.many * 6).find_map(|i| {
            let mut rng = Rng::new(a.seed).fork(n).nth(i);
            let l = LANDS[rng.below(LANDS.len())];
            let mut c = circumstances(l.1, a.rank, 0.6);
            if c.words().weigh(&p.fit) <= 0.0 {
                return None;
            }
            c.asks = asks;
            let m = Species::new(r, &c, rng.next_u64(), content).member(0, content);
            let has =
                |ask: &(&'static str, u16)| m.from.iter().any(|f| (f.folder, f.entry) == *ask);
            asks.0.iter().flatten().all(has).then_some((m, l.2))
        });
        let Some((m, ground)) = found else {
            continue;
        };
        let rig = measure::Rig::new(&m, content);
        if rig.limbs.is_empty() && rig.shaft.is_none() && a.with.is_empty() {
            continue;
        }
        println!("{n}: {} ({:.1} tall)", m.name, m.tall);
        let baker = Baker::new(&m.model, a.px);
        let mut row = |clips: &[&String], view: Dir8, step: usize| {
            let (mut drawings, mut strokes) = (Vec::new(), Vec::new());
            for name in clips {
                let clip = &m.model.clips[*name];
                drawings.extend(baker.strip(name, view));
                strokes.extend(
                    (0..clip.frames)
                        .map(|f| bones(&m.model, &rig, clip, f, view, a.px, Default::default())),
                );
            }
            sheet.row(drawings.into_iter().step_by(step).collect(), ground);
            over.push(strokes.into_iter().step_by(step).collect());
        };
        if a.with.is_empty() {
            row(&[&"walk".to_owned()], Dir8::E, 1);
        }
        let blows = m.strikes.iter().filter(|s| {
            let asked = |ask: &(&'static str, u16)| {
                ask.0 != "attacks" || (ask.0, ask.1) == ("attacks", s.of.index)
            };
            let hands = content.attacks[s.of].with.iter().any(|w| w.text == "held");
            !a.with.is_empty()
                && asks.0.iter().flatten().all(asked)
                && (hands || asks.0.iter().flatten().any(|k| k.0 == "attacks"))
        });
        for s in blows.take(1) {
            println!("  {}", s.name);
            row(&[&s.windup, &s.clip, &s.recover], Dir8::SE, 2);
        }
    }
    // Lines finer than a pixel of the drawings, as they lie closer together than those.
    let small = sheet.draw(palette, a.px, a.night);
    let k = a.times.max(2);
    let mut large = Canvas::new(small.w * k, small.h * k, WHITE);
    for (i, p) in large.pixels.iter_mut().enumerate() {
        let (x, y) = (i % (small.w * k) / k, i / (small.w * k) / k);
        *p = small.pixels[y * small.w + x].map(|v| v * 0.75);
    }
    for (row, places) in over.iter().zip(sheet.places(a.px)) {
        for (strokes, (x, y)) in row.iter().zip(places) {
            let put = |p: [f32; 2]| [(p[0] + x as f32) * k as f32, (p[1] + y as f32) * k as f32];
            for (from, to, color, thick) in strokes {
                stroke(&mut large, put(*from), put(*to), *color, *thick);
            }
        }
    }
    save(&large, 1, &a.out.join(format!("{}-{}.png", a.name, a.px)));
}

/// From where to where, in pixels from the pivot of a drawing, its color and how thick it is.
type Stroke = ([f32; 2], [f32; 2], Rgb, i32);

fn stroke(c: &mut Canvas, from: [f32; 2], to: [f32; 2], color: Rgb, thick: i32) {
    let way = [to[0] - from[0], to[1] - from[1]];
    let steps = way[0].abs().max(way[1].abs()).ceil().max(1.0) as i32;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let [x, y] = [0, 1].map(|i| (from[i] + way[i] * t).floor() as i32);
        for (i, j) in (0..thick * thick).map(|v| (v % thick, v / thick)) {
            let (x, y) = (x + i - thick / 2, y + j - thick / 2);
            if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
                c.pixels[y as usize * c.w + x as usize] = color;
            }
        }
    }
}

/// What creatures do, drawing by drawing, as it was above as it is: for strips and for moving pictures.
fn reel(a: &Args, content: &Content, palette: &Palette) {
    let compare = a.what == "rig";
    let before = (!compare).then(|| {
        Content::folder(a.before.as_ref().expect("--before with a folder"))
            .unwrap_or_else(|e| panic!("{}", e.join("\n")))
    });
    for asked in &a.with {
        let of: Vec<&str> = asked.split(':').collect();
        let both: Vec<_> = before
            .iter()
            .map(|b| (b, true))
            .chain([(content, false)])
            .map(|(c, old)| {
                let (m, _, ground) = one(asked, a, c, old);
                let rig = measure::Rig::new(&m, c);
                let asked = of.get(4).filter(|_| of[1] != "model");
                let wanted = asked.map_or(Asks::default(), |w| asks(w, c, old));
                let own = |s: &&pa_life::Strike| {
                    let is = |w: &(&'static str, u16)| *w == ("attacks", s.of.index);
                    wanted.0.iter().flatten().any(is)
                };
                let blow = m.strikes.iter().find(own).or_else(|| m.strikes.first());
                if let Some(s) = blow {
                    println!("  {}: {}", of[0], c.attacks.name(s.of));
                }
                let blow = blow.map_or_else(Vec::new, |s| {
                    vec![s.windup.clone(), s.clip.clone(), s.recover.clone()]
                });
                (m, rig, ground, blow)
            })
            .collect();
        let modes: Vec<_> = if compare {
            [0., 5., 10., 15., 30., 45.]
                .into_iter()
                .flat_map(|degrees| {
                    [None, Some(false), Some(true)]
                        .map(|pixels| (&both[0], art::pose::RigSnap { degrees, pixels }))
                })
                .collect()
        } else {
            both.iter()
                .map(|actor| (actor, art::pose::RigSnap::default()))
                .collect()
        };
        println!(
            "{}: {}",
            of[0],
            both.iter()
                .map(|b| b.0.name.as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let blow = |b: &[String]| b.to_vec();
        let walk = |_: &[String]| vec!["walk".to_owned()];
        let idle = |_: &[String]| vec!["idle".to_owned()];
        type Clips<'a> = &'a dyn Fn(&[String]) -> Vec<String>;
        // Any other clip by its name: `--clip act:sweep`.
        let act = a.clip.as_deref().and_then(|c| c.strip_prefix("act:"));
        let acted = |_: &[String]| -> Vec<String> { act.iter().map(|c| (*c).to_owned()).collect() };
        let named =
            ["s", "se", "e", "sw", "n"].map(|v| format!("act:{}-{v}", act.unwrap_or("none")));
        let all: [(&str, Clips<'_>, Dir8); 15] = [
            (&named[0], &acted, Dir8::S),
            (&named[1], &acted, Dir8::SE),
            (&named[2], &acted, Dir8::E),
            (&named[3], &acted, Dir8::SW),
            (&named[4], &acted, Dir8::N),
            ("walk-sw", &walk, Dir8::SW),
            ("idle-s", &idle, Dir8::S),
            ("blow-s", &blow, Dir8::S),
            ("walk-e", &walk, Dir8::E),
            ("walk-s", &walk, Dir8::S),
            ("walk-se", &walk, Dir8::SE),
            ("idle-se", &idle, Dir8::SE),
            ("blow-e", &blow, Dir8::E),
            ("blow-se", &blow, Dir8::SE),
            ("blow-w", &blow, Dir8::W),
        ];
        for (what, clips, view) in all {
            let other = a
                .clip
                .as_ref()
                .is_some_and(|c| !what.starts_with(c.as_str()));
            if other || (act.is_none() && what.starts_with("act:")) {
                continue;
            }
            if compare && !matches!(view, Dir8::S | Dir8::SE | Dir8::E) {
                continue;
            }
            let walks = what.starts_with("walk") || matches!(act, Some("walk" | "carry"));
            let what = what.trim_start_matches("act:");
            let rows: Vec<Vec<(Bitmap, Vec<Stroke>, u32)>> = modes
                .iter()
                .map(|((m, rig, _, blow), snap)| {
                    let baker = Baker::new(&m.model, a.px).rig_snap(*snap);
                    let mut row = Vec::new();
                    for name in clips(blow) {
                        let clip = &m.model.clips[&name];
                        let lasts = clip.seconds * 100.0 / f32::from(clip.frames);
                        for (f, b) in baker.strip(&name, view).into_iter().enumerate() {
                            let over = bones(&m.model, rig, clip, f as u16, view, a.px, *snap);
                            row.push((b, over, lasts.round() as u32));
                        }
                    }
                    row
                })
                .collect();
            let far = |of: &dyn Fn(&Bitmap) -> i32| {
                let each = rows.iter().flatten().map(|d| of(&d.0));
                each.max().unwrap_or(0) + 5
            };
            let left = far(&|b| b.pivot.x).max(far(&|b| i32::from(b.w) - b.pivot.x));
            let up = far(&|b| b.pivot.y);
            let down = far(&|b| i32::from(b.h) - b.pivot.y);
            let (w, h) = ((left * 2) as usize, (up + down) as usize);
            let n = rows.iter().map(Vec::len).max().unwrap_or(0);
            // Folk have no blows.
            if n == 0 {
                continue;
            }
            let k = a.times.max(1);
            let mut plain = Canvas::new(w * n * k, h * modes.len() * k, WHITE);
            let mut boned = plain.clone();
            for (y, (row, ((m, _, ground, _), _))) in rows.iter().zip(&modes).enumerate() {
                let ground: Rgb = std::array::from_fn(|c| ground[c] * DUSK[c]);
                let (sx, sy) = view.delta();
                let round = m.going.stride * f32::from(a.px);
                let mut gone = 0.0;
                for (x, (b, over, _)) in row.iter().enumerate() {
                    let mut c = Canvas::new(w, h, ground);
                    // Pebbles that come again after each round of the clip, on ground that goes as fast as feet should.
                    let went = if walks { gone } else { 0.0 };
                    gone += m.going.pace.get(x).copied().unwrap_or(0.0) * round;
                    let slant = if sx != 0 && sy != 0 {
                        0.5f32.sqrt()
                    } else {
                        1.0
                    };
                    let way = [sx, sy].map(|s| s as f32 * slant);
                    for (i, p) in c.pixels.iter_mut().enumerate() {
                        let at = [(i % w) as i32 - left, (i / w) as i32 - up];
                        let on = [0, 1].map(|d| at[d] as f32 + 0.5 + (way[d] * went).round());
                        let along = on[0] * way[0] + on[1] * way[1];
                        let across = (on[0] * way[1] - on[1] * way[0]).floor() as i32;
                        let part = (along.rem_euclid(round) / round * 4.0).floor() as i32;
                        let off = along.rem_euclid(round / 4.0);
                        let lane = across.div_euclid(5);
                        let there = (lane * 7 + part * 3).rem_euclid(5) == 0
                            && off < 3.0
                            && across.rem_euclid(5) < 2;
                        if there {
                            *p = p.map(|v| v * 0.72);
                        }
                    }
                    let sky = if a.night { Sky::NIGHT } else { Sky::DAY };
                    c.light(&sky, &[]);
                    c.put(b, left, up, palette, &sky, &[]);
                    let (x0, y0) = (x * w * k, y * h * k);
                    for (i, j) in (0..w * k * h * k).map(|v| (v % (w * k), v / (w * k))) {
                        let v = c.pixels[j / k * w + i / k];
                        let to = (y0 + j) * plain.w + x0 + i;
                        plain.pixels[to] = v;
                        boned.pixels[to] = v.map(|v| v * 0.7);
                    }
                    let put = |p: [f32; 2]| {
                        [
                            (p[0] + left as f32) * k as f32 + x0 as f32,
                            (p[1] + up as f32) * k as f32 + y0 as f32,
                        ]
                    };
                    for (from, to, color, thick) in over {
                        stroke(&mut boned, put(*from), put(*to), *color, *thick);
                    }
                }
            }
            let lasts: Vec<String> = (rows[1].iter()).map(|d| d.2.to_string()).collect();
            println!(
                "REEL {}-{what} {} {} {}",
                of[0],
                w * k,
                h * k,
                lasts.join(",")
            );
            save(&plain, 1, &a.out.join(format!("{}-{what}.png", of[0])));
            save(
                &boned,
                1,
                &a.out.join(format!("{}-{what}-bones.png", of[0])),
            );
        }
    }
}

/// The limbs of a drawing, and lines from hands to what they should hold.
fn bones(
    model: &Model,
    rig: &measure::Rig,
    clip: &content::model::Clip,
    frame: u16,
    view: Dir8,
    px: u16,
    snap: art::pose::RigSnap,
) -> Vec<Stroke> {
    let camera = Camera::new(model, px);
    let at = time(clip.once, clip.frames, frame);
    let now = snap.pose(model, clip, at, view, camera);
    // Their lengths before they went to whole pixels.
    let exact = snap.pose(model, clip, at, view, measure::plain(model, 8192));
    let flat = |p| camera.flat(p).map(|v| v * camera.px);
    let mut out = Vec::new();
    for limb in &rig.limbs {
        let off = measure::Rig::off(limb, &exact);
        for (w, off) in limb.joints.windows(2).zip(off) {
            let color = match off.abs() {
                o if o > 0.08 => RED,
                o if o > 0.03 => YELLOW,
                _ => GREEN,
            };
            out.push((flat(now[w[0]].at), flat(now[w[1]].at), color, 2));
        }
        for j in &limb.joints {
            out.push((flat(now[*j].at), flat(now[*j].at), WHITE, 3));
        }
    }
    let shaft = rig.grip(&now).into_iter();
    let load = measure::load(model, rig, &now).into_iter();
    for (hand, there) in shaft.chain(load.map(|l| (l.0, l.1))) {
        out.push((flat(hand), flat(there), RED, 1));
        out.push((flat(hand), flat(hand), YELLOW, 4));
        out.push((flat(there), flat(there), WHITE, 4));
    }
    out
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
        let (m, had, ground) = one(asked, a, content, false);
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

/// FNV-1a.
fn mix(h: &mut u64, bytes: impl IntoIterator<Item = u8>) {
    for b in bytes {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
}

/// All poses from all sides, and of creatures the drawings of each clip from one.
fn print(model: &Model, px: u16, drawn: bool) -> (u64, usize) {
    let (mut h, mut seen) = (0xcbf2_9ce4_8422_2325_u64, 0);
    let camera = Camera::new(model, px);
    let baker = Baker::new(model, px);
    for (word, clip) in &model.clips {
        for f in 0..clip.frames {
            let t = time(clip.once, clip.frames, f);
            for view in Dir8::ALL {
                for j in pose(model, clip, t, view, camera) {
                    let ends = j.ends.unwrap_or(-1.0);
                    let all = j.turn.0.iter().chain([&j.at, &j.scale]).flatten();
                    all.chain([&ends])
                        .for_each(|v| mix(&mut h, v.to_bits().to_le_bytes()));
                }
                seen += 1;
            }
        }
        for b in baker.strip(word, Dir8::SE).iter().filter(|_| drawn) {
            mix(&mut h, format!("{:?} {} {}", b.pivot, b.w, b.h).bytes());
            for t in &b.texels {
                let cover = t.cover as u8;
                let more = [t.tone, cover, t.height, t.shine, t.polish, t.glow, t.deep];
                mix(&mut h, t.ramp.into_iter().chain(t.normal).chain(more));
            }
        }
    }
    (h, seen)
}

fn prints(a: &Args, content: &Content) {
    let rng = Rng::new(a.seed);
    let (mut all, mut poses) = (0, 0);
    let mut say = |name: String, (h, seen): (u64, usize)| {
        println!("{h:016x} {name}");
        all += 1;
        poses += seen;
    };
    for (_, name, family) in content.models.iter() {
        for (i, m) in family.family().enumerate() {
            say(format!("{name} {i}"), print(m, a.px, false));
        }
    }
    for (r, name, plan) in content.plans.iter() {
        for rank in [Role::Critter, Role::Enemy, Role::Miniboss, Role::Boss] {
            let mut rng = rng.fork(name).nth(rank as u64);
            let mut land = || LANDS[rng.below(LANDS.len())].1;
            let fits =
                |tags: &[&str]| circumstances(tags, rank, 0.6).words().weigh(&plan.fit) > 0.0;
            let tags = (0..40).map(|_| land()).find(|t| fits(t));
            let c = circumstances(tags.unwrap_or(LANDS[0].1), rank, 0.6);
            for seed in 0..a.many {
                let m = Species::new(r, &c, seed, content).member(0, content);
                // Drawings of the great take long.
                let drawn = seed == 0 && rank != Role::Boss;
                say(
                    format!("{name} {rank:?} {seed}"),
                    print(&m.model, a.px, drawn),
                );
                for s in m.strikes.iter().filter_map(|s| s.shot.as_ref()) {
                    say(format!("{name} {rank:?} {seed} shot"), print(s, a.px, true));
                }
            }
        }
    }
    println!("{all} models, {poses} poses");
}
