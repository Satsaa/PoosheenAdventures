//! What a pose does for limbs and goals, once every bone is where its tracks have put it: bodies go down on their legs, limbs
//! get their joints, hands and blades go where a clip wants them, and what hangs on any of that goes along.

use crate::limb::{Opens, between, reach, sinks, three, two};
use crate::pose::{Joint, Local, Names, ground, keyed};
use crate::vec::{Mat, add, cross, dot, each, len, mul, sub, unit};
use content::Model;
use content::limb::{Aim, Goal};
use content::model::{Clip, V3};
use std::collections::BTreeMap;

const UP: V3 = [0.0, 0.0, 1.0];
/// So many degrees a neck turns, of its own, to look at something.
const LOOKS: f32 = 55.0;

/// A pose on its way.
pub struct Posed<'a> {
    locals: &'a [Local],
    /// The same bones at rest, seen from the same side.
    rest: &'a [Joint],
    facing: Mat,
    depth: f32,
    now: Vec<Joint>,
    /// How much farther each has trodden toward the viewer than it is in `now`.
    more: Vec<f32>,
    /// Put where it is by itself, so that it no longer goes along with its parent.
    set: Vec<bool>,
    /// How much of the way a clip has taken each from where it hangs.
    apart: Vec<f32>,
}

/// From where a leg hangs to where its foot wants to be, and how far it reaches.
type Leg = (V3, V3, f32);

/// A limb by the numbers of its bones.
struct Known {
    bones: Vec<usize>,
    /// From each to the next, as the first of the two sees it.
    ways: Vec<V3>,
    long: Vec<f32>,
    bends: V3,
    opens: Opens,
    /// Nothing else starts where it does, so that turns with it.
    alone: bool,
}

impl Known {
    fn end(&self) -> usize {
        self.bones[self.bones.len() - 1]
    }

    /// The nearest and the farthest its end can be.
    fn reach(&self) -> [f32; 2] {
        let [near, most] = reach([self.long[0], self.long[1]], self.opens);
        let low = self.long.get(2).copied().unwrap_or(0.0);
        [(near - low).max(0.0), most + low]
    }
}

fn mix(a: V3, b: V3, share: f32) -> V3 {
    add(mul(a, 1.0 - share), mul(b, share))
}

impl<'a> Posed<'a> {
    pub fn new(
        locals: &'a [Local],
        now: Vec<Joint>,
        rest: &'a [Joint],
        facing: Mat,
        depth: f32,
    ) -> Self {
        let mut more: Vec<f32> = Vec::with_capacity(now.len());
        for l in locals {
            let on = l.parent.map_or(0.0, |p| more[p]);
            let parent = l.parent.map_or(ground(facing), |p| now[p]);
            more.push(on + l.more(&parent, depth));
        }
        Self {
            set: vec![false; now.len()],
            apart: vec![0.0; now.len()],
            locals,
            rest,
            facing,
            depth,
            now,
            more,
        }
    }

    pub fn done(mut self) -> Vec<Joint> {
        for (j, more) in self.now.iter_mut().zip(&self.more) {
            j.at[1] += more;
        }
        self.now
    }

    pub fn solve(&mut self, model: &Model, names: &Names<'_>, clip: &Clip, t: f32) {
        let limbs: Vec<(Known, Option<(usize, f32)>)> = (model.limbs.iter())
            .filter_map(|l| {
                let bones: Vec<usize> = l.bones.iter().map(|b| names.of(b)).collect();
                // One of a drawing that was left out, such as a form without arms.
                if !(3..=4).contains(&bones.len()) || bones.contains(&0) {
                    return None;
                }
                let gives = l.gives.as_ref().map(|(b, most)| (names.of(b), *most));
                let starts = |o: &&content::limb::Limb| o.bones[0] == l.bones[0];
                let alone = model.limbs.iter().filter(starts).count() == 1;
                Some((
                    Known {
                        alone,
                        ..self.known(bones, l.bends, l.opens)
                    },
                    gives,
                ))
            })
            .collect();
        if clip.loose {
            limbs.iter().for_each(|l| self.trail(&l.0));
            return;
        }
        let mut down: BTreeMap<usize, (f32, Vec<Leg>)> = BTreeMap::new();
        for (l, gives) in &limbs {
            if let Some((bone, most)) = gives.filter(|g| g.0 > 0 && self.shown(l)) {
                let legs = &mut down.entry(bone).or_insert((most, Vec::new())).1;
                let [hip, foot] = [l.bones[0], l.end()].map(|b| self.now[b].at);
                legs.push((hip, foot, l.reach()[1]));
            }
        }
        for (bone, (most, legs)) in down {
            let by = sinks(&legs).min(most);
            if by > 0.0 {
                self.now[bone].at[2] -= by;
                self.follow(bone);
            }
        }
        for (l, _) in &limbs {
            self.bend(l, self.now[l.end()].at, 0.0);
        }

        let mut goals: Vec<&Goal> = clip.goals.iter().collect();
        goals.sort_by_key(|g| g.aim.turn());
        for g in goals {
            let share: Vec<(f32, V3)> = g.share.iter().map(|k| (k.0, [k.1; 3])).collect();
            let share = keyed(&share, clip.once, t).map_or(1.0, |s| s[0].clamp(0.0, 1.0));
            let known = |n: &str| Some(names.of(n)).filter(|i| *i > 0 || n == "root");
            let (Some(bone), Some(on)) = (known(&g.bone), known(&g.on)) else {
                continue;
            };
            if share <= 0.0 {
                continue;
            }
            let value = keyed(&g.keys, clip.once, t).unwrap_or([0.0; 3]);
            let limb = limbs.iter().map(|l| &l.0).find(|l| l.end() == bone);
            self.goal(g.aim, [bone, on], limb, value, share);
        }
    }

    fn goal(
        &mut self,
        aim: Aim,
        [bone, on]: [usize; 2],
        limb: Option<&Known>,
        value: V3,
        share: f32,
    ) {
        let own = self.now[bone];
        match aim {
            Aim::Reach => {
                let Some(l) = limb else { return };
                let long: f32 = l.long.iter().sum();
                let way = self.now[on].turn.times(mul(value, long));
                let goal = add(self.now[l.bones[0]].at, way);
                self.bend(l, mix(own.at, goal, share), share);
            }
            Aim::At => {
                let goal = mix(own.at, self.place(on, value), share);
                if let Some(l) = limb {
                    self.bend(l, goal, share);
                } else {
                    self.now[bone].at = goal;
                    self.more[bone] += (self.more[on] - self.more[bone]) * share;
                    self.set[bone] = true;
                    self.apart[bone] = share;
                    self.follow(bone);
                }
            }
            Aim::Way => {
                let way = unit(self.now[on].turn.times(value));
                self.lean(bone, way, share);
            }
            Aim::Edge => {
                let up = unit(own.turn.times(UP));
                let side = own.turn.times([1.0, 0.0, 0.0]);
                let square = |v: V3| sub(v, mul(up, dot(v, up)));
                let (side, to) = (square(side), square(self.now[on].turn.times(value)));
                if len(side) > 1e-3 && len(to) > 1e-2 {
                    let turn = between(side, mix(unit(side), unit(to), share));
                    self.now[bone].turn = turn.then(&own.turn);
                    self.follow(bone);
                }
            }
            Aim::Grip { at, palm } => {
                if self.now[bone].scale.iter().all(|s| *s < 0.02) {
                    return;
                }
                let deep = self.palm(on, bone, palm);
                let share = 1.0 - self.apart[bone];
                let off = sub(add(self.now[on].at, deep), self.place(bone, at));
                self.now[bone].at = add(own.at, mul(off, share));
                self.set[bone] = true;
                self.follow(bone);
                if share > 0.5 {
                    self.close(on, bone, palm, deep);
                }
            }
            Aim::Hold { at, to, palm } => {
                // What is not to be seen cannot be held.
                if self.now[on].scale.iter().all(|s| *s < 0.02) {
                    return;
                }
                // Nor is there anything to go to while it only hangs on this hand.
                if self.hangs(on, bone) && !self.set[on] {
                    return;
                }
                let Some(l) = limb else { return };
                let (at, to) = (self.place(on, at), self.place(on, to));
                let (from, [_, most]) = (self.now[l.bones[0]].at, l.reach());
                let goal = nearest(from, most, at, to);
                // What is much too far away is let go of, and not reached after.
                let over = (len(sub(goal, from)) - most) / (0.25 * most).max(1e-6);
                let share = share * (1.0 - over).clamp(0.0, 1.0);
                if share <= 0.0 {
                    return;
                }
                self.bend(l, mix(own.at, goal, share), share);
                if len(palm) > 0.0 {
                    // Which side of it the hand is on depends on where the arm comes from.
                    let deep = self.palm(bone, on, palm);
                    let goal = sub(goal, deep);
                    self.bend(l, mix(own.at, goal, share), share);
                    if share > 0.5 {
                        self.close(bone, on, palm, deep);
                    }
                }
            }
            Aim::Level => {
                let Some(parent) = self.locals[bone].parent else {
                    return;
                };
                // As it would be on a parent that is as it rests.
                let own = self.now[parent].turn.flipped().then(&own.turn);
                let level = self.rest[parent].turn.then(&own).times(UP);
                self.lean(bone, level, share);
            }
            Aim::Look => {
                let front = self.facing.times([0.0, 1.0, 0.0]);
                let front = self.rest[bone].turn.flipped().times(front);
                self.face(bone, front, self.place(on, value), share, LOOKS);
            }
            // Not before all is where it is: see `pose`.
            Aim::Lands => {}
            Aim::Point(at) => self.face(bone, at, self.place(on, value), share, 180.0),
        }
    }

    /// From the middle of a hand to what it holds: on the far side of it from its arm, and square to what is held. Along an
    /// arm that goes the same way as that it is before the hand.
    fn palm(&self, hand: usize, held: usize, palm: V3) -> V3 {
        let (h, up) = (&self.now[hand], unit(self.now[held].turn.times(UP)));
        let far = h.turn.times(each(h.scale, palm));
        let square = |v: V3| sub(v, mul(up, dot(v, up)));
        let front = self.facing.times([0.0, 1.0, 0.0]);
        let way = add(square(far), mul(square(front), 0.25 * len(far)));
        let way = if len(way) < 1e-5 * len(far) {
            self.now[held].turn.times([1.0, 0.0, 0.0])
        } else {
            unit(way)
        };
        mul(way, len(far))
    }

    /// Turns a hand until what it holds lies along its x and in its palm. What it holds stays as it is.
    fn close(&mut self, hand: usize, held: usize, palm: V3, deep: V3) {
        if len(deep) < 1e-4 {
            return;
        }
        // Choose which end of the shaft the fingers point toward at rest. Choosing the nearer end anew in each
        // drawing turns the wrist half around when the shaft swings past a right angle.
        let x = [1.0, 0.0, 0.0];
        let way = unit(palm);
        let side = sub(x, mul(way, way[0]));
        let along = dot(
            self.rest[hand].turn.times(side),
            self.rest[held].turn.times(UP),
        );
        // At right angles, use opposite grips for the two hands.
        let reverse = along < -1e-4
            || (along.abs() <= 1e-4 && dot(self.rest[hand].at, self.facing.times(x)) > 1e-4);
        let shaft = self.now[held]
            .turn
            .times(if reverse { mul(UP, -1.0) } else { UP });

        // Match both directions together, even when the shaft points exactly opposite the hand's x.
        let axes = |out: V3, along: V3| {
            let z = unit(out);
            let y = unit(cross(z, along));
            Mat([cross(y, z), y, z])
        };
        let local = axes(each(self.now[hand].scale, palm), x);
        self.now[hand].turn = axes(deep, shaft).flipped().then(&local);
        self.follow(hand);
    }

    /// Turns a bone until something on it is on the way to a place, by so many degrees at most.
    fn face(&mut self, bone: usize, front: V3, to: V3, share: f32, most: f32) {
        let own = self.now[bone];
        let to = sub(to, own.at);
        if len(to) < 1e-3 || len(front) < 1e-3 {
            return;
        }
        let (from, to) = (unit(own.turn.times(front)), unit(to));
        let off = dot(from, to).clamp(-1.0, 1.0).acos().to_degrees();
        let turn = between(from, mix(from, to, share * (most / off.max(most))));
        self.now[bone].turn = turn.then(&own.turn);
        self.follow(bone);
    }

    /// Turns the up of a bone toward a way.
    fn lean(&mut self, bone: usize, way: V3, share: f32) {
        let up = unit(self.now[bone].turn.times(UP));
        let turn = between(up, mix(up, way, share));
        self.now[bone].turn = turn.then(&self.now[bone].turn);
        self.follow(bone);
    }

    /// A place on a bone.
    fn place(&self, on: usize, v: V3) -> V3 {
        let j = &self.now[on];
        add(j.at, j.turn.times(each(j.scale, v)))
    }

    fn known(&self, bones: Vec<usize>, bends: V3, (least, most): (f32, f32)) -> Known {
        let ways: Vec<V3> = (bones.windows(2))
            .map(|w| {
                let [a, b] = [&self.rest[w[0]], &self.rest[w[1]]];
                a.turn.flipped().times(sub(b.at, a.at))
            })
            .collect();
        Known {
            long: ways.iter().map(|w| len(*w)).collect(),
            ways,
            bones,
            bends,
            opens: Opens { least, most },
            alone: false,
        }
    }

    fn shown(&self, l: &Known) -> bool {
        let gone = |b: &usize| self.now[*b].scale.iter().all(|s| *s < 0.02);
        !l.bones.iter().any(gone)
    }

    /// Whether a bone goes along with another.
    fn hangs(&self, bone: usize, on: usize) -> bool {
        let up = |b: &usize| self.locals[*b].parent;
        std::iter::successors(up(&bone), up).any(|b| b == on)
    }

    /// Takes the end of a limb to a place, or as near as it comes. The more of it is the wish of a clip, the more it bends
    /// as limbs do and the less as its tracks have it.
    fn bend(&mut self, l: &Known, goal: V3, share: f32) {
        if !self.shown(l) {
            return;
        }
        let start = l.bones[0];
        let from = self.now[start].at;
        let hung = self.locals[start].parent;
        let bends = hung
            .map_or(self.facing, |p| self.now[p].turn)
            .times(l.bends);
        let mut side = unit(bends);
        if self.hangs(l.bones[1], start) {
            let along = unit(sub(self.now[l.end()].at, from));
            let knee = sub(self.now[l.bones[1]].at, from);
            let off = sub(knee, mul(along, dot(knee, along)));
            if len(off) > l.long[0] * 0.02 {
                side = mix(unit(off), side, share);
            }
        }
        let places = if let [a, b, c] = l.long[..] {
            let [ankle, foot] = [l.bones[2], l.bones[3]];
            let was = sub(self.rest[ankle].at, self.rest[foot].at);
            let lean = self.rest[foot].turn.flipped().times(was);
            let lean = self.now[foot].turn.times(lean);
            let leg = three(from, goal, [a, b, c], side, lean, l.opens);
            vec![from, leg.knee, leg.ankle, leg.foot]
        } else {
            let bent = two(from, goal, [l.long[0], l.long[1]], side, l.opens);
            vec![from, bent.middle, bent.end]
        };

        // What hangs on the limb itself starts again from it.
        for &b in &l.bones[1..] {
            if self.hangs(b, start) {
                self.set[b] = false;
            }
        }
        let all: f32 = l.long.iter().sum();
        let (first, last) = (self.more[start], self.more[l.end()]);
        let mut along = 0.0;
        for (k, &b) in l.bones.iter().enumerate() {
            if k > 0 {
                along += l.long[k - 1];
                self.now[b].at = places[k];
                self.more[b] = first + (last - first) * (along / all.max(1e-6));
                self.set[b] = true;
            }
            // A hip may have two legs, and is part of a body.
            let next = places.get(k + 1);
            if let Some(next) = next.filter(|_| k > 0 || l.alone || self.hangs(l.bones[1], start)) {
                let is = self.now[b].turn.times(l.ways[k]);
                let turn = between(is, sub(*next, places[k]));
                self.now[b].turn = turn.then(&self.now[b].turn);
            }
            self.follow(b);
        }
    }

    /// Leaves the joints where they are: only what is on the limb turns the way it goes.
    fn trail(&mut self, l: &Known) {
        if !self.shown(l) {
            return;
        }
        for &b in &l.bones[1..] {
            self.set[b] = true;
        }
        for (k, w) in l.bones.windows(2).enumerate() {
            if k > 0 || l.alone {
                let is = self.now[w[0]].turn.times(l.ways[k]);
                let turn = between(is, sub(self.now[w[1]].at, self.now[w[0]].at));
                self.now[w[0]].turn = turn.then(&self.now[w[0]].turn);
                self.follow(w[0]);
            }
        }
    }

    /// Puts all that hangs on a bone where it belongs now.
    fn follow(&mut self, bone: usize) {
        let mut moved = vec![false; self.now.len()];
        moved[bone] = true;
        for i in bone + 1..self.now.len() {
            let l = &self.locals[i];
            let Some(p) = l.parent.filter(|p| moved[*p] && !self.set[i]) else {
                continue;
            };
            let parent = self.now[p];
            self.now[i] = l.on(&parent, self.facing, 1.0);
            self.more[i] = self.more[p] + l.more(&parent, self.depth);
            moved[i] = true;
        }
    }
}

/// The first place on the way from one to another that is no farther than this, or else the one that is nearest.
fn nearest(from: V3, most: f32, at: V3, to: V3) -> V3 {
    let (off, way) = (sub(at, from), sub(to, at));
    let square = dot(way, way);
    let over = dot(off, off) - most * most;
    if over <= 0.0 || square < 1e-12 {
        return at;
    }
    let half = dot(off, way);
    let root = half * half - square * over;
    let along = if root < 0.0 {
        -half / square
    } else {
        (-half - root.sqrt()) / square
    };
    add(at, mul(way, along.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::{Camera, free, pose};
    use content::limb::Limb;
    use content::model::{Bone, Motion, Track};
    use core_::geom::Dir8;

    fn bone(name: &str, parent: Option<&str>, at: V3) -> Bone {
        Bone {
            name: name.into(),
            parent: parent.map(Into::into),
            at,
            ..Bone::default()
        }
    }

    fn limb(bones: &[&str], bends: V3) -> Limb {
        Limb {
            bones: bones.iter().map(|b| (*b).into()).collect(),
            bends,
            opens: content::limb::joint(),
            gives: None,
        }
    }

    fn track(bone: &str, of: Motion, to: V3) -> Track {
        Track {
            bone: bone.into(),
            of,
            waves: Vec::new(),
            keys: vec![(0.0, [0.0; 3]), (1.0, to)],
        }
    }

    fn goal(bone: &str, aim: Aim, on: &str, value: V3) -> Goal {
        Goal {
            bone: bone.into(),
            aim,
            on: on.into(),
            keys: vec![(0.0, value)],
            share: vec![(0.0, 0.0), (1.0, 1.0)],
            lands: None,
        }
    }

    /// Two legs, two arms with elbows, a staff in the right hand, and a head.
    fn somebody() -> Model {
        let mut m = Model {
            front: 0.6,
            ..Model::default()
        };
        m.bones = vec![
            bone("body", None, [0.0, 0.0, 0.9]),
            bone("head", Some("body"), [0.0, 0.0, 0.7]),
        ];
        for (side, x) in [("l", 1.0), ("r", -1.0)] {
            let n = |b: &str| format!("{b}-{side}");
            m.bones.extend([
                bone(&n("hip"), Some("body"), [0.2 * x, 0.0, -0.1]),
                bone(&n("knee"), None, [0.2 * x, 0.1, 0.4]),
                bone(&n("foot"), None, [0.2 * x, 0.0, 0.0]),
                bone(&n("arm"), Some("body"), [0.3 * x, 0.0, 0.5]),
                bone(&n("elbow"), Some(&n("arm")), [0.05 * x, -0.05, -0.35]),
                bone(&n("hand"), Some(&n("elbow")), [0.0, 0.1, -0.35]),
            ]);
            let mut leg = limb(&[&n("hip"), &n("knee"), &n("foot")], [0.0, 1.0, 0.0]);
            leg.gives = Some(("body".into(), 0.5));
            m.limbs.push(leg);
            let arm = [&*n("arm"), &n("elbow"), &n("hand")];
            m.limbs.push(limb(&arm, [0.0, -1.0, -0.3]));
        }
        m.bones.push(bone("staff", Some("hand-r"), [0.0; 3]));
        m
    }

    fn at(m: &Model, name: &str) -> usize {
        Names::new(m).of(name)
    }

    fn long(m: &Model, all: &[Joint]) -> Vec<f32> {
        let pairs = m.limbs.iter().flat_map(|l| l.bones.windows(2));
        pairs
            .map(|w| len(sub(all[at(m, &w[0])].at, all[at(m, &w[1])].at)))
            .collect()
    }

    fn clip(tracks: Vec<Track>, goals: Vec<Goal>) -> Clip {
        Clip {
            frames: 9,
            once: true,
            tracks,
            goals,
            ..Clip::still()
        }
    }

    const PLAIN: Camera = Camera {
        px: 32.0,
        depth: 1.0,
        under: false,
    };

    /// All at once: a step, a lean, a hand led along, the other on the staff, the staff and the head with ways of their own.
    #[test]
    fn everything_holds_together() {
        let m = somebody();
        let was = long(&m, &crate::pose::rest(&m));
        let hold = Aim::Hold {
            at: [0.0, 0.0, 0.1],
            to: [0.0, 0.0, -0.4],
            palm: [0.0; 3],
        };
        let c = clip(
            vec![
                track("foot-l", Motion::Tread, [0.0, 0.45, 0.0]),
                track("foot-r", Motion::Tread, [0.0, -0.45, 0.0]),
                track("body", Motion::Turn, [25.0, 0.0, 10.0]),
            ],
            vec![
                goal("head", Aim::Level, "root", [0.0; 3]),
                goal("hand-l", hold, "staff", [0.0; 3]),
                goal("staff", Aim::Way, "body", [1.0, 0.4, 0.0]),
                goal("hand-r", Aim::Reach, "body", [0.2, 0.7, 0.1]),
            ],
        );
        for i in 0..=100 {
            let now = free(&m, &c, i as f32 / 100.0, PLAIN);
            for (now, was) in long(&m, &now).iter().zip(&was) {
                assert!((now - was).abs() < 2e-3, "{i}: {now} was {was}");
            }
        }
        let end = free(&m, &c, 1.0, PLAIN);
        let j = |n: &str| end[at(&m, n)];
        let foot = sub(j("foot-l").at, [0.2, 0.45, 0.0]);
        assert!(len(foot) < 1e-3, "it is not where it treads: {foot:?}");
        assert!(j("body").at[2] < 0.89, "the body goes down for that");
        let body = j("body").turn;
        let up = |n: &str| unit(j(n).turn.times(UP));
        let way = unit(body.times([1.0, 0.4, 0.0]));
        assert!(dot(up("staff"), way) > 0.999, "the staff points elsewhere");
        assert!(dot(up("head"), UP) > 0.999, "the head leans");
        let staff = sub(j("hand-l").at, j("staff").at);
        let along = dot(staff, up("staff"));
        assert!(len(sub(staff, mul(up("staff"), along))) < 2e-3 && (-0.41..0.11).contains(&along));
        let led = sub(j("hand-r").at, j("arm-r").at);
        let all: f32 = was[6..].iter().sum();
        assert!(len(sub(led, body.times(mul([0.2, 0.7, 0.1], all)))) < 2e-3);
        assert_eq!(j("staff").at, j("hand-r").at);
    }

    #[test]
    fn rig_snapping_preserves_limbs_and_grip() {
        use crate::pose::RigSnap;
        let m = somebody();
        let was = long(&m, &crate::pose::rest(&m));
        let c = clip(
            vec![
                track("foot-l", Motion::Tread, [0.0, 0.41, 0.0]),
                track("body", Motion::Turn, [22.0, 0.0, 8.0]),
                track("head", Motion::Move, [0.017, 0.013, -0.024]),
            ],
            vec![goal("hand-r", Aim::Reach, "body", [0.2, 0.7, 0.1])],
        );
        for degrees in [0., 5., 10., 15., 30., 45.] {
            for pixels in [None, Some(false), Some(true)] {
                let snap = RigSnap { degrees, pixels };
                if snap == RigSnap::default() {
                    continue;
                }
                for view in Dir8::ALL {
                    for i in 0..=8 {
                        let j = snap.pose(&m, &c, i as f32 / 8., view, PLAIN);
                        for (a, b) in long(&m, &j).iter().zip(&was) {
                            assert!(
                                (a - b).abs() < 2e-3,
                                "{snap:?} {view:?}, frame {i}: {a} versus {b}"
                            );
                        }
                        assert_eq!(j[at(&m, "staff")].at, j[at(&m, "hand-r")].at);
                    }
                }
            }
        }
        let mut m = m;
        m.limbs.clear();
        let snap = RigSnap {
            degrees: 15.,
            pixels: Some(true),
        };
        let camera = Camera::new(&m, 32);
        let now = snap.pose(&m, &c, 1., Dir8::S, camera);
        assert_eq!(now[at(&m, "body")].turn, Mat::turn([15., 0., 15.]));
        for name in ["body", "head", "foot-l"] {
            for d in camera.flat(now[at(&m, name)].at) {
                let px = d * camera.px;
                assert!((px - px.round()).abs() < 1e-4);
            }
        }
    }

    /// Seen from the front the ground is foreshortened and steps go along with it. Feet are where they would be without
    /// limbs, from every side.
    #[test]
    fn feet_tread_as_far_as_the_ground_goes() {
        let m = somebody();
        let mut loose = m.clone();
        loose.limbs.clear();
        let step = vec![track("foot-l", Motion::Tread, [0.0, 0.3, 0.0])];
        let c = clip(step, Vec::new());
        let camera = Camera::new(&m, 32);
        for view in Dir8::ALL {
            let [a, b] = [&m, &loose].map(|m| pose(m, &c, 1.0, view, camera));
            for foot in ["foot-l", "foot-r"] {
                let i = at(&m, foot);
                assert!(len(sub(a[i].at, b[i].at)) < 1e-3, "{view:?} {foot}");
            }
        }
    }

    #[test]
    fn a_hand_keeps_the_same_grip_through_a_swing() {
        let palm = [0.0, 0.1, 0.0];
        let mut staff = bone("staff", Some("hand"), [0.0; 3]);
        staff.turn = [0.0, -90.0, 0.0];
        let mut m = Model {
            bones: vec![bone("hand", None, [-0.3, 0.0, 0.0]), staff],
            ..Model::default()
        };
        let mut grip = goal("staff", Aim::Grip { at: [0.0; 3], palm }, "hand", [0.0; 3]);
        grip.share.clear();
        let swing = track("staff", Motion::Turn, [0.0, 180.0, 0.0]);
        m.clips
            .insert("swing".into(), clip(vec![swing], vec![grip]));
        for m in [&m, &m.mirrored()] {
            let mut last = None;
            for i in 0..=32 {
                let j = free(m, &m.clips["swing"], i as f32 / 32.0, PLAIN);
                let (h, s) = (j[at(m, "hand")], j[at(m, "staff")]);
                assert!(len(sub(add(h.at, h.turn.times(palm)), s.at)) < 1e-4);
                let side = h.turn.times([1.0, 0.0, 0.0]);
                assert!(dot(side, s.turn.times(UP)).abs() > 0.999);
                if let Some(was) = last.replace(side) {
                    assert!(dot(was, side) > 0.95, "wrist flipped at drawing {i}");
                }
            }
        }
    }

    /// The boulder goes its own way and takes both hands along.
    #[test]
    fn hands_go_along_with_what_they_carry() {
        let mut m = somebody();
        m.bones.push(bone("load", None, [0.0, 0.5, 0.2]));
        let hold = |x: f32| Aim::Hold {
            at: [x, 0.0, 0.0],
            to: [x, 0.0, 0.0],
            palm: [0.0; 3],
        };
        let c = clip(
            Vec::new(),
            vec![
                goal("load", Aim::At, "body", [0.0, 0.35, 0.6]),
                goal("hand-l", hold(0.2), "load", [0.0; 3]),
                goal("hand-r", hold(-0.2), "load", [0.0; 3]),
            ],
        );
        let end = free(&m, &c, 1.0, PLAIN);
        let load = end[at(&m, "load")].at;
        for (hand, x) in [("hand-l", 0.2), ("hand-r", -0.2)] {
            let off = sub(end[at(&m, hand)].at, add(load, [x, 0.0, 0.0]));
            assert!(len(off) < 2e-3, "{hand}: {off:?}");
        }
    }

    /// Worn and held things bring their limbs along, in their size, and mirror images bend the other way.
    #[test]
    fn limbs_go_with_their_model() {
        let mut m = somebody();
        // Treading is for those who walk by themselves: it is as far as the ground goes by, and in no size.
        let step = vec![track("foot-l", Motion::Move, [0.0, 0.3, 0.0])];
        let reach = goal("hand-r", Aim::Reach, "body", [-0.3, 0.6, 0.0]);
        m.clips.insert("idle".into(), clip(step, vec![reach]));
        let own = free(&m, &m.clips["idle"], 1.0, PLAIN);

        let other = m.mirrored();
        let seen = free(&other, &other.clips["idle"], 1.0, PLAIN);
        for (a, b) in own.iter().zip(&seen) {
            assert!(len(sub(a.at, [-b.at[0], b.at[1], b.at[2]])) < 1e-3);
        }

        let mut stand = Model {
            bones: vec![bone("top", None, [0.0, 0.0, 1.0])],
            ..Model::default()
        };
        stand.clips.insert("idle".into(), m.clips["idle"].clone());
        let c = stand.clips.get_mut("idle").expect("idle");
        (c.tracks, c.goals) = (Vec::new(), Vec::new());
        let both = stand.showing("top", &m, 0.5);
        let on = free(&both, &both.clips["idle"], 1.0, PLAIN);
        let last = on.len() - own.len() + 1;
        for (a, b) in own[1..].iter().zip(&on[last..]) {
            let want = add(mul(a.at, 0.5), [0.0, 0.0, 1.0]);
            assert!(len(sub(want, b.at)) < 1e-3, "{want:?} {:?}", b.at);
        }
    }

    /// Whatever the body does, the head and an arm without an elbow are turned to what they want.
    #[test]
    fn heads_look_and_arms_point() {
        let mut m = somebody();
        m.bones.push(bone("fin", Some("body"), [0.3, 0.0, 0.5]));
        let to = [0.4, 3.0, 1.2];
        let point = Aim::Point([0.0, 0.1, -0.3]);
        let c = clip(
            vec![track("body", Motion::Turn, [-25.0, 0.0, 20.0])],
            vec![
                goal("head", Aim::Look, "root", to),
                goal("fin", point, "root", to),
            ],
        );
        let end = free(&m, &c, 1.0, PLAIN);
        for (name, on) in [("head", [0.0, 1.0, 0.0]), ("fin", [0.0, 0.1, -0.3])] {
            let j = end[at(&m, name)];
            let way = unit(sub(to, j.at));
            assert!(dot(unit(j.turn.times(on)), way) > 0.999, "{name}");
        }
    }

    #[test]
    fn a_hand_slides_as_far_as_it_has_to() {
        let (at, to) = ([2.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
        assert_eq!(nearest([1.9, 0.0, 0.0], 1.0, at, to), at);
        assert!(len(sub(nearest([0.0; 3], 1.0, at, to), [1.0, 0.0, 0.0])) < 1e-5);
        assert_eq!(nearest([0.5, 3.0, 0.0], 1.0, at, to), [0.5, 0.0, 0.0]);
    }
}
