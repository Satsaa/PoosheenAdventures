//! Small things in the air. Where each one is follows from the clock alone, so nothing is stored, a moment always
//! looks the same, and a place left and come back to has not stood still.

use crate::frame::{Dot, DotShape, Light};
use content::mood::{Origin, Place, Shape};
use content::{Particle, Ref, Set};
use core_::{Point, Rng};

/// Tiles per side of the squares that air is counted in.
const CELL: i32 = 8;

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
    out: &mut Vec<Dot>,
) {
    let px = around.px() as f32;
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
        } * about(kind.hours, now.hour);
        if !place || strength <= 0.0 {
            continue;
        }
        let root = Rng::new(0).fork(name);
        // How far one can get from where it began.
        let far = |v: f32| v.abs() * (1.0 + kind.varies) * kind.life;
        let side = ((far(kind.moves.0) + kind.strays.0 + kind.spread) * px) as i32 + 8;
        let south = ((far(kind.moves.1)
            + kind.strays.0
            + kind.spread
            + kind.starts.1.max(kind.starts.0)
            + far(kind.moves.2.max(0.0)))
            * px) as i32
            + 8;
        let north = ((far(kind.moves.1) + kind.strays.0 + kind.spread) * px) as i32 + 8;
        let (a, b) = (
            Point::new(from.x - side, from.y - north),
            Point::new(to.x + side, to.y + south),
        );
        let one = Particles {
            kind,
            around,
            now,
            strength,
            from,
            to,
        };
        if matches!(kind.from, Origin::Air | Origin::Liquid) {
            let cell = CELL * around.px();
            for y in a.y.div_euclid(cell)..=b.y.div_euclid(cell) {
                for x in a.x.div_euclid(cell)..=b.x.div_euclid(cell) {
                    let mut rng = root.at(x, y);
                    let many = rng.poisson(f64::from(kind.many) * f64::from(CELL * CELL));
                    let corner = Point::new(x * cell, y * cell);
                    for i in 0..many {
                        one.air(rng.nth(i as u64), corner, cell, out);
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

struct Particles<'a> {
    kind: &'a Particle,
    around: &'a dyn Around,
    now: &'a Moment<'a>,
    strength: f32,
    from: Point,
    to: Point,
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

    fn air(&self, own: Rng, corner: Point, cell: i32, out: &mut Vec<Dot>) {
        let Some((age, phase, mut rng)) = self.life(own) else {
            return;
        };
        let at = Point::new(
            corner.x + rng.below(cell as usize) as i32,
            corner.y + rng.below(cell as usize) as i32,
        );
        let Some(g) = self.around.ground(at) else {
            return;
        };
        if self.kind.from == Origin::Liquid && !g.liquid {
            return;
        }
        self.fly(at, g.z, 0.0, age, phase, rng, out);
    }

    fn source(&self, own: Rng, s: &Source, out: &mut Vec<Dot>) {
        let Some((age, phase, mut rng)) = self.life(own) else {
            return;
        };
        let wide = f64::from(self.kind.spread * self.around.px() as f32);
        let at = Point::new(
            s.at.x + rng.range(-wide, wide) as i32,
            s.at.y + rng.range(-wide, wide) as i32 / 2,
        );
        self.fly(at, s.z, s.up as f32, age, phase, rng, out);
    }

    fn fly(
        &self,
        start: Point,
        z: i32,
        up: f32,
        age: f32,
        phase: f32,
        mut rng: Rng,
        out: &mut Vec<Dot>,
    ) {
        let k = self.kind;
        let px = self.around.px() as f32;
        let t = age * k.life;
        let mut vary = || 1.0 + (rng.unit() as f32 * 2.0 - 1.0) * k.varies;
        let speed = [k.moves.0 * vary(), k.moves.1 * vary(), k.moves.2 * vary()];
        let high = k.starts.0 + (k.starts.1 - k.starts.0) * rng.unit() as f32;
        let round = |turns: f64, ahead: f32| {
            libm::sin(std::f64::consts::TAU * (turns * self.now.seconds + f64::from(ahead))) as f32
        };
        let stray = k.strays.0 * round(f64::from(k.strays.1), phase);
        let stray_y = k.strays.0 * 0.5 * round(f64::from(k.strays.1) * 0.7, phase * 3.7);
        let rise = up + (high + speed[2] * t - k.falls * t * t * 0.5) * px;
        let x = start.x + libm::floorf((speed[0] * t + stray) * px) as i32;
        let y = start.y + libm::floorf((speed[1] * t + stray_y) * px) as i32;
        let mut shape = match k.shape {
            Shape::Dot => DotShape::Block(1, 1),
            Shape::Spark => DotShape::Spark,
            Shape::Streak(n) => DotShape::Streak(n, (speed[0] / px.max(1.0) * px * 0.9) as i8),
            // Turned over about three times a second.
            Shape::Flake | Shape::Leaf => {
                let turn = libm::floor(self.now.seconds * 3.0 + f64::from(phase) * 7.0) as i64 & 3;
                let (w, h) = [(2, 1), (1, 1), (1, 2), (2, 2)][turn as usize];
                let by = if k.shape == Shape::Leaf { 2 } else { 1 };
                DotShape::Block(w * by, h * by)
            }
            Shape::Gust(n) => DotShape::Block(n, 1),
        };
        let mut rise = rise;
        if rise < 0.0 {
            // What falls hard leaves a mark for a moment where it lands.
            let since = rise / (speed[2] * px).min(-0.001);
            if !matches!(k.shape, Shape::Streak(_)) || since > 0.1 {
                return;
            }
            shape = DotShape::Block(if since > 0.05 { 3 } else { 1 }, 1);
            rise = 0.0;
        }
        let up = rise as i32;
        if x < self.from.x - 8
            || x > self.to.x + 8
            || y - up < self.from.y - 16
            || y - up > self.to.y + 16
        {
            return;
        }
        if k.blinks > 0.0 && round(f64::from(k.blinks), phase * 5.3) < 0.1 {
            return;
        }
        let i = ((age * k.colors.len() as f32) as usize).min(k.colors.len() - 1);
        let c = k.colors[i];
        let l = self.now.light;
        let color = [16, 8, 0].map(|s| c >> s & 255);
        let color = std::array::from_fn(|i| {
            let lit = (l.sky[i] * l.sky_power + l.sun[i] * l.sun_power * 0.6).min(1.0);
            (color[i] as f32 * (lit + (1.0 - lit) * k.glows)) as u8
        });
        // Fades in and out in two steps rather than popping.
        let cover = if (0.1..0.9).contains(&age) { 1.0 } else { 0.5 };
        out.push(Dot {
            at: Point::new(x, y),
            z,
            up,
            color,
            cover: cover
                * match k.shape {
                    Shape::Streak(_) => 0.55,
                    Shape::Gust(_) => 0.45,
                    _ => 0.95,
                },
            glow: if k.shape == Shape::Spark { 0.8 } else { 0.0 },
            emits: ((k.glows - 0.4) / 0.6).max(0.0),
            shape,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_go_round_midnight() {
        assert_eq!(about(Some((20.0, 5.0)), 0.0), 1.0);
        assert_eq!(about(Some((20.0, 5.0)), 12.0), 0.0);
        assert_eq!(about(Some((20.0, 5.0)), 20.25), 0.5);
        assert_eq!(about(None, 3.0), 1.0);
    }
}
