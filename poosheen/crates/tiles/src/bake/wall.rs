//! Walls that rise, outsides that sink into the dark, and undersides.

use super::surface::seed;
use super::{FLAT, Frame, Stock, facing, line, offset, texel, triangle};
use crate::key::{
    Edge, GROUND_PERIOD, Hang, Key, Mask, Mitre, Over, Phase, REACH, ROCK_PERIOD, Rim, Skirt,
    WALL_PERIOD, WHOLE, Wall,
};
use crate::noise::{cells, hash, noise, unit, wave};
use crate::north::deep;
use crate::paint::{Ink, MIDDLE, Mark, Spot, look, look_with};
use art::{Bitmap, Cover, Texel};
use content::{Dress, Layer};
use core::f32::consts::{FRAC_1_SQRT_2, SQRT_2};
use core_::{Dir8, Point, Tri};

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

/// How far a pixel is, in tiles, from where the rock between rooms falls away: 1 where that is not near. `open` is as in
/// [`Key::Cap`].
pub(super) fn falls(open: &[Mask; 9], x: i32, y: i32, px: i32) -> f32 {
    let p = px as f32;
    let mut near = 1.0_f32;
    for (i, &mask) in open.iter().enumerate() {
        // From the middle of that tile.
        let east = (x as f32 + 0.5) / p + 0.5 - (i % 3) as f32;
        let south = (y as f32 + 0.5) / p + 0.5 - (i / 3) as f32;
        for t in Tri::ALL {
            if mask & (1 << t as u8) == 0 {
                continue;
            }
            let (dx, dy) = t.side().delta();
            let out = east * dx as f32 + south * dy as f32;
            let aside = (east * dy as f32 - south * dx as f32).abs();
            let far = (out - 0.5)
                .max(aside - 0.5)
                .max((aside - out) * FRAC_1_SQRT_2);
            near = near.min(far);
        }
    }
    near.max(0.0)
}

/// Share of its reach at which what goes down is gone.
const GONE: f32 = 0.92;
/// The reach of walls that go down for just one tile.
const ONE: f32 = 1.0 / GONE;

/// How thick the floors of rooms are, in tiles.
pub(super) const SLAB: f32 = 0.17;

/// Where a slanting wall is drawn for the water before it. What the water shows is a wall that runs the other way,
/// hanging upside down, so just that wall is baked upright from the same body of rock, and turned over whole. Its
/// rows count southward from the line about which all that is on the map is turned over, so walls that meet still do. Nothing of the wall's own picture goes into it.
pub(super) struct Turned {
    /// The row below the wall's lowest one on its own tile, at the first column, and by how much that grows with each.
    pub toe: i32,
    climb: i32,
    /// Pixels it stands above the foot of the wall under it.
    more: i32,
}

impl Turned {
    /// By the way a wall looks, and a column with the row below the lowest one there.
    const fn new(face: Dir8, [x, toe]: [i32; 2], more: i32) -> Self {
        let climb = -face.delta().0;
        Self {
            toe: toe - climb * x,
            climb,
            more,
        }
    }

    /// The row of the upright wall that is seen at a row of the water, and the other way round.
    const fn row(seen: i32) -> i32 {
        -1 - seen
    }

    /// Pixels above its toe.
    pub const fn up(&self, x: i32, y: i32) -> i32 {
        -self.toe - self.climb * x - 2 * self.more - y
    }

    /// The place on the wall's own tile that has the same column and height, in pixels.
    pub fn home(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let toe = self.toe as f32 + self.climb as f32 * (x - 0.5);
        [x, 2.0 * toe + 2.0 * self.more as f32 + y]
    }
}

impl Stock {
    /// The stones of a wall at a place on the map, in pixels. They are drawn upright and at one size whichever way
    /// the wall runs, as one surface across all corners: one seen at a flat angle shows less of it, never a pressed
    /// picture. Courses on a slanting wall are not from here, see [`Self::course`].
    pub(super) fn stones(&self, material: u16, x: f32, y: f32) -> Ink {
        self.stones_with(material, x, y, |_, _| None)
    }

    fn stones_with(
        &self,
        material: u16,
        x: f32,
        y: f32,
        own: impl Fn(&Layer, u32) -> Option<Mark>,
    ) -> Ink {
        let p = self.px as f32;
        look_with(
            self.wall_look(material),
            self.material(material),
            &Spot {
                u: x / p,
                v: y / p,
                px: [p, p],
                period: [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)],
                time: 0.0,
                dice: None,
            },
            seed(material) ^ 0xa11,
            own,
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

    /// The texture of a wall, with its relief turned the way the wall looks. `up` are the pixels above the foot of all its
    /// tiers, and `under` is for what water shows. Only courses that run aslant ask for these.
    pub(super) fn masonry(
        &self,
        material: u16,
        face: Dir8,
        [along, across]: [f32; 2],
        up: f32,
        under: bool,
    ) -> Ink {
        let [x, y] = self.on_stones(material, face, along, across);
        let aslant = face.diagonal() && self.coursed(material);
        let mut ink = self.stones_with(material, x, y, |layer, seed| {
            let at = [along, up].map(|v| v.floor() as i32);
            aslant
                .then(|| self.course(layer.pattern, face, at, under, seed))
                .flatten()
        });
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

    /// A wall as water at its foot shows it, each pixel as far under the line where the wall stands as it is above.
    /// Cliffs lean back as much as the viewer looks down on them, so they count as upright.
    ///
    /// One that looks at the viewer is its own picture upside down. That of one that runs aslant would be sheared, so it
    /// is drawn anew: rock where [`Turned`] has it, and courses of stones baked as the water sees them.
    pub(super) fn wall_mirrored(&self, w: &Wall) -> Bitmap {
        let p = self.px;
        // One that stands on another counts its heights from the foot of that.
        let goes = i32::from(w.foot != Rim::Ends);
        let more = goes * i32::from(w.depth) * p;
        // The rows under those of the lowest tier in which the water has this one, so that the stones go on.
        let lower = 2 * i32::from(w.depth) * (i32::from(w.lies) - goes);
        let period = i32::from(ROCK_PERIOD[1]);
        // Far enough on that no row is less than 0.
        let south = (2 * period - (i32::from(w.drift) + lower).rem_euclid(period)) * p;
        let slants = w.face.diagonal();
        let own = (!slants).then(|| self.picture(&Key::Wall(*w), 0.0, &mut None));
        let rock = (slants && !self.coursed(w.material)).then(|| self.rock_turned(w, south));
        // No water shows more of anything than this.
        let most = (4 * p).min(255);
        let mut out = Bitmap::new(p as u16, (3 * most) as u16, Point::new(0, 0));
        for (x, y) in (0..p * p).map(|i| (i % p, i / p)) {
            let there = w.mask == WHOLE || w.mask & (1 << triangle(x, y, p) as u8) != 0;
            // What shows of a cliff behind it that looks away stands elsewhere.
            if !there || w.north.is_some_and(|n| n.meet(x, y, p).is_some()) {
                continue;
            }
            // The row below the lowest one of the wall here.
            let toe = (y as f32 + 0.5 + self.wall_place(w, x, y)[1]).floor() as i32;
            let up = toe + more - y;
            if !(1..=most).contains(&up) {
                continue;
            }
            let row = toe + more + up - 1;
            let turned = Turned::new(w.face, [x, toe], more);
            let t = match (&own, &rock) {
                (Some(own), _) => own.get(x, y).copied().unwrap_or_default(),
                (_, Some(rock)) => rock(&turned, x, Turned::row(row)),
                _ => self.wall_at(w, x, y, Some(south + Turned::row(row))),
            };
            if t.cover != Cover::None
                && let Some(there) = out.get_mut(x, row)
            {
                *there = Texel {
                    height: up as u8,
                    ..t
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
        self.wall_at(w, x, y, None)
    }

    /// A pixel of a wall. `turned` is the row of its stones there when it is drawn as [`Turned`] has it.
    fn wall_at(&self, w: &Wall, x: i32, y: i32, turned: Option<i32>) -> Texel {
        let p = self.px as f32;
        let met = w.north.and_then(|n| n.meet(x, y, self.px));
        if met.is_some_and(|m| m.open) {
            return Texel::default();
        }
        let [along, mut up] = self.wall_place(w, x, y);
        let across = turned.map_or_else(
            || self.across(w.face, w.drift, x, y),
            |row| row as f32 + 0.5,
        );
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
        // Where the map has it, for a foot that has moved cuts its courses off and does not press them.
        let below = met.is_some_and(|m| m.below);
        let tiers = i32::from(w.row) + i32::from(w.depth) * (i32::from(w.lies) - i32::from(below));
        let high = up_wall(w.face, x, y, self.px) + (tiers * self.px) as f32;
        let at = [along, across];
        let mut ink = self.masonry(w.material, w.face, at, high, turned.is_some());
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
            let down = from_top - lip + head;
            self.dressed(d, w.face, along, foot, down, turned.is_some())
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
    ///
    /// All of it is upright. Along a wall that runs aslant a pixel is 1.4 pixels of the wall, so there are fewer of them
    /// to a post and more posts to a tile of the map, and none is drawn out.
    /// Where the wall is `turned` its floor climbs the other way.
    fn dressed(
        &self,
        d: &Dress,
        face: Dir8,
        along: f32,
        up: f32,
        down: f32,
        turned: bool,
    ) -> Option<Ink> {
        let p = self.px as f32;
        // Walls come round after so many tiles, and all that hangs on a place must with them.
        let round = f32::from(WALL_PERIOD);
        let along = along.rem_euclid(round * p);
        let slant = if face.diagonal() { SQRT_2 } else { 1.0 };
        // Of things that stand so many tiles apart: how far it is from one to the next, which this is, and how far from
        // where that begins, in whole pixels.
        let nth = |every: f32, along: f32| {
            let each = round * p / cells(round * slant, every) as f32;
            let mut i = (along / each).floor();
            if along < (i * each).round() {
                i -= 1.0;
            } else if along >= ((i + 1.0) * each).round() {
                i += 1.0;
            }
            (each, i, along - (i * each).round())
        };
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
            let own = hash(
                (along * slant / 4.0).floor() as i32,
                across as i32,
                u32::from(ramp),
            );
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
            let thick = wide(thick / slant).max(2.0);
            // Its shadow, or its flank where that is seen, which on a wall that looks east of south is the other one.
            let before = f32::from(u8::from(face == Dir8::SE));
            let (_, _, at) = nth(f32::from(every), along + (thick / 2.0).floor() + before);
            let at = at - before;
            if (0.0..thick).contains(&at) {
                return board(thick - at - 0.5, thick, up);
            }
            if at < 0.0 || before == 0.0 && at < thick + 1.0 {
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
                let (_, i, at) = nth(0.25, along);
                let own = unit(hash(i as i32, 7, u32::from(ramp.index)), 1);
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
            let (each, i, _) = nth(0.25, along);
            // Whole ones, upright on the picture, each as high over the floor as the next. Along a slant the floor rises or
            // falls by a row with each column.
            let climb = if slant > 1.0 {
                let climb = face.delta().0 as f32;
                if turned { -climb } else { climb }
            } else {
                0.0
            };
            let on = |i: f32| {
                let x = along - ((i * each).round() + (each / 2.0).floor());
                x.abs() + (up - at * p + climb * x).abs() < p * 0.1
            };
            if on(i) || slant > 1.0 && (on(i - 1.0) || on(i + 1.0)) {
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
    pub fn cap_texel(
        &self,
        material: u16,
        phase: Phase,
        open: &[Mask; 9],
        x: i32,
        y: i32,
    ) -> Texel {
        let p = self.px as f32;
        let (ox, oy) = offset(phase, self.px);
        let m = self.material(material);
        let spot = Spot {
            u: ((ox + x) as f32 + 0.5) / p,
            v: ((oy + y) as f32 + 0.5) / p,
            px: [p, p],
            period: [f32::from(GROUND_PERIOD); 2],
            time: 0.0,
            dice: None,
        };
        let mut ink = look(self.wall_look(material), m, &spot, seed(material) ^ 0xa11);
        let far = falls(open, x, y, self.px);
        ink.step = self.cap_step(material, ink.step, 0, [spot.u, spot.v], far);
        ink.lean = [0.0; 2];
        texel(&ink, &FLAT, 0.0, m)
    }

    /// The tone of the rock between rooms, `far` tiles from where it falls away. There it is as bright as what falls away,
    /// so that no line shows between them, and it darkens from there as that does.
    pub(super) fn cap_step(
        &self,
        material: u16,
        step: f32,
        stone: u32,
        place: [f32; 2],
        far: f32,
    ) -> f32 {
        let deep = (far + self.frays(material, stone, place, far)) / ONE;
        (step - (deep * 5.0).floor()).max((step * 0.4).floor())
    }

    /// Tiles that natural rock is darker than at its depth, by the place on the map and by the stone, so that it does not
    /// darken along lines. By the place nothing at the edge itself, or the edge would show as a line, and by the stone
    /// nothing at the end, which has no jump at a corner.
    fn frays(&self, material: u16, stone: u32, place: [f32; 2], far: f32) -> f32 {
        if !self.natural(material) {
            return 0.0;
        }
        let period = [f32::from(GROUND_PERIOD); 2];
        let n = |size: f32, k: u32| {
            noise(place[0], place[1], size, period, seed(material) ^ k) * 2.0 - 1.0
        };
        let wobble = (n(0.34, 5) * 0.8 + n(0.14, 6) * 0.2).abs();
        0.24 * wobble * (far / 0.3).min(1.0) + 0.2 * unit(stone, 6) * (1.0 - far).max(0.0)
    }

    /// Darkens course by course. `None` once it is lost in the dark.
    fn sink(
        &self,
        material: u16,
        mut ink: Ink,
        below: f32,
        frays: f32,
        reach: f32,
        frame: &Frame,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let deep = (below / p + frays) / reach;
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
        rock: Option<(Ink, Frame, u32)>,
    ) -> Texel {
        let p = self.px as f32;
        let frame = facing(s.face);
        let sideways = matches!(s.face, Dir8::E | Dir8::W);
        let [along, across, below] = self.skirt_place(s, x, y);
        let (ink, frame, stone) = rock.unwrap_or_else(|| {
            // Its courses go on below those of a wall that stands on the edge.
            let up = if s.face.diagonal() {
                -2.0 * below
            } else {
                -below
            };
            let at = [along, across];
            (self.masonry(s.material, s.face, at, up, false), frame, 0)
        });
        let place = if sideways {
            [across / p, along / p]
        } else {
            [along / p, across / p]
        };
        let frays = self.frays(s.material, stone, place, below / p);
        self.sink(s.material, ink, below, frays, ONE, &frame)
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
        // Its other half may hang from far above, see [`Hang::under`].
        let own = h
            .own(2 * x >= self.px)
            .filter(|o| i32::from(o.down) <= REACH);
        let Some(o) = own else {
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
        let at = [along, y as f32 + 0.5];
        let mut ink = self.masonry(material, face, at, -below, false);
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
        let at = [along, y as f32 + 0.5];
        let mut ink = self.masonry(o.material, face, at, -below, false);
        let lip = (p * 0.1).round();
        if below < lip {
            ink.ramp = self.wall_ramp(o.material);
            ink.step = MIDDLE + 2.0;
        } else if below < lip + 1.0 {
            ink.step = 0.0;
        }
        self.sink(o.material, ink, below, 0.0, ONE, &frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tileset;
    use content::Content;
    use std::sync::Arc;

    /// A wall that water shows keeps each pixel's height and place on its tile.
    #[test]
    fn a_turned_wall_is_as_high() {
        for (face, more) in [(Dir8::SE, 0), (Dir8::SW, 0), (Dir8::SE, 64), (Dir8::SW, 64)] {
            let first = Turned::new(face, [0, 40], more);
            for x in 0..32 {
                let toe = 40 - face.delta().0 * x;
                let t = Turned::new(face, [x, toe], more);
                assert_eq!(t.toe, first.toe);
                for up in 1..=64 {
                    let row = Turned::row(toe + more + up + more - 1);
                    assert_eq!(t.up(x, row), up);
                    let home = t.home([x as f32 + 0.5, row as f32 + 0.5]);
                    assert_eq!(home, [x as f32 + 0.5, (toe - up) as f32 + 0.5]);
                }
            }
        }
    }

    /// What is painted on a wall is whole and upright, not sheared where the wall runs aslant.
    #[test]
    fn painted_diamonds_are_as_wide_as_high() {
        let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let set = Tileset::new(&Arc::new(content), 32);
        let dresses = set.stock.materials.iter().filter_map(|m| m.dress);
        let mut met = 0;
        for d in dresses.filter(|d| d.painted.is_some()) {
            let (ramp, _) = d.painted.unwrap();
            let ways = Dir8::ALL.into_iter().flat_map(|f| [(f, false), (f, true)]);
            for (face, turned) in ways.filter(|(f, turned)| f.diagonal() || !turned) {
                let climb = if face.diagonal() { face.delta().0 } else { 0 };
                let climb = if turned { -climb } else { climb };
                let half = if face.diagonal() { 0.0 } else { 0.5 };
                // By column and by row up the picture.
                let mut on: Vec<(i32, i32)> = Vec::new();
                for x in 0..90 {
                    for up in 3..30 {
                        let (along, above) = (x as f32 + 0.5, up as f32 + half);
                        let ink = set.stock.dressed(&d, face, along, above, 100.0, turned);
                        if ink.is_some_and(|i| i.ramp == ramp.index) {
                            on.push((x, up + climb * x));
                        }
                    }
                }
                while let Some(first) = on.pop() {
                    let mut all = vec![first];
                    let mut next = 0;
                    while let Some(&(x, y)) = all.get(next) {
                        next += 1;
                        on.retain(|o| {
                            let near = (o.0 - x).abs() + (o.1 - y).abs() == 1;
                            if near {
                                all.push(*o);
                            }
                            !near
                        });
                    }
                    let size = |of: fn(&(i32, i32)) -> i32| {
                        let (lo, hi) = (all.iter().map(of).min(), all.iter().map(of).max());
                        hi.unwrap() - lo.unwrap() + 1
                    };
                    let (wide, high) = (size(|o| o.0), size(|o| o.1));
                    // Those at the ends of the piece are cut.
                    let cut = all.iter().any(|o| o.0 == 0 || o.0 == 89);
                    if !cut {
                        assert!(
                            (wide - high).abs() <= 1 && wide > 4,
                            "{face:?}: {wide} {high}"
                        );
                        met += 1;
                    }
                }
            }
        }
        assert!(met > 40, "{met}");
    }
}
