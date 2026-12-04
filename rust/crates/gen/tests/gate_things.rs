//! A gate that is a thing standing in the way (a bush, a boulder, a guard, water, a chasm, cracked
//! rock) is never a door: between two chambers its doorways stay open, and the thing itself stands
//! in each doorway's mouth (water and a chasm lay their ground there).
use canon::serde_json::json;
use content::{gate_thing, T};
use pcore::types::{ObjKind, World};

/// (thing gates found in chamber doorways)
fn check(w: &World) -> usize {
    let seed = &w.seed;
    let mut n = 0;
    for d in w.dims.iter().filter(|d| d.is_room_floor()) {
        for o in &d.objects {
            if d.wall_door(o).is_some() {
                assert!(!o.gate.is_some_and(|g| gate_thing(g).is_some()), "{seed}: {} in {} is a door for a thing", o.label, d.name);
            }
        }
        for o in d.objects.iter().filter(|o| d.wall_door(o).is_some()) {
            let Some(edge) = o.edge_id.as_ref().and_then(|id| w.graph.edges.iter().find(|e| &e.id == id)) else { continue };
            let Some(thing) = gate_thing(edge.gate) else { continue };
            n += 1;
            let g = d.objects.iter().find(|g| g.kind == ObjKind::Gate && g.edge_id.as_ref() == Some(&edge.id) && (g.x - o.x).abs() + (g.y - o.y).abs() <= 1.0);
            let g = g.unwrap_or_else(|| panic!("{seed}: nothing stands in {} of {} ({:?})", o.label, d.name, edge.gate));
            assert_eq!(g.gate, Some(edge.gate), "{seed}: {}", d.name);
            assert_eq!(g.req.as_ref(), Some(&edge.req), "{seed}: {}", d.name);
            if let Some(ground) = thing.ground {
                let i = g.y as usize * d.w + g.x as usize;
                assert_eq!(d.ground[i], ground, "{seed}: no {} in the mouth of {} of {}", if ground == T::WATER { "water" } else { "chasm" }, o.label, d.name);
            }
        }
    }
    n
}

#[test]
fn things_in_the_way_stand_in_open_doorways() {
    let mut n = 0;
    for s in ["poosheen", "seed1", "seed2", "seed5", "seed6"] {
        n += check(&gen::index::generate_world(s, None).unwrap());
    }
    pcore::settings::use_small_defaults();
    for i in 0..30 {
        n += check(&gen::index::generate_world(&format!("things{i}"), Some(&json!({}))).unwrap());
    }
    assert!(n > 10, "only {n} things in doorways");
}
