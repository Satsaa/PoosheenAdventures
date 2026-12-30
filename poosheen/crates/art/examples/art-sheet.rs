//! Pictures of the models, to be looked at.
//!
//! `art-sheet [folder] [--px 32] [--times 3] [--only a,b,tag:old-growth] [--form fat] [--wear lantern@hand,...] [--dye mint=rose] [--day] [--clips]`
//! and `--joins` for a field of what links to its neighbours (with `--only` of anything, `--wet` on water), `--states` for each state beside the idle, at both
//! sizes, `--signs 2,0,1` for the signs shown, `--family` for all that one file makes, a row each, and `--home forest`
//! for how they look in a country
//!
//! Without `--clips`: everything at rest, at dusk on dark ground and by lamplight in the dark, at both sizes. With
//! `--day` on bright grass instead of the first.
//! `CONTENT=folder` reads another folder of content than that of the checkout; neither needs a build to be seen changed.
//! With `--clips`: for each model a sheet of its eight views and of every clip drawing by drawing.

use content::{Content, Model, Ref, Sign};
use core_::geom::Dir8;
use pa_art::preview::{Canvas, Lamp, Rgb, Sky};
use pa_art::{Baker, Bitmap, Palette};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Instant;

const WARM: Rgb = [0.95, 0.66, 0.30];
/// How most of the world is seen: a low sun, and shade that is nearly dark.
const DUSK: Sky = Sky {
    tint: [0.74, 0.72, 0.84],
    shade: [0.78, 0.74, 0.98],
    ..Sky::DAY
};

struct Args {
    out: PathBuf,
    px: Option<u16>,
    times: usize,
    only: Vec<String>,
    form: Option<String>,
    wear: Vec<(String, String)>,
    dye: Option<(String, String)>,
    signs: Vec<u16>,
    states: bool,
    joins: bool,
    day: bool,
    wet: bool,
    clips: bool,
    family: bool,
    home: Option<String>,
}

fn args() -> Args {
    let mut a = Args {
        out: PathBuf::from("out/art"),
        px: None,
        times: 3,
        only: Vec::new(),
        form: None,
        wear: Vec::new(),
        dye: None,
        signs: vec![2, 0, 1],
        states: false,
        joins: false,
        day: false,
        wet: false,
        clips: false,
        family: false,
        home: None,
    };
    let mut words = std::env::args().skip(1);
    while let Some(w) = words.next() {
        let mut next = || words.next().expect("a value after the option");
        match w.as_str() {
            "--px" => a.px = Some(next().parse().expect("pixels a tile")),
            "--times" => a.times = next().parse().expect("a whole number"),
            "--only" => a.only = next().split(',').map(str::to_owned).collect(),
            "--form" => a.form = Some(next()),
            "--wear" => {
                a.wear = next()
                    .split(',')
                    .filter_map(|w| w.split_once('@'))
                    .map(|(i, b)| (i.to_owned(), b.to_owned()))
                    .collect();
            }
            "--dye" => a.dye = next().split_once('=').map(|(x, y)| (x.into(), y.into())),
            "--states" => a.states = true,
            "--signs" => {
                a.signs = next().split(',').filter_map(|n| n.parse().ok()).collect();
            }
            "--wet" => a.wet = true,
            "--joins" => a.joins = true,
            "--day" => a.day = true,
            "--clips" => a.clips = true,
            "--family" => a.family = true,
            "--home" => a.home = Some(next()),
            _ => a.out = w.into(),
        }
    }
    a
}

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

#[derive(Clone, Copy, PartialEq)]
enum Hour {
    Day,
    Dusk,
    Night,
}

/// Ground with a few marks on it, so that things are not judged on an empty field.
fn ground(w: usize, h: usize, hour: Hour) -> Canvas {
    let (base, mark): (Rgb, Rgb) = match hour {
        Hour::Day => ([0.42, 0.66, 0.31], [0.35, 0.58, 0.29]),
        Hour::Dusk => ([0.21, 0.30, 0.28], [0.17, 0.25, 0.26]),
        Hour::Night => ([0.40, 0.36, 0.46], [0.34, 0.30, 0.41]),
    };
    let mut c = Canvas::new(w, h, base);
    for y in 0..h {
        for x in 0..w {
            let h = (x / 3 * 7919 + y / 2 * 104_729) ^ (x / 3 * y / 2 * 31);
            if h % 23 == 0 && (x + y) % 3 != 0 {
                c.pixels[y * w + x] = mark;
            }
        }
    }
    c
}

/// Rows of drawings, each standing on a line, wrapped at a width.
struct Shelf {
    items: Vec<(Bitmap, i32, i32)>,
    x: i32,
    y: i32,
    row: usize,
    wide: i32,
    w: i32,
}

impl Shelf {
    fn new(wide: i32) -> Self {
        Self {
            items: Vec::new(),
            x: 4,
            y: 4,
            row: 0,
            wide,
            w: 0,
        }
    }

    fn add(&mut self, b: Bitmap) {
        if self.x + i32::from(b.w) + 4 > self.wide && self.items.len() > self.row {
            self.wrap();
        }
        let x = self.x;
        self.x += i32::from(b.w) + 6;
        self.w = self.w.max(self.x);
        self.items.push((b, x, 0));
    }

    fn wrap(&mut self) {
        let row = &mut self.items[self.row..];
        let above = row.iter().map(|(b, ..)| b.pivot.y).max().unwrap_or(0);
        let below = row
            .iter()
            .map(|(b, ..)| i32::from(b.h) - b.pivot.y)
            .max()
            .unwrap_or(0);
        for (b, x, y) in row {
            *x += b.pivot.x;
            *y = self.y + above;
        }
        self.y += above + below + 6;
        self.x = 4;
        self.row = self.items.len();
    }

    fn draw(mut self, palette: &Palette, hour: Hour, px: u16) -> Canvas {
        self.wrap();
        let mut c = ground(self.w as usize, self.y as usize, hour);
        let (sky, lamps) = if hour == Hour::Night {
            let px = f32::from(px);
            // A lamp for every six tiles or so, hung among the things.
            let step = px * 7.0;
            let mut lamps = Vec::new();
            let mut y = px * 2.5;
            while y < c.h as f32 + px {
                let mut x = px * 3.0;
                while x < c.w as f32 + px {
                    lamps.push(Lamp {
                        at: [x, y, px],
                        reach: px * 4.5,
                        color: WARM,
                    });
                    x += step;
                }
                y += step * 0.8;
            }
            (Sky::NIGHT, lamps)
        } else {
            let sky = if hour == Hour::Day { Sky::DAY } else { DUSK };
            (sky, Vec::new())
        };
        c.light(&sky, &lamps);
        for (b, x, y) in &self.items {
            c.put(b, *x, *y, palette, &sky, &lamps);
        }
        c
    }
}

fn find<'a, T>(set: &'a content::Set<T>, name: &str) -> (Ref<T>, &'a T) {
    set.iter()
        .find(|(_, n, _)| *n == name)
        .map_or_else(|| panic!("no {name}"), |(r, _, t)| (r, t))
}

/// Everything that links, standing in lines, corners, diagonals and ends.
fn field(models: &[(&str, Model)], palette: &Palette, px: u16, wet: bool) -> Canvas {
    const PLAN: [&str; 8] = [
        "................",
        ".#####...#...#..",
        ".#...#..#.#...#.",
        ".#...#.#...#..#.",
        ".#.###..#.#..#..",
        ".........#......",
        ".#.##..####.....",
        "................",
    ];
    let linked: Vec<_> = models.iter().collect();
    let (w, h, t) = (PLAN[0].len(), PLAN.len(), usize::from(px));
    let mut c = ground(w * t, h * t * linked.len().max(1), Hour::Day);
    if wet {
        c.pixels.fill([0.25, 0.58, 0.85]);
    }
    for (k, (_, m)) in linked.iter().enumerate() {
        let stands = |x: i32, y: i32| {
            y >= 0
                && x >= 0
                && PLAN
                    .get(y as usize)
                    .and_then(|r| r.as_bytes().get(x as usize))
                    == Some(&b'#')
        };
        for y in 0..h as i32 {
            for x in (0..w as i32).filter(|x| stands(*x, y)) {
                let near: Vec<Dir8> = Dir8::ALL
                    .into_iter()
                    .filter(|d| {
                        let (dx, dy) = d.delta();
                        // A diagonal only where no corner already joins the two.
                        stands(x + dx, y + dy)
                            && (dx == 0 || dy == 0 || !(stands(x + dx, y) || stands(x, y + dy)))
                    })
                    .collect();
                let b = Baker::new(&m.joined(&near), px).bake("idle", 0, Dir8::S);
                let p = i32::from(px);
                let down = (k * h) as i32;
                c.put(
                    &b,
                    x * p + p / 2,
                    (y + down) * p + p / 2,
                    palette,
                    &Sky::DAY,
                    &[],
                );
            }
        }
    }
    c
}

fn main() {
    let mut a = args();
    let own = || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let root = std::env::var_os("CONTENT").map_or_else(own, PathBuf::from);
    let content = Content::folder(&root).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    for key in a.only.clone() {
        if let Some(tag) = key.strip_prefix("tag:") {
            for thing in content.species(tag) {
                for &(m, _) in &content.things[thing].models {
                    a.only.push(content.models.name(m).to_owned());
                }
            }
        }
    }
    let palette = Palette::new(&content.ramps);
    std::fs::create_dir_all(&a.out).expect("a folder to write to");
    let mut models: Vec<(&str, Model)> = content
        .models
        .iter()
        .filter(|(_, n, _)| a.only.is_empty() || a.only.iter().any(|o| o == n))
        .flat_map(|(_, n, m)| {
            let many = if a.family { usize::MAX } else { 1 };
            m.family().take(many).map(move |m| (n, m))
        })
        .map(|(n, m)| {
            let formed = a.form.as_ref().and_then(|f| m.formed(f));
            let mut m = formed.unwrap_or_else(|| m.clone());
            for (item, bone) in &a.wear {
                m = m.wearing(bone, find(&content.models, item).1);
            }
            if let Some(home) = &a.home {
                m = m.at_home(&find(&content.biomes, home).1.dyes);
            }
            if let Some((from, to)) = &a.dye {
                m = m.dyed(find(&content.ramps, from).0, find(&content.ramps, to).0);
            }
            let signs = a.signs.iter().map(|s| Ref::<Sign>::new(*s));
            let signs: Vec<_> = signs.map(|s| &content.signs[s]).collect();
            m = m.telling(&signs);
            // What links stands alone here.
            (
                n,
                if m.joins() && !a.joins {
                    m.joined(&[])
                } else {
                    m
                },
            )
        })
        .collect();
    let sizes = a.px.map_or(vec![16, 32], |p| vec![p]);
    let first = if a.day { Hour::Day } else { Hour::Dusk };
    for &px in &sizes {
        if a.states {
            let mut shelf = Shelf::new(i32::from(px) * 15);
            for (_, m) in models.iter().filter(|(_, m)| !m.states.is_empty()) {
                let baker = Baker::new(m, px);
                shelf.add(baker.bake("idle", 0, Dir8::S));
                for s in m.states.values() {
                    let clip = s.stays.as_ref().or(s.enters.as_ref()).unwrap();
                    let frame = if s.stays.is_some() { 0 } else { u16::MAX };
                    shelf.add(baker.bake(clip, frame, Dir8::S));
                }
                shelf.x += i32::from(px);
            }
            let c = shelf.draw(&palette, first, px);
            save(&c, a.times, &a.out.join(format!("states-{px}.png")));
            continue;
        }
        if a.joins {
            if a.only.is_empty() {
                models.retain(|(_, m)| m.joins());
            }
            save(
                &field(&models, &palette, px, a.wet),
                a.times,
                &a.out.join(format!("joins-{px}.png")),
            );
            continue;
        }
        if a.clips {
            for (name, m) in &models {
                let baker = Baker::new(m, px);
                let mut shelf = Shelf::new(i32::from(px) * 26);
                if m.views > 1 {
                    for v in 0..8 {
                        shelf.add(baker.bake("idle", 0, Dir8::S.turn(-v)));
                    }
                    shelf.wrap();
                }
                for (clip, c) in &m.clips {
                    let start = Instant::now();
                    let strip = baker.strip(clip, Dir8::S);
                    let took = start.elapsed().as_secs_f64() * 1e3 / f64::from(c.frames);
                    println!("{name} {clip} {px}px: {took:.2} ms a drawing");
                    strip.into_iter().for_each(|b| shelf.add(b));
                    shelf.wrap();
                }
                let mut form = a.form.as_ref().map_or(String::new(), |f| format!("-{f}"));
                for (item, _) in &a.wear {
                    form += &format!("+{item}");
                }
                save(
                    &shelf.draw(&palette, first, px),
                    a.times,
                    &a.out.join(format!("clips-{name}{form}-{px}.png")),
                );
            }
            continue;
        }
        for hour in [first, Hour::Night] {
            let mut shelf = Shelf::new(i32::from(px) * 17);
            let mut last = "";
            for (name, m) in &models {
                if a.family && *name != last && !last.is_empty() {
                    shelf.wrap();
                }
                last = name;
                shelf.add(Baker::new(m, px).bake("idle", 0, Dir8::S));
            }
            let c = shelf.draw(&palette, hour, px);
            let when = match hour {
                Hour::Day => "day",
                Hour::Dusk => "dusk",
                Hour::Night => "lamp",
            };
            for times in [1, a.times] {
                save(
                    &c,
                    times,
                    &a.out.join(format!("all-{px}-{when}-x{times}.png")),
                );
            }
        }
    }
    let names: Vec<_> = models.iter().map(|m| m.0).collect();
    println!("{}", names.join(" "));
}
