//! Only real names reach the page: a place, region, room or thing is never told apart by a number
//! ("Chamber 7", "Sunbaked Reach 13"), and an ordinary dungeon room has no name of its own (only
//! its entrance hall, boss lair, treasure vault and dark passages do).
use canon::serde_json::json;
use pcore::types::{HKind, HNode, World};

/// A name told apart by a number: a word that is only digits (and not a price).
fn numbered(name: &str) -> bool {
    let words: Vec<&str> = name.split(|c: char| c.is_whitespace() || ",:()".contains(c)).filter(|w| !w.is_empty()).collect();
    words.iter().enumerate().any(|(i, w)| w.chars().all(|c| c.is_ascii_digit()) && !words.get(i + 1).is_some_and(|n| n.starts_with("rupee")))
}

/// Every name the page can show: (what, name).
fn shown(w: &World) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    fn walk(n: &HNode, out: &mut Vec<(&'static str, String)>) {
        out.push(("hierarchy node", n.name.clone()));
        n.children.iter().for_each(|c| walk(c, out));
    }
    walk(&w.tree, &mut out);
    out.extend(w.graph.locs.iter().map(|l| ("zone", l.name.clone())));
    out.extend(w.graph.checks.iter().map(|c| ("check", c.label.clone())));
    out.extend(w.graph.sources.iter().map(|s| ("source", s.label.clone())));
    for d in &w.dims {
        out.push(("map", d.name.clone()));
        out.extend(d.regions.iter().map(|r| ("region", r.name.clone())));
        out.extend(d.objects.iter().map(|o| ("object", o.label.clone())));
    }
    out.extend(w.npcs.iter().map(|n| ("npc", n.name.clone())));
    out
}

/// (dungeon rooms, named ones)
fn check(w: &World) -> (usize, usize) {
    let bad: Vec<_> = shown(w).into_iter().filter(|(_, n)| numbered(n) || n.contains("Chamber")).collect();
    assert!(bad.is_empty(), "{}: numbered names {bad:?}", w.seed);
    // ordinary dungeon rooms are not named; the named ones are few
    fn rooms<'a>(n: &'a HNode, out: &mut Vec<&'a HNode>) {
        if n.kind == HKind::Place && n.meta.place_kind.as_deref() == Some("dungeon") {
            out.extend(n.children.iter().filter(|c| c.kind == HKind::Room));
        }
        n.children.iter().for_each(|c| rooms(c, out));
    }
    let mut all = Vec::new();
    rooms(&w.tree, &mut all);
    let named: Vec<&str> = all.iter().filter(|r| !r.name.is_empty()).map(|r| r.name.as_str()).collect();
    for n in &named {
        let room = n.rsplit(": ").next().unwrap();
        assert!(["Entrance hall", "Boss lair", "Treasure vault", "Dark passage"].contains(&room), "{}: a dungeon room is named {n}", w.seed);
    }
    // the map labels a dungeon room by its own name, and an ordinary room not at all
    for d in w.dims.iter().filter(|d| d.is_dungeon_floor()) {
        for r in &d.regions {
            assert!(["", "Entrance hall", "Boss lair", "Treasure vault", "Dark passage"].contains(&r.name.as_str()), "{}: a room of {} is labelled {}", w.seed, d.name, r.name);
        }
    }
    (all.len(), named.len())
}

#[test]
fn no_numbered_names_reach_the_page() {
    let (mut rooms, mut named) = (0, 0);
    let mut add = |(a, b): (usize, usize)| {
        rooms += a;
        named += b;
    };
    for s in ["poosheen", "seed1", "seed2", "seed5"] {
        add(check(&gen::index::generate_world(s, None).unwrap()));
    }
    pcore::settings::use_small_defaults();
    for i in 0..40 {
        add(check(&gen::index::generate_world(&format!("names{i}"), Some(&json!({}))).unwrap()));
    }
    assert!(rooms > 100, "{rooms} dungeon rooms");
    // most rooms are just rooms
    assert!(named * 3 < rooms, "{named} of {rooms} dungeon rooms are named");
}

#[test]
fn numbered_is_a_word_of_digits() {
    assert!(numbered("Chamber 7") && numbered("Sunbaked Reach 13") && numbered("Moat, east bank 2"));
    assert!(!numbered("Temple of Naps 1F") && !numbered("Baddie Keep II, B1") && !numbered("Stairs (B2)"));
    assert!(!numbered("Shop shelf: Bombs (20 rupees)"));
}
