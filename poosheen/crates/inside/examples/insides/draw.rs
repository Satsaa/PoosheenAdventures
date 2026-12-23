//! Floors as the game would show them, composed on the processor, and plans of them with what is what.

use art::preview::{Lamp, Rgb, Sky, lit};
use art::sheet::Cover;
use art::{Baker, Bitmap, Palette};
use content::{Content, Ref};
use core_::{Dir8, Form, Point, Tile};
use graph::plan::{Bar, Gift};
use pa_inside::{Brief, Inside};
use std::collections::BTreeMap;
use std::path::Path;
use tiles::{Layer, Tileset, preview};

pub struct Studio<'c> {
    content: &'c Content,
    set: Tileset,
    palette: Palette,
    drawings: BTreeMap<(u16, u8, u8), Bitmap>,
    px: i32,
}

pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub rgb: Vec<[u8; 3]>,
}

impl Picture {
    pub fn new(w: i32, h: i32, fill: [u8; 3]) -> Self {
        Self {
            w,
            h,
            rgb: vec![fill; (w * h) as usize],
        }
    }

    pub fn save(&self, path: &Path) {
        let file = std::io::BufWriter::new(std::fs::File::create(path).expect("a file to write"));
        let mut e = png::Encoder::new(file, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .and_then(|mut w| w.write_image_data(self.rgb.as_flattened()))
            .expect("a picture");
    }
}

impl<'c> Studio<'c> {
    pub fn new(content: &'c Content, px: u16) -> Self {
        Self {
            content,
            set: Tileset::new(content, px),
            palette: Palette::new(&content.ramps),
            drawings: BTreeMap::new(),
            px: i32::from(px),
        }
    }

    /// A floor lit by its lamps over its own dimness.
    pub fn draw(&mut self, inside: &Inside, floor: usize) -> Picture {
        let area = &inside.areas[floor];
        // Light stays in its room and on the walls around it.
        let mut rooms = vec![0u32; area.tiles.len()];
        for r in inside.rooms.iter().filter(|r| r.area as usize == floor) {
            for p in &r.tiles {
                rooms[area.index(*p)] = r.node + 1;
            }
        }
        let room = |p: Point| if area.has(p) { rooms[area.index(p)] } else { 0 };
        let px = self.px;
        let mut c = preview::compose(&mut self.set, area, 0.3, Layer::Front);
        // Where each pixel stands on the ground, for the light.
        let mut ground: Vec<(f32, f32)> = (0..c.w * c.h)
            .map(|i| ((i % c.w) as f32, (i / c.w) as f32))
            .collect();
        let mut lamps: Vec<(Lamp, u32)> = Vec::new();
        let mut things: Vec<&core_::Placed> = area.things.iter().collect();
        things.sort_by_key(|t| (t.at.y + i32::from(t.span.1), t.at.x));
        for t in things {
            let thing = &self.content.things[Ref::new(t.thing)];
            let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
            let (x, y) = (t.at.x * px + w * px / 2, t.at.y * px + h * px / 2);
            if let Some(l) = &thing.light {
                let part = |s: u32| (l.color >> s & 255) as f32 / 255.0 * l.power;
                let lamp = Lamp {
                    at: [x as f32, y as f32 + 0.3 * px as f32, l.height * px as f32],
                    reach: l.reach * px as f32 * 1.15,
                    color: [part(16), part(8), part(0)],
                };
                lamps.push((lamp, room(t.at)));
            }
            if thing.span.is_some() {
                continue;
            }
            let Some((model, _)) = thing
                .models
                .get(t.seed as usize % thing.models.len().max(1))
            else {
                continue;
            };
            let aside = thing.aside.filter(|_| {
                t.facing != Dir8::S && pa_inside::laws::whole_wall(area, t.at).is_some()
            });
            let model = &self.content.models[aside.unwrap_or(*model)];
            let links: Vec<Dir8> = if model.joins() {
                Dir8::CARDINAL
                    .into_iter()
                    .filter(|d| {
                        area.things
                            .iter()
                            .any(|o| o.thing == t.thing && o.at == t.at.step(*d))
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let bits = links.iter().fold(0u8, |b, d| b | 1 << *d as u8);
            let facing = if model.views == 1 { Dir8::S } else { t.facing };
            let b = self
                .drawings
                .entry((t.thing, facing as u8, bits))
                .or_insert_with(|| {
                    if model.joins() {
                        Baker::new(&model.joined(&links), px as u16).bake("idle", 0, facing)
                    } else {
                        Baker::new(model, px as u16).bake("idle", 0, facing)
                    }
                });
            for j in 0..i32::from(b.h) {
                for i in 0..i32::from(b.w) {
                    let (u, v) = (x - b.pivot.x + i, y - b.pivot.y + j);
                    let Some(texel) = b.get(i, j).filter(|t| t.cover != Cover::None) else {
                        continue;
                    };
                    if u >= 0 && v >= 0 && u < c.w && v < c.h {
                        let k = (v * c.w + u) as usize;
                        c.texels[k] = *texel;
                        ground[k] = (u as f32, y as f32 + 0.3 * px as f32);
                    }
                }
            }
        }
        let sky = |dim: f32| Sky {
            sun: Sky::DAY.sun * (0.25 + 0.75 * dim),
            fill: 0.16 + 0.26 * dim,
            tint: [0.30 + 0.7 * dim, 0.27 + 0.73 * dim, 0.42 + 0.58 * dim] as Rgb,
            ..Sky::DAY
        };
        let dim = area.dim.unwrap_or(1.0);
        const BLOCK: i32 = 16;
        let mut out = Picture::new(c.w, c.h, [13, 9, 24]);
        for by in 0..=(c.h - 1) / BLOCK {
            for bx in 0..=(c.w - 1) / BLOCK {
                let mid = ((bx * BLOCK + 8) as f32, (by * BLOCK + 8) as f32);
                let near: Vec<(Lamp, u32)> = lamps
                    .iter()
                    .filter(|l| {
                        (l.0.at[0] - mid.0).abs() < l.0.reach + 24.0
                            && (l.0.at[1] - mid.1).abs() < l.0.reach + 24.0
                    })
                    .copied()
                    .collect();
                let tile = Point::new(bx * BLOCK / px, by * BLOCK / px);
                let here = room(tile);
                let shade = if area.has(tile) {
                    area.shade.get(area.index(tile)).copied().unwrap_or(1.0)
                } else {
                    1.0
                };
                let sky = sky(dim * shade);
                let near: Vec<Lamp> = near
                    .iter()
                    .filter(|l| here == 0 || l.1 == here || l.1 == 0)
                    .map(|l| l.0)
                    .collect();
                for y in by * BLOCK..((by + 1) * BLOCK).min(c.h) {
                    for x in bx * BLOCK..((bx + 1) * BLOCK).min(c.w) {
                        let k = (y * c.w + x) as usize;
                        let t = &c.texels[k];
                        if t.cover == Cover::None {
                            continue;
                        }
                        let (gx, gy) = ground[k];
                        let at = [gx, gy, f32::from(t.height)];
                        let rgb = lit(t, at, &self.palette, &sky, &near);
                        out.rgb[k] = rgb.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
                    }
                }
            }
        }
        out
    }
}

/// Letters of three by five dots, a row to three bits.
fn dots(c: char) -> u16 {
    match c.to_ascii_uppercase() {
        'A' => 0o25755,
        'B' => 0o65656,
        'C' => 0o34443,
        'D' => 0o65556,
        'E' => 0o74647,
        'F' => 0o74644,
        'G' => 0o34553,
        'H' => 0o55755,
        'I' => 0o72227,
        'J' => 0o11152,
        'K' => 0o55655,
        'L' => 0o44447,
        'M' => 0o57755,
        'N' => 0o65555,
        'O' => 0o25552,
        'P' => 0o65644,
        'Q' => 0o25563,
        'R' => 0o65655,
        'S' => 0o34216,
        'T' => 0o72222,
        'U' => 0o55557,
        'V' => 0o55552,
        'W' => 0o55775,
        'X' => 0o55255,
        'Y' => 0o55222,
        'Z' => 0o71247,
        '0' => 0o75557,
        '1' => 0o26227,
        '2' => 0o61247,
        '3' => 0o61216,
        '4' => 0o55711,
        '5' => 0o74616,
        '6' => 0o34652,
        '7' => 0o71222,
        '8' => 0o25252,
        '9' => 0o25316,
        '-' => 0o00700,
        '.' => 0o00002,
        ',' => 0o00024,
        ':' => 0o02020,
        '+' => 0o02720,
        '!' => 0o22202,
        _ => 0,
    }
}

impl Picture {
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        for j in y.max(0)..(y + h).min(self.h) {
            for i in x.max(0)..(x + w).min(self.w) {
                self.rgb[(j * self.w + i) as usize] = c;
            }
        }
    }
    fn write(&mut self, x: i32, y: i32, text: &str, c: [u8; 3]) {
        for (k, ch) in text.chars().enumerate() {
            let d = dots(ch);
            for b in 0..15 {
                if d >> (14 - b) & 1 == 1 {
                    let (i, j) = (b % 3, b / 3);
                    self.fill(x + k as i32 * 8 + i * 2, y + j * 2, 2, 2, c);
                }
            }
        }
    }
    fn line(&mut self, a: (i32, i32), b: (i32, i32), wide: i32, c: [u8; 3]) {
        let n = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max(1);
        for k in 0..=n {
            let (x, y) = (a.0 + (b.0 - a.0) * k / n, a.1 + (b.1 - a.1) * k / n);
            self.fill(x - wide / 2, y - wide / 2, wide, wide, c);
        }
    }
}

/// A plan of a floor: rooms by their purpose, ways with what they ask for, the way to the end in yellow.
pub fn plan(content: &Content, brief: &Brief, inside: &Inside, floor: usize) -> Picture {
    const T: i32 = 18;
    let area = &inside.areas[floor];
    let mut p = Picture::new(area.w * T, area.h * T + 40, [22, 20, 34]);
    for y in 0..area.h {
        for x in 0..area.w {
            let c = match area
                .tile(Point::new(x, y))
                .and_then(Tile::whole)
                .map(|c| (c.form, c.level))
            {
                Some((Form::Floor, 0)) => [88, 86, 104],
                Some((Form::Floor, _)) => [128, 122, 150],
                Some((Form::Liquid { .. }, _)) => [52, 86, 150],
                Some((Form::Wall { .. }, _)) => [48, 44, 66],
                _ => continue,
            };
            p.fill(x * T, y * T, T - 1, T - 1, c);
        }
    }
    for r in inside.rooms.iter().filter(|r| r.area as usize == floor) {
        for t in &r.tiles {
            if matches!(
                area.tile(*t).and_then(Tile::whole).map(|c| c.form),
                Some(Form::Void)
            ) {
                p.fill(t.x * T, t.y * T, T - 1, T - 1, [30, 24, 44]);
            }
        }
    }
    for t in &area.things {
        let thing = &content.things[Ref::new(t.thing)];
        let (w, h) = (i32::from(t.span.0) * T, i32::from(t.span.1) * T);
        let c = if thing.gate.is_some() {
            [220, 90, 70]
        } else if thing.mechanism.is_some() {
            [230, 150, 70]
        } else if thing.light.is_some() {
            [250, 220, 130]
        } else if thing.solid {
            [120, 100, 84]
        } else {
            [96, 110, 100]
        };
        p.fill(t.at.x * T + 5, t.at.y * T + 5, w - 11, h - 11, c);
    }
    let middle = |t: &[Point]| {
        let n = t.len().max(1) as i32;
        (
            t.iter().map(|p| p.x * T + T / 2).sum::<i32>() / n,
            t.iter().map(|p| p.y * T + T / 2).sum::<i32>() / n,
        )
    };
    let room = |n: u32| inside.rooms.iter().find(|r| r.node == n);
    for w in inside
        .ways
        .iter()
        .filter(|w| w.area as usize == floor && !w.tiles.is_empty())
    {
        let (Some(a), Some(b)) = (room(w.from), room(w.to)) else {
            continue;
        };
        let c = if w.sight {
            [90, 150, 160]
        } else if w.secret {
            [190, 110, 220]
        } else if a.critical && b.critical {
            [250, 220, 90]
        } else {
            [170, 170, 180]
        };
        let m = middle(&w.tiles);
        p.line(middle(&a.tiles), m, 2, c);
        p.line(m, middle(&b.tiles), if w.one_way { 6 } else { 2 }, c);
        let bar = match &w.bar {
            Bar::Open if w.one_way => "one way".to_owned(),
            Bar::Open => String::new(),
            b => b.describe(content),
        };
        p.fill(m.0 - 4, m.1 - 4, 8, 8, c);
        p.write(m.0 + 7, m.1 - 5, &bar, [255, 140, 110]);
    }
    for s in inside.foes.iter().filter(|s| s.area as usize == floor) {
        p.write(s.at.x * T + 5, s.at.y * T + 4, "x", [255, 80, 80]);
    }
    for r in inside.rooms.iter().filter(|r| r.area as usize == floor) {
        let (x, y) = middle(&r.tiles);
        let name = format!("{} {}", r.node, content.rooms[r.purpose].name);
        p.write(x - name.len() as i32 * 4, y - 12, &name, [255, 255, 255]);
        let holds: Vec<String> = r
            .gifts
            .iter()
            .map(|g| match g {
                Gift::Item(t) => content.things[*t].name.clone(),
                Gift::Signal(s) => format!("signal {s}"),
            })
            .collect();
        let holds = holds.join(", ");
        p.write(x - holds.len() as i32 * 4, y + 4, &holds, [160, 240, 160]);
    }
    let _ = brief;
    let title = format!(
        "{} - {}",
        inside.areas[floor].name, content.ideas[inside.idea].name
    );
    p.write(10, area.h * T + 14, &title, [255, 255, 255]);
    p
}
