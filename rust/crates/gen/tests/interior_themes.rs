//! Theme inheritance, distributions, and furnishing reach on actual generated places.
use canon::serde_json::json;
use content::{biome, prop, CreatureId, MotifId};
use gen::blueprint::Feature;
use gen::index::attempt_blueprint;
use gen::interior_tiles::realise_interior_with;
use gen::motifs::RoomLogic;
use pcore::settings::{normalize_settings, use_small_defaults};
use pcore::types::{BiomeId, ObjKind, PlaceStyle};
use std::collections::{BTreeMap, BTreeSet, HashSet};

fn distance(a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>) -> f64 {
    let na = a.values().sum::<usize>() as f64;
    let nb = b.values().sum::<usize>() as f64;
    let keys: BTreeSet<_> = a.keys().chain(b.keys()).collect();
    keys.into_iter()
        .map(|k| (a.get(k).copied().unwrap_or(0) as f64 / na - b.get(k).copied().unwrap_or(0) as f64 / nb).abs())
        .sum::<f64>()
        / 2.0
}

#[test]
fn enemy_and_motif_mixes_differ_over_forty_seeds() {
    use_small_defaults();
    let settings = normalize_settings(Some(&json!({"dungeons": 6, "dungeonRooms": 12})));
    let themes = [BiomeId::Forest, BiomeId::Desert, BiomeId::Lake];
    let mut enemies: Vec<BTreeMap<String, usize>> = vec![BTreeMap::new(); 3];
    let mut motifs: Vec<BTreeMap<String, usize>> = vec![BTreeMap::new(); 3];
    for seed in 0..40 {
        let (s, bp) = attempt_blueprint(&format!("theme{seed}"), &settings, 0).unwrap();
        let logic = RoomLogic::of(&bp.ctx, &bp.graph());
        for (ti, theme) in themes.iter().enumerate() {
            // Same blueprint and room geometry for every theme, so only data can cause this mix.
            let mut themed = bp.ctx.clone();
            for region in themed.stacks.iter_mut().flat_map(|s| &mut s.regions) {
                region.biome = *theme;
            }
            gen::interior_theme::inherit(&mut themed, s);
            for ib in themed.interiors.iter().filter(|i| i.style == PlaceStyle::Dungeon) {
                for enemy in ib.rooms.iter().flat_map(|r| &r.objs).filter_map(|o| o.enemy.as_ref()) {
                    *enemies[ti].entry(enemy.clone()).or_default() += 1;
                }
                let it = realise_interior_with(ib, s, &logic);
                assert!(gen::motif_audit::room_faults(ib, &it, &logic).is_empty());
                for m in it.motifs.into_iter().flatten() {
                    *motifs[ti].entry(m.name().into()).or_default() += 1;
                }
            }
        }
        // Actual places (including every storey and two-mouth tunnels) inherit their primary owner.
        for region in bp.ctx.stacks.iter().flat_map(|s| &s.regions) {
            for f in &region.feats {
                let Feature::Entrance { interior, edge_id, .. } = f else { continue };
                let ib = &bp.ctx.interiors[*interior];
                if ib.entrance_edge != *edge_id {
                    continue;
                }
                assert_eq!(ib.theme, region.biome);
                for floor in bp
                    .ctx
                    .interiors
                    .iter()
                    .filter(|f| f.id == ib.id || ib.group.as_ref().is_some_and(|g| f.group.as_ref() == Some(g)))
                {
                    assert_eq!(floor.theme, region.biome);
                    for o in floor.rooms.iter().flat_map(|r| &r.objs).filter(|o| o.kind == ObjKind::Enemy) {
                        let allowed = biome(floor.theme).unwrap().interior.enemies.iter().any(|(c, _)| Some(c.name()) == o.enemy.as_deref());
                        assert!(allowed, "{}", o.label);
                        let creature = CreatureId::from_name(o.enemy.as_deref().unwrap()).unwrap();
                        assert_eq!(o.label, content::interior_themes::enemy(creature, floor.theme).unwrap().name);
                    }
                }
            }
        }
    }
    for i in 0..3 {
        println!("{:?}: enemies {:?}; motifs {:?}", themes[i], enemies[i], motifs[i]);
        for j in i + 1..3 {
            let (e, m) = (distance(&enemies[i], &enemies[j]), distance(&motifs[i], &motifs[j]));
            println!("{:?}/{:?}: enemy TV={e:.3}, motif TV={m:.3}", themes[i], themes[j]);
            assert!(e > 0.45 && m > 0.15, "theme distributions too similar: {e} / {m}");
        }
    }
    assert!(enemies[0][CreatureId::Knoblin.name()] > 100);
    assert!(enemies[1][CreatureId::Dustling.name()] > 100);
    assert!(enemies[2][CreatureId::Snapjaw.name()] > 100);
    assert!(motifs[0].get(MotifId::FlowerChasm.name()).copied().unwrap_or(0) > motifs[1].get(MotifId::FlowerChasm.name()).copied().unwrap_or(0));
}

fn reachable(d: &pcore::types::Dimension, start: usize) -> HashSet<usize> {
    let moves: Vec<_> = content::MOVES.iter().filter(|m| m.needs.is_none()).map(|m| gen::reach::Reach::new(d, m)).collect();
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(i) = todo.pop() {
        let walk = [
            (i % d.w > 0).then(|| i - 1),
            (i % d.w + 1 < d.w).then_some(i + 1),
            (i >= d.w).then(|| i - d.w),
            (i + d.w < d.ground.len()).then_some(i + d.w),
        ]
        .into_iter()
        .flatten()
        .filter(|&j| d.solid[j] == 0);
        let fly = moves.iter().flat_map(|m| m.landings(i, |_| false));
        for j in walk.chain(fly) {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

#[test]
fn furnishings_preserve_every_door_and_object_reach() {
    use_small_defaults();
    let settings = normalize_settings(Some(&json!({"dungeons": 3, "dungeonRooms": 12})));
    let (mut furnished, mut homes, mut shops) = (0, 0, 0);
    for seed in 0..40 {
        let (s, bp) = attempt_blueprint(&format!("furniture{seed}"), &settings, 0).unwrap();
        let logic = RoomLogic::of(&bp.ctx, &bp.graph());
        for ib in &bp.ctx.interiors {
            let mut empty = ib.clone();
            empty.furnishing = 0.0;
            let before = realise_interior_with(&empty, s, &logic);
            let after = realise_interior_with(ib, s, &logic);
            assert!(gen::motif_audit::room_faults(ib, &after, &logic).is_empty());
            assert_eq!(before.motifs, after.motifs, "furniture must not force a motif fallback");
            assert_eq!(before.dim.objects, after.dim.objects, "objects and door positions stay fixed");
            let added: Vec<_> = (0..after.dim.deco.len()).filter(|&i| after.dim.deco[i] != before.dim.deco[i]).collect();
            furnished += added.len();
            if ib.style == PlaceStyle::House {
                homes += 1;
                assert!(added.len() >= 3, "bare house: {}", added.len());
            }
            if ib.style == PlaceStyle::Shop {
                shops += 1;
                assert!(added.len() >= 3, "bare shop: {}", added.len());
            }
            if matches!(ib.style, PlaceStyle::House | PlaceStyle::Shop) {
                let kind = content::interior(ib.style).unwrap().furnishing;
                for recipe in content::furnishings::furnishings(kind) {
                    // A rug is optional where objects already occupy the middle.
                    if recipe.slot == content::furnishings::FurnitureSlot::Center {
                        continue;
                    }
                    if let content::furnishings::FurniturePool::Props(choices) = recipe.pool {
                        assert!(
                            after.dim.deco.iter().any(|d| choices.iter().any(|(p, _)| p == d)),
                            "seed {seed}: {} missing {:?}",
                            ib.name,
                            recipe.pool
                        );
                    }
                }
            }
            let mut ways: Vec<usize> = after
                .dim
                .objects
                .iter()
                .filter(|o| o.kind == ObjKind::Entrance)
                .map(|o| o.y as usize * after.dim.w + o.x as usize)
                .collect();
            if after.exit.x >= 0.0 {
                ways.push(after.exit.y as usize * after.dim.w + after.exit.x as usize);
            }
            for &start in &ways {
                let was = reachable(&before.dim, start);
                let now = reachable(&after.dim, start);
                for &door in &ways {
                    assert!(!was.contains(&door) || now.contains(&door), "door blocked in {}", ib.name);
                }
                for o in &after.dim.objects {
                    let at = o.y as usize * after.dim.w + o.x as usize;
                    assert!(!was.contains(&at) || now.contains(&at), "{} blocked", o.label);
                }
            }
            for i in added {
                assert_eq!(after.dim.solid[i] != 0, prop(after.dim.deco[i]).unwrap().solid);
            }
        }
    }
    assert!(furnished > 1000 && homes > 0 && shops == 40, "{furnished} props, {homes} houses, {shops} shops");
}
