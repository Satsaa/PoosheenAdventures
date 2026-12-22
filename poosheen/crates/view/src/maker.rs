//! What the viewer asks of whoever makes worlds.

use crate::scene::Art;
use core_::World;
use std::sync::Arc;

/// Tells what is being done, in a few words. Answers whether to go on.
pub type Say<'a> = &'a dyn Fn(&str) -> bool;

pub trait Maker: Send + Sync {
    /// Makes the world of a seed, away from the thread that draws. `None` when told to stop.
    fn make(&self, seed: u64, say: Say) -> Option<World>;
    /// The looks of a world at a density.
    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art>;
}
