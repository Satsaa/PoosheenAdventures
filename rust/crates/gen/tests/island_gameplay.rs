//! Islands at sea on a compact map. Stairs and beanstalks used to climb out of a cave or a sky
//! under an island onto whatever lay above, the mainland included, so islands could be walked
//! to without a boat or a ferry (`feat0` and `feat7`, full island). And a sea that can be sailed
//! could roll mostly bare reefs, leaving an archipelago one place to land on (`feat1`).
use canon::serde_json::{json, Value};
use pcore::solver::{solve, SolveOpts};
use pcore::types::World;
use std::collections::HashSet;

const FULL_ISLAND: fn() -> Value = || json!({ "coastFromSeed": false, "landlocked": 0 });
const ARCHIPELAGO: fn() -> Value = || json!({ "coastFromSeed": false, "landlocked": 0, "oceanSize": 8, "islands": 8, "islandSize": 5, "outcrops": 12 });

fn compact(seed: &str, settings: &Value) -> World {
    pcore::settings::use_small_defaults();
    gen::index::generate_world(seed, Some(settings)).unwrap()
}

/// The islands that can be reached with neither the boat nor the rupees for a ferry.
fn walkable_islands(w: &World) -> Vec<String> {
    let isles: Vec<String> = w.tree.children[0].children.iter().filter(|c| c.meta.island == Some(true)).map(|c| c.id.clone()).collect();
    let without: HashSet<String> = ["boat", "rupees"].iter().map(|s| s.to_string()).collect();
    let dry = solve(&w.graph, &w.items, &SolveOpts { without: Some(&without), ..Default::default() });
    isles.into_iter().filter(|c| dry.loc_sphere.has(c.as_str())).collect()
}

#[test]
fn islands_are_reached_only_over_the_sea() {
    let mut islands = 0;
    for (name, settings) in [("full island", FULL_ISLAND()), ("archipelago", ARCHIPELAGO())] {
        for k in 0..8 {
            let w = compact(&format!("feat{k}"), &settings);
            islands += w.tree.children[0].children.iter().filter(|c| c.meta.island == Some(true)).count();
            let walk = walkable_islands(&w);
            assert!(walk.is_empty(), "{name} feat{k}: {walk:?} can be walked to");
        }
    }
    assert!(islands >= 16, "only {islands} islands in sixteen worlds");
}

#[test]
fn a_sailable_archipelago_has_places_to_land() {
    for k in 0..8 {
        let w = compact(&format!("feat{k}"), &ARCHIPELAGO());
        let landings = w.graph.locs.iter().filter(|l| l.id.contains(".outcrop")).count();
        assert!(landings >= 3, "archipelago feat{k}: {landings} sandbars or cays");
    }
}
