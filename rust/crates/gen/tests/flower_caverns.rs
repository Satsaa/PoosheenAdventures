use content::T;
use content::MoveId;
use gen::reach::play_reach;
use gen::index::generate_world;
use pcore::types::DimKind;

// Player movement within one feature, ignoring all equipment and every gate.
fn flower_edges(d: &pcore::types::Dimension, zone: i32) -> Vec<std::collections::BTreeSet<usize>> {
    let n = d.ground.len();
    let mut walking_area = vec![usize::MAX; n];
    let mut flights = Vec::new();
    let blocked = |i| d.solid[i] != 0 || d.zone[i] != zone || d.gate_tiles.as_deref().is_some_and(|tiles| tiles.contains(&i));
    for start in 0..n {
        if walking_area[start] != usize::MAX || blocked(start) {
            continue;
        }
        let id = flights.len();
        flights.push(std::collections::BTreeSet::new());
        walking_area[start] = id;
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for j in [
                i.checked_sub(d.w),
                (i + d.w < n).then_some(i + d.w),
                (i % d.w > 0).then(|| i - 1),
                (i % d.w + 1 < d.w).then_some(i + 1),
            ]
            .into_iter()
            .flatten()
            {
                if walking_area[j] == usize::MAX && !blocked(j) {
                    walking_area[j] = id;
                    todo.push(j);
                }
            }
        }
    }
    for f in d.objects.iter().filter(|o| o.is_launch_flower()) {
        let i = f.y as usize * d.w + f.x as usize;
        if d.zone[i] != zone {
            continue;
        }
        for j in play_reach(d, MoveId::LaunchFlower.def(), (f.x, f.y)).into_iter().filter(|&j| d.zone[j] == zone) {
            if walking_area[i] != walking_area[j] {
                flights[walking_area[i]].insert(walking_area[j]);
            }
        }
    }
    flights
}

/// The rooms (hierarchy ids and their locations) built with motif `name`.
fn rooms_with_motif(n: &pcore::types::HNode, name: &str, out: &mut std::collections::HashSet<String>) {
    if n.meta.motif.as_deref() == Some(name) {
        out.insert(n.id.clone());
        out.extend(n.locs.iter().cloned());
    }
    for c in &n.children {
        rooms_with_motif(c, name, out);
    }
}

/// Measure the generated silhouettes on the finished map, after settling and room dressing.
fn floating_islands(d: &pcore::types::Dimension) -> std::collections::BTreeMap<i16, Vec<Vec<(usize, usize)>>> {
    use std::collections::{BTreeMap, HashSet};
    let mut groups = BTreeMap::<i16, Vec<Vec<(usize, usize)>>>::new();
    let mut visited = HashSet::new();
    for (start, &g) in d.ground.iter().enumerate() {
        if g != T::FLOATSTONE || !visited.insert(start) {
            continue;
        }
        let mut todo = vec![start];
        let mut shape = vec![];
        while let Some(i) = todo.pop() {
            assert_eq!(d.solid[i], 0);
            let (x, y) = (i % d.w, i / d.w);
            shape.push((x, y));
            for yy in y - 1..=y + 1 {
                for xx in x - 1..=x + 1 {
                    let j = yy * d.w + xx;
                    assert!(
                        matches!(d.ground[j], T::FLOATSTONE | T::CHASM),
                        "{}: island touches land at ({xx}, {yy})",
                        d.id
                    );
                    if d.ground[j] == T::CHASM {
                        assert_eq!(d.solid[j], 1);
                    }
                    if x.abs_diff(xx) + y.abs_diff(yy) == 1 && d.ground[j] == T::FLOATSTONE && visited.insert(j) {
                        todo.push(j);
                    }
                }
            }
        }
        let x0 = shape.iter().map(|p| p.0).min().unwrap();
        let y0 = shape.iter().map(|p| p.1).min().unwrap();
        for p in &mut shape {
            p.0 -= x0;
            p.1 -= y0;
        }
        shape.sort();
        groups.entry(d.region[start]).or_default().push(shape);
    }
    groups
}

#[test]
fn generated_flowers_are_local_features_with_multiple_reachable_landings() {
    let (mut underground, mut indoors, mut items) = (0, 0, 0);
    let (mut pairs, mut circuits) = (0, 0);
    let mut silhouettes = std::collections::BTreeSet::new();
    let mut spacious = false;
    for seed in ["poosheen".into()].into_iter().chain((0..16).map(|k| format!("flower-{k}"))) {
        let w = generate_world(&seed, None).unwrap();
        assert!(
            w.ok && w.solution.ok,
            "{seed}: {:?}",
            w.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
        );
        if seed == "poosheen" {
            // Tile-table warnings are visible in the viewer even when the world is solvable.
            let tiles = w.lints.iter().find(|lint| lint.id == "tileset").unwrap();
            assert!(tiles.ok, "{}", tiles.detail);
        }
        let mut island_chests = std::collections::HashSet::new();
        rooms_with_motif(&w.tree, "island-chest", &mut island_chests);
        for d in &w.dims {
            assert!(!d.ground.contains(&T::VOID), "{seed}: {}", d.id);
            assert!(d.regions.iter().all(|r| r.biome != "flower-cavern"));
            // the island chest's lone island is that motif's own (tests/motifs.rs)
            let lone = |r: i16| d.regions.get(r as usize).is_some_and(|reg| island_chests.contains(&reg.id));
            for (r, shapes) in floating_islands(d).into_iter().filter(|(r, _)| !lone(*r)) {
                assert!(shapes.len() >= 2, "{seed} {} region {r} has only one island", d.id);
                assert!(shapes.iter().any(|a| a.len() != shapes[0].len()));
                assert!(
                    shapes.iter().any(|a| {
                        let w = 1 + a.iter().map(|p| p.0).max().unwrap();
                        let h = 1 + a.iter().map(|p| p.1).max().unwrap();
                        w * h > a.len()
                    }),
                    "{seed} {} region {r} has only rectangular islands",
                    d.id
                );
                if d.kind == DimKind::Underworld {
                    let opening: Vec<_> = (0..d.ground.len())
                        .filter(|&i| d.region[i] == r && matches!(d.ground[i], T::CHASM | T::FLOATSTONE))
                        .map(|i| (i % d.w, i / d.w))
                        .collect();
                    let x0 = opening.iter().map(|p| p.0).min().unwrap();
                    let x1 = opening.iter().map(|p| p.0).max().unwrap();
                    let y0 = opening.iter().map(|p| p.1).min().unwrap();
                    let y1 = opening.iter().map(|p| p.1).max().unwrap();
                    let (width, height) = (x1 - x0 + 1, y1 - y0 + 1);
                    if width * height >= 80 {
                        spacious |= shapes.len() >= 3;
                        assert!(
                            100 * opening.len() <= 84 * width * height,
                            "{seed} region {r}: rectangular cavern opening"
                        );
                        for x in [x0, x1] {
                            assert!(
                                opening.iter().filter(|p| p.0 == x).count() <= height.div_ceil(2),
                                "{seed}: flat vertical bank"
                            );
                        }
                        for y in [y0, y1] {
                            assert!(
                                opening.iter().filter(|p| p.1 == y).count() <= width.div_ceil(2),
                                "{seed}: flat horizontal bank"
                            );
                        }
                    }
                }
                silhouettes.extend(shapes);
            }
            if d.kind == DimKind::Interior {
                let zones: std::collections::BTreeSet<_> = d
                    .objects
                    .iter()
                    .filter(|o| o.is_launch_flower())
                    .map(|f| d.zone[f.y as usize * d.w + f.x as usize])
                    .collect();
                for zone in zones {
                    let edges = flower_edges(d, zone);
                    for (a, exits) in edges.iter().enumerate() {
                        for &b in exits {
                            if edges[b].contains(&a) {
                                pairs += 1;
                            } else if edges[b].iter().any(|&c| edges[c].contains(&a)) {
                                circuits += 1;
                            }
                        }
                    }
                }
            }
            for f in d.objects.iter().filter(|f| f.is_launch_flower()) {
                let i = f.y as usize * d.w + f.x as usize;
                // play aims by geometry alone, and a free launch never leaves its location
                let choices = play_reach(d, MoveId::LaunchFlower.def(), (f.x, f.y));
                assert!(f.to.is_none() && choices.len() >= 2, "{seed} {} {:?}", f.id, choices);
                assert!(choices.iter().all(|&j| d.zone[j] == d.zone[i] && d.zone[j] >= 0));
                if d.kind == DimKind::Underworld {
                    underground += 1;
                } else {
                    indoors += 1;
                }
                let z = &d.zone_loc[d.zone[i] as usize];
                for c in w.graph.checks.iter().filter(|c| &c.loc == z) {
                    assert!(w.solution.check_sphere.get(&c.id).is_some());
                    items += 1;
                }
            }
        }
    }
    assert!(underground > 0 && indoors > 0 && items > 0);
    assert!(spacious && silhouettes.len() > 12);
    assert!(
        pairs > circuits && circuits > 0,
        "observed {pairs} reciprocal crossings and {circuits} directed crossings"
    );
}

#[test]
fn flower_route_works_with_hookshot_removed_from_the_world() {
    let settings = canon::serde_json::json!({ "items": { "hookshot": { "enabled": false } } });
    let world = generate_world("poosheen", Some(&settings)).unwrap();
    assert!(
        world.ok && world.solution.ok,
        "{:?}",
        world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
    );
    assert!(!world.graph.checks.iter().any(|check| check.item == "hookshot"));
    assert!(world
        .dims
        .iter()
        .any(|d| d.kind == DimKind::Underworld && d.objects.iter().any(|o| o.is_launch_flower())));
}
