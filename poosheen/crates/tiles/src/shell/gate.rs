//! Walkable openings in curtain walls. A pair of timber leaves stands ajar in the depth of a street gate.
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
    row: bool,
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
        let g = s.gate?;
        let (along, across) = if g.row { (x, y) } else { (y, x) };
        let local = |v: f32| v - tile(v) as f32 * p;
        let deep = p - local(across);
        let span = f32::from(g.wide.max(1)) * p;
        let off = local(along) + f32::from(g.at) * p - 0.5 * span;
        let half = span * 0.5 - (0.16 * p).round();
        // Below the lowest tread where stairs happen to pass overhead.
        let walk = s.walk[0].min(s.walk[1]) - s.ground[0].max(s.ground[1]);
        let ceiling = self.storey.min(f32::from(walk) * p / Stand::PARTS as f32);
        let top = (ceiling - 0.18 * p).round().max(1.0);
        let bend = match self.shell.door.head {
            Head::Square => 0.0,
            Head::Arched => 0.28,
            Head::Round => 0.42,
        };
        let bend = (p * bend).round().min(half).min(top * 0.5);
        let spring = top - bend;
        let inside = off.abs() < half;
        let high = if g.kind == Opening::Breach {
            // Different courses broke back different distances. Keep a shoulder on each side and a cap above.
            let k = (off * 7.0 / p).floor() as i32;
            let dice = hash(k, 0, self.b.seed);
            let d = (off.abs() - half + p * 0.06) / p;
            let left = if d < -0.07 {
                1.0
            } else if d < 0.05 {
                0.65
            } else {
                0.0
            };
            (top - p * 0.12 * (unit(dice, 1) * 3.0).floor()) * left
        } else if inside {
            spring + bend * (1.0 - (off / half).powi(2)).sqrt()
        } else {
            0.0
        };
        Some(Portal {
            kind: g.kind,
            row: g.row,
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
        let wood = self.shell.door.ramp.index;
        let metal = self.shell.door.knob.index;
        let Some(g) = self.portal(x, y) else {
            return plain(wood, MIDDLE);
        };
        let p = self.px;
        let (u, length) = g.leaf();
        let board = (0.15 * p).round().max(3.0);
        let edge = u.rem_euclid(board).floor() as i32;
        let end = u < 1.5 || u >= length - 1.5;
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
        let stud = (length - u - 0.09 * p).hypot(z as f32 - 0.43 * g.spring);
        if stud < (0.065 * p).max(1.0) {
            return plain(metal, if stud < 0.04 * p { 5.0 } else { 2.0 });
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

impl Portal {
    /// A side entrance is seen from above. Leave both outer arch ribs, cutting away the paving between them
    /// so the street and doors below can still be seen.
    pub fn cut(self) -> bool {
        !self.row && self.high > 0 && self.deep.min(self.px - self.deep) > (0.1 * self.px).round()
    }

    /// One merlon has gone with the stones below.
    pub fn broken_crown(self) -> bool {
        self.kind == Opening::Breach && self.off.abs() < 0.20 * self.px
    }

    fn leaf(self) -> (f32, f32) {
        if self.row {
            (self.half - self.off.abs(), (0.57 * self.half).min(self.px))
        } else {
            (self.deep, self.px)
        }
    }

    pub fn doors(self, block: u8, out: &mut Vec<Slab>) {
        if self.kind != Opening::Doors || self.high <= 0 {
            return;
        }
        let (u, length) = self.leaf();
        let from = if self.row {
            // Hinges tucked under the arch, the free ends swinging toward the street.
            self.deep - (0.10 * self.px + 0.55 * (length - u))
        } else {
            self.half - self.off.abs() - 0.12 * u
        };
        if u < length && from.abs() < (0.05 * self.px).max(1.0) {
            out.push(Slab {
                kind: Kind::Leaf,
                block,
                low: 0,
                high: self.high - 1,
            });
        }
    }

    /// Chipped edges at the breach, dressed jambs and radial voussoirs around the gates.
    pub fn surround(self, z: f32) -> Option<f32> {
        let p = self.px;
        let d = self.off.abs() - self.half;
        let up = z - self.spring;
        if self.kind == Opening::Breach {
            let lip = z - self.high as f32;
            let course = (z * 6.0 / p).floor() as i32;
            let dice = hash(course, self.off.signum() as i32, 0x70ca);
            let chip = (0.03 + 0.09 * unit(dice, 0)) * p;
            if self.high > 0 && lip < chip || self.high == 0 && d < chip {
                return Some(if lip < 1.0 || d > chip - 1.0 {
                    1.0
                } else {
                    4.0
                });
            }
            // A thin split runs up the shoulder, stepping at the joints.
            let crack = (d - unit(dice, 2) * 0.09 * p).abs();
            if crack < 0.6 && z > 0.45 * p {
                return Some(1.0);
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
