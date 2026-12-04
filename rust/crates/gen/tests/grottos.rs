//! Grottos: a hole in the ground of the overworld or the underworld drops into a one-room cave
//! that holds something, joined both ways to the region it is dug in, with the way back out at
//! the hole; the solver reaches what it holds; with the setting at 0 there are none.
use canon::serde_json::{json, Value};
use pcore::types::{DimKind, ObjKind, World};

/// The holes of a world that drop into an interior: (outdoor map, hole, interior map).
fn holes(w: &World) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for (di, d) in w.dims.iter().enumerate().filter(|(_, d)| d.kind != DimKind::Interior) {
        for (oi, o) in d.objects.iter().enumerate() {
            let free = o.style.as_deref().and_then(pcore::types::PlaceStyle::from_name).and_then(content::entrance).is_some_and(|e| e.free);
            let inside = o.to.as_ref().and_then(|to| w.dims.iter().position(|x| x.id == to.dim && x.kind == DimKind::Interior));
            if let (ObjKind::Entrance, true, Some(ii)) = (o.kind, free, inside) {
                out.push((di, oi, ii));
            }
        }
    }
    out
}

fn world(seed: &str, settings: &Value) -> World {
    pcore::settings::use_small_defaults();
    gen::index::generate_world(seed, Some(settings)).unwrap_or_else(|e| panic!("{seed}: {e}"))
}

#[test]
fn every_grotto_holds_something_and_leads_back_out() {
    let mut dug = 0;
    for i in 0..12 {
        let seed = format!("grotto{i}");
        let w = world(&seed, &json!({ "grottos": 1.0 }));
        assert!(w.ok, "{seed}");
        for (di, oi, ii) in holes(&w) {
            dug += 1;
            let (outside, hole, inside) = (&w.dims[di], &w.dims[di].objects[oi], &w.dims[ii]);
            assert!(matches!(outside.kind, DimKind::Overworld | DimKind::Underworld), "{seed}: a hole on {:?}", outside.kind);
            // the edge is the region's own, two-way
            let eid = hole.edge_id.as_deref().unwrap();
            let e = w.graph.edges.iter().find(|e| e.id == eid).unwrap_or_else(|| panic!("{seed}: {eid} not in the logic"));
            assert_ne!(e.one_way, Some(true), "{seed}: {eid}");
            // the way back out comes up at the hole
            let back = inside.objects.iter().find(|o| o.edge_id.as_deref() == Some(eid) && o.kind == ObjKind::Entrance);
            let to = back.and_then(|o| o.to.as_ref()).unwrap_or_else(|| panic!("{seed}: no way out of {}", inside.name));
            assert_eq!(to.dim, outside.id, "{seed}: {} leads elsewhere", inside.name);
            assert!((to.x - hole.x).abs() + (to.y - hole.y).abs() <= 2.0, "{seed}: {} comes out away from its hole", inside.name);
            // it holds something, and the player gets it
            let room = &e.b;
            let checks: Vec<_> = w.graph.checks.iter().filter(|c| &c.loc == room).collect();
            let held = !checks.is_empty() || w.graph.sources.iter().any(|s| &s.loc == room) || w.npcs.iter().any(|n| n.stages.iter().any(|s| &s.loc == room));
            assert!(held, "{seed}: {} holds nothing", inside.name);
            for c in checks {
                assert!(w.solution.check_sphere.get(&c.id).is_some(), "{seed}: {} out of reach", c.label);
            }
        }
    }
    assert!(dug >= 12, "only {dug} grottos in 12 worlds");
}

#[test]
fn no_grottos_when_the_setting_is_off() {
    for i in 0..6 {
        let w = world(&format!("grotto{i}"), &json!({ "grottos": 0.0 }));
        assert!(holes(&w).is_empty(), "grotto{i}");
    }
}
