//! From a piece's name to its pixels.

mod band;
mod course;
mod earth;
mod eave;
mod hang;
mod rock;
pub mod stair;
mod surface;
mod wall;

pub use rock::Hit as Struck;
pub use wall::up_wall;

use crate::key::{Key, Mask, Phase, WHOLE};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, grows, main_ramp, reach, stands, thing};
use crate::shell::Plan;
use art::{Bitmap, Texel, sheet::Cover};
use content::{Layer, Look, Material, Shell, Span};
use core_::{Dir8, Point, Tri};

/// Frames in the loop of what flows, and of what sways.
pub const FLOW_FRAMES: u8 = 8;
pub const SWAY_FRAMES: u8 = 8;
/// How long what sways takes for that.
const SWAY: f32 = 3.0;

/// Everything baking needs of the content.
pub struct Stock {
    /// Pixels to a tile.
    pub px: i32,
    pub materials: Vec<Material>,
    /// What lies about on each, taken out of its ground.
    pub strewn: Vec<Vec<Layer>>,
    /// The ground of each as walls and roofs show it: with its cracks, which nobody strews there.
    pub built: Vec<Look>,
    pub spans: Vec<Span>,
    pub shells: Vec<Shell>,
    /// Buildings laid so far, each sort once.
    pub plans: Vec<Plan>,
    /// Tiles and the like that lie on their roofs.
    pub pieces: crate::shell::Pieces,
}

/// A baked piece: a picture for each frame, all of one size and pivot.
#[derive(Clone, Debug)]
pub struct Piece {
    pub frames: Vec<Bitmap>,
    /// How long the loop takes.
    pub seconds: f32,
}

/// What moves of a piece.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stirs {
    /// What grows or lies on land.
    Growth,
    /// Water and the like, and what lies on it.
    Flow,
}

impl Stock {
    pub fn stirs(&self, key: &Key) -> Option<Stirs> {
        let land = match key {
            Key::Ground { .. } => true,
            Key::Strew { .. } => !self.afloat(key),
            _ => false,
        };
        (self.frames(key) > 1).then_some(if land { Stirs::Growth } else { Stirs::Flow })
    }

    pub fn frames(&self, key: &Key) -> u8 {
        match *key {
            Key::Ground { material, .. } => {
                if self.materials[material as usize]
                    .ground
                    .layers
                    .iter()
                    .any(|l| l.stirs > 0)
                {
                    SWAY_FRAMES
                } else {
                    1
                }
            }
            Key::Strew {
                material, layer, ..
            } => {
                if self.strewn[material as usize][layer as usize].stirs > 0 {
                    SWAY_FRAMES
                } else {
                    1
                }
            }
            Key::Fall { .. } => FLOW_FRAMES,
            Key::Hang(h) => {
                if [false, true]
                    .iter()
                    .any(|r| h.own(*r).is_some_and(|o| o.pours))
                {
                    FLOW_FRAMES
                } else {
                    1
                }
            }
            Key::Band(b) => band::frames(b.style),
            Key::Wall(_)
            | Key::Liquid { .. }
            | Key::Scrap { .. }
            | Key::Cap { .. }
            | Key::Skirt(_)
            | Key::Stair(_)
            | Key::Span(_)
            | Key::Shell { .. } => 1,
        }
    }

    /// How far a piece is ahead of the clock, in 64ths of a second. Wind comes from the west and crosses the
    /// map, so what stands farther along bends later.
    pub fn ahead(&self, key: &Key, at: Point) -> u16 {
        if !matches!(key, Key::Strew { .. }) || self.frames(key) == 1 {
            return 0;
        }
        if self.afloat(key) {
            // No wind bends what lies on a liquid, and nothing there happens at once.
            let own = unit(hash(at.x, at.y, 0xaf10), 0);
            return (own * self.seconds(key) * 64.0) as u16;
        }
        // Seconds for each tile east and south. Uneven, so that no gust is a straight line for long.
        let late = at.x as f32 * 0.17
            + at.y as f32 * 0.07
            + noise(at.x as f32, at.y as f32, 4.0, [8192.0; 2], 0x91d) * 0.9;
        ((-late).rem_euclid(SWAY) * 64.0) as u16
    }

    /// Whether it lies on a liquid.
    fn afloat(&self, key: &Key) -> bool {
        matches!(key, Key::Strew { material, .. } if self.material(*material).liquid.is_some())
    }

    fn seconds(&self, key: &Key) -> f32 {
        use crate::key::Style;
        let liquid = match *key {
            Key::Strew { material, .. } if self.afloat(key) => material,
            Key::Fall { material, .. } => material,
            Key::Band(b) => match b.style {
                Style::Shore { liquid, .. } => liquid,
                Style::Shoal(m)
                | Style::Wash(m)
                | Style::Froth(m)
                | Style::Mist(m)
                | Style::Brink(m)
                | Style::Spill(m)
                | Style::Spray(m) => m,
                _ => return SWAY,
            },
            _ => return SWAY,
        };
        let speed = self.materials[liquid as usize]
            .liquid
            .as_ref()
            .map_or(0.5, |l| l.speed);
        let slow = if matches!(key, Key::Fall { .. }) {
            0.4
        } else {
            1.0
        };
        (slow / speed.max(0.1)).clamp(0.4, 4.0)
    }

    pub fn bake(&self, key: &Key) -> Piece {
        self.bake_paced(key, 1.0)
    }

    /// How many drawings a piece has where there are so many times as many as usual: one at least.
    fn many(&self, key: &Key, pace: f32) -> u8 {
        match self.frames(key) {
            1 => 1,
            n => libm::roundf(f32::from(n) * pace).max(1.0) as u8,
        }
    }

    /// The same with so many times the drawings to its motion, which takes as long as before.
    pub fn bake_paced(&self, key: &Key, pace: f32) -> Piece {
        let n = self.many(key, pace);
        let mut frames: Vec<Bitmap> = (0..n)
            .map(|f| self.picture(key, f32::from(f) / f32::from(n)))
            .collect();
        crop(&mut frames);
        Piece {
            frames,
            seconds: self.seconds(key),
        }
    }

    fn picture(&self, key: &Key, time: f32) -> Bitmap {
        match key {
            Key::Ground {
                material,
                phase,
                corners,
                mask,
            } => self.tile(*mask, |x, y| {
                self.ground_texel(*material, *phase, x, y, *corners, time)
            }),
            Key::Strew {
                material,
                layer,
                variant,
                lone,
                flow,
            } => self.strewn(*material, *layer, *variant, *lone, *flow, time, false),
            Key::Scrap {
                material,
                size,
                shape,
            } => self.scrap(*material, *size, *shape),
            Key::Liquid { material, mask } => {
                self.tile(*mask, |x, y| self.liquid_texel(*material, x, y))
            }
            Key::Fall {
                spring,
                material,
                flow,
                phase,
                north,
                mask,
            } => self.tile(*mask, |x, y| {
                if north
                    .and_then(|n| n.meet(x, y, self.px))
                    .is_some_and(|m| m.open)
                {
                    return Texel::default();
                }
                let water = self.fall_texel(*material, *flow, *phase, x, y, time);
                if let Some((rock, run)) = spring {
                    let stone = self.built_ink(*rock, &self.spot(*phase, x, y, 0.0));
                    let lip = texel(&stone, &facing(*flow), 0.0, self.material(*rock));
                    self.vault(x, y, *run, true, lip, water)
                } else {
                    water
                }
            }),
            Key::Wall(w) => {
                let mut b = if self.coursed(w.material) {
                    self.tile(w.mask, |x, y| self.wall_texel(w, x, y))
                } else {
                    self.rock_wall(w)
                };
                if let Some((water, run)) = w.mouth {
                    for y in 0..self.px {
                        for x in 0..self.px {
                            let back = self.px - 1;
                            let (u, v) = match w.face {
                                Dir8::S => (x, y),
                                Dir8::N => (back - x, back - y),
                                Dir8::W => (y, back - x),
                                _ => (back - y, x),
                            };
                            let t = &mut b.texels[(y * self.px + x) as usize];
                            *t = self.vault(u, v, run, false, *t, self.liquid_texel(water, x, y));
                        }
                    }
                }
                b
            }
            Key::Cap {
                material,
                phase,
                open,
                mask,
            } if !self.coursed(*material) && self.rock_of(*material).is_some() => {
                self.rock_cap(*material, *phase, open, *mask)
            }
            Key::Cap {
                material,
                phase,
                open,
                mask,
            } => self.tile(*mask, |x, y| self.cap_texel(*material, *phase, open, x, y)),
            Key::Skirt(s) if !self.coursed(s.material) => self.rock_skirt(s),
            Key::Skirt(s) => self.tile(s.mask, |x, y| self.skirt_texel(s, x, y, None)),
            Key::Hang(h) if h.under.iter().flatten().any(|o| self.hangs_in_stones(o)) => {
                self.rock_hang(h, time)
            }
            Key::Hang(h) => self.tile(h.mask, |x, y| self.hang_texel(h, x, y, time)),
            Key::Band(b) => self.band(b, time),
            Key::Stair(s) => self.tile(s.mask, |x, y| self.stair_texel(s, x, y)),
            Key::Span(s) => crate::span::bake(self, s),
            Key::Shell { plan, row, part } => crate::shell::bake(self, *plan, *row, *part),
        }
    }

    /// Whether water shows a piece that stands at it or over it: see [`Self::bake_mirrored`].
    pub fn mirrors(&self, key: &Key) -> bool {
        match key {
            Key::Wall(w) => w.face.southward(),
            Key::Span(s) => !crate::span::climbs(&self.spans[s.span as usize]),
            // What lies on water has no image in it, nor has what lies flat beside it.
            Key::Strew {
                material, layer, ..
            } => !self.afloat(key) && stands(&self.strewn[*material as usize][*layer as usize]),
            Key::Shell { .. } => true,
            _ => false,
        }
    }

    /// A piece as still water before it or under it shows it. A pixel is as high above the water as it says, and its
    /// row is where the water shows it if that lies as high as what the piece belongs to.
    pub fn bake_mirrored(&self, key: &Key, pace: f32) -> Option<Piece> {
        let mut frames = match key {
            _ if !self.mirrors(key) => return None,
            Key::Wall(w) => vec![self.wall_mirrored(w)],
            Key::Span(s) => vec![crate::span::bake_mirrored(self, s)],
            Key::Strew {
                material,
                layer,
                variant,
                lone,
                flow,
            } => {
                let n = self.many(key, pace);
                let seen = |f: u8| {
                    let time = f32::from(f) / f32::from(n);
                    self.strewn(*material, *layer, *variant, *lone, *flow, time, true)
                };
                (0..n).map(seen).collect()
            }
            Key::Shell { plan, row, part } => {
                vec![crate::shell::bake_mirrored(self, *plan, *row, *part)?]
            }
            _ => return None,
        };
        // All drawings of a motion have one size.
        if frames.len() > 1 {
            alike(&mut frames);
        }
        crop(&mut frames);
        Some(Piece {
            frames,
            seconds: self.seconds(key),
        })
    }

    /// The pixels of some of a tile's triangles, from what each place has.
    fn tile(&self, mask: Mask, at: impl Fn(i32, i32) -> Texel) -> Bitmap {
        let mut b = Bitmap::new(self.px as u16, self.px as u16, Point::new(0, 0));
        for y in 0..self.px {
            for x in 0..self.px {
                if mask == WHOLE || mask & (1 << triangle(x, y, self.px) as u8) != 0 {
                    b.texels[(y * self.px + x) as usize] = at(x, y);
                }
            }
        }
        b
    }

    /// A few loose things about the pivot, or one with its foot on it. Those farther south stand in front.
    fn strewn(
        &self,
        material: u16,
        layer: u8,
        variant: u8,
        lone: bool,
        flow: Option<Dir8>,
        time: f32,
        under: bool,
    ) -> Bitmap {
        let p = self.px as f32;
        let l = &self.strewn[material as usize][layer as usize];
        let [side, up, down] = reach(l, p, flow);
        let id = hash(
            i32::from(variant),
            i32::from(layer),
            surface::seed(material),
        );
        let mut feet = vec![[0.0f32; 2]];
        if !lone {
            // Within three quarters of a tile to each side, 0.6 up and 0.4 down.
            let n = 2 + (unit(id, 0) * 4.0) as u32;
            feet = (0..n)
                .map(|k| {
                    // Denser about the middle.
                    let away = |a: u32| (unit(id, k * 4 + a) + unit(id, k * 4 + a + 1)) - 1.0;
                    let x = away(1) * (0.75 * p - side).max(0.0);
                    let (hi, lo) = ((0.6 * p - up).max(0.0), (0.4 * p - down).max(0.0));
                    let y = -hi + (away(3) + 1.0) / 2.0 * (hi + lo);
                    [x.round(), y.round()]
                })
                .collect();
            feet.sort_by(|a, b| b[1].total_cmp(&a[1]));
        }
        let m = self.px;
        let size = 2 * m;
        let high = if under { 3 * m } else { size };
        let mut b = Bitmap::new(size as u16, high as u16, Point::new(m, m));
        let own = self.material(material);
        let part = |k: usize, at: [f32; 2]| thing(l, own, at, hash(k as i32, 3, id), p, time, flow);
        // Rows from its spot down to where each meets the ground: a stone lies about its spot, all else grows from it.
        // One that does not rise at all has no such row.
        let low = |k: usize| {
            if grows(l) {
                return Some(0.0);
            }
            let wide = side.ceil() as i32;
            let rises = |y: i32| {
                let mut row = (-wide..=wide).filter_map(|x| part(k, [x as f32, y as f32]));
                row.any(|ink| ink.rise > 0.0)
            };
            let mut rows = (-m..=m).rev();
            rows.find(|y| rises(*y)).map(|y| y as f32)
        };
        let lows: Vec<Option<f32>> = if under {
            (0..feet.len()).map(low).collect()
        } else {
            Vec::new()
        };
        for y in 0..high {
            for x in 0..size {
                let at = [(x - m) as f32, (y - m) as f32];
                let ink = feet.iter().enumerate().find_map(|(k, f)| {
                    let (right, down) = (at[0] - f[0], at[1] - f[1]);
                    if !under {
                        return Some((part(k, [right, down])?, 0.0));
                    }
                    // In water each is itself, upside down about the row where it meets the ground.
                    let low = lows[k]?;
                    let up = down - low;
                    if up <= 0.0 {
                        return None;
                    }
                    let ink = part(k, [right, low - up])?;
                    Some((Ink { rise: 0.0, ..ink }, up))
                });
                if let Some((ink, up)) = ink {
                    b.texels[(y * size + x) as usize] = texel(&ink, &FLAT, up, own);
                }
            }
        }
        b
    }

    pub fn material(&self, i: u16) -> &Material {
        &self.materials[i as usize]
    }

    /// A material's wall, or its ground when it has none.
    pub fn wall_look(&self, i: u16) -> &Look {
        let own = self.material(i).wall.as_ref();
        own.unwrap_or(&self.built[i as usize])
    }

    pub fn wall_ramp(&self, i: u16) -> u16 {
        main_ramp(self.wall_look(i), self.material(i))
    }

    pub fn foam(&self, i: u16) -> Option<u16> {
        self.material(i)
            .liquid
            .as_ref()
            .and_then(|l| l.foam)
            .map(|f| f.index)
    }
}

/// The triangle a pixel belongs to. Every pixel has exactly one.
pub fn triangle(x: i32, y: i32, px: i32) -> Tri {
    let (a, b) = (2 * x + 1 - px, 2 * y + 1 - px);
    if b.abs() >= a.abs() {
        if b < 0 { Tri::N } else { Tri::S }
    } else if a > 0 {
        Tri::E
    } else {
        Tri::W
    }
}

/// How a surface lies: the way it faces, and what `u` and `v` are on it.
#[derive(Clone, Copy)]
pub struct Frame {
    pub out: [f32; 3],
    pub along: [f32; 3],
    pub down: [f32; 3],
}

pub const FLAT: Frame = Frame {
    out: [0.0, 0.0, 1.0],
    along: [1.0, 0.0, 0.0],
    down: [0.0, 1.0, 0.0],
};

pub fn heading(d: Dir8) -> [f32; 2] {
    let (x, y) = d.delta();
    let k = if d.diagonal() {
        core::f32::consts::FRAC_1_SQRT_2
    } else {
        1.0
    };
    [x as f32 * k, y as f32 * k]
}

pub fn facing(d: Dir8) -> Frame {
    let [x, y] = heading(d);
    // Along runs east, or south on a wall that looks east or west: the way `u` grows.
    let along = if y.abs() < 0.1 {
        [0.0, 1.0]
    } else {
        [y.abs(), -x * y.signum()]
    };
    Frame {
        out: [0.8 * x, 0.8 * y, 0.6],
        along: [along[0], along[1], 0.0],
        down: [0.6 * x, 0.6 * y, -0.8],
    }
}

pub fn texel(ink: &Ink, frame: &Frame, base: f32, material: &Material) -> Texel {
    let n: [f32; 3] = core::array::from_fn(|i| {
        frame.out[i] + 0.7 * (frame.along[i] * ink.lean[0] + frame.down[i] * ink.lean[1])
    });
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-3);
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let own = ink.ramp == material.ramp.index;
    Texel {
        ramp: ink.ramp.to_le_bytes(),
        // Whole steps: patches of one color with clean edges.
        tone: byte(ink.step.round().clamp(0.0, 6.0) / 6.0),
        cover: Cover::Full,
        normal: n.map(|v| (128.0 + 127.0 * v / len).round() as u8),
        height: (base + ink.rise).round().clamp(0.0, 255.0) as u8,
        shine: if own { byte(material.shine) } else { 0 },
        polish: if own { byte(material.shine) } else { 0 },
        glow: if ink.glow > 0.0 {
            byte(ink.glow)
        } else if own && material.glow > 0.0 {
            // What glows does so from its bright parts.
            byte(material.glow * (ink.step / 5.0).clamp(0.0, 1.0))
        } else {
            0
        },
        deep: 0,
    }
}

pub fn line(ramp: u16, frame: &Frame) -> Texel {
    Texel {
        ramp: ramp.to_le_bytes(),
        cover: Cover::Line,
        normal: frame.out.map(|v| (128.0 + 127.0 * v).round() as u8),
        ..Texel::default()
    }
}

/// Offset of a phase, in pixels.
pub fn offset(phase: Phase, px: i32) -> (i32, i32) {
    (i32::from(phase.0) * px, i32::from(phase.1) * px)
}

/// Gives pictures one size and pivot.
fn alike(frames: &mut [Bitmap]) {
    let most = |f: fn(&Bitmap) -> i32| frames.iter().map(f).max().unwrap_or(0);
    let (left, up) = (most(|b| b.pivot.x), most(|b| b.pivot.y));
    let right = most(|b| i32::from(b.w) - b.pivot.x);
    let down = most(|b| i32::from(b.h) - b.pivot.y);
    for b in frames {
        let (w, h) = (left + right, (up + down).max(1));
        let mut out = Bitmap::new(w as u16, h as u16, Point::new(left, up));
        for (i, t) in b.texels.iter().enumerate() {
            let (x, y) = (i % usize::from(b.w), i / usize::from(b.w));
            let (x, y) = (x as i32 - b.pivot.x + left, y as i32 - b.pivot.y + up);
            if let Some(there) = out.get_mut(x, y) {
                *there = *t;
            }
        }
        *b = out;
    }
}

/// Cuts away the empty border all frames share.
pub fn crop(frames: &mut [Bitmap]) {
    let Some(first) = frames.first() else { return };
    let (w, h, pivot) = (i32::from(first.w), i32::from(first.h), first.pivot);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for f in frames.iter() {
        for (i, t) in f.texels.iter().enumerate() {
            if t.cover != Cover::None {
                let (x, y) = (i as i32 % w, i as i32 / w);
                (x0, y0) = (x0.min(x), y0.min(y));
                (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if (x0, y0, x1, y1) == (0, 0, w, h) {
        return;
    }
    if x1 <= x0 {
        (x0, y0, x1, y1) = (0, 0, 1, 1);
    }
    for f in frames.iter_mut() {
        let mut b = Bitmap::new(
            (x1 - x0) as u16,
            (y1 - y0) as u16,
            Point::new(pivot.x - x0, pivot.y - y0),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                b.texels[((y - y0) * (x1 - x0) + x - x0) as usize] = f.texels[(y * w + x) as usize];
            }
        }
        *f = b;
    }
}
