//! A limb that bends: one smooth line from its foot to its end, with no joint in it anywhere, thinner toward the end.
//!
//! The line is a cubic. It is told by how far it strays from the straight way: `bow` is how far off its middle is, and
//! `sway` how far it swings aside in its first half and back to the other side in its second.

use crate::model::{Shape, V3};

/// How much a swing has to be multiplied by to go just as far aside as it says.
const SWING: f32 = 10.392_305;

/// The most straight stretches it is ever taken for: to throw shadows, and to find about where on it a place is.
pub const MOST: usize = 8;

/// From how far off its skin the stretches are good enough to tell a distance by.
const FAR: f32 = 0.1;

#[derive(Clone, Copy, Debug)]
pub struct Bend {
    /// Of the first, second and third power of how far along.
    c: [V3; 3],
    pub from_r: f32,
    pub to_r: f32,
    /// Places on it, evenly along, so many and one more.
    knots: [V3; MOST + 1],
    many: usize,
    /// How far the skin is at most from the straight way to its end.
    room: f32,
    /// How far the line may be from the stretches between those places.
    loose: f32,
    /// What a distance is divided by, as the skin leans in toward the thin end.
    lean: f32,
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len(a: V3) -> f32 {
    libm::sqrtf(dot(a, a))
}

impl Bend {
    pub fn new(to: V3, bow: V3, sway: V3, from_r: f32, to_r: f32) -> Self {
        let c = [
            std::array::from_fn(|k| to[k] + 4.0 * bow[k] + SWING * sway[k]),
            std::array::from_fn(|k| -4.0 * bow[k] - 3.0 * SWING * sway[k]),
            std::array::from_fn(|k| 2.0 * SWING * sway[k]),
        ];
        let long = len(to).max(1e-6);
        let strays = (len(bow) + 2.0 * len(sway)) / long;
        let mut out = Self {
            c,
            from_r,
            to_r,
            knots: [[0.0; 3]; MOST + 1],
            many: (2 + libm::ceilf(strays * 10.0) as usize).min(MOST),
            room: len(bow) + len(sway) + from_r.max(to_r),
            loose: 0.0,
            lean: 1.0,
        };
        out.loose = out.off(out.many);
        for i in 0..=out.many {
            out.knots[i] = out.at(i as f32 / out.many as f32);
        }
        let steep = (from_r - to_r) / long;
        out.lean = libm::sqrtf(1.0 + steep * steep);
        out
    }

    /// None of any other shape.
    pub fn of(shape: &Shape) -> Option<Self> {
        match *shape {
            Shape::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => Some(Self::new(to, bow, sway, from_r, to_r)),
            _ => None,
        }
    }

    /// What `bow` and `sway` have to be for a limb to `to` that sets out along `first` and comes in along `last`. Both
    /// are as long as `to` where it goes along evenly.
    pub fn through(to: V3, first: V3, last: V3) -> (V3, V3) {
        (
            std::array::from_fn(|k| (first[k] - last[k]) / 8.0),
            std::array::from_fn(|k| (first[k] + last[k] - 2.0 * to[k]) / (2.0 * SWING)),
        )
    }

    /// The place so far along it, 0 to 1.
    pub fn at(&self, t: f32) -> V3 {
        let [a, b, c] = &self.c;
        std::array::from_fn(|k| t * (a[k] + t * (b[k] + t * c[k])))
    }

    /// Where it leads there, longer where it goes faster.
    pub fn way(&self, t: f32) -> V3 {
        let [a, b, c] = &self.c;
        std::array::from_fn(|k| a[k] + t * (2.0 * b[k] + t * 3.0 * c[k]))
    }

    pub fn radius(&self, t: f32) -> f32 {
        self.from_r + (self.to_r - self.from_r) * t
    }

    /// How far it is at most from so many straight stretches in place of it.
    pub fn off(&self, many: usize) -> f32 {
        let [_, b, c] = self.c;
        let last: V3 = std::array::from_fn(|k| 2.0 * b[k] + 6.0 * c[k]);
        (2.0 * len(b)).max(len(last)) / (8.0 * (many * many) as f32)
    }

    /// How far along it is nearest to a place.
    pub fn nearest(&self, p: V3) -> f32 {
        self.closer(p, self.about(p).1)
    }

    /// How far a place is from the stretches, squared, and how far along that is.
    fn about(&self, p: V3) -> (f32, f32) {
        let mut best = (f32::MAX, 0.0);
        for i in 0..self.many {
            let (from, to) = (self.knots[i], self.knots[i + 1]);
            let (way, off) = (sub(to, from), sub(p, from));
            let s = (dot(off, way) / dot(way, way).max(1e-12)).clamp(0.0, 1.0);
            let left: V3 = std::array::from_fn(|k| off[k] - way[k] * s);
            let far = dot(left, left);
            if far < best.0 {
                best = (far, (i as f32 + s) / self.many as f32);
            }
        }
        best
    }

    /// The stretches only say about where: from there to the line itself.
    fn closer(&self, p: V3, mut t: f32) -> f32 {
        for _ in 0..2 {
            let (off, way) = (sub(self.at(t), p), self.way(t));
            let turns: V3 = std::array::from_fn(|k| 2.0 * self.c[1][k] + 6.0 * t * self.c[2][k]);
            let square = dot(way, way);
            let steep = (square + dot(off, turns)).max(square * 0.25).max(1e-9);
            t = (t - dot(off, way) / steep).clamp(0.0, 1.0);
        }
        t
    }

    /// To its skin. Far off it is a little less than that, which is quicker to tell.
    pub fn distance(&self, p: V3) -> f32 {
        let to = self.knots[self.many];
        let along = (dot(p, to) / dot(to, to).max(1e-12)).clamp(0.0, 1.0);
        let off: V3 = std::array::from_fn(|k| p[k] - to[k] * along);
        let (square, far) = (dot(off, off), self.room + FAR);
        if square > far * far {
            return (libm::sqrtf(square) - self.room) / self.lean;
        }
        let (square, t) = self.about(p);
        let thicker = (self.to_r - self.from_r).abs() / self.many as f32;
        let safe = self.radius(t) + thicker + self.loose;
        let far = safe + FAR;
        if square > far * far {
            return (libm::sqrtf(square) - safe) / self.lean;
        }
        let t = self.closer(p, t);
        (len(sub(p, self.at(t))) - self.radius(t)) / self.lean
    }

    /// How far it goes one way from its foot.
    pub fn reach(&self, way: V3) -> f32 {
        let long = len(way);
        // How far a place on the line goes that way, and its thickness with it.
        let [mut a, b, c] = self.c.map(|c| dot(c, way));
        a += (self.to_r - self.from_r) * long;
        let far = |t: f32| t * (a + t * (b + t * c));
        let mut out = far(1.0).max(0.0);
        let mut turns = |t: f32| {
            if t > 0.0 && t < 1.0 {
                out = out.max(far(t));
            }
        };
        let under = b * b - 3.0 * a * c;
        if c.abs() < 1e-9 {
            turns(-a / (2.0 * b));
        } else if under >= 0.0 {
            let root = libm::sqrtf(under);
            turns((-b - root) / (3.0 * c));
            turns((-b + root) / (3.0 * c));
        }
        out + self.from_r * long
    }

    /// How far the line is from the straight one at most, or a little less than that.
    pub fn strays(&self) -> f32 {
        let to = self.at(1.0);
        let off = |t: f32| len(sub(self.at(t), to.map(|v| v * t)));
        [0.2, 0.35, 0.5, 0.65, 0.8]
            .into_iter()
            .map(off)
            .fold(0.0, f32::max)
    }

    /// Straight stretches in place of it that are nowhere farther off it than about this: how far along each begins,
    /// and the end.
    pub fn stretches(&self, off: f32) -> impl Iterator<Item = f32> + use<> {
        let all = libm::ceilf(libm::sqrtf(self.strays() / off.max(1e-4)));
        let all = (all as usize).clamp(1, MOST);
        (0..=all).map(move |i| i as f32 / all as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bent() -> Bend {
        let (to, bow, sway) = ([0.3, 0.1, 0.9], [0.25, 0.0, -0.05], [-0.08, 0.05, 0.0]);
        Bend::new(to, bow, sway, 0.08, 0.02)
    }

    #[test]
    fn it_goes_where_it_says() {
        let b = bent();
        let near = |a: V3, b: V3| assert!(len(sub(a, b)) < 1e-5, "{a:?} {b:?}");
        near(b.at(0.0), [0.0; 3]);
        near(b.at(1.0), [0.3, 0.1, 0.9]);
        near(b.at(0.5), [0.4, 0.05, 0.4]);
        let (first, last) = ([0.5, 0.0, 0.9], [-0.4, 0.2, 0.7]);
        let (bow, sway) = Bend::through([0.3, 0.1, 0.9], first, last);
        let b = Bend::new([0.3, 0.1, 0.9], bow, sway, 0.1, 0.1);
        near(b.way(0.0), first);
        near(b.way(1.0), last);
    }

    /// Neither its line nor its skin has a corner: at 32 pixels a tile no step along it turns it by more than a trifle.
    #[test]
    fn it_has_no_joints() {
        let b = bent();
        let steps = 32;
        let ways: Vec<V3> = (0..=steps)
            .map(|i| b.way(i as f32 / steps as f32))
            .collect();
        let mut all = 0.0;
        for w in ways.windows(2) {
            let cos = dot(w[0], w[1]) / (len(w[0]) * len(w[1]));
            let turned = libm::acosf(cos.min(1.0)).to_degrees();
            assert!(turned < 10.0, "{turned} degrees at once");
            all += turned;
        }
        assert!(all > 60.0, "and yet it bends: {all}");
        // On the skin the distance is nothing, all the way round and along.
        for i in 0..200 {
            let t = i as f32 / 200.0;
            let (way, turn) = (b.way(t), i as f32 * 0.7);
            let aside = [way[2], 0.0, -way[0]];
            let other = [
                way[1] * aside[2] - way[2] * aside[1],
                way[2] * aside[0] - way[0] * aside[2],
                way[0] * aside[1] - way[1] * aside[0],
            ];
            let (a, o) = (len(aside), len(other));
            let (sin, cos) = (libm::sinf(turn), libm::cosf(turn));
            let p: V3 = std::array::from_fn(|k| {
                b.at(t)[k] + b.radius(t) * (aside[k] / a * cos + other[k] / o * sin)
            });
            assert!(b.distance(p).abs() < 2e-3, "{t}: {}", b.distance(p));
        }
    }

    /// A distance is never more than there is, or what looks along a line would step through it.
    #[test]
    fn it_is_never_nearer_than_it_says() {
        let b = bent();
        for i in 0..4000 {
            let at = |k: i32| (i * k % 97) as f32 / 97.0;
            let p = [at(13) * 2.0 - 0.7, at(29) * 2.0 - 1.0, at(53) * 2.0 - 0.5];
            let skin = (0..=400).map(|i| i as f32 / 400.0);
            let skin = skin.map(|t| len(sub(p, b.at(t))) - b.radius(t));
            let skin = skin.fold(f32::MAX, f32::min);
            assert!(b.distance(p) <= skin + 2e-3, "{p:?}");
        }
    }

    #[test]
    fn it_reaches_as_far_as_its_skin_and_no_farther() {
        let b = bent();
        for way in [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.6, -0.5, -0.4],
        ] {
            let long = len(way);
            let far = (0..=1000).map(|i| i as f32 / 1000.0);
            let far = far.map(|t| dot(b.at(t), way) + b.radius(t) * long);
            let far = far.fold(f32::MIN, f32::max);
            assert!((far - b.reach(way)).abs() < 1e-4, "{way:?}");
        }
    }
}
