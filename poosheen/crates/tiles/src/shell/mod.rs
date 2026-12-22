//! Houses, towers and castles for any footprint, put together from a [`Shell`] of the content.
//!
//! A building is a few layers of height over its footprint: walls, roof, parapet, chimney, awning. They are
//! seen as the rest of the world is: a tile of height is a tile up the screen. Each column of pixels is
//! walked from the viewer to the back, so whatever stands in front hides what is behind, for any footprint.
//!
//! The picture is made once and cut by the row of tiles each pixel stands on. Drawn with the sprites by those
//! rows, whoever walks into the arm of an L is in front of one part and behind the other.

mod form;
mod look;

use crate::bake::{Stock, line};
use crate::key::{Key, Layer};
use crate::lay::Laid;
use crate::noise::{hash, noise, unit};
use art::Bitmap;
use content::{Ref, RoofForm, Shell};
use core_::{Building, Point};
use form::{Block, S, blocks};
use look::Choice;
use std::sync::OnceLock;

/// A building that was laid, apart from where it stands.
pub struct Plan {
    pub building: Building,
    picture: OnceLock<Vec<Bitmap>>,
}

impl Plan {
    /// The same for all buildings that look the same.
    pub fn of(b: &Building) -> Building {
        Building {
            at: Point::default(),
            level: 0,
            ..b.clone()
        }
    }

    pub const fn new(building: Building) -> Self {
        Self {
            building,
            picture: OnceLock::new(),
        }
    }
}

/// One piece for each row of tiles.
pub fn lay(b: &Building, plan: u32, px: i32, out: &mut Vec<Laid>) {
    for row in 0..b.h {
        let y = b.at.y + i32::from(row);
        out.push(Laid {
            key: Key::Shell { plan, row },
            at: b.at,
            by: Point::default(),
            layer: Layer::Front,
            order: (y + 1) * px,
            level: b.level,
        });
    }
}

pub fn bake(stock: &Stock, plan: u32, row: u8) -> Bitmap {
    let plan = &stock.plans[plan as usize];
    let rows = plan.picture.get_or_init(|| {
        let (hits, frame) = raster(stock, &plan.building);
        cut(stock, &plan.building, &hits, &frame)
    });
    rows[row as usize].clone()
}

/// One of a weighted few.
fn pick<T: Copy>(from: &[(T, f32)], dice: u32) -> Option<T> {
    let all: f32 = from.iter().map(|f| f.1).sum();
    let mut left = unit(dice, 0) * all;
    for (v, w) in from {
        left -= w;
        if left < 0.0 {
            return Some(*v);
        }
    }
    from.last().map(|f| f.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Wall,
    Roof,
    /// The low wall around a level roof.
    Parapet,
    Chimney,
    Awning,
    /// What shows of the inside of a ruin.
    Floor,
    Rafter,
}

/// Matter over one pixel of ground.
#[derive(Clone, Copy)]
struct Slab {
    kind: Kind,
    block: u8,
    low: i32,
    high: i32,
}

#[derive(Clone, Copy)]
struct Hit {
    kind: Kind,
    block: u8,
    /// Ground pixel it stands over, and how high it is.
    x: i32,
    y: i32,
    z: i32,
    /// Pixels below the top of its matter.
    under: i32,
    /// Whether that matter ends here toward the viewer, so its thickness is seen.
    edge: bool,
}

/// Where the picture lies about the footprint's corner.
struct Frame {
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
}

/// A building with everything about it decided, in pixels.
struct House<'a> {
    b: &'a Building,
    shell: &'a Shell,
    blocks: Vec<Block>,
    choice: Choice,
    /// Ramp of the beams in its walls.
    beams: u16,
    px: f32,
    /// The main walls' height.
    tall: f32,
    over: f32,
    chimney: Option<[i32; 4]>,
    /// West and east end, and the ground line, of a cloth over a door.
    awning: Option<[i32; 3]>,
}

impl<'a> House<'a> {
    fn new(stock: &'a Stock, b: &'a Building) -> Self {
        let shell = &stock.shells[b.shell as usize];
        let px = stock.px as f32;
        let tall = (shell.storey * f32::from(b.floors.max(1)) * px).round();
        let roof = pick(&shell.roof.forms, hash(b.seed as i32, 1, 0x4007)).unwrap_or(RoofForm::Hip);
        let over = (shell.roof.overhang * px).round();
        // The eaves reach down before the wall, so they start higher by as much and leave its floors free.
        let lift = if matches!(roof, RoofForm::Flat { .. }) {
            0.0
        } else {
            (over * (1.0 + shell.roof.pitch) + 0.06 * px).round()
        };
        let blocks = blocks(b, shell, px, roof, tall + lift);
        let mut house = Self {
            b,
            shell,
            blocks,
            choice: Choice::of(shell, b),
            beams: shell
                .frame
                .map_or(0, |f| stock.material(f.material.index).ramp.index),
            px,
            tall,
            over,
            chimney: None,
            awning: None,
        };
        house.chimney = house.place_chimney();
        house.awning = house.place_awning();
        house
    }

    fn dice(&self, n: i32) -> u32 {
        hash(self.b.seed as i32, n, 0x40b5e)
    }

    fn place_chimney(&self) -> Option<[i32; 4]> {
        let (_, likely) = self.shell.chimney?;
        if unit(self.dice(2), 0) >= likely || self.b.ruin > 60 {
            return None;
        }
        let k = self.blocks.first()?;
        let (x0, x1) = (-k.sides[form::W], k.sides[form::E]);
        let (y0, y1) = (-k.sides[form::N], k.sides[S]);
        let half = (0.2 * self.px).round();
        let left = unit(self.dice(3), 0) < 0.5;
        // Beside the ridge, toward one end of the house.
        let (x, y) = if k.lengthwise {
            (
                if left {
                    x0 + 0.75 * self.px
                } else {
                    x1 - 0.75 * self.px
                },
                (y0 + y1) / 2.0 + 0.2 * self.px,
            )
        } else {
            (
                if left {
                    x0 + 0.6 * self.px
                } else {
                    x1 - 0.6 * self.px
                },
                y0 + 0.4 * (y1 - y0),
            )
        };
        Some([x - half, y - half, x + half, y + half * 0.8].map(|v| v.round() as i32))
    }

    fn place_awning(&self) -> Option<[i32; 3]> {
        let a = self.shell.awning.as_ref()?;
        let (dx, dy) = *self.b.doors.first()?;
        if unit(self.dice(4), 0) >= a.likely || self.b.ruin > 20 {
            return None;
        }
        let line = (f32::from(dy) + 1.0) * self.px;
        let (from, to) = self
            .blocks
            .iter()
            .filter(|k| (k.sides[S] - line).abs() < 0.5)
            .map(|k| k.run(S))
            .find(|(a, b)| (*a..*b).contains(&((f32::from(dx) + 0.5) * self.px)))?;
        // Over the door, and over the bays beside it as far as there are any.
        let bays = i32::from(a.wide.max(1));
        let first = i32::from(dx) - (unit(self.dice(5), 0) * bays as f32) as i32;
        let x0 = (first as f32 * self.px).max(from) + 2.0;
        let x1 = ((first + bays) as f32 * self.px).min(to) - 2.0;
        Some([x0, x1, line].map(|v| v.round() as i32))
    }

    /// Height of the roof's surface over a point, and the block it belongs to. Blocks with walls of one
    /// height share a roof: the highest of theirs.
    fn roof(&self, x: f32, y: f32, tower: bool) -> Option<(usize, f32)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, k)| k.tower == tower)
            .filter_map(|(i, k)| {
                let (_, d) = k.nearest(x, y);
                let over = if k.roof == RoofForm::Gable || k.roof == RoofForm::Hip {
                    self.over
                } else {
                    0.0
                };
                if d < -over {
                    return None;
                }
                Some((i, k.walls + self.rise(k, x, y)))
            })
            .fold(None, |a: Option<(usize, f32)>, b| match a {
                Some(a) if a.1 >= b.1 => Some(a),
                _ => Some(b),
            })
    }

    fn rise(&self, k: &Block, x: f32, y: f32) -> f32 {
        if matches!(k.roof, RoofForm::Flat { .. }) {
            return 0.0;
        }
        // Towers are narrow, so theirs are steep.
        let pitch = if k.tower { 1.3 } else { self.shell.roof.pitch };
        k.slope(x, y).1 * pitch
    }

    /// Share of a ruin's wall left standing at a place, 0 to 1.
    fn stands(&self, block: usize, x: f32, y: f32) -> f32 {
        // As it is on the wall's outer face, so that its broken top is level across its thickness.
        let (side, d) = self.blocks[block].nearest(x, y);
        let (dx, dy) = form::SIDES[side];
        let (x, y) = (x + dx * d, y + dy * d);
        let n =
            |size: f32, s: u32| noise(x / self.px, y / self.px, size, [64.0; 2], self.b.seed ^ s);
        let gone = f32::from(self.b.ruin) / 100.0;
        (1.4 - gone * (0.5 + 1.1 * n(1.4, 1) + 0.25 * n(0.3, 2))).clamp(0.12, 1.0)
    }

    fn roofed(&self, x: f32, y: f32) -> bool {
        let n =
            |size: f32, s: u32| noise(x / self.px, y / self.px, size, [64.0; 2], self.b.seed ^ s);
        let gone = f32::from(self.b.ruin) / 100.0;
        gone <= 0.0 || n(1.3, 3) * 0.8 + n(0.25, 4) * 0.2 > gone * 0.95
    }

    /// Everything over a pixel of ground.
    fn slabs(&self, x: i32, y: i32, out: &mut Vec<Slab>) {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let ruin = self.b.ruin > 0;
        for tower in [false, true] {
            // How deep inside the walls, by the block one is deepest in.
            let inside = self
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, k)| k.tower == tower)
                .map(|(i, k)| (i, k.nearest(fx, fy).1))
                .fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
            let Some((over, height)) = self.roof(fx, fy, tower) else {
                continue;
            };
            let k = &self.blocks[over];
            let within = inside.1 > 0.0;
            let roofed = self.roofed(fx, fy);
            let thick = (0.1 * self.px).round();
            if within {
                // The roof lies on it.
                let top = height - if roofed { thick } else { 0.0 };
                if ruin {
                    let ring = 0.2 * self.px;
                    out.push(Slab {
                        kind: Kind::Floor,
                        block: inside.0 as u8,
                        low: -1,
                        high: 0,
                    });
                    if inside.1 < ring {
                        let left = self.stands(inside.0, fx, fy);
                        out.push(Slab {
                            kind: Kind::Wall,
                            block: inside.0 as u8,
                            low: 0,
                            high: if left >= 1.0 {
                                top
                            } else {
                                (k.walls * left).min(top)
                            } as i32,
                        });
                    }
                } else {
                    out.push(Slab {
                        kind: Kind::Wall,
                        block: inside.0 as u8,
                        low: 0,
                        high: top as i32,
                    });
                }
            }
            match k.roof {
                RoofForm::Flat { parapet, crenels } if within => {
                    if roofed {
                        out.push(Slab {
                            kind: Kind::Roof,
                            block: over as u8,
                            low: (height - thick) as i32,
                            high: height as i32,
                        });
                    }
                    let ring = (0.2 * self.px).round();
                    if inside.1 < ring && (!ruin || self.stands(inside.0, fx, fy) >= 1.0) {
                        let (side, _) = self.blocks[inside.0].nearest(fx, fy);
                        let along = if side % 4 == 2 { y } else { x };
                        // Half a tile from one crenel to the next, counted so that corners are high.
                        let quarter = (self.px / 4.0) as i32;
                        let gap = crenels && (along + quarter / 2).div_euclid(quarter) % 2 != 0;
                        let up = parapet * self.px * if gap { 0.45 } else { 1.0 };
                        out.push(Slab {
                            kind: Kind::Parapet,
                            block: inside.0 as u8,
                            low: height as i32,
                            high: (height + up).round() as i32,
                        });
                    }
                }
                RoofForm::Flat { .. } => {}
                _ if roofed => out.push(Slab {
                    kind: Kind::Roof,
                    block: over as u8,
                    low: (height - thick).round() as i32,
                    high: height.round() as i32,
                }),
                _ => {
                    // Rafters stay a while longer than what lay on them.
                    let (side, _, _) = k.slope(fx, fy);
                    let along = if side % 4 == 2 { y } else { x };
                    let every = (self.px * 0.5) as i32;
                    let id = hash(along.div_euclid(every), side as i32, self.b.seed);
                    if within
                        && along.rem_euclid(every) < 2
                        && unit(id, 1) > f32::from(self.b.ruin) / 90.0
                    {
                        out.push(Slab {
                            kind: Kind::Rafter,
                            block: over as u8,
                            low: height as i32 - 3,
                            high: height as i32 - 1,
                        });
                    }
                }
            }
        }
        if let Some([x0, y0, x1, y1]) = self.chimney
            && (x0..x1).contains(&x)
            && (y0..y1).contains(&y)
        {
            let ridge = self.roof((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, false);
            let high = ridge.map_or(0.0, |r| r.1) + 0.5 * self.px;
            out.push(Slab {
                kind: Kind::Chimney,
                block: 0,
                low: 0,
                high: high as i32,
            });
        }
        if let Some([x0, x1, line]) = self.awning
            && (x0..x1).contains(&x)
        {
            let out_by = y - line;
            let long = (0.34 * self.px) as i32;
            if (0..long).contains(&out_by) {
                let high = (1.38 * self.px) as i32 - out_by * 3 / 5;
                out.push(Slab {
                    kind: Kind::Awning,
                    block: 0,
                    low: high - 2,
                    high,
                });
            }
        }
    }
}

/// What is seen at each pixel.
fn raster<'a>(stock: &'a Stock, b: &'a Building) -> ((House<'a>, Vec<Option<Hit>>), Frame) {
    let house = House::new(stock, b);
    let px = stock.px;
    let edge = house.over as i32 + px / 8 + 1;
    let deepest = i32::from(b.w).max(i32::from(b.h)) * px;
    let high = house.tall
        + house.px
            * (1.0
                + house
                    .shell
                    .towers
                    .as_ref()
                    .map_or(0.0, |t| t.over + 1.6 * f32::from(t.wide)))
        + deepest as f32 / 2.0 * house.shell.roof.pitch;
    let (w, h) = (i32::from(b.w) * px, i32::from(b.h) * px);
    let frame = Frame {
        x0: -edge,
        y0: -edge - high as i32,
        w: w + 2 * edge,
        h: h + 2 * edge + high as i32 + px / 2,
    };
    let mut hits: Vec<Option<Hit>> = vec![None; (frame.w * frame.h) as usize];
    let (mut here, mut before) = (Vec::new(), Vec::new());
    for x in frame.x0..frame.x0 + frame.w {
        before.clear();
        // From the viewer to the back. What is there already stands in front.
        for y in (-edge..h + edge + px / 2).rev() {
            here.clear();
            house.slabs(x, y, &mut here);
            for s in &here {
                let ahead = before
                    .iter()
                    .filter(|o: &&Slab| o.kind == s.kind && (o.high - s.high).abs() <= 4)
                    .map(|o| o.high)
                    .max();
                // Matter that goes on toward the viewer hides all of this but its top.
                let low = s.low.max(ahead.map_or(i32::MIN, |a| a - 1));
                for z in (low + 1..=s.high).rev() {
                    let row = y - z - frame.y0;
                    if !(0..frame.h).contains(&row) {
                        continue;
                    }
                    let slot = &mut hits[(row * frame.w + x - frame.x0) as usize];
                    if slot.is_none() {
                        *slot = Some(Hit {
                            kind: s.kind,
                            block: s.block,
                            x,
                            y,
                            z,
                            under: s.high - z,
                            edge: ahead.is_none(),
                        });
                    }
                }
            }
            core::mem::swap(&mut here, &mut before);
        }
    }
    ((house, hits), frame)
}

/// Paints the picture and hands each pixel to the row of tiles it stands on.
fn cut(
    stock: &Stock,
    b: &Building,
    (house, hits): &(House, Vec<Option<Hit>>),
    f: &Frame,
) -> Vec<Bitmap> {
    let pivot = Point::new(-f.x0, -f.y0);
    let mut rows: Vec<Bitmap> = (0..b.h)
        .map(|_| Bitmap::new(f.w as u16, f.h as u16, pivot))
        .collect();
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= f.w || y >= f.h {
            None
        } else {
            hits[(y * f.w + x) as usize]
        }
    };
    for y in 0..f.h {
        for x in 0..f.w {
            let Some(hit) = at(x, y) else { continue };
            // Outlined against the world, and where it stands well before another part of itself.
            let sides = [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| at(x + dx, y + dy));
            let outer = sides.iter().any(Option::is_none);
            let before = sides[..2].iter().chain([&sides[3]]).flatten().any(|o| {
                (o.kind != hit.kind || o.block != hit.block)
                    && hit.y - o.y > 4
                    && hit.kind != Kind::Floor
            });
            let (ink, face, material) = house.look(stock, &hit);
            let texel = if outer && hit.kind != Kind::Floor {
                line(ink.ramp, &face)
            } else {
                let mut ink = ink;
                if before {
                    ink.step = 0.0;
                }
                crate::bake::texel(&ink, &face, hit.z.max(0) as f32, stock.material(material))
            };
            let row = (hit.y / stock.px).clamp(0, i32::from(b.h) - 1);
            // What leans out over the next row still belongs to its wall.
            let row = if hit.kind == Kind::Awning || hit.kind == Kind::Roof {
                let block = &house.blocks[hit.block as usize];
                let line = house
                    .awning
                    .filter(|_| hit.kind == Kind::Awning)
                    .map_or(block.sides[S], |a| a[2] as f32);
                row.min((line / house.px).ceil() as i32 - 1).max(0)
            } else {
                row
            };
            rows[row as usize].texels[(y * f.w + x) as usize] = texel;
        }
    }
    rows
}

/// The tiles' triangles its blocks fill, to compare with the footprint.
#[cfg(test)]
pub fn filled(stock: &Stock, b: &Building) -> Vec<u8> {
    let house = House::new(stock, b);
    let mut out = vec![0; b.cells.len()];
    for (i, mask) in out.iter_mut().enumerate() {
        let (x, y) = (i as i32 % i32::from(b.w), i as i32 / i32::from(b.w));
        for t in core_::Tri::ALL {
            let (dx, dy): (i32, i32) = t.side().delta();
            let at = |v: i32, d: i32| (v as f32 + 0.5 + d as f32 * 0.3) * house.px;
            let in_one = house
                .blocks
                .iter()
                .any(|k| !k.tower && k.nearest(at(x, dx), at(y, dy)).1 > 0.0);
            *mask |= u8::from(in_one) << t as u8;
        }
    }
    out
}

#[cfg(test)]
pub fn walls(stock: &Stock, b: &Building) -> (u16, u16) {
    House::new(stock, b).choice.walls()
}

fn index<T>(r: Option<Ref<T>>) -> u16 {
    r.map_or(0, |r| r.index)
}
