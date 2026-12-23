//! Walls of rock, baked from bodies in space: broken stones with flat sides stand in a grid that fills the land, and a
//! wall is what the game's camera sees of those at its face. Which way a wall runs only decides which stones show
//! and from where, so nothing is painted for a direction, and stones go on from tile to tile and round corners.

use super::{Frame, Stock, texel};
use crate::key::{GROUND_PERIOD, Hang, Rim, Skirt, WALL_PERIOD, Wall};
use crate::noise::{hash, noise, unit};
use crate::north;
use crate::paint::{Ink, MIDDLE};
use art::{Bitmap, Texel};
use content::Pattern;
use core::f32::consts::TAU;
use core_::Dir8;

type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn sized(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / l)
}

/// Toward the viewer: a row on the picture is how far south a thing is less how high it is.
const VIEW: V3 = [0.0, 1.0, 1.0];

/// The rock a wall is made of: east, south and up, in tiles.
pub struct Rock {
    /// Stones to a period of the map eastward and southward, and to a tier upward.
    many: [i32; 3],
    cell: V3,
    seed: u32,
    /// Tiles that all of it lies farther south. Whoever stands a tier higher sees the stones over those below, and
    /// one tier up on the picture is one tile south in space, so walls on one another go on without a seam.
    lies: f32,
}

/// What a ray meets.
#[derive(Clone, Copy)]
pub struct Hit {
    /// How far in front of the wall's own plane, along the ray.
    pub near: f32,
    pub facing: V3,
    pub up: f32,
    /// The stone, or 0 for the dark between them.
    pub stone: u32,
    /// How high the stone's middle is.
    pub sits: f32,
}

/// A stone's place among the others.
struct Stone {
    middle: V3,
    /// The same for all that stand over one another, as is `column`, the middle of their cell.
    pile: u32,
    column: [f32; 2],
}

impl Rock {
    pub fn new(wide: f32, tall: f32, seed: u32) -> Self {
        let periods = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD), 1.0];
        let size = [wide, wide, tall];
        let many: [i32; 3] =
            core::array::from_fn(|i| (periods[i] / size[i]).round().max(1.0) as i32);
        Self {
            many,
            cell: core::array::from_fn(|i| periods[i] / many[i] as f32),
            seed,
            lies: 0.0,
        }
    }

    /// The same rock as it is so many tiers up.
    pub fn lying(self, tiers: i32) -> Self {
        Self {
            lies: tiers.rem_euclid(i32::from(GROUND_PERIOD)) as f32,
            ..self
        }
    }

    /// The first stone on the way from the viewer to a spot on a wall that looks along `out`.
    pub fn look(&self, spot: V3, out: V3) -> Hit {
        self.look_among(spot, out, 0.1 * self.cell[0], |_| true)
    }

    /// The same where only some stones hold, and none whose middle is more than `beyond` outside.
    fn look_among(&self, spot: V3, out: V3, beyond: f32, holds: impl Fn(&Stone) -> bool) -> Hit {
        let spot = [spot[0], spot[1] + self.lies, spot[2]];
        let mut best = Hit {
            near: -0.3,
            facing: out,
            up: spot[2] - 0.3,
            stone: 0,
            sits: spot[2],
        };
        let c = self.cell;
        let round = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() * 0.62;
        let at: [i32; 3] = core::array::from_fn(|i| (spot[i] / c[i]).floor() as i32);
        let reach: [i32; 3] = [1, 1 + (0.4 / c[1]) as i32, 1 + (0.4 / c[2]) as i32];
        for k in at[2] - reach[2]..=at[2] + reach[2] {
            for j in at[1] - reach[1]..=at[1] + reach[1] {
                for i in at[0] - reach[0]..=at[0] + reach[0] {
                    let id = hash(
                        i.rem_euclid(self.many[0]) * 64 + j.rem_euclid(self.many[1]),
                        k.rem_euclid(self.many[2]),
                        self.seed,
                    );
                    let jog = |n: u32| 0.5 + 0.44 * (unit(id, n) - 0.5);
                    let middle = [
                        (i as f32 + jog(0)) * c[0],
                        (j as f32 + jog(1)) * c[1],
                        (k as f32 + jog(2)) * c[2],
                    ];
                    let from = sub(spot, middle);
                    // Only what is part of the wall: those outside have fallen off.
                    let depth = -dot(from, out);
                    if depth > beyond || depth < -round {
                        continue;
                    }
                    let along = dot(from, VIEW) * 0.5;
                    let off = [from[0], from[1] - along, from[2] - along];
                    if dot(off, off) > round * round {
                        continue;
                    }
                    if let Some((near, facing)) = self.strike(id, from)
                        && near > best.near
                        && holds(&Stone {
                            middle: [middle[0], middle[1] - self.lies, middle[2]],
                            pile: hash(
                                i.rem_euclid(self.many[0]),
                                j.rem_euclid(self.many[1]),
                                self.seed ^ 5,
                            ),
                            column: [(i as f32 + 0.5) * c[0], (j as f32 + 0.5) * c[1] - self.lies],
                        })
                    {
                        best = Hit {
                            near,
                            facing,
                            up: spot[2] + near,
                            stone: id | 1,
                            sits: middle[2],
                        };
                    }
                }
            }
        }
        best
    }

    /// Where a ray enters a stone: six rough sides, a top and a bottom, and two corners knocked off.
    fn strike(&self, id: u32, from: V3) -> Option<(f32, V3)> {
        let [w, _, h] = self.cell;
        let r = |n: u32| unit(hash(id as i32, n as i32, 0x51), 0);
        let (mut enter, mut leave) = (f32::MAX, f32::MIN);
        let mut facing = [0.0, 0.0, 1.0];
        let mut cut = |n: V3, off: f32| {
            let way = dot(n, VIEW);
            let room = off - dot(n, from);
            if way > 1e-4 {
                let t = room / way;
                if t < enter {
                    (enter, facing) = (t, n);
                }
            } else if way < -1e-4 {
                leave = leave.max(room / way);
            } else if room < 0.0 {
                leave = f32::MAX;
            }
        };
        let turn = r(0) * TAU;
        for side in 0..6 {
            let a = turn + (side as f32 + 0.7 * (r(1 + side) - 0.5)) * TAU / 6.0;
            let n = sized([libm::cosf(a), libm::sinf(a), 0.05 + 0.3 * r(8 + side)]);
            cut(n, w * (0.46 + 0.16 * r(15 + side)));
        }
        let lean = |k: u32| (r(k) - 0.5) * 0.7;
        cut(sized([lean(22), lean(23), 1.0]), h * (0.42 + 0.2 * r(24)));
        cut([0.0, 0.0, -1.0], h * 0.7);
        for k in 0..2 {
            let a = r(25 + k) * TAU;
            let n = sized([libm::cosf(a), libm::sinf(a), 0.8]);
            let far = (w * w * n[0].hypot(n[1]).powi(2) + h * h * n[2] * n[2]).sqrt();
            cut(n, far * (0.36 + 0.14 * r(28 + k)));
        }
        (enter > leave).then_some((enter, facing))
    }
}

/// The wall at a pixel.
struct Standing {
    way: [i32; 2],
    /// Tiles from its foot to its top.
    deep: f32,
    material: u16,
    tier: i8,
    /// In tiers.
    up: f32,
    open: bool,
    ends: bool,
    /// Of what ground covers of others, how much it does here.
    covered: f32,
    /// As in [`north::Met`].
    ledge: f32,
}

/// The pixels around one that say how it is shaded.
const NEAR: [(i32, i32); 9] = [
    (0, 0),
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (0, -3),
    (-3, 0),
    (3, 0),
    (0, 2),
];

/// What is seen on a tile and a little around it.
struct Seen {
    hits: Vec<Hit>,
    wide: i32,
}

impl Seen {
    const ROUND: i32 = 3;

    fn new(rock: &Rock, px: i32, out: V3, spot: impl Fn(i32, i32) -> V3) -> Self {
        Self::with(px, |x, y| rock.look(spot(x, y), out))
    }

    fn with(px: i32, look: impl Fn(i32, i32) -> Hit) -> Self {
        let wide = px + 2 * Self::ROUND;
        let hits = (0..wide * wide)
            .map(|i| look(i % wide - Self::ROUND, i / wide - Self::ROUND))
            .collect();
        Self { hits, wide }
    }

    fn at(&self, x: i32, y: i32) -> Hit {
        self.hits[((y + Self::ROUND) * self.wide + x + Self::ROUND) as usize]
    }
}

impl Stock {
    pub fn rock_of(&self, material: u16) -> Rock {
        let (w, h) = self
            .wall_look(material)
            .layers
            .iter()
            .find_map(|l| match l.pattern {
                Pattern::Crags { w, h } => Some((w * 1.15, h * 1.1)),
                Pattern::Strata { size, .. } => Some((0.95, size * 1.3)),
                _ => None,
            })
            .unwrap_or((0.6, 0.6));
        Rock::new(w, h, super::surface::seed(material) ^ 0x30c)
    }

    /// A tile of a wall of rock.
    pub fn rock_wall(&self, w: &Wall) -> Bitmap {
        let px = self.px;
        let p = px as f32;
        let (east, south) = if matches!(w.face, Dir8::E | Dir8::W) {
            (i32::from(w.drift) * px, i32::from(w.phase) * px)
        } else {
            (i32::from(w.phase) * px, i32::from(w.drift) * px)
        };
        // What stands on another wall goes on into it.
        let goes = f32::from(u8::from(w.foot != Rim::Ends));
        let seen = Seen::with(px, |x, y| {
            let s = self.standing(w, x, y);
            let spot = [
                ((east + x) as f32 + 0.5) / p,
                ((south + y) as f32 + 0.5) / p + s.up,
                s.up,
            ];
            let [dx, dy] = s.way;
            let out = sized([dx as f32, dy as f32, s.deep - dy as f32]);
            let rock = self
                .rock_of(s.material)
                .lying(i32::from(w.lies) + i32::from(s.tier));
            if !s.ends {
                return rock.look(spot, out);
            }
            let hit = rock.look_among(spot, out, 0.1 * rock.cell[0], |k| {
                self.crowns(s.material, k, 1.0)
            });
            if hit.stone == 0 {
                rock.look(spot, out)
            } else {
                hit
            }
        });
        self.tile(w.mask, |x, y| {
            let s = self.standing(w, x, y);
            if s.open {
                return Texel::default();
            }
            let at = [(east + x) as f32 / p, (south + y) as f32 / p];
            let (mut ink, frame, up) =
                self.rock_ink(s.material, at, |ox, oy| seen.at(x + ox, y + oy));
            let slant = ((s.way[0].abs() + s.way[1].abs()) as f32).sqrt();
            // What grows above hangs over the edge and keeps the light off the stones under it.
            let under = (1.0 - s.up) * s.deep * p;
            let lip = self.lip(s.material, s.material, at) * s.covered;
            // Along a ledge that only just opens no band covers the edge.
            if s.ledge > 0.0 && s.ends && under / slant < lip {
                return Texel::default();
            }
            if s.ends && under / slant < lip + 0.1 * p {
                ink.step = (ink.step - 2.0).max(0.0);
            }
            // Where the ground may climb over the foot, the rock does not stand in its way.
            let foot = s.up * s.deep * p / slant;
            let stands = s.tier == 0 && w.foot == Rim::Ends;
            let up = if stands && foot < (self.climbs(s.material, at) * s.covered + 0.1) * p + 1.0 {
                0.0
            } else {
                // Stones reach over the line between two tiers, but not out of the top.
                let most = if s.ends { 1.0 } else { 1.5 };
                (up.min(most) + f32::from(s.tier) + goes).max(0.0)
            };
            texel(&ink, &frame, up * p, self.material(s.material))
        })
    }

    /// Which wall a pixel shows, and how high on it that is. Beyond the tile it goes on as it does at its side.
    fn standing(&self, w: &Wall, x: i32, y: i32) -> Standing {
        let px = self.px;
        let (cx, cy) = (x.clamp(0, px - 1), y.clamp(0, px - 1));
        let met = w.north.and_then(|n| n.meet(cx, cy, px));
        let (face, material) = met.map_or((w.face, w.material), |m| (m.face, m.material));
        let north = north::looks_north(face);
        let depth = if face == w.face { w.depth } else { 1 };
        let deep = north::deep(face, depth, w.north.is_some());
        let up = met.map_or_else(
            || self.wall_place(w, cx, cy)[1] / px as f32 / f32::from(w.depth),
            |m| m.up,
        );
        let (dx, dy) = face.delta();
        // Rock of another sort on top reaches down into this in tongues, so that no line runs between them.
        let material = match w.top {
            Rim::Goes(over)
                if met.is_none_or(|m| m.tier == 0) && over != material && !self.coursed(over) =>
            {
                let along = if dy == 0 { y } else { x };
                let along = (i32::from(w.phase) * px + along) as f32 / px as f32;
                let period = [f32::from(WALL_PERIOD), 1.0];
                let n = 0.6 * noise(along, 0.5, 0.45, period, 0x70e)
                    + 0.4 * noise(along, 0.5, 0.14, period, 0x70f);
                if up > 1.0 - 0.7 * (n - 0.15).max(0.0) {
                    over
                } else {
                    material
                }
            }
            _ => material,
        };
        Standing {
            way: [dx, dy],
            deep,
            material,
            tier: met.map_or(0, |m| m.tier),
            up: up - (dx * (x - cx) + dy * (y - cy)) as f32 / px as f32 / deep,
            open: met.is_some_and(|m| m.open),
            covered: match met {
                Some(m) if north && m.ledge > 0.0 => north::COVERED * m.ledge,
                Some(_) if north => north::COVERED,
                _ => 1.0,
            },
            ledge: met.map_or(0.0, |m| m.ledge),
            ends: match met {
                Some(m) if north => m.ends,
                _ => w.top == Rim::Ends,
            },
        }
    }

    /// The outside of a room: the same rock, sinking into the dark.
    pub fn rock_skirt(&self, s: &Skirt) -> Bitmap {
        let px = self.px;
        let p = px as f32;
        let rock = self.rock_of(s.material);
        let (dx, dy) = s.face.delta();
        let out = sized([dx as f32, dy as f32, 1.0 - dy as f32]);
        let (east, south) = if matches!(s.face, Dir8::E | Dir8::W) {
            (i32::from(s.drift) * px, i32::from(s.phase) * px)
        } else {
            (i32::from(s.phase) * px, i32::from(s.drift) * px)
        };
        let twice = if s.face.diagonal() { 2.0 } else { 1.0 };
        let spot = |x: i32, y: i32| {
            let (cx, cy) = (x.clamp(0, px - 1), y.clamp(0, px - 1));
            let below =
                self.skirt_place(s, cx, cy)[2] * twice + (dx * (x - cx) + dy * (y - cy)) as f32;
            let z = -below / p;
            [
                ((east + x) as f32 + 0.5) / p,
                ((south + y) as f32 + 0.5) / p + z,
                z,
            ]
        };
        let seen = Seen::new(&rock, px, out, spot);
        self.tile(s.mask, |x, y| {
            let at = [(east + x) as f32 / p, (south + y) as f32 / p];
            let (ink, frame, _) = self.rock_ink(s.material, at, |ox, oy| seen.at(x + ox, y + oy));
            self.skirt_texel(s, x, y, Some((ink, frame)))
        })
    }

    /// A pixel of ground `far` tiles before a wall's foot, where a stone of the wall lies over it.
    pub fn rock_foot(
        &self,
        rock: &Rock,
        material: u16,
        deep: f32,
        [dx, dy]: [i32; 2],
        at: [f32; 2],
        far: f32,
        keeps: impl Fn(f32, f32) -> bool,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let out = sized([dx as f32, dy as f32, deep - dy as f32]);
        let hits: [Hit; NEAR.len()] = core::array::from_fn(|i| {
            let (ox, oy) = NEAR[i];
            let z = -(far + (dx * ox + dy * oy) as f32 / p) / deep;
            let (x, y) = (at[0] + ox as f32 / p, at[1] + oy as f32 / p);
            // Those whose middle is in the ground would show no more than a tip.
            rock.look_among([x, y + z, z], out, 0.1 * rock.cell[0], |s| {
                s.middle[2] > 0.12 && keeps(s.middle[0], s.middle[1])
                    // Where the ground climbs, those behind it are covered.
                    && self.climbs(material, s.column) <= 0.03
            })
        });
        let near = |x: i32, y: i32| {
            let i = NEAR.iter().position(|n| *n == (x, y));
            hits[i.expect("one of those looked at")]
        };
        let stands = |h: Hit| h.stone != 0 && h.up > 0.0;
        let m = self.material(material);
        if stands(hits[0]) {
            let (mut ink, frame, up) = self.rock_ink(material, at, near);
            // No line where it goes on into the wall.
            let ends = |(x, y): (i32, i32)| {
                !stands(near(x, y)) && far + (dx * x + dy * y) as f32 / p > 0.0
            };
            if [(0, 1), (1, 0), (-1, 0)].into_iter().any(ends) {
                ink.step = 0.0;
            }
            return Some(texel(&ink, &frame, up.min(1.0) * p, m));
        }
        if let Some(t) = self.scree(material, [dx, dy], at, far, keeps) {
            return Some(t);
        }
        // Where the ground meets the stone it is as dark as a line.
        (stands(near(0, -1)) || far * p < 1.0 && self.climbs(material, at) * p < 1.0)
            .then(|| super::line(self.wall_ramp(material), &super::FLAT))
    }

    /// How the top of rock breaks by the place on the map: where it is above 0 the ground hangs over it, below 0 stones
    /// stand out of the ground. Up to 1 either way.
    fn broken(&self, material: u16, at: [f32; 2]) -> f32 {
        let own = super::surface::seed(material) ^ 0xb40;
        let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
        let n = 0.55 * noise(at[0], at[1], 0.8, period, own)
            + 0.45 * noise(at[0], at[1], 0.3, period, own ^ 3);
        ((n - 0.5) * 3.6).clamp(-1.0, 1.0)
    }

    /// How far ground hangs over the top of rock here, in pixels.
    pub(super) fn lip(&self, over: u16, rock: u16, at: [f32; 2]) -> f32 {
        let p = self.px as f32;
        let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
        let far = self.broken(rock, at).max(0.0) * 0.4;
        let fine = noise(at[0], at[1], 0.12, period, 0x91) * 0.1;
        let blades = if self.material(over).ragged > 0.0 {
            let b = unit(hash((at[0] * p / 2.0).floor() as i32, 3, 0x77), 1);
            0.09 * b * b
        } else {
            0.0
        };
        ((far + fine + blades) * p).min(0.45 * p)
    }

    /// How far the ground before rock climbs over its foot here, in pixels.
    pub(super) fn creep(&self, over: u16, rock: u16, at: [f32; 2]) -> f32 {
        let p = self.px as f32;
        let blade = unit(hash((at[0] * p / 2.0).floor() as i32, 5, 0x79), 1);
        // Where stones stand before the foot there is no grass between them and the rest.
        let tufts = if self.material(over).ragged > 0.0 && self.climbs(rock, at) > 0.03 {
            0.1 * blade * blade
        } else {
            0.0
        };
        (self.climbs(rock, at) + tufts) * p
    }

    /// The same without its tufts, in tiles.
    fn climbs(&self, rock: u16, at: [f32; 2]) -> f32 {
        let own = super::surface::seed(rock) ^ 0xf0a;
        let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
        let n = 0.6 * noise(at[0], at[1], 0.7, period, own)
            + 0.4 * noise(at[0], at[1], 0.25, period, own ^ 3);
        (n - 0.45).max(0.0) * 0.9
    }

    /// Whether a stone is part of a wall that ends at height `top`: a second row stands on it where the top is broken.
    fn crowns(&self, material: u16, s: &Stone, top: f32) -> bool {
        let over = s.middle[2] - top;
        over <= 0.0
            || (over < 0.4 && unit(s.pile, 43) < 0.75 && self.broken(material, s.column) < -0.15)
    }

    /// A pixel of ground `far` tiles behind the top of a wall that looks along `dx, dy`, where a stone stands out of it.
    pub fn rock_brow(
        &self,
        rock: &Rock,
        material: u16,
        deep: f32,
        [dx, dy]: [i32; 2],
        at: [f32; 2],
        far: f32,
        keeps: impl Fn(f32, f32) -> bool,
    ) -> Option<Texel> {
        let p = self.px as f32;
        // What hangs into the void looks straight out, and its land lies at 0.
        let hangs = deep == 0.0;
        let top = if hangs { 0.0 } else { 1.0 };
        let steep = if hangs { 0.0 } else { deep - dy as f32 };
        let out = sized([dx as f32, dy as f32, steep]);
        let slant = ((dx * dx + dy * dy) as f32).sqrt();
        let look = |ox: i32, oy: i32| {
            let spot = [at[0] + ox as f32 / p, at[1] + oy as f32 / p + top, top];
            rock.look_among(spot, out, 0.1 * rock.cell[0], |s| {
                // On the ground here, as the picture has it.
                let [x, y] = [s.middle[0], s.middle[1] - top];
                let inland = far - (dx as f32 * (x - at[0]) + dy as f32 * (y - at[1]));
                // Farther in, those deep in the ground would show no more than a splinter.
                (inland < 0.04 * slant
                    || inland < 0.26 * slant && s.middle[2] > top - 0.2 * rock.cell[2])
                    && self.crowns(material, s, top)
                    && self.broken(material, s.column) < 0.15
                    && keeps(x, y)
            })
        };
        let hits = NEAR.map(|(x, y)| look(x, y));
        let near = |x: i32, y: i32| {
            let i = NEAR.iter().position(|n| *n == (x, y));
            hits[i.expect("one of those looked at")]
        };
        let stands = |h: Hit| h.stone != 0 && h.up > top + 0.5 / p;
        // Of one that lies in the wall, under what hangs over the edge, only a line along the edge would be left.
        // So all its pixels there ask one and the same line, some pixels in.
        let slants = dx != 0 && dy != 0;
        let into = (if slants { 8.0 } else { 6.5 } - far * p).round() as i32;
        let (east, south) = if slants {
            ((into + 1) / 2, into / 2)
        } else {
            (into, into)
        };
        if into > 0 && stands(hits[0]) && !stands(look(-dx * east, -dy * south)) {
            return None;
        }
        // At least six pixels wide, wherever in it one is.
        let row = [-5_i32, -3, -1, 1, 3, 5]
            .map(|x| stands(hits[0]) && stands(if x.abs() == 5 { look(x, 0) } else { near(x, 0) }));
        let wide = row.windows(3).any(|w| w.iter().all(|s| *s));
        let splinter = !wide || !stands(near(0, -1)) && !stands(near(0, 1));
        if stands(hits[0]) && !splinter {
            let (mut ink, frame, up) = self.rock_ink(material, at, near);
            if [(0, -1), (1, 0), (-1, 0)]
                .iter()
                .any(|(x, y)| !stands(near(*x, *y)))
            {
                ink.step = 0.0;
            }
            return Some(texel(
                &ink,
                &frame,
                (up - top).clamp(0.0, 1.0) * p,
                self.material(material),
            ));
        }
        None
    }

    /// Broken pieces that lie before a wall's foot: in heaps here and there, the larger the nearer.
    fn scree(
        &self,
        material: u16,
        [dx, dy]: [i32; 2],
        at: [f32; 2],
        far: f32,
        keeps: impl Fn(f32, f32) -> bool,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let own = super::surface::seed(material);
        let rock = Rock::new(0.3, 0.32, own ^ 0x5c4);
        let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
        let slant = ((dx * dx + dy * dy) as f32).sqrt();
        let hits: [Hit; NEAR.len()] = core::array::from_fn(|i| {
            let (ox, oy) = NEAR[i];
            let spot = [at[0] + ox as f32 / p, at[1] + oy as f32 / p, 0.0];
            rock.look_among(spot, [0.0, 0.0, 1.0], rock.cell[2], |s| {
                let [x, y] = s.column;
                let off = far + (dx as f32 * (x - at[0]) + dy as f32 * (y - at[1]));
                let heap = noise(x, y, 0.8, period, own ^ 71);
                (0.0..rock.cell[2]).contains(&s.middle[2])
                    && off > -0.1
                    && keeps(x, y)
                    && self.climbs(material, s.column) <= 0.05
                    && off < 0.34 * slant
                    // Of a wall that looks away from the viewer little else is seen of the foot.
                    && unit(s.pile, 41)
                        < (heap - 0.3) * 2.2 - off / slant * 1.2 + if dy < 0 { 0.35 } else { 0.0 }
            })
        });
        let near = |x: i32, y: i32| {
            let i = NEAR.iter().position(|n| *n == (x, y));
            hits[i.expect("one of those looked at")]
        };
        let lies = |h: Hit| h.stone != 0 && h.up > 0.0;
        if lies(hits[0]) {
            let (mut ink, frame, up) = self.rock_ink(material, at, near);
            if !lies(near(0, 1)) || !lies(near(1, 0)) || !lies(near(-1, 0)) {
                ink.step = 0.0;
            }
            return Some(texel(
                &ink,
                &frame,
                up.min(0.3) * p,
                self.material(material),
            ));
        }
        lies(near(0, -1)).then(|| super::line(self.wall_ramp(material), &super::FLAT))
    }

    /// What hangs below a floating edge: under a laid floor its rock sinks into the dark; under land in the sky stones
    /// hold on to one another, fewer the farther down, and end in the air.
    pub fn rock_hang(&self, h: &Hang) -> Bitmap {
        let px = self.px;
        let p = px as f32;
        let (east, south) = (i32::from(h.phase) * px, i32::from(h.drift) * px);
        let sides = [(h.left, false), (h.right, true)].map(|(o, right)| {
            let o = o.filter(|o| !o.pours && !self.coursed(o.material))?;
            let rock = self.rock_of(o.material);
            let (_, face) = self.hang_place(&o, 0, 0);
            let out = sized([face.delta().0 as f32, 1.0, 0.0]);
            let own = super::surface::seed(o.material);
            let floats = !o.laid;
            let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
            // Where the land ends, no stone reaches past it.
            let half = f32::from(h.phase) + if right { 0.5 } else { 0.0 };
            let reach = 0.42 * rock.cell[0];
            let west = if o.goes.0 < 2 {
                half - 0.5 * f32::from(o.goes.0) + reach
            } else {
                f32::MIN
            };
            let east_end = if o.goes.1 < 2 {
                half + 0.5 + 0.5 * f32::from(o.goes.1) - reach
            } else {
                f32::MAX
            };
            let hits = Seen::with(px, |x, y| {
                let z = -self.hang_place(&o, x, y).0 / p;
                let at = [
                    ((east + x) as f32 + 0.5) / p,
                    ((south + y) as f32 + 0.5) / p,
                ];
                rock.look_among([at[0], at[1] + z, z], out, 0.1 * rock.cell[0], |s| {
                    if !floats {
                        return true;
                    }
                    // Whole piles end at one depth, so what hangs always hangs on something.
                    let [x, y] = s.column;
                    let long = noise(x, y, 0.9, period, own ^ 22);
                    (west..=east_end).contains(&x)
                        && -s.middle[2] < 0.55 + 1.6 * long * long + 0.5 * unit(s.pile, 40)
                })
            });
            Some((o, hits, face))
        });
        self.tile(h.mask, |x, y| {
            let Some((o, seen, _)) = &sides[usize::from(2 * x >= px)] else {
                return self.hang_texel(h, x, y, 0.0);
            };
            let (below, _) = self.hang_place(o, x, y);
            let at = [(east + x) as f32 / p, (south + y) as f32 / p];
            let near = |ox: i32, oy: i32| seen.at(x + ox, y + oy);
            let lip = if o.laid {
                0.0
            } else {
                self.lip(o.material, o.material, at)
            };
            let grass = self.fringe(o.material, east + x, below - lip);
            if let Some(t) = grass.filter(|_| !o.laid) {
                return t;
            }
            let (mut ink, frame, _) = self.rock_ink(o.material, at, near);
            // The overhang keeps the light off what is right under it.
            if below < 0.3 * p + lip {
                ink.step = (ink.step - 1.0).max(0.0);
            }
            if o.laid {
                return self.sunk(o.material, ink, below, &frame);
            }
            if near(0, 0).stone == 0 {
                // Between stones one sees into the dark only where there is more rock around.
                let shut = [(-3, 0), (3, 0), (0, 2), (0, -3)]
                    .iter()
                    .all(|(ox, oy)| near(*ox, *oy).stone != 0);
                return if shut || below < 0.4 * p {
                    super::line(ink.ramp, &frame)
                } else {
                    Texel::default()
                };
            }
            if [(0, 1), (-1, 0), (1, 0)]
                .iter()
                .any(|(ox, oy)| near(*ox, *oy).stone == 0)
            {
                return super::line(ink.ramp, &frame);
            }
            // Darker stone by stone, not along a line across them.
            ink.step = (ink.step - (-near(0, 0).sits * 0.9).floor().max(0.0)).max(1.0);
            texel(&ink, &frame, 0.0, self.material(o.material))
        })
    }

    /// A pixel of rock from what is seen there and around it.
    fn rock_ink(
        &self,
        material: u16,
        at: [f32; 2],
        hit: impl Fn(i32, i32) -> Hit,
    ) -> (Ink, Frame, f32) {
        let p = self.px as f32;
        let own = super::surface::seed(material);
        let ramp = self.wall_ramp(material);
        let h = hit(0, 0);
        let mut step = MIDDLE + (unit(h.stone, 3) * 2.4 - 0.9).round();
        // Worn and chipped, on the stones and not over them.
        let period = [f32::from(WALL_PERIOD), f32::from(GROUND_PERIOD)];
        if noise(at[0], at[1], 0.14, period, own ^ h.stone & 0xff) > 0.78 {
            step -= 1.0;
        }
        // What stands before it on any side takes light from it, most of all what is above.
        let shut: f32 = [
            (0, -1, 1.0),
            (0, -3, 1.0),
            (-1, 0, 0.7),
            (1, 0, 0.7),
            (-3, 0, 0.6),
            (3, 0, 0.6),
            (0, 2, 0.5),
        ]
        .iter()
        .map(|(x, y, share)| ((hit(*x, *y).near - h.near) * 6.0).clamp(0.0, 1.0) * share)
        .sum();
        step -= (shut * 0.9).round().min(2.0);
        // The upper edge of a side catches light.
        let above = hit(0, -1);
        if above.stone == h.stone && above.facing[2] > h.facing[2] + 0.2 {
            step += 1.0;
        }
        let behind = |x: i32, y: i32| {
            let o = hit(x, y);
            o.stone != h.stone && o.near > h.near + 0.03
        };
        if h.stone == 0 || behind(0, -1) || behind(1, 0) || behind(-1, 0) || behind(0, 1) {
            step = 0.0;
        }
        let over = self.stones(material, at[0] * p, at[1] * p).ramp;
        let ink = Ink {
            ramp: if h.facing[2] > 0.45 && step > 0.0 {
                over
            } else {
                ramp
            },
            step: step.clamp(0.0, 6.0),
            lean: [0.0; 2],
            rise: 0.0,
            glow: 0.0,
        };
        let frame = Frame {
            out: h.facing,
            along: [0.0; 3],
            down: [0.0; 3],
        };
        (ink, frame, h.up)
    }
}
