//! A dark passage is a stretch of passage, not a door: a chamber of a dungeon, a tunnel or a cave
//! that is pitch black until its light is owned (`Dimension::dark`). Nothing in the world is a
//! door, frame or lock for it, the logic only lets the player into it once the light is owned,
//! and the page's state hides everything in it until then.
use canon::serde_json::{json, Value};
use content::is_passage;
use pcore::req::eval_req;
use pcore::types::World;
use pcore::view::state_at;

fn world(seed: &str, settings: Option<&Value>) -> World {
    gen::index::generate_world(seed, settings).unwrap_or_else(|e| panic!("{seed}: {e}"))
}

/// Every dark chamber of `w`: (dimension index, room, its zone).
fn dark_rooms(w: &World) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for (di, d) in w.dims.iter().enumerate() {
        for dr in d.dark.iter().flatten() {
            out.push((di, dr.room, d.regions[dr.room].id.clone()));
        }
    }
    out
}

fn check(w: &World) -> usize {
    let seed = &w.seed;
    // no door, frame or lock stands for a passage gate anywhere
    for d in &w.dims {
        for o in &d.objects {
            assert!(!o.gate.is_some_and(is_passage), "{seed}: {} in {} is a door for a dark passage", o.label, d.name);
        }
    }
    let rooms = dark_rooms(w);
    for (di, room, loc) in &rooms {
        let d = &w.dims[*di];
        let lit_by = &d.dark.as_ref().unwrap().iter().find(|x| x.room == *room).unwrap().lit_by;
        // the chamber is real ground of its map
        assert!(d.region.iter().any(|&r| r as usize == *room), "{seed}: dark room {room} of {} has no tiles", d.name);
        // it is no named place: the map gives it no label
        assert!(d.regions[*room].name.is_empty(), "{seed}: dark room {room} of {} is labelled {}", d.name, d.regions[*room].name);
        // it is never reached before its light is owned ...
        let Some(&k) = w.solution.loc_sphere.get(loc) else { continue };
        let st = state_at(w, k as f64, 10.0);
        let caps = pcore::req::Caps { inv: st.inv.entries().into_iter().map(|(k, v)| (k.clone(), *v)).collect(), renewable: st.renewable.clone(), any_time: Some(true) };
        assert!(eval_req(lit_by, &caps, &w.items), "{seed}: {loc} is reached in sphere {k} before its light");
        assert!(!st.unlit.contains(&(d.id.clone(), *room)), "{seed}: {loc} is reached in sphere {k} unlit");
        // ... and before then nothing in it is shown
        if k > 0 {
            let before = state_at(w, k as f64 - 1.0, 10.0);
            if before.unlit.contains(&(d.id.clone(), *room)) {
                for o in d.objects.iter().filter(|o| d.dark_xy(o.x, o.y).is_some_and(|x| x.room == *room)) {
                    assert!(before.hidden.contains(&o.id), "{seed}: {} shows in the dark of {loc}", o.label);
                }
            }
        }
    }
    // every edge a passage gate stands on leads into or out of a dark chamber
    for e in w.graph.edges.iter().filter(|e| is_passage(e.gate)) {
        assert!(rooms.iter().any(|(_, _, l)| *l == e.a || *l == e.b), "{seed}: passage gate {} -> {} leads into no dark chamber", e.a, e.b);
    }
    rooms.len()
}

#[test]
fn dark_passages_are_chambers_not_doors() {
    let mut n = 0;
    for s in ["poosheen", "seed2", "seed5", "seed6"] {
        n += check(&world(s, None));
    }
    pcore::settings::use_small_defaults();
    for i in 0..30 {
        n += check(&world(&format!("dark{i}"), Some(&json!({ "darkPassages": 0.6 }))));
    }
    assert!(n > 20, "only {n} dark chambers");
}
