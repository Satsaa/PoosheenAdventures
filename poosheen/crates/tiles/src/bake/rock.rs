//! Walls of rock, baked from bodies in space: broken stones with flat sides stand in a grid that fills the land, and a
//! wall is what the game's camera sees of those at its face. Which way a wall runs only decides which stones show
//! and from where, so nothing is painted for a direction, and stones go on from tile to tile and round corners.

use super::earth::{Earth, Ends};
use super::wall::{Turned, falls};
use super::{Frame, Stock, texel};
use crate::key::{Mask, Mix, Phase, ROCK_PERIOD, Rim, Skirt, Turns, WALL_PERIOD, Wall};
use crate::noise::{Quickly, hash, noise, unit};
use crate::north;
use crate::paint::{Ink, MIDDLE};
use art::{Bitmap, Texel};
use content::{Form, Pattern};
use core::f32::consts::TAU;
use core_::Dir8;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub type V3 = [f32; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn sized(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / l)
}

/// Toward the viewer: a row on the picture is how far south a thing is less how high it is.
pub const VIEW: V3 = [0.0, 1.0, 1.0];

/// The rock a wall is made of: east, south and up, in tiles.
pub struct Rock {
    /// Stones to a period of the map eastward and southward, and to a tier upward.
    many: [i32; 3],
    pub cell: V3,
    seed: u32,
    shape: Shape,
    /// Tiles that all of it lies farther south. Whoever stands a tier higher sees the stones over those below, and
    /// one tier up on the picture is one tile south in space, so walls on one another go on without a seam.
    lies: f32,
}

/// What its stones are like.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Broken, with two corners knocked off.
    Broken,
    /// Level on top, thin.
    Slab,
    Round,
    /// Six even sides, upright.
    Column,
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
    /// What it is of, when that is not the first ramp of the wall.
    pub ramp: Option<u16>,
    /// Earth, not stone.
    pub soft: bool,
}

impl Hit {
    /// Where a wall that looks along `out` has nothing at all.
    pub const fn nothing(out: V3) -> Self {
        Self {
            near: -1.0,
            facing: out,
            up: 0.0,
            stone: 0,
            sits: 0.0,
            ramp: None,
            soft: false,
        }
    }
}

/// A stone's place among the others.
pub struct Stone {
    pub id: u32,
    pub middle: V3,
    /// The same for all that stand over one another, as is `column`, the middle of their cell.
    pub pile: u32,
    pub column: [f32; 2],
}

impl Rock {
    pub fn new(wide: f32, tall: f32, seed: u32) -> Self {
        Self::shaped(Shape::Broken, wide, tall, seed)
    }

    /// Stones of a form; earth has none.
    pub fn of(form: &Form, seed: u32) -> Self {
        match *form {
            Form::Slabs { w, h } => Self::shaped(Shape::Slab, w, h, seed),
            Form::Boulders { w, h } => Self::shaped(Shape::Round, w, h, seed),
            Form::Columns { w } => Self::shaped(Shape::Column, w, 1.0, seed),
            Form::Beds { h, .. } => Self::shaped(Shape::Broken, h, h, seed),
        }
    }

    fn shaped(shape: Shape, wide: f32, tall: f32, seed: u32) -> Self {
        let [e, s] = ROCK_PERIOD.map(f32::from);
        let periods = [e, s, 1.0];
        let size = [wide, wide, tall];
        let many: [i32; 3] =
            core::array::from_fn(|i| (periods[i] / size[i]).round().max(1.0) as i32);
        Self {
            many,
            cell: core::array::from_fn(|i| periods[i] / many[i] as f32),
            seed,
            shape,
            lies: 0.0,
        }
    }

    /// The same rock as it is so many tiers up.
    pub fn lying(self, tiers: i32) -> Self {
        Self {
            lies: tiers as f32,
            ..self
        }
    }

    /// The first stone on the way from the viewer to a spot on a wall that looks along `out`.
    pub fn look(&self, spot: V3, out: V3) -> Hit {
        self.look_among(spot, out, 0.1 * self.cell[0], |_| true)
    }

    /// The same where only some stones hold, and none whose middle is more than `beyond` outside.
    pub fn look_among(
        &self,
        spot: V3,
        out: V3,
        beyond: f32,
        holds: impl Fn(&Stone) -> bool,
    ) -> Hit {
        let spot = [spot[0], spot[1] + self.lies, spot[2]];
        // As deep into the wall whichever way it looks: along one that looks away a ray goes on far before it is in
        // there, and to give up sooner would leave black holes.
        let deep = 0.3 * (core::f32::consts::SQRT_2 / dot(VIEW, out).max(0.1)).clamp(1.0, 2.5);
        let mut best = Hit {
            near: -deep,
            facing: out,
            up: spot[2] - 0.3,
            stone: 0,
            sits: spot[2],
            ramp: None,
            soft: false,
        };
        let c = self.cell;
        let round = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() * 0.62;
        let at: [i32; 3] = core::array::from_fn(|i| (spot[i] / c[i]).floor() as i32);
        let reach: [i32; 3] = [
            1,
            1 + ((deep + 0.1) / c[1]) as i32,
            1 + ((deep + 0.1) / c[2]) as i32,
        ];
        for k in at[2] - reach[2]..=at[2] + reach[2] {
            for j in at[1] - reach[1]..=at[1] + reach[1] {
                for i in at[0] - reach[0]..=at[0] + reach[0] {
                    let id = hash(
                        i.rem_euclid(self.many[0]) * 1024 + j.rem_euclid(self.many[1]),
                        k.rem_euclid(self.many[2]),
                        self.seed,
                    );
                    let free = if self.shape == Shape::Column {
                        0.2
                    } else {
                        0.44
                    };
                    let jog = |n: u32| 0.5 + free * (unit(id, n) - 0.5);
                    let rise = match self.shape {
                        // Those of one layer lie on one bed.
                        Shape::Slab => {
                            let bed = hash(k.rem_euclid(self.many[2]), 3, self.seed);
                            0.5 + 0.3 * (unit(bed, 0) - 0.5) + 0.12 * (unit(id, 2) - 0.5)
                        }
                        Shape::Column => 0.5,
                        _ => jog(2),
                    };
                    let middle = [
                        (i as f32 + jog(0)) * c[0],
                        (j as f32 + jog(1)) * c[1],
                        (k as f32 + rise) * c[2],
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
                            id,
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
                            ramp: None,
                            soft: false,
                        };
                    }
                }
            }
        }
        best
    }

    /// The same for a wall that turns into others: a stone that lies outside of one of those is no part of the rock, and
    /// one within the rock of another is, where they enclose ground. So both sides of a turn have the same stones, and
    /// none is cut in two along it. `corner` is that of the tile `turns` is told for.
    pub fn look_round(
        &self,
        spot: V3,
        out: V3,
        turns: &Turns,
        corner: [f32; 2],
        holds: impl Fn(&Stone) -> bool,
    ) -> Hit {
        let beyond = 0.1 * self.cell[0];
        if turns.iter().all(Option::is_none) {
            return self.look_among(spot, out, beyond, holds);
        }
        let bay = turns.iter().flatten().any(|t| t.inside);
        self.look_among(spot, out, if bay { self.cell[0] } else { beyond }, |s| {
            let m = s.middle;
            let place = [m[0] - corner[0], m[1] - m[2] - corner[1]];
            let within = |t: &crate::key::Turn| {
                let (dx, dy) = t.face.delta();
                let deep = f32::from(t.deep);
                let way = [dx as f32, dy as f32, deep - dy as f32];
                (m[2] - t.up(place)) * deep / dot(way, way).sqrt() <= beyond
            };
            let own = dot(sub(m, spot), out) <= beyond;
            (own || turns.iter().flatten().any(|t| t.inside && within(t)))
                && turns.iter().flatten().all(|t| t.inside || within(t))
                && holds(s)
        })
    }

    /// Where a ray enters a stone: six rough sides, a top and a bottom, and corners knocked off.
    pub fn strike(&self, id: u32, from: V3) -> Option<(f32, V3)> {
        if self.shape == Shape::Round {
            return self.pebble(id, from);
        }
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
        // How far the sides are uneven, how they lean, how far off they are; how the top tilts, and how many corners
        // are gone.
        let (rough, slope, near, far, tilt, gone) = match self.shape {
            Shape::Column => (0.12, 0.04, 0.5, 0.06, 0.35, 1),
            Shape::Slab => (0.7, 0.16, 0.48, 0.16, 0.14, 1),
            _ => (0.7, 0.3, 0.46, 0.16, 0.7, 2),
        };
        let turn = if self.shape == Shape::Column {
            0.2
        } else {
            r(0) * TAU
        };
        for side in 0..6 {
            let a = turn + (side as f32 + rough * (r(1 + side) - 0.5)) * TAU / 6.0;
            let n = sized([libm::cosf(a), libm::sinf(a), 0.02 + slope * r(8 + side)]);
            cut(n, w * (near + far * r(15 + side)));
        }
        let lean = |k: u32| (r(k) - 0.5) * tilt;
        // Pillars have broken off at any height.
        let high = if self.shape == Shape::Column {
            h * (0.18 + 0.44 * r(24))
        } else {
            h * (0.42 + 0.2 * r(24))
        };
        cut(sized([lean(22), lean(23), 1.0]), high);
        cut([0.0, 0.0, -1.0], h * 0.7);
        for k in 0..gone {
            let a = r(25 + k) * TAU;
            let n = sized([libm::cosf(a), libm::sinf(a), 0.8]);
            let far = (w * w * n[0].hypot(n[1]).powi(2) + h * h * n[2] * n[2]).sqrt();
            cut(n, far * (0.36 + 0.14 * r(28 + k)));
        }
        (enter > leave).then_some((enter, facing))
    }

    /// Whether one sees a stone at a column of the picture, `off` tiles east of its middle.
    pub fn reaches(&self, id: u32, off: f32) -> bool {
        let [w, _, h] = self.cell;
        // Up and down past the ends of any stone.
        let far = 1.2 * (w + h);
        off.abs() < w
            && (-64..=64).any(|k| self.strike(id, [off, far * k as f32 / 64.0, 0.0]).is_some())
    }

    /// Does the visible silhouette of a loose stone fit across the strip? Its centre is
    /// on the picture already, but the top projects north and the base can reach farther
    /// south than the stone is wide. Probe both margins and leave room for the outline.
    fn fits_strip(&self, stone: &Stone, way: [i32; 2], off: f32, px: f32) -> bool {
        let [dx, dy] = way.map(|d| d as f32);
        let slant = (dx * dx + dy * dy).sqrt();
        let radius = (self.cell[0] + self.cell[2]) * px;
        let steps = radius.ceil() as i32;
        let touches = |edge: f32| {
            let across = (edge * slant - off) / (slant * slant);
            (-steps..=steps).any(|k| {
                let along = k as f32 / (slant * px);
                let x = dx * across - dy * along;
                let y = dy * across + dx * along;
                self.strike(stone.id, [x, y, 0.0])
                    .is_some_and(|(z, _)| stone.middle[2] + z > 0.0)
            })
        };
        !touches(0.0) && !touches(super::band::WIDTH - 1.0 / px)
    }

    /// A broken stone that water has rolled about: its corners are gone, and its sides swell.
    fn pebble(&self, id: u32, from: V3) -> Option<(f32, V3)> {
        let broken = Self {
            shape: Shape::Broken,
            ..*self
        };
        // Larger than its place, or there were holes between them.
        let (flat, side) = broken.strike(id, from.map(|v| v / 1.14))?;
        let flat = flat * 1.14;
        let r = |n: u32| unit(hash(id as i32, n as i32, 0x53), 0);
        let [w, _, h] = self.cell;
        let by = [
            w * (0.62 + 0.12 * r(0)),
            w * (0.62 + 0.12 * r(1)),
            h * (0.6 + 0.12 * r(2)),
        ];
        let a: V3 = core::array::from_fn(|i| from[i] / by[i]);
        let v: V3 = core::array::from_fn(|i| VIEW[i] / by[i]);
        let (vv, av) = (dot(v, v), dot(a, v));
        let room = av * av - vv * (dot(a, a) - 1.0);
        if room <= 0.0 {
            return None;
        }
        let near = ((-av + room.sqrt()) / vv).min(flat);
        if near < (-av - room.sqrt()) / vv {
            return None;
        }
        let round = sized(core::array::from_fn(|i| (a[i] + v[i] * near) / by[i]));
        Some((
            near,
            sized(core::array::from_fn(|i| round[i] * 0.6 + side[i] * 0.4)),
        ))
    }
}

/// The wall at a pixel.
#[derive(Clone, Copy)]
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

impl Standing {
    /// Tiles of the map to a tile across its length.
    fn slant(&self) -> f32 {
        ((self.way[0].abs() + self.way[1].abs()) as f32).sqrt()
    }
}

/// Tiles up a wall from its foot beyond which no ground climbs, however deep a gap in the rock is.
const CLIMBS: f32 = 0.44;
/// Tiers it goes into a gap farther than it lies against the stones beside that.
const GAP: f32 = 0.02;
/// Tiers above which there is no ground against it at all.
const MOST: f32 = 0.2 + GAP;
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

/// Those right beside it.
const AROUND: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

/// What a wall is made of.
pub(super) enum Body {
    Rock(Rock),
    Earth(Earth),
}

impl Body {
    /// As it is so many tiers up, see [`Rock`].
    fn lying(self, tiers: i32) -> Self {
        match self {
            Self::Rock(r) => Self::Rock(r.lying(tiers)),
            Self::Earth(e) => Self::Earth(e.lying(tiers)),
        }
    }
}

/// A material and a tier.
type Which = (u16, i8);

/// All that a piece of a wall is of, on whatever way it is looked at. Pixels count from a corner, which is `at` on the map.
struct Mass<'a> {
    stock: &'a Stock,
    wall: &'a Wall,
    at: [i32; 2],
    /// Of each material and tier that shows, made when it is first met.
    bodies: RefCell<Vec<(Which, Rc<Body>)>>,
}

impl<'a> Mass<'a> {
    const fn new(stock: &'a Stock, wall: &'a Wall, at: [i32; 2]) -> Self {
        Self {
            stock,
            wall,
            at,
            bodies: RefCell::new(Vec::new()),
        }
    }

    fn body(&self, s: &Standing) -> Rc<Body> {
        let which = (s.material, s.tier);
        let mut all = self.bodies.borrow_mut();
        if let Some((_, b)) = all.iter().find(|(k, _)| *k == which) {
            return Rc::clone(b);
        }
        let tiers = i32::from(self.wall.lies) + i32::from(s.tier);
        let b = Rc::new(self.stock.body(s.material).lying(tiers));
        all.push((which, Rc::clone(&b)));
        b
    }

    /// The corner of a pixel on the map, in tiles.
    fn place(&self, pixel: [i32; 2]) -> [f32; 2] {
        [0, 1].map(|i| (self.at[i] + pixel[i]) as f32 / self.stock.px as f32)
    }

    /// The middle of a pixel there.
    fn middle(&self, pixel: [i32; 2]) -> [f32; 2] {
        self.place(pixel).map(|v| v + 0.5 / self.stock.px as f32)
    }

    /// A place on the map, in tiles from the corner.
    fn within(&self, place: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| place[i] - self.at[i] as f32 / self.stock.px as f32)
    }

    /// The spot in space that a pixel shows.
    fn spot(&self, s: &Standing, pixel: [i32; 2]) -> V3 {
        let [x, y] = [0, 1].map(|i| ((self.at[i] + pixel[i]) as f32 + 0.5) / self.stock.px as f32);
        [x, y + s.up, s.up]
    }

    /// Whether a place on the picture, in tiles of the map, is of the piece's own rock where another goes on beside it.
    /// `home` tells where on the piece's own tile that is.
    fn is_own(
        &self,
        mix: Mix,
        place: [f32; 2],
        slack: f32,
        home: impl Fn([f32; 2]) -> [f32; 2],
    ) -> bool {
        let own = mix.own(home(place));
        let [x, y] = place;
        let period = ROCK_PERIOD.map(f32::from);
        let n = 0.6 * noise(x, y, 0.55, period, 0x313) + 0.4 * noise(x, y, 0.2, period, 0x317);
        // Seen from the other's side it is the same line.
        let n = if self.wall.material < mix.other {
            n - 0.5
        } else {
            0.5 - n
        };
        own + 2.4 * n > -slack
    }

    /// What shows at a pixel, and the material that is of.
    fn hit(
        &self,
        s: &Standing,
        pixel: [i32; 2],
        home: impl Fn([f32; 2]) -> [f32; 2] + Copy,
    ) -> (Hit, u16) {
        let w = self.wall;
        let [dx, dy] = s.way;
        let out = sized([dx as f32, dy as f32, s.deep - dy as f32]);
        let spot = self.spot(s, pixel);
        let ends = Ends {
            foot: s.tier == 0 && w.foot == Rim::Ends,
            top: s.ends,
        };
        let look = |body: &Body, holds: &dyn Fn(&Stone) -> bool| {
            let rock = match body {
                Body::Rock(rock) => rock,
                Body::Earth(earth) => return earth.look(spot, out, ends),
            };
            let corner = self.at.map(|v| v as f32 / self.stock.px as f32);
            // One that stood on the edge would be cut off where the ground begins.
            let hit = rock.look_round(spot, out, &w.turns, corner, |k| {
                (!s.ends || k.middle[2] <= 1.0) && holds(k)
            });
            if hit.stone == 0 && s.ends {
                rock.look_round(spot, out, &w.turns, corner, holds)
            } else {
                hit
            }
        };
        let Some(mix) = w.mix.filter(|_| s.material == w.material) else {
            return (look(&self.body(s), &|_| true), s.material);
        };
        // Stones lie whole on their side of the line or not at all; earth fills what is between them.
        let on_picture = [spot[0], spot[1] - spot[2]];
        let mut best: Option<(Hit, u16)> = None;
        for own in [true, false] {
            let material = if own { w.material } else { mix.other };
            let body = self.body(&Standing { material, ..*s });
            let slack = if own { 0.5 } else { -0.5 };
            let filled = match &*body {
                Body::Earth(_) => self.is_own(mix, on_picture, slack, home) == own,
                Body::Rock(_) => true,
            };
            if !filled {
                continue;
            }
            let hit = look(&body, &|k| {
                let place = [k.middle[0], k.middle[1] - k.middle[2]];
                self.is_own(mix, place, 0.0, home) == own
            });
            let nearer =
                best.is_none_or(|(b, _)| (hit.stone != 0, hit.near) > (b.stone != 0, b.near));
            if nearer {
                best = Some((hit, material));
            }
        }
        best.unwrap_or_else(|| (look(&self.body(s), &|_| true), w.material))
    }

    /// How a pixel looks and how high on its tier it is, from what is seen there and around it. `None` where nothing is.
    fn show(
        &self,
        s: &Standing,
        pixel: [i32; 2],
        near: impl Fn(i32, i32) -> Hit,
    ) -> Option<(Ink, Frame, f32)> {
        let at = self.place(pixel);
        let (mut ink, frame, up) = self.stock.rock_ink(s.material, at, &near);
        let under = (1.0 - s.up) * s.deep / s.slant();
        // Along a ledge that only just opens no band covers the edge.
        if s.ledge > 0.0 && s.ends && under < 0.1 * s.covered {
            return None;
        }
        if s.ends
            && let Body::Earth(earth) = &*self.body(s)
            && let hit = near(0, 0)
            && let on = self.spot(s, pixel)
            && let on = [on[0], on[1] + hit.near, on[2] + hit.near]
            && let Some(root) = self.stock.root(earth, s.way, s.deep, &hit, on)
        {
            ink = root;
        }
        // What hangs over the edge keeps the light off what is under it.
        if s.ends && up < 0.98 {
            let under = self.stock.under(s.material, at, under);
            ink.step = (ink.step - overhung(under, s.covered, near(0, 0).stone)).max(0.0);
        }
        Some((ink, frame, up))
    }
}

/// Steps that rock is darker so far under the edge of a wall. Some stones stand farther out into the light than others: one
/// depth for all would draw a straight line along the wall.
fn overhung(under: f32, covered: f32, stone: u32) -> f32 {
    let under = under + 0.3 * unit(stone, 5);
    if under < 0.34 * covered {
        2.0
    } else if under < 0.5 * covered {
        1.0
    } else {
        0.0
    }
}

/// The bodies of a wall seen before its foot or over its top, each pixel looked at once.
pub struct Afoot {
    body: Body,
    seen: RefCell<HashMap<(i32, i32), Hit, Quickly>>,
    /// Where they stand over the ground.
    held: RefCell<HashMap<(i32, i32), bool, Quickly>>,
    /// Each loose stone must be kept or dropped as a whole.
    fits: RefCell<HashMap<u32, bool, Quickly>>,
}

/// A place on a wall near its foot, or on the ground before that.
pub(super) struct Before<'a> {
    pub afoot: &'a Afoot,
    pub material: u16,
    /// Tiles from the wall's foot to its top.
    pub deep: f32,
    /// Where the wall looks.
    pub way: [i32; 2],
    pub at: [f32; 2],
    /// Tiles before the foot, less than 0 on the wall.
    pub far: f32,
    pub turns: &'a Turns,
    /// Of the tile `turns` is told for.
    pub corner: [f32; 2],
    /// Where stones may lie, and how far round.
    pub keeps: &'a dyn Fn([f32; 2], f32) -> bool,
}

impl Before<'_> {
    /// Tiles before the foot, so many pixels from here.
    fn off(&self, px: i32, [x, y]: [i32; 2]) -> f32 {
        self.far + (self.way[0] * x + self.way[1] * y) as f32 / px as f32
    }
}

/// Whether ground lies over a wall that looks along `way` at a pixel or straight up the wall from there: what stands out
/// again below that would be a splinter with nothing to hold it. `buried` says it for one pixel, and nothing where no
/// ground gets.
fn upward([dx, dy]: [i32; 2], buried: impl Fn(i32, i32) -> Option<bool>) -> bool {
    (0..).map_while(|k| buried(-dx * k, -dy * k)).any(|b| b)
}

/// The stone of a wall that one sees at a spot beyond its top. As on the wall itself those that end there come first, and
/// where there is none one that stands on them, if it is not much higher.
fn standing_over(rock: &Rock, spot: V3, out: V3, fits: &dyn Fn(&Stone) -> bool) -> Hit {
    let slack = 0.1 * rock.cell[0];
    let high = 1.0 + 0.35 * rock.cell[2];
    let on_edge = rock.look_among(spot, out, slack, |s| s.middle[2] <= 1.0 && fits(s));
    if on_edge.stone != 0 {
        return on_edge;
    }
    let on_them = rock.look_among(spot, out, slack, |s| s.middle[2] <= high && fits(s));
    if on_them.stone != 0 {
        return on_them;
    }
    // The tops of the foremost go farther back than one looks into a wall.
    let more = 0.3;
    let hit = rock.look_among(
        [spot[0], spot[1] - more, spot[2] - more],
        out,
        slack + more * dot(VIEW, out),
        |s| s.middle[2] <= high && dot(sub(spot, s.middle), out) < more && fits(s),
    );
    Hit {
        near: hit.near - more,
        ..hit
    }
}

/// What is seen on a tile and a little around it.
pub(super) struct Seen {
    hits: Vec<Hit>,
    wide: i32,
}

impl Seen {
    const ROUND: i32 = 3;

    fn new(body: &Body, px: i32, out: V3, spot: impl Fn(i32, i32) -> V3) -> Self {
        Self::with(px, |x, y| match body {
            Body::Rock(rock) => rock.look(spot(x, y), out),
            Body::Earth(earth) => earth.look(spot(x, y), out, Ends::default()),
        })
    }

    pub(super) fn with(px: i32, look: impl Fn(i32, i32) -> Hit) -> Self {
        let wide = px + 2 * Self::ROUND;
        let hits = (0..wide * wide)
            .map(|i| look(i % wide - Self::ROUND, i / wide - Self::ROUND))
            .collect();
        Self { hits, wide }
    }

    pub(super) fn at(&self, x: i32, y: i32) -> Hit {
        self.hits[((y + Self::ROUND) * self.wide + x + Self::ROUND) as usize]
    }
}

impl Stock {
    /// The stones a wall is of, or none when it is of earth.
    pub fn rock_of(&self, material: u16) -> Option<Rock> {
        let look = self.wall_look(material);
        let own = super::surface::seed(material) ^ 0x30c;
        match &look.form {
            Some(Form::Beds { .. }) => None,
            Some(form) => Some(Rock::of(form, own)),
            None => {
                let (w, h) = look
                    .layers
                    .iter()
                    .find_map(|l| match l.pattern {
                        Pattern::Crags { w, h } => Some((w * 1.15, h * 1.1)),
                        Pattern::Strata { size, .. } => Some((0.95, size * 1.3)),
                        _ => None,
                    })
                    .unwrap_or((0.6, 0.6));
                Some(Rock::new(w, h, own))
            }
        }
    }

    pub(super) fn body(&self, material: u16) -> Body {
        match self.earth_of(material) {
            Some(e) => Body::Earth(e),
            None => Body::Rock(
                self.rock_of(material)
                    .unwrap_or_else(|| Rock::new(0.6, 0.6, 0)),
            ),
        }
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
        let mass = Mass::new(self, w, [east, south]);
        let home = |[x, y]: [f32; 2]| [x - east as f32 / p, y - south as f32 / p];
        // What each pixel is of.
        let mixed = RefCell::new(HashMap::<(i32, i32), u16>::new());
        let seen = Seen::with(px, |x, y| {
            let (hit, material) = mass.hit(&self.standing(w, x, y), [x, y], home);
            mixed.borrow_mut().insert((x, y), material);
            hit
        });
        let mixed = mixed.into_inner();
        self.tile(w.mask, |x, y| {
            let s = self.standing(w, x, y);
            if s.open {
                return Texel::default();
            }
            let s = Standing {
                material: mixed.get(&(x, y)).copied().unwrap_or(s.material),
                ..s
            };
            let near = |ox: i32, oy: i32| seen.at(x + ox, y + oy);
            let Some((mut ink, frame, up)) = mass.show(&s, [x, y], near) else {
                return Texel::default();
            };
            // The ground lies over the foot here and there. Of one that looks away nobody sees that.
            let stands = s.tier == 0 && w.foot == Rim::Ends && s.way[1] >= 0;
            let buried = |ox: i32, oy: i32| {
                let s = self.standing(w, x + ox, y + oy);
                let at = mass.middle([x + ox, y + oy]);
                stands && self.buried(s.material, at, -s.up * s.deep, s.up, near(ox, oy))
            };
            let buried = |ox: i32, oy: i32| {
                stands
                    && upward(s.way, |i, j| {
                        let (i, j) = (i + ox, j + oy);
                        let t = self.standing(w, x + i, y + j);
                        if t.up > MOST {
                            return None;
                        }
                        // Farther from the tile than what has been looked at.
                        let far = |v: i32| v < -Seen::ROUND || v >= px + Seen::ROUND;
                        if far(x + i) || far(y + j) {
                            let at = mass.middle([x + i, y + j]);
                            let (hit, m) = mass.hit(&t, [x + i, y + j], home);
                            return Some(self.buried(m, at, -t.up * t.deep, t.up, hit));
                        }
                        Some(buried(i, j))
                    })
            };
            let up = if buried(0, 0) {
                0.0
            } else {
                // A stone ends in a line where it goes into the ground, on the wall as before it.
                if stands
                    && s.up * s.deep < CLIMBS + 2.0 / p
                    && AROUND.iter().any(|(i, j)| buried(*i, *j))
                {
                    ink.step = 0.0;
                }
                // Stones reach over the line between two tiers, but not out of the top.
                let most = if s.ends { 1.0 } else { 1.5 };
                // Not as low as the ground that lies over the foot, or that would cover it.
                let least = if stands { 2.0 / p } else { 0.0 };
                (up.min(most) + f32::from(s.tier) + goes).max(least)
            };
            texel(&ink, &frame, up * p, self.material(s.material))
        })
    }

    /// The pixels of a slanting wall of rock as water shows it: what its stones look like where the wall stands in
    /// `turned`, by column and row there. Each is looked at once.
    pub(super) fn rock_turned<'a>(
        &'a self,
        w: &'a Wall,
        south: i32,
    ) -> impl Fn(&Turned, i32, i32) -> Texel + 'a {
        let px = self.px;
        let mass = Mass::new(self, w, [i32::from(w.phase) * px, south]);
        let seen = RefCell::new(HashMap::<(i32, i32, i32), (Hit, u16), Quickly>::default());
        let standing = move |t: &Turned, x: i32, y: i32| {
            let deep = f32::from(w.depth);
            let up = t.up(x, y) as f32 / px as f32 / deep;
            let (dx, dy) = w.face.delta();
            Standing {
                way: [-dx, dy],
                deep,
                material: self.tongue(w, x, up).unwrap_or(w.material),
                tier: 0,
                up,
                open: false,
                ends: w.top == Rim::Ends,
                covered: 1.0,
                ledge: 0.0,
            }
        };
        move |t, x, y| {
            let look = |x: i32, y: i32| {
                let key = (t.toe, x, y);
                if let Some(known) = seen.borrow().get(&key) {
                    return *known;
                }
                let home = |[x, y]: [f32; 2]| {
                    let p = px as f32;
                    let [x, y] = mass.within([x, y]);
                    t.home([x * p, y * p]).map(|v| v / p)
                };
                let found = mass.hit(&standing(t, x, y), [x, y], home);
                seen.borrow_mut().insert(key, found);
                found
            };
            let s = Standing {
                material: look(x, y).1,
                ..standing(t, x, y)
            };
            mass.show(&s, [x, y], |ox, oy| look(x + ox, y + oy).0)
                .map_or_else(Texel::default, |(ink, frame, _)| {
                    texel(&ink, &frame, 0.0, self.material(s.material))
                })
        }
    }

    /// Rock of another sort on top of a wall reaches down into it in tongues, so that no line runs between them. That
    /// sort, where it does: `along` counts pixels from the tile's corner, `up` tiers.
    fn tongue(&self, w: &Wall, along: i32, up: f32) -> Option<u16> {
        let Rim::Goes(over) = w.top else {
            return None;
        };
        let px = self.px;
        let along = (i32::from(w.phase) * px + along) as f32 / px as f32;
        let period = [f32::from(WALL_PERIOD), 1.0];
        let n = 0.6 * noise(along, 0.5, 0.45, period, 0x70e)
            + 0.4 * noise(along, 0.5, 0.14, period, 0x70f);
        (!self.coursed(over) && up > 1.0 - 0.7 * (n - 0.15).max(0.0)).then_some(over)
    }

    /// The rock between rooms from above: the tops of the stones their walls are of, in the dark.
    pub fn rock_cap(&self, material: u16, phase: Phase, open: &[Mask; 9], mask: Mask) -> Bitmap {
        let p = self.px as f32;
        let body = self.body(material);
        let (ox, oy) = super::offset(phase, self.px);
        let up = [0.0, 0.0, 1.0];
        let spot = |x: i32, y: i32| {
            [
                ((ox + x) as f32 + 0.5) / p,
                ((oy + y) as f32 + 0.5) / p + 1.0,
                1.0,
            ]
        };
        let seen = Seen::new(&body, self.px, up, spot);
        self.tile(mask, |x, y| {
            let at = [(ox + x) as f32 / p, (oy + y) as f32 / p];
            let (mut ink, frame, _) = self.rock_ink(material, at, |i, j| seen.at(x + i, y + j));
            let middle = [(ox + x) as f32 + 0.5, (oy + y) as f32 + 0.5].map(|v| v / p);
            let far = falls(open, x, y, self.px);
            ink.step = self.cap_step(material, ink.step, seen.at(x, y).stone, middle, far);
            texel(&ink, &frame, 0.0, self.material(material))
        })
    }

    /// Which wall a pixel shows, and how high on it that is. Beyond the tile it goes on as it does at its side.
    fn standing(&self, w: &Wall, x: i32, y: i32) -> Standing {
        let px = self.px;
        let (cx, cy) = (x.clamp(0, px - 1), y.clamp(0, px - 1));
        let met = w.north.and_then(|n| n.meet(cx, cy, px));
        let (face, material) = met.map_or((w.face, w.material), |m| (m.face, m.material));
        let below = met.is_some_and(|m| m.below);
        let deep = north::deep(face, w.depth, w.north.is_some());
        let up = met.map_or_else(
            || self.wall_place(w, cx, cy)[1] / px as f32 / f32::from(w.depth),
            |m| m.up,
        );
        let (dx, dy) = face.delta();
        let material = if below {
            material
        } else {
            let along = if dy == 0 { y } else { x };
            self.tongue(w, along, up).unwrap_or(material)
        };
        Standing {
            way: [dx, dy],
            deep,
            material,
            tier: -i8::from(below),
            up: up - (dx * (x - cx) + dy * (y - cy)) as f32 / px as f32 / deep,
            open: met.is_some_and(|m| m.open),
            // Where a ledge only just opens there is little of it to cover anything.
            covered: match met {
                Some(m) if m.ledge > 0.0 => m.ledge,
                _ => 1.0,
            },
            ledge: met.map_or(0.0, |m| m.ledge),
            ends: match met {
                Some(m) if m.below => m.ends,
                _ => w.top == Rim::Ends,
            },
        }
    }

    /// The outside of a room: the same rock, sinking into the dark. It goes on from the top of the wall, as the rock between
    /// rooms does, and that rock's stones lie whole over the edge. Over a pit it goes down from the wall's foot.
    pub fn rock_skirt(&self, s: &Skirt) -> Bitmap {
        let px = self.px;
        let p = px as f32;
        let body = self.body(s.material);
        let (dx, dy) = s.face.delta();
        let out = sized([dx as f32, dy as f32, 1.0 - dy as f32]);
        let (east, south) = if matches!(s.face, Dir8::E | Dir8::W) {
            (i32::from(s.drift) * px, i32::from(s.phase) * px)
        } else {
            (i32::from(s.phase) * px, i32::from(s.drift) * px)
        };
        let twice: f32 = if s.face.diagonal() { 2.0 } else { 1.0 };
        let top = if s.pit { 0.0 } else { 1.0 };
        let seen = Seen::with(px, |x, y| {
            let (cx, cy) = (x.clamp(0, px - 1), y.clamp(0, px - 1));
            let below =
                self.skirt_place(s, cx, cy)[2] * twice + (dx * (x - cx) + dy * (y - cy)) as f32;
            let far = below / p;
            let at = [
                ((east + x) as f32 + 0.5) / p,
                ((south + y) as f32 + 0.5) / p,
            ];
            let spot = |z: f32| [at[0], at[1] + z, z];
            let rock = match &body {
                Body::Rock(rock) => rock,
                Body::Earth(earth) => return earth.look(spot(top - far), out, Ends::default()),
            };
            let [wide, _, tall] = rock.cell;
            let slack = 0.1 * wide;
            if !s.pit {
                // All that reach back over the edge.
                let round = 0.62 * (wide * twice.sqrt() + if dy == 0 { 0.0 } else { tall });
                let hit = rock.look_among(spot(top), [0.0, 0.0, 1.0], slack, |s| {
                    let [mx, my] = [s.middle[0], s.middle[1] - s.middle[2]];
                    far + dx as f32 * (mx - at[0]) + dy as f32 * (my - at[1]) < round
                });
                if hit.stone != 0 {
                    return hit;
                }
            }
            rock.look(spot(top - far), out)
        });
        self.tile(s.mask, |x, y| {
            let at = [(east + x) as f32 / p, (south + y) as f32 / p];
            let (ink, frame, _) = self.rock_ink(s.material, at, |ox, oy| seen.at(x + ox, y + oy));
            self.skirt_texel(s, x, y, Some((ink, frame, seen.at(x, y).stone)))
        })
    }

    pub fn afoot(&self, material: u16, lies: u8) -> Afoot {
        Afoot {
            body: self.body(material).lying(i32::from(lies)),
            seen: RefCell::default(),
            held: RefCell::default(),
            fits: RefCell::default(),
        }
    }

    /// What of a wall one sees so many pixels from a place.
    fn seen_before(&self, b: &Before, [ox, oy]: [i32; 2]) -> Hit {
        let p = self.px as f32;
        let [dx, dy] = b.way;
        let pixel = b.at.map(|v| (v * p).floor() as i32);
        let key = (pixel[0] + ox, pixel[1] + oy);
        if let Some(hit) = b.afoot.seen.borrow().get(&key) {
            return *hit;
        }
        let z = -b.off(self.px, [ox, oy]) / b.deep;
        let out = sized([dx as f32, dy as f32, b.deep - dy as f32]);
        let (x, y) = (b.at[0] + ox as f32 / p, b.at[1] + oy as f32 / p);
        let hit = match &b.afoot.body {
            Body::Earth(earth) => {
                let ends = Ends {
                    foot: (b.keeps)([x, y], 0.0),
                    top: false,
                };
                earth.look([x, y + z, z], out, ends)
            }
            Body::Rock(rock) => rock.look_round([x, y + z, z], out, b.turns, b.corner, |s| {
                // Of a wall that looks away one with its middle in the ground would show no more than a tip.
                (b.keeps)([s.middle[0], s.middle[1]], 0.0) && (dy >= 0 || s.middle[2] > 0.02)
            }),
        };
        b.afoot.seen.borrow_mut().insert(key, hit);
        hit
    }

    /// Whether the wall stands over the ground so many pixels from a place, on the wall or before it.
    fn stands(&self, b: &Before, [x, y]: [i32; 2]) -> bool {
        let h = self.seen_before(b, [x, y]);
        if h.soft || b.way[1] < 0 {
            // They stand in the ground, not on it, here deeper and there less: a level cut would show how flat it is.
            let period = ROCK_PERIOD.map(f32::from);
            let sunk = if b.way[1] < 0 {
                0.0
            } else {
                0.16 * (noise(b.at[0], b.at[1], 0.24, period, 0x9d1) - 0.2).max(0.0)
            };
            return h.stone != 0 && h.up > sunk;
        }
        if !self.held(b, [x, y]) {
            return false;
        }
        if b.off(self.px, [x, y]) <= 0.0 {
            return true;
        }
        // Before the foot the last of a stone may be as thin as a needle, and nobody would take that for one.
        let [dx, dy] = b.way;
        let wide = self.px / if dx * dy == 0 { 4 } else { 7 };
        let run = |way: i32| {
            (1..wide)
                .take_while(|k| self.held(b, [x - dy * k * way, y + dx * k * way]))
                .count() as i32
        };
        1 + run(1) + run(-1) >= wide
    }

    /// The same, however narrow it is there.
    fn held(&self, b: &Before, [x, y]: [i32; 2]) -> bool {
        let p = self.px as f32;
        let pixel = b.at.map(|v| (v * p).floor() as i32);
        let key = (pixel[0] + x, pixel[1] + y);
        if let Some(held) = b.afoot.held.borrow().get(&key) {
            return *held;
        }
        let held = !upward(b.way, |i, j| {
            let (i, j) = (x + i, y + j);
            let far = b.off(self.px, [i, j]);
            let up = -far / b.deep;
            (up <= MOST).then(|| {
                let at = [b.at[0] + i as f32 / p, b.at[1] + j as f32 / p];
                let hit = self.seen_before(b, [i, j]);
                far > 0.0 && hit.stone == 0 || self.buried(b.material, at, far, up, hit)
            })
        });
        b.afoot.held.borrow_mut().insert(key, held);
        held
    }

    /// Pixels from a place on the ground to the rock it lies before, if that is no farther than `most`.
    pub(super) fn to_rock(&self, b: &Before, most: f32) -> Option<f32> {
        let [dx, dy] = b.way;
        let slant = ((dx * dx + dy * dy) as f32).sqrt();
        (1..)
            .map_while(|k| (k as f32 * slant <= most).then_some(k))
            .find(|k| self.stands(b, [-dx * k, -dy * k]))
            .map(|k| k as f32 * slant)
    }

    /// A pixel of ground before a wall's foot, where a stone of the wall lies over it.
    pub(super) fn rock_foot(&self, b: &Before) -> Option<Texel> {
        let p = self.px as f32;
        let (material, at, far) = (b.material, b.at, b.far);
        let [dx, dy] = b.way;
        let near = |x: i32, y: i32| self.seen_before(b, [x, y]);
        let stands = |x: i32, y: i32| self.stands(b, [x, y]);
        let m = self.material(material);
        if stands(0, 0) {
            let (mut ink, frame, up) = self.rock_ink(material, at, near);
            // No line where it goes on into the wall.
            let ends = |(x, y): (i32, i32)| !stands(x, y) && b.off(self.px, [x, y]) > 0.0;
            if [(0, 1), (1, 0), (-1, 0)].into_iter().any(ends) {
                ink.step = 0.0;
            }
            return Some(texel(&ink, &frame, up.min(1.0) * p, m));
        }
        if let Some(t) = self.scree(b) {
            return Some(t);
        }
        // Where the ground meets the stone it is as dark as a line. Along rock that is seen from before, that lies in the
        // shade beside it, see `beside_rock`: a line would only say how straight the foot is.
        let meets = match (dx, dy < 0) {
            (0, true) => stands(0, 1),
            (_, true) => true,
            _ => self.rock_of(material).is_none(),
        };
        (stands(0, -1) || far * p < 1.0 && meets)
            .then(|| super::line(self.wall_ramp(material), &super::FLAT))
    }

    /// Whether the ground before a wall lies over the wall at a place on that.
    pub(super) fn climbs(&self, b: &Before) -> bool {
        // Only up to there is there any.
        matches!(b.afoot.body, Body::Rock(_)) && -b.far / b.deep <= MOST && !self.stands(b, [0, 0])
    }

    /// How far under the edge of a wall a place is as shadows go, which end unevenly.
    fn under(&self, material: u16, at: [f32; 2], under: f32) -> f32 {
        let period = ROCK_PERIOD.map(f32::from);
        under - 0.1 * self.broken(material, at)
            + 0.2 * (noise(at[0], at[1], 0.22, period, 0x0ea) - 0.5)
    }

    /// A pixel `far` tiles beyond the top of a room's wall, where the wall's own stones stand up over it: the same ones as
    /// on the wall right below, whole and as dark, so that no line shows where the wall's tile ends.
    pub fn rock_top(
        &self,
        afoot: &Afoot,
        material: u16,
        face: Dir8,
        at: [f32; 2],
        far: f32,
    ) -> Option<Texel> {
        let p = self.px as f32;
        let (dx, dy) = face.delta();
        let out = sized([dx as f32, dy as f32, 1.0 - dy as f32]);
        let slant = if face.diagonal() {
            core::f32::consts::SQRT_2
        } else {
            1.0
        };
        let pixel = at.map(|v| (v * p).floor() as i32);
        let beyond = |x: i32, y: i32| far - (dx * x + dy * y) as f32 / p;
        let hits: [Hit; NEAR.len()] = core::array::from_fn(|i| {
            let (ox, oy) = NEAR[i];
            let key = (pixel[0] + ox, pixel[1] + oy);
            if let Some(hit) = afoot.seen.borrow().get(&key) {
                return *hit;
            }
            let far = beyond(ox, oy);
            let (x, y) = (at[0] + ox as f32 / p, at[1] + oy as f32 / p);
            // A room's wall is as many tiles deep as it is high: one.
            let spot = [x, y + 1.0 + far, 1.0 + far];
            let hit = match &afoot.body {
                Body::Earth(earth) => earth.look(spot, out, Ends::default()),
                Body::Rock(rock) => {
                    let [wide, _, tall] = rock.cell;
                    // Whole within the strip, or it would be cut off along the end of that.
                    let end = if (dx, dy) == (0, 1) {
                        0.97
                    } else {
                        0.47 * slant
                    };
                    let round = 0.62 * (wide * slant + if dy == 0 { 0.0 } else { tall });
                    let fits = |s: &Stone| {
                        let [mx, my] = [s.middle[0], s.middle[1] - s.middle[2]];
                        let off = far - (dx as f32 * (mx - x) + dy as f32 * (my - y));
                        off + round < end
                    };
                    standing_over(rock, spot, out, &fits)
                }
            };
            afoot.seen.borrow_mut().insert(key, hit);
            hit
        });
        let near = |x: i32, y: i32| {
            let i = NEAR.iter().position(|n| *n == (x, y));
            hits[i.expect("one of those looked at")]
        };
        // Earth has no stones to stand up, so it crumbles.
        let period = ROCK_PERIOD.map(f32::from);
        let own = super::surface::seed(material) ^ 0x709;
        let there = |x: i32, y: i32| {
            let q = [at[0] + x as f32 / p, at[1] + y as f32 / p];
            let n = 0.6 * noise(q[0], q[1], 0.5, period, own)
                + 0.4 * noise(q[0], q[1], 0.15, period, own ^ 3);
            let hit = near(x, y);
            hit.stone != 0 && (!hit.soft || beyond(x, y) < 0.7 * (n - 0.2))
        };
        if !there(0, 0) {
            return None;
        }
        let (mut ink, frame, up) = self.rock_ink(material, at, near);
        if up < 0.98 {
            let under = self.under(material, at, -far / slant);
            ink.step = (ink.step - overhung(under, 1.0, hits[0].stone)).max(0.0);
        }
        // No line where it goes on into the wall.
        let ends = |(x, y): (i32, i32)| beyond(x, y) > 0.0 && !there(x, y);
        if [(0, -1), (0, 1), (1, 0), (-1, 0)].into_iter().any(ends) {
            ink.step = 0.0;
        }
        Some(texel(
            &ink,
            &frame,
            up.max(0.0) * p,
            self.material(material),
        ))
    }

    /// How the top of rock breaks by the place on the map: the higher, the farther its shadow reaches down. Up to 1
    /// either way.
    pub(super) fn broken(&self, material: u16, at: [f32; 2]) -> f32 {
        let own = super::surface::seed(material) ^ 0xb40;
        let period = ROCK_PERIOD.map(f32::from);
        let n = 0.55 * noise(at[0], at[1], 0.8, period, own)
            + 0.45 * noise(at[0], at[1], 0.3, period, own ^ 3);
        ((n - 0.5) * 3.6).clamp(-1.0, 1.0)
    }

    /// How high the ground lies against rock, in tiers, `far` tiles before its foot or less than 0 on it. It is one
    /// uneven ground on both sides of the foot, so each stone goes into it where it does, not where the map has the foot.
    pub(super) fn ground_up(&self, rock: u16, at: [f32; 2], far: f32) -> f32 {
        let period = ROCK_PERIOD.map(f32::from);
        let fine = noise(at[0], at[1], 0.13, period, 0x9d1) - 0.5;
        let up = (0.05 + 0.5 * self.climbing(rock, at) + 0.1 * fine).clamp(0.0, MOST - GAP);
        // Whatever stands out farthest is in it before its strip ends.
        up + 2.4 * (far - 0.22).max(0.0)
    }

    /// Whether the ground before a wall of rock lies over what is seen of it at a place, where the wall is `up`.
    fn buried(&self, rock: u16, at: [f32; 2], far: f32, up: f32, hit: Hit) -> bool {
        // Not up into every gap between two stones.
        !hit.soft && -far < CLIMBS && hit.up.max(up - GAP) < self.ground_up(rock, at, far)
    }

    /// More than 0 where it climbs, and less the farther that is.
    pub(super) fn climbing(&self, rock: u16, at: [f32; 2]) -> f32 {
        // Earth runs out onto it instead.
        if matches!(self.wall_look(rock).form, Some(Form::Beds { .. })) {
            return -1.0;
        }
        let own = super::surface::seed(rock) ^ 0xf0a;
        let period = ROCK_PERIOD.map(f32::from);
        let n = 0.6 * noise(at[0], at[1], 0.7, period, own)
            + 0.4 * noise(at[0], at[1], 0.25, period, own ^ 3);
        n - 0.47
    }

    /// Broken pieces that lie before a wall's foot: in heaps here and there, the larger the nearer.
    fn scree(&self, b: &Before) -> Option<Texel> {
        let (material, [dx, dy], at, far) = (b.material, b.way, b.at, b.far);
        let p = self.px as f32;
        let own = super::surface::seed(material);
        let rock = if dy < 0 {
            Rock::new(0.3, 0.32, own ^ 0x5c4)
        } else {
            Rock::new(0.19, 0.16, own ^ 0x5c4)
        };
        let period = ROCK_PERIOD.map(f32::from);
        let slant = ((dx * dx + dy * dy) as f32).sqrt();
        let hits: [Hit; NEAR.len()] = core::array::from_fn(|i| {
            let (ox, oy) = NEAR[i];
            let spot = [at[0] + ox as f32 / p, at[1] + oy as f32 / p, 0.0];
            rock.look_among(spot, [0.0, 0.0, 1.0], rock.cell[2], |s| {
                // Before a wall that looks at us it is where one sees it that counts, up the picture from where it lies.
                let [x, y] = if dy < 0 {
                    s.column
                } else {
                    [s.middle[0], s.middle[1] - s.middle[2]]
                };
                let off = far + (dx as f32 * (x - at[0]) + dy as f32 * (y - at[1]));
                let heap = noise(x, y, 0.8, period, own ^ 71);
                // It fits between the wall and the end of the strip, or it is cut off straight.
                let fits = if dy < 0 {
                    let round = 0.5 * rock.cell[0] * slant;
                    let end = if dx == 0 {
                        0.97
                    } else {
                        super::band::WIDTH * slant
                    };
                    off > 0.8 * round && off + s.middle[2] + 1.1 * round < end
                } else {
                    let round = (0.62 * rock.cell[0] + 1.0 / p) * slant;
                    off > round && off + round < super::band::WIDTH * slant
                };
                (0.0..rock.cell[2]).contains(&s.middle[2])
                    && (b.keeps)([x, y], 0.62 * rock.cell[0])
                    && (dy < 0
                        || [-0.5, 0.5].iter().all(|k| {
                            let (i, j) = if dy == 0 { (0.0, *k) } else { (*k, 0.0) };
                            let side = [x + i * rock.cell[0], y + j * rock.cell[0]];
                            self.ground_up(material, side, 0.0) < 0.05
                        }))
                    && fits
                    && (dy >= 0 || off < 0.34 * slant)
                    // Of a wall that looks away from the viewer little else is seen of the foot.
                    // There they are the outline, so they lie in few heaps far apart, or they were a fence.
                    && unit(s.pile, 41)
                        < if dy < 0 {
                            (noise(x, y, 2.0, period, own ^ 73) - 0.6) * 5.0
                        } else {
                            (heap - 0.36) * 2.6 - off / slant * 1.4
                        }
                    && (dy < 0 || *b.afoot.fits.borrow_mut().entry(s.id)
                        .or_insert_with(|| rock.fits_strip(s, b.way, off, p)))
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

    /// A pixel of rock from what is seen there and around it.
    pub(super) fn rock_ink(
        &self,
        material: u16,
        at: [f32; 2],
        hit: impl Fn(i32, i32) -> Hit,
    ) -> (Ink, Frame, f32) {
        let h = hit(0, 0);
        if h.soft {
            return self.earth_ink(material, at, hit);
        }
        let p = self.px as f32;
        let own = super::surface::seed(material);
        let ramp = h.ramp.unwrap_or_else(|| self.wall_ramp(material));
        let mut step = MIDDLE + (unit(h.stone, 3) * 2.4 - 0.9).round();
        // Worn and chipped, on the stones and not over them.
        let period = ROCK_PERIOD.map(f32::from);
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
        // The upper edge of a side catches light, below the top of the stone. Where a corner is gone the two sides differ
        // enough by themselves, and a line there would look like a scratch across the wall.
        let above = hit(0, -1);
        if above.stone == h.stone && above.facing[2] > 0.75 && h.facing[2] < 0.7 {
            step += 1.0;
        }
        let behind = |x: i32, y: i32| {
            let o = hit(x, y);
            o.stone != h.stone && o.near > h.near + 0.03
        };
        if h.stone == 0 || behind(0, -1) || behind(1, 0) || behind(-1, 0) || behind(0, 1) {
            step = 0.0;
        }
        let over = h
            .ramp
            .unwrap_or_else(|| self.stones(material, at[0] * p, at[1] * p).ramp);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark under the edge of a wall ends at another depth on every stone, never in one line along all of it.
    #[test]
    fn the_dark_under_an_edge_ends_stone_by_stone() {
        for under in [0.1, 0.2, 0.3, 0.4] {
            let dark = |i| overhung(under, 1.0, hash(i, 0, 7));
            let first = dark(0);
            assert!((1..200).any(|i| dark(i) != first), "{under}");
        }
        assert_eq!(overhung(0.0, 1.0, 1), 2.0);
        assert_eq!(overhung(0.6, 1.0, 1), 0.0);
    }

    /// Over the top of a wall one sees the very stones that are at its edge, and each ends at a height of its own.
    #[test]
    fn stones_stand_over_the_top_of_a_wall() {
        let rock = Rock::new(0.6, 0.6, 7);
        let out = [0.0, 1.0, 0.0];
        let over = |x: f32, far: f32| {
            let spot = [x, 1.0, 1.0 + far];
            standing_over(&rock, spot, out, &|_| true)
        };
        let mut heights = std::collections::HashSet::new();
        let (mut same, mut all) = (0, 0);
        for i in 0..128 {
            let x = (i as f32 + 0.5) / 32.0;
            let below = rock.look_among([x, 1.0, 0.999], out, 0.06, |s| s.middle[2] <= 1.0);
            if below.stone != 0 {
                all += 1;
                same += i32::from(over(x, 0.001).stone == below.stone);
            }
            heights.insert(
                (0..40)
                    .take_while(|k| over(x, *k as f32 / 32.0).stone != 0)
                    .count(),
            );
        }
        assert!(all > 64 && same * 20 > all * 19, "{same} of {all}");
        assert!(heights.len() > 6, "{heights:?}");
        assert!(heights.iter().all(|h| *h < 40), "{heights:?}");
    }
}
