//! Pixel parity with the playground's JS baker. The fixtures hold FNV-1a hashes
//! of every texture the JS draws (per cell, bake size and blend mode, and on
//! generated maps the Regions and Rivers views); remake
//! them with `node rust/crates/terrain/tests/fixtures/make.mjs`, which also
//! prints one texture's bytes (`dump <case> <x> <y> <size> <mode>`).
use pterrain::art::{bake_ground, is_water, Layer, View, LAND_START};
use pterrain::geometry::{compile_with, Ground, Tile};
use pterrain::{Contour, Scene};
use serde_json::Value;
use std::collections::HashMap;

const MODES: [&str; 6] = ["off", "bottom", "top", "both", "Regions", "Rivers"];

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()
}

fn points(v: &Value) -> Vec<[i32; 2]> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let p = ints(p);
            [p[0] as i32, p[1] as i32]
        })
        .collect()
}

fn scene(f: &Value) -> (Scene, Ground) {
    let contours = f["contours"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| Contour {
            level: c["level"].as_i64().unwrap() as i32,
            hole: c["hole"].as_bool().unwrap(),
            closed: c["closed"].as_bool().unwrap(),
            toe: points(&c["toe"]),
            crest: points(&c["crest"]),
        })
        .collect();
    let low = if f["low"] == "sand" { Ground::Sand } else { Ground::Grass };
    (Scene { w: f["w"].as_u64().unwrap() as usize, h: f["h"].as_u64().unwrap() as usize, contours, local_terraces: false }, low)
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    h as u64
}

/// Compares every cell's textures; `bake(cell, size, blend)` with a cache key.
/// `modes`: 4 (the blends) or 6 (also the Regions and Rivers views, as 4 and 5).
/// `own(cell)`: the cell is drawn by the world's own art, which the playground does not have.
#[allow(clippy::too_many_arguments)]
fn check(
    name: &str,
    f: &Value,
    w: usize,
    modes: u8,
    own: impl Fn(usize) -> bool,
    mut key: impl FnMut(usize) -> usize,
    mut bake: impl FnMut(usize, usize, u8) -> Vec<u8>,
) {
    let sizes: Vec<usize> = ints(&f["sizes"]).into_iter().map(|s| s as usize).collect();
    let mut cache: HashMap<(usize, usize, u8), u64> = HashMap::new();
    let mut bad = Vec::new();
    for (i, row) in f["hashes"].as_array().unwrap().iter().enumerate() {
        if own(i) {
            continue;
        }
        let expected = ints(row);
        let mut k = 0;
        for &size in &sizes {
            for blend in 0..modes {
                let id = key(i);
                let got = *cache.entry((id, size, blend)).or_insert_with(|| {
                    let pixels = bake(i, size, blend);
                    assert_eq!(pixels.len(), size * size * 4);
                    fnv(&pixels)
                });
                if got != expected[k] as u64 {
                    bad.push(format!("{name} {} {} {size} {}", i % w, i / w, MODES[blend as usize]));
                }
                k += 1;
            }
        }
    }
    assert!(bad.is_empty(), "{} textures differ, first: {:?}", bad.len(), &bad[..bad.len().min(12)]);
}

fn structure(t: &Tile) -> Value {
    let sectors: Vec<Value> = t
        .sectors
        .iter()
        .map(|s| {
            if s.wall {
                serde_json::json!([1, s.level, s.nx, s.ny, s.offset, s.depth, s.joined_top as i32, s.joined_bottom as i32])
            } else {
                serde_json::json!([0, s.level, 0, 0, 0, 0, 0, 0])
            }
        })
        .collect();
    let contacts: Vec<Value> = t.contacts.iter().map(|c| serde_json::json!([c.axis, c.line, c.slope, c.level, c.lo, c.hi])).collect();
    let borders: Vec<Value> =
        t.borders.iter().map(|e| serde_json::json!([e.ax, e.ay, e.dx, e.dy, e.top as i32, e.level, (e.material == Ground::Grass) as i32])).collect();
    serde_json::json!({"sectors": sectors, "low": if t.low == Ground::Grass {"grass"} else {"sand"}, "variant": t.variant, "corners": t.corners, "contacts": contacts, "borders": borders})
}

fn same_numbers(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_numbers(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_numbers(v, w))),
        _ => a == b,
    }
}

fn hand(name: &str) {
    let f = fixture(name);
    let (scene, low) = scene(&f);
    let tiles = compile_with(&scene, low);
    assert_eq!(tiles.len(), scene.w * scene.h);
    for (i, (t, expected)) in tiles.iter().zip(f["tiles"].as_array().unwrap()).enumerate() {
        let got = structure(t);
        assert!(same_numbers(&got, expected), "{name} tile {},{}:\n rust {got}\n   js {expected}", i % scene.w, i / scene.w);
    }
    check(name, &f, scene.w, 4, |_| false, |i| i, |i, size, blend| bake_ground(&tiles[i], size, blend));
}

fn generated(name: &str) -> Layer {
    let f = fixture(name);
    let (scene, _) = scene(&f);
    let (w, h) = (scene.w, scene.h);
    let col = |k: &str| ints(&f[k]);
    let water: Vec<u8> = col("water").into_iter().map(|v| v as u8).collect();
    let flow: Vec<i32> = col("flow").into_iter().map(|v| v as i32).collect();
    let basin: Vec<u8> = col("basinFloor").into_iter().map(|v| v as u8).collect();
    let biome: Vec<u8> = col("biome").into_iter().map(|v| v as u8).collect();
    let regions: Vec<usize> = col("regions").into_iter().map(|v| v as usize).collect();
    let built = Layer::new(w, h, pterrain::geometry::compile(&scene), &water, &flow, &basin, &biome, &regions);
    let bytes = built.encode();
    let layer = Layer::decode(&bytes).unwrap();
    assert_eq!(layer, built);
    eprintln!("{name}: {}x{h}, {} recipes, {} bytes", w, layer.recipes(), bytes.len());
    // The world draws rocky water with real rocks, foam at their foot and rocks reaching over the
    // tile's edge, and blocks the odd waterfall tile with a boulder (`content::waters::BOULDERS`);
    // the playground draws neither. Those cells are checked by the art's own tests.
    let rocky = |i: usize| {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        (-2..=2).any(|dy| {
            (-2..=2).any(|dx| {
                let (u, v) = (x + dx, y + dy);
                u >= 0 && v >= 0 && (u as usize) < w && (v as usize) < h && water[v as usize * w + u as usize] == pterrain::geography::water::ROCKS
            })
        })
    };
    let own = |i: usize| rocky(i) || layer.recipe(layer.tile_id(i)).art.boulder;
    check(
        name,
        &f,
        w,
        6,
        own,
        |i| layer.tile_id(i),
        |i, size, mode| match mode {
            4 => layer.bake_view(layer.tile_id(i), size, 3, View::Regions),
            5 => layer.bake_view(layer.tile_id(i), size, 3, View::Rivers),
            blend => layer.bake_tile(layer.tile_id(i), size, blend),
        },
    );
    // what the inspection overlays read: the material at a cell's centre and the ground's height
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..w * h {
        let m = layer.material(i);
        assert_eq!(is_water(m), water[i] != 0, "{name}: tile {i} material {m}");
        assert_eq!(m, if water[i] != 0 { water[i] } else { LAND_START + biome[i] }, "{name}: tile {i}");
        let levels = layer.recipe(layer.tile_id(i)).tile.sectors.map(|s| s.level);
        let (min, max) = (*levels.iter().min().unwrap() as f64, *levels.iter().max().unwrap() as f64);
        for (u, v) in [(0.5, 0.5), (0.01, 0.01), (0.99, 0.5), (0.5, 0.99)] {
            let z = layer.height_at(i, u, v);
            assert!(z >= min - 1.0 && z <= max, "{name}: tile {i} height {z} at ({u}, {v}) outside {min}-1..{max}");
            (lo, hi) = (lo.min(z), hi.max(z));
        }
    }
    assert!(hi - lo >= 2.0, "{name}: heights {lo}..{hi}");
    layer
}

/// Every id is used, and what is not a layer is refused.
#[test]
fn layer_ids_are_dense_and_bad_bytes_are_refused() {
    let layer = generated("seed-flanks");
    let mut used = vec![false; layer.recipes()];
    for i in 0..layer.w() * layer.h() {
        used[layer.tile_id(i)] = true;
    }
    assert!(used.iter().all(|&u| u));
    let bytes = layer.encode();
    assert!(Layer::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(Layer::decode(&[bytes.as_slice(), &[0]].concat()).is_err());
    assert!(Layer::decode(b"PNG\0").is_err());
    assert!(Layer::decode(&bytes[..bytes.len() / 2]).is_err());
    let start = std::time::Instant::now();
    let n = layer.recipes().min(500);
    for id in 0..n {
        assert!(layer.bake_tile(id, 32, 3).chunks(4).all(|p| p[3] == 255));
    }
    eprintln!("32 px, both lips: {:.3} ms a tile", start.elapsed().as_secs_f64() * 1e3 / n as f64);
}

#[test]
fn isolated_rise() {
    hand("rise");
}
#[test]
fn winding_cliff_on_sand() {
    hand("cliff");
}
#[test]
fn two_depth_mountain() {
    hand("mountain");
}
#[test]
fn terrace_wrap() {
    hand("terrace");
}
#[test]
fn generated_default_seed() {
    generated("seed-default");
}
#[test]
fn generated_flanks() {
    generated("seed-flanks");
}

/// The geography's regions travel beside the recipes: named, through the worker's overview, and
/// without a texture more; layers without them (PTL2, PTL3) still decode.
#[test]
fn geography_regions_survive_the_overview_and_add_no_textures() {
    let f = fixture("seed-flanks");
    let ids: Vec<usize> = ints(&f["regions"]).into_iter().map(|v| v as usize).collect();
    let built = generated("seed-flanks");
    let names: Vec<String> = (0..=*ids.iter().max().unwrap()).map(|k| format!("Region {k}")).collect();
    let mut layer = built.clone();
    layer.name_regions(names.clone());
    assert_eq!(layer.recipes(), built.recipes());
    let plain = layer.encode();
    assert!(plain.starts_with(b"PTL4"));
    assert_eq!(Layer::decode(&plain).unwrap(), layer);
    layer.prepare_overview();
    let data = layer.encode();
    let back = Layer::decode(&data).unwrap();
    assert_eq!(back, layer);
    assert!(matches!(back.overview_tiles(4, 3), std::borrow::Cow::Borrowed(_)));
    assert_eq!(back.recipes(), built.recipes());
    for (i, &k) in ids.iter().enumerate() {
        assert_eq!(back.region(i), Some((k, Some(names[k].as_str()))));
    }
    // corrupt region tails are refused
    assert!(Layer::decode(&plain[..plain.len() - 1]).is_err());
    assert!(Layer::decode(&[plain.as_slice(), &[7]].concat()).is_err());
    // the older forms
    let mut legacy = back.clone();
    legacy.clear_regions();
    let ptl3 = legacy.encode();
    assert!(ptl3.starts_with(b"PTL3"));
    let old = Layer::decode(&ptl3).unwrap();
    assert_eq!((old.region(0), old.recipes()), (None, built.recipes()));
    let mut bare = built.clone();
    bare.clear_regions();
    assert!(bare.encode().starts_with(b"PTL2"));
    eprintln!("seed-flanks: {} regions in {} bytes", names.len(), plain.len() - bare.encode().len());
    assert_eq!(Layer::decode(&bare.encode()).unwrap(), bare);
}

#[test]
fn generation_worker_hands_over_filtered_full_resolution_preview_pixels() {
    let mut layer = generated("seed-default");
    let id = layer.tile_id(91 * layer.w() + 42);
    let tile = layer.bake_tile(id, 16, 3);
    layer.prepare_overview();
    let data = layer.encode();
    assert!(Layer::decode(&data[..data.len() - 3]).is_err());
    let back = Layer::decode(&data).unwrap();
    let preview = back.overview_tiles(4, 3);
    assert!(matches!(preview, std::borrow::Cow::Borrowed(_)));
    for y in 0..4 {
        for x in 0..4 {
            for c in 0..3 {
                let mut sum = 0u32;
                for v in 0..4 {
                    for u in 0..4 {
                        sum += u32::from(tile[((4 * y + v) * 16 + 4 * x + u) * 4 + c]);
                    }
                }
                assert_eq!(preview[id * 16 + y * 4 + x][c], ((sum + 8) / 16) as u8);
            }
        }
    }
}

/// What each texel is, for lighting, beside the same pixels: a floor at its level, a cliff face rising
/// from its toe to its crest across the texels as drawn (never a whole tile at one height), and water
/// where the art paints it.
#[test]
fn texel_info_follows_the_drawn_landform() {
    use pterrain::art::info;
    let layer = generated("seed-default");
    let (size, mut faces, mut rising, mut wet, mut falls) = (32, 0, 0, 0, 0);
    let (mut plunges, mut rapids) = (0, 0);
    for id in 0..layer.recipes() {
        let (px, bytes) = layer.bake_tile_info(id, size, 3);
        assert_eq!(px, layer.bake_tile(id, size, 3), "recipe {id}: the pixels are the plain bake's");
        assert_eq!(bytes.len(), size * size * 2);
        let tile = &layer.recipe(id).tile;
        let at = |x: usize, y: usize| info::decode([bytes[2 * (y * size + x)], bytes[2 * (y * size + x) + 1]]);
        let (lo, hi) = (tile.sectors.iter().map(|s| s.level - i32::from(s.wall)).min().unwrap(), tile.sectors.iter().map(|s| s.level).max().unwrap());
        let mut seen = std::collections::BTreeSet::new();
        // boulders stand in rocky water and on the odd waterfall tile, reaching over the tile's edge
        let art = layer.recipe(id).art;
        let stones = art.boulder || art.edges.contains(&pterrain::geography::water::ROCKS);
        for y in 0..size {
            for x in 0..size {
                let (class, height) = at(x, y);
                assert!(class <= info::IMPACT);
                if class == info::IMPACT {
                    assert!(art.impact != 0 || stones, "recipe {id}: foam needs an incoming drop or a boulder");
                    plunges += 1;
                }
                rapids += usize::from(class == info::RAPIDS);
                assert!(height >= lo as f64 - 1e-9 && height <= hi as f64 + 1e-9, "recipe {id} texel {x},{y}: {height} outside {lo}..{hi}");
                seen.insert((height * 32.0) as i32);
                wet += usize::from(class != info::GROUND);
                falls += usize::from(class == info::FALLS);
                // the height is the drawn surface's, sector by sector
                let h = layer_height(tile, (x as f64 + 0.5) / size as f64, (y as f64 + 0.5) / size as f64);
                if class == info::GROUND {
                    assert!((height - h).abs() <= 0.5 / 32.0 + 1e-9, "recipe {id} texel {x},{y}: {height} vs {h}");
                }
            }
        }
        if tile.sectors.iter().any(|s| s.wall) {
            faces += 1;
            rising += usize::from(seen.len() > 8);
        }
    }
    assert!(faces > 0 && rising * 2 > faces, "most faces rise across many heights ({rising} of {faces})");
    assert!(rapids > 0 && plunges > 0, "rapids and plunge pixels have distinct materials");
    assert!(wet > 0 && falls > 0, "water ({wet} texels) and falls ({falls}) are in the info");
}

fn layer_height(tile: &pterrain::geometry::Tile, u: f64, v: f64) -> f64 {
    let s = tile.sectors[if u >= v { if u + v >= 1.0 { 1 } else { 0 } } else if u + v >= 1.0 { 2 } else { 3 }];
    if s.wall {
        s.level as f64 - 1.0 + ((s.offset as f64 + s.nx as f64 * u + s.ny as f64 * v) / s.depth as f64).clamp(0.0, 1.0)
    } else {
        s.level as f64
    }
}
