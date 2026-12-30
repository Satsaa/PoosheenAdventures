//! Clips: tracks for roles turned into poses of the bones there are. Every drawing is worked out by itself,
//! as held poses, so feet go back exactly as fast as the ground.

use crate::body::{Body, Joint};
use content::creature::{Gait, TrackSketch, WaveSketch};
use content::formula::{Scope, Word};
use content::limb::Goal;
use content::model::{Clip, Motion, Track, V3};
use std::f32::consts::TAU;

/// Tiles from the ankle of a foot to its toes.
const TOES: f32 = 0.08;
const FOOT: u64 = Word::key("foot");
/// All of it at once, as one piece.
const ROOT: u64 = Word::key("root");
/// Every bone of its own, but not what clips bring along.
const EVERY: u64 = Word::key("*");
const KINDS: [Motion; 4] = [Motion::Move, Motion::Turn, Motion::Swell, Motion::Tread];

/// What a clip is made of besides its tracks.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub seconds: f32,
    pub frames: u16,
    pub once: bool,
    pub sunk: bool,
    /// Times of the tracks its first and last drawing are at.
    pub from: f32,
    pub to: f32,
}

impl Shape {
    pub(crate) fn time(&self, frame: u16) -> f32 {
        self.from + (self.to - self.from) * f32::from(frame) / f32::from(self.last())
    }

    /// The clip that has a moment, and where in it the first drawing from then on is, 0 to 1. Between drawings nothing is
    /// where it is ever seen.
    pub(crate) fn moment(t: f32, all: &[(String, f32, f32, u16)]) -> Option<(String, f32)> {
        let (name, from, to, frames) = all.iter().find(|c| t <= c.2)?;
        let along = ((t - from) / (to - from)).clamp(0.0, 1.0);
        let last = f32::from(frames.saturating_sub(1).max(1));
        Some((name.clone(), libm::ceilf(along * last - 0.01) / last))
    }

    /// Where a drawing is in the clip, 0 to 1.
    pub(crate) fn along(&self, frame: u16) -> f32 {
        f32::from(frame) / f32::from(self.last())
    }

    /// The drawing at the end of it: its last, or its first again.
    fn last(&self) -> u16 {
        let last = if self.once {
            self.frames - 1
        } else {
            self.frames
        };
        last.max(1)
    }
}

/// What tracks are for: which half of a joined body leads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum For {
    Going,
    Fighting,
}

/// How a creature walks, worked out.
#[derive(Clone, Copy, Debug)]
pub struct Stride {
    /// Tiles in one round, of the model before it is sized.
    pub length: f32,
    pub stands: f32,
    pub lift: f32,
    pub rolls: f32,
}

pub struct Clips {
    /// By bone, kind and drawing. The last is the root.
    poses: Vec<[Option<Vec<V3>>; 4]>,
    pub(crate) goals: Vec<Goal>,
}

pub(crate) fn at_keys(keys: &[(f32, V3)], t: f32, once: bool) -> V3 {
    let (Some(&first), Some(&last)) = (keys.first(), keys.last()) else {
        return [0.0; 3];
    };
    let next = keys.iter().position(|k| k.0 > t);
    let (a, b) = match next {
        Some(0) if once => (first, first),
        Some(0) => ((last.0 - 1.0, last.1), first),
        Some(i) => (keys[i - 1], keys[i]),
        None if once => (last, last),
        None => (last, (first.0 + 1.0, first.1)),
    };
    let s = if b.0 - a.0 > 1e-6 {
        ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let s = s * s * (3.0 - 2.0 * s);
    std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * s)
}

fn three(n: &content::creature::N3, s: &Scope) -> V3 {
    [n[0].of(s), n[1].of(s), n[2].of(s)]
}

impl Clips {
    pub fn new(bones: usize) -> Self {
        Self {
            poses: vec![[None, None, None, None]; bones + 1],
            goals: Vec::new(),
        }
    }

    fn add(&mut self, bone: usize, of: Motion, frames: u16, value: impl Fn(u16) -> V3) {
        let k = KINDS.iter().position(|m| *m == of).unwrap_or(0);
        let own = self.poses[bone][k].get_or_insert_with(|| vec![[0.0; 3]; usize::from(frames)]);
        for (f, v) in own.iter_mut().enumerate() {
            let more = value(f as u16);
            for i in 0..3 {
                v[i] += more[i];
            }
        }
    }

    /// Lays tracks over it.
    pub fn lay<'t>(
        &mut self,
        body: &mut Body<'_>,
        tracks: impl IntoIterator<Item = &'t TrackSketch>,
        shape: Shape,
        what: For,
    ) {
        let mut waves: Vec<(V3, f32, f32)> = Vec::new();
        let mut keys: Vec<(f32, V3)> = Vec::new();
        for track in tracks {
            let root = Joint {
                role: ROOT,
                i: 1.0,
                n: 1.0,
                brought: true,
                ..Joint::default()
            };
            for b in 0..=body.joints.len() {
                let j = body.joints.get(b).unwrap_or(&root);
                let every = track.role.key == EVERY && !j.brought;
                if j.role != track.role.key && !every {
                    continue;
                }
                let flip = j.flip;
                let share = match track.of {
                    Motion::Move => 1.0 - j.sits,
                    Motion::Turn => 1.0 - j.leaves[what as usize],
                    Motion::Swell | Motion::Tread => 1.0,
                };
                let scope = &mut body.scope;
                let mark = scope.mark();
                scope.set("side", j.side);
                scope.set("i", j.i);
                scope.set("n", j.n);
                scope.set("phase", j.phase.unwrap_or(0.0));
                if track.when.as_ref().is_none_or(|w| w.of(scope) > 0.0) {
                    let mirror = |v: V3| match track.of {
                        _ if !flip => v,
                        Motion::Turn => [v[0], -v[1], -v[2]],
                        Motion::Swell => v,
                        Motion::Move | Motion::Tread => [-v[0], v[1], v[2]],
                    };
                    waves.clear();
                    waves.extend(track.waves.iter().map(|w: &WaveSketch| {
                        (
                            mirror(three(&w.amount, scope)),
                            w.turns.of(scope),
                            w.phase.of(scope),
                        )
                    }));
                    keys.clear();
                    keys.extend(track.keys.iter().map(|k| (k.0, mirror(three(&k.1, scope)))));
                    let late = track.late.of(scope);
                    self.add(b, track.of, shape.frames, |f| {
                        let t = shape.time(f) - late;
                        let mut v = if shape.once {
                            at_keys(&keys, t, true)
                        } else {
                            at_keys(&keys, t.rem_euclid(1.0), false)
                        };
                        for (amount, turns, phase) in &waves {
                            let s = libm::sinf(TAU * (turns * t + phase));
                            for i in 0..3 {
                                v[i] += amount[i] * s;
                            }
                        }
                        v.map(|v| v * share)
                    });
                }
                scope.back(mark);
            }
        }
    }

    /// Feet, set down and drawn back under the body as fast as the ground passes, then swung ahead.
    pub fn walk(&mut self, body: &Body<'_>, stride: Stride, shape: Shape) {
        let on_ground = stride.length * stride.stands;
        let ends = body.ends();
        for (b, j) in body.joints.iter().enumerate() {
            let (FOOT, Some(phase)) = (j.role, j.phase) else {
                continue;
            };
            let jointed = ends.contains(&b);
            let step = |f: u16| {
                let p = (shape.time(f) + phase).rem_euclid(1.0);
                if jointed {
                    swung(p, stride.stands, on_ground)
                } else {
                    foot(p, stride.stands, on_ground)
                }
            };
            self.add(b, Motion::Tread, shape.frames, |f| {
                [0.0, step(f).ahead, 0.0]
            });
            self.add(b, Motion::Move, shape.frames, |f| {
                let step = step(f);
                // It tips over its toes, which stay on the ground: the rest of the foot goes up.
                let down = if jointed {
                    -step.tips * stride.rolls
                } else {
                    0.0
                };
                let heel = TOES * libm::sinf(down.max(0.0).to_radians());
                [0.0, 0.0, step.up * stride.lift + heel]
            });
            if jointed && stride.rolls != 0.0 {
                self.add(b, Motion::Turn, shape.frames, |f| {
                    [step(f).tips * stride.rolls, 0.0, 0.0]
                });
            }
        }
    }

    pub fn finish(mut self, body: &Body<'_>, shape: Shape) -> Clip {
        self.grasp(body);
        for (b, j) in body.joints.iter().enumerate() {
            for &(other, share) in &j.follows {
                for of in [Motion::Move, Motion::Tread] {
                    let k = KINDS.iter().position(|m| *m == of).unwrap_or(0);
                    if let Some(theirs) = self.poses[other][k].clone() {
                        self.add(b, of, shape.frames, |f| {
                            theirs[usize::from(f)].map(|v| v * share)
                        });
                    }
                }
            }
        }
        let still = |poses: &[V3]| poses.iter().flatten().all(|v| v.abs() < 1e-5);
        let mut tracks = Vec::new();
        let names = body.model.bones.iter().map(|b| b.name.as_str());
        for (poses, bone) in self.poses.iter().zip(names.chain(["root"])) {
            for (own, of) in poses.iter().zip(KINDS) {
                let Some(own) = own.as_ref().filter(|p| !still(p)) else {
                    continue;
                };
                tracks.push(Track {
                    bone: bone.to_owned(),
                    of,
                    waves: Vec::new(),
                    keys: own
                        .iter()
                        .enumerate()
                        .map(|(f, v)| (shape.along(f as u16), *v))
                        .collect(),
                });
            }
        }
        Clip {
            seconds: shape.seconds,
            frames: shape.frames,
            once: shape.once,
            above: shape.sunk.then_some(0.0),
            tracks,
            goals: self.goals,
            loose: false,
        }
    }
}

/// Where a foot is in its step.
#[derive(Clone, Copy)]
struct Step {
    ahead: f32,
    /// Shares of the lift, and of the degrees it tips: more than 0 is toes up.
    up: f32,
    tips: f32,
}

fn foot(p: f32, stands: f32, on_ground: f32) -> Step {
    if p < stands {
        return Step {
            ahead: on_ground * (0.5 - p / stands),
            up: 0.0,
            tips: 0.0,
        };
    }
    let s = (p - stands) / (1.0 - stands).max(1e-3);
    let along = s * s * (3.0 - 2.0 * s);
    Step {
        ahead: on_ground * (along - 0.5),
        up: libm::sinf(s * TAU * 0.5),
        tips: 0.0,
    }
}

/// The same at the end of a leg with joints. It leaves the ground and comes down on it as fast as the ground passes, so
/// it reaches a little ahead of where it lands; it is highest early, when the knee has just been drawn up.
fn swung(p: f32, stands: f32, on_ground: f32) -> Step {
    if p < stands {
        let late = ((p / stands - 0.7) / 0.3).max(0.0);
        return Step {
            tips: -0.4 * late,
            ..foot(p, stands, on_ground)
        };
    }
    let s = (p - stands) / (1.0 - stands).max(1e-3);
    let passes = -on_ground * (1.0 - stands) / stands;
    let along = s * s * (3.0 - 2.0 * s) - 0.5;
    let kept = s * (1.0 - s) * (1.0 - 2.0 * s);
    Step {
        ahead: on_ground * along + passes * kept,
        up: libm::sinf(libm::powf(s, 0.8) * TAU * 0.5),
        tips: if s < 0.6 {
            -libm::cosf((s / 0.6 - 0.35) * TAU * 0.25 / 0.65).max(0.0)
        } else {
            0.5 * libm::sinf((s - 0.6) / 0.4 * TAU * 0.5)
        },
    }
}

/// The gait as numbers.
pub fn stride(gait: &Gait, scope: &Scope) -> Stride {
    Stride {
        length: gait.stride.of(scope),
        stands: gait.stands.clamp(0.05, 0.95),
        lift: gait.lift.of(scope),
        rolls: gait.rolls.of(scope),
    }
}

/// How the way of one round is spread over its drawings: shares that add up to 1.
pub fn pace(gait: &Gait, scope: &mut Scope) -> Vec<f32> {
    let n = f32::from(gait.frames);
    let mut each: Vec<f32> = (0..gait.frames)
        .map(|f| {
            let mark = scope.mark();
            scope.set("t", f32::from(f) / n);
            let v = gait.pace.as_ref().map_or(1.0, |p| p.of(scope).max(0.0));
            scope.back(mark);
            v
        })
        .collect();
    let all: f32 = each.iter().sum();
    each.iter_mut()
        .for_each(|v| *v = if all > 0.0 { *v / all } else { 1.0 / n });
    each
}
