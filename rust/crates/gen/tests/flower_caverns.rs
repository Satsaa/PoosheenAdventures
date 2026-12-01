use content::T;
use gen::flowers::{landings, FLOWER_RANGE};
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
        let targets = landings(d, i, FLOWER_RANGE, |j| {
            d.gate_tiles.as_deref().is_some_and(|tiles| tiles.contains(&j)) || d.solid[j] == 0 && d.zone[j] != zone
        });
        for j in targets {
            if walking_area[i] != walking_area[j] {
                flights[walking_area[i]].insert(walking_area[j]);
            }
        }
    }
    flights
}

#[test]
fn generated_flowers_are_local_features_with_multiple_reachable_landings() {
    let (mut underground, mut indoors, mut items) = (0, 0, 0);
    let (mut pairs, mut circuits) = (0, 0);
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
        for d in &w.dims {
            assert!(!d.ground.contains(&T::VOID), "{seed}: {}", d.id);
            assert!(d.regions.iter().all(|r| r.biome != "flower-cavern"));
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
                let choices = landings(d, i, FLOWER_RANGE, |j| {
                    d.gate_tiles.as_deref().is_some_and(|tiles| tiles.contains(&j)) || d.solid[j] == 0 && d.zone[j] != d.zone[i]
                });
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
