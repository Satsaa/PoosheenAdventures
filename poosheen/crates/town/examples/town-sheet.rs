//! Draws towns and maps of the country around them:
//! `cargo run --release -p pa_town --example town-sheet -- key=value ...`
//!
//! `out` folder, `seeds=1,2`, `w`, `h`, `map=2` pixels per tile of a map (0 for none), `kind=harbour` only
//! towns of a kind, `most=1` towns drawn of each kind (0 for none), `px=16`, `zoom=1`, `hour=10`,
//! `size=1200x900`, `at=x,y` one picture of that place instead, `times=5` runs to measure,
//! and `density`, `towns` (size), `ruins`, `loops`.
use content::Content;
use core_::{Area, Form, Point, Tri, World};
use pa_town::{self as town, Settings, Strip, Towns};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use view::offscreen::{Offscreen, save};
use view::{Art, Looks, Maker, Viewer, ZOOMS, Zoom};

struct Ready(World, Arc<Content>);

impl Maker for Ready {
    fn make(&self, _: u64, _: view::Say) -> Option<view::Found> {
        Some(self.0.clone().into())
    }

    fn art(&self, _: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::new(self.1.clone(), px))
    }
}

struct Image {
    s: i32,
    w: i32,
    h: i32,
    px: Vec<u8>,
}

impl Image {
    fn dot(&mut self, x: i32, y: i32, c: [f32; 3]) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let i = ((y * self.w + x) * 4) as usize;
            for k in 0..3 {
                self.px[i + k] = c[k].clamp(0., 255.) as u8;
            }
            self.px[i + 3] = 255;
        }
    }

    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, c: [f32; 3]) {
        for j in y * self.s..(y + h) * self.s {
            for i in x * self.s..(x + w) * self.s {
                self.dot(i, j, c);
            }
        }
    }
}

/// Levels, cliffs, water, and on them ways, houses and lots.
fn map(area: &Area, towns: &Towns, s: i32, path: &str) {
    let (w, h) = (area.w * s, area.h * s);
    let mut im = Image {
        s,
        w,
        h,
        px: vec![0; (w * h * 4) as usize],
    };
    let mut laid = BTreeMap::new();
    for (p, mask, _) in &towns.paint {
        *laid.entry((p.x, p.y)).or_insert(0u8) |= mask;
    }
    for y in 0..h {
        for x in 0..w {
            let p = Point::new(x / s, y / s);
            let f = |v: i32| ((v % s) as f32 + 0.5) / s as f32;
            let t = Tri::at(f(x), f(y));
            let c = area.cell(p, t).unwrap();
            let up = f32::from(c.level) * 12.0;
            let mut color = match c.form {
                Form::Void => [0.; 3],
                Form::Floor => [104. + up, 146. + up * 0.6, 100. + up],
                Form::Wall { .. } => [96., 74., 62.],
                Form::Liquid { .. } => [60., 120., 160.],
                Form::Fall { .. } => [225., 245., 250.],
            };
            if laid.get(&(p.x, p.y)).is_some_and(|m| m & 1 << t as u8 != 0) {
                color = [232., 206., 140.];
            }
            im.dot(x, y, color);
        }
    }
    for c in &towns.crossings {
        for (x, y, _) in Strip::of(&c.placed).tiles() {
            im.block(x, y, 1, 1, [250.; 3]);
        }
    }
    for t in &towns.towns {
        for l in &t.lots {
            im.block(l.at.x, l.at.y, l.w.into(), l.h.into(), [130., 190., 60.]);
        }
        for b in t.houses.iter().map(|b| &b.building) {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    if b.cell(x, y) != 0 {
                        im.block(b.at.x + x, b.at.y + y, 1, 1, [190., 50., 40.]);
                    }
                }
            }
        }
    }
    save(Path::new(path), w as u32, h as u32, &im.px).unwrap();
    println!("{path}");
}

fn tell(towns: &Towns, content: &Content) {
    for t in &towns.towns {
        println!(
            "  {:18} {:20} at {:3},{:3} level {} homes {:4.1} ruin {:2}: {} houses, {} folk, {} lots, {} things, {} docks, {} gates{}",
            content.settlements.name(t.site.kind),
            t.site.name,
            t.site.at.x,
            t.site.at.y,
            t.site.level,
            t.site.homes,
            t.site.ruin,
            t.houses.len(),
            t.folk.len(),
            t.lots.len(),
            t.things.len(),
            t.docks.len(),
            t.gates.len(),
            if t.square.is_some() { ", square" } else { "" }
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| {
        args.iter()
            .find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(str::to_owned))
    };
    let num = |k: &str, d: f32| get(k).map_or(d, |v| v.parse().unwrap());
    let pair = |v: String, by: char| {
        let (a, b) = v.split_once(by).unwrap();
        (a.parse::<i32>().unwrap(), b.parse::<i32>().unwrap())
    };
    let out = get("out").unwrap_or_else(|| "out/town".into());
    std::fs::create_dir_all(&out).unwrap();
    let content = Arc::new(Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));
    let settings = Settings {
        density: num("density", 1.),
        size: num("towns", 1.),
        ruins: num("ruins", 1.),
        loops: num("loops", 1.),
    };
    let most = num("most", 1.) as u32;
    let mut drawn: BTreeMap<String, u32> = BTreeMap::new();
    let mut off = None;
    for seed in get("seeds").unwrap_or_else(|| "1".into()).split(',') {
        let seed: u64 = seed.parse().unwrap();
        let lay = land::Settings {
            w: num("w", 480.) as i32,
            h: num("h", 360.) as i32,
            ..Default::default()
        };
        let land = land::make(seed, lay, &content, &mut |_, _| true).unwrap();
        let mut took: Vec<f64> = Vec::new();
        let mut towns = Towns::default();
        for _ in 0..num("times", 1.) as usize {
            let start = Instant::now();
            towns = town::plan(seed, &land, &content, &settings, &[]);
            took.push(start.elapsed().as_secs_f64() * 1e3);
        }
        took.sort_by(f64::total_cmp);
        println!(
            "seed {seed}: {} towns, {} roads, {} crossings, {:.0} ms",
            towns.towns.len(),
            towns.roads.len(),
            towns.crossings.len(),
            took[took.len() / 2]
        );
        tell(&towns, &content);
        let mut area = land.area.clone();
        towns.put(&mut area);
        let scale = num("map", 2.) as i32;
        if scale > 0 {
            map(&area, &towns, scale, &format!("{out}/map-{seed}.png"));
        }
        let mut shots: Vec<(String, Point)> = Vec::new();
        if let Some(p) = get("at") {
            let (x, y) = pair(p, ',');
            shots.push((format!("at-{seed}-{x}-{y}"), Point::new(x, y)));
        } else {
            for t in &towns.towns {
                let kind = content.settlements.name(t.site.kind).to_owned();
                if get("kind").is_some_and(|k| k != kind) {
                    continue;
                }
                let n = drawn.entry(kind.clone()).or_default();
                if *n < most {
                    *n += 1;
                    let at = t.site.at;
                    shots.push((format!("{kind}-{seed}-{}-{}", at.x, at.y), at));
                }
            }
        }
        if shots.is_empty() {
            continue;
        }
        let size = get("size").map_or((1200, 900), |v| pair(v, 'x'));
        let size = (size.0 as u32, size.1 as u32);
        let off = off.get_or_insert_with(|| Offscreen::new().unwrap());
        let world = World {
            seed,
            areas: vec![area],
            start: shots[0].1,
            ..World::default()
        };
        let maker = Arc::new(Ready(world, content.clone()));
        let near = Zoom::Near(num("zoom", 1.) as u32);
        let mut looks = view::Settings {
            hour: num("hour", 10.),
            zoom: ZOOMS.iter().position(|z| *z == near).unwrap(),
            ..Default::default()
        };
        let px = num("px", 16.) as u32;
        looks.graphics.say(&format!("density={px}")).unwrap();
        let mut v = Viewer::new(content.clone(), maker.clone(), looks);
        v.patient = true;
        v.resize(size.0, size.1);
        v.wanted();
        v.made(maker.make(seed, &|_, _| true));
        for (name, at) in shots {
            v.go(0, Some(at));
            v.set_seconds(3.0);
            let canvas = off.canvas(size.0, size.1);
            let seen = canvas.create_view(&Default::default());
            v.draw(&mut off.renderer, &seen, None);
            let path = format!("{out}/{name}.png");
            save(
                Path::new(&path),
                size.0,
                size.1,
                &off.read(&canvas).unwrap(),
            )
            .unwrap();
            println!("{path}");
        }
    }
}
