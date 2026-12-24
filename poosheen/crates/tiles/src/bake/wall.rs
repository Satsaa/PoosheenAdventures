//! Walls that rise, outsides that sink into the dark, undersides, and steps.

use super::surface::seed;
use super::{FLAT, Frame, Stock, facing, line, offset, texel, triangle};
use crate::key::{
    Edge, GROUND_PERIOD, Hang, Mitre, Over, Phase, Rim, Skirt, Stair, WALL_PERIOD, Wall,
};
use crate::noise::{hash, noise, unit, wave};
use crate::north::deep;
use crate::paint::{Ink, MIDDLE, Spot, look};
use art::{Bitmap, Cover, Texel};
use content::{Build, Dress};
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

/// Share of its reach at which what goes down is gone.
const GONE: f32 = 0.92;
/// The reach of walls that go down for just one tile.
const ONE: f32 = 1.0 / GONE;

/// How thick the floors of rooms are, in tiles.
pub(super) const SLAB: f32 = 0.17;

impl Stock {
    /// The stones of a wall at a place on the map, in pixels. They are drawn upright and at one size whichever way
    /// the wall runs, as one surface across all corners: a slanting wall is cut out of it, never sheared, and one
    /// seen at a flat angle shows less of it, never a pressed picture.
    pub(super) fn stones(&self, material: u16, x: f32, y: f32) -> Ink {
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
        !crate::around::rock(self.material(material))
    }

    fn natural(&self, material: u16) -> bool {
        self.material(material).ragged > 0.0
    }

    /// A wall as water at its foot shows it: turned over about the line where it stands. Cliffs lean back as much as the
    /// viewer looks down on them, so they count as upright.
    pub(super) fn wall_mirrored(&self, w: &Wall, b: &Bitmap) -> Bitmap {
        let p = self.px;
        // One that stands on another counts its heights from the foot of that.
        let more = if w.foot == Rim::Ends {
            0
        } else {
            i32::from(w.depth) * p
        };
        // No water shows more of anything than this.
        let most = (4 * p).min(255);
        let mut out = Bitmap::new(b.w, (3 * most) as u16, b.pivot);
        for (i, t) in b.texels.iter().enumerate() {
            let (x, y) = (i % usize::from(b.w), i / usize::from(b.w));
            let (x, y) = (x as i32 - b.pivot.x, y as i32 - b.pivot.y);
            let on = |v: i32| v.clamp(0, p - 1);
            let toe = up_wall(w.face, on(x), on(y), p) + (on(y) - y) as f32;
            // The row below the lowest one of the wall here.
            let foot = (y as f32 + 0.5 + toe).floor() as i32 + i32::from(w.row) * p + more;
            let up = foot - y;
            if t.cover == Cover::None || !(1..=most).contains(&up) {
                continue;
            }
            if let Some(there) = out.get_mut(x + b.pivot.x, foot + up - 1 + b.pivot.y) {
                *there = Texel {
                    height: up as u8,
                    ..*t
                };
            }
        }
        out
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
        let met = w.north.and_then(|n| n.meet(x, y, self.px));
        if met.is_some_and(|m| m.open) {
            return Texel::default();
        }
        let [along, mut up] = self.wall_place(w, x, y);
        let across = self.across(w.face, w.drift, x, y);
        let mut top = f32::from(w.depth) * p;
        let mut on = *w;
        let mut tier = f32::from(u8::from(w.foot != Rim::Ends));
        if let Some(m) = met {
            on.face = m.face;
            on.material = m.material;
            if m.below {
                on.top = if m.ends {
                    Rim::Ends
                } else {
                    Rim::Goes(w.material)
                };
                on.foot = Rim::Goes(m.material);
                tier -= 1.0;
            }
            top = deep(m.face, w.depth, true) * p;
            up = m.up * top;
        }
        let w = &on;
        let squeeze = top / p / f32::from(w.units);
        let tall = up / squeeze;
        let natural = self.natural(w.material);
        let mut ink = self.masonry(w.material, w.face, along, across);
        let frame = facing(w.face);
        let m = self.material(w.material);
        let base = tall / f32::from(w.units) + tier * p;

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
        if let Some(i) = m.dress.as_ref().and_then(|d| {
            // What has another wall under or over it has no foot or beam there.
            let far = 9.0 * p;
            let foot = if w.foot == Rim::Ends { up } else { up + far };
            let head = if w.top == Rim::Ends { 0.0 } else { far };
            self.dressed(d, along, foot, from_top - lip + head)
        }) {
            ink = i;
        }
        match w.top {
            Rim::Ends if from_top < lip => {
                let edge = from_top < 1.0;
                ink = Ink {
                    ramp: m
                        .dress
                        .map_or_else(|| self.wall_ramp(w.material), |d| d.ramp.index),
                    step: MIDDLE + if edge { 3.0 } else { 2.0 },
                    lean: [0.0, 0.0],
                    rise: 0.0,
                    glow: 0.0,
                };
                return texel(&ink, &FLAT, base, m);
            }
            Rim::Ends if from_top < lip + 1.0 => ink.step = 0.0,
            Rim::Ends if from_top < lip + p * 0.1 * squeeze => ink.step -= 1.0,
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
            Rim::Goes(_) => {}
        }
        match self.near_mitre(w.mitre, x, y) {
            // Rock is worn round at its corners, and light turns there. Laid stone has a clean edge.
            Some(_) if natural => {}
            Some(Mitre::Outside) => ink.step = ink.step.max(MIDDLE) + 1.0,
            Some(Mitre::Inside) => ink.step = ink.step.min(MIDDLE) - 2.0,
            None => {}
        }
        texel(&ink, &frame, base, m)
    }

    /// The joinery of a wall, if a pixel is on any: `up` pixels from the floor and `down` from the lip. Every board is
    /// light where the light comes from and dark where it ends, so that it stands out of the wall.
    fn dressed(&self, d: &Dress, along: f32, up: f32, down: f32) -> Option<Ink> {
        let p = self.px as f32;
        // Walls come round after so many tiles, and all that hangs on a place must with them.
        let along = along.rem_euclid(f32::from(WALL_PERIOD) * p);
        let wide = |tiles: f32| (tiles * p).round();
        let ink = |ramp: u16, step: f32| {
            Some(Ink {
                ramp,
                step,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            })
        };
        // Short darker lines along the wood.
        let grain = |along: f32, across: f32, ramp: u16| {
            let own = hash((along / 4.0).floor() as i32, across as i32, u32::from(ramp));
            if unit(own, 2) < 0.22 { -1.0 } else { 0.0 }
        };
        // From its dark end, and where it is along itself.
        let board = |at: f32, wide: f32, long: f32| {
            let step = if at < 1.0 {
                MIDDLE - 2.0
            } else if at > wide - 1.0 {
                MIDDLE + 2.0
            } else {
                MIDDLE + grain(long, at, d.ramp.index)
            };
            ink(d.ramp.index, step)
        };
        if up < wide(d.foot) {
            return board(up, wide(d.foot), along);
        }
        if down < wide(d.beam) {
            return board(wide(d.beam) - down - 0.5, wide(d.beam), along);
        }
        if let Some((every, thick)) = d.posts {
            let (every, thick) = (f32::from(every) * p, wide(thick));
            let at = (along + (thick / 2.0).floor()).rem_euclid(every);
            if at < thick {
                return board(thick - at - 0.5, thick, up);
            }
            // Its shadow.
            if at < thick + 1.0 {
                return ink(d.ramp.index, 0.0);
            }
        }
        if let Some((ramp, high)) = d.panels {
            let (high, rail) = (wide(high), wide(0.07).max(2.0));
            if up < high {
                if up >= high - rail {
                    return board(up - high + rail, rail, along);
                }
                // Four boards to a tile, whatever its pixels.
                let one = p / 4.0;
                let at = along.rem_euclid(one);
                let own = unit(hash((along / one) as i32, 7, u32::from(ramp.index)), 1);
                return ink(
                    ramp.index,
                    if at < 1.0 {
                        MIDDLE - 2.0
                    } else if at < 2.0 {
                        MIDDLE + 1.0
                    } else {
                        let light = if own < 0.3 { MIDDLE - 1.0 } else { MIDDLE };
                        light + grain(up, along, ramp.index)
                    },
                );
            }
        }
        if let Some((ramp, at)) = d.painted {
            let one = p / 4.0;
            let off = (along.rem_euclid(one) - one / 2.0).abs() + (up - at * p).abs();
            if off < one * 0.4 {
                return ink(ramp.index, MIDDLE);
            }
        }
        None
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

    pub(super) fn skirt_texel(
        &self,
        s: &Skirt,
        x: i32,
        y: i32,
        rock: Option<(Ink, Frame)>,
    ) -> Texel {
        let p = self.px as f32;
        let frame = facing(s.face);
        let sideways = matches!(s.face, Dir8::E | Dir8::W);
        let [along, across, below] = self.skirt_place(s, x, y);
        let natural = self.natural(s.material);
        let (ink, frame) =
            rock.unwrap_or_else(|| (self.masonry(s.material, s.face, along, across), frame));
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

    /// The side of a floor, so far below its edge: a lit rim, the slab in its own shade, and a dark line below. Broken rock
    /// is not as even.
    pub(super) fn slab(
        &self,
        material: u16,
        [x, y]: [i32; 2],
        below: f32,
        face: Dir8,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let along = x as f32 + 0.5;
        let (frame, m) = (facing(face), self.material(material));
        let mut ink = self.masonry(material, face, along, y as f32 + 0.5);
        let uneven = if self.natural(material) {
            wave(along / p, 0.2, f32::from(WALL_PERIOD), 79) * 1.4
        } else {
            0.0
        };
        let thick = (p * SLAB + uneven).round();
        if below < 1.0 {
            ink.ramp = self.wall_ramp(material);
            ink.step = MIDDLE + 1.0;
            Some(texel(&ink, &frame, 0.0, m))
        } else if below < thick {
            ink.step = (ink.step - if below + 2.0 < thick { 1.0 } else { 2.0 }).max(1.0);
            Some(texel(&ink, &frame, 0.0, m))
        } else {
            (below < thick + 1.0).then(|| line(ink.ramp, &frame))
        }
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
        if o.laid {
            return self.slab(o.material, [x, y], below, face);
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
        let frame = facing(s.face);
        let (dx, dy) = s.face.delta();
        let [across, strip, mut up] = self.stair_place(s, x, y);
        let mut depth = f32::from(s.depth);
        let mut goes = false;
        if let Some(m) = s.north.and_then(|n| n.meet(x, y, self.px)) {
            // Under it there may be more steps, which go on up to its own.
            if m.open || m.below && (s.foot || m.ends) {
                return Texel::default();
            }
            depth = deep(s.face, s.depth, true);
            up = m.up * depth * p;
            goes = m.below;
        }
        let top = depth * p;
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
                let block =
                    (s.foot && up < wide + 1.0) || (s.top && !goes && top - up < wide + 1.0);
                let seam = (s.foot && (up - wide - 1.0).abs() < 0.5)
                    || (s.top && !goes && (top - up - wide - 1.0).abs() < 0.5);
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
                    up / depth,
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
                    up / depth,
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
                    (i + 0.5) * every / depth,
                    m,
                )
            }
        }
    }
}
