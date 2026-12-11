//! scratch (not committed): the shipped world's sample checksums, as playground_world computes them
use canon::serde_json::{self, Value};
use pcore::types::DimKind;

fn checksum(pixels: &[u8]) -> u32 {
    pixels.iter().fold(2166136261, |h, byte| (h ^ u32::from(*byte)).wrapping_mul(16777619))
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut reference: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let seed = reference["seed"].as_str().unwrap().to_string();
    let world = gen::index::generate_world(&seed, None).unwrap();
    let over = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
    let layer = pterrain::art::Layer::decode(over.terrain_tiles.as_ref().unwrap()).unwrap();
    let native = gen::landscape::native::Native::generate(pcore::rng::hash_str(&seed), &pcore::settings::default_settings());
    let natural = pterrain::art::Layer::decode(&native.into_art()).unwrap();
    let mut changed = Vec::new();
    for probe in reference["samples"].as_array_mut().unwrap() {
        let x = probe["x"].as_u64().unwrap() as usize;
        let y = probe["y"].as_u64().unwrap() as usize;
        let i = y * over.w + x;
        let shipped = layer.recipe(layer.tile_id(i));
        let sampled = if shipped.stairs.is_none() { &layer } else { &natural };
        let id = sampled.tile_id(i);
        let before = probe.clone();
        for (name, view) in [("Regions", pterrain::art::View::Regions), ("Rivers", pterrain::art::View::Rivers)] {
            probe["inspection"][name] = Value::from(u64::from(checksum(&sampled.bake_view(id, 16, 0, view))));
        }
        for (r, size) in [16, 32, 64, 128].into_iter().enumerate() {
            for mode in 0..=3u8 {
                probe["pixels"][r][usize::from(mode)] = Value::from(u64::from(checksum(&sampled.bake_tile(id, size, mode))));
            }
        }
        if *probe != before {
            changed.push(format!("{} ({x},{y})", probe["name"].as_str().unwrap()));
        }
    }
    eprintln!("{} samples changed: {:?}", changed.len(), changed);
    std::fs::write(&path, serde_json::to_string(&reference).unwrap()).unwrap();
}
