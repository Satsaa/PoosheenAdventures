//! What walls are built of, as solid models: stones, boards, logs, beams, windows, doors, and what hangs about them.
//! The baker of `art` turns each to the side of the house it is on and draws it there, so nothing is ever drawn flat and
//! pulled aslant. How they are put on a wall is told in [`super::wall`].
//!
//! Models are measured in pixels: x along the wall, y out of it, z up. On a slanting side a pixel of the picture is
//! [`slant`] pixels of the wall long, so whatever is a whole number of pixels wide there has clean edges.

use super::form::{SE, SW};
use crate::noise::{Quickly, hash, unit};
use art::{Baker, Cover, Raster};
use content::model::{Bone, Clip, Join, Mark, Part, Shape, Skin, V3};
use content::{Head, Model, Ref};
use core_::Dir8;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// All that the pixels of a piece depend on. Widths are in pixels of the picture, heights in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum What {
    /// A stone with the joint above and beside it. A rough one is rounded, and there are a few sorts of it.
    Stone {
        wide: u8,
        high: u8,
        rough: bool,
        kind: u8,
    },
    /// A board or a log that lies along the wall, with the joint above and beside it.
    Board {
        wide: u8,
        high: u8,
        log: bool,
        kind: u8,
    },
    /// A length of a beam that lies along the wall, and of one that stands. The next one goes on without a joint.
    Beam {
        wide: u8,
        high: u8,
    },
    Post {
        wide: u8,
        high: u8,
    },
    /// From one lower corner of a panel to the upper one across. Only toward the viewer.
    Brace {
        wide: u8,
        high: u8,
        thick: u8,
        rises: bool,
    },
    /// Where plaster has another color.
    Patch {
        wide: u8,
        high: u8,
        kind: u8,
    },
    /// Some of what grows between stones and over them. Its spot is its middle.
    Tuft {
        /// Of [`TUFTS`].
        size: u8,
        kind: u8,
    },
    Crack {
        kind: u8,
    },
    /// Some leaves of what climbs a wall.
    Leaf {
        kind: u8,
    },
    /// Its spot is the middle of its lower edge, as with all that follows.
    Window {
        half: u8,
        tall: u8,
        head: Head,
        bars: (u8, u8),
        /// Where the gleam runs over the panes.
        gleam: u8,
        /// Without its panes.
        broken: bool,
    },
    Shutter {
        wide: u8,
        high: u8,
    },
    /// Box and flowers. They stand under their spot.
    Planter {
        half: u8,
        high: u8,
        kind: u8,
    },
    /// Only toward the viewer.
    Door {
        half: u8,
        tall: u8,
        head: Head,
        broken: bool,
    },
    Sign {
        half: u8,
        high: u8,
    },
}

/// What a pixel is of. Whoever lays the piece knows the color of that.
pub mod role {
    pub const BODY: u8 = 0;
    pub const TRIM: u8 = 1;
    pub const GLASS: u8 = 2;
    pub const WOOD: u8 = 3;
    pub const LEAF: u8 = 4;
    pub const BLOOM: u8 = 5;
    pub const DOOR: u8 = 6;
    pub const KNOB: u8 = 7;
    pub const CLOTH: u8 = 8;
    pub const ALL: usize = 9;
    /// What is painted on, but belongs to the wall and not to the piece.
    pub const CLEAR: u8 = 9;
}
use role::{BLOOM, BODY, CLEAR, CLOTH, DOOR, GLASS, KNOB, LEAF, TRIM, WOOD};

/// A pixel of a piece.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bit {
    None,
    /// The line around what stands out of the wall.
    Line,
    Full {
        role: u8,
        /// Of its ramp, 0 to 6.
        step: i8,
        normal: V3,
    },
}

pub struct Drawn {
    /// From the spot it is laid at to its left and upper edge.
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub bits: Vec<Bit>,
}

/// A piece, by the side it is on, and whether water sees it.
type Which = (u8, bool, What);

/// Those baked so far.
#[derive(Default)]
pub struct Works(Mutex<HashMap<Which, super::Cached<Drawn>, Quickly>>);

impl Works {
    /// `under` is for what water shows: the same piece, seen from as far below as the viewer is above.
    pub fn get(&self, side: usize, what: What, px: i32, under: bool, raster: Raster) -> Arc<Drawn> {
        let known = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let name = (side as u8, under, what);
        if let Some((settings, d)) = known().get(&name)
            && *settings == raster
        {
            return d.clone();
        }
        let drawn = Arc::new(bake(side, what, px, under, raster));
        known().insert(name, (raster, drawn.clone()));
        drawn
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

impl Drawn {
    /// The pixel so many columns and rows from the spot it is laid at.
    pub fn at(&self, x: i32, y: i32) -> Bit {
        let (x, y) = (x - self.x0, y - self.y0);
        if x < 0 || y < 0 || x >= self.w {
            return Bit::None;
        }
        let at = (y * self.w + x) as usize;
        self.bits.get(at).copied().unwrap_or(Bit::None)
    }
}

/// Pixels of a wall to one of the picture.
pub fn slant(side: usize) -> f32 {
    if side % 2 == 1 {
        core::f32::consts::SQRT_2
    } else {
        1.0
    }
}

/// Rows of the picture by which a wall's foot goes down from one column to the next.
pub fn falls(side: usize) -> i32 {
    match side {
        SE => -1,
        SW => 1,
        _ => 0,
    }
}

/// The outline of an opening.
#[derive(Clone, Copy)]
struct Hole {
    half: f32,
    tall: f32,
    head: Head,
}

impl Hole {
    fn holds(&self, x: f32, z: f32) -> bool {
        let Self { half, tall, head } = *self;
        let round = || {
            let up = z - (tall - half);
            up * up + x * x <= half * half
        };
        match head {
            Head::Square => x.abs() < half && z > 0.0 && z < tall,
            Head::Arched => x.abs() < half && z > 0.0 && (z < tall - half || round()),
            Head::Round => round(),
        }
    }

    /// Solids that fill it and `aside` and `grow` more to its sides and up and down, from one depth to another.
    fn filled(&self, [aside, grow]: [f32; 2], back: f32, front: f32) -> Vec<(Shape, V3, V3)> {
        let (y, deep) = ((back + front) / 2.0, (front - back) / 2.0);
        let half = self.half + aside;
        let block = |low: f32, top: f32| {
            let shape = Shape::Box([half, deep, (top - low) / 2.0], 0.0);
            (shape, [0.0, y, (top + low) / 2.0], [0.0; 3])
        };
        let middle = self.tall - self.half;
        let drum = Shape::Drum {
            r: half,
            half: deep,
            round: 0.0,
        };
        let drum = (drum, [0.0, y, middle], [90.0, 0.0, 0.0]);
        match self.head {
            Head::Square => vec![block(-grow, self.tall + grow)],
            Head::Arched => vec![block(-grow, middle), drum],
            Head::Round => vec![drum],
        }
    }
}

/// Which pixels of a model are the piece's.
enum Keep {
    /// Its own part of a wall's surface: so many pixels of the wall long and high, from its spot.
    Cell(f32, f32),
    /// What stands out of the wall, and what is seen through this opening. The wall hides the rest.
    Out(Option<Hole>),
}

struct Kit {
    px: f32,
    /// Whether water sees it.
    under: bool,
    skins: Vec<u16>,
    parts: Vec<Part>,
    marks: Vec<Mark>,
}

/// All parts of a piece are on this one, so that openings go through all that came before them.
const BONE: &str = "piece";

impl Kit {
    /// The skin for a step of a role's ramp.
    fn skin(&mut self, role: u8, step: u8) -> usize {
        let code = u16::from(role) * 8 + u16::from(step);
        self.skins
            .iter()
            .position(|s| *s == code)
            .unwrap_or_else(|| {
                self.skins.push(code);
                self.skins.len() - 1
            })
    }

    fn scaled(&self, shape: Shape) -> Shape {
        let p = self.px;
        match shape {
            Shape::Ball(r) => Shape::Ball(r / p),
            Shape::Egg(h) => Shape::Egg(h.map(|v| v / p)),
            Shape::Box(h, round) => Shape::Box(h.map(|v| v / p), round / p),
            Shape::Limb { to, from_r, to_r } => Shape::Limb {
                to: to.map(|v| v / p),
                from_r: from_r / p,
                to_r: to_r / p,
            },
            Shape::Drum { r, half, round } => Shape::Drum {
                r: r / p,
                half: half / p,
                round: round / p,
            },
            s => s,
        }
    }

    fn part(&mut self, (role, step): (u8, u8), shape: Shape, at: V3, turn: V3, join: Join) {
        let skin = self.skin(role, step);
        self.parts.push(Part {
            bone: BONE.into(),
            skin,
            shape: self.scaled(shape),
            at: at.map(|v| v / self.px),
            turn,
            mirror: false,
            join,
            toward: None,
            and: None,
            link: false,
        });
    }

    /// Flows into what there is of the same skin, without a line.
    fn block(&mut self, skin: (u8, u8), half: V3, at: V3, round: f32) {
        self.part(skin, Shape::Box(half, round), at, [0.0; 3], Join::Soft(0.0));
    }

    fn paint(&mut self, skin: (u8, u8), half: V3, at: V3, turn: V3) {
        self.mark(skin, Shape::Box(half, 0.0), at, turn);
    }

    /// Paints whatever lies within a shape.
    fn mark(&mut self, (role, step): (u8, u8), shape: Shape, at: V3, turn: V3) {
        let skin = self.skin(role, step);
        self.marks.push(Mark {
            bone: BONE.into(),
            skin,
            shape: self.scaled(shape),
            at: at.map(|v| v / self.px),
            turn,
            mirror: false,
            keep: false,
            on: None,
            from: 0,
            glint: None,
            look: None,
        });
    }

    /// Paints a part of the front from one corner to the other, however deep it is.
    fn front(&mut self, skin: (u8, u8), x: [f32; 2], z: [f32; 2]) {
        let middle = |v: [f32; 2]| (v[0] + v[1]) / 2.0;
        let half = |v: [f32; 2]| (v[1] - v[0]) / 2.0;
        let deep = self.px;
        self.paint(
            skin,
            [half(x), deep, half(z)],
            [middle(x), 0.0, middle(z)],
            [0.0; 3],
        );
    }

    /// The bare surface of a wall, so many columns and rows from the spot, to paint on. Its own edges are out of sight.
    fn canvas(&mut self, [wide, high]: [f32; 2], k: f32) {
        let half = [(wide / 2.0 + 3.0) * k, 0.5, high / 2.0 + 3.0];
        self.block((CLEAR, 3), half, [wide * k / 2.0, -0.5, high / 2.0], 0.0);
    }

    /// Paints one pixel of it, by its column and row.
    fn dot(&mut self, skin: (u8, u8), [x, z]: [f32; 2], k: f32) {
        let half = [0.45 * k, 0.5, 0.45];
        self.paint(skin, half, [(x + 0.5) * k, 0.0, z + 0.5], [0.0; 3]);
    }

    /// An opening with a frame that stands out by a pixel, and what closes it, set back by `deep`. `frame` is how wide
    /// that is beside the opening and over it.
    fn opening(&mut self, hole: &Hole, frame: [f32; 2], deep: f32) {
        for (shape, at, turn) in hole.filled(frame, -deep - 1.0, 1.0) {
            self.part((TRIM, 3), shape, at, turn, Join::Soft(0.0));
        }
        for (shape, at, turn) in hole.filled([0.0; 2], -deep - 2.0, 2.0) {
            self.part((TRIM, 2), shape, at, turn, Join::Cut);
        }
        // Reaches on behind the frame, where it is not seen.
        let (half, tall) = (hole.half + 2.0, hole.tall / 2.0 + 4.0);
        self.block(
            (TRIM, 3),
            [half, 1.0, tall],
            [0.0, -deep - 1.0, hole.tall / 2.0],
            0.0,
        );
    }
}

const fn skin(ramp: u16) -> Skin {
    Skin {
        ramp: Ref::new(ramp),
        shine: 0.0,
        polish: 0.0,
        glow: 0.0,
        grain: None,
        bare: false,
        pressed: false,
        sheds: None,
        beams: false,
        sheer: 0.0,
        flow: None,
    }
}

/// Pixels a frame is wide.
pub fn frame_wide(px: f32) -> f32 {
    (px / 16.0).round().max(1.0)
}

/// Columns a frame is wide beside its opening. On a slanting side one also sees the inner side of the frame.
pub fn frame_beside(px: f32, side: usize) -> f32 {
    let wide = frame_wide(px);
    if side % 2 == 1 {
        (wide - 1.0).max(1.0)
    } else {
        wide
    }
}

/// How many parts tufts have, for 32 pixels.
pub const TUFTS: [u8; 3] = [2, 5, 9];

/// Columns and rows that a crack may take.
fn crack_size(px: f32, side: usize) -> [f32; 2] {
    [(0.7 * px / slant(side)).round(), (0.62 * px).round()]
}

fn bake(side: usize, what: What, px: i32, under: bool, raster: Raster) -> Drawn {
    let p = px as f32;
    let mut kit = Kit {
        px: p,
        under,
        skins: Vec::new(),
        parts: Vec::new(),
        marks: Vec::new(),
    };
    let keep = model(&mut kit, side, what);
    // Each pixel looks at the middle of its bit of wall.
    let shift = 0.5 * (falls(side) * if under { -1 } else { 1 }) as f32;
    // Clear of the ground, under which a drawing tells no heights.
    let lift = px / 2;
    let model = Model {
        skins: kit
            .skins
            .iter()
            .map(|s| Skin {
                // The parts of a tuft grow into each other, without a line where one is before another.
                bare: matches!(what, What::Tuft { .. }),
                ..skin(*s)
            })
            .collect(),
        bones: vec![Bone {
            name: BONE.into(),
            at: [0.0, 0.0, (lift as f32 + shift) / p],
            ..Bone::default()
        }],
        parts: kit.parts,
        marks: kit.marks,
        clips: [("idle".to_owned(), Clip::still())].into(),
        ..Model::default()
    };
    let baker = if under {
        Baker::mirrored(&model, px as u16)
    } else {
        Baker::new(&model, px as u16)
    };
    let b = baker.raster(raster).bake("idle", 0, Dir8::ALL[side]);
    let k = slant(side);
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    let is_kept = |x: i32, y: i32, height: u8| {
        let across = (x - b.pivot.x) as f32 + 0.5;
        let row = (y - b.pivot.y) as f32 + 0.5;
        // Rows from its spot down to where the line of sight comes through the wall's surface, and up to it in water.
        let foot = falls(side) as f32 * across;
        let up = if under { row - foot } else { foot - row };
        let (u, z) = (across * k, up - lift as f32 - shift);
        match &keep {
            Keep::Cell(wide, high) => u > 0.0 && u < *wide && z > 0.0 && z < *high,
            Keep::Out(hole) => {
                let south = if under {
                    // Halves of a height are counted up, which here is toward the wall.
                    let half = if falls(side) == 0 { 0.5 } else { 0.0 };
                    row - f32::from(height) + half
                } else {
                    row + f32::from(height)
                };
                let out = (south - foot) / k;
                out > 0.25 || hole.is_some_and(|o| o.holds(u, z))
            }
        }
    };
    let full = |x: i32, y: i32| {
        b.get(x, y)
            .filter(|t| t.cover == Cover::Full && is_kept(x, y, t.height))
    };
    let outlined = matches!(keep, Keep::Out(_));
    let bits = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            if let Some(t) = full(x, y) {
                if t.ramp[0] / 8 == CLEAR {
                    return Bit::None;
                }
                let grain = ((f32::from(t.tone) - 128.0) / 42.5).round() as i8;
                return Bit::Full {
                    role: t.ramp[0] / 8,
                    step: ((t.ramp[0] % 8) as i8 + grain).clamp(0, 6),
                    normal: t.normal.map(|v| (f32::from(v) - 128.0) / 127.0),
                };
            }
            let beside = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .iter()
                .any(|(dx, dy)| full(x + dx, y + dy).is_some());
            if outlined && beside {
                Bit::Line
            } else {
                Bit::None
            }
        })
        .collect();
    Drawn {
        x0: -b.pivot.x,
        // The lowest row of a wall is the first above its foot, and in water the first below it.
        y0: if under { 1 - lift } else { lift } - b.pivot.y,
        w,
        bits,
    }
}

/// Puts a piece together and says which of its pixels count.
fn model(kit: &mut Kit, side: usize, what: What) -> Keep {
    let (p, k) = (kit.px, slant(side));
    let large = p >= 24.0;
    match what {
        What::Stone {
            wide,
            high,
            rough,
            kind,
        } => {
            // A pixel is left for the joint.
            let (w, h) = ((f32::from(wide) - 1.0) * k, f32::from(high) - 1.0);
            if rough {
                stone(kit, k, [w, h], kind);
            } else {
                kit.block(
                    (BODY, 3),
                    [w / 2.0, 1.0, h / 2.0],
                    [w / 2.0, -1.0, h / 2.0],
                    0.4,
                );
                if h >= 2.0 {
                    kit.front((BODY, 4), [-1.0, w + 1.0], [h - 1.0, h + 1.0]);
                }
                if h >= 4.0 {
                    kit.front((BODY, 2), [-1.0, w + 1.0], [-1.0, 1.0]);
                }
                // Some have lost a corner.
                if h >= 6.0 && kind > 1 {
                    let x = if kind == 2 { 0.0 } else { w };
                    let off = Shape::Box([1.2 * k, 3.0, 1.2], 0.0);
                    kit.part((BODY, 1), off, [x, 0.0, h], [0.0; 3], Join::Cut);
                }
            }
            Keep::Cell(w, h)
        }
        What::Board {
            wide,
            high,
            log,
            kind,
        } => {
            let (w, h) = ((f32::from(wide) - 1.0) * k, f32::from(high) - 1.0);
            if log {
                // So far back that its lower edge is seen where its part of the wall begins.
                let r = f32::from(high) / 2.0;
                let back = r * (1.0 - (1.0 + k * k).sqrt()) / k;
                let trunk = Shape::Drum {
                    r,
                    half: w / 2.0,
                    round: 0.4,
                };
                let at = [w / 2.0, back, r];
                kit.part((BODY, 3), trunk, at, [0.0, 90.0, 0.0], Join::Soft(0.0));
                kit.paint(
                    (BODY, 4),
                    [w, p, 0.2 * r],
                    [w / 2.0, back, 1.45 * r],
                    [0.0; 3],
                );
                kit.paint(
                    (BODY, 2),
                    [w, p, 0.3 * r],
                    [w / 2.0, back, 0.3 * r],
                    [0.0; 3],
                );
            } else {
                kit.block(
                    (BODY, 3),
                    [w / 2.0, 1.0, h / 2.0],
                    [w / 2.0, -1.0, h / 2.0],
                    0.4,
                );
                kit.front((BODY, 4), [-1.0, w + 1.0], [h - 1.0, h + 1.0]);
            }
            // The grain of the wood.
            if h >= 4.0 {
                for i in 0..3u32 {
                    let id = hash(i32::from(kind), i as i32, 0x3a7);
                    let x = (unit(id, 0) * (f32::from(wide) - 9.0)).max(0.0).round() * k;
                    let long = (3.0 + 5.0 * unit(id, 1)).round() * k;
                    let z = 1.0 + (unit(id, 2) * (h - 3.0)).floor();
                    kit.front((BODY, 2), [x, x + long], [z, z + 1.0]);
                }
            }
            Keep::Cell(w, h)
        }
        What::Beam { wide, high } => {
            let (w, h) = (f32::from(wide) * k, f32::from(high));
            // Goes on at both ends, so that no end of it is seen.
            kit.block(
                (BODY, 3),
                [w / 2.0 + p, 1.0, h / 2.0],
                [w / 2.0, -1.0, h / 2.0],
                0.0,
            );
            let all = [-p, w + p];
            if h >= 2.0 {
                kit.front((BODY, 4), all, [h - 1.0, h + 1.0]);
            }
            if h >= 3.0 {
                kit.front((BODY, 1), all, [-1.0, 1.0]);
            }
            Keep::Cell(w, h)
        }
        What::Post { wide, high } => {
            let (w, h) = (f32::from(wide) * k, f32::from(high));
            kit.block(
                (BODY, 3),
                [w / 2.0, 1.0, h / 2.0 + p],
                [w / 2.0, -1.0, h / 2.0],
                0.0,
            );
            let all = [-p, h + p];
            kit.front((BODY, 4), [-1.0, k], all);
            if wide >= 3 {
                kit.front((BODY, 1), [w - k, w + 1.0], all);
            }
            Keep::Cell(w, h)
        }
        What::Brace {
            wide,
            high,
            thick,
            rises,
        } => {
            let (w, h) = (f32::from(wide), f32::from(high));
            let half = f32::from(thick) / 2.0;
            let turn = libm::atan2f(h, w).to_degrees() * if rises { -1.0 } else { 1.0 };
            let long = w.hypot(h) / 2.0 + half;
            let middle = [w / 2.0, -1.0, h / 2.0];
            let beam = Shape::Box([long, 1.0, half], 0.0);
            kit.part((BODY, 3), beam, middle, [0.0, turn, 0.0], Join::Soft(0.0));
            // Light along its upper edge and dark along the lower one.
            let (sin, cos) = (libm::sinf(turn.to_radians()), libm::cosf(turn.to_radians()));
            for (step, by) in [(4, half), (1, -half)] {
                let at = [middle[0] + sin * by, 0.0, middle[2] + cos * by];
                kit.paint((BODY, step), [long + 1.0, p, 0.9], at, [0.0, turn, 0.0]);
            }
            Keep::Cell(w, h)
        }
        What::Patch { wide, high, kind } => {
            let size = [wide, high].map(f32::from);
            kit.canvas(size, k);
            // A few large blots that run into each other, and small ones all around their edges.
            let mut blots = [([0.0; 2], [0.0; 2]); 3];
            for i in 0..14 {
                let id = hash(i as i32, i32::from(kind), 0x9a7c);
                let way = core::f32::consts::TAU * unit(id, 0);
                let way = [libm::cosf(way), libm::sinf(way)];
                let (half, at): ([f32; 2], [f32; 2]) = if i < blots.len() {
                    let half = [0, 1].map(|n| size[n] * (0.15 + 0.1 * unit(id, 1 + n as u32)));
                    let at = [0, 1].map(|n| size[n] * (0.5 + 0.2 * way[n]));
                    blots[i] = (half, at);
                    (half, at)
                } else {
                    let (blot, middle) = blots[i % blots.len()];
                    let far = 0.9 + 0.35 * unit(id, 1);
                    let r = (0.09 * size[1] * (0.6 + 0.8 * unit(id, 2))).max(0.7);
                    (
                        [1.3 * r, r],
                        [0, 1].map(|n| middle[n] + blot[n] * far * way[n]),
                    )
                };
                // Wholly within its cell, which would cut it off along a line.
                let at = [0, 1].map(|n| at[n].clamp(half[n] + 0.1, size[n] - half[n] - 0.1));
                let blot = Shape::Egg([half[0] * k, p, half[1]]);
                kit.mark((BODY, 3), blot, [at[0] * k, 0.0, at[1]], [0.0; 3]);
            }
            Keep::Cell(size[0] * k, size[1])
        }
        What::Tuft { size, kind } => {
            let q: f32 = if large { 1.0 } else { 0.8 };
            let n = TUFTS[usize::from(size)];
            // Never one alone, which the baker would move onto whole pixels, away from where it is in a larger tuft.
            let n = if large { n } else { n.div_ceil(2).max(2) };
            // Each lies farther out than the one before it and in another direction, wherever the tuft ends, so a larger
            // one is a smaller one with more around it.
            let first = core::f32::consts::TAU * unit(hash(i32::from(kind), 0, 0x7f75), 0);
            for i in 0..n {
                let id = hash(i32::from(i), i32::from(kind), 0x7f75);
                let way = first + 2.4 * f32::from(i) + 0.5 * unit(id, 0);
                let far = (f32::from(i) + 0.5).sqrt();
                let up = far * libm::sinf(way);
                let r = (1.0 + 0.7 * unit(id, 1)) * q;
                let at = [
                    1.35 * q * far * libm::cosf(way) * k,
                    0.6 * r + 0.8,
                    0.95 * q * up,
                ];
                // Thinner than a pixel, so that the baker leaves its edge ragged.
                let egg = |more: f32| Shape::Egg([1.1 * r * k, 0.45, 0.9 * r].map(|v| v + more));
                kit.part((BODY, 3), egg(0.0), at, [0.0; 3], Join::Soft(0.0));
                // Lighter above and darker below, but not by a line.
                let step = match up / 3.0 + unit(id, 2) - 0.5 {
                    v if v < -0.2 => 2,
                    v if v > 0.25 => 4,
                    _ => continue,
                };
                kit.mark((BODY, step), egg(0.1), at, [0.0; 3]);
            }
            Keep::Out(None)
        }
        What::Crack { kind } => {
            let size = crack_size(p, side);
            kit.canvas(size, k);
            let dice = |i: i32, more: i32| hash(i, i32::from(kind) + 8 * more, 0xc4ac);
            let id = dice(-1, 0);
            let mut x = (size[0] * (0.35 + 0.3 * unit(id, 0))).floor();
            let mut z = size[1] - 1.0;
            let mut way = if unit(id, 1) < 0.5 { -1.0 } else { 1.0 };
            let n = (size[1] * (0.65 + 0.3 * unit(id, 2))) as i32;
            // Down the wall, now to one side and now to the other, and finer toward its end.
            for i in 0..n {
                let id = dice(i, 0);
                let step = if i < n / 2 { 2 } else { 3 };
                kit.dot((BODY, step), [x, z], k);
                // A branch or two that leave it to the other side.
                let forks = i == n / 3 || large && i == 2 * n / 3;
                if forks {
                    let (mut bx, mut bz) = (x, z);
                    for b in 0..(n / 4).max(3) + (3.0 * unit(id, 3)) as i32 {
                        bx -= way;
                        if unit(dice(b, i), 0) < 0.6 {
                            bz -= 1.0;
                        }
                        kit.dot((BODY, 3), [bx, bz], k);
                    }
                }
                if x < 2.0 {
                    way = 1.0;
                } else if x > size[0] - 3.0 {
                    way = -1.0;
                } else if !forks && unit(id, 0) < 0.22 {
                    way = -way;
                }
                if unit(id, 1) < 0.6 {
                    x += way;
                    if unit(id, 2) < 0.25 {
                        kit.dot((BODY, step), [x, z], k);
                    }
                }
                z -= 1.0;
            }
            Keep::Cell(size[0] * k, size[1])
        }
        What::Leaf { kind } => {
            // One in front of two, each large enough to be told.
            let r = if large { 2.0 } else { 1.5 };
            let id = hash(i32::from(kind), 0, 0x1eaf);
            let turn = 50.0 * (unit(id, 0) - 0.5);
            let leaf = Shape::Egg([0.95 * r * k, 0.6 * r, r]);
            let at = [0.5 * r, 0.8 * r, 0.0];
            kit.part((LEAF, 3), leaf, at, [0.0, turn, 0.0], Join::Hard);
            kit.front((LEAF, 4), [-2.0 * r, 2.0 * r], [0.1 * r, 2.0 * r]);
            Keep::Out(None)
        }
        What::Window {
            half,
            tall,
            head,
            bars,
            gleam,
            broken,
        } => {
            let hole = Hole {
                half: f32::from(half) * k,
                tall: f32::from(tall),
                head,
            };
            let (frame, beside) = (frame_wide(p), frame_beside(p, side));
            // Who looks along a wall sees the less of what closes an opening the deeper it lies, so there it lies almost
            // in the wall's surface.
            let deep = if falls(side) == 0 { frame } else { 0.5 };
            kit.opening(&hole, [beside * k, frame], deep);
            // The sill stands out below.
            let sill = hole.half + (beside + 1.0) * k;
            let thick = frame + 1.0;
            let at = [0.0, 0.5, -thick / 2.0];
            kit.block((TRIM, 3), [sill, 1.5, thick / 2.0], at, 0.3);
            kit.front((TRIM, 5), [-sill - 1.0, sill + 1.0], [-0.6, 0.0]);
            kit.front((TRIM, 2), [-sill - 1.0, sill + 1.0], [-thick - 1.0, -1.0]);
            // The panes: what is farther back than the frame.
            let pane = |kit: &mut Kit, skin, half: [f32; 2], at: [f32; 2], turn: f32| {
                kit.paint(
                    skin,
                    [half[0], 0.4, half[1]],
                    [at[0], -deep, at[1]],
                    [0.0, turn, 0.0],
                );
            };
            let (wide, middle) = (hole.half + 4.0, [0.0, hole.tall / 2.0]);
            let all = [wide, hole.tall];
            if broken {
                pane(kit, (WOOD, 0), all, middle, 0.0);
                return Keep::Out(Some(hole));
            }
            pane(kit, (GLASS, 2), all, middle, 0.0);
            // A gleam, which on every side runs down the picture in clean steps.
            let far = 0.25 + 0.15 * f32::from(gleam);
            let at = [hole.half * (2.0 * far - 1.0), hole.tall * far];
            let turn = match falls(side) {
                0 => 45.0,
                // The angle whose tangent is the root of two. In water the wall's foot falls against its heights.
                s if kit.under => 54.7356 * s as f32,
                s => -54.7356 * s as f32,
            };
            pane(kit, (GLASS, 3), [2.0 * p, 0.085 * p], at, turn);
            pane(kit, (GLASS, 5), [2.0 * p, 0.035 * p], at, turn);
            // The lintel keeps the light off the uppermost of what is seen. From below one sees up to it, and then its
            // underside.
            let top = hole.tall - if kit.under { 0.0 } else { deep * k };
            pane(kit, (GLASS, 0), [wide, 1.5], [0.0, top + 0.5], 0.0);
            let bar = if large { 2.0 } else { 1.0 };
            let across = (bar / k).round().max(1.0);
            let place = |long: f32, i: u8, n: u8, bar: f32| {
                (long * f32::from(i) / f32::from(n + 1) - bar / 2.0).round() + bar / 2.0
            };
            // As many bars as leave half of the opening to the panes. The frame hides some of those from who looks along
            // it, and so does each bar, by as much as they stand out before the panes.
            let fitting = |most: u8, long: f32, bar: f32, aslant: f32| {
                let open = long / 2.0 - (deep + 1.0) * aslant;
                let fits = |n: &u8| f32::from(*n) * (bar + aslant) <= open;
                (1..=most).rev().find(fits).unwrap_or(0)
            };
            let aside = falls(side).abs() as f32 / k;
            let bars = (
                fitting(bars.0, 2.0 * f32::from(half), across, aside),
                fitting(bars.1, hole.tall, bar, k),
            );
            let mut rod = |half: V3, x: f32, z: f32| {
                kit.block((TRIM, 3), half, [x, -deep, z], 0.0);
                let around = [half[0] + 0.05, half[1] + 0.3, half[2] + 0.05];
                kit.paint((TRIM, 3), around, [x, -deep + 0.4, z], [0.0; 3]);
            };
            for i in 1..=bars.0 {
                let x = place(2.0 * f32::from(half), i, bars.0, across) - f32::from(half);
                let size = [across * k / 2.0, 1.0, hole.tall / 2.0];
                rod(size, x * k, hole.tall / 2.0);
            }
            for i in 1..=bars.1 {
                let z = place(hole.tall, i, bars.1, bar);
                rod([hole.half, 1.0, bar / 2.0], 0.0, z);
            }
            Keep::Out(Some(hole))
        }
        What::Shutter { wide, high } => {
            let (w, h) = (f32::from(wide) * k, f32::from(high));
            kit.block(
                (BODY, 3),
                [w / 2.0, 0.75, h / 2.0],
                [w / 2.0, 0.75, h / 2.0],
                0.0,
            );
            // Laths, in a frame of its own where there is room.
            for i in 0..high / 3 {
                let z = 3.0 * f32::from(i);
                kit.front((BODY, 2), [-1.0, w + 1.0], [z, z + 1.0]);
            }
            kit.front((BODY, 4), [-1.0, w + 1.0], [h - 1.0, h + 1.0]);
            Keep::Out(None)
        }
        What::Planter { half, high, kind } => {
            let (w, h) = (f32::from(half) * k, f32::from(high));
            let out = (0.09 * p).round().max(2.0);
            let trough = (0.45 * h).round().max(2.0);
            let front = out / 2.0;
            let at = [0.0, front, trough / 2.0 - h];
            let box_half = [w, front, trough / 2.0];
            kit.part(
                (WOOD, 2),
                Shape::Box(box_half, 0.3),
                at,
                [0.0; 3],
                Join::Hard,
            );
            let hedge = h - trough;
            kit.block(
                (LEAF, 2),
                [w - 0.5 * k, front, hedge / 2.0],
                [0.0, front, -hedge / 2.0],
                0.5,
            );
            let n = i32::from(half) * 2 / 3;
            for i in 0..n {
                let id = hash(i, i32::from(kind), 0xb100);
                let x = (-f32::from(half) + 1.5 + 3.0 * i as f32 + unit(id, 0).round()) * k;
                let z = -0.7 * hedge * unit(id, 1);
                let r = if large { 1.3 } else { 0.9 };
                // Some are only leaves.
                let skin = if unit(id, 2) < 0.7 {
                    (BLOOM, 4)
                } else {
                    (LEAF, 4)
                };
                kit.part(
                    skin,
                    Shape::Ball(r),
                    [x, out - 0.3, z],
                    [0.0; 3],
                    Join::Hard,
                );
            }
            Keep::Out(None)
        }
        What::Door {
            half,
            tall,
            head,
            broken,
        } => door(
            kit,
            &Hole {
                half: f32::from(half),
                tall: f32::from(tall),
                head,
            },
            broken,
        ),
        What::Sign { half, high } => {
            let (w, h) = (f32::from(half), f32::from(high));
            let board = Shape::Box([w, 0.75, h], 0.3);
            kit.part((WOOD, 5), board, [0.0, 1.75, h], [0.0; 3], Join::Hard);
            kit.front(
                (WOOD, 6),
                [-w - 1.0, w + 1.0],
                [2.0 * h - 1.0, 2.0 * h + 1.0],
            );
            kit.front((WOOD, 3), [-w - 1.0, w + 1.0], [-1.0, 1.0]);
            let mark = 0.075 * p;
            kit.paint((CLOTH, 3), [mark, p, mark], [0.0, 0.0, h], [0.0, 45.0, 0.0]);
            for x in [-1.0, 1.0] {
                let hook = Shape::Box([0.5, 0.5, 2.0], 0.0);
                let at = [x * (0.6 * w).round() + 0.5, 1.5, 2.0 * h + 1.5];
                kit.part((WOOD, 1), hook, at, [0.0; 3], Join::Hard);
            }
            Keep::Out(None)
        }
    }
}

/// A rounded stone, bedded to its middle, that is seen whole within `w` and `h`.
fn stone(kit: &mut Kit, k: f32, [w, h]: [f32; 2], kind: u8) {
    let id = hash(i32::from(kind), 0, 0x570e);
    let r = (0.3 * h.min(w)).clamp(0.6, 0.09 * kit.px);
    // Some are a pixel smaller.
    let less = if h >= 5.0 { unit(id, 0).round() } else { 0.0 };
    let aside = if w >= 6.0 {
        unit(id, 1).round() * k
    } else {
        0.0
    };
    // A round edge is seen from farther around, and the more so the more it is seen aslant.
    let high = (h - less - 2.0 * r * ((1.0 + k * k).sqrt() - 1.0)).max(2.0 * r);
    let wide = (w - aside - 2.0 * r * (k - 1.0)).max(2.0 * r);
    let middle = [(w - aside) / 2.0, 0.0, (h - less) / 2.0];
    kit.block((BODY, 3), [wide / 2.0, r, high / 2.0], middle, 0.95 * r);
    if h >= 4.0 {
        let z = middle[2];
        let all = [-1.0, w + 1.0];
        kit.front((BODY, 4), all, [z + 0.2 * high, h + r]);
        kit.front((BODY, 2), all, [-r - 1.0, z - 0.32 * high]);
    }
}

fn door(kit: &mut Kit, hole: &Hole, broken: bool) -> Keep {
    let p = kit.px;
    let frame = (0.09 * p).round().max(1.0);
    let deep = frame_wide(p);
    kit.opening(hole, [frame; 2], deep);
    let Hole { half, tall, .. } = *hole;
    // The stones it is set in: joints up both sides.
    let each = (0.22 * p).round();
    let mut z = each;
    while z < tall - 0.6 * half {
        for x in [-half - frame / 2.0, half + frame / 2.0] {
            let at = [x, 1.0, z + 0.5];
            kit.paint((TRIM, 1), [frame / 2.0 + 0.4, 1.0, 0.5], at, [0.0; 3]);
        }
        z += each;
    }
    let leaf = |kit: &mut Kit, skin, x: [f32; 2], z: [f32; 2]| {
        kit.paint(
            skin,
            [(x[1] - x[0]) / 2.0, 0.4, (z[1] - z[0]) / 2.0],
            [(x[0] + x[1]) / 2.0, -deep, (z[0] + z[1]) / 2.0],
            [0.0; 3],
        );
    };
    let up = [-p, tall + p];
    let across = [-half - 2.0, half + 2.0];
    if broken {
        // It stands open: the floor goes in over a worn sill, rough stone shows at its sides and over it, and then there
        // is nothing but the dark. A light wall has nothing dark of its own, so that is of the beams.
        leaf(kit, (WOOD, 0), across, up);
        // How far the stones come in, as shares of its width, and how high they go.
        for (side, stones) in [
            (-1.0, [(0.2, 0.3), (0.12, 0.56), (0.17, 0.8), (0.1, 1.1)]),
            (1.0, [(0.13, 0.24), (0.19, 0.5), (0.1, 0.74), (0.16, 1.1)]),
        ] {
            let mut from = -p;
            for (i, (wide, to)) in stones.into_iter().enumerate() {
                let to = (tall * to).round();
                let inner = side * (half - (2.0 * half * wide).round());
                let outer = side * (half + 2.0);
                let x = [inner.min(outer), inner.max(outer)];
                leaf(kit, (BODY, 0), x, [from, to]);
                leaf(kit, (WOOD, u8::from(i % 2 == 0)), x, [to - 1.0, to]);
                from = to;
            }
        }
        let sill = (0.09 * tall).round().max(1.0);
        leaf(kit, (BODY, 0), across, [-p, 2.0 * sill]);
        leaf(kit, (BODY, 3), across, [-p, sill]);
        return Keep::Out(Some(*hole));
    }
    leaf(kit, (DOOR, 3), across, up);
    let plank = (0.16 * p).round();
    let mut x = -half + plank;
    while x < half - 1.0 {
        leaf(kit, (DOOR, 2), [x, x + 1.0], up);
        leaf(kit, (DOOR, 4), [x + 1.0, x + 2.0], up);
        x += plank;
    }
    for z in [0.25, 0.75].map(|z| (z * tall).round()) {
        leaf(
            kit,
            (DOOR, 1),
            [-half - 1.0, 0.3 * half],
            [z - 1.0, z + 1.0],
        );
    }
    let top = tall - if kit.under { 0.0 } else { deep };
    leaf(kit, (DOOR, 0), across, [top - 1.0, top + 1.0]);
    let knob = Shape::Ball(if p < 24.0 { 0.8 } else { 1.2 });
    let at = [(0.6 * half).round(), 0.5 - deep, (0.45 * tall).round()];
    kit.part((KNOB, 5), knob, at, [0.0; 3], Join::Hard);
    Keep::Out(Some(*hole))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels of a piece, by column and by height above its spot, of which the lowest is 1.
    /// In water that is how far below it.
    fn pixels(side: usize, what: What, px: i32, under: bool) -> Vec<(i32, i32, Bit)> {
        let d = bake(side, what, px, under, Raster::default());
        let all = d.bits.iter().enumerate().map(|(i, bit)| {
            let (x, y) = (d.x0 + i as i32 % d.w, d.y0 + i as i32 / d.w);
            let up = falls(side) * x - y;
            (x, if under { -up } else { up }, *bit)
        });
        all.filter(|b| b.2 != Bit::None).collect()
    }

    /// Stones and beams fill their part of a wall on every side, and never reach into the next.
    #[test]
    fn pieces_keep_to_their_cells() {
        for (px, under) in [(16, false), (32, false), (16, true), (32, true)] {
            for side in [SE, super::super::form::S, SW] {
                for (wide, high) in [(5u8, 4u8), (8, 6), (13, 9), (16, 3)] {
                    let stone = |rough, kind| What::Stone {
                        wide,
                        high,
                        rough,
                        kind,
                    };
                    let board = |log| What::Board {
                        wide,
                        high,
                        log,
                        kind: 1,
                    };
                    // How much of its own part each fills at least, in hundredths.
                    for (what, joint, least) in [
                        (What::Beam { wide, high }, 0, 100),
                        (What::Post { wide, high }, 0, 100),
                        (stone(false, 0), 1, 80),
                        (stone(true, 1), 1, 45),
                        (board(false), 1, 80),
                        (board(true), 1, 70),
                    ] {
                        let (w, h) = (i32::from(wide) - joint, i32::from(high) - joint);
                        let all = pixels(side, what, px, under);
                        for (x, z, _) in &all {
                            assert!(
                                (0..w).contains(x) && (1..=h).contains(z),
                                "{what:?} on side {side} at {px}, water {under}: {x}, {z}"
                            );
                        }
                        let n = all.len() as i32;
                        assert!(
                            n * 100 >= w * h * least,
                            "{what:?} on side {side} at {px}, water {under}: {n} of {}",
                            w * h
                        );
                    }
                }
            }
        }
    }

    /// What water shows of a stone or a window on a slanting wall is no sheared copy of what is seen of it: moving each
    /// pixel as far below the foot as it is above does not give it.
    #[test]
    fn water_sees_pieces_of_their_own() {
        let window = What::Window {
            half: 6,
            tall: 16,
            head: Head::Square,
            bars: (1, 1),
            gleam: 1,
            broken: false,
        };
        let steps = |side, under| {
            let mut all: Vec<_> = pixels(side, window, 32, under)
                .into_iter()
                .filter_map(|(x, z, bit)| match bit {
                    Bit::Full { role, step, .. } => Some((x, z, role, step)),
                    _ => None,
                })
                .collect();
            all.sort_unstable();
            all
        };
        for side in [SE, SW] {
            let (above, below) = (steps(side, false), steps(side, true));
            let same = below
                .iter()
                .filter(|b| above.binary_search(b).is_ok())
                .count();
            assert!(
                !below.is_empty() && same * 10 < below.len() * 9,
                "{side}: {same}"
            );
        }
    }

    /// The dark of an open window is about as wide on a slanting wall as on one that looks south.
    #[test]
    fn openings_are_as_wide_aslant() {
        for (px, under) in [(16, false), (32, false), (16, true), (32, true)] {
            let (half, tall) = (px / 6, px / 2);
            let what = What::Window {
                half: half as u8,
                tall: tall as u8,
                head: Head::Square,
                bars: (0, 0),
                gleam: 0,
                broken: true,
            };
            let dark = |side| {
                let all = pixels(side, what, px, under);
                let open = |b: &(i32, i32, Bit)| {
                    b.1 == tall / 2 && matches!(b.2, Bit::Full { role: WOOD, .. })
                };
                all.into_iter().filter(open).count() as i32
            };
            let south = dark(super::super::form::S);
            assert_eq!(south, 2 * half, "at {px}, water {under}");
            for side in [SE, SW] {
                let n = dark(side);
                assert!(
                    n + 2 >= south && n * 3 >= south * 2,
                    "side {side} at {px}, water {under}: {n} of {south}"
                );
            }
        }
    }

    /// The longest straight stretch of a piece's edge, level or upright, in pixels.
    fn straight(all: &[(i32, i32, Bit)]) -> i32 {
        let there: std::collections::BTreeSet<_> = all.iter().map(|b| (b.0, b.1)).collect();
        let mut longest = 0;
        for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let edge =
                |x: i32, z: i32| there.contains(&(x, z)) && !there.contains(&(x + dx, z + dz));
            for &(x, z) in &there {
                let n = (0i32..).take_while(|n| edge(x + n * dz.abs(), z + n * dx.abs()));
                longest = longest.max(n.count() as i32);
            }
        }
        longest
    }

    /// Stains have no straight edges, which would show the cell they are laid in, and lie flat in the wall.
    #[test]
    fn stains_are_ragged() {
        for (px, wide, high) in [(16, 13, 9), (32, 26, 18), (32, 18, 18)] {
            for side in [SE, super::super::form::S, SW] {
                for kind in 0..4 {
                    let all = pixels(side, What::Patch { wide, high, kind }, px, false);
                    let (w, h) = (i32::from(wide), i32::from(high));
                    let n = all.len() as i32;
                    assert!(n * 5 > w * h, "side {side} at {px}, {kind}: {n}");
                    assert!(n * 5 < w * h * 4, "side {side} at {px}, {kind}: {n}");
                    let edge = straight(&all);
                    assert!(
                        edge * 2 <= w.max(h) + 2,
                        "side {side} at {px}, {kind}: {edge}"
                    );
                    let flat = |b: &Bit| matches!(b, Bit::Full { step: 3, .. });
                    assert!(
                        all.iter().all(|b| flat(&b.2)),
                        "side {side} at {px}, {kind}"
                    );
                }
            }
        }
    }

    /// A crack is one thing, a pixel wide, that goes down the wall and bends, and never a long level dash.
    #[test]
    fn cracks_bend_and_branch() {
        for px in [16, 32] {
            for side in [SE, super::super::form::S, SW] {
                for kind in 0..6 {
                    let all = pixels(side, What::Crack { kind }, px, false);
                    let there: std::collections::BTreeSet<_> =
                        all.iter().map(|b| (b.0, b.1)).collect();
                    let name = format!("side {side} at {px}, {kind}");
                    let rows = there
                        .iter()
                        .map(|p| p.1)
                        .collect::<std::collections::BTreeSet<_>>();
                    let columns = there
                        .iter()
                        .map(|p| p.0)
                        .collect::<std::collections::BTreeSet<_>>();
                    assert!(rows.len() as i32 * 3 > px, "{name}: {} rows", rows.len());
                    assert!(columns.len() > 2, "{name}: {} columns", columns.len());
                    // Somewhere it is in two places at once.
                    let forks = rows.iter().any(|z| {
                        let row: Vec<_> = there.iter().filter(|p| p.1 == *z).map(|p| p.0).collect();
                        row.windows(2).any(|w| w[1] - w[0] > 1)
                    });
                    // In small there is not always room for a branch.
                    assert!(forks || px < 24, "{name}");
                    let level = there
                        .iter()
                        .map(|(x, z)| (0..).take_while(|n| there.contains(&(x + n, *z))).count())
                        .max();
                    assert!(level.is_some_and(|n| n <= 6), "{name}: {level:?}");
                    let mut found = vec![*there.first().unwrap()];
                    let mut left = there.clone();
                    left.remove(&found[0]);
                    let mut next = 0;
                    while let Some((x, z)) = found.get(next).copied() {
                        next += 1;
                        for (dx, dz) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                            if left.remove(&(x + dx, z + dz)) {
                                found.push((x + dx, z + dz));
                            }
                        }
                    }
                    assert!(left.is_empty(), "{name}: {left:?} is apart");
                }
            }
        }
    }

    /// Tufts on a wall are of more than one step, and larger ones are smaller ones with more around them.
    #[test]
    fn tufts_on_walls_are_speckled() {
        for px in [16, 32] {
            for side in [SE, super::super::form::S, SW] {
                for kind in 0..4 {
                    let mut before = std::collections::BTreeSet::new();
                    for size in 0..TUFTS.len() as u8 {
                        let mut all = pixels(side, What::Tuft { size, kind }, px, false);
                        all.retain(|b| b.2 != Bit::Line);
                        let name = format!("side {side} at {px}, {size} {kind}");
                        let there: std::collections::BTreeSet<_> =
                            all.iter().map(|b| (b.0, b.1)).collect();
                        let (n, less) = (there.len(), before.len());
                        assert!(n > less, "{name}: {n} after {less}");
                        assert!(before.is_subset(&there), "{name}: {before:?} {there:?}");
                        before = there;
                        let steps: std::collections::BTreeSet<_> = all
                            .iter()
                            .filter_map(|b| match b.2 {
                                Bit::Full { step, .. } => Some(step),
                                _ => None,
                            })
                            .collect();
                        assert!(size < 2 || steps.len() > 1, "{name}: {steps:?}");
                    }
                }
            }
        }
    }

    /// A window is as wide and as high on every side, all of it is closed, and its panes are only seen through it.
    #[test]
    fn windows_are_whole() {
        for (px, under) in [(16, false), (32, false), (16, true), (32, true)] {
            for side in [SE, super::super::form::S, SW] {
                let (half, tall) = (px / 6, px / 2);
                let what = What::Window {
                    half: half as u8,
                    tall: tall as u8,
                    head: Head::Square,
                    bars: (1, 1),
                    gleam: 1,
                    broken: false,
                };
                let all = pixels(side, what, px, under);
                let inside = |x: i32, z: i32| (-half..half).contains(&x) && (1..=tall).contains(&z);
                let n = all.iter().filter(|b| inside(b.0, b.1)).count() as i32;
                assert_eq!(n, 2 * half * tall, "side {side} at {px}, water {under}");
                let mut panes = 0;
                for (x, z, bit) in all {
                    if matches!(bit, Bit::Full { role: GLASS, .. }) {
                        panes += 1;
                        assert!(inside(x, z), "side {side} at {px}, water {under}: {x}, {z}");
                    }
                }
                // From below the sill hides some of it.
                let least = if under { 6 } else { 3 };
                assert!(
                    panes * least > n,
                    "side {side} at {px}, water {under}: {panes} of {n}"
                );
            }
        }
    }
}
