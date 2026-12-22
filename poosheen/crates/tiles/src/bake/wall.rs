//! Walls that rise, outsides that sink into the dark, undersides, and steps.

use super::surface::seed;
use super::{FLAT, Frame, Stock, facing, line, offset, texel, triangle};
use crate::key::{
    Edge, GROUND_PERIOD, Hang, Mitre, Over, Phase, Rim, Skirt, Stair, WALL_PERIOD, Wall,
};
use crate::noise::{cells, hash, noise, unit, wave};
use crate::paint::{Ink, MIDDLE, Spot, look};
use art::Texel;
use content::{Build, Pattern};
use core_::{Dir8, Tri};

/// Pixels from the foot of the row, up the wall as the map measures it: straight, or up the screen for
/// a wall that looks diagonally.
pub fn up_wall(face: Dir8, x: i32, y: i32, px: i32) -> f32 {
    let (dx, dy) = face.delta();
    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
    let p = px as f32;
    let a = if dx > 0 { p - fx } else { fx };
    let b = if dy > 0 { p - fy } else { fy };
    match (dx, dy) {
        (0, _) => b,
        (_, 0) => a,
        _ => {
            // Near and far half: the cut between them is a line of equal height.
            let far = Tri::toward(face).contains(&triangle(x, y, px));
            if far { a + b } else { a + b - p }
        }
    }
}

fn along(face: Dir8, phase: u8, x: i32, y: i32, px: i32) -> f32 {
    let sideways = matches!(face, Dir8::E | Dir8::W);
    (i32::from(phase) * px + if sideways { y } else { x }) as f32 + 0.5
}

/// Which of the uneven pieces of a line a spot is on, and where that begins and ends.
fn pillar(u: f32, size: f32, period: f32, seed: u32) -> (i32, f32, f32) {
    let n = cells(period, size);
    let one = period / n as f32;
    let x = u / one;
    let i = x.floor() as i32;
    let from = |i: i32| i as f32 + 0.5 * (unit(hash(i.rem_euclid(n), 5, seed), 0) - 0.5);
    let i = if x < from(i) {
        i - 1
    } else if x >= from(i + 1) {
        i + 1
    } else {
        i
    };
    (i.rem_euclid(n), from(i) * one, from(i + 1) * one)
}

/// Share of its reach at which what goes down is gone.
const GONE: f32 = 0.92;
/// The reach of walls that go down for just one tile.
const ONE: f32 = 1.0 / GONE;

impl Stock {
    /// The stones of a wall at a place on the map, in pixels. They are drawn upright and at one size whichever way
    /// the wall runs, as one surface across all corners: a slanting wall is cut out of it, never sheared, and one
    /// seen at a flat angle shows less of it, never a pressed picture.
    fn stones(&self, material: u16, x: f32, y: f32) -> Ink {
        let p = self.px as f32;
        look(
            self.wall_look(material),
            self.material(material),
            &Spot {
                u: x / p,
                v: y / p,
                px: [p, p],
                period: [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)],
                time: 0.0,
                flow: None,
                variant: 0,
                lively: 1.0,
                patch: None,
            },
            seed(material) ^ 0xa11,
        )
    }

    /// Where on its stones a pixel of a wall lies, given how far along the wall and across its length it is.
    /// Only the courses of laid stone on walls that run south are turned, by a quarter, to follow the wall.
    pub fn on_stones(&self, material: u16, face: Dir8, along: f32, across: f32) -> [f32; 2] {
        if matches!(face, Dir8::E | Dir8::W) && !self.coursed(material) {
            [across, along]
        } else {
            [along, across]
        }
    }

    /// The texture of a wall, with its relief turned the way the wall looks.
    fn masonry(&self, material: u16, face: Dir8, along: f32, across: f32) -> Ink {
        let [x, y] = self.on_stones(material, face, along, across);
        let mut ink = self.stones(material, x, y);
        let (dx, dy) = face.delta();
        if dy == 0 {
            if !self.coursed(material) {
                ink.lean.swap(0, 1);
            }
            ink.lean[1] *= dx as f32;
        } else {
            ink.lean[1] *= dy as f32;
        }
        ink
    }

    /// Whether a wall is built in courses rather than grown.
    pub fn coursed(&self, material: u16) -> bool {
        let first = self.wall_look(material).layers.first();
        first.is_some_and(|l| matches!(l.pattern, Pattern::Slabs { .. } | Pattern::Planks { .. }))
    }

    fn natural(&self, material: u16) -> bool {
        self.material(material).ragged > 0.0
    }

    /// Where a pixel is on its wall: along it and up from its toe. All a wall shows follows from these.
    pub fn wall_place(&self, w: &Wall, x: i32, y: i32) -> [f32; 2] {
        [
            along(w.face, w.phase, x, y, self.px),
            (i32::from(w.row) * self.px) as f32 + up_wall(w.face, x, y, self.px),
        ]
    }

    /// How far across its wall's length a pixel is on the map.
    pub fn across(&self, face: Dir8, drift: u8, x: i32, y: i32) -> f32 {
        let sideways = matches!(face, Dir8::E | Dir8::W);
        (i32::from(drift) * self.px + if sideways { x } else { y }) as f32 + 0.5
    }

    pub fn wall_texel(&self, w: &Wall, x: i32, y: i32) -> Texel {
        let p = self.px as f32;
        let squeeze = f32::from(w.depth) / f32::from(w.units);
        let [along, up] = self.wall_place(w, x, y);
        let top = f32::from(w.depth) * p;
        let tall = up / squeeze;
        let natural = !self.coursed(w.material);
        // Rock steps down a slant pillar by pillar, so its lip and its foot do too.
        let edge = (top - up).min(up);
        let (mut ink, frame, up) = if natural {
            self.rock(w, along, up)
        } else {
            let across = self.across(w.face, w.drift, x, y);
            (
                self.masonry(w.material, w.face, along, across),
                facing(w.face),
                up,
            )
        };
        let m = self.material(w.material);
        let base = tall / f32::from(w.units);

        let u = along / p;
        let rough = if natural {
            wave(u, 0.2, f32::from(WALL_PERIOD), seed(w.material))
        } else {
            0.0
        };
        // Even where walls meet, so that no point marks the corner.
        let rough = rough * self.off_mitre(w.mitre, x, y);
        let from_top = top - up;
        let lip = (p * 0.16 * squeeze.max(0.75)).round() + (rough * p * 0.05).round();
        match w.top {
            Rim::Ends if from_top < lip => {
                let edge = from_top < 1.0;
                ink = Ink {
                    ramp: self.wall_ramp(w.material),
                    step: MIDDLE + if edge { 3.0 } else { 2.0 },
                    lean: [0.0, 0.0],
                    rise: 0.0,
                    glow: 0.0,
                };
                return texel(&ink, &FLAT, base, m);
            }
            Rim::Ends if from_top < lip + 1.0 => ink.step = 0.0,
            Rim::Ends if from_top < lip + p * 0.1 * squeeze => ink.step -= 1.0,
            // A ledge a pixel wide says where a tier ends.
            Rim::Goes if from_top < 1.0 => ink.step = MIDDLE + 2.0,
            _ => {}
        }
        match w.foot {
            Rim::Ends => {
                let dark = p * squeeze;
                if up < 1.0 {
                    ink.step = 0.0;
                } else if up < dark * 0.14 + rough * 2.0 {
                    ink.step -= 2.0;
                } else if up < dark * 0.42 + rough * 3.0 {
                    ink.step -= 1.0;
                }
            }
            Rim::Goes if up < 1.0 => ink.step = 0.0,
            Rim::Goes if up < p * 0.14 * squeeze => ink.step -= 1.0,
            Rim::Goes => {}
        }
        match self.near_mitre(w.mitre, x, y) {
            // Rock is worn round at its corners, and light turns there. Laid stone has a clean edge.
            Some(_) if natural => {}
            Some(Mitre::Outside) => ink.step = ink.step.max(MIDDLE) + 1.0,
            Some(Mitre::Inside) => ink.step = ink.step.min(MIDDLE) - 2.0,
            None => {}
        }
        if natural && edge < 1.0 {
            ink.step = ink.step.min(1.0);
        }
        texel(&ink, &frame, base, m)
    }

    /// A face of rock: blocks piled into pillars that stand side by side. Each block is a body of its own, drawn by
    /// the sides of it that show: its top, and those of its flanks that the wall turns to the viewer, each lit as it
    /// faces. Along a slant every pillar stands lower than the one before, whole and level. Tells how far up its own
    /// pillar the pixel is, too.
    fn rock(&self, w: &Wall, along: f32, up: f32) -> (Ink, Frame, f32) {
        let p = self.px as f32;
        let period = f32::from(WALL_PERIOD);
        let own = seed(w.material);
        let ramp = self.wall_ramp(w.material);
        let (size, tall) = self
            .wall_look(w.material)
            .layers
            .iter()
            .find_map(|l| match l.pattern {
                Pattern::Crags { w, h } => Some((w, h)),
                _ => None,
            })
            .unwrap_or((0.9, 0.5));
        let u = along / p;
        let bend = (noise(u, up / p, 0.5, [period, 4.0], own ^ 21) - 0.5) * 0.22;
        let (dx, dy) = w.face.delta();
        // Seen from the side or from behind, a cliff shows broad backs and little of what is between them.
        let front = dy > 0;
        let size = size
            * if front || w.face.diagonal() {
                1.25
            } else {
                2.0
            };
        let (id, west, east) = pillar(u + bend, size, period, own ^ 23);
        let wide = east - west;
        let t = (u + bend - west) / wide;
        let up = if dx != 0 && dy != 0 {
            let middle = ((west + east) * 0.5 * p).round();
            up + dx as f32 * (along - middle)
        } else {
            up
        };
        let r = |k: u32| unit(hash(id, 7, own), k);
        // Some stand a little lower than the edge.
        let up = if front {
            up + (r(3) * r(3) * 0.3 * p).round()
        } else {
            up
        };
        // Down from the top of the pillar, in tiles, and which of its blocks that is. They broke at a slant.
        let v = f32::from(w.depth) - up / p;
        let every = tall * (1.5 + 1.3 * r(0));
        let shifted = (v + (t - 0.5) * wide * (r(2) * 1.5 - 0.75)) / every + r(1);
        let block = shifted.floor();
        let q = (shifted - block) * every;
        let b = |k: u32| unit(hash(id, block as i32, own ^ 77), k);

        // The flanks from west to east, and where one turns into the next.
        let (flanks, turns): ([Dir8; 3], [f32; 2]) = match (dx, dy) {
            (0, 1) => (
                [Dir8::SW, Dir8::S, Dir8::SE],
                [0.12 + 0.2 * b(0), 0.62 + 0.2 * b(1)],
            ),
            (0, _) => (
                [Dir8::NW, Dir8::N, Dir8::NE],
                [0.12 + 0.2 * b(0), 0.62 + 0.2 * b(1)],
            ),
            // Blocks one behind the other, whose south ends look at the viewer.
            (_, 0) => ([w.face, w.face, Dir8::S], [0.0, 0.7 + 0.15 * b(0)]),
            (1, _) => {
                let front = if dy > 0 { Dir8::S } else { Dir8::N };
                ([front, front, Dir8::E], [0.0, 0.4 + 0.25 * b(0)])
            }
            _ => {
                let front = if dy > 0 { Dir8::S } else { Dir8::N };
                ([Dir8::W, front, front], [0.35 + 0.25 * b(0), 1.0])
            }
        };
        // The edge between two flanks leans, so that they are wedges and no stripes.
        let lean = (q / every - 0.5) * (b(4) - 0.5) * 0.8;
        let turns = turns.map(|x| if x > 0.0 && x < 1.0 { x + lean } else { x });
        let flank = usize::from(t > turns[0]) + usize::from(t > turns[1]);
        let looks = flanks[flank];
        // The top recedes from the edge between the flanks toward both sides.
        let ridge = if turns[1] < 1.0 && dx >= 0 {
            turns[1]
        } else {
            turns[0]
        };
        let deep = (0.1 + 0.14 * b(2)) * (1.0 - 0.7 * (t - ridge).abs());
        let side = t.min(1.0 - t) * wide * p;
        let tone = if front {
            (b(3) * 2.0 - 1.0).round()
        } else {
            -(b(3) * 0.8).round()
        };
        let (step, frame) = if q < deep {
            (MIDDLE + if front { 2.0 } else { 1.0 } + tone.min(0.0), FLAT)
        } else {
            let turned = match looks {
                Dir8::S => 0.0,
                Dir8::SW => 1.0,
                _ if !front => 0.0,
                _ => -1.0,
            };
            let mut step = MIDDLE + turned + tone;
            // Chips and hollows, with edges as hard as the block's.
            let worn = noise(u, v.rem_euclid(4.0), 0.16, [period, 4.0], own ^ 25);
            if worn > 0.76 {
                step -= 1.0;
            }
            if q > every - 0.12 {
                step -= 1.0;
            }
            (step, facing(looks))
        };
        // The dark between blocks, and the light on their upper edges.
        let step = if side < 1.0 {
            if front { 0.0 } else { 1.0 }
        } else if q * p < 1.0 {
            1.0
        } else if (q - deep).abs() * p < 0.5 {
            MIDDLE + if front { 3.0 } else { 2.0 }
        } else {
            step.max(1.0)
        };
        // Moss and the like lies over the blocks.
        let over = self.stones(w.material, along, v * p).ramp;
        let ink = Ink {
            ramp: if step > 0.0 { over } else { ramp },
            step,
            lean: [0.0; 2],
            rise: 0.0,
            glow: 0.0,
        };
        (ink, frame, up)
    }

    fn near_mitre(&self, bits: u16, x: i32, y: i32) -> Option<Mitre> {
        if bits == 0 {
            return None;
        }
        let n = self.px;
        let t = triangle(x, y, n);
        let k = t as usize;
        let side = match t {
            Tri::N => y,
            Tri::E => n - 1 - x,
            Tri::S => n - 1 - y,
            Tri::W => x,
        };
        // Pixels from the two cuts, each named by the triangle it is clockwise of.
        let falling = (x - y).abs();
        let rising = (x + y + 1 - n).abs();
        let (after, before) = if k.is_multiple_of(2) {
            (rising, falling)
        } else {
            (falling, rising)
        };
        for (slot, d) in [(k, side), (4 + k, after), (4 + (k + 3) % 4, before)] {
            if d < 1 {
                match bits >> (2 * slot) & 3 {
                    1 => return Some(Mitre::Outside),
                    2 => return Some(Mitre::Inside),
                    _ => {}
                }
            }
        }
        None
    }

    /// 0 at the nearest edge where this wall meets another, 1 well away from it.
    fn off_mitre(&self, bits: u16, x: i32, y: i32) -> f32 {
        let p = self.px as f32;
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let falling = (fx - fy).abs();
        let rising = (fx + fy - p).abs();
        let mut near = f32::MAX;
        for slot in (0..8).filter(|s| bits >> (2 * s) & 3 != 0) {
            near = near.min(match slot {
                0 => fy,
                1 => p - fx,
                2 => p - fy,
                3 => fx,
                4 | 6 => rising,
                _ => falling,
            });
        }
        (near / (0.3 * p)).min(1.0)
    }

    /// The rock between rooms: the same stones as their walls, in the dark.
    pub fn cap_texel(&self, material: u16, phase: Phase, x: i32, y: i32) -> Texel {
        let p = self.px as f32;
        let (ox, oy) = offset(phase, self.px);
        let m = self.material(material);
        let spot = Spot {
            u: ((ox + x) as f32 + 0.5) / p,
            v: ((oy + y) as f32 + 0.5) / p,
            px: [p, p],
            period: [f32::from(GROUND_PERIOD); 2],
            time: 0.0,
            flow: None,
            variant: 0,
            lively: 1.0,
            patch: None,
        };
        let mut ink = look(self.wall_look(material), m, &spot, seed(material) ^ 0xa11);
        ink.step = (ink.step * 0.4).floor().max(0.0);
        ink.lean = [0.0; 2];
        texel(&ink, &FLAT, 0.0, m)
    }

    /// Darkens course by course. `None` once it is lost in the dark.
    fn sink(
        &self,
        material: u16,
        mut ink: Ink,
        below: f32,
        wobble: f32,
        reach: f32,
        frame: &Frame,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let wobble = wobble * reach * 0.22;
        let deep = (below / p + wobble.max(-below / p)) / reach;
        if deep > GONE {
            return None;
        }
        if deep > 0.76 {
            return Some(line(ink.ramp, frame));
        }
        ink.step = (ink.step - (deep * 5.0).floor()).max(0.0);
        Some(texel(&ink, frame, 0.0, self.material(material)))
    }

    /// Where a pixel is on the outside of a room: along it, across its length on the map, and how deep.
    pub fn skirt_place(&self, s: &Skirt, x: i32, y: i32) -> [f32; 3] {
        let below = ((i32::from(s.row) + 1) * self.px) as f32 - up_wall(s.face, x, y, self.px);
        [
            along(s.face, s.phase, x, y, self.px),
            self.across(s.face, s.drift, x, y),
            if s.face.diagonal() {
                below / 2.0
            } else {
                below
            },
        ]
    }

    pub fn skirt_texel(&self, s: &Skirt, x: i32, y: i32) -> Texel {
        let p = self.px as f32;
        let frame = facing(s.face);
        let sideways = matches!(s.face, Dir8::E | Dir8::W);
        let [along, across, below] = self.skirt_place(s, x, y);
        let natural = self.natural(s.material);
        let ink = self.masonry(s.material, s.face, along, across);
        // By the place on the map and not along the wall, so the end has no jump at a corner.
        let period = [f32::from(GROUND_PERIOD); 2];
        let place = if sideways {
            [across / p, along / p]
        } else {
            [along / p, across / p]
        };
        let n = |size: f32, k: u32| {
            noise(place[0], place[1], size, period, seed(s.material) ^ k) * 2.0 - 1.0
        };
        let wobble = if natural {
            n(0.34, 5) * 0.8 + n(0.14, 6) * 0.2
        } else {
            0.0
        };
        self.sink(s.material, ink, below, wobble.abs(), ONE, &frame)
            .unwrap_or_default()
    }

    /// How far below its edge a pixel hangs, and the way that edge looks.
    pub fn hang_place(&self, o: &Over, x: i32, y: i32) -> (f32, Dir8) {
        let p = self.px as f32;
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (from, face) = match o.edge {
            Edge::Side => (p, Dir8::S),
            Edge::Falling => (fx, Dir8::SW),
            Edge::Rising => (p - fx, Dir8::SE),
        };
        (f32::from(o.down) * p + fy - from, face)
    }

    pub fn hang_texel(&self, h: &Hang, x: i32, y: i32, time: f32) -> Texel {
        let over = if 2 * x < self.px { h.left } else { h.right };
        let Some(o) = over else {
            return Texel::default();
        };
        let (below, face) = self.hang_place(&o, x, y);
        let at = [
            i32::from(h.phase) * self.px + x,
            i32::from(h.drift) * self.px + y,
        ];
        self.underside(&o, at, below, face, time)
            .unwrap_or_default()
    }

    fn underside(
        &self,
        o: &Over,
        [x, y]: [i32; 2],
        below: f32,
        face: Dir8,
        time: f32,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let along = x as f32 + 0.5;
        let frame = facing(face);
        let m = self.material(o.material);
        if o.pours {
            let ink = self.fall_ink(o.material, Dir8::S, x, below as i32, time);
            // Bulges over the edge as any fall does.
            let period = f32::from(WALL_PERIOD);
            let lip = 0.13 + 0.09 * wave(along / p, 0.25, period, 78).abs();
            if below < lip * p {
                let ramp = self.foam(o.material).unwrap_or(m.ramp.index);
                let (ramp, step) = if below < (lip - 0.07) * p {
                    (m.ramp.index, MIDDLE + 1.0)
                } else {
                    (ramp, MIDDLE + 2.0)
                };
                let ink = Ink {
                    ramp,
                    step,
                    lean: [0.0; 2],
                    rise: 0.0,
                    glow: 0.0,
                };
                return Some(texel(&ink, &FLAT, 0.0, m));
            }
            // Breaks into strands, then drops, instead of ending.
            let strand = wave(along / p, 0.12, f32::from(WALL_PERIOD), 77) * 0.5 + 0.5;
            let deep = below / p / (0.8 + 1.6 * strand);
            return (deep < 1.0).then(|| {
                let ink = Ink {
                    step: ink.step - (deep * 4.0).floor(),
                    ..ink
                };
                texel(&ink, &frame, 0.0, m)
            });
        }
        if !o.laid && self.natural(o.material) {
            return self.crag(o, along, y as f32 + 0.5, below);
        }
        let mut ink = self.masonry(o.material, face, along, y as f32 + 0.5);
        let lip = (p * 0.1).round();
        if below < lip {
            ink.ramp = self.wall_ramp(o.material);
            ink.step = MIDDLE + 2.0;
        } else if below < lip + 1.0 {
            ink.step = 0.0;
        }
        self.sink(o.material, ink, below, 0.0, ONE, &frame)
    }

    /// Rock that hangs in the air: pillars of uneven width and length, round, broken by ledges, each ending in a tip,
    /// with darker ones in the gaps behind. What grows on top droops over the edge. Each pillar is a piece of its own,
    /// upright and measured from the edge above its middle: a slanting edge only cuts their tops, and where an edge
    /// turns one pillar ends and the next begins.
    fn crag(&self, o: &Over, along: f32, y: f32, below: f32) -> Option<Texel> {
        let material = o.material;
        let p = self.px as f32;
        let period = f32::from(WALL_PERIOD);
        let own = seed(material);
        let m = self.material(material);
        let (u, d, v) = (along / p, below / p, y / p);
        let blade = unit(hash((along / 2.0) as i32, 3, own), 1);
        let droops = 0.08 + 0.07 * (wave(u, 0.6, period, own ^ 31) + 1.0) + 0.13 * blade * blade;
        let fringe = (droops * p).round().max(2.0);
        if below < fringe {
            let step = if below < 1.0 {
                MIDDLE + 2.0
            } else if below >= fringe - 1.0 {
                MIDDLE - 2.0
            } else {
                MIDDLE + (blade * 2.0).round() - 1.0
            };
            let ink = Ink {
                ramp: m.ramp.index,
                step,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            };
            return Some(texel(&ink, &FLAT, 0.0, m));
        }
        let frame = facing(Dir8::S);
        let bend = (noise(u, v, 0.7, [period, 4.0], own ^ 21) - 0.5) * 0.4 * d.min(1.0);
        let swell = wave(u, 1.7, period, own ^ 22) * 0.5 + 0.5;
        let half = (u * 2.0).floor() / 2.0;
        // How much lower the edge gets toward the east.
        let slope = match o.edge {
            Edge::Side => 0.0,
            Edge::Falling => 1.0,
            Edge::Rising => -1.0,
        };
        for (behind, size) in [(0.0, 0.66), (1.0, 0.4)] {
            let shift = bend + behind * 0.2;
            let (id, west, east) = pillar(u + shift, size, period, own ^ 23);
            let (mut west, mut east) = (west - shift, east - shift);
            if o.goes.0 < 2 {
                west = west.max(half - f32::from(o.goes.0) * 0.5);
            }
            if o.goes.1 < 2 {
                east = east.min(half + 0.5 + f32::from(o.goes.1) * 0.5);
            }
            let wide = east - west;
            let t = (u - west) / wide * 2.0 - 1.0;
            let d = d + slope * t * wide * 0.5;
            let r = unit(hash(id, 7, own), behind as u32);
            // Those cut short by a corner are thin, and not as long.
            let long = (0.5 + 0.75 * r + 0.95 * swell)
                * (1.0 - 0.12 * behind)
                * (0.35 + 0.65 * (wide / (0.7 * size)).min(1.0));
            let ragged = 0.06 * wave(u, 0.1, period, own ^ 24);
            let left = (long * (1.0 - 0.6 * t * t) + ragged - d) * p;
            if left <= 0.0 {
                continue;
            }
            let ramp = self.wall_ramp(material);
            if left < 1.0 {
                return Some(line(ramp, &frame));
            }
            // Ledges at heights of each pillar's own, lit on top and cracked beneath, sagging to the sides.
            let every = 0.34 + 0.3 * r;
            let ledge = (d / every + r * 5.0 + 0.3 * t * t).rem_euclid(1.0) * every * p;
            let mut step = MIDDLE + 1.0 - (d.max(0.0) / long * 3.2).floor() - 2.0 * behind;
            if ledge < 1.0 {
                step -= 2.0;
            } else if ledge < 3.0 {
                step += 1.0;
            } else if noise(u, v, 0.12, [period, 4.0], own ^ 25) > 0.72 {
                step -= 1.0;
            }
            if below < fringe + 2.0 {
                step -= 2.0;
            }
            if (1.0 - t.abs()) * wide * p * 0.5 < 1.0 {
                step = 0.0;
            }
            let ink = Ink {
                ramp,
                step: step.max(0.0),
                lean: [t, 0.0],
                rise: 0.0,
                glow: 0.0,
            };
            return Some(texel(&ink, &frame, 0.0, m));
        }
        None
    }

    /// Where a pixel is on a stair: from the left side of its strip as one looks down it, the strip's width,
    /// and up from the toe.
    pub fn stair_place(&self, s: &Stair, x: i32, y: i32) -> [f32; 3] {
        let p = self.px as f32;
        let (dx, dy) = s.face.delta();
        // A pixel right on a cut is measured from inside its own triangle.
        let (ix, iy) = triangle(x, y, self.px).side().delta();
        let (fx, fy) = (
            x as f32 + 0.5 + 0.01 * ix as f32,
            y as f32 + 0.5 + 0.01 * iy as f32,
        );
        let across = (fy * dx as f32 - fx * dy as f32).rem_euclid(p);
        let k = if s.face.diagonal() {
            core::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        let up = (i32::from(s.row) * self.px) as f32 + up_wall(s.face, x, y, self.px);
        [across * k, p * k, up]
    }

    /// Steps straight up a wall between two low cheeks.
    pub fn stair_texel(&self, s: &Stair, x: i32, y: i32) -> Texel {
        let p = self.px as f32;
        let span = &self.spans[s.span as usize];
        let deck = span.deck.material.map_or(s.material, |m| m.index);
        let top = f32::from(s.depth) * p;
        let frame = facing(s.face);
        let (dx, dy) = s.face.delta();
        let [across, strip, up] = self.stair_place(s, x, y);
        let from_left = across;
        let from_right = strip - across;
        let m = self.material(deck);
        if let Some(rail) = &span.rails {
            let rail_material = rail.material.map_or(s.material, |m| m.index);
            let wide = (rail.thick * p).round().max(3.0);
            let d = if s.left == 0 && from_left < wide {
                Some((from_left, true))
            } else if s.right == 0 && from_right < wide {
                Some((from_right, false))
            } else {
                None
            };
            if let Some((d, _)) = d {
                let ramp = self.wall_ramp(rail_material);
                // The cheek ends in a square block at its foot and at its top.
                let block = (s.foot && up < wide + 1.0) || (s.top && top - up < wide + 1.0);
                let seam = (s.foot && (up - wide - 1.0).abs() < 0.5)
                    || (s.top && (top - up - wide - 1.0).abs() < 0.5);
                let step = if d >= wide - 1.0 || d < 1.0 || (s.foot && up < 1.0) || seam {
                    0.0
                } else if d < 2.0 || block {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + 1.0
                };
                return texel(
                    &Ink {
                        ramp,
                        step,
                        lean: [0.0; 2],
                        rise: rail.height * p,
                        glow: 0.0,
                    },
                    &FLAT,
                    up / f32::from(s.depth),
                    self.material(rail_material),
                );
            }
        }
        match span.deck.build {
            Build::Rungs { per_tier } => {
                let every = top / f32::from(per_tier.max(1));
                let q = up.rem_euclid(every);
                let thick = (p / 10.0).round().max(2.0);
                if q >= thick + 1.0 {
                    return Texel::default();
                }
                let step = if q < 1.0 {
                    0.0
                } else if q >= thick {
                    MIDDLE + 2.0
                } else {
                    MIDDLE
                };
                texel(
                    &Ink {
                        ramp: m.ramp.index,
                        step,
                        lean: [0.0; 2],
                        rise: 2.0,
                        glow: 0.0,
                    },
                    &FLAT,
                    up / f32::from(s.depth),
                    m,
                )
            }
            build => {
                let n = if let Build::Steps { per_tier } = build {
                    per_tier
                } else {
                    6
                };
                let every = top / f32::from(n.max(1));
                let i = (up / every).floor();
                // From the front edge of a tread: a riser below it shows only when it looks at us.
                let q = up - i * every;
                let riser = match s.face {
                    Dir8::S => 0.45,
                    Dir8::SE | Dir8::SW => 0.4,
                    Dir8::E | Dir8::W => 0.25,
                    _ => 0.0,
                } * every;
                let worn = hash(i as i32, s.material.into(), 5).is_multiple_of(7);
                let along = i32::from(s.phase) * self.px + if dx != 0 && dy == 0 { y } else { x };
                let joint = matches!(s.face, Dir8::S | Dir8::N)
                    && (along + (i as i32 % 2) * self.px / 2).rem_euclid(self.px) == 0;
                let ramp = self.wall_ramp(deck);
                let (step, frame) = if q < 1.0 {
                    (0.0, frame)
                } else if q < riser {
                    (MIDDLE - 1.0, frame)
                } else if q < riser + 1.0 {
                    (MIDDLE + 3.0, FLAT)
                } else if joint {
                    (MIDDLE - 1.0, FLAT)
                } else {
                    (MIDDLE + if worn { 0.0 } else { 1.0 }, FLAT)
                };
                texel(
                    &Ink {
                        ramp,
                        step,
                        lean: [0.0; 2],
                        rise: 0.0,
                        glow: 0.0,
                    },
                    &frame,
                    (i + 0.5) * every / f32::from(s.depth),
                    m,
                )
            }
        }
    }
}
