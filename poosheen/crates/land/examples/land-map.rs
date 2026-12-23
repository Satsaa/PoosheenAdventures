//! Draws land as PNG maps: `cargo run --release -p pa_land --example land-map -- key=value ...`
//!
//! `out` folder, `name`, `seeds=1,2`, `w`, `h`, `map=terrain|regions|parts|climate`, `scale` in pixels per
//! tile (negative: tiles per pixel), `columns`, a window `x`, `y`, `dx`, `dy`, `check=5` breaches to list,
//! `times=1`, `pixels=16` for the window in finished tiles, and every setting by its name.
use content::Content;
use core_::{Area, Form, Point, Tri};
use pa_land::{self as land, Settings};
use std::{fs::File, io::BufWriter};

fn level(l: i8) -> [f32; 3] {
    let stops = [
        [70., 110., 86.],
        [104., 146., 104.],
        [152., 154., 104.],
        [164., 150., 122.],
        [180., 166., 150.],
        [178., 178., 176.],
        [180., 192., 206.],
        [200., 212., 226.],
        [220., 228., 238.],
        [240., 244., 250.],
    ];
    stops[(i32::from(l) + 1).clamp(0, 9) as usize]
}

pub fn terrain(a: &Area, p: Point, t: Tri) -> [f32; 3] {
    let c = a.cell(p, t).unwrap();
    match c.form {
        Form::Void => [0.; 3],
        Form::Floor => level(c.level),
        Form::Wall { face, row } => {
            let s = if face.southward() {
                [170., 118., 70.]
            } else {
                [84., 62., 50.]
            };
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
        "heath" => [138., 130., 142.],
        "steppe" => [186., 180., 100.],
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
        Self {
            w,
            h,
            px: vec![20; (w * h * 3) as usize],
        }
    }

    /// Draws a window of the map, `s` pixels per tile, or one pixel per `-s` tiles.
    fn draw(
        &mut self,
        at: (i32, i32),
        s: i32,
        from: Point,
        size: (i32, i32),
        color: impl Fn(Point, Tri) -> [f32; 3],
    ) {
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
        e.write_header()
            .unwrap()
            .write_image_data(&self.px)
            .unwrap();
        println!("{path}");
    }
}

/// A window of an area as an area of its own.
fn cut(a: &Area, at: Point, size: (i32, i32)) -> Area {
    let mut out = Area::new("Window", a.kind, 0, 0);
    (out.w, out.h) = (size.0.min(a.w - at.x), size.1.min(a.h - at.y));
    for y in 0..out.h {
        for x in 0..out.w {
            let p = Point::new(at.x + x, at.y + y);
            out.tiles.push(a.tiles[a.index(p)]);
            out.flow.push(a.flow_at(p));
        }
    }
    out
}

/// Numbers of one land, and the likeliest to be wondered at among its neighbours.
fn stats(l: &land::Land, content: &Content) {
    let m = land::measure::measure(l, content);
    println!("  {m:.3?}");
    let of = |b: u16| content.biomes.iter().nth(b as usize).unwrap();
    let mut met: Vec<_> = land::measure::meetings(&l.area)
        .into_iter()
        .filter(|((a, b), _)| {
            land::measure::unlike(&of(*a).2.likes, &of(*b).2.likes) > land::measure::UNLIKELY
        })
        .collect();
    met.sort_by_key(|(_, m)| std::cmp::Reverse(m.open));
    for ((a, b), m) in met.iter().take(5) {
        println!(
            "  {} beside {}: {} at {},{}",
            of(*a).1,
            of(*b).1,
            m.open,
            m.at.x,
            m.at.y
        );
    }
    let mut size = vec![0u32; content.biomes.iter().count()];
    for o in l.area.owner.iter().flatten().filter(|o| **o != u16::MAX) {
        size[l.area.regions[*o as usize].biome as usize] += 1;
    }
    let all: u32 = size.iter().sum();
    let shares: Vec<String> = size
        .iter()
        .enumerate()
        .map(|(b, n)| format!("{} {:.1}", of(b as u16).1, 100.0 * *n as f32 / all as f32))
        .collect();
    println!("  biomes % {}", shares.join(", "));
    // The rare ones, by size.
    let mut tiles = vec![0u32; l.area.regions.len()];
    for o in l.area.owner.iter().flatten().filter(|o| **o != u16::MAX) {
        tiles[l.area.regions[*o as usize].parent.unwrap_or(*o) as usize] += 1;
    }
    let rare = (l.area.regions.iter().zip(&tiles))
        .filter(|(r, _)| r.parent.is_none() && of(r.biome).2.weight < 0.1)
        .map(|(r, n)| {
            format!(
                "{} ({} tiles at {},{})",
                r.name,
                n / 4,
                r.label.x,
                r.label.y
            )
        });
    println!("  rare {}", rare.collect::<Vec<_>>().join("; "));
    let some = l
        .area
        .regions
        .iter()
        .rev()
        .step_by(l.area.regions.len() / 24 + 1);
    println!(
        "  names {}",
        some.map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ")
    );
    let arms = l.rivers.iter().filter_map(|r| match r.from {
        land::End::River(..) => Some(format!("{},{}>{:?}", r.line[0].x, r.line[0].y, r.to)),
        _ => None,
    });
    let raised = l.patches.all.iter().filter(|p| p.level > 0);
    let small = raised.clone().filter(|p| p.size < 4 * 60).count();
    println!("  raised {}, small {small}", raised.count());
    println!("  arms {}", arms.collect::<Vec<_>>().join(" "));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| {
        args.iter()
            .find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(str::to_owned))
    };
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
        woods: num("woods", d.woods),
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
    let seeds: Vec<u64> = get("seeds")
        .unwrap_or_else(|| "1".into())
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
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
                    println!(
                        "  {:>7.0} ms {}",
                        last.1.elapsed().as_secs_f64() * 1e3,
                        last.0
                    );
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
        if get("lines").is_some() {
            // Rivers through the window, corner by corner.
            for (n, r) in land.rivers.iter().enumerate() {
                let inside =
                    |p: &&Point| (x..x + size.0).contains(&p.x) && (y..y + size.1).contains(&p.y);
                let seen: Vec<String> = (r.line.iter().filter(inside))
                    .map(|p| format!("{},{}", p.x - x, p.y - y))
                    .collect();
                if !seen.is_empty() {
                    let wide = r.width.last();
                    println!(
                        "  river {n} {:?} to {:?}, {wide:?} wide: {}",
                        r.from,
                        r.to,
                        seen.join(" ")
                    );
                }
            }
        }
        if get("stats").is_some() {
            stats(&land, &content);
        }
        if get("check").is_some() {
            let found = land::check(a);
            println!("seed {seed}: {} breaches", found.len());
            for b in found.iter().take(num("check", 5.) as usize) {
                println!("  {b}");
            }
        }
        if let Some(px) = get("pixels") {
            // As the player sees it: a window of the finished tiles, 16 or 32 pixels each.
            let window = cut(a, Point::new(x, y), size);
            let mut set = tiles::Tileset::new(&content, px.parse().unwrap());
            let c = tiles::preview::compose(&mut set, &window, 0.3, tiles::Layer::Front);
            let colors = tiles::preview::light(
                &c,
                &art::Palette::new(&content.ramps),
                &art::preview::Sky::DAY,
            );
            let mut image = Image::new(c.w, c.h);
            for (k, v) in colors.iter().enumerate() {
                image.px[3 * k..3 * k + 3].copy_from_slice(&v[..3]);
            }
            image.save(&format!(
                "{out}/{}-{seed}.png",
                get("name").unwrap_or_else(|| "pixels".into())
            ));
            continue;
        }
        let at = (
            i as i32 % columns * (px(size.0) + 4),
            i as i32 / columns * (px(size.1) + 4),
        );
        let map = get("map").unwrap_or_else(|| "terrain".into());
        let hue = |b: u16| {
            content
                .biomes
                .iter()
                .nth(b as usize)
                .map_or([90.; 3], |(_, n, _)| biome(n))
        };
        sheet.draw(at, scale, Point::new(x, y), size, |p, t| {
            let ground = terrain(a, p, t);
            let o = a.owner[a.index(p)][t as usize];
            let c = a.cell(p, t).unwrap();
            match map.as_str() {
                "climate" => {
                    let (warm, wet) = land.climate.at(p, c.level);
                    if o == u16::MAX {
                        ground
                    } else {
                        [250. * warm, 170. - 60. * (warm - 0.5).abs(), 250. * wet]
                    }
                }
                "regions" | "parts" if o != u16::MAX => {
                    let r = &a.regions[o as usize];
                    let whole = |o: u16| {
                        if map == "parts" {
                            o
                        } else {
                            a.regions[o as usize].parent.unwrap_or(o)
                        }
                    };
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
    if get("pixels").is_none() {
        sheet.save(&format!(
            "{out}/{}.png",
            get("name").unwrap_or_else(|| "terrain".into())
        ));
    }
}
