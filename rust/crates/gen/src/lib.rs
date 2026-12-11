//! Port of `demo/src/gen`. See rust/PLAN.md and rust/PORTING.md.

pub mod blueprint;
pub mod cul_de_sacs;
pub mod dead_ends;
pub mod dungeon;
mod dungeon_rooms;
pub mod encode;
pub mod encode_tiles;
pub mod index;
pub mod interior_tiles;
pub mod interior_theme;
mod furnishing;
pub mod lockgraph;
pub mod landscape;
pub mod logic;
pub mod logic_loops;
pub mod move_logic;
pub mod motifs;
pub mod motif_audit;
mod motif_puzzles;
mod logic_places;
pub mod npcs;
pub mod flowers;
pub mod grottos;
pub mod places;
pub mod plan;
pub mod reach;
pub mod routes;
pub mod pre_region;
pub mod quests;
pub mod regions;
pub mod settle;
pub mod slots;
mod settle_shape;
pub mod spatial;
pub mod stack_base;
mod stack_buildings;
mod stack_openings;
pub mod tile_util;
pub mod stack_features;
mod stack_mouths;
mod stack_rivers;
mod stack_scenery;
mod stack_canopy;
mod terrain_routes;
pub mod tiles;
mod tiles_water;
pub mod validate;

pub use logic::{build_blueprint, graph_of, Blueprint};
pub use logic_loops::finish_tree;

/// Parity entry: generate the world for a case and return its canonical value (or `{error}` if
/// generation throws, as the TS dump writes it), with checkpoints traced through `pcore::trace`.
/// `small`: the case runs with the small defaults switched on (`useSmallDefaults`), which stays on
/// for the rest of the run, as in the TS. The wall-clock time is written as 0, as the TS dump does.
pub fn parity_generate(seed: &str, settings: &canon::serde_json::Value, small: bool) -> Option<canon::CV> {
    use canon::Canon;
    if small {
        pcore::settings::use_small_defaults();
    }
    Some(match index::generate_world(seed, Some(settings)) {
        Ok(mut w) => {
            w.stats.ms = 0.0;
            w.to_cv()
        }
        Err(e) => canon::CV::Obj(vec![("error".into(), canon::CV::Str(e))]),
    })
}
