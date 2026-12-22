//! Models: solid shapes on a skeleton, moved by clips. Hand-made models are files of this; the creature
//! builder makes the same thing in memory, so both bake, light and animate alike.
//!
//! Units are tiles. +x is east, +y south toward the viewer, +z up. A model faces south and stands on
//! z = 0 with its footprint centred on the origin.

use crate::{Kind, Ramp, Ref};
use serde::Deserialize;
use std::collections::BTreeMap;

pub type V3 = [f32; 3];

#[derive(Deserialize, Debug, Clone, Default)]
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
        {
            if !bone(on) {
                out.push(format!("no bone {on}"));
            }
            if skin >= self.skins.len() {
                out.push(format!("no skin {skin}"));
            }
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
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Grain {
    Fur(f32),
    Scales(f32),
    Wood(f32),
    Rock(f32),
    Weave(f32),
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// The joint, from the parent's joint, at rest.
    pub at: V3,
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

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Ball(f32),
    /// Half sizes.
    Egg(V3),
    /// Half sizes, and how round its edges are.
    Box(V3, f32),
    /// To this point, with a radius at each end.
    Limb {
        to: V3,
        from_r: f32,
        to_r: f32,
    },
    /// Along z from its middle: radius, half height, rounding.
    Drum {
        r: f32,
        half: f32,
        round: f32,
    },
    /// Along z from its base.
    Cone {
        base: f32,
        tip: f32,
        height: f32,
    },
    /// Lying flat: to the middle of the tube, and the tube.
    Ring {
        r: f32,
        tube: f32,
    },
    /// A flat blade in x and z: half width at the root, length, thickness, how far it bends in y.
    Blade {
        half: f32,
        length: f32,
        thick: f32,
        bend: f32,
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
    /// Must stay readable: never thinned away at small sizes. For eyes and mouths.
    #[serde(default)]
    pub keep: bool,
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
    /// Poses over the clip: time 0 to 1, value. Eased between.
    #[serde(default)]
    pub keys: Vec<(f32, V3)>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Tiles from rest.
    Move,
    /// Degrees from rest.
    Turn,
    /// Added to a scale of 1.
    Swell,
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
const fn once() -> u8 {
    1
}
