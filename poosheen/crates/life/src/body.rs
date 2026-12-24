//! Sketches put together into one model: formulas worked out, sides mirrored, features fixed to sockets.

use crate::design::Design;
use content::creature::{MarkSketch, PartSketch, Side, Sketch, SkinSketch, Socket};
use content::formula::{Name, Num, Scope, Word};
use content::model::{Bone, Flow, Join, Mark, Model, Part, Skin, V3};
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
    scale: f32,
    flip: bool,
    side: f32,
    i: f32,
    n: f32,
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
        }
    }

    pub(crate) const fn flipped(self, flip: bool) -> Self {
        Self { flip, ..self }
    }
}

pub struct Body<'a> {
    pub design: Design<'a>,
    pub model: Model,
    /// As many as the model has bones.
    pub joints: Vec<Joint>,
    pub scope: Scope,
    pub lights: Vec<Light>,
    /// Names its features give it.
    pub names: Vec<&'a str>,
    skins: Vec<(usize, u64, usize)>,
}

const ZERO: V3 = [0.0; 3];
/// Out of sight, whatever a clip adds.
pub const HIDDEN: f32 = -3.0;

fn three(n: &[Num; 3], s: &Scope) -> V3 {
    [n[0].of(s), n[1].of(s), n[2].of(s)]
}

fn times(v: V3, by: f32) -> V3 {
    v.map(|x| x * by)
}

/// Mirrored across x = 0: places, and turns.
fn across(v: V3) -> V3 {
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
            scope,
            lights: Vec::new(),
            names: Vec::new(),
            skins: Vec::new(),
        }
    }

    /// The body itself.
    pub fn plan(&mut self, sketch: &'a Sketch) {
        self.sketch(sketch, Place::root(), "", 0);
    }

    /// Something brought along by a clip: hidden until the clip shows it.
    pub fn bring(&mut self, sketch: &'a Sketch, prefix: &str) {
        if sketch.bones.is_empty() {
            return;
        }
        let mark = self.scope.mark();
        let place = Place {
            prefix,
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
    fn find(&self, name: &Name, p: Place, side: f32) -> Option<usize> {
        match name.text.as_str() {
            "" | "root" => return p.joint,
            "@" => return p.on,
            _ => {}
        }
        let name = format!("{}{}", p.prefix, name.of(&self.scope));
        self.bone(&name).or_else(|| {
            let end = if side < 0.0 { "-right" } else { "-left" };
            self.bone(&format!("{name}{end}"))
        })
    }

    fn name(&self, bone: Option<usize>) -> String {
        bone.map_or_else(|| "root".to_owned(), |b| self.model.bones[b].name.clone())
    }

    /// Sides on which something fixed to a bone is drawn.
    fn sides(&self, bone: &Name, p: Place) -> &'static [f32] {
        if matches!(bone.text.as_str(), "" | "root" | "@") {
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
        for (name, range) in &sketch.dials {
            let v = self.design.dial(name, *range, path);
            self.scope.set(name, v);
        }
        self.scope.set("side", p.side);
        for (name, n) in &sketch.lets {
            let v = n.of(&self.scope);
            self.scope.set(name, v);
        }
        self.bones(sketch, p);
        for part in &sketch.parts {
            self.repeat(part.times.as_ref(), |b| b.part(sketch, part, p));
        }
        for mark in &sketch.marks {
            self.repeat(mark.times.as_ref(), |b| b.mark(sketch, mark, p));
        }
        for socket in &sketch.sockets {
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
                        own: p.prefix.is_empty(),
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
                let mut shape = part.shape.map(|n| n.of(&self.scope) * p.scale);
                if flip {
                    at = across(at);
                    if let content::model::Shape::Limb { to, .. } = &mut shape {
                        *to = across(*to);
                    }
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
                    link: false,
                };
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
                let bone = self.find(&m.bone, p, side);
                let mut at = times(three(&m.at, &self.scope), p.scale);
                let turn = three(&m.turn, &self.scope);
                let mut shape = m.shape.map(|n| n.of(&self.scope) * p.scale);
                if flip {
                    at = across(at);
                    if let content::model::Shape::Limb { to, .. } = &mut shape {
                        *to = across(*to);
                    }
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

const I: u64 = Word::key("i");
const N: u64 = Word::key("n");
/// What is only there while something is shut.
const SHUT: u64 = Word::key("shut");
