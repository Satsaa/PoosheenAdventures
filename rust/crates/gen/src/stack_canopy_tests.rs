use super::*;
use crate::tile_util::{map_obj, new_dim};
use canon::{I16a, U8a};
use indexmap::IndexMap;
use pcore::rng::Rng;
use pcore::types::{DimKind, ObjKind, PlaceStyle};

fn map(seed: u32) -> ST {
    let (w, h) = (48, 36);
    let mut dim = new_dim("canopy", "Canopy", DimKind::Overworld, w, h, 1, 1, Some(0));
    let n = w * h;
    dim.ground.0.fill(content::T::GRASS);
    dim.region.0.fill(0);
    dim.zone.0.fill(0);
    let mut interior = Vec::new();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            dim.solid[i] = 0;
            interior.push(i);
        }
    }
    let mut reserved = U8a::new(n);
    // A winding reserved route, and a narrow neck between two halves of the map.
    for y in 1..h - 1 {
        let x = 20 + (y / 5) % 3;
        for xx in x..=x + 2 {
            reserved[y * w + xx] = 1;
        }
    }
    for x in 1..w - 1 {
        if !(20..=24).contains(&x) {
            dim.solid[18 * w + x] = 1;
        }
    }
    let mut flower = map_obj("flower", ObjKind::Entrance, 10, 10, "Flower");
    flower.style = Some(PlaceStyle::LaunchFlower.name().into());
    dim.objects.push(flower);
    dim.objects.push(map_obj("chest", ObjKind::Chest, 35, 26, "Chest"));
    dim.ground[16 * w + 32] = content::T::STAIRS;
    let anchors = IndexMap::from([(8 * w + 35, "clearing".into())]);
    let barriers = IndexMap::from([(29 * w + 5, "gate".into())]);
    ST {
        si: 0,
        dim,
        terrain: None,
        rng: Rng::new(seed),
        w,
        h,
        wall: None,
        owner: I16a(vec![0; n]),
        scenery: 1.0,
        lava: 0.0,
        border: U8a::new(n),
        river: I16a::new(n),
        bridge: U8a::new(n),
        flow: U8a::new(n),
        fill_at: I16a(vec![-1; n]),
        docks: vec![],
        outcrops: vec![],
        islets: vec![],
        segs: vec![],
        reserved,
        interior: vec![interior],
        barriers,
        anchors,
        mouths: vec![vec![]],
        problems: vec![],
        castles: vec![],
    }
}

fn components(st: &ST) -> Vec<usize> {
    let mut labels = vec![usize::MAX; st.w * st.h];
    for start in 0..labels.len() {
        if labels[start] != usize::MAX || st.dim.solid[start] != 0 || st.barriers.contains_key(&start) {
            continue;
        }
        labels[start] = start;
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for j in around(st.w, st.h, i) {
                if labels[j] == usize::MAX && st.dim.solid[j] == 0 && !st.barriers.contains_key(&j) {
                    labels[j] = start;
                    todo.push(j);
                }
            }
        }
    }
    labels
}

#[test]
fn stands_preserve_walks_moves_features_and_routes_over_many_seeds() {
    let mut planted = 0;
    let mut neighbours = 0;
    for (_, biome) in content::BIOME_DEFS {
        let Some(canopy) = &biome.canopy else { continue };
        for seed in 0..100 {
            for scenery in [0.5, 1.0, 5.0] {
                let mut st = map(seed);
                st.scenery = scenery;
                let before = st.clone();
                let labels = components(&before);
                let hops = crate::routes::hops(&st.dim, |j| st.barriers.contains_key(&j));
                fill(&mut st, 0, content::T::GRASS, canopy);
                let art = st.dim.deco.clone();
                crate::settle::settle_props(&mut st.dim);
                assert_eq!(st.dim.deco, art, "trees must satisfy their registry needs");
                assert!(
                    crate::cul_de_sacs::empty_notable(&st.dim).is_empty(),
                    "new empty spur at seed {seed}, scenery {scenery}"
                );
                let after = components(&st);
                let mut mapped = IndexMap::new();
                for i in 0..labels.len() {
                    if st.dim.solid[i] == 0 && !st.barriers.contains_key(&i) {
                        assert_eq!(
                            *mapped.entry(labels[i]).or_insert(after[i]),
                            after[i],
                            "split at seed {seed}, scenery {scenery}"
                        );
                    }
                    if before.reserved[i] != 0 || before.barriers.contains_key(&i) {
                        assert_eq!(st.dim.solid[i], before.dim.solid[i]);
                    }
                    if st.dim.deco[i] != 0 {
                        assert!(canopy.props.contains(&st.dim.deco[i]));
                        assert_eq!(before.dim.solid[i], 0);
                        assert_eq!(st.dim.solid[i], 1);
                        planted += 1;
                        neighbours += usize::from(around(st.w, st.h, i).any(|j| st.dim.deco[j] != 0));
                        for j in 0..before.reserved.len() {
                            if before.reserved[j] == 0 && !content::is_stairs(before.dim.ground[j]) {
                                continue;
                            }
                            let d2 = (i % st.w).abs_diff(j % st.w).pow(2) + (i / st.w).abs_diff(j / st.w).pow(2);
                            assert!(d2 as f64 > canopy.trail_radius * canopy.trail_radius, "trail margin at seed {seed}");
                        }
                        for &j in st.anchors.keys() {
                            let d2 = (i % st.w).abs_diff(j % st.w).pow(2) + (i / st.w).abs_diff(j / st.w).pow(2);
                            assert!(d2 as f64 > canopy.clearing_radius * canopy.clearing_radius);
                        }
                        for o in &st.dim.objects {
                            let d2 = (i % st.w).abs_diff(o.x as usize).pow(2) + (i / st.w).abs_diff(o.y as usize).pow(2);
                            assert!(d2 as f64 > canopy.clearing_radius * canopy.clearing_radius);
                        }
                    }
                }
                assert_eq!(st.dim.ground, before.dim.ground);
                assert_eq!(st.dim.elev, before.dim.elev);
                assert_eq!(st.dim.objects, before.dim.objects);
                assert_eq!(crate::routes::hops(&st.dim, |j| st.barriers.contains_key(&j)), hops);
                let mut again = before;
                fill(&mut again, 0, content::T::GRASS, canopy);
                assert_eq!(st.dim.deco, again.dim.deco);
                assert_eq!(st.dim.solid, again.dim.solid);
            }
        }
    }
    assert!(planted > 100_000, "actual solid stands, got {planted}");
    assert!(neighbours * 100 / planted > 95, "trees should adjoin a mass");
}

#[test]
fn zero_scenery_or_zero_coverage_leaves_the_map_and_rng_untouched() {
    let canopy = content::biome(pcore::types::BiomeId::Forest).unwrap().canopy.unwrap();
    for (scenery, coverage) in [(0.0, canopy.coverage), (1.0, 0.0)] {
        let mut st = map(17);
        st.scenery = scenery;
        let before = st.clone();
        fill(&mut st, 0, content::T::GRASS, &Canopy { coverage, ..canopy });
        assert_eq!(st.dim, before.dim);
        assert_eq!(st.rng.state(), before.rng.state());
    }
}

#[test]
fn a_tree_cannot_seal_a_neck_but_can_adjoin_another_tree() {
    let mut st = map(8);
    st.dim.solid.0.fill(1);
    let (w, h) = (st.w, st.h);
    for x in 2..12 {
        st.dim.solid[5 * w + x] = 0;
    }
    let i = 5 * w + 6;
    let mut scratch = Connectivity::new(w * h);
    st.dim.solid[i] = 1;
    assert!(!scratch.joined(&st.dim, i, |_| false));
    for x in 2..12 {
        st.dim.solid[6 * w + x] = 0;
    }
    assert!(scratch.joined(&st.dim, i, |_| false));
    assert!(!scratch.joined(&st.dim, i, |j| j == 6 * w + 6));
}

#[test]
fn photographed_worlds_validate_with_connected_tree_masses() {
    for seed in ["1pk9tes", "seed0", "seed1", "seed2"] {
        let world = crate::index::generate_world(seed, None).unwrap();
        assert!(world.ok, "{seed}: {:?}", world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>());
        let dim = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let wooded = |i: usize| content::prop(dim.deco[i]).is_some_and(|p| p.forest);
        let mut total = 0;
        let mut adjoining = 0;
        for (r, info) in dim.regions.iter().enumerate() {
            let Some(biome) = pcore::types::BiomeId::from_name(&info.biome).and_then(content::biome) else {
                continue;
            };
            if biome.canopy.is_none() {
                continue;
            }
            let trees: Vec<_> = (0..dim.ground.len()).filter(|&i| dim.region[i] == r as i16 && wooded(i)).collect();
            let joined = trees.iter().filter(|&&i| around(dim.w, dim.h, i).any(wooded)).count();
            println!("{seed} {}: {} trees, {joined} adjoining", info.name, trees.len());
            total += trees.len();
            adjoining += joined;
        }
        assert!(total > 100 && adjoining * 100 / total > 75, "{seed}: {adjoining}/{total}");
    }
}

#[test]
fn cleanup_keeps_rewards_and_closes_or_widens_empty_spurs() {
    let canopy = content::biome(pcore::types::BiomeId::Forest).unwrap().canopy.unwrap();
    for (reward, protected) in [(true, false), (false, false), (false, true)] {
        let mut st = map(13);
        st.dim.solid.0.fill(1);
        st.dim.deco.0.fill(0);
        st.dim.objects.clear();
        let mut eligible = vec![false; st.w * st.h];
        let mut planted = vec![false; st.w * st.h];
        for y in 2..=6 {
            for x in 2..=4 {
                st.dim.solid[y * st.w + x] = 0;
            }
        }
        for x in 5..=10 {
            let i = 4 * st.w + x;
            st.dim.solid[i] = 0;
            eligible[i] = !protected;
            st.dim.deco[i + st.w] = canopy.props[0];
            planted[i + st.w] = true;
        }
        if reward {
            st.dim.objects.push(map_obj("reward", ObjKind::Chest, 10, 4, "Reward"));
        }
        finish_stands(&mut st, &canopy, &mut eligible, &mut planted);
        for x in 5..=10 {
            assert_eq!(st.dim.solid[4 * st.w + x], u8::from(!reward && !protected));
            if protected {
                assert_eq!(st.dim.solid[5 * st.w + x], 0);
            }
        }
        assert!(crate::cul_de_sacs::empty_notable(&st.dim).is_empty());
    }
}
