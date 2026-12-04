use super::*;
use crate::tile_util::{map_obj, new_dim};
use content::T;
use indexmap::IndexMap;
use pcore::types::{DimKind, LocId, ObjKind};

/// A map drawn in rows: `#` rock (raised, solid), `.` floor, `c` a chest, `e` an enemy, `a` the
/// zone's anchor, `~` a chasm. All the open ground is zone 0.
fn map(rows: &[&str]) -> (Dimension, IndexMap<usize, LocId>) {
    let (w, h) = (rows[0].len(), rows.len());
    let mut d = new_dim("t", "Test", DimKind::Interior, w, h, w, h, None);
    let mut anchors = IndexMap::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            let i = y * w + x;
            d.ground[i] = T::STONE;
            match c {
                '#' => {
                    d.elev[i] = 1;
                    d.solid[i] = 1;
                    d.zone[i] = -1;
                }
                '~' => {
                    d.ground[i] = T::CHASM;
                    d.solid[i] = 0;
                    d.zone[i] = 0;
                }
                _ => {
                    d.solid[i] = 0;
                    d.zone[i] = 0;
                }
            }
            match c {
                'c' => d.objects.push(map_obj(format!("c{i}"), ObjKind::Chest, x, y, "Chest")),
                'e' => d.objects.push(map_obj(format!("e{i}"), ObjKind::Enemy, x, y, "Enemy")),
                'a' => {
                    anchors.insert(i, "z".to_owned());
                }
                _ => {}
            }
        }
    }
    d.zone_loc = vec!["z".into()];
    (d, anchors)
}

const W: usize = 14;
const FIELD_WITH_SPUR: [&str; 8] = [
    "##############",
    "#......#######",
    "#......#######",
    "#.............",
    "#......#######",
    "#......#######",
    "#......#######",
    "##############",
];

#[test]
fn a_corridor_off_a_field_is_a_dead_end_and_the_field_is_not() {
    let (d, _) = map(&FIELD_WITH_SPUR);
    let found = census(&d, &|_| false);
    assert_eq!(found.len(), 1, "{found:?}");
    let e = &found[0];
    assert_eq!(e.shape, Shape::Passage);
    assert_eq!(e.tip, 3 * W + 13);
    assert!(e.len >= MIN_LEN, "{}", e.len);
    assert!(e.tiles.iter().all(|&i| i / W == 3 && i % W >= 7), "only the corridor: {:?}", e.tiles);
    assert!(!e.raised);
}

#[test]
fn what_holds_something_or_leads_on_is_no_dead_end() {
    let mut rows = FIELD_WITH_SPUR;
    rows[3] = "#............c";
    let (d, _) = map(&rows);
    assert!(census(&d, &|_| false).is_empty());
    // a gate the caller knows of at the far end leads on too
    let (d, _) = map(&FIELD_WITH_SPUR);
    assert!(census(&d, &|i| i == 3 * W + 13).is_empty());
}

#[test]
fn short_stubs_and_the_corners_of_a_field_are_no_dead_ends() {
    let (d, _) = map(&["##########", "#.......##", "#........#", "#.......##", "#.......##", "#.......##", "##########"]);
    assert!(census(&d, &|_| false).is_empty());
}

#[test]
fn an_empty_alcove_behind_a_neck_is_a_pocket() {
    let (d, _) = map(&[
        "##############",
        "#......#######",
        "#......#######",
        "#..........###",
        "#......#....##",
        "#......#....##",
        "#......#######",
        "##############",
    ]);
    let found = census(&d, &|_| false);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].shape, Shape::Pocket);
}

#[test]
fn closing_raises_the_rock_over_a_dead_end_and_moves_the_anchor_out() {
    let mut rows = FIELD_WITH_SPUR;
    rows[3] = "#..........e.a";
    let (mut d, mut anchors) = map(&rows);
    assert!(close(&mut d, &|_| false, &mut anchors, true) >= 6);
    assert!(census(&d, &|_| false).is_empty());
    for x in 8..W {
        let i = 3 * W + x;
        assert_eq!((d.solid[i], d.elev[i], d.zone[i]), (1, 1, -1), "tile {x} is rock now");
    }
    // the enemy went with it; the anchor stands on the nearest floor that stays, in the field
    assert!(d.objects.iter().all(|o| o.kind != ObjKind::Enemy));
    let a = *anchors.keys().next().unwrap();
    assert!(a % W <= 7 && d.solid[a] == 0, "anchor at {},{}", a % W, a / W);
}

#[test]
fn in_the_underworld_a_dead_end_keeps_the_height_of_the_landscape() {
    let mut rows = FIELD_WITH_SPUR;
    rows[1] = "#.a....#######";
    let (mut d, mut anchors) = map(&rows);
    d.kind = DimKind::Underworld;
    assert!(close(&mut d, &|_| false, &mut anchors, true) >= 6);
    assert!(census(&d, &|_| false).is_empty());
    for x in 8..W {
        let i = 3 * W + x;
        assert_eq!((d.solid[i], d.elev[i], d.zone[i]), (1, 0, -1), "tile {x} is closed at its own height");
        assert_ne!(d.deco[i], content::D::NONE, "tile {x} is closed under scenery");
    }
}

#[test]
fn a_dead_end_over_a_chasm_falls_into_it() {
    let (mut d, mut anchors) = map(&[
        "~~~~~~~~~~~~~~",
        "~......~~~~~~~",
        "~......~~~~~~~",
        "~.............",
        "~......~~~~~~~",
        "~......~~~~~~~",
        "~......~~~~~~~",
        "~~~~~~~~~~~~~~",
    ]);
    anchors.insert(2 * W + 2, "z".into());
    assert!(!census(&d, &|_| false).is_empty());
    close(&mut d, &|_| false, &mut anchors, true);
    assert!(census(&d, &|_| false).is_empty());
    assert!((9..W).all(|x| d.ground[3 * W + x] == T::CHASM));
}

#[test]
fn a_zone_that_is_all_dead_end_stays_for_the_logic_to_fill() {
    let (mut d, mut anchors) = map(&FIELD_WITH_SPUR);
    anchors.insert(W + 2, "z".into());
    // the corridor is a zone of its own, its anchor at the tip
    for x in 7..W {
        d.zone[3 * W + x] = 1;
    }
    d.zone_loc.push("y".into());
    anchors.insert(3 * W + 13, "y".into());
    let before = census(&d, &|_| false);
    close(&mut d, &|_| false, &mut anchors, true);
    assert_eq!(census(&d, &|_| false), before);
    assert!((7..W).all(|x| d.solid[3 * W + x] == 0));
}

#[test]
fn closing_never_splits_a_zone() {
    // a spur that, closed, would cut the bottom room off from the top through it: it is the only
    // way between them, so it is no dead end (it leads on), and closing leaves both as they were
    let (mut d, mut anchors) = map(&[
        "##############",
        "#......#######",
        "#......#######",
        "#......#######",
        "#......#######",
        "###.##########",
        "###.##########",
        "###.##########",
        "#......#######",
        "#......#######",
        "#......#######",
        "#......#######",
        "##############",
    ]);
    anchors.insert(W + 2, "z".into());
    assert!(census(&d, &|_| false).is_empty());
    let before = d.solid.clone();
    close(&mut d, &|_| false, &mut anchors, true);
    assert_eq!(d.solid, before);
}
