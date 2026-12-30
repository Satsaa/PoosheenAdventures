//! Limbs and grips of a body, and what clips want of its hands and head, worked out for each bone there is. A pose then
//! does it: see `art::limb`.

use crate::body::{Body, Joint, Place, across, three, times};
use crate::motion::{Clips, Shape, at_keys};
use content::creature::{GoalSketch, GripSketch, LimbSketch, Sketch, Wish};
use content::formula::Word;
use content::limb::{Aim, Goal, Landing, Limb};
use content::model::{Join, Part, Shape as Solid, V3};

const HAND: u64 = Word::key("hand");
const ARM: u64 = Word::key("arm");
const ELBOW: u64 = Word::key("elbow");
const HELD: u64 = Word::key("held");

/// Where hands go on a bone.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    bone: usize,
    first: V3,
    second: Option<(V3, V3)>,
}

/// Something with a shaft in a hand.
#[derive(Clone, Copy, Debug)]
pub struct Fist {
    held: usize,
    hand: usize,
    /// On what is held, in the middle of its shaft.
    at: V3,
    /// Of the hand, from its middle.
    palm: V3,
}

impl<'a> Body<'a> {
    /// Closes hands around what they have: every one that something with a shaft hangs on, and the other one where that
    /// takes two.
    pub(crate) fn fists(&mut self) {
        let hands: Vec<usize> = (0..self.joints.len())
            .filter(|b| self.joints[*b].role == HAND)
            .collect();
        for held in 0..self.joints.len() {
            if self.joints[held].role != HELD {
                continue;
            }
            let Some(hand) = self.holder(held, &hands) else {
                continue;
            };
            let grip = self.grips.iter().find(|g| g.bone == held).copied();
            let Some((at, thick)) = self.shaft(held, grip.map(|g| g.first)) else {
                continue;
            };
            let other = grip.and_then(|g| g.second).and_then(|_| {
                let own = &self.joints[hand];
                hands.iter().copied().find(|b| {
                    let j = &self.joints[*b];
                    j.own == own.own && j.side == -own.side && *b != hand
                })
            });
            for hand in [Some(hand), other].into_iter().flatten() {
                let palm = self.fingers(hand, thick);
                self.fists.push(Fist {
                    held,
                    hand,
                    at,
                    palm,
                });
            }
        }
    }

    /// Where on a thing a hand goes, and how thick it is there. What has no shaft there is not held by one.
    fn shaft(&self, held: usize, first: Option<V3>) -> Option<(V3, f32)> {
        const NEAR: f32 = 0.09;
        let name = &self.model.bones[held].name;
        let from = first.unwrap_or([0.0; 3]);
        let near = self.model.parts.iter().filter_map(|p| {
            let Solid::Limb { to, from_r, to_r } = p.shape else {
                return None;
            };
            if p.bone != *name || p.toward.is_some() || p.turn != [0.0; 3] {
                return None;
            }
            let long: f32 = to.iter().map(|v| v * v).sum();
            let along: f32 = (0..3).map(|i| (from[i] - p.at[i]) * to[i]).sum();
            let along = (along / long.max(1e-6)).clamp(0.0, 1.0);
            let at: V3 = std::array::from_fn(|i| p.at[i] + to[i] * along);
            let off: f32 = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum();
            Some((off.sqrt(), at, from_r + (to_r - from_r) * along))
        });
        let (off, at, thick) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        match first {
            Some(first) => Some((first, thick)),
            None => (off < NEAR).then_some((at, thick)),
        }
    }

    /// Fingers around something so thick, and where they are. The hand is behind it and they are before it, so that it goes
    /// through a fist, and is seen to.
    fn fingers(&mut self, hand: usize, thick: f32) -> V3 {
        let bone = &self.model.bones[hand];
        let parent = bone.parent.as_deref().and_then(|p| self.numbered(p));
        let arm =
            parent.is_some_and(|p| self.joints[p].role == ARM || self.joints[p].role == ELBOW);
        let way = if arm { bone.at } else { [0.0, 0.5, -0.8] };
        let long = way.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
        let name = bone.name.clone();
        let own = |p: &&Part| p.bone == name && !self.model.skins[p.skin].is_mark();
        let first = self.model.parts.iter().find(own);
        let wide = |p: &Part| match p.shape {
            Solid::Ball(r) => r,
            Solid::Egg(h) => (h[1] + h[2]) * 0.5,
            Solid::Box(h, _) => h[1].min(h[2]),
            Solid::Drum { r, .. } => r,
            Solid::Limb { from_r, .. } => from_r,
            _ => 0.03,
        };
        let first = first.map(|p| (p.skin, wide(p)));
        let far = first.map_or(0.0, |f| f.1 * 0.75 + thick * 0.5).max(0.035);
        let palm = way.map(|v| v / long * far);
        if let Some((skin, wide)) = first {
            let tube = (wide * 0.5).max(0.024);
            // Claws are the ends of the fingers, on the far side of it.
            let out = palm.map(|v| v / far * (far + thick + tube));
            for p in self
                .model
                .parts
                .iter_mut()
                .filter(|p| p.bone == name && p.skin != skin)
            {
                if let Solid::Limb { to, from_r, .. } = &mut p.shape
                    && *from_r < tube
                {
                    let long = to.iter().map(|v| v * v).sum::<f32>().sqrt();
                    p.at = [p.at[0], out[1] + long * 0.4, out[2]];
                    *to = [0.0, -long * 0.8, 0.0];
                }
            }
            self.model.parts.push(Part {
                bone: name,
                skin,
                shape: Solid::Ring {
                    r: thick + tube * 0.4,
                    tube,
                },
                at: palm,
                turn: [0.0, 90.0, 0.0],
                mirror: false,
                join: Join::Soft(0.01),
                toward: None,
                and: None,
                link: false,
            });
        }
        palm
    }

    /// In its palm: where a hand has what it holds.
    fn palm(&self, hand: usize, held: usize) -> V3 {
        let own = |f: &&Fist| f.hand == hand && f.held == held;
        self.fists.iter().find(own).map_or([0.0; 3], |f| f.palm)
    }

    pub(crate) fn limbs(&mut self, sketch: &'a Sketch, p: Place<'_>) {
        for l in &sketch.limbs {
            if l.bones.iter().any(|b| p.lacks(b)) {
                continue;
            }
            self.repeat(l.times.as_ref(), |b| b.limb(l, p));
        }
        for g in sketch.grips.iter().filter(|g| !p.lacks(&g.bone)) {
            self.grip(g, p);
        }
    }

    fn limb(&mut self, l: &LimbSketch, p: Place<'_>) {
        let Some(end) = l.bones.last() else { return };
        for &side in self.sides(end, p) {
            let mark = self.scope.mark();
            (self.scope).set("side", if side == 0.0 { p.side } else { side });
            let bones = l.bones.iter().map(|b| self.find(b, p, side));
            // Less than all of its bones are no limb.
            if let Some(bones) = bones.collect::<Option<Vec<usize>>>() {
                let bends = three(&l.bends, &self.scope);
                let flip = p.flip ^ (side < 0.0);
                let gives = l.gives.as_ref().and_then(|(on, most)| {
                    let on = self.find(on, p, side)?;
                    Some((self.name(Some(on)), most.of(&self.scope) * p.scale))
                });
                let bones = bones.into_iter().map(|b| self.name(Some(b))).collect();
                self.model.limbs.push(Limb {
                    bones,
                    bends: if flip { across(bends) } else { bends },
                    opens: l.opens,
                    gives,
                });
            }
            self.scope.back(mark);
        }
    }

    fn grip(&mut self, g: &GripSketch, p: Place<'_>) {
        for &side in self.sides(&g.bone, p) {
            let Some(bone) = self.find(&g.bone, p, side) else {
                continue;
            };
            let flip = p.flip ^ (side < 0.0);
            let place = |v| {
                let v = times(three(v, &self.scope), p.scale);
                if flip { across(v) } else { v }
            };
            let second = g.second.as_ref().map(|s| {
                let at = place(s);
                (at, g.to.as_ref().map_or(at, place))
            });
            let first = place(&g.first);
            self.grips.push(Grip {
                bone,
                first,
                second,
            });
        }
    }

    /// The number of a bone by its name.
    fn numbered(&self, name: &str) -> Option<usize> {
        self.model.bones.iter().position(|b| b.name == name)
    }

    /// The ends of all limbs.
    pub(crate) fn ends(&self) -> Vec<usize> {
        let ends = self.model.limbs.iter().filter_map(|l| l.bones.last());
        ends.filter_map(|n| self.numbered(n)).collect()
    }

    /// Whether it goes on legs with joints: what lifts feet higher, or puts weight on them, is for these.
    pub(crate) fn kneed(&self) -> bool {
        (self.ends().iter()).any(|b| self.joints[*b].phase.is_some())
    }

    /// Of two bones that are next to each other in a limb the upper one, which turns as the way between them does.
    pub(crate) fn upper(&self, a: usize, b: usize) -> Option<usize> {
        let [a_, b_] = [a, b].map(|i| self.model.bones[i].name.as_str());
        let mut limbs = self.model.limbs.iter();
        limbs.find_map(|l| {
            let mut pairs = l.bones.windows(2);
            pairs.find_map(|w| match (w[0].as_str(), w[1].as_str()) {
                (x, y) if x == a_ && y == b_ => Some(a),
                (x, y) if x == b_ && y == a_ => Some(b),
                _ => None,
            })
        })
    }

    /// The hand that something hangs on.
    fn holder(&self, bone: usize, ends: &[usize]) -> Option<usize> {
        let up = |b: &usize| {
            let parent = self.model.bones[*b].parent.as_deref();
            parent.and_then(|p| self.numbered(p))
        };
        std::iter::successors(up(&bone), up).find(|b| ends.contains(b))
    }

    /// The bone with a role that is meant from one with this joint: one on its side, or else any.
    fn seen(&self, role: u64, from: &Joint) -> Option<usize> {
        let is = |same: bool| {
            let mut all = self.joints.iter();
            all.position(|j| j.role == role && (!same || j.side == from.side))
        };
        is(true).or_else(|| is(false))
    }

    /// Where a hand holds a bone. The one it hangs on goes to where it is, for when it stands by itself.
    fn held(&self, hand: usize, on: usize) -> Option<Aim> {
        let holder = self.holder(on, &self.ends());
        if holder == Some(hand) {
            let own = self.fists.iter().find(|f| f.hand == hand && f.held == on);
            let (at, palm) = own.map_or(([0.0; 3], [0.0; 3]), |f| (f.at, f.palm));
            return Some(Aim::Hold { at, to: at, palm });
        }
        let g = self.grips.iter().find(|g| g.bone == on)?;
        let (at, to) = if holder.is_none() && self.joints[hand].side >= 0.0 {
            (g.first, g.first)
        } else {
            g.second?
        };
        let palm = self.palm(hand, on);
        Some(Aim::Hold { at, to, palm })
    }
}

impl Clips {
    /// What a clip wants, for every bone it is wanted of.
    pub fn want(&mut self, body: &mut Body<'_>, goals: &[GoalSketch], shape: Shape) {
        for g in goals {
            for b in 0..body.joints.len() {
                if body.joints[b].role == g.role.key {
                    self.wants(body, g, b, shape);
                }
            }
        }
    }

    fn wants(&mut self, body: &mut Body<'_>, g: &GoalSketch, b: usize, shape: Shape) {
        let j = &body.joints[b];
        let (flip, side, i, n) = (j.flip, j.side, j.i, j.n);
        if g.aim == Wish::Lands {
            self.lands(body, g, b);
            return;
        }
        let on = match &g.on {
            None => None,
            Some(w) => match body.seen(w.key, j) {
                // Nothing to see it from, or to hold.
                None => return,
                on => on,
            },
        };
        let end = body.ends().contains(&b);
        let aim = match (g.aim, on) {
            (Wish::Reach, _) if end => Aim::Reach,
            // A hand without an elbow would leave its arm.
            (Wish::At, _) if end || j.role != HAND => Aim::At,
            (Wish::Way, _) => Aim::Way,
            (Wish::Edge, _) => Aim::Edge,
            (Wish::Level, _) => Aim::Level,
            (Wish::Look, _) => {
                let own = Some(body.model.bones[b].name.as_str());
                let mut all = body.joints.iter().zip(&body.model.bones);
                let hand = all.find(|(j, m)| j.role == HAND && m.parent.as_deref() == own);
                hand.map_or(Aim::Look, |(_, m)| Aim::Point(m.at))
            }
            (Wish::Hold, Some(on)) if end => match body.held(b, on) {
                Some(aim) => aim,
                None => return,
            },
            // A hand without an elbow, or nothing to hold.
            _ => return,
        };
        let mark = body.scope.mark();
        body.scope.set("side", side);
        body.scope.set("i", i);
        body.scope.set("n", n);
        let scope = &body.scope;
        if g.when.as_ref().is_none_or(|w| w.of(scope) > 0.0) {
            let place = |v| if flip { across(v) } else { v };
            let keys = g.keys.iter().map(|(t, v)| (*t, place(three(v, scope))));
            let keys: Vec<(f32, V3)> = keys.collect();
            let share = g.share.iter().map(|(t, s)| (*t, [s.of(scope); 3]));
            let share: Vec<(f32, V3)> = share.collect();
            // As with tracks, every drawing is worked out by itself.
            let held = |keys: &[(f32, V3)]| -> Vec<(f32, V3)> {
                if keys.is_empty() {
                    return Vec::new();
                }
                let each = (0..shape.frames).map(|f| {
                    let t = shape.time(f);
                    let t = if shape.once { t } else { t.rem_euclid(1.0) };
                    (shape.along(f), at_keys(keys, t, shape.once))
                });
                each.collect()
            };
            self.goals.push(Goal {
                bone: body.model.bones[b].name.clone(),
                aim,
                on: on.map_or_else(|| "root".into(), |on| body.model.bones[on].name.clone()),
                keys: held(&keys),
                share: held(&share).into_iter().map(|(t, s)| (t, s[0])).collect(),
                lands: None,
            });
        }
        body.scope.back(mark);
    }

    /// What a clip wants to be where something comes down: in this clip or in one before it.
    fn lands(&mut self, body: &mut Body<'_>, g: &GoalSketch, b: usize) {
        let (Some(on), Some((time, made))) = (&g.on, g.keys.first()) else {
            return;
        };
        let Some((clip, along)) = Shape::moment(*time, &body.moments) else {
            return;
        };
        let mark = body.scope.mark();
        let mut of = Vec::new();
        for (j, bone) in body.joints.iter().zip(&body.model.bones) {
            if j.role != on.key || j.brought {
                continue;
            }
            body.scope.set("side", j.side);
            body.scope.set("i", j.i);
            body.scope.set("n", j.n);
            body.scope.set("phase", j.phase.unwrap_or(0.0));
            if g.which.as_ref().is_none_or(|w| w.of(&body.scope) > 0.0) {
                of.push(bone.name.clone());
            }
        }
        body.scope.back(mark);
        if !of.is_empty() {
            self.goals.push(Goal {
                bone: body.model.bones[b].name.clone(),
                aim: Aim::Lands,
                on: "root".into(),
                keys: vec![(0.0, three(made, &body.scope))],
                share: Vec::new(),
                lands: Some(Landing {
                    clip,
                    time: along,
                    of,
                }),
            });
        }
    }

    /// The other hand on what takes two, in every clip that does not say what else it does.
    pub fn grasp(&mut self, body: &Body<'_>) {
        for f in &body.fists {
            // The other hand of two is for later.
            if body.holder(f.held, &[f.hand]) != Some(f.hand) {
                continue;
            }
            let name = |b: usize| body.model.bones[b].name.clone();
            self.goals.push(Goal {
                bone: name(f.held),
                aim: Aim::Grip {
                    at: f.at,
                    palm: f.palm,
                },
                on: name(f.hand),
                keys: Vec::new(),
                share: Vec::new(),
                lands: None,
            });
        }
        let ends = body.ends();
        for g in &body.grips {
            let Some(first) = body.holder(g.bone, &ends) else {
                continue;
            };
            let (own, name) = (&body.joints[first], |b: usize| &body.model.bones[b].name);
            let other = ends.iter().copied().find(|b| {
                let j = &body.joints[*b];
                *b != first && j.role == own.role && j.own == own.own && j.side == -own.side
            });
            let Some(other) = other else { continue };
            let busy = |g: &Goal| g.bone == *name(other) && !matches!(g.aim, Aim::Way | Aim::Edge);
            if self.goals.iter().any(busy) {
                continue;
            }
            if let Some(aim) = body.held(other, g.bone) {
                self.goals.push(Goal {
                    bone: name(other).clone(),
                    aim,
                    on: name(g.bone).clone(),
                    keys: Vec::new(),
                    share: Vec::new(),
                    lands: None,
                });
            }
        }
    }
}
