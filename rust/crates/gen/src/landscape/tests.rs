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
fn the_same_seed_repeats_and_geographic_preferences_allow_exceptions() {
    let a = generate(751, 110, 93);
    let b = generate(751, 110, 93);
    assert_eq!(a.bed, b.bed);
    assert_eq!(a.water, b.water);
    let (w, h) = (160, 112);
    let mut north = 0;
    let mut elevation_difference = 0.0;
    let mut edge = [0.0; 4]; // north, south, west, east
    let mut disconnected = 0;
    let mut high_tiles = 0;
    let mut narrow_high_tiles = 0;
    for seed in 0..96 {
        let map = generate(seed, w, h);
        let mut sum = [0.0; 2];
        let mut count = [0; 2];
        for (i, &z) in map.bed.iter().enumerate() {
            if map.water[i] != DRY {
                continue;
            }
            let half = usize::from(i >= w * h / 2);
            sum[half] += f64::from(z) / 256.0;
            count[half] += 1;
            let (x, y) = (i % w, i / w);
            if z >= 4 * 256 && x >= 5 && x + 5 < w && y >= 5 && y + 5 < h {
                high_tiles += 1;
                // A sustained narrow ridge has two noticeably lower flanks
                // within a short transverse section, in any orientation.
                if [1, w, w - 1, w + 1]
                    .iter()
                    .any(|d| z - map.bed[i - 5 * d] > 180 && z - map.bed[i + 5 * d] > 180)
                {
                    narrow_high_tiles += 1;
                }
            }
        }
        let diff = sum[0] / f64::from(count[0]) - sum[1] / f64::from(count[1]);
        north += usize::from(diff > 0.0);
        elevation_difference += diff;
        for x in 0..w {
            edge[0] += f64::from(map.water[x] == OCEAN) / w as f64;
            edge[1] += f64::from(map.water[(h - 1) * w + x] == OCEAN) / w as f64;
        }
        for y in 0..h {
            edge[2] += f64::from(map.water[y * w] == OCEAN) / h as f64;
            edge[3] += f64::from(map.water[y * w + w - 1] == OCEAN) / h as f64;
        }
        disconnected += usize::from(detached_sea_area(&map.bed, w, h).0 > 0);
    }
    assert!((70..94).contains(&north) && elevation_difference / 96.0 > 1.0);
    assert!(edge[1] > edge[2] + 10.0 && edge[1] > edge[3] + 10.0);
    assert!(edge[2] > edge[0] + 15.0 && edge[3] > edge[0] + 15.0);
    assert!((1..24).contains(&disconnected));
    assert!(
        high_tiles > 1000 && narrow_high_tiles * 30 < high_tiles,
        "{narrow_high_tiles}/{high_tiles}"
    );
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

#[test]
fn flat_lowland_regions_follow_the_kind_of_water_available() {
    use pcore::types::BiomeId;
    // Identical land height, with a freshwater pool at one end and a
    // sea-connected inlet at the other. The central plain has neither.
    let (w, h) = (100, 32);
    let mut bed = vec![125; w * h];
    for y in 0..h {
        bed[y * w..y * w + 4].fill(-40);
    }
    for y in 8..24 {
        bed[y * w + 84..y * w + 96].fill(-40);
    }
    let map = drainage::finish(bed, w, h);
    let mut ids = vec![1; w * h];
    for y in 10..22 {
        for (range, id) in [(4..7, 2), (81..84, 3), (43..48, 4)] {
            for x in range {
                ids[y * w + x] = id;
            }
        }
    }
    let mut marsh_count = 0;
    for seed in 0..96 {
        let biomes = region_biomes(&map, &ids, seed);
        assert_eq!(biomes[2], Some(BiomeId::Beach));
        assert_ne!(biomes[3], Some(BiomeId::Beach));
        marsh_count += usize::from(biomes[3] == Some(BiomeId::Lake));
        assert!(!matches!(biomes[4], Some(BiomeId::Lake | BiomeId::Beach)));
    }
    assert!((32..64).contains(&marsh_count));
}

#[test]
fn generated_marshes_can_occupy_broad_naturally_level_ground() {
    use pcore::types::BiomeId;
    let mut flat_marsh_maps = 0;
    for seed in 0..48 {
        let map = generate(seed, 160, 112);
        let (ids, types) = place_regions(&map, seed, 12);
        let mut counts = vec![(0, 0); types.len()];
        for (i, &id) in ids.iter().enumerate() {
            let r = id as usize;
            if types[r] == Some(BiomeId::Lake) {
                counts[r].0 += 1;
                counts[r].1 += usize::from(level(map.bed[i]) == 1);
            }
        }
        flat_marsh_maps += usize::from(counts.iter().any(|&(n, low)| n >= 32 && low * 5 >= n * 4));
    }
    assert!(flat_marsh_maps >= 6, "{flat_marsh_maps} of 48 seeds");
}

#[test]
fn beach_and_marsh_settings_change_biomes_on_the_same_footprints() {
    use pcore::types::BiomeId;
    let mut beaches = 0;
    let mut marshes = 0;
    for seed in 0..24 {
        let map = generate(seed, 160, 112);
        let (ids, neutral) = place_regions_with_frequency(
            &map,
            seed,
            12,
            BiomeFrequency {
                beach: 1.0,
                marsh: 1.0,
            },
        );
        for (off, frequency) in [
            (
                BiomeId::Beach,
                BiomeFrequency {
                    beach: 0.0,
                    marsh: 1.0,
                },
            ),
            (
                BiomeId::Lake,
                BiomeFrequency {
                    beach: 1.0,
                    marsh: 0.0,
                },
            ),
        ] {
            let (adjusted, types) = place_regions_with_frequency(&map, seed, 12, frequency);
            assert_eq!(ids, adjusted);
            for (a, b) in neutral.iter().zip(&types) {
                assert_ne!(*b, Some(off));
                if *a != Some(off) {
                    assert_eq!(a, b);
                }
            }
        }
        beaches += neutral
            .iter()
            .filter(|&&b| b == Some(BiomeId::Beach))
            .count();
        marshes += neutral
            .iter()
            .filter(|&&b| b == Some(BiomeId::Lake))
            .count();
    }
    assert!(beaches > 0 && marshes > 0);
}
