use canon::serde_json::json;
use gen::logic::build_blueprint;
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
fn gentle_surface_relief_and_cave_heights_are_independent() {
    // Surface relief controls hill height. Cave heights independently controls
    // whether underground regions inherit elevation from the rock bed.
    // (gentle relief means fewer and lower cliff steps across the surface, not lower ground)
    let mut surface_steps = [0i64; 2];
    for (mode, (cliffs, cave_heights)) in [(false, true), (true, false)].into_iter().enumerate() {
        let settings = normalize_settings(Some(&json!({
            "cliffs": cliffs, "caveHeights": cave_heights, "underworld": true,
            "worldW": 12, "worldH": 9, "regions": 10,
        })));
        let mut surface = Vec::new();
        let mut caves = Vec::new();
        for seed in 0..8 {
            let Ok(bp) = build_blueprint(seed, &settings) else {
                continue;
            };
            let t = gen::landscape::native::Native::generate(seed, &settings);
            let elev = t.elev();
            for i in (0..t.w * t.h).filter(|i| i % t.w + 1 < t.w) {
                surface_steps[mode] += i64::from((elev[i] - elev[i + 1]).abs());
            }
            for stack in &bp.ctx.stacks {
                match stack.kind {
                    DimKind::Overworld => surface.extend(stack.regions.iter().map(|r| r.elev)),
                    DimKind::Underworld => caves.extend(stack.regions.iter().map(|r| r.elev)),
                    _ => {}
                }
            }
        }
        assert!(surface.len() > 8 && !caves.is_empty());
        assert!(surface.iter().any(|&z| z != surface[0]), "surface regions lost their relief");
        if cave_heights {
            assert!(caves.iter().any(|&z| z > 0.), "gentler hills erased all cave elevations");
        } else {
            assert!(caves.iter().all(|&z| z == 0.));
        }
    }
    assert!(surface_steps[0] < surface_steps[1], "gentle vs full relief {surface_steps:?}");
}
