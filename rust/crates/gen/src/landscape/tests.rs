use super::*;
use std::collections::{HashSet, VecDeque};

#[test]
fn an_enclosed_bed_below_sea_level_fills_to_its_own_sill() {
    let w = 15;
    let mut bed = vec![-20; w * w];
    for y in 4..11 {
        for x in 4..11 {
            bed[y * w + x] = if x == 4 || x == 10 || y == 4 || y == 10 {
                530
            } else {
                -80
            };
        }
    }
    bed[7 * w + 4] = 280;
    let map = drainage::finish(bed, w, w);
    assert_eq!((map.water[0], map.surface[0]), (OCEAN, 0));
    assert_eq!((map.water[7 * w + 7], map.surface[7 * w + 7]), (LAKE, 280));
    assert_ne!(map.water[7 * w + 4], LAKE);
}

#[test]
fn coastal_breach_changes_the_water_region_at_the_same_bed_height() {
    let w = 15;
    let mut bed = vec![350; w * w];
    for x in 0..=8 {
        bed[7 * w + x] = -100;
    }
    bed[7 * w + 3] = 180;
    let closed = drainage::finish(bed.clone(), w, w);
    bed[7 * w + 3] = -1;
    let open = drainage::finish(bed, w, w);
    let i = 7 * w + 7;
    assert_eq!(closed.bed[i], open.bed[i]);
    assert_eq!((closed.water[i], open.water[i]), (LAKE, OCEAN));
}

#[test]
fn drainage_reaches_a_boundary_and_collected_runoff_is_conserved() {
    for seed in 0..64 {
        let map = generate(seed, 128, 96);
        let d = drainage::route(&map.bed, map.width, map.height);
        let mut out = 0;
        for (i, link) in map.downstream.iter().enumerate() {
            if let Some(j) = *link {
                if map.catchment[i] >= (map.bed.len() as u32 / 310).clamp(42, 300)
                    && map.water[i] != DRY
                {
                    assert!(map.water[j] != DRY && map.surface[i] >= map.surface[j]);
                }
                assert!(d.spill[j] <= d.spill[i] && map.catchment[j] > map.catchment[i]);
                assert!(adjacent(i, map.width, map.bed.len()).any(|k| k == j));
            } else {
                assert!(
                    i % map.width == 0
                        || i % map.width == map.width - 1
                        || i / map.width == 0
                        || i / map.width == map.height - 1
                );
                out += map.catchment[i];
            }
            if map.water[i] == OCEAN {
                assert!(map.bed[i] <= 0 && map.surface[i] == 0);
            }
        }
        assert_eq!(out, map.bed.len() as u32);
    }
}

#[test]
fn placement_preserves_every_elevation_and_owns_each_connected_body() {
    for seed in 0..16 {
        let map = generate(seed, 144, 106);
        let before = (map.bed.clone(), map.surface.clone(), map.water.clone());
        let a = assign_regions(&map, seed, 4);
        let b = assign_regions(&map, seed + 7, 15);
        assert_ne!(a, b);
        assert_eq!(
            (&map.bed, &map.surface, &map.water),
            (&before.0, &before.1, &before.2)
        );
        let mut seen = vec![false; b.len()];
        let mut ids = HashSet::new();
        for i in 0..b.len() {
            if seen[i] {
                continue;
            }
            assert_ne!(b[i], 0);
            assert!(ids.insert(b[i]));
            let mut queue = VecDeque::from([i]);
            seen[i] = true;
            while let Some(j) = queue.pop_front() {
                assert_eq!(map.water[j], map.water[i]);
                for k in adjacent(j, map.width, b.len()) {
                    if map.water[j] != DRY
                        && map.water[k] == map.water[j]
                        && map.surface[k] == map.surface[j]
                    {
                        assert_eq!(b[k], b[j]);
                    }
                    if !seen[k] && b[k] == b[i] {
                        seen[k] = true;
                        queue.push_back(k);
                    }
                }
            }
        }
    }
}

#[test]
fn relief_supports_walkable_shelves_and_multi_level_drops() {
    let mut drops = 0;
    for seed in 0..12 {
        let map = generate(seed, 192, 132);
        let shelf = walkable_shelves(&map);
        let count = shelf.iter().filter(|&&s| s == 1).count();
        let dry = map.water.iter().filter(|&&t| t == DRY).count();
        assert!(count > 20 && count < dry / 2, "seed {seed}: {count}/{dry}");
        assert!(map.water.contains(&OCEAN) && map.water.contains(&RIVER));
        drops += (0..shelf.len())
            .filter(|&i| {
                adjacent(i, map.width, shelf.len()).any(|j| {
                    map.water[j] == DRY
                        && map.water[i] == DRY
                        && level(map.bed[i]) - level(map.bed[j]) >= 2
                })
            })
            .count();
    }
    assert!(drops > 0);
}

#[test]
fn opposing_wall_faces_have_room_for_a_whole_crest_tile() {
    use content::T;
    use pcore::types::DimKind;
    use shape::shape::thin_at;
    for seed in 0..256 {
        let map = generate(seed, 160, 112);
        let mut d =
            crate::tile_util::new_dim("test", "test", DimKind::Overworld, 160, 112, 160, 112, None);
        for i in 0..map.water.len() {
            d.elev[i] = level(map.surface[i]).max(0);
            d.ground[i] = if map.water[i] == DRY {
                T::GRASS
            } else {
                T::WATER
            };
        }
        for i in 0..map.bed.len() {
            assert!(
                !thin_at(&d, i, 0.0),
                "seed {seed}, tile {},{}",
                i % 160,
                i / 160
            );
        }
    }
}

#[test]
fn the_same_seed_repeats_and_northern_highlands_are_a_bias() {
    let a = generate(751, 110, 93);
    let b = generate(751, 110, 93);
    assert_eq!(a.bed, b.bed);
    assert_eq!(a.water, b.water);
    let mut north = 0;
    for seed in 0..96 {
        let map = generate(seed, 128, 96);
        let half = map.bed.len() / 2;
        let high = |s: &[i16]| s.iter().filter(|&&z| level(z) >= 4).count();
        north += usize::from(high(&map.bed[..half]) > high(&map.bed[half..]));
    }
    assert!(north > 48 && north < 96, "{north} of 96 seeds");
}

#[test]
fn land_biomes_use_heights_across_their_footprint() {
    let w = 18;
    let mut bed = vec![-20; w * w];
    for y in 1..w - 1 {
        for x in 1..w - 1 {
            bed[y * w + x] = if x < w / 2 {
                1
            } else {
                (4 + (y % 3) as i16) * 256
            };
        }
    }
    let map = drainage::finish(bed, w, w);
    let ids: Vec<_> = (0..w * w)
        .map(|i| {
            if map.water[i] != DRY {
                1
            } else if i % w < w / 2 {
                2
            } else {
                3
            }
        })
        .collect();
    let result = region_biomes(&map, &ids, 7);
    assert_eq!(result[1], None);
    assert_ne!(result[2], result[3]);
    let high = content::BIOMES
        .iter()
        .find(|b| Some(b.id) == result[3])
        .unwrap();
    assert!(high.elev.contains(&5.0));
}
