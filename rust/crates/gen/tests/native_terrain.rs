//! The overworld is the native terrain, kept as made: exact size, levels, water and regions
//! come from `pterrain`, and the world is still fully playable through stairs and gates.
use canon::serde_json::json;
use gen::landscape::native::{water, Native};
use pcore::rng::hash_str;
use pcore::settings::normalize_settings;
use pcore::types::{DimKind, World};

fn world(seed: &str, w: u32, h: u32) -> World {
    let v = json!({ "tileWidth": w, "tileHeight": h });
    gen::index::generate_world(seed, Some(&v)).expect("a world")
}

fn check(seed: &str, w: u32, h: u32) {
    let world = world(seed, w, h);
    let s = normalize_settings(Some(&json!({ "tileWidth": w, "tileHeight": h })));
    let native = Native::generate(hash_str(seed), &s);
    let o = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
    assert_eq!((o.w, o.h), (w as usize, h as usize), "{seed}: exact tile size");
    assert!(o.terrain_tiles.is_some(), "{seed}: baked terrain recipe");
    let (elev, wall) = (native.elev(), native.wall());
    let (mut level, mut wet, mut dry, mut land) = (0, 0, 0, 0);
    // (a water gate is a swim crossing placed on purpose: its tile is the gate's)
    let gates: std::collections::HashSet<usize> = o.gate_tiles.iter().flatten().copied().chain(o.objects.iter().filter(|g| g.gate == Some(pcore::types::GateKind::Water)).map(|g| g.y as usize * o.w + g.x as usize)).collect();
    let liquid = |i: usize| content::tiles::tile(o.ground[i]).liquid;
    for i in 0..o.w * o.h {
        let k = native.geo.water[i];
        if k == water::DRY && !wall[i] {
            land += 1;
            // (built walls stand on the terrain a storey up: only walkable ground is compared)
            level += usize::from(o.solid[i] == 0 && o.elev[i] != elev[i]);
            dry += usize::from(liquid(i) && !gates.contains(&i));
        } else if k != water::DRY {
            wet += usize::from(!liquid(i) && o.solid[i] == 0 && o.zone[i] < 0);
        }
    }
    // every native region lies within one game region (small ones are folded into a neighbour)
    let mut owner = std::collections::HashMap::new();
    let mut split = 0;
    for i in 0..o.w * o.h {
        if native.geo.water[i] == water::DRY && o.region[i] >= 0 {
            split += usize::from(*owner.entry(native.geo.region[i]).or_insert(o.region[i]) != o.region[i]);
        }
    }
    assert_eq!(split, 0, "{seed} {w}x{h}: region boundaries are the geography's");
    println!("{seed} {w}x{h}: land={land} level-changed={level} land-flooded={dry} water-dried={wet} ok={} solved={}", world.ok, world.solution.ok);
    assert_eq!(level, 0, "{seed} {w}x{h}: no flattening of level ground");
    assert_eq!((dry, wet), (0, 0), "{seed} {w}x{h}: coast, rivers and ponds as the geography has them");
    assert!(world.ok && world.solution.ok, "{seed} {w}x{h}: playable");
    // every step between walkable ground is joined by stairs, in every stacked world
    for d in &world.dims {
        let issues = shape::tileset::check_tiles(d);
        assert!(issues.is_empty(), "{seed} {w}x{h} {}: {:?}", d.id, shape::tileset::summarise_issues(&issues, 4));
    }
}

#[test]
fn default_seed_at_playground_sizes() {
    for (w, h) in [(176, 132), (104, 80), (224, 168)] {
        check("poosheen", w, h);
    }
}

#[test]
fn playground_seed_at_playground_sizes() {
    for (w, h) in [(176, 132), (104, 80), (224, 168)] {
        check("1pk9tes", w, h);
    }
}

#[test]
fn default_settings_are_the_playground_default_map() {
    let s = normalize_settings(None);
    assert_eq!(s.tile_dimensions(), (176, 132));
    assert_eq!((s.world_w, s.world_h), (15, 14));
}
