use content::T;
use gen::index::generate_world;
use std::collections::HashSet;

#[test]
fn flower_landings_items_and_return_routes_survive_generation() {
    let mut rooms = 0;
    let mut items = 0;
    let mut sizes = HashSet::new();
    for seed in ["poosheen".into()].into_iter().chain((0..16).map(|k| format!("flower-{k}"))) {
        let world = generate_world(&seed, None).unwrap();
        assert!(
            world.ok && world.solution.ok,
            "{seed}: {:?}",
            world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
        );
        for dim in &world.dims {
            for room in dim.regions.iter().filter(|r| r.biome == "flower-cavern") {
                rooms += 1;
                let zone = dim.zone_loc.iter().position(|l| l == &room.id).unwrap() as i32;
                let tile = |x: f64, y: f64| y as usize * dim.w + x as usize;
                let flowers: Vec<_> = dim
                    .objects
                    .iter()
                    .filter(|o| o.is_launch_flower() && dim.zone[tile(o.x, o.y)] == zone)
                    .collect();
                assert_eq!(flowers.len(), 4, "{seed} {}", room.id);
                for flower in &flowers {
                    let to = flower.to.as_ref().unwrap();
                    let a = tile(flower.x, flower.y);
                    let b = tile(to.x, to.y);
                    assert_eq!(dim.solid[a], 0);
                    assert_eq!(dim.ground[(a + b) / 2], T::VOID);
                    assert_ne!(dim.solid[(a + b) / 2], 0);
                    let back = flowers.iter().find(|f| f.x == to.x && f.y == to.y).unwrap().to.as_ref().unwrap();
                    assert_eq!((&back.dim, back.x, back.y), (&dim.id, flower.x, flower.y));
                }
                let island = (0..dim.ground.len())
                    .filter(|&i| dim.zone[i] == zone && dim.ground[i] == T::STONE)
                    .count();
                sizes.insert(island);
                for check in world.graph.checks.iter().filter(|c| c.loc == room.id) {
                    items += 1;
                    assert!(world.solution.check_sphere.get(&check.id).is_some());
                    assert!(
                        dim.objects
                            .iter()
                            .any(|o| o.check_id.as_ref() == Some(&check.id) && dim.zone[tile(o.x, o.y)] == zone),
                        "{seed}: missing {}",
                        check.id
                    );
                }
            }
        }
    }
    assert!(rooms > 0 && items > 0 && sizes.len() > 1);
    println!("{rooms} flower rooms, {items} item checks, island areas {sizes:?}");
}

#[test]
fn flower_route_works_with_hookshot_removed_from_the_world() {
    let settings = canon::serde_json::json!({ "items": { "hookshot": { "enabled": false } } });
    let world = generate_world("poosheen", Some(&settings)).unwrap();
    assert!(world.ok && world.solution.ok);
    assert!(!world.graph.checks.iter().any(|check| check.item == "hookshot"));
    assert!(world.dims.iter().any(|dim| dim.objects.iter().any(|o| o.is_launch_flower())));
}
