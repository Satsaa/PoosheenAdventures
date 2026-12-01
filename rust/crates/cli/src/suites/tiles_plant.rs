//! test-tiles.ts, parts 2 and 3: planted violations are found and named from the table (and tidied
//! up where the generator can); the size rule on sketched maps.
//!
//! Each part says what it would print as `(failed, line)`: a failure is printed `FAILED: line`.

use super::{generate, pad_end};
use canon::{I16a, I32a, I8a, U8a};
use content::{tile, WaterKind, D, T};
use gen::settle::settle_tiles;
use pcore::types::{DimKind, Dimension, ObjKind, World};
use shape::shape::{faced_at, level_at, lift_at};
use shape::tileset::{check_tiles, tile_ctx};

type Lines = Vec<(bool, String)>;

fn fresh() -> World {
    generate("tiles-plant", &serde_json::json!({})).expect("tiles-plant generates")
}

fn over(w: World) -> Dimension {
    w.dims.into_iter().find(|d| d.kind == DimKind::Overworld).expect("an overworld")
}

fn find(d: &Dimension, ok: impl Fn(usize) -> bool) -> Option<usize> {
    let w = d.w;
    (w..w * d.h - w).find(|&i| ok(i))
}

fn reported(d: &Dimension, wants: &dyn Fn(&str) -> bool) -> Vec<String> {
    check_tiles(d).into_iter().map(|x| format!("{} needs {}", x.what, x.lacks)).filter(|s| wants(s)).collect()
}

fn expect(out: &mut Lines, name: &str, d: &mut Dimension, wants: &dyn Fn(&str) -> bool, fixable: bool) {
    let before = reported(d, wants);
    if before.is_empty() {
        out.push((true, format!("{name}: not reported")));
        return;
    }
    settle_tiles(d, &|_| false, &|_| false, None);
    let after = reported(d, wants);
    if fixable && !after.is_empty() {
        out.push((true, format!("{name}: reported, but the tidy-up did not fix it")));
    }
    if !fixable && after.is_empty() {
        out.push((true, format!("{name}: the tidy-up hid a problem it cannot fix")));
    }
    out.push((false, format!("  {} reported as \"{}\"{}", pad_end(name, 34), before[0], if fixable { ", then fixed" } else { "" })));
}

fn near_object(d: &Dimension, k: usize) -> bool {
    let (x, y) = ((k % d.w) as f64, (k / d.w) as f64);
    d.objects.iter().any(|o| (o.x - x).abs() < 2.0 && (o.y - y).abs() < 2.0)
}

fn pine() -> Lines {
    let mut out = Vec::new();
    let mut d = over(fresh());
    let i = {
        let c = tile_ctx(&d);
        find(&d, |k| d.solid[k] == 1 && d.deco[k] == 0 && !c.level(k) && d.ground[k] != T::WALL).expect("no such tile")
    };
    d.deco[i] = D::PINE;
    expect(&mut out, "a pine on a cliff edge", &mut d, &|s| s.starts_with("Pine needs level ground"), true);
    out
}

fn bank_tree() -> Lines {
    // the case a screenshot caught: water below a bank makes a face just as lower land does
    let mut out = Vec::new();
    let mut d = over(fresh());
    let w = d.w;
    let wet = |d: &Dimension, k: usize| tile(d.ground[k]).water.is_some();
    let i = find(&d, |k| d.solid[k] == 1 && !wet(&d, k) && d.ground[k] != T::VOID && wet(&d, k + w) && lift_at(&d, k + w) < lift_at(&d, k) && d.deco[k] == 0).expect("no such tile");
    d.deco[i] = D::TREE;
    expect(&mut out, "a tree on a bank above water", &mut d, &|s| s.starts_with("Tree needs level ground"), true);
    out
}

fn face_tree() -> Lines {
    // (such a tile is rare now that every step has a wall of closed ground: look through a few worlds for one)
    let mut out = Vec::new();
    let mut found = None;
    for k in 0..12 {
        let d = over(if k > 0 { generate(&format!("tiles-plant{k}"), &serde_json::json!({})).expect("generates") } else { fresh() });
        let i = {
            let c = tile_ctx(&d);
            find(&d, |q| d.solid[q] == 1 && c.under_face(q) && !c.edge(q) && !tile(d.ground[q]).built && tile(d.ground[q]).water.is_none() && d.deco[q] == 0)
        };
        if let Some(i) = i {
            found = Some((d, i));
            break;
        }
    }
    let (mut d, i) = found.expect("no closed ground under a wall face in 12 worlds");
    d.deco[i] = D::TREE;
    expect(&mut out, "a tree hiding a cliff face", &mut d, &|s| s.starts_with("Tree needs to stay clear"), true);
    // (it becomes a rock, unless the tidy-up rebuilt the ground there, which clears the tile)
    if d.deco[i] == D::TREE {
        out.push((true, "a tree under a face should become a rock".into()));
    }
    out
}

fn step() -> Lines {
    let mut out = Vec::new();
    let mut d = over(fresh());
    let i = find(&d, |k| d.solid[k] == 0 && d.solid[k + 1] == 0 && d.ground[k] == T::GRASS && d.ground[k + 1] == T::GRASS && !faced_at(&d, k) && !faced_at(&d, k + 1) && !near_object(&d, k)).expect("no such tile");
    d.elev[i] += 1;
    // (the tidy-up closes a lone raised tile and brings it down: raised ground is never that small)
    expect(&mut out, "a step between walkable tiles", &mut d, &|s| s.contains("needs stairs"), true);
    out
}

fn dungeon_floor() -> Lines {
    let mut out = Vec::new();
    let mut d = over(fresh());
    let w = d.w;
    // (a block of 3 by 4, the smallest raised place there may be outdoors: anything smaller is tidied away, which is another rule's business;
    // on open natural ground, and whatever stands on or beside it moved off, so nothing but the floor is reported)
    let free = |k: usize| d.solid[k] == 0 && tile(d.ground[k]).natural;
    let around = |k: usize| (-1..=4).all(|r: i64| (-1..=3).all(|c: i64| free((k as i64 + r * w as i64 + c) as usize)));
    let i = find(&d, |k| k > 2 * w && k < w * (d.h - 6) && around(k)).expect("no such tile");
    let (x0, y0) = ((i % w) as f64, (i / w) as f64);
    d.objects.retain(|o| !(o.x > x0 - 3.0 && o.x < x0 + 5.0 && o.y > y0 - 3.0 && o.y < y0 + 6.0));
    for r in 0..4 {
        for c in 0..3 {
            let k = i + r * w + c;
            d.ground[k] = T::FLOOR;
            d.elev[k] += 1;
            d.solid[k] = 1;
        }
    }
    expect(&mut out, "a dungeon tile raised outdoors", &mut d, &|s| s.starts_with("Dungeon floor needs outdoor wall faces"), false);
    expect(&mut out, "a dungeon tile on the overworld", &mut d, &|s| s.starts_with("Dungeon floor needs to be on a map it belongs on"), false);
    out
}

fn chest() -> Lines {
    let mut out = Vec::new();
    let mut d = over(fresh());
    let i = {
        let c = tile_ctx(&d);
        find(&d, |k| !c.level(k) && d.ground[k] != T::WALL).expect("no such tile")
    };
    let w = d.w;
    let o = d.objects.iter_mut().find(|o| o.kind == ObjKind::Chest).expect("a chest");
    o.x = (i % w) as f64;
    o.y = (i / w) as f64;
    // `/^Chest .*needs level ground/`
    expect(&mut out, "a chest on a cliff edge", &mut d, &|s| s.strip_prefix("Chest ").is_some_and(|r| r.contains("needs level ground")), false);
    out
}

/// the planted cases, each on worlds of its own
pub fn planted() -> Vec<fn() -> Lines> {
    vec![pine, bank_tree, face_tree, step, dungeon_floor, chest]
}

/// '.' low ground, '#' raised a common step and solid, '=' raised a level and walkable, '~' water (lower), ' ' nothing
fn sketch(rows: &[String], kind: DimKind) -> Dimension {
    let (h, w) = (rows.len(), rows[0].len());
    let n = w * h;
    let mut d = Dimension {
        id: "t".into(),
        name: "sketch".into(),
        kind,
        w,
        h,
        sw: 12,
        sh: 10,
        ground: U8a(vec![0; n]),
        deco: U8a(vec![0; n]),
        elev: I8a(vec![0; n]),
        solid: U8a(vec![0; n]),
        lip: None,
        cut: None,
        flow: None,
        region: I16a(vec![-1; n]),
        zone: I32a(vec![-1; n]),
        gate_tiles: None,
        zone_loc: Vec::new(),
        regions: Vec::new(),
        objects: Vec::new(),
        structures: None,
        stack: None,
        parent: None,
        group: None,
        floor: None,
    };
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let i = y * w + x;
            d.ground[i] = match ch {
                ' ' => T::VOID,
                '~' => T::WATER,
                _ => T::STONE,
            };
            // (raised ground stands one level above the low ground: the step the wall table's sizes are for)
            d.elev[i] = match ch {
                '#' => 2,
                '=' => 2,
                '~' => 0,
                _ => 1,
            };
            d.solid[i] = u8::from(!(ch == '.' || ch == '='));
        }
    }
    d
}

fn block(bw: usize, bh: usize) -> Vec<String> {
    let pad = ".".repeat(bw + 4);
    let mut v = vec![pad.clone(), pad.clone()];
    v.extend((0..bh).map(|_| format!("..{}..", "#".repeat(bw))));
    v.extend([pad.clone(), pad.clone(), pad]);
    v
}

fn rows(r: &[&str]) -> Vec<String> {
    r.iter().map(|s| s.to_string()).collect()
}

/// 3. the size rule: a raised place has room for its walls and a tile of top, or the checker says so;
///    and ground one can walk on is level whatever stands beside it
pub fn sketches() -> Lines {
    // [name, map, too small outdoors (walls 1 + 1 top + 1 across, 1 + 1 + 2 down), too small in rooms (1 + 1 + 1 both ways)]
    let shapes: Vec<(&str, Vec<String>, bool, bool)> = vec![
        ("a lone hill", block(1, 1), true, true),
        ("a ridge running east", block(6, 1), true, true),
        ("a ridge running south", block(1, 6), true, true),
        ("a wall two tiles thick", block(6, 2), true, true),
        ("a block of 3 x 3", block(3, 3), true, false),
        ("a block of 3 x 4", block(3, 4), false, false),
        ("a block of 4 x 4", block(4, 4), false, false),
        ("a block of 5 x 5", block(5, 5), false, false),
        ("a wall with nothing behind it", rows(&["......", "......", "######", "      ", "      "]), false, false),
        ("a causeway between two waters", rows(&["~~~~~~", "~~~~~~", "======", "~~~~~~", "~~~~~~"]), false, false),
        ("a bank above water", rows(&["======", "======", "~~~~~~", "~~~~~~"]), false, false),
    ];
    let mut out = Vec::new();
    for (mode, kind) in [("overworld", DimKind::Overworld), ("interior", DimKind::Interior)] {
        for (name, r, small_out, small_in) in &shapes {
            let d = sketch(r, kind);
            let said = check_tiles(&d).iter().any(|x| x.lacks.contains("a place of its own"));
            let want = if kind == DimKind::Overworld { *small_out } else { *small_in };
            if said != want {
                out.push((true, format!("{name} ({mode}): {}", if want { "too small for its walls, but not reported" } else { "reported as too small, though it has room" })));
            }
            let tilted = (0..d.ground.len()).filter(|&i| d.ground[i] != T::VOID && tile(d.ground[i]).water != Some(WaterKind::Shallow) && d.solid[i] == 0 && !level_at(&d, i)).count();
            if tilted > 0 {
                out.push((true, format!("{name} ({mode}): {tilted} walkable tile(s) are not level")));
            }
        }
    }
    out.push((false, format!("  sizes: {} sketches x 2 kinds of map are reported exactly when they are too small for their walls", shapes.len())));
    out
}
