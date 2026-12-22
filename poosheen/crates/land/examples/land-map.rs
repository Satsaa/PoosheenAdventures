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
        let a = land::draft(*seed, s, &content);
        if get("check").is_some() {
            let found = land::check(&a);
            println!("seed {seed}: {} breaches", found.len());
            for b in found.iter().take(num("check", 5.) as usize) {
                println!("  {b}");
            }
        }
        let at = (i as i32 % columns * (px(size.0) + 4), i as i32 / columns * (px(size.1) + 4));
        sheet.draw(at, scale, Point::new(x, y), size, |p, t| terrain(&a, p, t));
    }
    sheet.save(&format!("{out}/{}.png", get("name").unwrap_or_else(|| "terrain".into())));
}
