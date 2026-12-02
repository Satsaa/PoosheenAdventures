use canon::serde_json::json;
use gen::logic::build_blueprint;
use gen::spatial::FILL;
use pcore::rng::hash_str;
use pcore::settings::normalize_settings;
use pcore::types::DimKind;

#[test]
fn region_growth_follows_connected_terraces_even_when_their_border_bends() {
    use gen::spatial::{grow_regions, GrowOpts};
    use pcore::rng::Rng;

    let levels = [
        1, 1, 1, 1, 3, 3, 1, 1, 1, 1, 3, 3, 1, 1, 3, 3, 3, 3, 1, 1, 3, 3, 3, 3,
    ];
    for seed in 0..24 {
        let partition = grow_regions(
            &mut Rng::new(seed),
            6,
            4,
            2,
            GrowOpts {
                seeds: Some(vec![0, 23]),
                levels: Some(&levels),
                ..Default::default()
            },
        );
        for (sc, &r) in partition.cell.iter().enumerate() {
            assert_eq!(r, i16::from(levels[sc] == 3));
        }
    }
}

#[test]
fn surface_biomes_favor_suitable_elevations_across_playable_regions() {
    use content::BIOMES;
    use pcore::types::BiomeId;

    let settings = normalize_settings(Some(&json!({
        "worldW": 18, "worldH": 14, "regions": 24, "landCoverage": 0.9,
        "coastFromSeed": false, "landlocked": 1.0, "rivers": 0,
    })));
    let (mut sites, mut selected, mut shuffled) = (0, 0.0, 0.0);
    for seed in 0..32 {
        let Ok(bp) = build_blueprint(hash_str(&format!("terrain-fit-{seed}")), &settings) else {
            continue;
        };
        let surface = bp
            .ctx
            .stacks
            .iter()
            .find(|s| s.kind == DimKind::Overworld)
            .unwrap();
        let regions: Vec<_> = surface
            .regions
            .iter()
            .filter_map(|r| {
                let biome = BIOMES
                    .iter()
                    .find(|b| b.id == r.biome && b.id != BiomeId::Plains)?;
                Some((r.elev, biome))
            })
            .collect();
        for &(elev, biome) in &regions {
            let gap = |e: f64| {
                biome
                    .elev
                    .iter()
                    .map(|preferred| (e - preferred).abs())
                    .fold(f64::INFINITY, f64::min)
            };
            selected += gap(elev);
            shuffled += regions.iter().map(|&(e, _)| gap(e)).sum::<f64>() / regions.len() as f64;
            sites += 1;
        }
    }
    assert!(
        sites > 100 && selected < 0.85 * shuffled,
        "{sites} sites, selected {selected}, shuffled expectation {shuffled}"
    );
}

#[test]
fn cave_floors_track_the_land_over_their_footprint_with_local_variation() {
    // Smaller playable maps let this exercise many portal positions and region partitions.
    let settings = normalize_settings(Some(&json!({
        "worldW": 14, "worldH": 10, "regions": 16, "landCoverage": 0.9,
        "underworld": true, "underworldSize": 45, "underworldRegions": 8, "sky": false,
        "coastFromSeed": false, "landlocked": 1.0,
    })));
    let (mut samples, mut aligned, mut higher, mut lower) = (0, 0, 0, 0);
    let (mut high_n, mut high_sum, mut low_n, mut low_sum) = (0, 0, 0, 0);
    for seed in 0..64 {
        // A blueprint can legitimately be rejected before the game tries the next attempt.
        let Ok(bp) = build_blueprint(hash_str(&format!("ground-below-{seed}")), &settings) else {
            continue;
        };
        let surface = bp
            .ctx
            .stacks
            .iter()
            .find(|s| s.kind == DimKind::Overworld)
            .unwrap();
        let Some(caves) = bp.ctx.stacks.iter().find(|s| s.kind == DimKind::Underworld) else {
            continue;
        };
        for (i, screens) in caves.part.regions.iter().enumerate() {
            let sum: f64 = screens
                .iter()
                .map(|&sc| {
                    let r = surface.part.cell[sc];
                    if r >= 0 {
                        surface.regions[r as usize].elev - 1.0
                    } else if surface.fill.as_ref().unwrap().kind[sc] == FILL::RANGE {
                        3.0
                    } else {
                        0.0
                    }
                })
                .sum();
            let above = (sum / screens.len() as f64).round() as i32;
            let floor = caves.regions[i].elev as i32;
            samples += 1;
            aligned += i32::from((above - floor).abs() <= 1);
            higher += i32::from(floor > above);
            lower += i32::from(floor < above);
            if above >= 2 {
                high_n += 1;
                high_sum += floor;
            }
            if above <= 1 {
                low_n += 1;
                low_sum += floor;
            }
        }
        for border in &caves.part.adj {
            assert!((caves.regions[border.a].elev - caves.regions[border.b].elev).abs() <= 1.0);
        }
    }
    assert!(
        samples >= 100 && high_n > 10 && low_n > 10,
        "samples {samples}, uplands {high_n}, lowlands {low_n}"
    );
    assert!(aligned * 100 >= 95 * samples && higher > 0 && lower > 0);
    // Compare the average cave level under high ground with that under low ground.
    assert!((high_sum * low_n - low_sum * high_n) * 2 > high_n * low_n);
}

#[test]
fn disabling_relief_keeps_region_floors_flat() {
    for (cliffs, cave_heights) in [(false, true), (true, false)] {
        let settings = normalize_settings(Some(&json!({
            "cliffs": cliffs, "caveHeights": cave_heights, "underworld": true,
            "worldW": 12, "worldH": 9, "regions": 10,
        })));
        let mut found_caves = false;
        for seed in 0..8 {
            let Ok(bp) = build_blueprint(seed, &settings) else {
                continue;
            };
            for stack in &bp.ctx.stacks {
                if stack.kind == DimKind::Underworld {
                    assert!(stack.regions.iter().all(|r| r.elev == 0.0));
                    found_caves = true;
                } else if stack.kind == DimKind::Overworld && !cliffs {
                    assert!(stack.regions.iter().all(|r| r.elev == 1.0));
                }
            }
        }
        assert!(found_caves);
    }
}
