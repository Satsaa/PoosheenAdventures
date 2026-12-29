//! What is part of the ground: litter, tracks, cracks, runes, a drift of snow. It has no line around it, as grass and
//! puddles have none, so that a line says: this is something one can meet, use or pick up.

use crate::{Content, Stands, Thing};
use std::sync::Arc;

/// What is drawn more from the front than this stands up from the ground.
const LIES: f32 = 0.35;

/// What is made to be noticed though it lies there: ways, what people put down, and what grows.
const NOTICED: [&str; 10] = [
    "way-down",
    "way-out",
    "steps-out",
    "hatch",
    "ladder-up",
    "hidden-ladder",
    "lift",
    "light-shaft",
    "furniture",
    "plant",
];

impl Thing {
    /// Whether it is scenery that belongs to the ground, given how far its model is drawn from the front: it lies there,
    /// one walks over it, and there is nothing to do about it.
    pub fn is_ground(&self, front: f32) -> bool {
        let used = self.item.is_some()
            || self.refills.is_some()
            || self.gate.is_some()
            || self.holds.is_some()
            || !self.posts.is_empty()
            || self.turns
            || self.gathers > 0
            || !self.shows.is_empty()
            || self.mechanism.is_some()
            || self.actor.is_some()
            || self.span.is_some()
            || self.beam.is_some();
        let noticed = || self.tags.iter().any(|t| NOTICED.contains(&t.0.as_str()));
        let lies = self.stands == Stands::Floor && !self.solid && !self.low && front <= LIES;
        self.ground.unwrap_or_else(|| lies && !used && !noticed())
    }
}

impl Content {
    /// Tells the models of what is part of the ground that they are. A thing that hides among such things shares their
    /// model, and so looks no different.
    pub(crate) fn lay(&mut self) {
        for t in &self.things.entries {
            for (m, _) in &t.models {
                let model = &mut self.models.entries[usize::from(m.index)];
                if t.is_ground(model.front) {
                    model.ground = true;
                    for k in Arc::make_mut(&mut model.kin) {
                        k.ground = true;
                    }
                }
            }
        }
    }
}
