//! What comes out.

use content::creature::{Arena, Moves, Phase, Senses, Strikes, Temper, Weakness};
use content::creature::Attack;
use content::{Light, Model, Ref, Role};

#[derive(Clone, Debug)]
pub struct Creature {
    pub name: String,
    pub about: String,
    /// Has `idle`, `walk`, `alert`, `hurt`, `stunned`, `defeat` and `sleep`, three clips for each strike, and
    /// others where they fit. Bosses have a form for each phase after the first.
    pub model: Model,
    pub rank: Role,
    /// Half the width of the ground it takes, in tiles.
    pub girth: f32,
    /// How tall it is drawn, in tiles.
    pub tall: f32,
    /// 1 light, 2 like the hero, 3 heavy.
    pub weight: u8,
    /// In quarters of a heart.
    pub hearts: u16,
    pub going: Going,
    pub senses: Senses,
    pub temper: Temper,
    /// How many are met together.
    pub group: (u8, u8),
    pub strikes: Vec<Strike>,
    pub weakness: Weakness,
    /// Tags of things.
    pub drops: Vec<String>,
    pub light: Option<Light>,
    pub says: Vec<String>,
    /// For minibosses and bosses.
    pub stage: Option<Stage>,
}

/// How it gets about, with its clip `walk`.
#[derive(Clone, Debug)]
pub struct Going {
    pub moves: Moves,
    /// Tiles a second when the clip plays at its own speed. Play it faster to go faster, and feet still hold.
    pub speed: f32,
    /// Tiles in one round of the clip.
    pub stride: f32,
    /// Share of the stride that is made during each drawing.
    pub pace: Vec<f32>,
}

/// An attack as this one does it, sized.
#[derive(Clone, Debug)]
pub struct Strike {
    pub of: Ref<Attack>,
    pub name: String,
    pub hits: Strikes,
    pub windup: String,
    pub clip: String,
    pub recover: String,
    pub hurts: u8,
    pub rests: f32,
    /// What flies.
    pub shot: Option<Model>,
}

/// The fight as a whole.
#[derive(Clone, Debug)]
pub struct Stage {
    pub about: String,
    pub phases: Vec<Phase>,
    /// The form of the model for each phase. None is the model as it is.
    pub forms: Vec<Option<String>>,
    pub arena: Arena,
}
