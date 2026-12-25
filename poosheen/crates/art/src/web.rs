//! The skin of a [`Shape::Web`](content::model::Shape::Web) as patches that know where on it they are, so that they
//! stay on it while it folds and opens: two sheets back to back, closed by a rim.

use crate::vec::{add, cross, dot, len, mul, sub, unit};
use content::model::V3;

/// How finely it is divided, from one bone to the other and from its foot to its free edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Web {
    across: usize,
    along: usize,
}

/// A web as it is spread at a moment, in the space of its shape.
#[derive(Clone, Copy, Debug)]
pub struct Spread {
    pub a: V3,
    pub b: V3,
    pub thick: f32,
    pub sag: f32,
}

impl Spread {
    /// The way the side looks from which `a` comes before `b`, counted against the clock.
    fn facing(&self) -> V3 {
        let way = cross(self.a, self.b);
        if len(way) > 1e-9 {
            return unit(way);
        }
        // Folded shut it has no side of its own: any that its bones do not lie along.
        let long = if len(self.a) > len(self.b) {
            self.a
        } else {
            self.b
        };
        let least = (0..3).fold(0, |a, i| if long[i].abs() < long[a].abs() { i } else { a });
        unit(cross(
            long,
            std::array::from_fn(|i| f32::from(u8::from(i == least))),
        ))
    }

    /// How far from the foot, as a share of the way to the straight line between its ends, it goes at a share of the way
    /// from one of them to the other. The rest hangs in.
    fn goes(&self, share: f32) -> f32 {
        let across = sub(self.b, self.a);
        let long = len(across);
        let wide = len(cross(self.a, self.b));
        if self.sag <= 0.0 || long < 1e-5 || wide < 1e-5 {
            return 1.0;
        }
        let high = wide / long;
        let foot = -dot(self.a, across) / (long * long);
        let is = |q: f32| {
            let s = (foot + (share - foot) * q).clamp(0.0, 1.0);
            high * (1.0 - q) > self.sag * long * 4.0 * s * (1.0 - s)
        };
        let (mut low, mut most) = (0.0, 1.0);
        for _ in 0..16 {
            let q = (low + most) * 0.5;
            if is(q) {
                low = q;
            } else {
                most = q;
            }
        }
        most
    }
}

impl Web {
    pub fn new(at: &Spread, cell: f32) -> Self {
        let many = |long: f32| ((long / cell).ceil() as usize).clamp(3, 44);
        Self {
            across: many(len(sub(at.b, at.a))),
            along: many(len(at.a).max(len(at.b))),
        }
    }

    /// Points on one sheet. The first is the foot, then row after row.
    const fn sheet(self) -> usize {
        1 + (self.across + 1) * self.along
    }

    const fn on(self, across: usize, along: usize) -> usize {
        if along == 0 {
            0
        } else {
            1 + (along - 1) * (self.across + 1) + across
        }
    }

    /// Once around a sheet: out along `a`, over to `b` and back.
    fn around(self) -> Vec<usize> {
        let out = (0..self.along).map(|k| self.on(0, k));
        let over = (0..self.across).map(|i| self.on(i, self.along));
        let back = (1..=self.along).rev().map(|k| self.on(self.across, k));
        out.chain(over).chain(back).collect()
    }

    /// Its patches, counted against the clock as seen from outside. They stay the same however it is spread.
    pub fn quads(self) -> Vec<[u32; 4]> {
        let sheet = self.sheet();
        let mut out = Vec::new();
        for k in 0..self.along {
            for i in 0..self.across {
                let q =
                    [(i, k), (i, k + 1), (i + 1, k + 1), (i + 1, k)].map(|(i, k)| self.on(i, k));
                out.push(q);
                let [a, b, c, d] = q.map(|p| p + sheet);
                out.push([d, c, b, a]);
            }
        }
        let around = self.around();
        for (k, p) in around.iter().enumerate() {
            let next = (k + 1) % around.len();
            let (rim, then) = (2 * sheet + k, 2 * sheet + next);
            let q = around[next];
            out.push([*p, rim, then, q]);
            out.push([rim, p + sheet, q + sheet, then]);
        }
        out.into_iter().map(|q| q.map(|i| i as u32)).collect()
    }

    /// Where its points are and the ways out there: one sheet, the other, then the rim.
    pub fn points(self, at: &Spread) -> Vec<(V3, V3)> {
        let facing = at.facing();
        let share = |i: usize| i as f32 / self.across as f32;
        let ends: Vec<V3> = (0..=self.across)
            .map(|i| {
                let s = share(i);
                let end = add(mul(at.a, 1.0 - s), mul(at.b, s));
                mul(end, at.goes(s))
            })
            .collect();
        let mut middle = vec![[0.0; 3]];
        for k in 1..=self.along {
            let far = k as f32 / self.along as f32;
            middle.extend(ends.iter().map(|e| mul(*e, far)));
        }
        let mut out = Vec::with_capacity(middle.len() * 2 + (self.across + self.along) * 2);
        for way in [facing, mul(facing, -1.0)] {
            let off = mul(way, at.thick);
            out.extend(middle.iter().map(|p| (add(*p, off), way)));
        }
        let around = self.around();
        for (k, p) in around.iter().enumerate() {
            let before = middle[around[(k + around.len() - 1) % around.len()]];
            let after = middle[around[(k + 1) % around.len()]];
            let aside = cross(sub(after, before), facing);
            let way = if len(aside) > 1e-9 {
                unit(aside)
            } else {
                facing
            };
            out.push((add(middle[*p], mul(way, at.thick)), way));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::distance;
    use content::model::Shape;

    const THICK: f32 = 0.013;

    /// Spread at an angle, with one bone longer than the other.
    fn spread(degrees: f32, sag: f32) -> Spread {
        let (sin, cos) = libm::sincosf(degrees.to_radians());
        Spread {
            a: [0.6, 0.0, 0.0],
            b: [0.5 * cos, 0.3 * sin, 0.4 * sin],
            thick: THICK,
            sag,
        }
    }

    /// However far it is open, its points lie on what the drawings show, and nothing of it is undefined.
    #[test]
    fn a_web_stays_on_its_surface_as_it_folds() {
        for sag in [0.0, 0.2] {
            let web = Web::new(&spread(90.0, sag), 0.05);
            for degrees in [120.0, 90.0, 40.0, 0.0] {
                let at = spread(degrees, sag);
                let Spread { a, b, thick, sag } = at;
                let shape = Shape::Web { a, b, thick, sag };
                for (i, (p, way)) in web.points(&at).into_iter().enumerate() {
                    let d = distance(&shape, p) / THICK;
                    // At a sharp tip the rim is a little inside.
                    let sheet = i < 2 * web.sheet();
                    assert!(
                        d < 0.1 && (d > -0.1 || !sheet),
                        "{degrees} {sag}: {d} at {p:?}"
                    );
                    assert!((len(way) - 1.0).abs() < 1e-3, "{way:?}");
                }
            }
        }
    }

    /// It is closed, and each of its two sides looks away from the other.
    #[test]
    fn a_web_has_two_sides_and_no_holes() {
        let at = spread(80.0, 0.2);
        let web = Web::new(&at, 0.05);
        let (points, quads) = (web.points(&at), web.quads());
        let mut sides = std::collections::HashMap::new();
        let mut seen = [0, 0];
        for q in &quads {
            for k in 0..4 {
                *sides.entry((q[k], q[(k + 1) % 4])).or_insert(0) += 1;
            }
            let p = q.map(|i| points[i as usize].0);
            let turned = cross(sub(p[2], p[0]), sub(p[3], p[1]));
            let way = q
                .iter()
                .fold([0.0; 3], |s, i| add(s, points[*i as usize].1));
            assert!(dot(turned, way) > 0.0, "{q:?} looks inward");
            let up = dot(unit(way), at.facing());
            seen[0] += usize::from(up > 0.99);
            seen[1] += usize::from(up < -0.99);
        }
        assert_eq!(seen[0], seen[1]);
        assert!(seen[0] > 50);
        for ((a, b), n) in &sides {
            assert_eq!(sides.get(&(*b, *a)), Some(n), "a hole at {a} {b}");
        }
    }
}
