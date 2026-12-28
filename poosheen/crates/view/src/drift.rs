//! Small things in the air. Where each one is follows from the clock alone, so nothing is stored, a moment always
//! looks the same, and a place left and come back to has not stood still.

use crate::frame::{Dot, DotShape, Lamp, Light, Spell};
use content::mood::{Origin, Place, Shape, Shine};
use content::{Particle, Ref, Set, Thing};
use core_::{Point, Rng};
use std::sync::Arc;

/// Tiles per side of the squares that air is counted in, when there is enough in it.
const CELL: i32 = 8;

/// The same for something so rare. Each belongs to its square and comes back somewhere in it, so with fewer than a few
/// in one, some places would have a falling star every few seconds and most never one.
fn field(many: f32) -> i32 {
    let mut side = CELL;
    while side < 64 && many * ((side * side) as f32) < 4.0 {
        side *= 2;
    }
    side
}

/// What the ground is at a spot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ground {
    pub z: i32,
    pub liquid: bool,
}

/// Something particles come from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Source {
    pub at: Point,
    pub z: i32,
    /// How high above its ground they start, on top of what the particle says.
    pub up: i32,
    pub seed: u64,
}

/// A mark that particles come from, such as a fire.
#[derive(Clone, PartialEq, Debug)]
pub struct Blaze {
    pub from: Source,
    /// The word its particles go by.
    pub sheds: Option<Arc<str>>,
    /// Half its width in pixels.
    pub half: f32,
    /// Its height, for a beam of light rather than a fire.
    pub beam: Option<f32>,
    pub colors: [[u8; 4]; 8],
}

/// The place particles are asked for.
pub trait Around {
    fn px(&self) -> i32;
    fn ground(&self, at: Point) -> Option<Ground>;
    /// All origins of a sort that lie in a box of pixels.
    fn sources(&self, of: &Origin, from: Point, to: Point, out: &mut Vec<Source>);
    fn open_sky(&self) -> bool;
}

pub struct Moment<'a> {
    pub seconds: f64,
    pub hour: f32,
    pub light: &'a Light,
    /// What moods bring, with their strength.
    pub brought: &'a [(Ref<Particle>, f32)],
    /// How strong each magic is that is here.
    pub spells: &'a [Spell],
    /// Whatever burns in view.
    pub fires: &'a [Blaze],
    /// How many there are of all there could be, 0 to 1. Fires have all of theirs: without, they would not be there.
    pub share: f32,
    /// Nothing but this one, to look at it by itself.
    pub only: Option<Ref<Particle>>,
}

/// A thing in the air.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flying {
    pub thing: Ref<Thing>,
    /// The spot on the map it is over, the height of the ground there, and its own above that.
    pub at: Point,
    pub z: i32,
    pub up: i32,
    pub seed: u64,
}

/// What comes of all particles.
#[derive(Default)]
pub struct Air {
    pub dots: Vec<Dot>,
    pub lamps: Vec<Lamp>,
    pub flying: Vec<Flying>,
}

impl Air {
    pub fn clear(&mut self) {
        self.dots.clear();
        self.lamps.clear();
        self.flying.clear();
    }
}

/// How much of a particle is about, 0 to 1, given its hours. Comes and goes over half an hour.
fn about(hours: Option<(f32, f32)>, hour: f32) -> f32 {
    let Some((from, to)) = hours else { return 1.0 };
    let long = (to - from).rem_euclid(24.0);
    let since = (hour - from).rem_euclid(24.0);
    if since > long {
        return 0.0;
    }
    (since.min(long - since) * 2.0).min(1.0)
}

/// Adds the particles seen in a box of world pixels.
pub fn drift(
    kinds: &Set<Particle>,
    around: &dyn Around,
    now: &Moment,
    from: Point,
    to: Point,
    out: &mut Air,
) {
    let px = around.px() as f32;
    for (b, high) in now.fires.iter().filter_map(|b| Some((b, b.beam?))) {
        let [r, g, blue, _] = b.colors[5];
        out.dots.push(Dot {
            at: b.from.at,
            z: b.from.z,
            up: b.from.up,
            color: [r, g, blue],
            cover: 0.6,
            glow: 1.0,
            emits: 0.6,
            shape: DotShape::Beam(
                b.half.round().min(120.0) as u8,
                high.round().min(250.0) as u8,
            ),
        });
    }
    let mut sources = Vec::new();
    for (r, name, kind) in kinds.iter() {
        let place = match kind.place {
            Place::Any => true,
            Place::Sky => around.open_sky(),
            Place::Under => !around.open_sky(),
        };
        let strength = if kind.brought {
            now.brought
                .iter()
                .filter(|b| b.0 == r)
                .map(|b| b.1)
                .fold(0.0, f32::max)
        } else {
            1.0
        } * about(kind.hours, now.hour)
            * kind.of.map_or(1.0, |m| {
                if now.only.is_some() {
                    1.0
                } else {
                    now.spells.get(usize::from(m.index)).map_or(0.0, |s| s.much)
                }
            });
        let burns = match &kind.from {
            Origin::Mark(word) => Some(word.0.as_str()),
            _ => None,
        };
        let strength = strength * if burns.is_some() { 1.0 } else { now.share };
        let alone = kind.from == Origin::Others;
        let other = now.only.is_some_and(|o| o != r);
        if other || alone || !place || strength <= 0.0 {
            continue;
        }
        let root = Rng::new(0).fork(name);
        if let Some(word) = burns {
            for b in now
                .fires
                .iter()
                .filter(|b| b.sheds.as_deref() == Some(word))
            {
                let one = Particles {
                    kinds,
                    kind,
                    around,
                    now,
                    strength,
                    from,
                    to,
                    unit: b.half,
                    colors: (!kind.tones.is_empty()).then_some(&b.colors),
                    left: false,
                };
                // By what burns alone, as it may walk about.
                let rng = root.nth(b.from.seed);
                // By the room it fills, as its particles are small however great it is.
                let share = (b.half * 2.0 / px).powi(2).clamp(0.05, 4.0);
                let many = (kind.many * share).ceil() as u64;
                let first = out.dots.len();
                let mut ages = Vec::new();
                for i in 0..many {
                    let before = out.dots.len();
                    if let Some(age) = one.source(rng.nth(i), &b.from, out) {
                        ages.extend(out.dots[before..].iter().map(|d| (age, *d)));
                    }
                }
                // The young and hot ones over the rest.
                ages.sort_by(|a, b| b.0.total_cmp(&a.0));
                out.dots.truncate(first);
                out.dots.extend(ages.iter().map(|a| a.1));
            }
            continue;
        }
        // How far one can get from where it began.
        let far = |v: f32| v.abs() * (1.0 + kind.varies) * kind.life;
        // And how far beyond that one still sees of it: its light, its picture, or what it leaves behind.
        let leaves = kind.trails.iter().map(|t| &kinds[t.0]);
        let leaves = leaves.chain(kind.lands.iter().map(|l| &kinds[l.0]));
        let leaves = leaves.map(|k| {
            let (e, s, u) = k.moves;
            k.spread + k.strays.0 + e.abs().max(s.abs()).max(u.abs()) * 2.0 * k.life
        });
        let more = leaves
            .chain(kind.light.map(|l| l.reach))
            .chain(kind.carries.map(|_| 2.0))
            .fold(0.0, f32::max);
        let side = ((far(kind.moves.0) + kind.strays.0 + kind.spread + more) * px) as i32 + 16;
        let south = ((far(kind.moves.1)
            + kind.strays.0
            + kind.spread
            + kind.starts.1.max(kind.starts.0)
            + far(kind.moves.2.max(0.0))
            + more)
            * px) as i32
            + 16;
        let north = ((far(kind.moves.1) + kind.strays.0 + kind.spread + more) * px) as i32 + 8;
        let (a, b) = (
            Point::new(from.x - side, from.y - north),
            Point::new(to.x + side, to.y + south),
        );
        let one = Particles {
            kinds,
            kind,
            around,
            now,
            strength,
            from,
            to,
            unit: px,
            colors: None,
            left: false,
        };
        if matches!(kind.from, Origin::Air | Origin::Liquid) {
            let tiles = field(kind.many);
            let cell = tiles * around.px();
            for y in a.y.div_euclid(cell)..=b.y.div_euclid(cell) {
                for x in a.x.div_euclid(cell)..=b.x.div_euclid(cell) {
                    let mut rng = root.at(x, y);
                    let many = rng.poisson(f64::from(kind.many) * f64::from(tiles * tiles));
                    let corner = Point::new(x * cell, y * cell);
                    for i in 0..many {
                        one.air(rng.nth(i as u64), (corner, cell), (a, b), out);
                    }
                }
            }
        } else {
            sources.clear();
            around.sources(&kind.from, a, b, &mut sources);
            for s in &sources {
                let mut rng = root.nth(s.seed).at(s.at.x, s.at.y);
                let many = rng.poisson(f64::from(kind.many));
                for i in 0..many {
                    one.source(rng.nth(i as u64), s, out);
                }
            }
        }
    }
}

/// What flies up where lightning came down so many seconds ago.
pub fn thrown(
    kinds: &Set<Particle>,
    around: &dyn Around,
    now: &Moment,
    (what, many): (Ref<Particle>, f32),
    (at, z, since, rng): (Point, i32, f32, Rng),
    out: &mut Air,
) {
    let one = Particles {
        kinds,
        kind: &kinds[what],
        around,
        now,
        strength: 1.0,
        from: Point::new(i32::MIN / 2, i32::MIN / 2),
        to: Point::new(i32::MAX / 2, i32::MAX / 2),
        unit: around.px() as f32,
        colors: None,
        left: false,
    };
    one.burst(what, many, 0.1, &Spot { at, z, up: 0.0 }, since, rng, out);
}

/// Where something is just now.
struct Spot {
    at: Point,
    z: i32,
    up: f32,
}

/// How something flies: all that was drawn for it.
struct Flight {
    start: Point,
    off: (f32, f32),
    z: i32,
    up: f32,
    speed: [f32; 3],
    high: f32,
    phase: f32,
}

struct Particles<'a> {
    kinds: &'a Set<Particle>,
    kind: &'a Particle,
    around: &'a dyn Around,
    now: &'a Moment<'a>,
    strength: f32,
    from: Point,
    to: Point,
    /// Pixels per unit of length.
    unit: f32,
    /// Of what burns.
    colors: Option<&'a [[u8; 4]; 8]>,
    /// Another left it behind, so it leaves nothing itself and there is no end of them.
    left: bool,
}

impl Particles<'_> {
    /// Its life now: how far along, and the draws that belong to this life of it.
    fn life(&self, mut own: Rng) -> Option<(f32, f32, Rng)> {
        let start = own.unit();
        if own.unit() as f32 >= self.strength {
            return None;
        }
        let t = self.now.seconds / f64::from(self.kind.life) + start;
        let lives = libm::floor(t);
        Some((
            (t - lives) as f32,
            own.unit() as f32,
            own.nth(lives as i64 as u64),
        ))
    }

    fn air(
        &self,
        own: Rng,
        (corner, cell): (Point, i32),
        (from, to): (Point, Point),
        out: &mut Air,
    ) {
        let Some((age, phase, mut rng)) = self.life(own) else {
            return;
        };
        let at = Point::new(
            corner.x + rng.below(cell as usize) as i32,
            corner.y + rng.below(cell as usize) as i32,
        );
        if at.x < from.x || at.y < from.y || at.x > to.x || at.y > to.y {
            return;
        }
        let Some(g) = self.around.ground(at) else {
            return;
        };
        if self.kind.from == Origin::Liquid && !g.liquid {
            return;
        }
        self.fly(at, (0.0, 0.0), g.z, 0.0, age, phase, rng, out);
    }

    /// Answers how far along it is, if it is about.
    fn source(&self, own: Rng, s: &Source, out: &mut Air) -> Option<f32> {
        let (age, phase, mut rng) = self.life(own)?;
        let wide = f64::from(self.kind.spread * self.unit);
        let off = (
            rng.range(-wide, wide) as f32,
            rng.range(-wide, wide) as f32 * 0.5,
        );
        self.fly(s.at, off, s.z, s.up as f32, age, phase, rng, out);
        Some(age)
    }

    /// Where it is so many seconds after it began, and how high above its ground in pixels, less than 0 for one that
    /// would be under it.
    fn spot(&self, f: &Flight, t: f32, ago: f32) -> (Point, f32) {
        let (k, px) = (self.kind, self.unit);
        let left = 1.0 - k.gathers * (t / k.life);
        let off = if k.turns == 0.0 {
            f.off
        } else {
            // Round on the ground, which is seen at a slant.
            let (sin, cos) = libm::sincosf(std::f32::consts::TAU * k.turns * t);
            let (x, y) = (f.off.0, f.off.1 * 2.0);
            (x * cos - y * sin, (x * sin + y * cos) * 0.5)
        };
        let stray = k.strays.0 * self.round(f64::from(k.strays.1), f.phase, ago);
        let stray_y =
            k.strays.0 * 0.5 * self.round(f64::from(k.strays.1) * 0.7, f.phase * 3.7, ago);
        let rise = f.up + (f.high + f.speed[2] * t - k.falls * t * t * 0.5) * px;
        let x = libm::floorf(off.0 * left + (f.speed[0] * t + stray) * px) as i32;
        let y = libm::floorf(off.1 * left + (f.speed[1] * t + stray_y) * px) as i32;
        (Point::new(f.start.x + x, f.start.y + y), rise)
    }

    /// Something that goes round so many times a second, as it was a while ago.
    fn round(&self, turns: f64, ahead: f32, ago: f32) -> f32 {
        let now = self.now.seconds - f64::from(ago);
        libm::sin(std::f64::consts::TAU * (turns * now + f64::from(ahead))) as f32
    }

    /// When it meets the ground, if it does.
    fn meets(&self, f: &Flight) -> Option<f32> {
        let (high, up, falls) = (f.up / self.unit + f.high, f.speed[2], self.kind.falls);
        let t = if falls > 0.0 {
            (up + (up * up + 2.0 * falls * high.max(0.0)).sqrt()) / falls
        } else if up < 0.0 {
            -high.max(0.0) / up
        } else {
            return None;
        };
        (t < self.kind.life).then_some(t)
    }

    /// The same air, for something that another sheds.
    fn others(&self, what: Ref<Particle>) -> Particles<'_> {
        Particles {
            kind: &self.kinds[what],
            unit: self.around.px() as f32,
            strength: 1.0,
            colors: None,
            left: true,
            ..*self
        }
    }

    /// One that another left behind at a spot some time ago.
    fn left(&self, spot: &Spot, t: f32, mut rng: Rng, out: &mut Air) {
        if t < 0.0 || t >= self.kind.life {
            return;
        }
        let wide = f64::from(self.kind.spread * self.unit);
        // Evenly on a disc, or many of them at once would show as a square.
        let far = wide * libm::sqrt(rng.unit());
        let way = rng.range(0.0, std::f64::consts::TAU);
        let off = (
            (libm::cos(way) * far) as f32,
            (libm::sin(way) * far) as f32 * 0.5,
        );
        let phase = rng.unit() as f32;
        self.fly(
            spot.at,
            off,
            spot.z,
            spot.up,
            t / self.kind.life,
            phase,
            rng,
            out,
        );
    }

    /// Many of them, let go over some seconds from a moment on, most of them at first.
    fn burst(
        &self,
        what: Ref<Particle>,
        many: f32,
        over: f32,
        spot: &Spot,
        since: f32,
        rng: Rng,
        out: &mut Air,
    ) {
        let one = self.others(what);
        for i in 0..many.round().max(0.0) as u64 {
            let mut own = rng.nth(i);
            let begins = own.unit() as f32;
            one.left(spot, since - begins * begins * over, own, out);
        }
    }

    /// What it leaves behind and throws up, its light, and what is seen in its place.
    fn sheds(&self, f: &Flight, t: f32, rng: Rng, out: &mut Air) {
        let k = self.kind;
        let ground = self.meets(f);
        let flies = ground.map_or(t, |g| g.min(t));
        for (n, (what, each)) in k.trails.iter().enumerate() {
            let one = self.others(*what);
            let rng = rng.fork("trail").nth(n as u64);
            // Only those that are still about.
            let first = ((t - one.kind.life).max(0.0) * each).ceil() as u64;
            for i in first..=(flies * each) as u64 {
                let born = i as f32 / each;
                let (at, up) = self.spot(f, born, t - born);
                if up >= 0.0 {
                    one.left(&Spot { at, z: f.z, up }, t - born, rng.nth(i), out);
                }
            }
        }
        if let Some(g) = ground.filter(|g| t >= *g) {
            let (at, _) = self.spot(f, g, t - g);
            for (n, (what, many, over)) in k.lands.iter().enumerate() {
                let rng = rng.fork("lands").nth(n as u64);
                let spot = Spot {
                    at,
                    z: f.z,
                    up: 0.0,
                };
                self.burst(*what, *many, *over, &spot, t - g, rng, out);
            }
        }
        if ground.is_some_and(|g| t >= g) && k.lands.is_empty() {
            return;
        }
        let (at, up) = self.spot(f, flies, t - flies);
        let up = up.max(0.0);
        let far = |l: &Shine| {
            let r = (l.reach * self.unit) as i32;
            let (x, y) = (at.x, at.y - up as i32);
            x < self.from.x - r || x > self.to.x + r || y < self.from.y - r || at.y > self.to.y + r
        };
        if let Some(l) = k.light.filter(|l| !far(l)) {
            // It comes and goes softly, and is brightest where it comes down.
            let mut power = (t / 0.3)
                .min((k.life - t) / (k.life * 0.25))
                .clamp(0.0, 1.0);
            if let Some(g) = ground.filter(|g| t >= *g) {
                let since = t - g;
                power *= 0.45 + 1.1 * (1.0 - since / 0.4).max(0.0);
                power *= 1.0 - since / (k.life - g);
            }
            out.lamps.push(Lamp {
                at,
                z: f.z,
                up: up as i32 + self.unit as i32 / 4,
                reach: l.reach * self.unit,
                steady: l.reach * self.unit,
                color: [16, 8, 0].map(|s| (l.color >> s & 255) as f32 / 255.0),
                power: l.power * power * self.strength,
                moves: true,
                before: 0,
            });
        }
        if let Some((thing, until)) = k.carries
            && t < until * k.life
        {
            out.flying.push(Flying {
                thing,
                at,
                z: f.z,
                up: up as i32,
                seed: rng.fork("carries").next_u64(),
            });
        }
    }

    fn fly(
        &self,
        start: Point,
        off: (f32, f32),
        z: i32,
        up: f32,
        age: f32,
        phase: f32,
        mut rng: Rng,
        out: &mut Air,
    ) {
        let k = self.kind;
        let px = self.unit;
        let t = age * k.life;
        let mut vary = || 1.0 + (rng.unit() as f32 * 2.0 - 1.0) * k.varies;
        let speed = [k.moves.0 * vary(), k.moves.1 * vary(), k.moves.2 * vary()];
        let high = k.starts.0 + (k.starts.1 - k.starts.0) * rng.unit() as f32;
        let flight = Flight {
            start,
            off,
            z,
            up,
            speed,
            high,
            phase,
        };
        let more = k.light.is_some() || k.carries.is_some();
        if !self.left && (more || !k.trails.is_empty() || !k.lands.is_empty()) {
            self.sheds(&flight, t, rng, out);
        }
        // Its picture is seen in its place.
        if k.carries.is_some_and(|c| age < c.1) {
            return;
        }
        let (Point { x, y }, rise) = self.spot(&flight, t, 0.0);
        let mut shape = match k.shape {
            Shape::Dot => DotShape::Row(1),
            Shape::Spark => DotShape::Spark,
            Shape::Streak(n) => streak(n, (speed[0], speed[1] - speed[2] + k.falls * t)),
            // Turned over about three times a second.
            Shape::Flake => {
                let turn = libm::floor(self.now.seconds * 3.0 + f64::from(phase) * 7.0) as i64 & 3;
                let (east, south) = [(2, 0), (2, 2), (0, 2), (-2, 2)][turn as usize];
                DotShape::Flake(east, south)
            }
            Shape::Fleck(from, to) => {
                let (from, to) = (f32::from(from), f32::from(to));
                let side = from + (to - from) * age + phase - 0.5;
                DotShape::Fleck(side.round().clamp(1.0, f32::from(Shape::MOST)) as u8)
            }
            Shape::Puff(from, to) => {
                let (from, to) = (f32::from(from), f32::from(to));
                // Opens fast at first, and no two alike.
                let side = (from + (to - from) * age.sqrt()) * (0.85 + 0.3 * phase);
                let finer = self.around.px() as f32 / 32.0;
                let most = f32::from(Shape::PUFF) * finer.clamp(1.0, 7.0);
                DotShape::Puff(
                    (side * finer).round().clamp(3.0, most) as u8,
                    (phase * 255.0) as u8,
                )
            }
        };
        let mut rise = rise;
        if rise < 0.0 {
            // What falls hard leaves a mark for a moment where it lands.
            let since = rise / (speed[2] * px).min(-0.001);
            if !matches!(k.shape, Shape::Streak(_)) || since > 0.1 {
                return;
            }
            shape = if since > 0.05 {
                DotShape::Flake(2, 0)
            } else {
                DotShape::Row(1)
            };
            rise = 0.0;
        }
        let up = rise as i32;
        if x < self.from.x - 16
            || x > self.to.x + 16
            || y - up < self.from.y - 16
            || y - up > self.to.y + 16
        {
            return;
        }
        if k.blinks > 0.0 && self.round(f64::from(k.blinks), phase * 5.3, 0.0) < 0.1 {
            return;
        }
        // What is made of many is not all of one color at one height, and a flame is cooler toward its sides.
        let ahead = if matches!(k.shape, Shape::Fleck(..)) {
            let side = off.0.abs() / (k.spread * px).max(1.0);
            (phase - 0.5) * 0.3
                + if matches!(k.from, Origin::Mark(_)) {
                    side * 0.35 - 0.08
                } else {
                    0.0
                }
        } else {
            0.0
        };
        let pick = |n: usize| (((age + ahead).max(0.0) * n as f32) as usize).min(n - 1);
        let l = self.now.light;
        let color = match self.colors {
            Some(ramp) => {
                let c = ramp[usize::from(k.tones[pick(k.tones.len())]).min(6)];
                [c[0], c[1], c[2]].map(u32::from)
            }
            None => {
                let c = k.colors[pick(k.colors.len())];
                [16, 8, 0].map(|s| c >> s & 255)
            }
        };
        let color = std::array::from_fn(|i| {
            let lit = (l.sky[i] * l.sky_power + l.sun[i] * l.sun_power * 0.6).min(1.0);
            (color[i] as f32 * (lit + (1.0 - lit) * k.glows)) as u8
        });
        // Fades in and out in two steps rather than popping.
        let cover = if matches!(k.shape, Shape::Puff(..)) {
            // Thins out for most of its way.
            (0.6 + age / 0.2).min((1.0 - age) / 0.75).clamp(0.0, 1.0)
        } else if (0.1..0.9).contains(&age) {
            1.0
        } else {
            0.5
        };
        out.dots.push(Dot {
            at: Point::new(x, y),
            z,
            up,
            color,
            cover: cover
                * match k.shape {
                    Shape::Streak(_) => 0.55,
                    _ => 0.95,
                },
            glow: if k.shape == Shape::Spark { 0.8 } else { 0.0 },
            emits: ((k.glows - 0.4) / 0.6).max(0.0),
            shape,
        });
    }
}

/// A line so many pixels long that lies along the way something goes on the picture, east and south.
fn streak(long: u8, (x, y): (f32, f32)) -> DotShape {
    let most = x.abs().max(y.abs());
    if most == 0.0 {
        return DotShape::Row(1);
    }
    let side = |v: f32| (v / most * f32::from(long.clamp(1, 127))).round() as i8;
    DotShape::Streak(side(x), side(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever is drawn as a line lies along its way on the picture, with its head in front.
    #[test]
    fn streaks_lie_along_their_flight() {
        let c = content::Content::embedded().unwrap();
        let mut tried = 0;
        for (_, name, k) in c.particles.iter() {
            let Shape::Streak(n) = k.shape else { continue };
            let (x, y) = (k.moves.0, k.moves.1 - k.moves.2);
            let DotShape::Streak(east, south) = streak(n, (x, y)) else {
                panic!("{name} does not move");
            };
            let long = f32::from(east).hypot(f32::from(south));
            // Both by how far the head is ahead and by how far it is off the way.
            let (along, off) = (
                (f32::from(east) * x + f32::from(south) * y) / x.hypot(y),
                (f32::from(east) * y - f32::from(south) * x).abs() / x.hypot(y),
            );
            assert!(along > 0.9 * long && off <= 0.6, "{name}: {east}, {south}");
            assert_eq!(
                DotShape::line(east, south).count(),
                usize::from(n),
                "{name}"
            );
            tried += 1;
        }
        assert!(tried > 5);
    }

    /// Nothing in the air is a bar of one color.
    #[test]
    fn nothing_that_drifts_is_a_plain_bar() {
        let c = content::Content::embedded().unwrap();
        let mut flakes = 0;
        for (mood, name, m) in c.moods.iter() {
            for i in 0..if m.brings.is_empty() { 0 } else { 5 } {
                for d in seen(&c, mood, f64::from(i) * 0.37, (960, 540)).dots {
                    match d.shape {
                        DotShape::Row(n) | DotShape::Post(n) => assert_eq!(n, 1, "{name}"),
                        DotShape::Flake(..) => flakes += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(flakes > 0);
    }

    #[test]
    fn hours_go_round_midnight() {
        assert_eq!(about(Some((20.0, 5.0)), 0.0), 1.0);
        assert_eq!(about(Some((20.0, 5.0)), 12.0), 0.0);
        assert_eq!(about(Some((20.0, 5.0)), 20.25), 0.5);
        assert_eq!(about(None, 3.0), 1.0);
    }

    /// Level land without end, with a tree on every eighth tile each way.
    struct Field;

    const PX: i32 = 32;

    impl Around for Field {
        fn px(&self) -> i32 {
            PX
        }
        fn ground(&self, _: Point) -> Option<Ground> {
            Some(Ground {
                z: 0,
                liquid: false,
            })
        }
        fn sources(&self, of: &Origin, from: Point, to: Point, out: &mut Vec<Source>) {
            if !matches!(of, Origin::Things(_) | Origin::Chimneys) {
                return;
            }
            let side = 8 * PX;
            for y in from.y.div_euclid(side)..=to.y.div_euclid(side) {
                for x in from.x.div_euclid(side)..=to.x.div_euclid(side) {
                    out.push(Source {
                        at: Point::new(x * side, y * side),
                        z: 0,
                        up: 0,
                        seed: 1,
                    });
                }
            }
        }
        fn open_sky(&self) -> bool {
            true
        }
    }

    fn seen(c: &content::Content, mood: Ref<content::Mood>, seconds: f64, size: (i32, i32)) -> Air {
        let events = [(mood, 1.0)];
        let light = crate::mood::light(&c.moods, content::mood::Over::Sky, 23.0, &events);
        let now = Moment {
            seconds,
            hour: 23.0,
            light: &light,
            brought: &c.moods[mood].brings,
            fires: &[],
            spells: &[],
            share: 1.0,
            only: None,
        };
        let mut out = Air::default();
        let to = Point::new(size.0, size.1);
        drift(&c.particles, &Field, &now, Point::new(0, 0), to, &mut out);
        out
    }

    /// Smoke is a few soft puffs, never a swarm of specks.
    #[test]
    fn a_chimney_smokes_quietly() {
        let c = content::Content::embedded().unwrap();
        let (r, _, kind) = c
            .particles
            .iter()
            .find(|k| k.2.from == Origin::Chimneys)
            .unwrap();
        assert!(matches!(kind.shape, Shape::Puff(..)));
        let now = Moment {
            seconds: 5.0,
            hour: 12.0,
            light: &crate::mood::light(&c.moods, content::mood::Over::Sky, 12.0, &[]),
            brought: &[],
            fires: &[],
            spells: &[],
            share: 1.0,
            only: Some(r),
        };
        let mut out = Air::default();
        let side = 4 * 8 * PX - 1;
        drift(
            &c.particles,
            &Field,
            &now,
            Point::new(0, 0),
            Point::new(side, side),
            &mut out,
        );
        // Four by four chimneys, and those just out of view.
        assert!((16..500).contains(&out.dots.len()), "{}", out.dots.len());
    }

    /// What is seen of a mood at once has to be drawn at once, and the lamps in it are the dearest.
    #[test]
    fn no_mood_brings_too_much() {
        let c = content::Content::embedded().unwrap();
        for (mood, name, m) in c.moods.iter() {
            for i in 0..if m.brings.is_empty() { 0 } else { 40 } {
                let air = seen(&c, mood, f64::from(i) * 0.37, (960, 540));
                let (dots, lamps) = (air.dots.len(), air.lamps.len());
                assert!(
                    dots < 6000 && lamps < 40,
                    "{name}: {dots} dots, {lamps} lamps"
                );
            }
        }
    }

    /// Whatever comes down leaves its light on the ground until it is gone, and lies still meanwhile.
    #[test]
    fn what_lands_stays_where_it_is() {
        let c = content::Content::embedded().unwrap();
        for (r, name, kind) in c.particles.iter() {
            let Some(light) = kind.light.filter(|_| !kind.lands.is_empty()) else {
                continue;
            };
            let light_of = |age: f32| {
                let seconds = f64::from(age * kind.life);
                let now = Moment {
                    seconds,
                    hour: 0.0,
                    light: &crate::mood::light(&c.moods, content::mood::Over::Sky, 0.0, &[]),
                    brought: &[],
                    fires: &[],
                    spells: &[],
                    share: 1.0,
                    only: None,
                };
                let mut out = Air::default();
                let one = Particles {
                    kinds: &c.particles,
                    kind,
                    around: &Field,
                    now: &now,
                    strength: 1.0,
                    from: Point::new(-9000, -9000),
                    to: Point::new(9000, 9000),
                    unit: PX as f32,
                    colors: None,
                    left: false,
                };
                let at = Point::new(0, 0);
                one.fly(at, (0.0, 0.0), 0, 0.0, age, 0.3, Rng::new(5), &mut out);
                assert_eq!(out.lamps.len(), 1, "{name} {r:?}");
                (out.lamps[0], out.dots.len())
            };
            assert!(light_of(0.05).0.up > PX, "{name} begins in the air");
            let (at_half, dots) = light_of(0.5);
            let late = light_of(0.9).0;
            assert_eq!(at_half.at, late.at, "{name}");
            assert!(late.power < at_half.power && at_half.power < light.power);
            assert!(dots > 10, "{name} glows on");
        }
    }
}
