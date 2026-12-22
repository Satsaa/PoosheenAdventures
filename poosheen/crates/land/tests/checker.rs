//! The checker against small areas drawn by hand, good and bad ones.

use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tri, area::RegionInfo};
use pa_land::{Rule, check};
use tiles::sketch::{cell, fill, octagon, raise};

const LAND: Cell = cell(Form::Floor, 0, 0);
const WATER: Cell = cell(Form::Liquid { depth: 1 }, 0, 0);

fn plain(w: i32, h: i32) -> Area {
    let mut a = Area::new("Test", AreaKind::Surface, w, h);
    a.tiles.fill(core_::Tile::all(LAND));
    a
}

fn rules(a: &Area) -> Vec<Rule> {
    let mut r: Vec<Rule> = check(a).into_iter().map(|b| b.rule).collect();
    r.dedup();
    r
}

fn good(a: &Area) {
    let found = check(a);
    assert!(
        found.is_empty(),
        "{}",
        found.iter().map(|b| format!("{b}\n")).collect::<String>()
    );
}

fn bad(a: &Area, rule: Rule) {
    let found = rules(a);
    assert!(found.contains(&rule), "{rule:?} not in {found:?}");
}

fn hill() -> Area {
    let mut a = plain(30, 30);
    raise(&mut a, &octagon(5, 5, 18, 18, 5), 0, 0, 0);
    a
}

/// A river three wide from a lake on a hill over its south wall into a lake.
fn river() -> Area {
    let mut a = plain(34, 40);
    raise(
        &mut a,
        &[(-20, -20), (60, -20), (60, 20), (-20, 20)],
        0,
        0,
        0,
    );
    fill(
        &mut a,
        &octagon(9, 3, 9, 8, 2),
        cell(Form::Liquid { depth: 1 }, 1, 0),
    );
    fill(&mut a, &octagon(9, 28, 9, 8, 2), WATER);
    a.flow = vec![None; a.tiles.len()];
    for y in 11..28 {
        for x in 12..15 {
            pour(&mut a, Point::new(x, y), Dir8::S);
        }
    }
    // Rounded where it leaves the lake and comes in to the other.
    let up = cell(Form::Liquid { depth: 1 }, 1, 0);
    fill(&mut a, &[(11, 11), (12, 11), (12, 12)], up);
    fill(&mut a, &[(15, 11), (16, 11), (15, 12)], up);
    fill(&mut a, &[(11, 28), (12, 27), (12, 28)], WATER);
    fill(&mut a, &[(15, 27), (16, 28), (15, 28)], WATER);
    a
}

fn pour(a: &mut Area, p: Point, flow: Dir8) {
    let i = a.index(p);
    a.flow[i] = Some(flow);
    for c in &mut a.tiles[i].cells {
        c.form = match c.form {
            Form::Wall { row, .. } | Form::Fall { row, .. } => Form::Fall { flow, row },
            _ => Form::Liquid { depth: 1 },
        };
    }
}

fn dry(a: &mut Area, p: Point) {
    let i = a.index(p);
    a.flow[i] = None;
    for c in &mut a.tiles[i].cells {
        c.form = match c.form {
            Form::Fall { row, .. } => Form::Wall { face: Dir8::S, row },
            _ => Form::Floor,
        };
    }
}

fn info(name: &str, biome: u16, parent: Option<u16>) -> RegionInfo {
    RegionInfo {
        name: name.into(),
        biome,
        parent,
        label: Point::new(3, 3),
    }
}

/// Two regions side by side, the left one with two parts above each other.
fn owned() -> Area {
    let mut a = plain(24, 24);
    a.regions = vec![
        info("Glade", 0, Some(3)),
        info("Dell", 0, Some(3)),
        info("Moor", 1, Some(4)),
        info("Green Wood", 0, None),
        info("Bare Hills", 1, None),
    ];
    a.owner = (0..24 * 24)
        .map(|i| {
            [if i % 24 >= 12 {
                2
            } else {
                u16::from(i / 24 >= 12)
            }; 4]
        })
        .collect();
    a
}

#[test]
fn good_walls() {
    good(&plain(20, 20));
    good(&hill());
    // Touching double walls, a hollow, and a hill with a bay.
    let mut a = hill();
    raise(&mut a, &octagon(6, 6, 16, 15, 4), 1, 0, 0);
    good(&a);
    let mut a = plain(30, 30);
    let mut pit = octagon(6, 6, 16, 16, 5);
    pit.reverse();
    raise(&mut a, &pit, -1, 0, 0);
    good(&a);
    let mut a = plain(40, 40);
    raise(
        &mut a,
        &[
            (6, 4),
            (30, 4),
            (34, 8),
            (34, 26),
            (30, 30),
            (25, 30),
            (21, 26),
            (21, 20),
            (18, 17),
            (16, 17),
            (12, 21),
            (6, 21),
            (3, 18),
            (3, 7),
        ],
        0,
        0,
        0,
    );
    good(&a);
}

#[test]
fn square_corners_turn_too_much() {
    let mut a = plain(30, 30);
    raise(&mut a, &octagon(5, 5, 18, 18, 0), 0, 0, 0);
    bad(&a, Rule::Turn);
    let mut a = plain(30, 30);
    fill(&mut a, &octagon(5, 5, 12, 12, 0), WATER);
    bad(&a, Rule::Turn);
}

#[test]
fn a_wall_must_be_whole() {
    // A gap to walk through.
    let mut a = hill();
    for y in 21..23 {
        a.tiles[(y * 30 + 14) as usize] = core_::Tile::all(LAND);
    }
    bad(&a, Rule::Wall);
    // One tile deep where two are due.
    let mut a = hill();
    for x in 10..18 {
        a.tiles[21 * 30 + x] = core_::Tile::all(cell(Form::Floor, 1, 0));
    }
    bad(&a, Rule::Wall);
    // Two deep in the north.
    let mut a = hill();
    for x in 10..18 {
        a.tiles[6 * 30 + x] = a.tiles[5 * 30 + x];
    }
    bad(&a, Rule::Wall);
    // A mitre that does not lead from corner to corner.
    let mut a = hill();
    let face = Form::Wall {
        face: Dir8::S,
        row: 0,
    };
    a.tiles[22 * 30 + 9] = core_::Tile::all(cell(face, 0, 0));
    let found = rules(&a);
    assert!(
        found.contains(&Rule::Wall) || found.contains(&Rule::Facing),
        "{found:?}"
    );
}

#[test]
fn a_wall_says_where_it_looks() {
    let mut a = hill();
    let i = 22 * 30 + 14;
    for c in &mut a.tiles[i].cells {
        c.form = Form::Wall {
            face: Dir8::N,
            row: 0,
        };
    }
    bad(&a, Rule::Facing);
    let mut a = hill();
    for c in &mut a.tiles[i].cells {
        c.form = Form::Wall {
            face: Dir8::S,
            row: 1,
        };
    }
    bad(&a, Rule::Facing);
}

#[test]
fn levels_do_not_meet_without_a_wall() {
    let mut a = plain(20, 20);
    fill(&mut a, &octagon(5, 5, 9, 9, 3), cell(Form::Floor, 1, 0));
    bad(&a, Rule::Step);
}

#[test]
fn tiers_do_not_overlap() {
    let mut a = hill();
    raise(&mut a, &octagon(4, 8, 14, 12, 4), 1, 0, 0);
    assert!(!check(&a).is_empty());
}

#[test]
fn a_summit_has_a_whole_tile() {
    let mut a = plain(20, 20);
    // The toe of a crest one tile across, corners cut to its middle.
    raise(
        &mut a,
        &[
            (8, 7),
            (9, 7),
            (11, 9),
            (11, 10),
            (9, 12),
            (8, 12),
            (6, 10),
            (6, 9),
        ],
        0,
        0,
        0,
    );
    let found = rules(&a);
    assert!(
        found.contains(&Rule::Summit) || found.contains(&Rule::Turn),
        "{found:?}"
    );
}

#[test]
fn good_rivers() {
    good(&river());
}

#[test]
fn falls_as_wide_as_their_river() {
    // One lane falls, two stand at the crest.
    let mut a = river();
    for y in 18..20 {
        dry(&mut a, Point::new(12, y));
    }
    bad(&a, Rule::Fall);
    // A fall from dry ground.
    let mut a = river();
    for x in 12..15 {
        dry(&mut a, Point::new(x, 17));
    }
    bad(&a, Rule::Fall);
    // One that says it goes sideways.
    let mut a = river();
    for x in 12..15 {
        for y in 18..20 {
            pour(&mut a, Point::new(x, y), Dir8::E);
        }
    }
    bad(&a, Rule::Fall);
    // One that goes up.
    let mut a = river();
    for x in 12..15 {
        for y in 11..28 {
            pour(&mut a, Point::new(x, y), Dir8::N);
        }
    }
    bad(&a, Rule::Fall);
    bad(&a, Rule::Flow);
}

/// A stream one wide eastward over three slanted walls. The lower two touch.
fn slanted() -> Area {
    let mut a = plain(40, 30);
    for (level, east) in [(0, 0), (1, -1), (2, -3)] {
        let shape = [(-20 + east, -30), (60 + east, 50), (-90, 50), (-90, -30)];
        raise(&mut a, &shape, level, 0, 0);
    }
    a.flow = vec![None; a.tiles.len()];
    for x in 10..36 {
        pour(&mut a, Point::new(x, 14), Dir8::E);
    }
    a
}

#[test]
fn falls_may_follow_each_other_on_a_slant() {
    let a = slanted();
    let both = a.tiles.iter().any(|t| {
        let has = |f: fn(&Form) -> bool| t.cells.iter().any(|c| f(&c.form));
        has(|f| matches!(f, Form::Fall { .. })) && has(|f| matches!(f, Form::Liquid { .. }))
    });
    assert!(both);
    assert!(!rules(&a).contains(&Rule::Fall), "{:?}", check(&a));
    // Dry ground before the first fall, beside the last or after it is still wrong.
    let falls: Vec<i32> = (0..40)
        .filter(|x| {
            let t = a.tile(Point::new(*x, 14)).unwrap();
            t.cells.iter().any(|c| matches!(c.form, Form::Fall { .. }))
        })
        .collect();
    let last = falls[falls.len() - 1];
    for x in [falls[0] - 1, last, last + 1] {
        let mut a = slanted();
        for c in &mut a.tile_mut(Point::new(x, 14)).unwrap().cells {
            if matches!(c.form, Form::Liquid { .. }) {
                c.form = Form::Floor;
            }
        }
        bad(&a, Rule::Fall);
    }
}

#[test]
fn rivers_keep_their_width_and_way() {
    let mut a = river();
    for y in 22..29 {
        dry(&mut a, Point::new(14, y));
    }
    // Upstream long enough to be a river: from the fall's foot it would be too short.
    let mut long = plain(20, 40);
    fill(&mut long, &octagon(4, -9, 10, 14, 2), WATER);
    fill(&mut long, &octagon(4, 34, 10, 14, 2), WATER);
    long.flow = vec![None; long.tiles.len()];
    for y in 5..34 {
        for x in 7..if y < 20 { 10 } else { 9 } {
            pour(&mut long, Point::new(x, y), Dir8::S);
        }
    }
    bad(&long, Rule::Flow);
    let mut against = river();
    for x in 12..15 {
        pour(&mut against, Point::new(x, 24), Dir8::N);
    }
    bad(&against, Rule::Flow);
}

#[test]
fn water_belongs_together() {
    let mut a = plain(20, 20);
    fill(&mut a, &octagon(5, 5, 2, 2, 1), WATER);
    bad(&a, Rule::Detached);
    // A fall into a puddle.
    let mut a = river();
    for y in 21..36 {
        for x in 0..34 {
            dry(&mut a, Point::new(x, y));
        }
    }
    bad(&a, Rule::Detached);
}

#[test]
fn banks_without_saw_teeth() {
    let mut a = plain(40, 40);
    // Down to the right, a step at a time.
    let mut line = vec![(4, 4)];
    for i in 0..12 {
        line.push((5 + 2 * i, 4 + i));
        line.push((6 + 2 * i, 5 + i));
    }
    let mut other: Vec<(i32, i32)> = line.iter().map(|(x, y)| (*x, y + 3)).collect();
    other.reverse();
    line.extend(other);
    fill(&mut a, &line, WATER);
    bad(&a, Rule::Teeth);
}

#[test]
fn good_regions() {
    good(&owned());
}

#[test]
fn bad_regions() {
    // Nobody's land.
    let mut a = owned();
    a.owner[30] = [u16::MAX; 4];
    bad(&a, Rule::Owner);
    // Cut in two by the other.
    let mut a = owned();
    for y in 0..24 {
        for x in 18..24 {
            a.owner[y * 24 + x] = [0; 4];
        }
    }
    bad(&a, Rule::Pieces);
    // Inside another.
    let mut a = owned();
    a.regions[4].biome = 2;
    a.owner = (0..24 * 24)
        .map(|i| {
            [if (8..14).contains(&(i % 24)) && (8..14).contains(&(i / 24)) {
                2
            } else {
                0
            }; 4]
        })
        .collect();
    bad(&a, Rule::Enclave);
    // One tile wide.
    let mut a = owned();
    a.owner = (0..24 * 24)
        .map(|i| [if i % 24 == 23 { 2 } else { 0 }; 4])
        .collect();
    bad(&a, Rule::Sliver);
    // A single triangle across the border.
    let mut a = owned();
    a.owner[5 * 24 + 12][Tri::W as usize] = 0;
    a.owner[5 * 24 + 12][Tri::N as usize] = 0;
    a.owner[4 * 24 + 12][Tri::S as usize] = 0;
    bad(&a, Rule::Spike);
    // The same biome on both sides.
    let mut a = owned();
    a.regions[4].biome = 0;
    bad(&a, Rule::Same);
    // One name for two parts.
    let mut a = owned();
    a.regions[1].name = "Glade".into();
    bad(&a, Rule::Name);
}
