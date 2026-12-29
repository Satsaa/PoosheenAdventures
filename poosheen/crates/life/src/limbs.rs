//! Limbs and grips of a body, and what clips want of its hands and head, worked out for each bone there is. A pose then
//! does it: see `art::limb`.

use crate::body::{Body, Joint, Place, across, three, times};
use crate::motion::{Clips, Shape, at_keys};
use content::creature::{GoalSketch, GripSketch, LimbSketch, Sketch, Wish};
use content::formula::Word;
use content::limb::{Aim, Goal, Limb};
use content::model::V3;

const HAND: u64 = Word::key("hand");

/// Where hands go on a bone.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    bone: usize,
    first: V3,
    second: Option<(V3, V3)>,
}

impl<'a> Body<'a> {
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
            let at = [0.0; 3];
            return Some(Aim::Hold { at, to: at });
        }
        let g = self.grips.iter().find(|g| g.bone == on)?;
        let (at, to) = if holder.is_none() && self.joints[hand].side >= 0.0 {
            (g.first, g.first)
        } else {
            g.second?
        };
        Some(Aim::Hold { at, to })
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
            });
        }
        body.scope.back(mark);
    }

    /// The other hand on what takes two, in every clip that does not say what else it does.
    pub fn grasp(&mut self, body: &Body<'_>) {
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
                });
            }
        }
    }
}
