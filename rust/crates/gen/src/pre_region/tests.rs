use super::*;
use shape::shape::{over_info, thin_at};
use std::collections::{HashSet, VecDeque};

#[test]
fn regional_screen_samples_match_the_browser_fixture_including_ocean_padding() {
    let rect = crate::spatial::Rect { x0: 1, y0: 1, x1: 10, y1: 6 };
    let levels = screen_levels(2026, 12, 8, &rect, false);
    let rows: Vec<String> = levels.chunks(12).map(|row| row.iter().map(|&v| char::from(b'0' + v as u8)).collect()).collect();
    assert_eq!(rows, ["543221123333", "443321123333", "333331223333", "633331223334", "743321223334", "533321223334", "333221223333", "333221223333"]);
}

#[test]
fn the_live_shape_field_resolves_a_south_face_beyond_six_tiles() {
    use shape::shape::{lift_at, reach_at, surface};
    let mut dim = blank(DimKind::Overworld, 32, 32);
    dim.elev.fill(1);
    dim.elev[..20 * 32].fill(5);
    let field = frozen_field(&dim);
    assert!(field.max_reach() >= 8);
    let i = 13 * 32 + 16; // Seven tiles back from the low ground at row 20.
    assert!(reach_at(&field, i) >= 7);
    assert!(surface(&field, 16, 13, 8.0, 8.0) < lift_at(&dim, i));
    assert_eq!(surface(&field, 16, 11, 8.0, 8.0), lift_at(&dim, i));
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
    let mut bare = d.clone();
    bare.solid.fill(1);
    let f = frozen_field(&bare);
    let mut flat = vec![false; d.w * d.h];
    let mut facing = vec![0; flat.len()];
    for (i, z) in d.elev.iter().enumerate() {
        let (x, y) = (i % d.w, i / d.w);
        let lows = lows_of(&f, x as i32, y as i32);
        flat[i] = whole_top(&lows);
        if d.solid[i] == 0 && (*z == 0 || !flat[i]) {
            return Err(format!("opened a cliff or channel at {x},{y}"));
        }
        if d.solid[i] == 0 && !lows.is_empty() {
            for px in [0., 8., 16.] {
                for py in [0., 8., 16.] {
                    if over_info(f.lift(i), &lows, px, py, 1., 1.).h < f.lift(i) - 1e-7 {
                        return Err(format!("walkable cell intersects a cliff at {x},{y}"));
                    }
                }
            }
        }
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
            check_crests(&Landscape {
                dim: d,
                sites: vec![],
                rim: vec![]
            })
            .is_ok(),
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
        assert_eq!(
            check_crests(&Landscape {
                dim: d,
                sites: vec![site],
                rim: vec![]
            })
            .is_ok(),
            expected
        );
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
            let mut mask = vec![false; d.w * d.h];
            terrace.place(&mut d, cx, cy, &mut mask);
            let site = cy * d.w + cx;
            let map = Landscape {
                dim: d,
                sites: vec![site],
                rim: vec![],
            };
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
            let map = generate(seed, kind);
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

// Cross only shared edges on the actual terrain collision grid. A diagonally
// touching pair or a route via higher ground cannot complete a rim.
fn walk_rim(map: &Landscape, start: usize) -> HashSet<usize> {
    let d = &map.dim;
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    assert!(map.rim[start] && d.solid[start] == 0);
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
            if map.rim[j] && d.solid[j] == 0 && d.elev[j] == d.elev[start] && seen.insert(j) {
                queue.push_back(j);
            }
        }
    }
    seen
}

#[test]
fn bank_shelves_vary_within_a_bank_and_keep_long_walkable_runs() {
    for kind in [DimKind::Overworld, DimKind::Underworld] {
        let (mut long, mut through, mut interrupted, mut varied) = (0, 0, 0, 0);
        for seed in 0..96 {
            let map = generate(seed, kind);
            let d = &map.dim;
            assert!(d.region.iter().all(|&r| r == -1) && d.objects.is_empty());
            for west in [true, false] {
                let mut widths = Vec::new();
                let mut visited = HashSet::new();
                let mut span = 0;
                for (y, row) in d.elev.chunks_exact(d.w).enumerate() {
                    let bed = row.iter().position(|&z| z == 0).unwrap();
                    let side = if west { 0..bed } else { bed..d.w };
                    widths.push(side.clone().filter(|&x| row[x] == 1).count());
                    for x in side {
                        let i = y * d.w + x;
                        if row[x] == 1 && map.rim[i] && !visited.contains(&i) {
                            let run = walk_rim(&map, i);
                            let min = run.iter().min().unwrap() / d.w;
                            let max = run.iter().max().unwrap() / d.w;
                            span = span.max(max - min + 1);
                            visited.extend(run);
                        }
                    }
                }
                let widest = *widths.iter().max().unwrap();
                let narrowest = *widths.iter().min().unwrap();
                varied += usize::from(widest - narrowest >= 5);
                interrupted += usize::from(widths.contains(&0) && widest >= 8);
                long += usize::from(span >= d.h / 3);
                through += usize::from(span == d.h);
            }
            assert!(map.sites.iter().all(|&i| d.solid[i] == 0));
        }
        println!("{kind:?}: {varied} varying, {interrupted} locally interrupted, {long} long walks, {through} end-to-end / 192 banks");
        assert!(varied > 160 && interrupted > 30 && long > 145 && through > 40 && through < 180);
    }
}

#[test]
fn optional_summit_shelf_leaves_a_connected_walk_and_can_end_at_a_bluff() {
    for kind in [DimKind::Overworld, DimKind::Underworld] {
        let (mut partial, mut complete) = (0, 0);
        for height in [4, 7, 12] {
            for seed in 0..32 {
                for reserve in [false, true] {
                    let mut d = blank(kind, 89, 101);
                    let (cx, cy) = (d.w / 2, d.h / 2);
                    d.elev.fill(2);
                    let mut patches = vec![];
                    let t = Terrace::new(&d, 2, height, 4);
                    add_upland(&mut patches, cx, cy, t, &d, reserve, &mut Rng::new(seed));
                    let mut mask = vec![false; d.w * d.h];
                    for (x, y, t) in patches {
                        t.place(&mut d, x, y, &mut mask);
                    }
                    let rim = open_terrain(&mut d, &mask);
                    let upper = cx + cy * d.w;
                    assert_eq!(d.elev[upper], height);
                    let map = Landscape {
                        dim: d,
                        rim,
                        sites: vec![upper],
                    };
                    let d = &map.dim;
                    let shelf = |i: usize| map.rim[i] && d.elev[i] == 3;
                    let mut visited = HashSet::new();
                    let mut reached = 0;
                    for start in (0..d.w * d.h).filter(|&i| shelf(i)) {
                        if visited.contains(&start) {
                            continue;
                        }
                        let seen = walk_rim(&map, start);
                        let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .filter(|&(dx, dy)| {
                                (1..cx.min(cy) as i32).any(|k| {
                                    let x = (cx as i32 + k * dx) as usize;
                                    let y = (cy as i32 + k * dy) as usize;
                                    seen.contains(&(y * d.w + x))
                                })
                            })
                            .count();
                        reached = reached.max(sides);
                        visited.extend(seen);
                    }
                    if !reserve {
                        assert!(visited.is_empty());
                        continue;
                    }
                    assert!(reached >= 2, "{kind:?}, height {height}, seed {seed}: {reached} sides");
                    partial += usize::from(reached < 4);
                    complete += usize::from(reached == 4);
                }
            }
        }
        assert!(partial > 0 && complete > 0, "{kind:?}: {partial} incomplete, {complete} complete");
    }
}

#[test]
fn finished_playable_regions_retain_the_pre_region_tile_heights() {
    use crate::{index::generate_world, landscape};
    use content::T;
    use pcore::rng::hash_str;
    for seed in ["poosheen", "flower-0", "ground-below-1"] {
        let world = generate_world(seed, None).unwrap();
        assert!(world.ok && world.solution.ok, "{seed}");
        let over = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        // The same native terrain the browser bakes: contours, sectors, geography.
        let raw = landscape::native::Native::generate(hash_str(seed), &pcore::settings::normalize_settings(None));
        assert_eq!((raw.w, raw.h), (over.w, over.h), "{seed} overworld size");
        let raw_water = raw.game_water();
        for dim in world
            .dims
            .iter()
            .filter(|d| matches!(d.kind, DimKind::Overworld | DimKind::Underworld))
        {
            let field: Vec<_> = if dim.kind == DimKind::Underworld {
                landscape::playable::cave_floor_under(&raw.bed_levels(), raw.w, raw.h)
            } else {
                raw.elev()
            };
            if dim.kind == DimKind::Overworld {
                let water_gates: HashSet<_> =
                    dim.objects.iter().filter(|o| o.gate == Some(pcore::types::GateKind::Water)).map(|o| o.y as usize * dim.w + o.x as usize).collect();
                for (i, &ground) in dim.ground.iter().enumerate() {
                    if ground == T::DEEP {
                        assert_eq!(raw_water[i], landscape::OCEAN, "{seed} at {i}");
                    }
                    if ground == T::WATER && !water_gates.contains(&i) {
                        assert_ne!(raw_water[i], landscape::DRY, "{seed} at {i}");
                    }
                }
            }
            let mut floors = vec![HashSet::new(); dim.regions.len()];
            let mut sampled = 0;
            for i in 0..field.len() {
                if !matches!(
                    dim.ground[i],
                    T::GRASS | T::DIRT | T::SAND | T::SNOW | T::STONE | T::CAVE | T::SWAMP | T::PATH
                ) {
                    continue;
                }
                assert_eq!(
                    dim.elev[i],
                    field[i],
                    "{seed} {} at {},{} ground {}",
                    dim.id,
                    i % dim.w,
                    i / dim.w,
                    dim.ground[i]
                );
                sampled += 1;
                if dim.region[i] >= 0 && dim.solid[i] == 0 {
                    floors[dim.region[i] as usize].insert(dim.elev[i]);
                }
            }
            assert!(
                sampled > 100 && (dim.kind == DimKind::Underworld || floors.iter().any(|levels| levels.len() >= 2)),
                "{seed} {} lost its playable terraces",
                dim.id
            );
        }
    }
}

#[test]
fn assigned_region_heights_describe_their_actual_screen_footprints() {
    use crate::{
        logic::build_blueprint,
        spatial::{SH, SW},
    };
    use pcore::{rng::hash_str, settings::normalize_settings};
    let settings = normalize_settings(Some(&canon::serde_json::json!({
        "tileWidth": 163, "tileHeight": 97, "regions": 16, "landCoverage": 0.9,
        "underworld": true, "underworldSize": 45, "underworldRegions": 8, "sky": false
    })));
    let (mut uplands, mut lowlands) = (0, 0);
    for seed in 0..32 {
        let seed = hash_str(&format!("ground-below-{seed}"));
        let Ok(bp) = build_blueprint(seed, &settings) else { continue };
        let terrain = bp.ctx.landscape.as_ref().unwrap();
        let gw = settings.world_w as usize;
        let (width, _) = settings.tile_dimensions();
        for stack in &bp.ctx.stacks {
            let below = stack.kind == DimKind::Underworld;
            if !below && stack.kind != DimKind::Overworld {
                continue;
            }
            let mut height_sums = vec![0; gw * settings.world_h as usize];
            let mut areas = vec![0usize; height_sums.len()];
            let field = if below { &terrain.cave_elev } else { &terrain.elev };
            for (i, &z) in field.iter().enumerate() {
                let screen = (i / width / SH) * gw + i % width / SW;
                height_sums[screen] += i32::from(z);
                areas[screen] += 1;
            }
            let heights: Vec<_> = height_sums.iter().zip(areas).map(|(&sum, area)| (sum as f64 / area as f64).round() as i32).collect();
            for (region, screens) in stack.regions.iter().zip(&stack.part.regions) {
                let sum: i32 = screens.iter().map(|&sc| heights[sc]).sum();
                let expected = (f64::from(sum) / screens.len() as f64).round();
                assert_eq!(region.elev, expected, "seed {seed}, {}", region.name);
                if below && region.elev >= 2.0 {
                    uplands += 1;
                }
                if below && region.elev <= 1.0 {
                    lowlands += 1;
                }
            }
        }
    }
    assert!(uplands > 10 && lowlands > 10, "{uplands} high caves and {lowlands} low caves");
}
