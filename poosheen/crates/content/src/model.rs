//! Models: solid shapes on a skeleton, moved by clips. Hand-made models are files of this; the creature
//! builder makes the same thing in memory, so both bake, light and animate alike.
//!
//! Units are tiles. +x is east, +y south toward the viewer, +z up. A model faces south and stands on
//! z = 0 with its footprint centred on the origin.

use crate::{Kind, Ramp, Ref};
use serde::Deserialize;
use std::collections::BTreeMap;

pub type V3 = [f32; 3];

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub skins: Vec<Skin>,
    /// Parents come before children. Bone 0 is the root; a model without bones gets one named `root`.
    #[serde(default)]
    pub bones: Vec<Bone>,
    pub parts: Vec<Part>,
    /// Painted on the parts, later over earlier.
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// By name. Every model has an `idle` that visibly moves.
    pub clips: BTreeMap<String, Clip>,
    /// Views that differ: 1 when it looks the same from everywhere, else 8.
    #[serde(default = "eight")]
    pub views: u8,
    /// How far it is drawn from the front rather than from high above, 0 to 1. What lies on or fills the
    /// ground is 0. Figures and trees look right near 0.5: the ground they cover is foreshortened, as in
    /// drawings, so that a ball is round and not half as tall again.
    #[serde(default)]
    pub front: f32,
    /// Everything about it times this: shapes, joints and how far clips move them. Lines stay a pixel.
    #[serde(default = "whole")]
    pub size: f32,
    /// The same body built otherwise, by name: see [`Model::formed`].
    #[serde(default)]
    pub forms: BTreeMap<String, Form>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            skins: Vec::new(),
            bones: Vec::new(),
            parts: Vec::new(),
            marks: Vec::new(),
            clips: BTreeMap::new(),
            views: eight(),
            front: 0.0,
            size: whole(),
            forms: BTreeMap::new(),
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
}

impl Kind for Model {
    const FOLDER: &'static str = "models";

    fn problems(&self, out: &mut Vec<String>) {
        let bone = |n: &str| n == "root" || self.bones.iter().any(|b| b.name == n);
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
        {
            if !bone(on) {
                out.push(format!("no bone {on}"));
            }
            if skin >= self.skins.len() {
                out.push(format!("no skin {skin}"));
            }
        }
        let named = self.marks.iter().filter_map(|m| m.on.as_ref());
        for on in named.chain(self.parts.iter().filter_map(|p| p.toward.as_ref())) {
            if !bone(on) {
                out.push(format!("no bone {on}"));
            }
        }
        for p in self.parts.iter().filter(|p| p.toward.is_some()) {
            if !matches!(p.shape, Shape::Limb { .. }) || p.mirror {
                out.push("only a limb that is not mirrored reaches toward a bone".into());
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
        if !(0.0..=1.0).contains(&self.front) {
            out.push("front is 0 to 1".into());
        }
        match self.clips.get("idle") {
            None => out.push("everything moves: it needs an idle clip".into()),
            Some(c) if c.tracks.is_empty() => {
                out.push("everything moves: its idle clip has no tracks".into())
            }
            Some(_) => {}
        }
        for (name, clip) in &self.clips {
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

/// Each with its size in tiles: of a hair, a scale, a streak, a stone, a thread, a board, a tuft.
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
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// The joint, from the parent's joint, at rest.
    pub at: V3,
    /// Degrees at rest, which clips add to.
    #[serde(default)]
    pub turn: V3,
    /// Added to a scale of 1 at rest, which clips add to: -1 is hidden until a clip shows it.
    #[serde(default)]
    pub swell: V3,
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
}

/// Paint: where this shape touches the surface of a part of its bone, the skin changes. Follows the body.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    #[serde(default = "root")]
    pub bone: String,
    pub skin: usize,
    pub shape: Shape,
    #[serde(default)]
    pub at: V3,
    #[serde(default)]
    pub turn: V3,
    #[serde(default)]
    pub mirror: bool,
    /// Must stay readable: never thinned away at small sizes. For eyes and mouths. Drawn as whole pixels
    /// that move together with its bone.
    #[serde(default)]
    pub keep: bool,
    /// Paints the parts of this bone instead of its own, so that eyes can move on a head.
    #[serde(default)]
    pub on: Option<String>,
    /// Left out below this many pixels a tile: a mouth that would crowd a face at 16.
    #[serde(default)]
    pub from: u16,
    /// For one that is kept: a single pixel of this skin at its upper left, where it is big enough to have
    /// one. The light in an eye.
    #[serde(default)]
    pub glint: Option<usize>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub seconds: f32,
    /// Drawings in it. Pixel art holds each one rather than sliding between them.
    pub frames: u16,
    /// Plays once and stays, rather than going round.
    #[serde(default)]
    pub once: bool,
    /// Nothing below this height is drawn, for what is in water.
    #[serde(default)]
    pub above: Option<f32>,
    pub tracks: Vec<Track>,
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

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Tiles from rest.
    Move,
    /// Degrees from rest.
    Turn,
    /// Added to a scale of 1. Bones on it move along but keep their size.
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
const fn eight() -> u8 {
    8
}
const fn whole() -> f32 {
    1.0
}
const fn once() -> u8 {
    1
}
