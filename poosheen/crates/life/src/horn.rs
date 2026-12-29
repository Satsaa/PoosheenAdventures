//! What makes a horn look grown and not made: a rough collar where it leaves the head, rings that stand out less and
//! less toward its tip, and splinters where it broke. It goes by how large the horn came out, so a small one stays a
//! plain curve.

use crate::body::Body;
use crate::detail::{Lump, degrees, lump, parents, rests};
use art::vec::{Mat, add, cross, len, mul, unit};
use content::bend::Bend;
use content::model::{Join, Part, Shape, V3};
use std::f32::consts::TAU;

/// One that was drawn, and is yet to get what goes with it.
pub struct Horn {
    /// The number of the part.
    pub part: usize,
    /// How far along it is broken off, or 1.
    pub whole: f32,
    /// The skin of what is inside.
    pub core: usize,
}

/// What is left of a bent limb up to there.
fn cut(shape: Shape, at: f32) -> Shape {
    match (Bend::of(&shape), shape) {
        (Some(b), Shape::Bough { sway, from_r, .. }) => {
            let (to, middle) = (b.at(at), b.at(at * 0.5));
            Shape::Bough {
                to,
                bow: std::array::from_fn(|k| middle[k] - to[k] * 0.5),
                sway: mul(sway, at * at * at),
                from_r,
                to_r: b.radius(at),
            }
        }
        _ => shape,
    }
}

impl Body<'_> {
    /// What every horn gets that its size has room for, once it is known how big the whole will be.
    pub fn horns(&mut self, size: f32) -> Vec<Part> {
        let horns = std::mem::take(&mut self.horns);
        if horns.is_empty() {
            return Vec::new();
        }
        let px = 1.0 / (32.0 * size);
        let rests = rests(&self.model.bones, &parents(&self.model.bones));
        let on = |p: &Part, mirrored: bool| lump(p, mirrored, &self.model.bones, &rests);
        let flesh: Vec<Lump> = (self.model.parts.iter().enumerate())
            .filter(|(i, p)| !matches!(p.join, Join::Cut) && horns.iter().all(|h| h.part != *i))
            .flat_map(|(_, p)| [Some(on(p, false)), p.mirror.then(|| on(p, true))])
            .flatten()
            .flatten()
            .collect();
        let own = self.design.member().fork("horn");
        let mut made = Vec::new();
        for (n, h) in horns.iter().enumerate() {
            let part = self.model.parts[h.part].clone();
            let (Some(bend), Some(here)) = (Bend::of(&part.shape), on(&part, false)) else {
                continue;
            };
            let mut dice = own.fork(&n.to_string());
            let mut about = |a: f32, b: f32| a + (b - a) * dice.unit() as f32;
            // Where it comes out of the head. One that goes on from another horn is out from the start.
            let bare = |t: f32| {
                let p = here.rest.out(bend.at(t));
                flesh
                    .iter()
                    .all(|l| l.far(p) > -0.25 * bend.radius(t).max(px))
            };
            let root = (0..30).map(|i| i as f32 / 40.0).find(|t| bare(*t));
            let root = root.unwrap_or(0.0);
            let end = if h.whole < 1.0 {
                h.whole.max(root + 0.12).min(1.0)
            } else {
                1.0
            };
            let turn = Mat::turn(part.turn);
            // What sits on it so far along: a shape that lies across it.
            let sits = |t: f32, aside: V3, shape: Shape, skin: usize, soft: f32| {
                let way = unit(bend.way(t));
                let least = (0..3).fold(0, |a, i| if way[i].abs() < way[a].abs() { i } else { a });
                let a = std::array::from_fn(|i| f32::from(u8::from(i == least)));
                let a = unit(cross(way, a));
                let lies = Mat([a, cross(way, a), way]).flipped();
                Part {
                    shape,
                    skin,
                    at: add(part.at, turn.times(add(bend.at(t), lies.times(aside)))),
                    turn: degrees(&turn.then(&lies)),
                    join: Join::Soft(soft),
                    ..part.clone()
                }
            };
            let r = bend.radius(root);
            if root > 0.0 && r >= 1.8 * px {
                let wide = r * 1.2;
                made.push(sits(
                    root,
                    [0.0; 3],
                    Shape::Egg([wide, wide, r * 0.42]),
                    part.skin,
                    r * 0.12,
                ));
                let many = match r / px {
                    wide if wide < 3.0 => 0,
                    wide => (wide * 1.6).clamp(6.0, 14.0) as usize,
                };
                for k in 0..many {
                    let (sin, cos) = ((k as f32 + about(-0.3, 0.3)) / many as f32 * TAU).sin_cos();
                    let lump = Shape::Ball((r * about(0.24, 0.42)).min(px * about(1.8, 3.2)));
                    let aside = [cos * r, sin * r, r * about(-0.35, 0.3)];
                    made.push(sits(root, aside, lump, part.skin, r * 0.12));
                }
            }
            let long = len(bend.at(1.0)).max(px) + 2.0 * bend.strays();
            let mut t = root + r * 0.8 / long;
            loop {
                let r = bend.radius(t);
                if t > end.min(0.75) - r * 0.3 / long || r < 2.4 * px {
                    break;
                }
                let out =
                    r + (r * 0.15).clamp(px * 0.7, px * 2.0) * (1.0 - 0.6 * t) * about(0.7, 1.3);
                let ring = Shape::Egg([out, out, (r * 0.28).clamp(px * 1.3, px * 2.4)]);
                made.push(sits(t, [0.0; 3], ring, part.skin, r * 0.06));
                t += (r * 0.85).clamp(px * 4.4, px * 6.5) * about(0.85, 1.2) / long;
            }
            if h.whole < 1.0 {
                self.model.parts[h.part].shape = cut(part.shape, end);
                let r = bend.radius(end);
                let many = match r / px {
                    r if r < 1.2 => 0,
                    r if r < 3.0 => 3,
                    _ => 6,
                };
                let first = about(0.0, TAU);
                for k in 0..many {
                    // It gave way on one side first, and tore on the other.
                    let turn = k as f32 / many as f32 * TAU;
                    let (sin, cos) = (first + turn + about(-0.25, 0.25)).sin_cos();
                    let tall = r * (0.5 + 1.1 * (0.5 + 0.5 * turn.cos()) + about(-0.3, 0.4));
                    let splinter = Shape::Limb {
                        to: [cos * r * 0.15, sin * r * 0.15, tall],
                        from_r: r * 0.34,
                        to_r: r * 0.03,
                    };
                    let aside = [cos * r * 0.62, sin * r * 0.62, r * 0.1];
                    made.push(sits(end, aside, splinter, h.core, r * 0.02));
                }
            }
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_of_a_horn_lies_where_it_lay() {
        let whole = Shape::Bough {
            to: [0.1, 0.2, 0.9],
            bow: [0.2, 0.0, -0.1],
            sway: [0.05, -0.1, 0.0],
            from_r: 0.1,
            to_r: 0.02,
        };
        let (all, left) = (
            Bend::of(&whole).unwrap(),
            Bend::of(&cut(whole, 0.4)).unwrap(),
        );
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            let (a, b) = (left.at(t), all.at(t * 0.4));
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-5), "{a:?} {b:?}");
            assert!((left.radius(t) - all.radius(t * 0.4)).abs() < 1e-6);
        }
    }
}
