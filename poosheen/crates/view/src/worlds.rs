//! Generated worlds for the viewer.

use crate::looks::Looks;
use crate::maker::{Maker, Say};
use crate::scene::Art;
use content::Content;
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
    fn make(&self, seed: u64, say: Say) -> Option<World> {
        let made = world::make(
            seed,
            self.settings,
            &self.content,
            &Neighbours::default(),
            &mut |word, _| say(word),
        )?;
        Some(made.world)
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::of(self.content.clone(), world.grown.clone(), px))
    }

    fn stage(&self, world: &Arc<World>) -> Option<Arc<dyn Stage>> {
        world::stage(world, &self.content)
    }
}
