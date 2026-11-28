//! Port of `demo/src/gen`. See rust/PLAN.md and rust/PORTING.md.

pub mod blueprint;
pub mod dungeon;
pub mod encode;
pub mod index;
pub mod lockgraph;
pub mod logic;
pub mod logic_loops;
mod logic_places;
pub mod npcs;
pub mod places;
pub mod plan;
pub mod regions;
pub mod spatial;
pub mod validate;

pub use logic::{build_blueprint, graph_of, Blueprint};
pub use logic_loops::finish_tree;

/// Parity entry: generate the world for a case and return its canonical value (or `{error}` if
/// generation throws, as the TS dump writes it), with checkpoints traced through `pcore::trace`.
/// `small`: the case runs with the small defaults switched on (`useSmallDefaults`), which stays on
/// for the rest of the run, as in the TS. `None` until the generator is ported: for now it runs
/// the attempts up to the first blueprint (the tile pass, which decides whether an attempt is
/// kept, is not ported yet), tracing `attempt` and `blueprint` as the TS does.
pub fn parity_generate(seed: &str, settings: &canon::serde_json::Value, small: bool) -> Option<canon::CV> {
    if small {
        pcore::settings::use_small_defaults();
    }
    let s = pcore::settings::normalize_settings(Some(settings));
    // PARITY_ALL_ATTEMPTS=1: every attempt's blueprint, as if the tile pass rejected them all (the
    // TS stops at the first world it keeps, so the extra ones are simply not compared)
    let all = std::env::var("PARITY_ALL_ATTEMPTS").is_ok_and(|v| v == "1");
    let mut n = 0.0;
    while n < s.max_attempts {
        if index::attempt_blueprint(seed, &s, n).is_ok() && !all {
            break;
        }
        n += 1.0;
    }
    None
}
