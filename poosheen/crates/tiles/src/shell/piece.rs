//! One tile, slate, shake or bundle of straw as a solid model, and one cap of a ridge. They go through the same baker as
//! every other model, so they have its clean outlines, and each is baked once for the slope it lies on. How they are
//! put on a roof is told in [`super::cover`].

use super::form::SIDES;
use super::joinery::Works;
use crate::noise::{Quickly, hash, unit};
use art::{Baker, Raster};
use content::model::{Bone, Clip, Grain, Join, Mark, Part, Shape, Skin};
use content::{CoverForm, Model, Ref};
use core_::Dir8;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// All that the pixels of a piece depend on, in whole numbers, so that there are few of them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Name {
    /// Lies on a slope.
    Laid {
        form: CoverForm,
        /// The way the slope looks, as in [`SIDES`].
        side: u8,
        /// Pixels of the map from one to the next along the eaves, and from a course up to the next. On a slanting
        /// side both are counted along x.
        wide: u8,
        long: u8,
        /// Its thickness and the rise of the slope for each pixel inward, in quarters.
        thick: u8,
        steep: u8,
        /// 0 is a sound one. The others are narrower or shorter, each in its way.
        kind: u8,
    },
    /// Some of what grows on a slope.
    Tuft {
        side: u8,
        steep: u8,
        /// Up to [`TUFTS`].
        size: u8,
        kind: u8,
    },
    /// Lies on a ridge.
    Cap {
        /// Pixels to where the next one begins: east, south and up.
        way: [i8; 3],
        /// Half its width.
        half: u8,
        straw: bool,
    },
}

/// Half the width and length of tufts in 32nds of a tile, and how many cushions they have, large and small tiles.
pub const TUFTS: [([f32; 2], [u8; 2]); 4] = [
    ([2.2, 1.6], [4, 3]),
    ([4.2, 3.0], [9, 5]),
    ([6.5, 5.0], [18, 9]),
    ([9.0, 7.0], [32, 14]),
];

/// Quarters of a pixel, and of a pixel's rise for each pixel inward.
pub const QUARTER: f32 = 0.25;

/// A pixel of a piece.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dot {
    None,
    /// The line around it. It lies on what is beside the piece or under its lower end.
    Line {
        end: bool,
    },
    Full {
        /// Steps of its ramp above the middle.
        step: i8,
        normal: [f32; 3],
        /// Pixels above the spot it was laid at.
        up: i8,
    },
}

/// The picture of a piece. The spot it is laid at is where its lower end meets the slope, in the middle.
pub struct Baked {
    /// From that spot to its left and upper edge.
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub dots: Vec<Dot>,
}

/// Those baked so far.
#[derive(Default)]
pub struct Pieces {
    roofs: Mutex<HashMap<Name, super::Cached<Baked>, Quickly>>,
    /// What walls are built of.
    pub walls: Works,
}

impl Pieces {
    pub fn get(&self, name: Name, px: i32, raster: Raster) -> Arc<Baked> {
        let known = || self.roofs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((settings, b)) = known().get(&name)
            && *settings == raster
        {
            return b.clone();
        }
        // Two workers may bake the same one at the same time. It comes out the same.
        let baked = Arc::new(bake(name, px, raster));
        known().insert(name, (raster, baked.clone()));
        baked
    }
}

/// Skins of the models: the ramp of each only says how much lighter it is.
const BODY: usize = 0;
const LIP: usize = 1;
/// Of tufts only.
const TIP: usize = 2;

/// What a model is put together from, in pixels. `y` goes down the slope, `z` out of it.
struct Kit {
    parts: Vec<Part>,
    marks: Vec<Mark>,
    px: f32,
}

impl Kit {
    fn part(&mut self, skin: usize, shape: Shape, at: [f32; 3], turn: [f32; 3], join: Join) {
        self.parts.push(Part {
            bone: "piece".into(),
            skin,
            shape: self.shape(shape),
            at: at.map(|v| v / self.px),
            turn,
            mirror: false,
            join,
            toward: None,
            and: None,
            link: false,
        });
    }

    /// Its body, and all of that but its lower end once more in the plain skin, so that the end is a light lip.
    /// Only on slopes toward the viewer, and where there is room: else it would be specks of light.
    fn lipped(&mut self, side: u8, lip: f32, all: &[(Shape, [f32; 3], [f32; 3])]) {
        if !(3..=5).contains(&side) || self.px < 24.0 {
            for (shape, at, turn) in all {
                self.part(BODY, *shape, *at, *turn, Join::Soft(0.0));
            }
            return;
        }
        for (shape, at, turn) in all {
            self.part(LIP, *shape, *at, *turn, Join::Soft(0.0));
            self.marks.push(Mark {
                bone: "piece".into(),
                skin: BODY,
                shape: self.shape(grown(*shape)),
                at: [at[0], at[1] - lip, at[2]].map(|v| v / self.px),
                turn: *turn,
                mirror: false,
                keep: false,
                on: None,
                from: 0,
                glint: None,
                look: None,
            });
        }
    }

    fn shape(&self, s: Shape) -> Shape {
        let p = self.px;
        match s {
            Shape::Egg(h) => Shape::Egg(h.map(|v| v / p)),
            Shape::Box(h, round) => Shape::Box(h.map(|v| v / p), round / p),
            Shape::Drum { r, half, round } => Shape::Drum {
                r: r / p,
                half: half / p,
                round: round / p,
            },
            Shape::Cone { base, tip, height } => Shape::Cone {
                base: base / p,
                tip: tip / p,
                height: height / p,
            },
            s => s,
        }
    }
}

/// As thick again, so that as a mark it reaches through all of the shape.
fn grown(s: Shape) -> Shape {
    match s {
        Shape::Box([x, y, z], _) => Shape::Box([x + 1.0, y, z + 4.0], 0.0),
        Shape::Drum { r, half, .. } => Shape::Drum {
            r,
            half: half + 4.0,
            round: 0.0,
        },
        s => s,
    }
}

fn skin(ramp: u16, grain: Option<Grain>) -> Skin {
    Skin {
        ramp: Ref::new(ramp),
        shine: 0.0,
        polish: 0.0,
        glow: 0.0,
        grain,
        bare: false,
        pressed: false,
        sheds: None,
        beams: false,
        sheer: 0.0,
        flow: None,
    }
}

/// Pixels of the slope from a course to the next, for each pixel inward.
pub fn stretch(steep: f32) -> f32 {
    (1.0 + steep * steep).sqrt()
}

/// One step along the eaves and one up the slope, on the picture.
fn steps(side: u8, steep: f32) -> ([f32; 2], [f32; 2]) {
    let (dx, dy) = SIDES[usize::from(side)];
    let across = if dy == 0.0 { 1.0 } else { -dx * dy.signum() };
    ([dy.abs(), across], [-dx, -dy - steep])
}

/// Small cushions close together, higher and larger toward the middle, some lighter and some darker. No two stand at the
/// same height, so each takes the light for itself and their edge is ragged. Says how far down the slope they may reach.
fn tuft(kit: &mut Kit, size: u8, kind: u8) -> f32 {
    let q = kit.px / 32.0;
    let (half, n) = TUFTS[usize::from(size)];
    let half = half.map(|v| v * q.max(0.6));
    let n = n[usize::from(kit.px < 24.0)];
    for i in 0..n {
        let id = hash(i32::from(i), i32::from(size) * 8 + i32::from(kind), 0x3055);
        let way = core::f32::consts::TAU * unit(id, 0);
        let far = ((f32::from(i) + 0.5) / f32::from(n)).sqrt() * (0.75 + 0.4 * unit(id, 1));
        let r = (1.0 + 1.1 * unit(id, 2) * (1.0 - 0.5 * far)) * q.max(0.75);
        let at = [
            half[0] * far * libm::cosf(way),
            half[1] * (far * libm::sinf(way) - 0.7),
            (0.2 + 1.5 * (1.0 - far).max(0.0) * unit(id, 3)) * q.max(0.7),
        ];
        let egg = |more: f32| Shape::Egg([1.15 * r + more, r + more, 0.9 * r + more]);
        kit.part(LIP, egg(0.0), at, [0.0; 3], Join::Soft(0.0));
        let skin = match (8.0 * unit(id, 4)) as u8 {
            0 | 1 => BODY,
            2 | 3 => TIP,
            _ => continue,
        };
        kit.marks.push(Mark {
            bone: "piece".into(),
            skin,
            shape: kit.shape(egg(0.1)),
            at: at.map(|v| v / kit.px),
            turn: [0.0; 3],
            mirror: false,
            keep: false,
            on: None,
            from: 0,
            glint: None,
            look: None,
        });
    }
    // Nothing of them is under the slope.
    let low = Shape::Box([kit.px; 3], 0.0);
    kit.part(LIP, low, [0.0, 0.0, -kit.px], [0.0; 3], Join::Cut);
    half[1]
}

fn bake(name: Name, px: i32, raster: Raster) -> Baked {
    let mut kit = Kit {
        parts: Vec::new(),
        marks: Vec::new(),
        px: px as f32,
    };
    let degrees = |up: f32, along: f32| libm::atan2f(up, along).to_degrees();
    let (turn, grain, view, lift);
    // One step along the eaves and one up the slope, on the picture.
    let (along, inward);
    match name {
        Name::Laid {
            form,
            side,
            wide,
            long,
            thick,
            steep,
            kind,
        } => {
            let slant = if side % 2 == 1 {
                core::f32::consts::SQRT_2
            } else {
                1.0
            };
            let steep = f32::from(steep) * QUARTER;
            let thick = f32::from(thick) * QUARTER;
            let wide = f32::from(wide) * slant;
            let long = f32::from(long) * slant * stretch(steep);
            let tilt = degrees(thick, long);
            // Goes on under the next two courses, so that no gap between those is open.
            let body = 2.0 * long + 0.5 * wide + 4.0;
            let mut half = (wide - 1.0) / 2.0;
            // A pixel is left for the line between two.
            let mut x = -0.5;
            let id = hash(i32::from(kind), 0, 0x71e);
            // By whole pixels, so that these too have clean edges.
            let mut short = 0.0;
            match kind {
                0 => {}
                _ if form == CoverForm::Straw => {}
                1 => (half, x) = (half - 0.5, x + 0.5),
                n => short = f32::from(n) - 1.0,
            }
            let mut end = 0.0;
            match form {
                CoverForm::Barrel => {
                    // A pipe, of which no more than the upper half shows.
                    let sunk = 0.3 * half;
                    let pipe = Shape::Drum {
                        r: half,
                        half: body / 2.0,
                        round: 0.6,
                    };
                    let at = [x, -body / 2.0 - short, thick - sunk];
                    kit.lipped(side, 1.6, &[(pipe, at, [90.0, 0.0, 0.0])]);
                    let below = Shape::Box([wide, body, wide], 0.0);
                    kit.part(LIP, below, [x, -body / 2.0, -wide], [0.0; 3], Join::Cut);
                }
                CoverForm::Straw => {
                    // Handfuls, cut to different lengths. Seen from the side there is room for two.
                    let n = if side == 4 { 3u8 } else { 2 };
                    let third = 2.0 * half / f32::from(n);
                    let all: Vec<_> = (0..n)
                        .map(|i| {
                            let cut = (3.4 * unit(id, u32::from(i)) * px as f32 / 32.0).round();
                            let half = [
                                third / 2.0 + if n > 1 { 0.4 } else { 0.0 },
                                body / 2.0,
                                thick / 2.0,
                            ];
                            let x = x + (f32::from(i) - f32::from(n - 1) / 2.0) * third;
                            let at = [x, -body / 2.0 - cut, thick];
                            (Shape::Box(half, 0.45 * thick), at, [0.0; 3])
                        })
                        .collect();
                    kit.lipped(side, 2.0, &all);
                }
                _ => {
                    let flat = |y0: f32, y1: f32| {
                        let half = [half, (y1 - y0) / 2.0, thick / 2.0];
                        (
                            Shape::Box(half, 0.3 * thick),
                            [x, (y0 + y1) / 2.0 - short, thick],
                            [0.0; 3],
                        )
                    };
                    if form == CoverForm::Round {
                        end = half;
                        let round = Shape::Drum {
                            r: half,
                            half: thick / 2.0,
                            round: 0.3 * thick,
                        };
                        kit.lipped(
                            side,
                            1.4,
                            &[
                                flat(-body, -end),
                                (round, [x, -end - short, thick], [0.0; 3]),
                            ],
                        );
                    } else {
                        kit.lipped(side, 1.4, &[flat(-body, 0.0)]);
                    }
                }
            }
            (along, inward) = steps(side, steep);
            turn = [tilt - degrees(steep, 1.0), 0.0, 0.0];
            // Straws that run aslant over the picture are drawn thicker, or they would be mere specks.
            let straw = if side == 4 { 1.1 } else { 2.2 };
            grain = (form == CoverForm::Straw).then_some(Grain::Wood(straw / px as f32));
            view = Dir8::ALL[usize::from(side)];
            lift = 4.0 + end;
        }
        Name::Tuft {
            side,
            steep,
            size,
            kind,
        } => {
            let steep = f32::from(steep) * QUARTER;
            let reach = tuft(&mut kit, size, kind);
            (along, inward) = steps(side, steep);
            turn = [-degrees(steep, 1.0), 0.0, 0.0];
            grain = None;
            view = Dir8::ALL[usize::from(side)];
            lift = 4.0 + reach;
        }
        Name::Cap { way, half, straw } => {
            let [x, y, z] = way.map(f32::from);
            let flat = (x * x + y * y).sqrt();
            let long = (flat * flat + z * z).sqrt();
            let half = f32::from(half) + 0.5;
            let body = long + 2.5;
            let cap = Shape::Cone {
                base: half,
                tip: 0.8 * half,
                height: body,
            };
            let sunk = 0.35 * half;
            kit.part(BODY, cap, [0.0, 0.0, -sunk], [90.0, 0.0, 0.0], Join::Hard);
            let low = Shape::Box([2.0 * half, 2.0 * body, 2.0 * half], 0.0);
            kit.part(
                BODY,
                low,
                [0.0, 0.0, -2.0 * half - 0.2 * half],
                [0.0; 3],
                Join::Cut,
            );
            // Down its length is where it comes from.
            turn = [-degrees(z, flat), 0.0, degrees(x, -y)];
            grain = straw.then_some(Grain::Wood(1.1 / px as f32));
            along = [-y / flat, x / flat];
            inward = [x / flat, (y - z) / flat];
            view = Dir8::S;
            lift = half + 2.0;
        }
    }
    let lift = lift.ceil();
    let model = Model {
        skins: [0, 1, 2].map(|n| skin(n, grain)).into(),
        bones: vec![Bone {
            name: "piece".into(),
            at: [0.0, 0.0, lift / px as f32],
            turn,
            ..Bone::default()
        }],
        parts: kit.parts,
        marks: kit.marks,
        clips: [("idle".to_owned(), Clip::still())].into(),
        ..Model::default()
    };
    let b = Baker::new(&model, px as u16)
        .raster(raster)
        .bake("idle", 0, view);
    dots(&b, lift as i32, along, inward)
}

/// Reads a drawing: its lines by whether they are along the lower end or beside the piece.
fn dots(b: &art::Bitmap, lift: i32, along: [f32; 2], inward: [f32; 2]) -> Baked {
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    let full = |x: i32, y: i32| b.get(x, y).filter(|t| t.cover == art::Cover::Full);
    let area = along[0] * inward[1] - along[1] * inward[0];
    let long = |v: [f32; 2]| (v[0] * v[0] + v[1] * v[1]).sqrt();
    let is_end = |x: i32, y: i32| {
        // Where the piece is from here, in steps along the eaves and up the slope.
        let mut to = [0.0f32; 2];
        for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
            if full(x + dx, y + dy).is_some() {
                to = [to[0] + dx as f32, to[1] + dy as f32];
            }
        }
        if area.abs() < 0.05 {
            return true;
        }
        let u = (to[0] * inward[1] - to[1] * inward[0]) / area * long(along);
        let v = (along[0] * to[1] - along[1] * to[0]) / area * long(inward);
        v > 0.6 * u.abs()
    };
    let dots = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| match b.get(x, y) {
            Some(t) if t.cover == art::Cover::Full => {
                let grain = (f32::from(t.tone) - 128.0) / 42.5;
                Dot::Full {
                    step: t.ramp[0] as i8 + grain.round() as i8,
                    normal: t.normal.map(|v| (f32::from(v) - 128.0) / 127.0),
                    up: (i32::from(t.height) - lift).clamp(-128, 127) as i8,
                }
            }
            Some(t) if t.cover == art::Cover::Line => Dot::Line { end: is_end(x, y) },
            _ => Dot::None,
        })
        .collect();
    Baked {
        x0: -b.pivot.x,
        y0: lift - b.pivot.y,
        w,
        dots,
    }
}
