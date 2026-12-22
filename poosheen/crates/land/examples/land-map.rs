//! Draws land as PNG maps. `land-map [out] [seed] [width] [height] [scale] [key=value ...]`
use content::Content;
use core_::{Area, Form, Point, Tri};
use pa_land::{self as land, Settings};
use std::{fs::File, io::BufWriter};

fn level(l: i8) -> [f32; 3] {
    let stops = [
        [70., 110., 86.], [104., 146., 104.], [152., 154., 104.], [164., 150., 122.], [180., 166., 150.],
        [178., 178., 176.], [180., 192., 206.], [200., 212., 226.], [220., 228., 238.], [240., 244., 250.],
    ];
    stops[(i32::from(l) + 1).clamp(0, 9) as usize]
}

pub fn terrain(a: &Area, p: Point, t: Tri) -> [f32; 3] {
    let c = a.cell(p, t).unwrap();
    match c.form {
        Form::Void => [0.; 3],
        Form::Floor => level(c.level),
        Form::Wall { face, row } => {
            let s = if face.southward() { [170., 118., 70.] } else { [84., 62., 50.] };
            let f = if face.diagonal() { 0.9 } else { 1.0 } * if row == 1 { 1.12 } else { 1.0 };
            s.map(|v| v * f)
        }
        Form::Liquid { depth } => {
            let d = f32::from(depth.min(16)) / 16.0;
            [70. - 50. * d, 150. - 104. * d, 165. - 90. * d]
        }
        Form::Fall { .. } => [225., 245., 250.],
    }
}

fn biome(name: &str) -> [f32; 3] {
    match name {
        "taiga" => [77., 120., 115.],
        "tundra" => [160., 172., 170.],
        "meadow" => [118., 160., 96.],
        "forest" => [60., 108., 76.],
        "coast" => [190., 176., 126.],
        "lake" => [92., 146., 140.],
        "marsh" => [104., 116., 84.],
        "hills" => [156., 150., 90.],
        "desert" => [206., 164., 98.],
        "highland" => [142., 128., 126.],
        "mountain" => [170., 172., 184.],
        "badlands" => [178., 104., 78.],
        "beach" => [240., 218., 150.],
        _ => [200., 80., 200.],
    }
}

struct Image {
    w: i32,
    h: i32,
    px: Vec<u8>,
}

impl Image {
    fn new(w: i32, h: i32) -> Self {
        Self { w, h, px: vec![20; (w * h * 3) as usize] }
    }

    /// Draws a window of the map, `s` pixels per tile, or one pixel per `-s` tiles.
    fn draw(&mut self, at: (i32, i32), s: i32, from: Point, size: (i32, i32), color: impl Fn(Point, Tri) -> [f32; 3]) {
        let (up, down) = (s.max(1), (-s).max(1));
        for y in 0..size.1 * up / down {
            for x in 0..size.0 * up / down {
                let p = Point::new(from.x + x * down / up, from.y + y * down / up);
                let f = |v: i32| ((v % up) as f32 + 0.5) / up as f32;
                let c = color(p, Tri::at(f(x), f(y)));
                self.dot(at.0 + x, at.1 + y, c);
            }
        }
    }

    fn dot(&mut self, x: i32, y: i32, c: [f32; 3]) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            for k in 0..3 {
                self.px[((y * self.w + x) * 3) as usize + k] = c[k].clamp(0., 255.) as u8;
            }
        }
    }

    fn save(&self, path: &str) {
        let file = BufWriter::new(File::create(path).unwrap());
        let mut e = png::Encoder::new(file, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.write_header().unwrap().write_image_data(&self.px).unwrap();
        println!("{path}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(str::to_owned));
    let num = |k: &str, d: f32| get(k).map_or(d, |v| v.parse().unwrap());
    let out = get("out").unwrap_or_else(|| "out".into());
    let content = Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let d = Settings::default();
    let s = Settings {
        w: num("w", 480.) as i32,
        h: num("h", 360.) as i32,
        islandiness: num("islandiness", d.islandiness),
        straightness: num("straightness", d.straightness),
        influence: num("influence", d.influence),
        hilliness: num("hilliness", d.hilliness),
        water_depth: num("water_depth", d.water_depth),
        waters: num("waters", d.waters),
        water_size: num("water_size", d.water_size),
        water_variety: num("water_variety", d.water_variety),
        rivers: num("rivers", d.rivers),
        river_size: num("river_size", d.river_size),
        river_variety: num("river_variety", d.river_variety),
        region_size: num("region_size", d.region_size),
        region_variety: num("region_variety", d.region_variety),
        part_size: num("part_size", d.part_size),
        part_variety: num("part_variety", d.part_variety),
    };
    let scale = num("scale", 4.) as i32;
    let seeds: Vec<u64> = get("seeds").unwrap_or_else(|| "1".into()).split(',').map(|v| v.parse().unwrap()).collect();
    let columns = num("columns", libm::ceilf(libm::sqrtf(seeds.len() as f32))) as i32;
    let rows = (seeds.len() as i32 + columns - 1) / columns;
    let (x, y) = (num("x", 0.) as i32, num("y", 0.) as i32);
    let size = (num("dx", s.w as f32) as i32, num("dy", s.h as f32) as i32);
    let px = |v: i32| if scale > 0 { v * scale } else { v / -scale };
    let mut sheet = Image::new(columns * (px(size.0) + 4), rows * (px(size.1) + 4));
    for (i, seed) in seeds.iter().enumerate() {
        let start = std::time::Instant::now();
        let mut last = (String::new(), start);
        let made = land::make(*seed, s, &content, &mut |word, _| {
            if word != last.0 {
                if get("times").is_some() && !last.0.is_empty() {
                    println!("  {:>7.0} ms {}", last.1.elapsed().as_secs_f64() * 1e3, last.0);
                }
                last = (word.to_owned(), std::time::Instant::now());
            }
            true
        });
        let land = made.expect("nobody stopped it");
        let a = &land.area;
        println!(
            "seed {seed}: {:.0} ms, {} runs, {} lakes, {} rivers, {} falls, {} regions, {} parts, {} patches, {} touches",
            start.elapsed().as_secs_f64() * 1e3,
            land.runs.len(),
            land.lakes.len(),
            land.rivers.len(),
            land.rivers.iter().map(|r| r.falls.len()).sum::<usize>(),
            a.regions.iter().filter(|r| r.parent.is_none()).count(),
            a.regions.iter().filter(|r| r.parent.is_some()).count(),
            land.patches.all.len(),
            land.patches.touches.len(),
        );
        if get("check").is_some() {
            let found = land::check(a);
            println!("seed {seed}: {} breaches", found.len());
            for b in found.iter().take(num("check", 5.) as usize) {
                println!("  {b}");
            }
        }
        let at = (i as i32 % columns * (px(size.0) + 4), i as i32 / columns * (px(size.1) + 4));
        let map = get("map").unwrap_or_else(|| "terrain".into());
        let hue = |b: u16| content.biomes.iter().nth(b as usize).map_or([90.; 3], |(_, n, _)| biome(n));
        sheet.draw(at, scale, Point::new(x, y), size, |p, t| {
            let ground = terrain(a, p, t);
            let o = a.owner[a.index(p)][t as usize];
            let c = a.cell(p, t).unwrap();
            match map.as_str() {
                "climate" => {
                    let (warm, wet) = land.climate.at(p, c.level);
                    if o == u16::MAX { ground } else { [250. * warm, 170. - 60. * (warm - 0.5).abs(), 250. * wet] }
                }
                "regions" | "parts" if o != u16::MAX => {
                    let r = &a.regions[o as usize];
                    let whole = |o: u16| if map == "parts" { o } else { a.regions[o as usize].parent.unwrap_or(o) };
                    let edge = t.neighbours(p).iter().any(|(q, u)| {
                        a.has(*q) && {
                            let n = a.owner[a.index(*q)][*u as usize];
                            n != u16::MAX && whole(n) != whole(o)
                        }
                    });
                    let base = hue(r.biome);
                    if !matches!(c.form, Form::Floor) {
                        ground
                    } else if edge {
                        base.map(|v| v * 0.55)
                    } else {
                        let up = 0.94 + 0.03 * f32::from(c.level);
                        base.map(|v| v * up)
                    }
                }
                _ => ground,
            }
        });
    }
    sheet.save(&format!("{out}/{}.png", get("name").unwrap_or_else(|| "terrain".into())));
}
