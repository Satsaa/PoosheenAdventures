//! Walkable openings in curtain walls. Street gates have a pair of hinged timber leaves.
//! The smaller posterns have only their stone surrounds. In a breach whole stones have fallen from the courses.

use super::look::plain;
use super::{House, Kind, Slab};
use crate::noise::{hash, unit};
use crate::paint::{Ink, MIDDLE};
use content::Head;
use core_::{Opening, Stand};

/// A vertical through the opening, measured in pixels from its middle and from the viewer's side.
#[derive(Clone, Copy)]
pub(super) struct Portal {
    kind: Opening,
    seed: u32,
    px: f32,
    off: f32,
    deep: f32,
    half: f32,
    spring: f32,
    bend: f32,
    pub high: i32,
}

impl House<'_> {
    pub(super) fn portal(&self, x: f32, y: f32) -> Option<Portal> {
        if self.b.stands.is_empty() {
            return None;
        }
        let p = self.px;
        let tile = |v: f32| (v / p).floor() as i32;
        let s = self.b.stand(tile(x), tile(y));
        let g = s.gate.filter(|gate| gate.row)?;
        let local = |v: f32| v - tile(v) as f32 * p;
        let deep = p - local(y);
        let span = f32::from(g.wide.max(1)) * p;
        let off = local(x) + f32::from(g.at) * p - 0.5 * span;
        let pier = if g.kind.freestanding() { 0.22 } else { 0.16 };
        let half = span * 0.5 - (pier * p).round();
        // Below the lowest tread where stairs happen to pass overhead.
        let walk = s.walk[0].min(s.walk[1]) - s.ground[0].max(s.ground[1]);
        let ceiling = self.storey.min(f32::from(walk) * p / Stand::PARTS as f32);
        let top = (ceiling - 0.18 * p).round().max(1.0);
        let bend = match self.choice.gate.head {
            Head::Square => 0.0,
            Head::Arched => 0.37,
            Head::Round => 0.52,
        };
        let bend = (p * bend).round().min(half).min(top * 0.5);
        let spring = top - bend;
        let inside = off.abs() < half;
        let seed = self.b.seed;
        let high = if g.kind == Opening::Breach {
            // A crawl space beneath several sound courses, even on a low walk.
            breach(off, p, seed).min(top)
        } else if inside {
            spring + bend * (1.0 - (off / half).powi(2)).sqrt()
        } else {
            0.0
        };
        Some(Portal {
            kind: g.kind,
            seed,
            px: p,
            off,
            deep,
            half,
            spring,
            bend,
            high: high.round() as i32,
        })
    }

    /// The pair has matching boards, two forged straps apiece and bright rivets.
    pub(super) fn door_leaf(&self, x: f32, y: f32, z: i32) -> Ink {
        let wood = self.choice.gate.ramp.index;
        let metal = self.choice.gate.knob.index;
        let Some(g) = self.portal(x, y) else {
            return plain(wood, MIDDLE);
        };
        let p = self.px;
        let (u, length) = g.leaf();
        let board = (0.15 * p).round().max(3.0);
        let edge = u.rem_euclid(board).floor() as i32;
        let end = u < 1.5 || u >= length - 1.5;
        if u >= length - 1.0 {
            return plain(wood, if g.off < 0.0 { 0.0 } else { 4.0 });
        }
        let thick = (0.08 * p).round().max(2.0) as i32;
        for at in [0.19, 0.70] {
            let from = z - (at * g.spring).round() as i32;
            if (0..thick).contains(&from) {
                let rivet = edge == 1 && from == thick / 2;
                return plain(
                    metal,
                    if rivet {
                        5.0
                    } else if from == 0 {
                        0.0
                    } else {
                        1.0
                    },
                );
            }
        }
        let stud = (length - u - 0.15 * p).hypot(z as f32 - 0.43 * g.spring);
        if stud < (0.092 * p).max(1.0) {
            let ring = if stud < 0.035 * p {
                0.0
            } else if stud < 0.07 * p {
                5.0
            } else {
                1.0
            };
            return plain(metal, ring);
        }
        let grain = unit(hash((u / board) as i32, 0, self.b.seed), 0);
        let step = match edge {
            _ if end => 1.0,
            0 => 2.0,
            1 => 5.0,
            _ if grain > 0.6 => 4.0,
            _ => MIDDLE,
        };
        plain(wood, step)
    }
}

/// The same broken profile all the way through the masonry. The shoulders recede by
/// different amounts on each side and a few small chips are missing from the soffit.
fn breach(off: f32, px: f32, seed: u32) -> f32 {
    let x = off / px - (unit(seed, 0) - 0.5) * 0.08;
    let side = hash(x.signum() as i32, 0, seed);
    let radius = x.abs();
    let high = 0.54 + 0.07 * unit(seed, 1);
    let shoulders = [(0.11, 0.0), (0.22, 0.07), (0.29, 0.17), (0.36, 0.32)];
    for (n, (edge, drop)) in shoulders.into_iter().enumerate() {
        if radius < edge + (unit(side, n as u32) - 0.5) * 0.06 {
            let chip = hash((x * 15.0).floor() as i32, 1, seed);
            return ((high - drop) * px - (unit(chip, 0) * px * 0.07).floor()).round();
        }
    }
    0.0
}

impl Portal {
    /// The two masonry piers end the walk. Between them only the doors stand.
    pub fn open_above(self) -> bool {
        self.kind.freestanding() && self.off.abs() < self.half
    }

    /// Loose stones at the two feet of a breach. Leave the centre entirely open.
    pub fn rubble(self, block: u8, out: &mut Vec<Slab>) {
        if self.kind != Opening::Breach || self.high == 0 || self.deep > self.px * 0.15 {
            return;
        }
        let edge = self.off.abs() / self.px - 0.19;
        let stone = hash((self.off * 11.0 / self.px).floor() as i32, 2, self.seed);
        let high = (edge * (0.4 + unit(stone, 0) * 0.6) * self.px).round() as i32;
        if high > 0 && self.deep < self.px * (0.06 + unit(stone, 1) * 0.09) {
            out.push(Slab {
                kind: Kind::Foot,
                block,
                low: 0,
                high,
            });
        }
    }

    fn leaf(self) -> (f32, f32) {
        let width = if self.kind.closed() {
            self.half
        } else {
            (0.52 * self.half).min(0.95 * self.px)
        };
        (self.half - self.off.abs(), width)
    }

    pub fn doors(self, block: u8, out: &mut Vec<Slab>) {
        if self.kind.toggled().is_none() || self.high <= 0 {
            return;
        }
        let (u, length) = self.leaf();
        if u >= length {
            return;
        }
        // Both positions share their hinge. The outside edge recedes into
        // the passage as the door swings open. Sample the curve along the
        // leaf, so the high tips of the arch travel with the wood.
        let t = u / length;
        let hinge = 0.13 * self.px;
        let depth = if self.kind.closed() {
            hinge
        } else {
            hinge
                + t * (self.half * self.half - length * length)
                    .sqrt()
                    .min(0.59 * self.px)
        };
        if (self.deep - depth).abs() <= (0.055 * self.px).max(1.0) {
            let crown = self.spring + self.bend * (t * (2.0 - t)).sqrt();
            out.push(Slab {
                kind: Kind::Leaf,
                block,
                low: 0,
                high: crown.round() as i32,
            });
        }
    }

    /// Chipped edges at the breach, dressed jambs and radial voussoirs around the gates.
    pub fn surround(self, z: f32) -> Option<f32> {
        let p = self.px;
        let d = self.off.abs() - self.half;
        let up = z - self.spring;
        if self.kind.freestanding() {
            // Alternating dressed stones and a moulded cap over the hinge post.
            let cap = self.spring + self.bend;
            let course = (z / (0.22 * p).round()).fract();
            return Some(if d < 1.0 || course < 0.14 {
                1.0
            } else if d < 2.0 || z > cap {
                5.0
            } else if course < 0.32 {
                3.0
            } else {
                4.0
            });
        }
        if self.kind == Opening::Breach {
            // Colour only the freshly exposed ends of the stones. A nearby column
            // of air can lie below us or beside us on one of the broken shoulders.
            let course = (z * 7.0 / p).floor() as i32;
            let dice = hash(course, self.off.signum() as i32, self.seed);
            let chip = (p * (0.045 + 0.07 * unit(dice, 0))).round();
            let lip = z - self.high as f32;
            let toward = self.off - self.off.signum() * chip;
            let beside = breach(toward, p, self.seed) > z;
            if self.high > 0 && lip <= chip || beside {
                return Some(if beside && self.off > 0.0 { 4.0 } else { 2.0 });
            }
            return None;
        }
        let band = (0.14 * p).round();
        let (distance, along) = if up <= 0.0 {
            (d, -up)
        } else if self.bend == 0.0 {
            (up.max(d), self.off.abs())
        } else {
            let angle = (self.off / self.half).atan2(up / self.bend);
            let outer = (self.off / (self.half + band)).hypot(up / (self.bend + band));
            if outer > 1.0 {
                return None;
            }
            (up - self.bend * angle.cos(), angle.abs() * self.half)
        };
        if distance >= band {
            return None;
        }
        let joint = (along + 0.11 * p).rem_euclid((0.23 * p).round()) < 1.0;
        let key = up > 0.0 && along < 0.1 * p;
        Some(if joint || distance < 1.0 {
            1.0
        } else if key || distance >= band - 1.0 {
            5.0
        } else {
            4.0
        })
    }
}
