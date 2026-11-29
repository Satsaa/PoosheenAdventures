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
