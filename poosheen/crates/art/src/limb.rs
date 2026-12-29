//! Where the joints of a limb go so that its end is where it should be, and no bone of it gets longer or shorter.
//!
//! All of it is worked out directly: nothing is tried, nothing remembered. The same places give the same limb.

use crate::vec::{Mat, add, cross, dot, len, mul, sub, unit};
use content::model::V3;

/// How far a joint opens, in degrees: 0 is folded shut, 180 is straight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opens {
    pub least: f32,
    pub most: f32,
}

impl Opens {
    /// What a knee or an elbow does. It stays a little bent, as a straight one could not tell which way it bends.
    pub const JOINT: Self = Self {
        least: 25.0,
        most: 172.0,
    };
    const FREE: Self = Self {
        least: 0.0,
        most: 180.0,
    };
}

/// A limb of two bones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    pub middle: V3,
    /// Where it was asked to be, or as near to it as the limb comes.
    pub end: V3,
}

/// The nearest and the farthest its end can be from its start.
pub fn reach([a, b]: [f32; 2], opens: Opens) -> [f32; 2] {
    [opens.least, opens.most].map(|degrees| {
        // The other angle at 180 has no rounding, and a straight limb must be as long as its bones.
        if degrees >= 180.0 {
            return a + b;
        }
        let square = a * a + b * b - 2.0 * a * b * libm::cosf(degrees.to_radians());
        square.max(0.0).sqrt()
    })
}

/// The part of a way that is square to another one, as a direction.
fn aside(way: V3, along: V3) -> V3 {
    let off = sub(way, mul(along, dot(way, along)));
    if len(off) > 1e-4 {
        return unit(off);
    }
    // It says nothing. Whatever is square to it does then, always the same.
    let least = (0..3).fold(0, |m, i| {
        if along[i].abs() < along[m].abs() {
            i
        } else {
            m
        }
    });
    let mut axis = [0.0; 3];
    axis[least] = 1.0;
    unit(cross(along, axis))
}

/// Two bones from `start` to `goal`, bending toward the side that `bends` points to.
pub fn two(start: V3, goal: V3, bones: [f32; 2], bends: V3, opens: Opens) -> Bent {
    let way = sub(goal, start);
    let far = len(way);
    let along = if far > 1e-6 {
        mul(way, 1.0 / far)
    } else {
        [0.0, 0.0, -1.0]
    };
    let [near, most] = reach(bones, opens);
    let far = far.clamp(near.max(1e-6), most.max(1e-6));
    let [a, b] = bones;
    let on = ((far * far + a * a - b * b) / (2.0 * far)).clamp(-a, a);
    let off = (a * a - on * on).max(0.0).sqrt();
    Bent {
        middle: add(start, add(mul(along, on), mul(aside(bends, along), off))),
        end: add(start, mul(along, far)),
    }
}

/// A leg of three bones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub knee: V3,
    pub ankle: V3,
    pub foot: V3,
}

/// Three bones from a hip down to a foot. The lowest leans as `lean` says, from the foot to the ankle, as long as the
/// other two come that far, and else as little otherwise as it can.
pub fn three(hip: V3, foot: V3, bones: [f32; 3], bends: V3, lean: V3, opens: Opens) -> Leg {
    let [a, b, c] = bones;
    let [near, most] = reach([a, b], opens);
    let ankle = add(foot, mul(unit(lean), c));
    let far = len(sub(ankle, hip));
    if (near..=most).contains(&far) {
        let upper = two(hip, ankle, [a, b], bends, opens);
        return Leg {
            knee: upper.middle,
            ankle,
            foot,
        };
    }
    // The upper two as one bone, as long or as short as they get, and the lowest on it.
    let one = far.clamp(near, most);
    let whole = two(hip, foot, [one, c], lean, Opens::FREE);
    let upper = two(hip, whole.middle, [a, b], bends, opens);
    Leg {
        knee: upper.middle,
        ankle: whole.middle,
        foot: whole.end,
    }
}

/// How far a body has to go down for its legs to reach their feet: hip, foot, and the farthest the two may be apart. A foot
/// too far aside is not reached from any height, and asks for no more than to be as near as can be.
pub fn sinks(legs: &[(V3, V3, f32)]) -> f32 {
    let one = |&(hip, foot, most): &(V3, V3, f32)| {
        let [x, y, z] = sub(hip, foot);
        let high = (most * most - x * x - y * y).max(0.0).sqrt();
        (z - high).max(0.0)
    };
    legs.iter().map(one).fold(0.0, f32::max)
}

/// The shortest turn from one way to another. What hangs on a bone turns with it so.
pub fn between(from: V3, to: V3) -> Mat {
    let (from, to) = (unit(from), unit(to));
    let c = dot(from, to);
    if c < -0.9999 {
        // Half around, about whatever is square to it.
        let n = aside([0.0; 3], from);
        return Mat(std::array::from_fn(|i| {
            std::array::from_fn(|j| 2.0 * n[i] * n[j] - f32::from(u8::from(i == j)))
        }));
    }
    let n = cross(from, to);
    let k = 1.0 / (1.0 + c);
    let [x, y, z] = n;
    Mat([
        [c + k * x * x, k * x * y - z, k * x * z + y],
        [k * x * y + z, c + k * y * y, k * y * z - x],
        [k * x * z - y, k * y * z + x, c + k * z * z],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Rng;

    const FORWARD: V3 = [0.0, 1.0, 0.0];

    fn some(rng: &mut Rng, wide: f32) -> V3 {
        std::array::from_fn(|_| (rng.unit() as f32 * 2.0 - 1.0) * wide)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn opened(a: V3, joint: V3, b: V3) -> f32 {
        let c = dot(unit(sub(a, joint)), unit(sub(b, joint)));
        c.clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// Wherever a goal is, near, far or on the hip itself.
    #[test]
    fn bones_keep_their_length_and_joints_their_limits() {
        let mut rng = Rng::new(3);
        for i in 0..20_000 {
            let bones = [0.1 + rng.unit() as f32, 0.1 + rng.unit() as f32];
            let (start, bends) = (some(&mut rng, 1.0), some(&mut rng, 1.0));
            let goal = if i % 100 == 0 {
                start
            } else {
                some(&mut rng, 2.0)
            };
            let l = two(start, goal, bones, bends, Opens::JOINT);
            assert!(near(len(sub(l.middle, start)), bones[0]), "{i}: {l:?}");
            assert!(near(len(sub(l.end, l.middle)), bones[1]), "{i}: {l:?}");
            let open = opened(start, l.middle, l.end);
            assert!((24.5..172.5).contains(&open), "{i}: opened {open}");
            let [least, most] = reach(bones, Opens::JOINT);
            let far = len(sub(goal, start));
            if (least..=most).contains(&far) {
                assert!(len(sub(l.end, goal)) < 1e-3, "{i}: it misses");
            }
        }
    }

    #[test]
    fn it_bends_to_the_side_it_is_told() {
        let mut rng = Rng::new(4);
        for _ in 0..5000 {
            let (goal, bends) = (some(&mut rng, 1.0), some(&mut rng, 1.0));
            let l = two([0.0; 3], goal, [0.6, 0.5], bends, Opens::JOINT);
            let along = unit(l.end);
            let off = sub(l.middle, mul(along, dot(l.middle, along)));
            assert!(dot(off, bends) >= -1e-4);
        }
        // Told nothing, it does the same each time.
        let still = || two([0.0; 3], [0.0, 0.0, -0.8], [0.5; 2], [0.0; 3], Opens::JOINT);
        assert_eq!(still(), still());
    }

    /// A foot that goes on little by little takes the knee along little by little, to full stretch and over it.
    #[test]
    fn a_knee_does_not_jump() {
        let leg = |y: f32| {
            let foot = [0.0, y, 0.0];
            two([0.0, 0.0, 0.8], foot, [0.5; 2], FORWARD, Opens::JOINT)
        };
        for i in -1000..1000 {
            let y = i as f32 / 1000.0;
            let by = len(sub(leg(y).middle, leg(y + 0.001).middle));
            assert!(by < 0.012, "{by} at {y}");
        }
    }

    #[test]
    fn a_long_leg_keeps_its_lean_where_it_can() {
        let mut rng = Rng::new(5);
        let (bones, lean) = ([0.4, 0.4, 0.25], [0.0, -0.3, 1.0]);
        let mut kept = 0;
        for _ in 0..10_000 {
            let hip = [0.0, 0.0, 0.8];
            let foot = some(&mut rng, 1.0);
            let l = three(hip, foot, bones, FORWARD, lean, Opens::JOINT);
            let is = [sub(l.knee, hip), sub(l.ankle, l.knee), sub(l.foot, l.ankle)];
            for (is, was) in is.iter().zip(bones) {
                assert!(near(len(*is), was), "{l:?}");
            }
            let most = reach([0.4; 2], Opens::JOINT)[1] + 0.25;
            if (0.3..most).contains(&len(sub(foot, hip))) {
                assert!(len(sub(l.foot, foot)) < 2e-3, "{l:?} misses {foot:?}");
            }
            let same = dot(unit(sub(l.ankle, l.foot)), unit(lean)) > 0.9999;
            kept += u32::from(same);
        }
        assert!(kept > 2000, "only {kept} kept their lean");
    }

    #[test]
    fn a_body_that_sinks_reaches_the_ground() {
        let hips = [[0.0, 0.0, 1.0], [0.3, 0.0, 1.0]];
        let feet = [[0.0, 0.5, 0.0], [0.3, -0.2, 0.0]];
        let legs = [(hips[0], feet[0], 1.0), (hips[1], feet[1], 1.0)];
        let by = sinks(&legs);
        assert!(by > 0.1);
        let down = legs.map(|(h, f, _)| len(sub(sub(h, [0.0, 0.0, by]), f)));
        assert!(near(down[0], 1.0) && down[1] < 1.0, "{down:?}");
        assert_eq!(sinks(&[([0.0, 0.0, 0.5], [0.0; 3], 1.0)]), 0.0);
        // Out of reach from any height: it goes as low as the foot, not lower.
        assert_eq!(sinks(&[([0.0, 0.0, 0.5], [2.0, 0.0, 0.0], 1.0)]), 0.5);
    }

    #[test]
    fn a_turn_takes_one_way_to_the_other() {
        let mut rng = Rng::new(6);
        for i in 0..5000 {
            let a = some(&mut rng, 1.0);
            let b = match i % 50 {
                0 => a,
                1 => mul(a, -1.0),
                _ => some(&mut rng, 1.0),
            };
            let m = between(a, b);
            assert!(len(sub(m.times(unit(a)), unit(b))) < 2e-2, "{a:?} {b:?}");
            let back = m.flipped().then(&m);
            for (r, one) in back.0.iter().zip(Mat::ONE.0) {
                assert!(len(sub(*r, one)) < 2e-2, "{a:?} {b:?}: no turn");
            }
        }
    }
}
