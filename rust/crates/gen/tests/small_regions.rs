//! Worlds of the features suite (small defaults) whose native regions came out too thin or too
//! cramped for what the game put in them: a start on a shore round ponds, castles whose walls cut a
//! small region into pockets, a town on a narrow strip, a high cavern lost to its backing rock.
use canon::serde_json::{json, Value};

fn check(seed: &str, settings: &Value) {
    pcore::settings::use_small_defaults();
    let w = gen::index::generate_world(seed, Some(settings)).unwrap_or_else(|e| panic!("{seed}: {e}"));
    let failed: Vec<String> = w.lints.iter().filter(|l| !l.ok && l.warn != Some(true)).map(|l| format!("{}: {}", l.id, l.detail)).collect();
    assert!(w.ok, "{seed} {settings}: {failed:?}");
}

#[test]
fn a_full_island_starts_with_room_and_walls_its_castle_where_it_fits() {
    let s = json!({ "coastFromSeed": false, "landlocked": 0 });
    for seed in ["feat6", "feat17"] {
        check(seed, &s);
    }
}

#[test]
fn an_archipelago_keeps_its_town_and_fort_on_roomy_land() {
    let s = json!({ "coastFromSeed": false, "landlocked": 0, "oceanSize": 8, "islands": 8, "islandSize": 5, "outcrops": 12 });
    for seed in ["feat9", "feat23"] {
        check(seed, &s);
    }
}

#[test]
fn a_high_cavern_keeps_its_floor_beside_rock_of_its_own_height() {
    check("feat3", &json!({ "timeFlows": false, "items": { "sundial": { "enabled": false } } }));
}

#[test]
fn a_crowded_world_finds_room_for_its_gates_and_peddler() {
    for seed in ["feat11", "feat13"] {
        check(seed, &json!({ "enemies": 4, "village": 12, "rivers": 4, "timeChests": 1, "timeNpcs": 1, "timeCreatures": 3, "timeShop": true }));
    }
}

#[test]
fn a_tiny_world_keeps_the_regions_it_asks_for() {
    // (the settings suite's tiny world: its third region is a 61-tile leaf, kept and joined by a tunnel)
    let s = json!({ "worldW": 5, "worldH": 4, "regions": 3, "rivers": 0, "underworld": false, "sky": false, "dungeons": 1, "favorQuest": false, "tradeQuest": false, "catnipQuest": false, "lullabyQuest": false, "merchant": false, "town": false });
    check("tiny", &s);
    let w = gen::index::generate_world("tiny", Some(&s)).unwrap();
    let land = w.dims[0].regions.iter().filter(|r| !["ocean", "range", "thicket", "wastes", "river"].contains(&r.biome.as_str())).count();
    assert_eq!(land, 3);
}
