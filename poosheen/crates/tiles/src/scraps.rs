//! Grounds that pass into one another. Each reaches into the other along their edge, scraps and tufts of it lie
//! farther out, and some grounds have other ground showing in their midst or strewn about what stands there.

use crate::around::Around;
use crate::bake::Stock;
use crate::key::{Key, Layer, Phase};
use crate::lay::Laid;
use crate::noise::{hash, noise, unit};
use crate::paint;
use art::Bitmap;
use content::{Layer as Coat, Material};
use core::f32::consts::TAU;
use core_::{Cell, Dir8, Form, Point, Tri};

/// How far scraps reach from their middle, about, in tiles.
const SIZES: [f32; 3] = [0.17, 0.34, 0.6];
/// The farthest a pixel of a scrap lies, by its size.
const RIM: f32 = 1.3;
pub const SHAPES: u8 = 8;
/// How far from the edge the last scraps lie, in tiles.
const FAR: f32 = 3.2;
/// Tiles after which the edge between two grounds repeats.
pub const PERIOD: [f32; 2] = [8.0, 4.0];
/// Scraps lie over edges, and the higher the more to the south.
const ORDER: i32 = 1 << 24;

/// Which grounds have no edge between them.
pub struct Passes {
    n: usize,
    known: Vec<bool>,
}

impl Passes {
    pub fn of(materials: &[Material]) -> Self {
        let pairs = materials
            .iter()
            .flat_map(|a| materials.iter().map(move |b| a.passes_into(b)));
        Self {
            n: materials.len(),
            known: pairs.collect(),
        }
    }

    pub fn between(&self, a: u16, b: u16) -> bool {
        let (a, b) = (usize::from(a), usize::from(b));
        a != b && a < self.n && b < self.n && self.known[a * self.n + b]
    }

    fn any(&self, a: u16) -> bool {
        let from = usize::from(a) * self.n;
        self.known
            .get(from..from + self.n)
            .is_some_and(|k| k.contains(&true))
    }
}

/// How deep into the other ground a place `s` lies, 0 at the edge and 1 where the last of the one ground ends, as
/// what [`edge`] must be above for the ground that reaches out to be there.
pub fn needs(s: f32) -> f32 {
    0.5 + 0.42 * libm::powf(s.clamp(0.0, 1.0), 1.5)
}

/// Decides between two grounds at a place in tiles. Both sides of an edge ask it, so they agree on every pixel.
/// Noise lies on a grid as the tiles do, and the line between two grounds would run dead straight along it for half a
/// tile here and there. So the place is wound about before it is asked for.
pub fn edge([u, v]: [f32; 2]) -> f32 {
    let wind = |seed: u32| 0.25 * (noise(u, v, 0.45, PERIOD, seed) - 0.5);
    let (x, y) = (u + wind(0x9a57), v + wind(0x9a58));
    noise(x, y, 0.62, PERIOD, 0x9a55) * 0.57
        + noise(x, y, 0.27, PERIOD, 0x9a56) * 0.25
        + noise(u, v, 0.09, PERIOD, 0x9a59) * 0.18
}

impl Around<'_> {
    /// Whether something of a ground may lie on all of these pixels about a place `by` in a tile: everything there
    /// is level with it, and that ground or what it passes into.
    pub fn takes(&self, p: Point, by: Point, level: i8, m: u16, reach: [f32; 3]) -> bool {
        self.about(p, by, reach, |c| {
            c.form == Form::Floor
                && c.level == level
                && (c.material == m || self.passes.between(c.material, m))
        })
    }

    /// Whether all tiles in reach of a place `by` in a tile are of a kind.
    pub fn about(
        &self,
        p: Point,
        by: Point,
        [side, up, down]: [f32; 3],
        fits: impl Fn(&Cell) -> bool,
    ) -> bool {
        let px = self.px as f32;
        let tile = |v: i32, by: f32| v + (by / px).floor() as i32;
        let (x0, x1) = (tile(p.x, by.x as f32 - side), tile(p.x, by.x as f32 + side));
        let (y0, y1) = (tile(p.y, by.y as f32 - up), tile(p.y, by.y as f32 + down));
        (y0..=y1).all(|y| {
            (x0..=x1).all(|x| {
                let tile = self.area.tile(Point::new(x, y));
                tile.is_none_or(|t| t.cells.iter().all(&fits))
            })
        })
    }

    /// The same for something on a liquid, down to the triangle: creeks are narrow. What a stream carries stays where
    /// that runs about the same way.
    pub fn floats(
        &self,
        p: Point,
        by: Point,
        on: Cell,
        flow: Option<Dir8>,
        [side, up, down]: [f32; 3],
    ) -> bool {
        let px = self.px as f32;
        // The box in tiles from the tile's corner, with whole pixels.
        let (x0, x1) = ((by.x as f32 - side) / px, (by.x as f32 + side + 1.0) / px);
        let (y0, y1) = ((by.y as f32 - up) / px, (by.y as f32 + down + 1.0) / px);
        // The way from a side to the middle of a tile that is open to what lies between two places along that side.
        let peak = |from: f32, to: f32| {
            let m = 0.5f32.clamp(from, to);
            m.min(1.0 - m)
        };
        let fits = |c: &Cell| {
            matches!(c.form, Form::Liquid { .. })
                && (c.level, c.material) == (on.level, on.material)
        };
        let along = |q: Point| {
            let (Some(a), Some(b)) = (flow, self.area.flow_at(q)) else {
                return true;
            };
            let ((ax, ay), (bx, by)) = (a.delta(), b.delta());
            ax * bx + ay * by > 0
        };
        (y0.floor() as i32..=y1.floor() as i32).all(|y| {
            (x0.floor() as i32..=x1.floor() as i32).all(|x| {
                let q = Point::new(p.x + x, p.y + y);
                let Some(tile) = self.area.tile(q) else {
                    return true;
                };
                let (left, right) = ((x0 - x as f32).max(0.0), (x1 - x as f32).min(1.0));
                let (top, low) = ((y0 - y as f32).max(0.0), (y1 - y as f32).min(1.0));
                if right <= left || low <= top {
                    return true;
                }
                along(q)
                    && Tri::ALL.iter().all(|t| {
                        let touched = match t {
                            Tri::N => top < peak(left, right),
                            Tri::S => 1.0 - low < peak(left, right),
                            Tri::W => left < peak(top, low),
                            Tri::E => 1.0 - right < peak(top, low),
                        };
                        !touched || fits(&tile.cells[*t as usize])
                    })
            })
        })
    }
}

fn scrap(
    a: &Around,
    p: Point,
    by: Point,
    level: i8,
    m: u16,
    size: usize,
    id: u32,
    out: &mut Vec<Laid>,
) {
    let r = SIZES[size] * RIM * a.px as f32 + 1.0;
    if !a.takes(p, by, level, m, [r; 3]) {
        return;
    }
    out.push(Laid {
        key: Key::Scrap {
            material: m,
            size: size as u8,
            shape: (unit(id, 9) * f32::from(SHAPES)) as u8,
        },
        at: p,
        by,
        layer: Layer::Worn,
        order: ORDER + p.y * a.px + by.y,
        level,
    });
}

/// What lies on a whole tile of ground from the grounds around it, and what shows through it.
pub fn about(a: &Around, p: Point, c: Cell, out: &mut Vec<Laid>) {
    if !a.passes.any(c.material) {
        return;
    }
    let dice = hash(p.x, p.y, 0x5c4a);
    let px = a.px as f32;
    let place = |id: u32| Point::new((unit(id, 1) * px) as i32, (unit(id, 2) * px) as i32);
    // It looks about at random: the nearer another ground, and the more of it, the more often it finds some.
    for k in 0..5 {
        let id = hash(k, 1, dice);
        let far = 0.6 + (FAR - 0.6) * unit(id, 3);
        let way = TAU * unit(id, 4);
        let q = Point::new(
            p.x + (libm::cosf(way) * far).round() as i32,
            p.y + (libm::sinf(way) * far).round() as i32,
        );
        let there = a.cell(q, Tri::S);
        if there.form != Form::Floor
            || there.level != c.level
            || !a.passes.between(c.material, there.material)
            || unit(id, 5) > 1.15 - far / FAR
        {
            continue;
        }
        let by = place(id);
        let strewn = &a.strewn[usize::from(there.material)];
        // Cracks and the like stay in their own ground.
        let many = |l: &Coat| if l.inlaid() { 0.0 } else { paint::crowd(l) };
        let all: f32 = strewn.iter().map(many).sum();
        if unit(id, 6) < 0.5 || all <= 0.0 {
            let size = usize::from(far < 1.5 && unit(id, 7) < 0.55)
                + usize::from(far < 2.2 && unit(id, 8) < 0.5);
            scrap(a, p, by, c.level, there.material, size, id, out);
            continue;
        }
        // One of what is common there.
        let mut at = unit(id, 7) * all;
        let layer = strewn.iter().position(|l| {
            at -= many(l);
            at <= 0.0 && many(l) > 0.0
        });
        let Some(layer) = layer else { continue };
        if a.takes(
            p,
            by,
            c.level,
            there.material,
            paint::reach(&strewn[layer], px, None),
        ) {
            out.push(Laid {
                key: Key::Strew {
                    material: there.material,
                    layer: layer as u8,
                    variant: (id >> 7) as u8 % crate::key::HEAPS,
                    lone: true,
                    flow: None,
                },
                at: p,
                by,
                layer: Layer::Strew,
                order: p.y * a.px + by.y,
                level: c.level,
            });
        }
    }
    let Some(own) = a.material(c.material) else {
        return;
    };
    for (i, (m, many)) in own.bares.iter().enumerate() {
        let id = hash(i as i32, 2, dice);
        // They gather in places, a few together, and elsewhere there are none.
        let (x, y) = (p.x as f32 + 0.5, p.y as f32 + 0.5);
        let gather = noise(
            x,
            y,
            6.0,
            [8192.0; 2],
            0xba4e ^ (i as u32) << 9 ^ u32::from(c.material),
        );
        let field = ((gather - 0.45) * 5.0).clamp(0.0, 2.5);
        if unit(id, 0) < many * field {
            let size = (unit(id, 3) * 2.99) as usize;
            scrap(a, p, place(id), c.level, m.index, size, id, out);
        }
    }
}

/// Strews a ground about what stands on a tile, `far` tiles around, thinning out.
pub fn litter(a: &Around, p: Point, m: u16, far: f32, seed: u32, out: &mut Vec<Laid>) {
    let c = a.cell(p, Tri::S);
    if c.form != Form::Floor {
        return;
    }
    let many = (4.5 * far * far).round() as i32;
    for k in 0..many {
        let id = hash(k, 3, seed);
        // Densest in the middle.
        let away = far * unit(id, 3);
        let way = TAU * unit(id, 4);
        let px = a.px as f32;
        let x = (0.5 + libm::cosf(way) * away) * px;
        // A crown is seen from the south: what it lets fall lies before its trunk rather than behind.
        let y = (0.6 + libm::sinf(way) * away * 0.8) * px;
        let q = Point::new(p.x + (x / px).floor() as i32, p.y + (y / px).floor() as i32);
        let by = Point::new((x as i32).rem_euclid(a.px), (y as i32).rem_euclid(a.px));
        let size = if away < far * 0.5 {
            1 + usize::from(unit(id, 5) < 0.4)
        } else {
            usize::from(unit(id, 5) < 0.35)
        };
        // On its own ground it would not show, and it is not blown up a wall or into the water.
        if a.cell(q, Tri::S).material != m {
            scrap(a, q, by, c.level, m, size, id, out);
        }
    }
}

impl Stock {
    /// A ragged patch of a ground, with its middle at the pivot.
    pub(crate) fn scrap(&self, material: u16, size: u8, shape: u8) -> Bitmap {
        let p = self.px as f32;
        let r = SIZES[usize::from(size)] * p;
        let id = hash(
            i32::from(shape),
            i32::from(size),
            0x5c4b ^ u32::from(material),
        );
        let (sin, cos) = libm::sincosf(TAU * unit(id, 0));
        let slim = 0.62 + 0.38 * unit(id, 1);
        let m = (r * RIM).ceil() as i32 + 1;
        let wide = 2 * m;
        let mut out = Bitmap::new(wide as u16, wide as u16, Point::new(m, m));
        // Anywhere in its ground's pattern, but the same for all of its pixels.
        let phase: Phase = (shape % 4, shape / 4);
        for y in 0..wide {
            for x in 0..wide {
                let (dx, dy) = ((x - m) as f32 + 0.5, (y - m) as f32 + 0.5);
                let (along, across) = (dx * cos + dy * sin, dy * cos - dx * sin);
                let d = (along * along + (across / slim).powi(2)).sqrt() / r;
                if d >= RIM {
                    continue;
                }
                let at = [(x as f32 + 0.5) / p, (y as f32 + 0.5) / p];
                let n = noise(at[0], at[1], (r / p).max(0.2), [4.0; 2], id) * 0.55
                    + noise(at[0], at[1], 0.13, [4.0; 2], id ^ 7) * 0.45;
                if n > 0.5 + (d - 0.72) * 0.85 {
                    out.texels[(y * wide + x) as usize] =
                        self.ground_texel(material, phase, x, y, 0, 0.0);
                }
            }
        }
        out
    }
}
