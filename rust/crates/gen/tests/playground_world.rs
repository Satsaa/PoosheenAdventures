//! Exercise the real world entry point, including binary transport of its
//! tile recipes. Fixture pixels come from the approved JS playground and
//! can be regenerated with `node parity/playground-terrain.mjs`. Since a world's biomes are evened
//! out (`geography::regions::balance`, which the playground does not do), the 24 samples on tiles
//! whose biome, or a neighbour's, the balance changed hold the Rust bake's checksums; regenerating
//! from the playground brings its own biomes back for those. The same holds for the world's own
//! water rules (`pterrain::Options::waters`: lakes at the courses' ends, small pools dried up, whole
//! waterfall faces, rocks in rocky water), which the playground does not have: the samples hold the
//! Rust bake's checksums (rewritten when those rules came in: 11 samples' pixels and 44 samples'
//! Regions view, whose region colours follow the regions the lakes reshaped), and the geography
//! below is compared with the rules off.
use canon::serde_json::Value;
use pcore::types::DimKind;

fn checksum(pixels: &[u8]) -> u32 {
    pixels.iter().fold(2166136261, |h, byte| {
        (h ^ u32::from(*byte)).wrapping_mul(16777619)
    })
}

#[test]
fn shipped_world_matches_the_playground_tile_bakes() {
    let reference: Value =
        canon::serde_json::from_str(include_str!("data/playground-terrain.json")).unwrap();
    let seed = reference["seed"].as_str().unwrap();
    let world = gen::index::generate_world(seed, None).expect("playable default world");
    assert!(
        world.ok,
        "{:?}",
        world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
    );
    let over = world
        .dims
        .iter()
        .find(|d| d.kind == DimKind::Overworld)
        .unwrap();
    assert_eq!((over.w, over.h), (176, 132));
    let payload = over
        .terrain_tiles
        .as_ref()
        .expect("overworld owns native terrain recipes");
    let layer = pterrain::art::Layer::decode(payload).expect("valid encoded tile layer");
    let at = |x, y| layer.tile_id(y * over.w + x);
    for y in 88..=90 {
        for x in 68..=74 {
            assert_eq!(layer.surface_current()[y * over.w + x], 3, "the current runs south on both banks at {x},{y}");
        }
    }
    let directions = layer.fall_directions();
    assert_eq!(directions[98 * over.w + 71], 3, "the side step on the west bank belongs to the south-facing sheet");
    use pterrain::art::info;
    for size in [16, 32, 64, 128] {
        let classes = |x, y| layer.bake_tile_info(at(x, y), size, 3).1.as_chunks::<2>().0.iter().map(|p| p[1] >> 5).collect::<Vec<_>>();
        let outer = classes(71, 95);
        let edge: Vec<_> = outer.chunks_exact(size).map(|row| row.iter().position(|&c| c == info::FALLS).unwrap()).collect();
        assert!(edge.iter().max() > edge.iter().min(), "irregular exposed bank at {size}px");
        assert!(edge.into_iter().all(|x| x < size / 4));
        assert!(classes(72, 95).iter().all(|&c| c == info::FALLS), "the fringe stops at the rock");
        // A four-lane face tapers to three as it meets the diagonal west bank.
        // Measure the baked material, including the adjoining dry tile.
        let mut west = Vec::new();
        for y in 98..=99 {
            let lanes = [classes(71, y), classes(72, y), classes(73, y)];
            for row in 0..size {
                west.push(lanes.iter().flat_map(|lane| &lane[row*size..(row+1)*size])
                    .position(|&m| m == info::FALLS).expect("a connected sheet"));
            }
        }
        assert!(west[0] < size / 4 && *west.last().unwrap() >= size, "one lane narrows at {size}px");
        assert!(west.windows(2).all(|p| p[0].abs_diff(p[1]) <= 3), "west bank has a square notch at {size}px: {west:?}");
        for x in 72..=74 {
            let foot = classes(x, 100);
            let center = size / 2;
            assert_eq!(foot[center], info::IMPACT, "each lane meets foam at its foot");
            assert_ne!(foot[size * size / 2 + center], info::IMPACT);
        }
    }
    // Natural routes are cut after the playground's terrain has been generated.
    // Verify their footprint independently against collision, and compare the
    // raw pixels at those sites before gameplay puts stairs on them.
    let native = gen::landscape::native::Native::generate(
        pcore::rng::hash_str(seed), &pcore::settings::default_settings(),
    );
    let natural = pterrain::art::Layer::decode(&native.into_art()).unwrap();
    let mut expected = natural.clone();
    let open: Vec<_> = over.ground.iter().zip(over.solid.iter())
        .map(|(&g, &s)| g == content::T::STAIRS && s == 0).collect();
    expected.apply_stairs(&open);
    for probe in reference["samples"].as_array().unwrap() {
        let x = probe["x"].as_u64().unwrap() as usize;
        let y = probe["y"].as_u64().unwrap() as usize;
        let i = y * over.w + x;
        let shipped = layer.recipe(layer.tile_id(i));
        assert_eq!(shipped, expected.recipe(expected.tile_id(i)), "unexpected change to shipped terrain at ({x},{y})");
        let sampled = if shipped.stairs.is_none() { &layer } else { &natural };
        let id = sampled.tile_id(i);
        for (name, view) in [("Regions", pterrain::art::View::Regions), ("Rivers", pterrain::art::View::Rivers)] {
            let rgba = sampled.bake_view(id, 16, 0, view);
            assert_eq!(u64::from(checksum(&rgba)), probe["inspection"][name].as_u64().unwrap(), "{name} at ({x},{y})");
        }
        for (r, size) in [16, 32, 64, 128].into_iter().enumerate() {
            for mode in 0..=3 {
                let pixels = sampled.bake_tile(id, size, mode);
                assert_eq!(pixels.len(), size * size * 4);
                assert_eq!(
                    u64::from(checksum(&pixels)),
                    probe["pixels"][r][usize::from(mode)].as_u64().unwrap(),
                    "{} at ({x},{y}), {size}px, blend {mode}",
                    probe["name"]
                );
            }
        }
    }
}

#[test]
fn geometry_and_geography_match_the_reference_before_placing_world_content() {
    let reference: Value =
        canon::serde_json::from_str(include_str!("data/playground-terrain.json")).unwrap();
    let seed = pcore::rng::hash_str(reference["seed"].as_str().unwrap());
    let options = pterrain::Options { waters: false, ..pterrain::Options::from_settings(&pcore::settings::default_settings()) };
    let scene = pterrain::contour::generate(seed, 176, 132, &options);
    let sectors = pterrain::geometry::compile(&scene)
        .iter()
        .map(|t| t.sectors)
        .collect::<Vec<_>>();
    let map = pterrain::geography::generate(seed, &scene, &sectors, &options);
    let region_bytes: Vec<u8> = map
        .region
        .iter()
        .map(|&r| u8::try_from(r).unwrap())
        .collect();
    assert_eq!(
        u64::from(checksum(&map.water)),
        reference["water"].as_u64().unwrap()
    );
    assert_eq!(
        u64::from(checksum(&region_bytes)),
        reference["regions"].as_u64().unwrap()
    );
}
