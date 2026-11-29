//! Port of the baking half of `demo/src/render/bake/creatures.ts`.
//!
//! Articulated characters (enemies, NPCs, the player marker) are rendered into animation frames for
//! 3 facings (s, e, n; west = east mirrored). Each creature's model is its entry in content's
//! registry (`CreatureId::def().model`, built with the `model` crate); this module poses it for a
//! frame of a clip. This is the "model-based" half of the hybrid: a real skinned-mesh renderer can
//! later replace `creature_model` + the baker and fill the same clip/frame layout (see Clip in
//! ./sheet.rs).

use model::{Model, Pose};

/// the creatures with baked animation (content's registry: every id names its model)
pub use content::CreatureId;
/// a facing: s, e, n
pub use model::{Dir, DIRS};

/// an animation clip
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipName {
    Idle,
    Walk,
}

impl ClipName {
    pub fn name(self) -> &'static str {
        match self {
            ClipName::Idle => "idle",
            ClipName::Walk => "walk",
        }
    }
    /// `CLIPS[clip]`: how long one cycle lasts, in seconds, and the most frames it is drawn in
    pub fn cycle(self) -> f64 {
        match self {
            ClipName::Idle => 0.8,
            ClipName::Walk => 4.0 / 7.0,
        }
    }
    pub fn max_frames(self) -> f64 {
        match self {
            ClipName::Idle => 2.0,
            ClipName::Walk => 10.0,
        }
    }
}

pub const DEFAULT_ANIM_FPS: f64 = 7.0;
/// frames of a clip at a frame rate: as many as its cycle holds, within what the atlas has room for
pub fn clip_frames(clip: ClipName, fps: f64) -> f64 {
    clip.max_frames().min((clip.cycle() * fps + 0.5).floor()).max(2.0)
}

/// A creature's model in frame `frame` of `n_f` of a clip, facing `dir`.
pub fn creature_model(kind: CreatureId, dir: Dir, clip: ClipName, frame: f64, n_f: f64) -> Model {
    let pose = Pose { walk: frame / n_f, idle: frame / n_f, moving: clip == ClipName::Walk };
    (kind.def().model)(pose, dir)
}
