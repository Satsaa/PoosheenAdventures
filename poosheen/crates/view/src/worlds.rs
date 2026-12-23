//! Generated worlds for the viewer.

use crate::guide::Guide;
use crate::looks::Looks;
use crate::maker::{Found, Maker, Say};
use crate::scene::Art;
use content::{Content, Recipe};
use core_::World;
use pact::stage::Stage;
use std::sync::Arc;
use world::{Neighbours, Settings};

pub struct Worlds {
    pub content: Arc<Content>,
    pub settings: Settings,
}

impl Worlds {
    pub fn new(content: Arc<Content>) -> Self {
        Self {
            content,
            settings: Settings::default(),
        }
    }
}

impl Maker for Worlds {
    fn make(&self, seed: u64, say: Say) -> Option<Found> {
        self.follow(&Recipe::of(seed), say)
    }

    fn follow(&self, recipe: &Recipe, say: Say) -> Option<Found> {
        let made = world::make(
            recipe.seed,
            self.settings.by(recipe, &self.content),
            &self.content,
            &Neighbours::default(),
            &mut |word, share| say(word, share),
        )?;
        let guide = Guide::of(&made, &self.content);
        Some(Found {
            world: made.world,
            guide,
        })
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::of(self.content.clone(), world.grown.clone(), px))
    }

    fn stage(&self, world: &Arc<World>) -> Option<Arc<dyn Stage>> {
        world::stage(world, &self.content)
    }
}
