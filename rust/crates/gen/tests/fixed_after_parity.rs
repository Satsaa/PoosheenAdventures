//! Bugs the port found in the generator, fixed after parity (rust/PORTING.md, "Fixed after parity").

use canon::serde_json::json;
use std::collections::HashSet;

/// Every zone an edge or a check names is a zone of the world's graph, the caves a shortcut
/// tunnel digs under a border among them.
#[test]
fn tunnel_rooms_are_graph_zones() {
    let mut tunnels = 0;
    for k in 0..12 {
        let seed = format!("tunnel-{k}");
        let w = gen::index::generate_world(&seed, Some(&json!({ "tunnels": 1.0, "shortcuts": 1.0 }))).unwrap();
        let locs: HashSet<&str> = w.graph.locs.iter().map(|l| l.id.as_str()).collect();
        for e in &w.graph.edges {
            assert!(locs.contains(e.a.as_str()) && locs.contains(e.b.as_str()), "{seed}: edge {} {} -> {} leads outside the graph", e.id, e.a, e.b);
        }
        for c in &w.graph.checks {
            assert!(locs.contains(c.loc.as_str()), "{seed}: check {} at {} outside the graph", c.id, c.loc);
        }
        tunnels += w.graph.locs.iter().filter(|l| l.name.contains("Tunnel") || l.id.contains(".r")).count();
    }
    assert!(tunnels > 0, "no seed dug a tunnel");
}

/// Every region a tile belongs to is listed in its map's regions, with its name and a spot on the
/// map (there are no holes, even where a region had no walkable tile to anchor its zone).
#[test]
fn every_region_is_listed() {
    for k in 0..6 {
        let seed = format!("regions-{k}");
        let w = gen::index::generate_world(&seed, Some(&json!({ "maxAttempts": 1, "underworld": true, "sky": true }))).unwrap();
        for d in &w.dims {
            for (i, &r) in d.region.iter().enumerate() {
                if r < 0 {
                    continue;
                }
                let info = d.regions.get(r as usize).unwrap_or_else(|| panic!("{seed}: {} tile {i} is in region {r}, not listed", d.name));
                assert!(!info.id.is_empty(), "{seed}: {} region {r} is a hole", d.name);
                assert!(info.x >= 0.0 && info.y >= 0.0 && (info.x as usize) < d.w && (info.y as usize) < d.h, "{seed}: {} region {r} is off the map", d.name);
            }
        }
    }
}

/// A region with no walkable tile left is still listed (`place_features` used to skip it).
#[test]
fn set_region_lists_regions_in_order() {
    let mut d = gen::tile_util::new_dim("t", "t", pcore::types::DimKind::Overworld, 2, 2, 2, 2, None);
    let info = |id: &str| pcore::types::RegionInfo { id: id.into(), name: id.into(), biome: "plains".into(), elev: 0.0, x: 0.0, y: 0.0, color: String::new() };
    gen::tile_util::set_region(&mut d, 0, info("a"));
    gen::tile_util::set_region(&mut d, 1, info("b"));
    gen::tile_util::set_region(&mut d, 0, info("c"));
    assert_eq!(d.regions.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["c", "b"]);
    assert!(std::panic::catch_unwind(move || gen::tile_util::set_region(&mut d, 3, info("d"))).is_err(), "a hole was made");
}
