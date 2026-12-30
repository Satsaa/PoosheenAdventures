//! What `world` asks of its neighbours and what it gets: plain types, so that `town` and `tale` need not know
//! `world`, nor each other.
//!
//! `world` calls, in this order, once per world:
//! 1. `town::build(&TownAsk) -> TownGive`, for each open ground that has settlements (the surface; islands in the
//!    sky may have some). The land, its crossings and the entrances of places exist by then; plants do not.
//! 2. `tale::tell(&TaleAsk) -> TaleGive`, when everything else is finished.
//!
//! What `tale` tells is then shown over time through [`stage::Stage`], which `view` asks.
//!
//! Both must give the same for the same ask, on any number of threads, and both may give nothing: a world
//! without them is still whole. What they give is checked by `world`'s own rules like everything else.

mod journal;
pub mod stage;
mod tale;
mod town;

pub use tale::*;
pub use town::*;
