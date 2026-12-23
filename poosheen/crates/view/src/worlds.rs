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

    fn recipe(&self, recipe: &Recipe) -> Option<String> {
        let settings = self.settings.by(recipe, &self.content);
        Some(format!("{} {settings:?}", recipe.seed))
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::of(self.content.clone(), world.grown.clone(), px))
    }

    fn stage(&self, world: &Arc<World>) -> Option<Arc<dyn Stage>> {
        world::stage(world, &self.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept;
    use std::collections::BTreeSet;

    /// Or one would be shown a world of an earlier day that was made another way.
    #[test]
    fn worlds_made_another_way_are_kept_apart() {
        let content = Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));
        let maker = Worlds::new(content.clone());
        let name = |text: &str| {
            let recipe = Recipe::read(text).expect("a recipe");
            kept::world(&maker.recipe(&recipe).expect("a name"))
        };
        let mut all = vec![name("3"), name("4")];
        for (_, id, d) in content.dials.iter() {
            assert_eq!(name(&format!("3 {id}={}", d.choices[d.middle()])), all[0]);
            let others = d
                .choices
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != d.middle());
            all.extend(others.map(|(_, c)| name(&format!("3 {id}={c}"))));
        }
        assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    }
}
