//! Chambers joined by door travel (caves and dungeons) stand on one base level: every wall of such a
//! map has one height, whatever the logical heights of its chambers or a sunk ledge chamber, so no
//! wall between two chambers is left as a sliver the tile table rejects.
use canon::serde_json::{json, Value};
use content::INTERIORS;
use pcore::types::DimKind;
use shape::tileset::check_tiles;
use std::collections::BTreeSet;

fn check(seed: &str, settings: &Value) -> usize {
    pcore::settings::use_small_defaults();
    let w = gen::index::generate_world(seed, Some(settings)).unwrap_or_else(|e| panic!("{seed}: {e}"));
    let walls: BTreeSet<u8> = INTERIORS.iter().map(|(_, d)| d.wall).collect();
    let mut maps = 0;
    // (chambers joined by door travel: the maps with room bounds)
    for d in w.dims.iter().filter(|d| d.kind == DimKind::Interior && d.rooms.is_some()) {
        maps += 1;
        let heights: BTreeSet<i8> = (0..d.ground.len()).filter(|&i| walls.contains(&d.ground[i])).map(|i| d.elev[i]).collect();
        assert!(heights.len() <= 1, "{seed}: {} has walls at heights {heights:?}", d.name);
        let thin: Vec<_> = check_tiles(d).into_iter().filter(|is| is.lacks.contains("a place of its own")).collect();
        assert!(thin.is_empty(), "{seed}: {} {:?}", d.name, thin.iter().map(|is| (&is.what, is.x, is.y)).collect::<Vec<_>>());
    }
    maps
}

#[test]
fn small_worlds_have_one_wall_height_per_chamber_map() {
    let maps: usize = (0..60).map(|i| check(&format!("walls{i}"), &json!({}))).sum();
    assert!(maps > 100, "{maps} maps");
}

#[test]
fn scale_worlds_have_one_wall_height_per_chamber_map() {
    let big = json!({ "worldW": 32, "worldH": 24, "regions": 48, "underworldSize": 150, "underworldRegions": 8, "skySize": 60, "dungeons": 10, "sealMedallions": 10, "dungeonRooms": 16, "smallKeys": 4 });
    let rooms = json!({ "dungeons": 4, "dungeonRooms": 20, "smallKeys": 4, "dungeonFloors": 3 });
    for i in 0..6 {
        check(&format!("scale{i}"), &big);
        check(&format!("scale{i}"), &rooms);
    }
}
