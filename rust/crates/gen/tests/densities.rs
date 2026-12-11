//! A world setting is a density or a share, so the map's size alone decides how many towns,
//! castles and dungeons a world has: several on a large map, one or none on a small one. Whatever
//! the number, the world is whole and can be finished.
use pcore::items::ItemId;
use pcore::settings::{count, normalize_settings, SettingKey};
use pcore::types::{DimKind, World};
use canon::serde_json::{json, Value};

fn worlds(seeds: &[&str], settings: &Value) -> Vec<World> {
    pcore::par::map_init(seeds.len(), || (), |(), k| gen::index::generate_world(seeds[k], Some(settings)).unwrap())
}

fn regions_of(w: &World, biome: &str) -> usize {
    w.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap().regions.iter().filter(|r| r.biome == biome).count()
}

/// (every dungeon holds one medallion, and nothing else does)
fn dungeons(w: &World) -> usize {
    w.graph.checks.iter().filter(|c| c.item == ItemId::Medallion.name()).count()
}

/// the keeps of the world's castles, and the houses of its towns that can be entered
fn interiors(w: &World, part: &str) -> usize {
    w.dims.iter().filter(|d| d.kind == DimKind::Interior && d.id.rsplit('.').next().is_some_and(|last| last.starts_with(part) && last[part.len()..].chars().all(|c| c.is_ascii_digit()))).count()
}

/// how many medallions the way into the sanctum asks for
fn seal(w: &World) -> Option<u32> {
    let asks: Vec<String> = w.graph.edges.iter().map(|e| format!("{:?}", e.req)).filter(|r| r.contains("Medallion") || r.contains("medallion")).collect();
    let digits: String = asks.first()?.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[test]
fn a_map_of_four_standard_maps_has_four_towns_four_castles_and_forty_dungeons() {
    for w in worlds(&["many0", "many1"], &json!({ "tileWidth": 352, "tileHeight": 264 })) {
        assert!(w.ok, "{:?}", w.lints.iter().filter(|l| !l.ok).map(|l| &l.detail).collect::<Vec<_>>());
        assert_eq!((regions_of(&w, "town"), regions_of(&w, "castle"), dungeons(&w)), (4, 4, 40));
        // a keep in every castle (the sanctum is the keep of the one it stands in), and people at
        // home in the towns
        assert!((3..=4).contains(&interiors(&w, "keep")), "{} keeps", interiors(&w, "keep"));
        assert!(interiors(&w, "home") >= 4, "{} homes", interiors(&w, "home"));
        // the seal asks for every medallion there is, and they can all be had
        assert_eq!(seal(&w), Some(40));
    }
}

#[test]
fn a_world_without_towns_castles_or_dungeons_is_whole() {
    for (settings, held) in [
        (json!({ "townDensity": 0, "castleDensity": 0 }), (0, 0, 10)),
        (json!({ "townDensity": 0 }), (0, 1, 10)),
        (json!({ "castleDensity": 0 }), (1, 0, 10)),
        (json!({ "dungeonDensity": 0 }), (1, 1, 0)),
    ] {
        for w in worlds(&["none0", "none1"], &settings) {
            assert!(w.ok, "{settings}");
            assert_eq!((regions_of(&w, "town"), regions_of(&w, "castle"), dungeons(&w)), held, "{settings}");
            assert!(interiors(&w, "keep") <= held.1 && (held.0 > 0 || interiors(&w, "home") == 0), "{settings}");
            assert_eq!(seal(&w), (held.2 > 0).then_some(held.2 as u32), "{settings}");
        }
    }
}

/// On a map smaller than the standard one a town is a chance: the seed's draw decides, and the
/// world is as the settings say it is to be.
#[test]
fn a_small_map_has_a_town_and_a_castle_only_now_and_then() {
    let settings = json!({ "tileWidth": 104, "tileHeight": 80 });
    let s = normalize_settings(Some(&settings));
    let seeds: Vec<String> = (0..16).map(|k| format!("small{k}")).collect();
    let seeds: Vec<&str> = seeds.iter().map(String::as_str).collect();
    let (mut towns, mut castles) = (0, 0);
    for (w, seed) in worlds(&seeds, &settings).iter().zip(&seeds) {
        assert!(w.ok, "{seed}");
        let world_seed = pcore::rng::hash_str(seed);
        let asked = (count(&s, SettingKey::TownDensity, world_seed) as usize, count(&s, SettingKey::CastleDensity, world_seed) as usize, count(&s, SettingKey::DungeonDensity, world_seed) as usize);
        assert!(asked.0 <= 1 && asked.1 <= 1 && (3..=4).contains(&asked.2), "{seed}: {asked:?}");
        // (a town or a castle needs a region that can hold it: never more than asked for)
        assert!(regions_of(w, "town") <= asked.0 && regions_of(w, "castle") <= asked.1, "{seed}");
        assert_eq!(dungeons(w), asked.2, "{seed}");
        towns += regions_of(w, "town");
        castles += regions_of(w, "castle");
    }
    assert!((1..16).contains(&towns) && castles < 16, "{towns} towns and {castles} castles in 16 small worlds");
}

#[test]
fn the_seal_asks_for_its_share_of_the_medallions() {
    for (share, asked) in [(0.5, Some(5)), (0.25, Some(3)), (0.0, None)] {
        let w = &worlds(&["seal"], &json!({ "sealShare": share }))[0];
        assert!(w.ok);
        assert_eq!((dungeons(w), seal(w)), (10, asked), "a share of {share}");
    }
    // on a larger map the same share is of more medallions
    let w = &worlds(&["seal"], &json!({ "sealShare": 0.5, "tileWidth": 264, "tileHeight": 176 }))[0];
    assert_eq!((dungeons(w), seal(w)), (20, Some(10)));
}
