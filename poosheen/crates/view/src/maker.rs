//! What the viewer asks of whoever makes worlds.

use crate::guide::Guide;
use crate::scene::Art;
use content::Recipe;
use core_::{World, wire};
use pact::stage::Stage;
use std::sync::Arc;

/// Tells what is being done, in a few words, and how much of the whole is done, 0 to 1. Answers whether to go on.
pub type Say<'a> = &'a dyn Fn(&str, f32) -> bool;

/// A world and what its maker knows about it.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub world: World,
    pub guide: Guide,
}

wire! {
    Found { world, guide }
}

impl From<World> for Found {
    fn from(world: World) -> Self {
        Self {
            world,
            guide: Guide::default(),
        }
    }
}

pub trait Maker: Send + Sync {
    /// Makes the world of a seed, away from the thread that draws. `None` when told to stop.
    fn make(&self, seed: u64, say: Say) -> Option<Found>;
    /// The same by a recipe. Those who know no dials go by its seed alone.
    fn follow(&self, recipe: &Recipe, say: Say) -> Option<Found> {
        self.make(recipe.seed, say)
    }
    /// All that the world of a recipe follows from, but for the program and its content: two worlds that differ never
    /// have the same. One that has no such name is not kept for another day.
    fn recipe(&self, _recipe: &Recipe) -> Option<String> {
        None
    }
    /// The looks of a world at a density.
    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art>;
    /// Who tells what happens in a world as time goes by, if anybody does. Without, it stays as it was made.
    fn stage(&self, _world: &Arc<World>) -> Option<Arc<dyn Stage>> {
        None
    }
}
