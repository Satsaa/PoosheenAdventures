use super::*;
use shape::shape::{thin_at, Low};
use std::collections::{HashSet, VecDeque};

fn whole_top(lows: &[Low]) -> bool {
    // A separating axis for each lower source proves every point of the closed
    // 16×16 tile is at crest height, including the corners between sample points.
    let gap_to_tile = |v: f64| (-v).max(v - 16.0).max(0.0);
    lows.iter().all(|q| {
        let gx = (q.ox - 16.0).max(-q.ox - 16.0);
        let gy = (q.oy - 16.0).max(-q.oy - 16.0);
        gx >= q.rx
            || gy >= q.ry
            || q.cx
                .zip(q.cy)
                .is_some_and(|(x, y)| gap_to_tile(x) + gap_to_tile(y) >= 16.0 + q.rx + q.ry)
    })
}

// At a boundary two lower tiles may describe the same plane. Classify by its
// measured gradient so iteration order at an equal-height tie cannot change a facing.
fn facing_at(top: f64, lows: &[Low], x: f64, y: f64) -> u8 {
    let h = |u, v| over_info(top, lows, u, v, 1.0, 1.0).h;
    let sign = |v: f64| {
        if v.abs() < 1e-7 {
            0
        } else if v > 0.0 {
            1
        } else {
            -1
        }
    };
    match (sign(h(x - 0.01, y) - h(x + 0.01, y)), sign(h(x, y - 0.01) - h(x, y + 0.01))) {
        (0, 1) => 1,
        (0, -1) => 2,
        (-1, 0) => 3,
        (1, 0) => 4,
        (1, -1) => 5,
        (1, 1) => 6,
        (-1, 1) => 7,
        (-1, -1) => 8,
        _ => 0,
    }
}

fn check_crests(map: &Landscape) -> Result<(), String> {
    let d = &map.dim;
    let f = frozen_field(d);
    let mut flat = vec![false; d.w * d.h];
    let mut facing = vec![0; flat.len()];
    for (i, z) in d.elev.iter().enumerate() {
        let (x, y) = (i % d.w, i / d.w);
        let lows = lows_of(&f, x as i32, y as i32);
        flat[i] = whole_top(&lows);
        if !flat[i] {
            facing[i] = facing_at(f.lift(i), &lows, 8.3, 7.7);
        }
        if *z > 0 && thin_at(d, i, 0.0) {
            return Err(format!("undersized crest at ({x},{y})"));
        }
    }
    for &i in &map.sites {
        if !flat[i] {
            return Err(format!("reserved tile {i} is sloped"));
        }
    }
    // Trace transverse sections of the rendered height field. Consecutive
    // opposite-facing slopes on one summit need a whole level tile between them.
    for (dx, dy, up, down) in [(1, 0, 3, 4), (0, 1, 2, 1), (1, 1, 8, 6), (-1, 1, 5, 7)] {
        let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < d.w as i32 && y < d.h as i32;
        for i in 0..flat.len() {
            let (mut x, mut y) = ((i % d.w) as i32, (i / d.w) as i32);
            if inside(x - dx, y - dy) {
                continue;
            }
            let mut rising = None;
            while inside(x, y) {
                let j = y as usize * d.w + x as usize;
                if flat[j] || rising.is_some_and(|z| z != d.elev[j]) {
                    rising = None;
                }
                if facing[j] == up {
                    rising = Some(d.elev[j]);
                }
                if facing[j] == down && rising.is_some() {
                    return Err(format!("opposed {up}/{down} faces at ({x},{y}) without a whole crest"));
                }
                if facing[j] != 0 && facing[j] != up && facing[j] != down {
                    rising = None;
                }
                x += dx;
                y += dy;
            }
        }
    }
    Ok(())
}

#[test]
fn rejects_a_roof_with_no_tile_between_its_faces() {
    // At two levels an outdoor north face consumes two rows, the south face four.
    for (rows, ok) in [(5, false), (6, false), (7, true)] {
        let mut d = blank(DimKind::Overworld, 12, rows + 4);
        for y in 2..2 + rows {
            d.elev[y * 12..(y + 1) * 12].fill(2);
        }
        assert_eq!(
            check_crests(&Landscape { dim: d, sites: vec![] }).is_ok(),
            ok,
            "ridge {rows} rows wide"
        );
    }
}

#[test]
fn rejects_a_pinched_diagonal_ridge() {
    for (width, expected) in [(3, false), (20, true)] {
        let mut d = blank(DimKind::Overworld, 48, 48);
        for y in 0..d.h {
            for x in 0..d.w {
                let v = x as isize - y as isize + width / 2;
                if (0..width).contains(&v) {
                    let i = y * d.w + x;
                    d.elev[i] = 2;
                    d.cut.as_mut().unwrap()[i] = u8::from(v == 0 || v == width - 1);
                }
            }
        }
        let site = (d.h / 2) * d.w + d.w / 2;
        assert_eq!(check_crests(&Landscape { dim: d, sites: vec![site] }).is_ok(), expected);
    }
}

#[test]
fn direct_stacked_faces_keep_their_height_and_flat_crest() {
    for kind in [DimKind::Overworld, DimKind::Underworld] {
        for height in [1, 2, 3, 5, 8, 12] {
            let mut d = blank(kind, 1, 1);
            let terrace = Terrace::new(&d, 0, height, 3);
            let (cx, cy) = (terrace.rx + 3, terrace.ry + 3);
            d = blank(kind, 2 * cx + 1, 2 * cy + 1);
            terrace.place(&mut d, cx, cy);
            let site = cy * d.w + cx;
            let map = Landscape { dim: d, sites: vec![site] };
            check_crests(&map).unwrap();
            let d = &map.dim;
            assert_eq!(d.elev.iter().copied().collect::<HashSet<_>>(), HashSet::from([0, height]));
            let f = frozen_field(d);
            let mut sides = HashSet::new();
            for y in 0..d.h {
                for x in 0..d.w {
                    let i = y * d.w + x;
                    if d.elev[i] != height {
                        continue;
                    }
                    let side = facing_at(f.lift(i), &lows_of(&f, x as i32, y as i32), 8.3, 8.7);
                    if side != 0 {
                        sides.insert(side);
                    }
                }
            }
            assert_eq!(sides, (1..=8).collect(), "missing cliff facing at height {height}, {kind:?}");
        }
    }
}

fn wet_connected(d: &Dimension) -> bool {
    let start = (0..d.w).find(|&x| d.elev[x] == 0).unwrap();
    let mut seen = vec![false; d.w * d.h];
    let mut queue = VecDeque::from([start]);
    seen[start] = true;
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % d.w, i / d.w);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (Some(a), Some(b)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                continue;
            };
            if a >= d.w || b >= d.h {
                continue;
            }
            let j = b * d.w + a;
            if !seen[j] && d.elev[j] == 0 {
                seen[j] = true;
                queue.push_back(j);
            }
        }
    }
    d.elev.iter().enumerate().all(|(i, &z)| z != 0 || seen[i]) && seen[(d.h - 1) * d.w..].iter().any(|&v| v)
}

#[test]
fn seeded_valleys_have_connected_beds_diagonals_and_whole_crests() {
    for seed in 0..256 {
        for kind in [DimKind::Overworld, DimKind::Underworld] {
            let map = valley(seed, kind);
            check_crests(&map).unwrap_or_else(|e| panic!("seed {seed}, {kind:?}: {e}"));
            assert!(wet_connected(&map.dim), "disconnected outlet in {seed}");
            let widths: HashSet<_> = map
                .dim
                .elev
                .chunks_exact(map.dim.w)
                .map(|row| row.iter().filter(|&&z| z == 0).count())
                .collect();
            assert!(widths.len() > 2);
            let d = &map.dim;
            let f = frozen_field(d);
            let mut diagonal = false;
            for y in 1..d.h - 1 {
                let row = &d.elev[y * d.w..(y + 1) * d.w];
                for bank in [
                    row.iter().position(|&z| z == 0).unwrap() - 1,
                    row.iter().rposition(|&z| z == 0).unwrap() + 1,
                ] {
                    diagonal |= !shape::shape::cuts_of(&f, bank as i32, y as i32).is_empty();
                }
            }
            assert!(diagonal, "seed {seed} has no angled bank");
        }
    }
}

#[test]
fn geographic_preferences_allow_exceptions() {
    let mut north_difference = 0.;
    let mut edge_difference = 0.;
    let mut location_bias = [0.0; 2];
    let mut interior_southern_sites = 0;
    let mut edge_inversions = 0;
    let mut inversions = 0;
    for seed in 0..512 {
        let map = valley(seed, DimKind::Overworld);
        let height = |i: usize| i32::from(map.dim.elev[map.sites[i]]);
        for column in 0..4 {
            let difference = height(column) - height(12 + column);
            north_difference += f64::from(difference);
            inversions += usize::from(difference < 0);
        }
        for band in 0..4 {
            for (edge, inland) in [(0, 1), (3, 2)] {
                let difference = height(4 * band + edge) - height(4 * band + inland);
                edge_difference += f64::from(difference);
                edge_inversions += usize::from(difference < 0);
            }
        }
        let pos = |i: usize| {
            geography(
                (i % map.dim.w) as f64 / (map.dim.w - 1) as f64,
                (i / map.dim.w) as f64 / (map.dim.h - 1) as f64,
            )
        };
        let pool: Vec<_> = map.sites.iter().copied().map(pos).collect();
        let loc = pos(late_site(&map, seed));
        location_bias[0] += loc.0 - pool.iter().map(|p| p.0).sum::<f64>() / pool.len() as f64;
        location_bias[1] += loc.1 - pool.iter().map(|p| p.1).sum::<f64>() / pool.len() as f64;
        interior_southern_sites += usize::from(loc.0 < 0.5 && loc.1 < 0.65);
    }
    assert!(north_difference > 0.0 && edge_difference > 0.0 && inversions > 0 && edge_inversions > 0);
    println!(
        "Average paired elevation differences: north {:.3}, edge {:.3}.",
        north_difference / 2048.,
        edge_difference / 4096.
    );
    assert!(location_bias.iter().all(|&d| d / 512.0 > 0.03) && interior_southern_sites > 0);
    println!(
        "mean late-site shifts vs eligible land: north {:.3}, edge {:.3}; {interior_southern_sites}/512 southern interior samples",
        location_bias[0] / 512.,
        location_bias[1] / 512.
    );
}

#[test]
fn reproduces_seed_and_changes_shape_across_seeds() {
    let map = |seed| valley(seed, DimKind::Overworld);
    let a = map(42);
    assert_eq!(a.dim.elev, map(42).dim.elev);
    assert_ne!(a.dim.elev, map(43).dim.elev);
    assert_eq!(late_site(&a, 42), late_site(&map(42), 42));
}
