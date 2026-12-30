//! Sketches put together into one model: formulas worked out, sides mirrored, features fixed to sockets.

use crate::creature::Chosen;
use crate::design::Design;
use crate::horn::Horn;
use crate::limbs::{Fist, Grip};
use content::creature::{
    Above, Joined, MarkSketch, PartSketch, Plan, Sham, Side, Sketch, SkinSketch, Socket,
};
use content::formula::{Name, Num, Scope, Word};
use content::model::{Bone, Flow, Join, Mark, Model, Part, Shape, Skin, V3};
use content::{Light, Ref};

/// What clips need to know of a bone.
#[derive(Clone, Debug, Default)]
pub struct Joint {
    pub role: u64,
    /// 1 on the left, -1 on the right, 0 between.
    pub side: f32,
    /// Mirrored: moves the other way.
    pub flip: bool,
    pub i: f32,
    pub n: f32,
    /// When its foot is set down.
    pub phase: Option<f32>,
    pub follows: Vec<(usize, f32)>,
    /// Brought along by a clip rather than part of it.
    pub brought: bool,
    /// Of the plan itself, and not of a feature.
    pub own: bool,
    /// Lies where something comes out later, and is gone from then on.
    pub yields: bool,
    /// What it leaves to the other half of a joined body, as shares of how far it is turned: while it gets about or
    /// rests, and while it fights.
    pub leaves: [f32; 2],
    /// Share of how far it is moved that it does not go along with, as it sits on a waist.
    pub sits: f32,
}

/// Where a sketch goes.
#[derive(Clone, Copy)]
pub(crate) struct Place<'p> {
    /// Before the names of its bones.
    prefix: &'p str,
    /// The bone it is fixed to, and its own joint.
    on: Option<usize>,
    joint: Option<usize>,
    /// Where its joint is on that bone.
    at: V3,
    pub(crate) scale: f32,
    pub(crate) flip: bool,
    pub(crate) side: f32,
    i: f32,
    n: f32,
    /// It is a body, and not something on one.
    own: bool,
    /// Bones and sockets left out.
    gone: &'p [&'p Name],
}

impl Place<'_> {
    /// Where a body starts.
    pub(crate) const fn root() -> Self {
        Self {
            prefix: "",
            on: None,
            joint: None,
            at: ZERO,
            scale: 1.0,
            flip: false,
            side: 0.0,
            i: 1.0,
            n: 1.0,
            own: true,
            gone: &[],
        }
    }

    /// Whether there is nothing on a bone of this name, or no socket of it.
    pub(crate) fn lacks(&self, name: &Name) -> bool {
        self.gone.iter().any(|g| *g == name || g.fits(&name.text))
    }

    pub(crate) const fn flipped(self, flip: bool) -> Self {
        Self { flip, ..self }
    }

    pub(crate) const fn sized(self, scale: f32) -> Self {
        Self { scale, ..self }
    }
}

pub struct Body<'a> {
    pub design: Design<'a>,
    pub model: Model,
    /// As many as the model has bones.
    pub joints: Vec<Joint>,
    /// Where hands go on what is held.
    pub(crate) grips: Vec<Grip>,
    /// Hands that are closed around something.
    pub(crate) fists: Vec<Fist>,
    /// The clips of an attack that is being worked out, by name, and which of its times each is.
    pub(crate) moments: Vec<(String, f32, f32, u16)>,
    pub scope: Scope,
    pub lights: Vec<Light>,
    /// Names its features give it.
    pub names: Vec<&'a str>,
    skins: Vec<(usize, u64, usize)>,
    /// It passes for a thing, and has nothing on it by which it could be told from one until it wakes.
    pub feigns: bool,
    /// What is a horn, and gets what goes with one.
    pub(crate) horns: Vec<Horn>,
}

/// The skin of what is inside a horn, seen where it broke.
const CORE: &str = "core";
const ZERO: V3 = [0.0; 3];
/// Before the names of the upper half of a joined body, and before its numbers.
pub const UPPER: &str = "upper.";
const UP: &str = "up_";
/// What one half of a joined body leaves to the other: the upper one while it goes, the lower one while it fights.
const LEAVES: [f32; 2] = [0.6, 0.7];
/// The trunk of the upper half hardly moves on its own: the waist would be drawn out like a neck.
const SITS: f32 = 0.8;
/// Out of sight, whatever a clip adds.
pub const HIDDEN: f32 = -3.0;

pub(crate) fn three(n: &[Num; 3], s: &Scope) -> V3 {
    [n[0].of(s), n[1].of(s), n[2].of(s)]
}

pub(crate) fn times(v: V3, by: f32) -> V3 {
    v.map(|x| x * by)
}

/// Mirrored across x = 0: places, and turns.
pub(crate) fn across(v: V3) -> V3 {
    [-v[0], v[1], v[2]]
}
fn turned(v: V3) -> V3 {
    [v[0], -v[1], -v[2]]
}

/// How many of something, and the numbers it is known by.
fn count(n: Option<&Num>, scope: &Scope) -> usize {
    n.map_or(1, |n| n.of(scope).round().clamp(0.0, 64.0) as usize)
}

impl<'a> Body<'a> {
    pub fn new(design: Design<'a>, scope: Scope) -> Self {
        Self {
            design,
            model: Model {
                front: 0.6,
                ..Model::default()
            },
            joints: Vec::new(),
            grips: Vec::new(),
            fists: Vec::new(),
            moments: Vec::new(),
            scope,
            lights: Vec::new(),
            names: Vec::new(),
            skins: Vec::new(),
            feigns: false,
            horns: Vec::new(),
        }
    }

    /// The body itself, with the upper one it carries or the thing it is.
    pub fn plan(&mut self, plan: &'a Plan, upper: Option<&'a Plan>, sham: Option<&'a Sham>) {
        let above = upper.and_then(|u| Some((u, u.above.as_ref()?)));
        if let (Some(j), Some((u, a))) = (&plan.joined, above) {
            self.joined(j, &u.sketch, a);
        }
        if let Some(s) = sham {
            self.thing(s.thing);
        }
        self.body(&plan.sketch);
        if let Some((_, a)) = above {
            self.body(&a.sketch);
        }
        if let Some(s) = sham {
            self.body(&s.sketch);
        }
    }

    pub fn body(&mut self, sketch: &'a Sketch) {
        self.sketch(sketch, Place::root(), "", 0);
    }

    /// A thing of the world, whole, as a body.
    fn thing(&mut self, of: Ref<Model>) {
        let family = &self.design.content.models[of];
        let one = self
            .design
            .species()
            .fork("thing")
            .below(family.kin.len() + 1);
        let thing = family.member(one);
        self.feigns = true;
        // It is sized as a whole later on, along with its grain.
        for (name, v) in ["thing_x", "thing_y", "thing_z"]
            .into_iter()
            .zip(times(thing.bulk(), 1.0 / thing.size))
        {
            self.scope.set(name, v);
        }
        self.model.front = thing.front;
        self.joint(None, "body", ZERO, ZERO);
        let skins = self.model.skins.len();
        self.model.skins.extend(thing.skins.iter().cloned());
        let named = |b: &str| if matches!(b, "" | "root") { "body" } else { b }.to_owned();
        for b in &thing.bones {
            self.joints.push(Joint {
                role: Word::key(b.name.trim_end_matches(|c: char| c.is_ascii_digit())),
                i: 1.0,
                n: 1.0,
                ..Joint::default()
            });
            self.model.bones.push(Bone {
                parent: Some(named(b.parent.as_deref().unwrap_or("root"))),
                ..b.clone()
            });
        }
        self.model.parts.extend(thing.parts.iter().map(|p| Part {
            bone: named(&p.bone),
            skin: p.skin + skins,
            ..p.clone()
        }));
        self.model.marks.extend(thing.marks.iter().map(|m| Mark {
            bone: named(&m.bone),
            on: m.on.as_deref().map(named),
            skin: m.skin + skins,
            glint: m.glint.map(|g| g + skins),
            look: m.look.map(|(l, s)| (l, s + skins)),
            ..m.clone()
        }));
    }

    /// The upper body of one plan, set with a waist on the lower body of another.
    fn joined(&mut self, j: &'a Joined, upper: &'a Sketch, above: &Above) {
        let lower = &self.design.content.plans[j.lower.plan].sketch;
        let start = self.scope.mark();
        self.numbers(lower, "", &j.lower.dials);
        let place = Place {
            gone: &without(lower, &j.lower.without),
            ..Place::root()
        };
        self.drawing(lower, place, "", 0);
        let under = self.joints.len();
        let on = self.find(&j.on, Place::root(), 0.0);
        let (at, turn) = (three(&j.at, &self.scope), three(&j.turn, &self.scope));
        let size = j.size.of(&self.scope) * above.size;
        let wide = j.waist.0.of(&self.scope);
        let lows = self.scope.since(start);

        let after = self.scope.mark();
        self.numbers(upper, "upper", &above.dials);
        let ups = self.scope.since(after);
        let from = times(three(&j.from, &self.scope), -size);
        let narrow = j.waist.1.of(&self.scope) * size;
        let waist = self.joint(on, "waist", at, turn);
        let seat = self.joint(Some(waist), "seat", from, ZERO);
        let first = self.model.parts.len();
        let skin = self.skin(upper, &Word::new("main"));
        self.model.parts.push(Part {
            bone: "waist".into(),
            skin,
            shape: Shape::Limb {
                to: [0.0, 0.0, wide],
                from_r: wide,
                to_r: narrow,
            },
            at: ZERO,
            turn: ZERO,
            mirror: false,
            join: Join::Soft(wide * 0.6),
            toward: None,
            and: None,
            link: false,
        });
        let place = Place {
            prefix: UPPER,
            joint: Some(seat),
            scale: size,
            gone: &without(upper, &[&above.without[..], &j.bars].concat()),
            ..Place::root()
        };
        self.drawing(upper, place, "upper", 0);
        // The waist goes up to the trunk of the upper half, and that flows into it.
        let trunk = (seat + 1..self.joints.len())
            .find(|&b| self.model.bones[b].parent.as_deref() == Some("seat"));
        if let Some(b) = trunk {
            // Not as high as on the legs it had: the seat says where it is.
            self.model.bones[b].at = ZERO;
            self.joints[b].sits = SITS;
            let trunk = self.model.bones[b].name.clone();
            let grown = &mut self.model.parts[first..];
            grown[0].toward = Some(trunk.clone());
            let meets = grown[1..].iter_mut().find(|p| p.bone == trunk);
            if let Some(p) = meets.filter(|p| p.skin == skin && p.join == Join::Hard) {
                p.join = Join::Soft(narrow * 0.6);
            }
        }

        // One movement for both.
        let (low, up) = self.joints.split_at_mut(under);
        for a in low.iter_mut().filter(|a| a.own) {
            for b in up.iter_mut().filter(|b| b.own && b.role == a.role) {
                b.leaves[0] = LEAVES[0];
                a.leaves[1] = LEAVES[1];
            }
        }

        // Clips and gaits know all numbers, and where both have one of a name it is that of the lower half.
        self.scope.back(start);
        for name in names(upper) {
            if let Some(v) = ups.iter().rev().find(|v| v.0 == Word::key(name)) {
                self.scope.put(v.0, v.1);
                self.scope.set(&format!("{UP}{name}"), v.1);
            }
        }
        lows.into_iter().for_each(|(k, v)| self.scope.put(k, v));
        self.scope.set(&format!("{UP}size"), size);
    }

    /// A joint of the body that is in no sketch. It is called what clips call it.
    fn joint(&mut self, on: Option<usize>, name: &str, at: V3, turn: V3) -> usize {
        self.joints.push(Joint {
            role: Word::key(name),
            i: 1.0,
            n: 1.0,
            own: true,
            ..Joint::default()
        });
        self.model.bones.push(Bone {
            name: name.into(),
            parent: on.map(|q| self.model.bones[q].name.clone()),
            at,
            turn,
            ..Bone::default()
        });
        self.joints.len() - 1
    }

    /// Something brought along by a clip: hidden until the clip shows it.
    pub fn bring(&mut self, sketch: &'a Sketch, prefix: &str) {
        if sketch.bones.is_empty() {
            return;
        }
        let mark = self.scope.mark();
        let place = Place {
            prefix,
            own: false,
            ..Place::root()
        };
        let first = self.joints.len();
        self.sketch(sketch, place, prefix, 0);
        self.joints[first..]
            .iter_mut()
            .for_each(|j| j.brought = true);
        self.scope.back(mark);
    }

    fn bone(&self, name: &str) -> Option<usize> {
        self.model.bones.iter().position(|b| b.name == name)
    }

    /// The bone a sketch means by a name, on one side of it. None is the root.
    pub(crate) fn find(&self, name: &Name, p: Place, side: f32) -> Option<usize> {
        match name.text.as_str() {
            "" | "root" => return p.joint,
            "@" => return p.on,
            t => {
                if let Some(role) = t.strip_prefix('^') {
                    let role = Word::key(role);
                    let is = |own: bool| {
                        (self.joints.iter())
                            .position(|j| j.role == role && j.own == own && !j.brought)
                    };
                    return is(true).or_else(|| is(false)).or(p.joint);
                }
            }
        }
        let name = format!("{}{}", p.prefix, name.of(&self.scope));
        self.bone(&name).or_else(|| {
            let end = if side < 0.0 { "-right" } else { "-left" };
            self.bone(&format!("{name}{end}"))
        })
    }

    pub(crate) fn name(&self, bone: Option<usize>) -> String {
        bone.map_or_else(|| "root".to_owned(), |b| self.model.bones[b].name.clone())
    }

    /// Sides on which something fixed to a bone is drawn.
    pub(crate) fn sides(&self, bone: &Name, p: Place) -> &'static [f32] {
        if matches!(bone.text.as_str(), "" | "root" | "@") || bone.text.starts_with('^') {
            return &[0.0];
        }
        let name = format!("{}{}", p.prefix, bone.of(&self.scope));
        if self.bone(&name).is_some() {
            &[0.0]
        } else {
            &[1.0, -1.0]
        }
    }

    fn sketch(&mut self, sketch: &'a Sketch, p: Place, path: &str, depth: usize) {
        self.scope.set("side", p.side);
        self.numbers(sketch, path, &[]);
        self.drawing(sketch, p, path, depth);
    }

    /// Its dials, some of them from other ranges, and what is worked out from them.
    fn numbers(&mut self, sketch: &Sketch, path: &str, other: &[(String, (f32, f32))]) {
        for (name, range) in &sketch.dials {
            let range = other.iter().find(|o| o.0 == *name).map_or(range, |o| &o.1);
            let v = self.design.dial(name, *range, path);
            self.scope.set(name, v);
        }
        for (name, n) in &sketch.lets {
            let v = n.of(&self.scope);
            self.scope.set(name, v);
        }
    }

    fn drawing(&mut self, sketch: &'a Sketch, p: Place, path: &str, depth: usize) {
        self.bones(sketch, p);
        self.limbs(sketch, p);
        for part in &sketch.parts {
            let ends = part.toward.iter().chain(&part.and);
            if ends.chain([&part.bone]).any(|b| p.lacks(b)) {
                continue;
            }
            self.repeat(part.times.as_ref(), |b| b.part(sketch, part, p));
        }
        for mark in &sketch.marks {
            if mark.on.iter().chain([&mark.bone]).any(|b| p.lacks(b)) {
                continue;
            }
            self.repeat(mark.times.as_ref(), |b| b.mark(sketch, mark, p));
        }
        for socket in &sketch.sockets {
            if p.lacks(&socket.bone) || p.lacks(&socket.name) {
                continue;
            }
            self.repeat(socket.times.as_ref(), |b| b.socket(socket, p, path, depth));
        }
    }

    pub(crate) fn repeat(&mut self, n: Option<&Num>, mut each: impl FnMut(&mut Self)) {
        let all = count(n, &self.scope);
        for i in 1..=all {
            let mark = self.scope.mark();
            if n.is_some() {
                self.scope.set("i", i as f32);
                self.scope.set("n", all as f32);
            }
            each(self);
            self.scope.back(mark);
        }
    }

    fn bones(&mut self, sketch: &'a Sketch, p: Place) {
        let first = self.model.bones.len();
        let mut follows = Vec::new();
        for b in &sketch.bones {
            if p.lacks(&b.name) {
                continue;
            }
            let all = count(b.times.as_ref(), &self.scope);
            for i in 1..=all {
                let mark = self.scope.mark();
                let (mut own, mut of) = (p.i, p.n);
                if b.times.is_some() {
                    self.scope.set("i", i as f32);
                    self.scope.set("n", all as f32);
                    (own, of) = (i as f32, all as f32);
                }
                let name = b.name.of(&self.scope);
                let hangs = b
                    .parent
                    .as_ref()
                    .is_some_and(|q| self.sides(q, p).len() > 1);
                let sides: &[f32] = if b.both || hangs {
                    &[1.0, -1.0]
                } else {
                    &[0.0]
                };
                for &side in sides {
                    let flip = p.flip ^ (side < 0.0);
                    self.scope
                        .set("side", if side == 0.0 { p.side } else { side });
                    let at = times(three(&b.at, &self.scope), p.scale);
                    let turn = three(&b.turn, &self.scope);
                    let parent = match &b.parent {
                        Some(q) => self.find(q, p, side),
                        None => p.joint,
                    };
                    let end = match side {
                        0.0 => "",
                        s if s < 0.0 => "-right",
                        _ => "-left",
                    };
                    let role = b
                        .role
                        .as_ref()
                        .map_or_else(|| Word::key(b.name.text.trim_end_matches('-')), |r| r.key);
                    // The next in a row counts on from the one it hangs on, so that it can come after it.
                    let after = parent.map(|q| &self.joints[q]).filter(|q| q.role == role);
                    if let Some(q) = after.filter(|_| b.times.is_none()) {
                        (own, of) = (q.i + 1.0, q.n.max(q.i + 1.0));
                    }
                    for (on, share) in &b.follows {
                        follows.push((self.joints.len(), on, side, *share, self.scope.get(I)));
                    }
                    self.joints.push(Joint {
                        role,
                        side: if side == 0.0 { p.side } else { side },
                        flip,
                        i: own,
                        n: of,
                        phase: b.phase.as_ref().map(|n| n.of(&self.scope)),
                        follows: Vec::new(),
                        brought: false,
                        own: p.own,
                        leaves: [0.0; 2],
                        sits: 0.0,
                        yields: false,
                    });
                    self.model.bones.push(Bone {
                        name: format!("{}{name}{end}", p.prefix),
                        parent: parent.map(|q| self.model.bones[q].name.clone()),
                        at: if flip { across(at) } else { at },
                        turn: if flip { turned(turn) } else { turn },
                        swell: three(&b.swell, &self.scope),
                        cheat: b.cheat,
                        ..Bone::default()
                    });
                }
                self.scope.back(mark);
            }
        }
        for (who, on, side, share, i) in follows {
            let mark = self.scope.mark();
            self.scope.put(I, i.unwrap_or(1.0));
            if let Some(to) = self.find(on, p, side) {
                self.joints[who].follows.push((to, share));
            }
            self.scope.back(mark);
        }
        debug_assert!(first <= self.joints.len() && self.joints.len() == self.model.bones.len());
    }

    pub(crate) fn part(&mut self, sketch: &'a Sketch, part: &'a PartSketch, p: Place) {
        for &side in self.sides(&part.bone, p) {
            let mark = self.scope.mark();
            self.scope
                .set("side", if side == 0.0 { p.side } else { side });
            if part.when.as_ref().is_none_or(|w| w.of(&self.scope) > 0.0) {
                let flip = p.flip ^ (side < 0.0);
                let skin = self.skin(sketch, &part.skin);
                let bone = self.find(&part.bone, p, side);
                let mut at = times(three(&part.at, &self.scope), p.scale);
                let turn = three(&part.turn, &self.scope);
                let mut shape = part.shape.map(|n| n.of(&self.scope)).times(p.scale);
                if flip {
                    at = across(at);
                    shape = shape.across();
                }
                if part.bone.text == "@" {
                    at = std::array::from_fn(|k| at[k] + p.at[k]);
                }
                let made = Part {
                    bone: self.name(bone),
                    skin,
                    shape,
                    at,
                    turn: if flip { turned(turn) } else { turn },
                    mirror: part.mirror,
                    join: match part.join {
                        Join::Soft(k) => Join::Soft(k * p.scale),
                        j => j,
                    },
                    toward: part
                        .toward
                        .as_ref()
                        .map(|t| self.name(self.find(t, p, side))),
                    and: part.and.as_ref().map(|t| self.name(self.find(t, p, side))),
                    link: false,
                };
                if let Some(whole) = part.horn.as_ref().map(|h| h.of(&self.scope)) {
                    let inside = sketch.skins.iter().any(|k| k.0.text == CORE);
                    let core = match inside && whole < 1.0 {
                        true => self.skin(sketch, &Word::new(CORE)),
                        false => skin,
                    };
                    let part = self.model.parts.len();
                    self.horns.push(Horn { part, whole, core });
                }
                self.model.parts.push(made);
            }
            self.scope.back(mark);
        }
    }

    pub(crate) fn mark(&mut self, sketch: &'a Sketch, m: &'a MarkSketch, p: Place) {
        for &side in self.sides(&m.bone, p) {
            let mark = self.scope.mark();
            self.scope
                .set("side", if side == 0.0 { p.side } else { side });
            if m.when.as_ref().is_none_or(|w| w.of(&self.scope) > 0.0) {
                let flip = p.flip ^ (side < 0.0);
                let skin = self.skin(sketch, &m.skin);
                let glint = m.glint.as_ref().map(|g| self.skin(sketch, g));
                let look = m.look.as_ref().map(|(l, s)| (*l, self.skin(sketch, s)));
                let bone = self.find(&m.bone, p, side);
                let mut at = times(three(&m.at, &self.scope), p.scale);
                let turn = three(&m.turn, &self.scope);
                let mut shape = m.shape.map(|n| n.of(&self.scope)).times(p.scale);
                if flip {
                    at = across(at);
                    shape = shape.across();
                }
                if m.bone.text == "@" {
                    at = std::array::from_fn(|k| at[k] + p.at[k]);
                }
                let made = Mark {
                    bone: self.name(bone),
                    skin,
                    shape,
                    at,
                    turn: if flip { turned(turn) } else { turn },
                    mirror: m.mirror,
                    keep: m.keep,
                    on: m.on.as_ref().map(|t| self.name(self.find(t, p, side))),
                    from: m.from,
                    glint,
                    look,
                };
                self.model.marks.push(made);
            }
            self.scope.back(mark);
        }
    }

    fn socket(&mut self, s: &'a Socket, p: Place, path: &str, depth: usize) {
        // A feature on a feature on a head is as deep as it goes.
        if depth > 3 {
            return;
        }
        let path = format!("{path}/{}", s.name.text);
        let chance = s.chance.of(&self.scope);
        let Some(chosen) = self.design.feature(s, &path, chance) else {
            return;
        };
        let feature = &self.design.content.features[chosen];
        let sides = if s.both {
            &[1.0, -1.0]
        } else {
            self.sides(&s.bone, p)
        };
        for (k, &side) in sides.iter().enumerate() {
            if matches!(
                (s.side, side < 0.0),
                (Some(Side::Left), true) | (Some(Side::Right), false)
            ) && side != 0.0
            {
                continue;
            }
            let end = match side {
                0.0 => "",
                x if x < 0.0 => "-right",
                _ => "-left",
            };
            let mark = self.scope.mark();
            self.scope
                .set("side", if side == 0.0 { p.side } else { side });
            let name = format!("{}{}{end}", p.prefix, s.name.of(&self.scope));
            if feature.breaks && self.design.member().fork(&name).chance(0.05) {
                self.scope.back(mark);
                continue;
            }
            self.design.from.push(Chosen::of(chosen));
            let flip = p.flip ^ (side < 0.0);
            let size = s.size.of(&self.scope);
            let mut at = times(three(&s.at, &self.scope), p.scale);
            let mut turn = three(&s.turn, &self.scope);
            if flip {
                (at, turn) = (across(at), turned(turn));
            }
            let on = self.find(&s.bone, p, side);
            let (i, n) = if s.times.is_some() {
                (
                    self.scope.get(I).unwrap_or(1.0),
                    self.scope.get(N).unwrap_or(1.0),
                )
            } else {
                (p.i, p.n)
            };
            self.joints.push(Joint {
                role: s.takes.first().map_or(0, |w| w.key),
                side: if side == 0.0 { p.side } else { side },
                flip,
                i,
                n,
                phase: None,
                follows: Vec::new(),
                brought: false,
                own: false,
                leaves: [0.0; 2],
                sits: 0.0,
                yields: false,
            });
            self.model.bones.push(Bone {
                name: name.clone(),
                parent: on.map(|q| self.model.bones[q].name.clone()),
                at,
                turn,
                swell: ZERO,
                ..Bone::default()
            });
            let own = self.model.bones.len() - 1;
            let dims = three(&s.dims, &self.scope).map(|d| d / size.max(0.01));
            for (axis, d) in ["hx", "hy", "hz"].into_iter().zip(dims) {
                self.scope.set(axis, d);
            }
            let inner = Place {
                prefix: &format!("{name}."),
                on,
                joint: Some(own),
                at,
                scale: p.scale * size,
                flip,
                side: if side == 0.0 { p.side } else { side },
                i,
                n,
                own: false,
                gone: &[],
            };
            // The same choice on both sides, but its words count once.
            if k == 0 || self.names.is_empty() {
                self.names.extend(feature.names.first().map(String::as_str));
            }
            self.lights.extend(feature.light);
            self.sketch(&feature.sketch, inner, &path, depth + 1);
            if let Some(shut) = &feature.shut {
                let mut joint = self.joints[own].clone();
                joint.role = SHUT;
                self.joints.push(joint);
                self.model.bones.push(Bone {
                    name: format!("{name}-shut"),
                    swell: [HIDDEN; 3],
                    ..self.model.bones[own].clone()
                });
                let inner = Place {
                    joint: Some(self.model.bones.len() - 1),
                    ..inner
                };
                self.sketch(shut, inner, &path, depth + 1);
            }
            self.scope.back(mark);
        }
    }

    /// From here on this name is that skin, or nothing.
    pub(crate) fn call(&mut self, name: u64, skin: Option<usize>) {
        self.skins.retain(|s| (s.0, s.1) != (0, name));
        self.skins.extend(skin.map(|s| (0, name, s)));
    }

    /// The number of a skin, made when it is first asked for.
    fn skin(&mut self, sketch: &'a Sketch, name: &Word) -> usize {
        let own = sketch
            .skins
            .iter()
            .find(|s| s.0.key == name.key)
            .map(|s| &s.1);
        let place = own.map_or(0, |s| std::ptr::from_ref(s) as usize);
        if let Some(s) = self.skins.iter().find(|s| (s.0, s.1) == (place, name.key)) {
            return s.2;
        }
        let as_what = own.and_then(|s| s.like.as_ref()).unwrap_or(name);
        let cover: Option<&SkinSketch> = own.or_else(|| self.design.cover(as_what.key));
        let ramp = own
            .and_then(|s| s.ramp.or_else(|| self.design.one_of(name, &s.any)))
            .or_else(|| self.design.ramp(as_what))
            .or_else(|| cover.and_then(|s| s.ramp))
            .unwrap_or(Ref::new(0));
        let c = cover.cloned().unwrap_or_default();
        self.model.skins.push(Skin {
            ramp,
            shine: c.shine,
            polish: c.polish,
            glow: c.glow,
            grain: c.grain,
            bare: c.bare,
            pressed: false,
            sheds: c.sheds,
            beams: false,
            sheer: c.sheer,
            flow: c.flow.map(|(band, ramps)| Flow {
                ramps,
                band,
                turns: 1,
            }),
        });
        let i = self.model.skins.len() - 1;
        self.skins.push((place, name.key, i));
        i
    }
}

/// The names of the numbers of a sketch.
fn names(sketch: &Sketch) -> impl Iterator<Item = &String> {
    let dials = sketch.dials.iter().map(|d| &d.0);
    dials.chain(sketch.lets.iter().map(|l| &l.0))
}

/// Which bones and sockets of a sketch are gone without these: bones take along what hangs on them.
fn without<'s>(sketch: &'s Sketch, left_out: &[Word]) -> Vec<&'s Name> {
    let said = |n: &Name| left_out.iter().any(|w| w.text == n.text);
    let sockets = sketch.sockets.iter().map(|s| &s.name).filter(|n| said(n));
    let mut gone: Vec<&Name> = sockets.collect();
    for b in &sketch.bones {
        let hangs = |g: &&Name| {
            b.parent
                .as_ref()
                .is_some_and(|p| **g == *p || g.fits(&p.text))
        };
        if said(&b.name) || gone.iter().any(hangs) {
            gone.push(&b.name);
        }
    }
    gone
}

const I: u64 = Word::key("i");
const N: u64 = Word::key("n");
/// What is only there while something is shut.
const SHUT: u64 = Word::key("shut");
