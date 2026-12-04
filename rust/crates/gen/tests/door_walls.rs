//! A door stands in a straight (or evenly angled) run of its wall, never where the wall changes
//! direction: every doorway of a room floor, every entrance drawn into a house front or cliff face,
//! and every gate that is a door (`content::GateKindDef::door`), on every map of several worlds.

use pcore::types::{DimKind, Dir};

/// The door is `D`, `#` wall, anything else floor.
fn straight(rows: &[&str], out: Dir) -> bool {
    let (w, h) = (rows[0].len(), rows.len());
    let mut d = gen::tile_util::new_dim("t", "t", DimKind::Interior, w, h, 1, 1, None);
    let mut at = (0, 0);
    for (i, c) in rows.concat().bytes().enumerate() {
        d.solid[i] = u8::from(c == b'#');
        if c == b'D' {
            at = (i % w, i / w);
        }
    }
    d.in_straight_wall(at.0, at.1, out)
}

#[test]
fn a_door_in_a_straight_wall_holds_and_one_at_a_turn_does_not() {
    // cut into a straight wall, the floor south of it
    assert!(straight(&["#####", "##D##", ".....", "....."], Dir::N));
    // ... seen from the floor on its other side as well
    assert!(straight(&[".....", "##D##", "#####"], Dir::S));
    // standing on the floor against a straight wall
    assert!(straight(&["#####", "..D..", "....."], Dir::N));
    // across a passage whose walls run straight on past it both ways
    assert!(straight(&["#.#", "#D#", "#.#"], Dir::N));
    // in front of a niche one tile deep cut into a straight wall
    assert!(straight(&["#####", "##.##", "..D..", "....."], Dir::N));
    // where the wall turns: an inner corner beside it, or the wall ending at it
    assert!(!straight(&["#####", "##D..", "##...", "....."], Dir::N));
    assert!(!straight(&["#####", "#.D##", "#....", "#...."], Dir::N));
    assert!(!straight(&["###", "#D#", "#..", "#.."], Dir::N));
    // at the end of a passage where one of its walls turns away
    assert!(!straight(&["#.#", "#D#", "..#", "..#"], Dir::N));
}

#[test]
fn every_door_stands_in_a_straight_run_of_its_wall() {
    let mut doors = 0;
    for seed in ["seed0", "seed2", "seed7", "seed13", "seed26", "door-a", "door-b", "door-c"] {
        let w = gen::index::generate_world(seed, None).unwrap();
        assert!(w.ok, "{seed} did not generate");
        for d in &w.dims {
            for o in &d.objects {
                let Some(dir) = gen::tile_util::door_dir(d, o) else { continue };
                doors += 1;
                assert!(d.in_straight_wall(o.x as usize, o.y as usize, dir), "{seed}: {} in {} at {},{} stands where its wall turns", o.label, d.name, o.x, o.y);
            }
        }
    }
    assert!(doors > 100, "only {doors} doors looked at");
}
