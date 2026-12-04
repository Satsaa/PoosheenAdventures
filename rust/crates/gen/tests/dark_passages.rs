//! A dark passage is a stretch of passage, not a door: a chamber of a dungeon, a tunnel or a cave
//! that is pitch black until its light is owned (`Dimension::dark`). Nothing in the world is a
//! door, frame or lock for it, the logic only lets the player into it once the light is owned,
//! and the page's state hides everything in it until then.
use canon::serde_json::{json, Value};
use content::is_passage;
use pcore::req::eval_req;
use content::{biome, BiomeId};
use pcore::types::{DimKind, World};
use std::collections::{BTreeMap, BTreeSet};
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
        // its darkness gives it no name: the map labels it as any room (a treasure vault, or nothing)
        assert!(["", "Treasure vault"].contains(&d.regions[*room].name.as_str()), "{seed}: dark room {room} of {} is labelled {}", d.name, d.regions[*room].name);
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

/// Every dungeon of `w`: (its biome's gloom, its room ids, its dark room ids).
fn dungeons(w: &World) -> Vec<(f64, Vec<String>, BTreeSet<String>)> {
    let regions: Vec<(&str, &str)> = w.dims.iter().filter(|d| d.kind != DimKind::Interior).flat_map(|d| d.regions.iter().map(|r| (r.id.as_str(), r.biome.as_str()))).collect();
    let mut out: BTreeMap<String, (f64, Vec<String>, BTreeSet<String>)> = BTreeMap::new();
    for d in w.dims.iter().filter(|d| d.is_dungeon_floor()) {
        let group = d.group.clone().unwrap_or_else(|| d.id.clone());
        // (a dungeon is `<region id>.<scope>`: its theme is its region's biome)
        let (_, b) = regions.iter().filter(|(id, _)| group.starts_with(&format!("{id}."))).max_by_key(|(id, _)| id.len()).unwrap_or_else(|| panic!("{}: no region for {group}", w.seed));
        let gloom = biome(BiomeId::from_name(b).unwrap()).unwrap().gloom;
        let e = out.entry(group).or_insert_with(|| (gloom, vec![], BTreeSet::new()));
        e.1.extend(d.regions.iter().map(|r| r.id.clone()));
        e.2.extend(d.dark.iter().flatten().map(|dr| d.regions[dr.room].id.clone()));
    }
    out.into_values().collect()
}

/// The groups the dark rooms of a dungeon fall into, joined by the ways (doors, stairs) between them.
fn groups(w: &World, dark: &BTreeSet<String>) -> Vec<usize> {
    let mut left = dark.clone();
    let mut sizes = Vec::new();
    while let Some(first) = left.pop_first() {
        let (mut stack, mut n) = (vec![first], 1);
        while let Some(r) = stack.pop() {
            for e in w.graph.edges.iter().filter(|e| e.a == r || e.b == r) {
                let o = if e.a == r { &e.b } else { &e.a };
                if left.remove(o) {
                    stack.push(o.clone());
                    n += 1;
                }
            }
        }
        sizes.push(n);
    }
    sizes
}

/// Darkness is a dungeon's theme first: a dungeon is dark or not as its biome is gloomy (never in a
/// bright one, most often and most of it in a deep, gloomy one), and in a dark dungeon the dark rooms
/// are one wing: they form ONE group joined by the ways between dark rooms, never scattered singles.
#[test]
fn dark_rooms_are_one_wing_of_a_gloomy_dungeon() {
    pcore::settings::use_small_defaults();
    // (by gloom: dungeons, dark dungeons, rooms, dark rooms)
    let mut by: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    let (mut wings, mut wide) = (0, 0);
    for i in 0..40 {
        let w = world(&format!("gloom{i}"), Some(&json!({ "darkPassages": 0.4, "dungeons": 4 })));
        for (gloom, rooms, dark) in dungeons(&w) {
            let band = if gloom == 0.0 { "bright" } else if gloom < 1.5 { "dim" } else { "gloomy" };
            let t = by.entry(band).or_default();
            t[0] += 1;
            t[1] += usize::from(!dark.is_empty());
            t[2] += rooms.len();
            t[3] += dark.len();
            if dark.is_empty() {
                continue;
            }
            let g = groups(&w, &dark);
            assert!(gloom > 0.0, "{}: a dungeon of a bright biome has dark rooms {dark:?}", w.seed);
            assert_eq!(g.len(), 1, "{}: the dark rooms of a dungeon fall apart into groups {g:?}: {dark:?}", w.seed);
            wings += 1;
            wide += usize::from(g[0] >= 2);
        }
    }
    println!("{by:?}; {wide} of {wings} wings are two rooms or more");
    let share = |b: &str| by.get(b).map_or(0.0, |t| t[3] as f64 / t[2].max(1) as f64);
    let dark_dungeons = |b: &str| by.get(b).map_or(0.0, |t| t[1] as f64 / t[0].max(1) as f64);
    assert!(by.get("dim").is_some_and(|t| t[0] >= 10) && by.get("gloomy").is_some_and(|t| t[0] >= 5), "too few dungeons to tell: {by:?}");
    assert!(dark_dungeons("gloomy") > dark_dungeons("dim") && share("gloomy") > share("dim") && share("dim") > 0.0, "darkness does not follow the theme: {by:?}");
    assert!(wings >= 10 && wide * 2 > wings, "dark rooms come as singles: {wide} of {wings} wings are two rooms or more");
}
