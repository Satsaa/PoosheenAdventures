//! Grottos: a hole in the ground of the overworld or the underworld drops one way into a small
//! natural hollow that holds something; the only way back out is a pedestal standing free in the
//! middle of the floor, which rises one way to the hole (no door in any wall); the solver reaches
//! what it holds; with the setting at 0 there are none but the sealed ones a gated alcove sank
//! into, where its region's walls had no room for it (tests/alcoves.rs).
use canon::serde_json::{json, Value};
use pcore::types::{DimKind, ObjKind, World};

/// The holes of a world that drop into an interior: (outdoor map, hole, interior map). (A cave whose
/// region had no face for its mouth is dug as a hole too, but it is a way both down and up, not a
/// drop: tests/cave_mouths.rs.)
fn holes(w: &World) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for (di, d) in w.dims.iter().enumerate().filter(|(_, d)| d.kind != DimKind::Interior) {
        for (oi, o) in d.objects.iter().enumerate() {
            let free = o.style.as_deref().and_then(pcore::types::PlaceStyle::from_name).and_then(content::entrance).is_some_and(|e| e.free);
            let inside = o.to.as_ref().and_then(|to| w.dims.iter().position(|x| x.id == to.dim && x.kind == DimKind::Interior));
            let drop = o.edge_id.as_ref().and_then(|id| w.graph.edges.iter().find(|e| &e.id == id)).is_some_and(|e| e.one_way == Some(true));
            if let (ObjKind::Entrance, true, Some(ii), true) = (o.kind, free, inside, drop) {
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
            // the hole is a one-way drop from the region into the hollow
            let eid = hole.edge_id.as_deref().unwrap();
            let e = w.graph.edges.iter().find(|e| e.id == eid).unwrap_or_else(|| panic!("{seed}: {eid} not in the logic"));
            assert_eq!(e.one_way, Some(true), "{seed}: the drop {eid} is not one-way");
            assert_eq!(hole.style.as_deref(), Some("grotto"), "{seed}: {} is not a plain hole", inside.name);
            // the only way out is the pedestal, on a one-way edge of its own straight back up
            let ways: Vec<_> = inside.objects.iter().filter(|o| o.kind == ObjKind::Entrance).collect();
            assert_eq!(ways.len(), 1, "{seed}: {} has {} ways out", inside.name, ways.len());
            let up = ways[0];
            assert_eq!(up.style.as_deref(), Some("pedestal"), "{seed}: {} is left by a {:?}", inside.name, up.style);
            let rise = up.edge_id.as_deref().and_then(|id| w.graph.edges.iter().find(|x| x.id == id)).unwrap_or_else(|| panic!("{seed}: the pedestal of {} has no edge", inside.name));
            assert!(rise.one_way == Some(true) && rise.a == e.b && rise.b == e.a, "{seed}: the pedestal of {} does not rise to where the hole was dug", inside.name);
            let to = up.to.as_ref().unwrap_or_else(|| panic!("{seed}: the pedestal of {} leads nowhere", inside.name));
            assert_eq!(to.dim, outside.id, "{seed}: {} leads elsewhere", inside.name);
            assert!((to.x - hole.x).abs() + (to.y - hole.y).abs() <= 2.0, "{seed}: {} comes out away from its hole", inside.name);
            // and the pedestal stands free, under the shaft of light: walkable floor on all eight sides, no wall doorway anywhere
            let (px, py) = (up.x as usize, up.y as usize);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1), (0, 0)] {
                let i = (py as i64 + dy) as usize * inside.w + (px as i64 + dx) as usize;
                assert_eq!(inside.solid[i], 0, "{seed}: the pedestal of {} is not clear at {dx},{dy}", inside.name);
            }
            assert!(!inside.ground.contains(&content::T::PATH), "{seed}: {} has a doorway cut", inside.name);
            // a simple hollow: no chasm of launch flowers, no pool, no pit
            let wet = [content::T::CHASM, content::T::WATER, content::T::DEEP, content::T::LAVA];
            // (a sealed niche's water gate stands in water of its own)
            let gates: Vec<usize> = inside.objects.iter().filter(|o| o.kind == ObjKind::Gate).map(|o| o.y as usize * inside.w + o.x as usize).collect();
            let wet_at = |i: usize| wet.contains(&inside.ground[i]) && !gates.contains(&i);
            assert!(!(0..inside.ground.len()).any(wet_at), "{seed}: {} is not a plain hollow", inside.name);
            // it holds something (in the hollow, or in a sealed one's niche), and the player gets it
            let here = |l: &str| w.graph.locs.iter().any(|x| x.id == l && x.dim == inside.id);
            let checks: Vec<_> = w.graph.checks.iter().filter(|c| here(&c.loc)).collect();
            let held = !checks.is_empty() || w.graph.sources.iter().any(|s| here(&s.loc)) || w.npcs.iter().any(|n| n.stages.iter().any(|s| here(&s.loc)));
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
        let dug: Vec<_> = holes(&w).into_iter().map(|(_, _, ii)| w.dims[ii].name.clone()).filter(|n| n != content::SEALED_GROTTO).collect();
        assert!(dug.is_empty(), "grotto{i}: {dug:?}");
    }
}
