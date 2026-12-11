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
    assert!(e.len >= content::DEAD_ENDS.min_len, "{}", e.len);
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
fn a_wide_stub_is_a_dead_end_only_when_it_runs_longer_than_it_is_wide() {
    let stub = |len: usize| {
        let row = format!("#......{}{}", ".".repeat(len), "#".repeat(7 - len));
        let wall = "#......#######".to_owned();
        let rows = ["#".repeat(W), wall.clone(), wall.clone(), row.clone(), row, wall.clone(), wall, "#".repeat(W)];
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        census(&map(&rows).0, &|_| false)
    };
    let min = content::DEAD_ENDS.min_len as usize;
    assert!(stub(min).is_empty(), "two wide and {min} long is an alcove");
    assert_eq!(stub(min + 1).len(), 1, "two wide and {} long leads nowhere", min + 1);
}

#[test]
fn a_stub_of_a_room_is_walled_up_and_what_named_or_walked_it_moves_out() {
    let mut rows = FIELD_WITH_SPUR;
    rows[3] = "#.........e..a";
    let (mut d, mut anchors) = map(&rows);
    let closed = rooms::wall_up(&mut d, &IndexMap::<usize, String>::new(), &mut anchors);
    assert_eq!(closed, 7, "the whole corridor");
    assert!((7..W).all(|x| d.solid[3 * W + x] != 0 && d.elev[3 * W + x] == 1 && d.zone[3 * W + x] == -1), "it is wall like the wall round it");
    assert!(census(&d, &|_| false).is_empty());
    // the zone keeps its name, on the floor the corridor opened from; the creature stands on open floor
    assert_eq!(anchors.keys().copied().collect::<Vec<_>>(), vec![3 * W + 6]);
    let e = &d.objects[0];
    assert!(d.solid[e.y as usize * W + e.x as usize] == 0 && (e.x as usize) < 7, "{},{}", e.x, e.y);
}

#[test]
fn a_stub_that_holds_something_is_not_walled_up() {
    let mut rows = FIELD_WITH_SPUR;
    rows[3] = "#............c";
    let (mut d, mut anchors) = map(&rows);
    assert_eq!(rooms::wall_up(&mut d, &IndexMap::<usize, String>::new(), &mut anchors), 0);
    assert!((7..W).all(|x| d.solid[3 * W + x] == 0));
}

