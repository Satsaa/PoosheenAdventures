//! Exercise the real world entry point, including binary transport of its
//! tile recipes. Fixture pixels come from the approved JS playground and
//! can be regenerated with `node parity/playground-terrain.mjs`.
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
    for probe in reference["samples"].as_array().unwrap() {
        let x = probe["x"].as_u64().unwrap() as usize;
        let y = probe["y"].as_u64().unwrap() as usize;
        let id = layer.tile_id(y * over.w + x);
        for (name, view) in [("Regions", pterrain::art::View::Regions), ("Rivers", pterrain::art::View::Rivers)] {
            let rgba = layer.bake_view(id, 16, 0, view);
            assert_eq!(u64::from(checksum(&rgba)), probe["inspection"][name].as_u64().unwrap(), "{name} at ({x},{y})");
        }
        for (r, size) in [16, 32, 64, 128].into_iter().enumerate() {
            for mode in 0..=3 {
                let pixels = layer.bake_tile(id, size, mode);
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
    let options = pterrain::Options::from_settings(&pcore::settings::default_settings());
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
