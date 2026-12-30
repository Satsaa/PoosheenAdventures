//! Models: solid shapes on a skeleton, moved by clips. Hand-made models are files of this; the creature
//! builder makes the same thing in memory, so both bake, light and animate alike.
//!
//! Units are tiles. +x is east, +y south toward the viewer, +z up. A model faces south and stands on
//! z = 0 with its footprint centred on the origin.

use crate::bend::Bend;
use crate::limb::{self, Goal, Limb};
use crate::{Kind, Ramp, Ref, Shed, Sign};
use core_::geom::Dir8;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::f32::consts::SQRT_2;
use std::sync::Arc;

pub type V3 = [f32; 3];

#[derive(Deserialize, Debug, Clone)]
#[serde(from = "crate::kin::Draft")]
pub struct Model {
    pub skins: Vec<Skin>,
    /// Skins that take after the country it stands in: see [`crate::Biome::dyes`].
    pub local: Vec<usize>,
    /// Parents come before children. Bone 0 is the root; a model without bones gets one named `root`.
    pub bones: Vec<Bone>,
    /// Bones that keep their length however they are bent.
    pub limbs: Vec<Limb>,
    pub parts: Vec<Part>,
    /// Painted on the parts, later over earlier.
    pub marks: Vec<Mark>,
    /// By name. What does not move by itself says so by leaving out the `idle`: then it has a [`Clip::still`].
    pub clips: BTreeMap<String, Clip>,
    /// Views that differ: 1 when it looks the same from everywhere or is only ever shown from its front, else 8.
    pub views: u8,
    /// How far it is drawn from the front rather than from high above, 0 to 1. What lies on or fills the
    /// ground is 0. Figures and trees look right near 0.5: the ground they cover is foreshortened, as in
    /// drawings, so that a ball is round and not half as tall again.
    pub front: f32,
    /// Everything about it times this: shapes, joints and how far clips move them. Lines stay a pixel.
    pub size: f32,
    /// The same body built otherwise, by name: see [`Model::formed`].
    pub forms: BTreeMap<String, Form>,
    /// How it sits on who wears or holds it: see [`Model::wearing`].
    pub grip: Grip,
    /// Other ways it can be than its `idle`, by what a mechanism says of it:
    /// - `set`: it is set. A gate is open, steps are there, a flame burns, floor is gone.
    /// - `unset`: it answers a signal and that is off. For what works unless it is wired to something, a lamp.
    /// - `loaded`: something stands on it that it feels.
    ///
    /// Without the one asked for it goes on with its idle.
    pub states: BTreeMap<String, State>,
    /// Shows signs, one or a row of them: see [`Model::telling`].
    pub signs: Option<Signs>,
    /// Signs of a magic, written on it once all is read: see [`crate::script`].
    #[serde(default)]
    pub runes: Vec<crate::script::Rune>,
    /// Links along the sides of tiles only, not across their corners: floor, bars.
    pub square: bool,
    /// Goes straight from side to side of its tile, east to west unless its neighbours are north and south:
    /// bars, that leave no way around them. Turns and crossings link to their neighbours only.
    pub runs: bool,
    /// Let into the floor: a grille, a vent, a well. In a doorway it is part of the floor there, and not made as high as
    /// what fills one.
    pub sunk: bool,
    /// Part of the ground it lies on, like grass and puddles: no line goes around it, only those within stay. Nobody has to
    /// say so of what a thing that [`crate::Thing::is_ground`] looks like.
    pub ground: bool,
    /// Skins that merge into the terrain at their foot. Higher edges and interior lines stay visible.
    pub ground_skins: Vec<usize>,
    /// How well fallen snow stays on it, 0 to 1. Unsaid it is all for things and little for whoever is warm.
    pub snow: Option<f32>,
    /// Whether water at its foot shows a picture of it made from below, or its usual one upside down. Unsaid its shape
    /// decides: upside down, what reaches far back would show its top instead of its underside.
    pub underside: Option<bool>,
    /// The others its file makes: see [`crate::kin`].
    pub kin: Arc<Vec<Self>>,
    /// What is wrong with the file it came from.
    pub faults: Vec<String>,
}

/// How a model gets into a state, is in it, and leaves it again. All are names of clips.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct State {
    /// Plays once on the way there.
    pub enters: Option<String>,
    /// Goes round for as long as it lasts. Without one, the last drawing of `enters` stays.
    pub stays: Option<String>,
    /// Plays once on the way back. Without one, `enters` runs backward.
    pub leaves: Option<String>,
}

/// Where a model shows signs. A part that carries one of its own shows that; a plaque shows them all.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Signs {
    /// The skins that take the color of a sign.
    pub skins: Vec<usize>,
    /// The bone that is one sign, with its parts and marks. There is one of it for each sign. Without it
    /// there is only one sign, and all that has these skins is it.
    #[serde(default)]
    pub bone: Option<String>,
    /// From the first to the last of a row, however many there are. Its middle is where the bone rests.
    #[serde(default)]
    pub row: V3,
    /// With more than three in a row, every second one is this far from the others, for room.
    #[serde(default)]
    pub zigzag: V3,
    /// Where the shape of the sign goes. On the bone of a row there is one for each of the row.
    #[serde(default)]
    pub faces: Vec<Face>,
    /// The skin of what stands in for a shape while there is no sign to show.
    #[serde(default)]
    pub blank: Option<usize>,
}

/// Where the shape of a sign is, and how large: made upright, looking south, from -1 to 1 in x and z.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Face {
    #[serde(default = "root")]
    pub bone: String,
    pub skin: usize,
    #[serde(default)]
    pub at: V3,
    #[serde(default)]
    pub turn: V3,
    /// Half as wide as the shape.
    pub size: f32,
}

/// How a thing is worn or held.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Grip {
    /// The point of it, in its own space, that goes to the wearer's joint.
    pub at: V3,
    /// Degrees it is turned about that point.
    pub turn: V3,
    /// Hangs straight down however the limb is turned: a lantern.
    pub upright: bool,
    /// A bone that is turned and moves only while it lies about, not while worn: how it leans, and what it bobs on.
    pub floats: Option<String>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            skins: Vec::new(),
            local: Vec::new(),
            bones: Vec::new(),
            limbs: Vec::new(),
            parts: Vec::new(),
            marks: Vec::new(),
            clips: BTreeMap::new(),
            views: 8,
            front: 0.0,
            size: whole(),
            forms: BTreeMap::new(),
            grip: Grip::default(),
            states: BTreeMap::new(),
            signs: None,
            runes: Vec::new(),
            square: false,
            runs: false,
            sunk: false,
            ground: false,
            ground_skins: Vec::new(),
            snow: None,
            underside: None,
            kin: Arc::default(),
            faults: Vec::new(),
        }
    }
}

/// A small, fat or long build of a model, with the same parts, marks and clips.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Form {
    /// Times the model's own size.
    #[serde(default = "whole")]
    pub size: f32,
    #[serde(default)]
    pub bones: Vec<Build>,
}

/// One bone made bigger, smaller or longer.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub bone: String,
    /// Added to the bone's rest swell.
    #[serde(default)]
    pub swell: V3,
    /// Added to where its joint is.
    #[serde(default)]
    pub at: V3,
}

impl Skin {
    /// Whether what it covers is on no picture and only says where something else is.
    pub fn is_mark(&self) -> bool {
        self.sheds.is_some() || self.beams
    }
}

impl Model {
    /// This model in one of its forms, with the same clips and marks. None when it has no such form.
    pub fn formed(&self, form: &str) -> Option<Self> {
        let form = self.forms.get(form)?;
        let mut model = self.clone();
        model.size *= form.size;
        for build in &form.bones {
            for bone in model.bones.iter_mut().filter(|b| b.name == build.bone) {
                for i in 0..3 {
                    bone.swell[i] += build.swell[i];
                    bone.at[i] += build.at[i];
                }
            }
        }
        Some(model)
    }

    /// This model with another on one of its bones, as one model: it moves, overlaps and gets its lines like
    /// a part of the body. The other is worn in its form `worn` if it has one, grows with the bone, and
    /// goes on with its idle in every clip. Hiding the bone hides it too.
    ///
    /// What has a shaft, or a ring it hangs by, is held by that: it goes through a paw that closes around it.
    pub fn wearing(&self, bone: &str, other: &Self) -> Self {
        let other = other.formed("worn").unwrap_or_else(|| other.clone());
        let other = other.upright();
        let mut model = self.with(bone, &other);
        self.clasp(bone, &other, &mut model);
        model
    }

    /// Where a thing is held, how thick it is there, and whether that is a ring it hangs by and not a shaft.
    fn shaft(&self) -> Option<(V3, f32, bool)> {
        const NEAR: f32 = 0.09;
        let from = self.grip.at;
        let rests = |name: &str| {
            let of = |n: &str| self.bones.iter().find(|b| b.name == n);
            let up = |b: &&Bone| b.parent.as_deref().and_then(of);
            std::iter::successors(of(name), up).fold([0.0; 3], |sum: V3, b| {
                std::array::from_fn(|i| sum[i] + b.at[i])
            })
        };
        let near = self
            .parts
            .iter()
            .filter(|p| p.toward.is_none())
            .filter_map(|p| {
                let on = rests(&p.bone);
                let at: V3 = std::array::from_fn(|i| on[i] + p.at[i]);
                let off = |v: V3| -> f32 {
                    let all = (0..3).map(|i| (v[i] - from[i]).powi(2));
                    all.sum::<f32>().sqrt()
                };
                match p.shape {
                    Shape::Limb { to, from_r, to_r } if p.turn == [0.0; 3] => {
                        if to[0].abs().max(to[1].abs()) > to[2] * 0.2 || self.grip.upright {
                            return None;
                        }
                        let along = ((from[2] - at[2]) / to[2]).clamp(0.0, 1.0);
                        let at = std::array::from_fn(|i| at[i] + to[i] * along);
                        Some((off(at), at, from_r + (to_r - from_r) * along, false))
                    }
                    Shape::Ring { r, tube } if self.grip.upright && p.turn == [90.0, 0.0, 0.0] => {
                        Some((off(at), [at[0], at[1], at[2] + r], tube, true))
                    }
                    _ => None,
                }
            });
        let (off, at, thick, hangs) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (off < NEAR).then_some((at, thick, hangs))
    }

    /// Closes a paw at the end of an arm around what `with` has put in the middle of it.
    fn clasp(&self, bone: &str, other: &Self, model: &mut Self) {
        let Some(hand) = self.bones.iter().find(|b| b.name == bone) else {
            return;
        };
        let paw = self.parts.iter().enumerate().find_map(|(i, p)| {
            let Shape::Limb { to, to_r, .. } = p.shape else {
                return None;
            };
            let tip: V3 = std::array::from_fn(|k| p.at[k] + to[k]);
            let off: f32 = (0..3).map(|k| (tip[k] - hand.at[k]).powi(2)).sum();
            let ends = Some(&p.bone) == hand.parent.as_ref() && off.sqrt() < to_r;
            ends.then_some((i, tip, to, to_r))
        });
        let (Some((i, tip, along, r)), Some((at, thick, hangs))) = (paw, other.shaft()) else {
            return;
        };
        let size = other.size / self.size;
        let thick = thick * size;
        let up = if hangs {
            [1.0, 0.0, 0.0]
        } else {
            crate::kin::turned([0.0, 0.0, 1.0], other.grip.turn)
        };
        let unit = |v: V3| {
            let long = v.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-4);
            v.map(|c| c / long)
        };
        let square = |v: V3| -> V3 {
            let on: f32 = (0..3).map(|k| v[k] * up[k]).sum();
            std::array::from_fn(|k| v[k] - up[k] * on)
        };
        // On the far side of the paw from its arm, and before it.
        let (far, front) = (square(unit(along)), square([0.0, 1.0, 0.0]));
        let ahead = if hangs { 1.0 } else { 0.25 };
        let way = unit(std::array::from_fn(|k| far[k] + front[k] * ahead));
        let deep = r * 0.75 + thick * 0.5;
        let mine = format!("{bone}-{}-", self.bones.len());
        for b in &mut model.bones {
            if b.name == format!("{mine}hold") {
                b.at = std::array::from_fn(|k| tip[k] + way[k] * deep - hand.at[k]);
            } else if b.name == format!("{mine}origin") {
                b.at = at.map(|c| -c * size);
            }
        }
        let tube = r * 0.42;
        let arm = &self.parts[i];
        model.parts.push(Part {
            bone: format!("{mine}hold"),
            skin: arm.skin,
            shape: Shape::Ring {
                r: thick + tube * 0.4,
                tube,
            },
            at: [0.0; 3],
            turn: [0.0, if hangs { 90.0 } else { 0.0 }, 0.0],
            mirror: false,
            join: Join::Soft(0.02),
            toward: None,
            and: None,
            link: false,
        });
        if !hangs {
            return;
        }
        // What hangs is held out, or it would drag along the ground. Not where it is put away.
        for clip in model.clips.values_mut() {
            let away = |t: &Track| {
                t.bone == bone && t.of == Motion::Swell && t.keys.iter().any(|k| k.1[0] <= -1.0)
            };
            if !clip.tracks.iter().any(away) {
                clip.tracks.push(Track {
                    bone: arm.bone.clone(),
                    of: Motion::Turn,
                    waves: Vec::new(),
                    keys: vec![(0.0, [38.0, 0.0, 0.0])],
                });
            }
        }
    }

    /// Half as wide, half as deep and as high as what stands of it, in tiles: without what turns or moves on it.
    pub fn bulk(&self) -> V3 {
        let plain = |p: &&Part| {
            matches!(p.bone.as_str(), "" | "root")
                && p.join != Join::Cut
                && p.toward.is_none()
                && p.turn == [0.0; 3]
        };
        let ways = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        std::array::from_fn(|k| {
            let ends = (self.parts.iter().filter(plain)).map(|p| p.at[k] + p.shape.reach(ways[k]));
            ends.fold(0.0, f32::max) * self.size
        })
    }

    /// This model as it is made, not as it lies about.
    pub fn upright(mut self) -> Self {
        let lies = self.grip.floats.clone();
        for b in self
            .bones
            .iter_mut()
            .filter(|b| Some(&b.name) == lies.as_ref())
        {
            (b.at, b.turn) = ([0.0; 3], [0.0; 3]);
        }
        self
    }

    /// This model with another lying on one of its bones, this many times as big: wares on a stand. It lies there as it
    /// would on the ground.
    pub fn showing(&self, bone: &str, other: &Self, size: f32) -> Self {
        let mut other = other.clone();
        other.size *= size;
        other.grip = Grip::default();
        self.with(bone, &other)
    }

    fn with(&self, bone: &str, other: &Self) -> Self {
        let mut model = self.clone();
        let size = other.size / self.size;
        let far = |v: V3| v.map(|c| c * size);
        let skins = self.skins.len();
        let mine = format!("{bone}-{}-", self.bones.len());
        let origin = format!("{mine}origin");
        let known = |n: &str| other.bones.iter().any(|b| b.name == n);
        let named = |n: &str| {
            if known(n) {
                format!("{mine}{n}")
            } else {
                origin.clone()
            }
        };
        let swell = self
            .bones
            .iter()
            .find(|b| b.name == bone)
            .map_or([0.0; 3], |b| b.swell);

        model.bones.push(Bone {
            name: format!("{mine}hold"),
            parent: Some(bone.to_owned()),
            turn: other.grip.turn,
            swell,
            upright: other.grip.upright,
            ..Bone::default()
        });
        model.bones.push(Bone {
            name: origin.clone(),
            parent: Some(format!("{mine}hold")),
            at: far(other.grip.at).map(|c| -c),
            swell,
            ..Bone::default()
        });
        model.bones.extend(other.bones.iter().map(|b| {
            Bone {
                name: named(&b.name),
                parent: Some(
                    b.parent
                        .as_ref()
                        .map_or_else(|| origin.clone(), |p| named(p)),
                ),
                at: far(b.at),
                swell: std::array::from_fn(|i| (1.0 + b.swell[i]) * (1.0 + swell[i]) - 1.0),
                ..b.clone()
            }
        }));
        model.limbs.extend(other.limbs.iter().map(|l| {
            let mut l = l.clone();
            l.names().for_each(|n| *n = named(n));
            if let Some((_, most)) = &mut l.gives {
                *most *= size;
            }
            l
        }));
        model.skins.extend(other.skins.iter().cloned());
        model.parts.extend(other.parts.iter().map(|p| Part {
            bone: named(&p.bone),
            skin: p.skin + skins,
            shape: p.shape.times(size),
            at: far(p.at),
            join: match p.join {
                Join::Soft(k) => Join::Soft(k * size),
                join => join,
            },
            toward: p.toward.as_ref().map(|t| named(t)),
            and: p.and.as_ref().map(|t| named(t)),
            ..p.clone()
        }));
        model.marks.extend(other.marks.iter().map(|m| Mark {
            bone: named(&m.bone),
            on: m.on.as_ref().map(|b| named(b)),
            skin: m.skin + skins,
            glint: m.glint.map(|g| g + skins),
            look: m.look.map(|(l, s)| (l, s + skins)),
            shape: m.shape.times(size),
            at: far(m.at),
            ..m.clone()
        }));
        // What is hidden at rest stays so.
        let around: Vec<String> = model
            .bones
            .iter()
            .filter(|b| b.name.starts_with(&mine) && b.swell.iter().all(|s| *s > -0.9))
            .map(|b| b.name.clone())
            .collect();
        for clip in model.clips.values_mut() {
            // What swells the bone, such as a breath, swells what is around it.
            let breath: Vec<_> = clip
                .tracks
                .iter()
                .filter(|t| t.bone == bone && t.of == Motion::Swell)
                .flat_map(|t| {
                    around.iter().map(|n| Track {
                        bone: n.clone(),
                        ..t.clone()
                    })
                })
                .collect();
            clip.tracks.extend(breath);
            let idle = other.clips.get("idle").into_iter();
            let own = idle
                .flat_map(|c| &c.tracks)
                .filter(|t| other.grip.floats.as_ref() != Some(&t.bone));
            let goals = other.clips.get("idle").into_iter().flat_map(|c| &c.goals);
            clip.goals.extend(goals.map(|g| {
                let mut g = g.clone();
                g.names().for_each(|n| *n = named(n));
                g.places().for_each(|p| *p = far(*p));
                g
            }));
            clip.tracks.extend(own.map(|t| {
                let mut t = t.clone();
                t.bone = named(&t.bone);
                if t.of == Motion::Move {
                    t.waves.iter_mut().for_each(|w| w.amount = far(w.amount));
                    t.keys.iter_mut().for_each(|k| k.1 = far(k.1));
                }
                t
            }));
        }
        model
    }

    /// This model as it is in a country: see [`Model::local`].
    pub fn at_home(&self, dyes: &[(Ref<Ramp>, Ref<Ramp>)]) -> Self {
        let mut model = self.clone();
        for i in &self.local {
            if let Some((_, to)) = dyes.iter().find(|(from, _)| *from == self.skins[*i].ramp) {
                model.skins[*i].ramp = *to;
            }
        }
        model
    }

    /// This model in other colors.
    pub fn dyed(&self, from: Ref<Ramp>, to: Ref<Ramp>) -> Self {
        let mut model = self.clone();
        for skin in model.skins.iter_mut().filter(|s| s.ramp == from) {
            skin.ramp = to;
        }
        model
    }

    /// This model showing these signs, first to last, each in its ramp and its shape. Those of a row that move
    /// do so one after the other.
    pub fn telling(&self, signs: &[&Sign]) -> Self {
        let mut model = self.shown(signs);
        // Only where a bone is comes down to those on it, not its size: a shape grows with tracks of its own.
        let faces: Vec<_> = model
            .bones
            .iter()
            .filter(|b| b.name.contains(FACE))
            .filter_map(|b| Some((b.name.clone(), b.parent.clone()?)))
            .collect();
        for clip in model.clips.values_mut() {
            for (name, on) in &faces {
                let grows = |t: &&Track| t.of == Motion::Swell && t.bone == *on;
                let own: Vec<_> = clip.tracks.iter().filter(grows).cloned().collect();
                clip.tracks.extend(own.into_iter().map(|t| Track {
                    bone: name.clone(),
                    ..t
                }));
            }
        }
        model
    }

    fn shown(&self, signs: &[&Sign]) -> Self {
        let (Some(row), Some(own)) = (&self.signs, signs.first()) else {
            return self.clone();
        };
        let mut model = self.clone();
        let dyed = |ramp: Ref<Ramp>| {
            self.skins.iter().enumerate().map(move |(i, s)| Skin {
                ramp: if row.skins.contains(&i) { ramp } else { s.ramp },
                ..s.clone()
            })
        };
        model.skins = dyed(own.ramp).collect();
        model.parts.retain(|p| Some(p.skin) != row.blank);
        let sign = row.bone.as_deref().unwrap_or_default();
        for face in row.faces.iter().filter(|f| f.bone != sign) {
            own.drawn(face, &face.bone, 0, &mut model);
        }
        let Some(bone) = model.bones.iter().position(|b| b.name == sign) else {
            return model;
        };
        let bone = model.bones.remove(bone);
        let (every, rest) = std::mem::take(&mut model.parts)
            .into_iter()
            .partition::<Vec<_>, _>(|p| p.bone == bone.name);
        model.parts = rest;
        model.marks.retain(|m| m.bone != bone.name);
        for clip in model.clips.values_mut() {
            clip.tracks.retain(|t| t.bone != bone.name);
        }
        let all = signs.len() as f32;
        let gaps = (all - 1.0).max(1.0);
        for (i, sign) in signs.iter().enumerate() {
            let name = format!("{}-{i}", bone.name);
            let first = model.skins.len();
            model.skins.extend(dyed(sign.ramp));
            let along = i as f32 / gaps - if signs.len() > 1 { 0.5 } else { 0.0 };
            let aside = match (signs.len() > 3, i % 2) {
                (false, _) => 0.0,
                (_, 0) => -0.5,
                _ => 0.5,
            };
            model.bones.push(Bone {
                name: name.clone(),
                at: std::array::from_fn(|k| {
                    bone.at[k] + row.row[k] * along + row.zigzag[k] * aside
                }),
                ..bone.clone()
            });
            model.parts.extend(every.iter().map(|p| Part {
                bone: name.clone(),
                skin: p.skin + first,
                ..p.clone()
            }));
            for face in row.faces.iter().filter(|f| f.bone == bone.name) {
                sign.drawn(face, &name, first, &mut model);
            }
            let own = self.marks.iter().filter(|m| m.bone == bone.name);
            model.marks.extend(own.map(|m| Mark {
                bone: name.clone(),
                skin: m.skin + first,
                glint: m.glint.map(|g| g + first),
                look: m.look.map(|(l, s)| (l, s + first)),
                ..m.clone()
            }));
            for (clip, own) in &self.clips {
                let late = if own.once { 0.0 } else { i as f32 / all };
                let tracks = own.tracks.iter().filter(|t| t.bone == bone.name);
                if let Some(clip) = model.clips.get_mut(clip) {
                    clip.tracks.extend(tracks.map(|t| Track {
                        bone: name.clone(),
                        ..t.later(late)
                    }));
                }
            }
        }
        model
    }

    /// Whether it has parts that reach out to neighbours, so that it is drawn by [`Model::joined`].
    pub fn joins(&self) -> bool {
        self.parts.iter().any(|p| p.link)
    }

    /// This model with its links toward the given neighbours only: a post with none, an end with one, a
    /// corner with two. Drawn next to its neighbours the links go on without a seam.
    pub fn joined(&self, neighbours: &[Dir8]) -> Self {
        let mut model = self.clone();
        model.parts.retain(|p| !p.link);
        for clip in model.clips.values_mut() {
            clip.tracks.retain(|t| t.bone != LINK);
        }
        let mut ways: Vec<Dir8> = neighbours.to_vec();
        if self.square {
            ways.retain(|w| !w.diagonal());
        }
        if self.runs {
            let along = |a, b| ways.iter().all(|w| [a, b].contains(w));
            if along(Dir8::E, Dir8::W) {
                ways = vec![Dir8::E, Dir8::W];
            } else if along(Dir8::N, Dir8::S) {
                ways = vec![Dir8::N, Dir8::S];
            }
        }
        for way in ways {
            let still = format!("still-{}", way as u8);
            let name = format!("{LINK}-{}", way as u8);
            for (clip, own) in &self.clips {
                let tracks = own.tracks.iter().filter(|t| t.bone == LINK);
                if let Some(clip) = model.clips.get_mut(clip) {
                    clip.tracks.extend(tracks.map(|t| Track {
                        bone: name.clone(),
                        ..t.clone()
                    }));
                }
            }
            // To the edge of the tile, or to its corner, and some more that the neighbour covers.
            let (dx, dy) = way.delta();
            let open = neighbours.contains(&way);
            let far = if dx != 0 && dy != 0 { SQRT_2 } else { 1.0 };
            for name in [&still, &name] {
                model.bones.push(Bone {
                    name: name.clone(),
                    turn: [0.0, 0.0, (way as i32 - Dir8::E as i32) as f32 * 45.0],
                    // Where nobody goes on with it, it stops at the edge.
                    swell: [if open { far * 1.2 - 1.0 } else { 0.0 }, 0.0, 0.0],
                    ends: open.then_some(far * 0.5),
                    ..Bone::default()
                });
            }
            model
                .parts
                .extend(self.parts.iter().filter(|p| p.link).map(|p| Part {
                    bone: if p.bone == LINK { &name } else { &still }.clone(),
                    mirror: false,
                    ..p.clone()
                }));
        }
        model
    }
}

impl Kind for Model {
    const FOLDER: &'static str = "models";

    fn problems(&self, out: &mut Vec<String>) {
        out.extend(self.faults.iter().cloned());
        for one in self.family() {
            let mut own = Vec::new();
            one.sound(&mut own);
            // What is wrong with all of them is told once.
            own.retain(|p| !out.contains(p));
            out.append(&mut own);
        }
    }
}

impl Model {
    /// What is wrong with this one of its family.
    fn sound(&self, out: &mut Vec<String>) {
        if self.snow.is_some_and(|s| !(0.0..=1.0).contains(&s)) {
            out.push("`snow` goes from 0 to 1".into());
        }
        let bone = |n: &str| {
            n == "root" || n == LINK && self.joins() || self.bones.iter().any(|b| b.name == n)
        };
        for (i, b) in self.bones.iter().enumerate() {
            if let Some(p) = &b.parent
                && p != "root"
                && !self.bones[..i].iter().any(|q| q.name == *p)
            {
                out.push(format!(
                    "bone {}: its parent {p} must come before it",
                    b.name
                ));
            }
        }
        for (on, skin) in self
            .parts
            .iter()
            .map(|p| (&p.bone, p.skin))
            .chain(self.marks.iter().map(|m| (&m.bone, m.skin)))
            .chain(self.marks.iter().filter_map(|m| Some((&m.bone, m.glint?))))
            .chain(self.marks.iter().filter_map(|m| Some((&m.bone, m.look?.1))))
        {
            if !bone(on) {
                out.push(format!("no bone {on}"));
            }
            if skin >= self.skins.len() {
                out.push(format!("no skin {skin}"));
            }
        }
        let named = self.marks.iter().filter_map(|m| m.on.as_ref());
        for r in &self.runes {
            if !bone(&r.bone) {
                out.push(format!("no bone {}", r.bone));
            }
            if r.skin >= self.skins.len() {
                out.push(format!("no skin {}", r.skin));
            }
        }
        let ends = self
            .parts
            .iter()
            .flat_map(|p| p.toward.iter().chain(&p.and));
        for on in named.chain(ends) {
            if !bone(on) {
                out.push(format!("no bone {on}"));
            }
        }
        let shapes = self.parts.iter().map(|p| &p.shape);
        let shapes = shapes.chain(self.marks.iter().map(|m| &m.shape));
        out.extend(shapes.filter_map(Shape::wrong).map(str::to_owned));
        for p in &self.parts {
            let (limb, web) = match p.shape {
                Shape::Limb { .. } | Shape::Bough { .. } => (true, false),
                Shape::Web { .. } => (true, true),
                _ => (false, false),
            };
            if p.toward.is_some() && (!limb || p.mirror) {
                out.push("only a limb or web that is not mirrored reaches toward a bone".into());
            }
            if p.and.is_some() && (!web || p.mirror) {
                out.push("only a web that is not mirrored reaches toward two bones".into());
            }
        }
        for flow in self.skins.iter().filter_map(|s| s.flow.as_ref()) {
            if flow.ramps.is_empty() || flow.band <= 0.0 {
                out.push("a flow has ramps and a band higher than 0".into());
            }
        }
        if self.size <= 0.0 || self.forms.values().any(|f| f.size <= 0.0) {
            out.push("a size is more than 0".into());
        }
        for (name, form) in &self.forms {
            for b in &form.bones {
                if !self.bones.iter().any(|q| q.name == b.bone) {
                    out.push(format!("form {name}: no bone {}", b.bone));
                }
            }
        }
        if self
            .parts
            .iter()
            .any(|p| p.link && p.bone != "root" && p.bone != LINK)
        {
            out.push("links go on the root or on `link`".into());
        }
        if self.joins() && (self.front != 0.0 || self.size != 1.0) {
            out.push("what links across tiles is drawn as the ground is: front 0, size 1".into());
        }
        if let Some(n) = self.grip.floats.as_ref().filter(|n| !bone(n)) {
            out.push(format!("grip: no bone {n}"));
        }
        if !(0.0..=1.0).contains(&self.front) {
            out.push("front is 0 to 1".into());
        }
        if let Some(i) = self.local.iter().find(|i| **i >= self.skins.len()) {
            out.push(format!("local: no skin {i}"));
        }
        if let Some(i) = self.ground_skins.iter().find(|i| **i >= self.skins.len()) {
            out.push(format!("ground_skins: no skin {i}"));
        }
        limb::unsound(&self.limbs, bone, out);
        let flows = self.skins.iter().any(|s| s.flow.is_some());
        for (name, clip) in &self.clips {
            limb::astray(name, &clip.goals, &self.limbs, bone, out);
            if name == "idle" && clip.is_still() {
                if flows {
                    out.push("a flow needs an idle of several frames, tracks or none".into());
                }
                continue;
            }
            if !clip.moves() && !flows {
                out.push(format!(
                    "clip {name}: moves nothing. Leave out the idle of what stands still"
                ));
            }
            if clip.frames < 2 || clip.seconds <= 0.0 {
                out.push(format!("clip {name}: needs 2 frames or more and a length"));
            }
            for t in &clip.tracks {
                if !bone(&t.bone) {
                    out.push(format!("clip {name}: no bone {}", t.bone));
                }
                if t.keys.windows(2).any(|k| k[0].0 >= k[1].0) {
                    out.push(format!("clip {name}: keys of {} out of order", t.bone));
                }
                if let ([first, ..], [.., last]) = (&t.keys[..], &t.keys[..])
                    && !clip.once
                    && last.0 >= 1.0
                    && !(0..3).all(|i| same(t.of, first.1[i], last.1[i]))
                {
                    out.push(format!("clip {name}: {} jumps where it loops", t.bone));
                }
            }
        }
        for (name, s) in &self.states {
            if !matches!(name.as_str(), "set" | "unset" | "loaded") {
                out.push(format!("no state is called {name}"));
            }
            let named = [(&s.enters, true), (&s.stays, false), (&s.leaves, true)];
            for (clip, once) in named.iter().filter_map(|(c, o)| Some((c.as_ref()?, *o))) {
                match self.clips.get(clip) {
                    None => out.push(format!("state {name}: no clip {clip}")),
                    Some(c) if c.once != once => out.push(format!(
                        "state {name}: {clip} must {}",
                        if once { "play once" } else { "go round" }
                    )),
                    Some(_) => {}
                }
            }
            if s.enters.is_none() && s.stays.is_none() {
                out.push(format!("state {name}: looks like no state at all"));
            }
        }
        if let Some(s) = &self.signs {
            if let Some(b) = s.bone.as_ref().filter(|n| !bone(n)) {
                out.push(format!("signs: no bone {b}"));
            }
            if let Some(f) = s.faces.iter().find(|f| !bone(&f.bone)) {
                out.push(format!("signs: no bone {}", f.bone));
            }
            let skins = s.skins.iter().chain(s.faces.iter().map(|f| &f.skin));
            if let Some(i) = skins.chain(&s.blank).find(|i| **i >= self.skins.len()) {
                out.push(format!("signs: no skin {i}"));
            }
            let hangs = |b: &Bone| b.parent.is_some() && b.parent == s.bone;
            if self.bones.iter().any(hangs) {
                out.push("signs: nothing hangs on the bone that is a sign".into());
            }
        }
        if !matches!(self.views, 1 | 8) {
            out.push("views is 1 or 8".into());
        }
    }
}

/// What a part is covered in.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Skin {
    pub ramp: Ref<Ramp>,
    /// Strength of its highlight, 0 to 1: fur 0, wood 0.2, brass 0.9.
    #[serde(default)]
    pub shine: f32,
    /// How small and hard the highlight is, 0 to 1.
    #[serde(default)]
    pub polish: f32,
    /// Gives off its own light, 0 to 1.
    #[serde(default)]
    pub glow: f32,
    /// Small relief across it.
    #[serde(default)]
    pub grain: Option<Grain>,
    /// Has no line around it: flame, light, mist.
    #[serde(default)]
    pub bare: bool,
    /// Pressed into the ground or cut into it, not laid on it: a footprint, a crack, a rune. It is made as if it lay there,
    /// and baked as the hollow it would leave, its sides facing inward. It has no line, no height and no shadow.
    #[serde(default)]
    pub pressed: bool,
    /// What is covered in it is never drawn: it is a mark that says where something is made of particles, how wide
    /// that is and in which colors, and the particles that come from [`crate::mood::Origin::Mark`] with the same
    /// word are all one sees of it: `Some("fire")`.
    #[serde(default)]
    pub sheds: Option<Shed>,
    /// A beam of light that rises. It is not drawn either: what is covered in it says where a beam stands, how wide
    /// and how high, and the light itself is made by the card, soft and never still.
    #[serde(default)]
    pub beams: bool,
    /// Lets through what is behind it: the share of its pixels left out, in an even pattern.
    #[serde(default)]
    pub sheer: f32,
    /// Bands of other ramps that travel up over it as a clip goes by.
    #[serde(default)]
    pub flow: Option<Flow>,
}

/// Moving colors: a rainbow's shimmer, creeping lava, pulsing poison.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    /// One after the other, and round again. The skin's own ramp is not among them unless named.
    pub ramps: Vec<Ref<Ramp>>,
    /// Height of a band in tiles.
    pub band: f32,
    /// How often all of them pass during a clip, so that a loop closes.
    #[serde(default = "once")]
    pub turns: u8,
}

/// Each with its size in tiles: of a hair, a scale, a streak, a stone, a thread, a board, a tuft, a dent, a wave, a
/// face, a crease.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Grain {
    Fur(f32),
    Scales(f32),
    Wood(f32),
    Rock(f32),
    Weave(f32),
    /// Boards side by side, along the longest side of the shape.
    Planks(f32),
    /// Tufts of leaves. They stand out, so the outline is scalloped too.
    Leaves(f32),
    /// Beaten metal: shallow dents side by side, without lines.
    Hammered(f32),
    /// Metal folded many times: pale and dark in waves across it.
    Folded(f32),
    /// Cut or grown in flat faces with bright edges.
    Facets(f32),
    /// Hide with creases and pores.
    Leather(f32),
}

#[derive(Debug, Clone, Default)]
pub struct Bone {
    pub name: String,
    pub parent: Option<String>,
    /// The joint, from the parent's joint, at rest.
    pub at: V3,
    /// Degrees at rest, which clips add to.
    pub turn: V3,
    /// Added to a scale of 1 at rest, which clips add to: -1 is hidden until a clip shows it.
    pub swell: V3,
    /// Degrees it stays turned toward the viewer when the model is seen from the side, and less when seen
    /// from between front and side. Heads are drawn so: both ears and a cheek show, not a flat profile.
    pub cheat: f32,
    /// Turns with the model but not with its parent.
    pub upright: bool,
    /// Drawn only this far along its x, without a line there: what goes on is the neighbour's.
    pub ends: Option<f32>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(default = "root")]
    pub bone: String,
    pub skin: usize,
    pub shape: Shape,
    /// From its bone's joint.
    #[serde(default)]
    pub at: V3,
    /// Degrees about x, then y, then z.
    #[serde(default)]
    pub turn: V3,
    /// Mirrored across x = 0 of its bone as well.
    #[serde(default)]
    pub mirror: bool,
    #[serde(default)]
    pub join: Join,
    /// For a limb: it ends at this bone's joint instead of at `to`, wherever a clip takes the two. Legs reach
    /// their feet and necks their heads with it.
    #[serde(default)]
    pub toward: Option<String>,
    /// For a web, the bone its other corner goes along with.
    #[serde(default)]
    pub and: Option<String>,
    /// Reaches out to a neighbouring tile. Made going east, from the middle to the edge of the tile at 0.5,
    /// on the root; [`Model::joined`] turns it to where neighbours are. One on a bone called `link` is moved by
    /// the tracks of that name: a rail that goes down with its bars.
    #[serde(default)]
    pub link: bool,
}

/// How a part meets the parts before it.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Join {
    /// Its own edge, with a line where it overlaps.
    #[default]
    Hard,
    /// Flows into earlier parts of the same skin over this distance.
    Soft(f32),
    /// Taken out of earlier parts of the same bone, leaving its own skin inside.
    Cut,
}

/// Its measures are numbers, or formulas in a plan that models are grown from.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Shape<N = f32> {
    Ball(N),
    /// Half sizes.
    Egg([N; 3]),
    /// Half sizes, and how round its edges are.
    Box([N; 3], N),
    /// To this point, with a radius at each end.
    Limb {
        to: [N; 3],
        from_r: N,
        to_r: N,
    },
    /// A limb that bends, as branches, stems and fingers do: one smooth line, thinner toward its end.
    Bough {
        to: [N; 3],
        /// How far its middle is off the straight way there.
        #[serde(default)]
        bow: [N; 3],
        /// How far it swings aside in its first half, and to the other side in its second.
        #[serde(default)]
        sway: [N; 3],
        from_r: N,
        to_r: N,
    },
    /// Along z from its middle: radius, half height, rounding.
    Drum {
        r: N,
        half: N,
        round: N,
    },
    /// Along z from its base.
    Cone {
        base: N,
        tip: N,
        height: N,
    },
    /// Lying flat: to the middle of the tube, and the tube.
    Ring {
        r: N,
        tube: N,
    },
    /// A flat blade in x and z: half width at the root, length, thickness, how far it bends in y.
    Blade {
        half: N,
        length: N,
        thick: N,
        bend: N,
    },
    /// Along z from its foot, cut into flat faces: a prism that widens or narrows up to a height, and a point on it.
    /// Its first face looks to +y.
    Crystal {
        /// 3 to 8.
        sides: N,
        /// From the axis to the corners, at the foot and where it is widest.
        foot: N,
        wide: N,
        /// Where that is, as a share of the height. 0 makes a plain pyramid, 1 a block.
        at: N,
        height: N,
        /// How far off the axis its point is.
        #[serde(default)]
        tip: [N; 2],
        /// The share of its height that is broken off, at a slant that looks to +y.
        #[serde(default)]
        cut: N,
        /// How unlike each other its faces are, 0 to 1. Less than 0 goes round the other way.
        #[serde(default)]
        uneven: N,
    },
    /// Skin spread from its own place to two others, with an edge between those that hangs in: of a wing, a fin or a
    /// sail. Between bones it folds and opens as they do, and is never stretched on the picture.
    Web {
        a: [N; 3],
        b: [N; 3],
        /// Half of it.
        thick: N,
        /// How far the edge hangs in, as a share of its length.
        #[serde(default)]
        sag: N,
    },
}

impl Shape {
    /// The most sides a crystal has.
    pub const SIDES: u8 = 8;

    /// How far it goes one way from its own middle, in the space it is made in.
    pub fn reach(&self, way: V3) -> f32 {
        let across = |x: f32, y: f32| libm::sqrtf(x * x + y * y);
        let flat = across(way[0], way[1]);
        let long = across(flat, way[2]);
        let to = |p: V3| p[0] * way[0] + p[1] * way[1] + p[2] * way[2];
        match *self {
            Self::Ball(r) => r * long,
            Self::Egg(h) => across(across(h[0] * way[0], h[1] * way[1]), h[2] * way[2]),
            Self::Box(h, round) => {
                let round = round.min(h[0]).min(h[1]).min(h[2]);
                let edge: f32 = (0..3).map(|i| (h[i] - round) * way[i].abs()).sum();
                edge + round * long
            }
            Self::Limb {
                to: end,
                from_r,
                to_r,
            } => (from_r * long).max(to(end) + to_r * long),
            Self::Bough { .. } => Bend::of(self).map_or(0.0, |b| b.reach(way)),
            Self::Drum { r, half, .. } => r * flat + half * way[2].abs(),
            Self::Cone { base, tip, height } => (base * flat).max(tip * flat + height * way[2]),
            Self::Ring { r, tube } => r * flat + tube * long,
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => {
                let root = half * way[0].abs();
                root.max(to([0.0, bend, length])) + thick * way[1].abs()
            }
            Self::Crystal {
                foot,
                wide,
                at,
                height,
                tip,
                ..
            } => (foot * flat)
                .max(wide * flat + at * height * way[2])
                .max(to([tip[0], tip[1], height])),
            Self::Web { a, b, thick, .. } => to(a).max(to(b)).max(0.0) + thick * long,
        }
    }

    /// What cannot be made of its measures.
    fn wrong(&self) -> Option<&'static str> {
        let Self::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            tip,
            cut,
            uneven,
        } = *self
        else {
            return None;
        };
        let share = 0.0..=1.0;
        if !(2.5..f32::from(Self::SIDES) + 0.5).contains(&sides) {
            Some("a crystal has 3 to 8 sides")
        } else if foot < 0.0 || wide <= 0.0 || height <= 0.0 {
            Some("a crystal is wider and higher than 0")
        } else if !(share.contains(&at) && share.contains(&uneven.abs())) {
            Some("a crystal is widest at a share of its height, and uneven by one")
        } else if !(0.0..1.0).contains(&cut) {
            Some("what is broken off a crystal is less than all of it")
        } else if tip[0] * tip[0] + tip[1] * tip[1] > height * height {
            Some("the point of a crystal is not farther aside than it is high")
        } else {
            None
        }
    }

    /// The same shape, mirrored across x = 0.
    pub fn across(mut self) -> Self {
        match &mut self {
            Self::Limb { to, .. } => to[0] = -to[0],
            Self::Bough { to, bow, sway, .. } => {
                for v in [to, bow, sway] {
                    v[0] = -v[0];
                }
            }
            Self::Web { a, b, .. } => {
                a[0] = -a[0];
                b[0] = -b[0];
            }
            Self::Crystal { tip, uneven, .. } => {
                tip[0] = -tip[0];
                *uneven = -*uneven;
            }
            _ => {}
        }
        self
    }

    /// The same shape, this many times as large.
    pub fn times(self, by: f32) -> Self {
        let all = |v: V3| v.map(|c| c * by);
        match self {
            Self::Ball(r) => Self::Ball(r * by),
            Self::Egg(half) => Self::Egg(all(half)),
            Self::Box(half, round) => Self::Box(all(half), round * by),
            Self::Limb { to, from_r, to_r } => Self::Limb {
                to: all(to),
                from_r: from_r * by,
                to_r: to_r * by,
            },
            Self::Bough {
                to,
                bow,
                sway,
                from_r,
                to_r,
            } => Self::Bough {
                to: all(to),
                bow: all(bow),
                sway: all(sway),
                from_r: from_r * by,
                to_r: to_r * by,
            },
            Self::Drum { r, half, round } => Self::Drum {
                r: r * by,
                half: half * by,
                round: round * by,
            },
            Self::Cone { base, tip, height } => Self::Cone {
                base: base * by,
                tip: tip * by,
                height: height * by,
            },
            Self::Ring { r, tube } => Self::Ring {
                r: r * by,
                tube: tube * by,
            },
            Self::Blade {
                half,
                length,
                thick,
                bend,
            } => Self::Blade {
                half: half * by,
                length: length * by,
                thick: thick * by,
                bend: bend * by,
            },
            Self::Crystal {
                sides,
                foot,
                wide,
                at,
                height,
                tip,
                cut,
                uneven,
            } => Self::Crystal {
                sides,
                foot: foot * by,
                wide: wide * by,
                at,
                height: height * by,
                tip: tip.map(|c| c * by),
                cut,
                uneven,
            },
            Self::Web { a, b, thick, sag } => Self::Web {
                a: all(a),
                b: all(b),
                thick: thick * by,
                sag,
            },
        }
    }
}

/// Paint: where this shape touches the surface of a part of its bone, the skin changes. Follows the body.
#[derive(Debug, Clone)]
pub struct Mark {
    pub bone: String,
    pub skin: usize,
    pub shape: Shape,
    pub at: V3,
    pub turn: V3,
    pub mirror: bool,
    /// Must stay readable: never thinned away at small sizes. For eyes and mouths. Drawn as whole pixels
    /// that move together with its bone.
    pub keep: bool,
    /// Paints the parts of this bone instead of its own, so that eyes can move on a head.
    pub on: Option<String>,
    /// Left out below this many pixels a tile: a mouth that would crowd a face at 16.
    pub from: u16,
    /// For one that is kept: a single pixel of this skin at its upper left, where it is big enough to have
    /// one. The light in an eye.
    pub glint: Option<usize>,
    /// For one that is kept: it is an eye that looks out of a dark place. How it looks, and the skin of the dark, which
    /// is its lid, its rim and its pupil. Two such eyes never run into each other.
    pub look: Option<(Gaze, usize)>,
}

/// The ways an eye can look out of the dark. Each is drawn for the pixels it has, from a single one to a large eye.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gaze {
    /// A small light in a dark hollow.
    Ember,
    /// All its color, with an upright pupil. Only where it is three pixels wide: at any other size it is a slit.
    Cat,
    /// Its color under a heavy brow.
    Scowl,
    /// A narrow cut of light, slanting down to the middle.
    Slit,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub seconds: f32,
    /// Drawings in it. Pixel art holds each one rather than sliding between them.
    pub frames: u16,
    /// Plays once and stays, rather than going round.
    pub once: bool,
    /// Nothing below this height is drawn, for what is in water.
    pub above: Option<f32>,
    pub tracks: Vec<Track>,
    /// Where it wants hands, blades and heads, over what the tracks do.
    pub goals: Vec<Goal>,
    /// Joints stay where tracks have put them, and limbs are as long as that makes them.
    pub loose: bool,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub bone: String,
    pub of: Motion,
    /// Goes round a whole number of times, so a loop closes.
    #[serde(default)]
    pub waves: Vec<Wave>,
    /// Poses over the clip: time 0 to 1, value. Eased between. A loop eases from the last to the first.
    #[serde(default)]
    pub keys: Vec<(f32, V3)>,
}

impl Clip {
    /// One drawing, for good.
    pub const fn still() -> Self {
        Self {
            seconds: 1.0,
            frames: 1,
            once: false,
            above: None,
            tracks: Vec::new(),
            goals: Vec::new(),
            loose: false,
        }
    }

    const fn is_still(&self) -> bool {
        self.frames == 1 && !self.moves()
    }

    /// Whether any bone does something in it.
    pub const fn moves(&self) -> bool {
        !(self.tracks.is_empty() && self.goals.is_empty())
    }
}

impl Track {
    /// The same in a loop, this share of it later.
    fn later(&self, by: f32) -> Self {
        let mut track = self.clone();
        if by == 0.0 {
            return track;
        }
        for w in &mut track.waves {
            w.phase -= f32::from(w.turns) * by;
        }
        // The end of a loop is its beginning.
        if track.keys.len() > 1 && track.keys.last().is_some_and(|k| k.0 >= 1.0) {
            track.keys.pop();
        }
        for k in &mut track.keys {
            k.0 = (k.0 + by).fract();
        }
        track.keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        track
    }
}

/// What tracks call the parts that reach out to neighbours.
pub(crate) const LINK: &str = "link";
/// Within the names of the bones that carry the shapes of signs.
const FACE: &str = "-face-";

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Tiles from rest.
    Move,
    /// Degrees from rest.
    Turn,
    /// Added to a scale of 1. Bones on it move along but keep their size, unless it shrinks to nothing.
    Swell,
    /// Tiles from rest over the ground. The ground is seen from higher up than the figures on it, so this goes
    /// as far on the picture as the ground does: a foot that treads back as fast as its owner walks stands
    /// still.
    Tread,
}

/// Whether two poses look alike: a whole turn is no turn.
fn same(of: Motion, a: f32, b: f32) -> bool {
    let apart = (a - b).abs();
    apart < 1e-4 || (of == Motion::Turn && (apart % 360.0) < 1e-3)
}

/// `amount * sin(turns * t + phase)`, with phase in whole turns.
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Wave {
    pub amount: V3,
    #[serde(default = "once")]
    pub turns: u8,
    #[serde(default)]
    pub phase: f32,
}

fn root() -> String {
    "root".into()
}
const fn whole() -> f32 {
    1.0
}
const fn once() -> u8 {
    1
}

impl Sign {
    /// Puts its shape on a bone of a model, with the skins from `first` on.
    fn drawn(&self, face: &Face, bone: &str, first: usize, model: &mut Model) {
        let name = format!("{bone}{FACE}{}", model.bones.len());
        model.bones.push(Bone {
            name: name.clone(),
            parent: Some(bone.to_owned()),
            at: face.at,
            turn: face.turn,
            ..Bone::default()
        });
        model.parts.extend(self.shape.iter().map(|p| Part {
            bone: name.clone(),
            skin: first + face.skin,
            shape: p.shape.times(face.size),
            at: p.at.map(|c| c * face.size),
            ..p.clone()
        }));
    }
}
