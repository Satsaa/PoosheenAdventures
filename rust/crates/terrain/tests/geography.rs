//! The geography port against the TS playground: each fixture holds a map's tile sectors and what
//! `makeWatershed` and `assignRegions` made of them (`fixtures/geography/capture.mjs` writes them).
use pterrain::geography::{generate, neighbours, Geography};
use pterrain::{Options, Scene, Sector};
use serde_json::Value;
use std::path::Path;

/// The inverse of the capture's `rle`.
fn unrle(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    if s.is_empty() {
        return out;
    }
    for token in s.split(',') {
        let (value, count) = token.split_once('*').unwrap_or((token, "1"));
        let value = u32::from_str_radix(value, 36).unwrap();
        out.extend(std::iter::repeat_n(value, usize::from_str_radix(count, 36).unwrap()));
    }
    out
}

/// FNV-1a over the bytes of the floats, as the capture hashes the TS's `Float32Array`.
fn fnv(values: &[f32]) -> u32 {
    values.iter().flat_map(|v| v.to_le_bytes()).fold(0x811c9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16777619))
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()
}

struct Case {
    name: String,
    hash: u32,
    scene: Scene,
    sectors: Vec<[Sector; 4]>,
    options: Options,
    expected: Value,
}

fn load(path: &Path) -> Case {
    let json: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sector = |row: &Value| {
        let r = ints(row);
        Sector {
            wall: r[0] == 1,
            level: r[1] as i32,
            nx: r[2] as i32,
            ny: r[3] as i32,
            offset: r[4] as i32,
            depth: r[5] as i32,
            joined_top: r[6] == 1,
            joined_bottom: r[7] == 1,
        }
    };
    let palette: Vec<Sector> = json["sectors"].as_array().unwrap().iter().map(sector).collect();
    let quads: Vec<[Sector; 4]> = json["quads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            let q = ints(q);
            [0, 1, 2, 3].map(|k| palette[q[k] as usize])
        })
        .collect();
    let sectors = unrle(json["tiles"].as_str().unwrap()).into_iter().map(|q| quads[q as usize]).collect();
    let o = &json["options"];
    let options = Options {
        river_weight: o["riverWeight"].as_f64().unwrap(),
        sea_weight: o["seaWeight"].as_f64().unwrap(),
        regions: o["regions"].as_u64().unwrap() as usize,
        beach_weight: o["beachWeight"].as_f64().unwrap(),
        marsh_weight: o["marshWeight"].as_f64().unwrap(),
        ..Options::default()
    };
    let scene = Scene {
        w: json["w"].as_u64().unwrap() as usize,
        h: json["h"].as_u64().unwrap() as usize,
        contours: Vec::new(),
        local_terraces: json["local"].as_bool().unwrap(),
    };
    Case {
        name: json["name"].as_str().unwrap().to_string(),
        hash: json["hash"].as_u64().unwrap() as u32,
        scene,
        sectors,
        options,
        expected: json["expected"].clone(),
    }
}

fn cases() -> Vec<Case> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/geography");
    let mut paths: Vec<_> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    paths.sort();
    assert!(paths.len() >= 10, "the geography fixtures are missing");
    paths.iter().map(|p| load(p)).collect()
}

/// Fails at the first tile that differs, naming it.
fn same(case: &str, what: &str, got: &[u32], want: &[u32], w: usize) {
    assert_eq!(got.len(), want.len(), "{case}: {what} length");
    if let Some(i) = (0..got.len()).find(|&i| got[i] != want[i]) {
        panic!("{case}: {what} differs first at tile {i} ({}, {}): rust {} ts {}", i % w, i / w, got[i], want[i]);
    }
}

fn check(case: &Case, g: &Geography) {
    let (e, w, n, name) = (&case.expected, case.scene.w, case.scene.w * case.scene.h, case.name.as_str());
    let routes: Vec<Vec<i64>> = g
        .shelves
        .routes
        .iter()
        .map(|r| std::iter::once(i64::from(r.level)).chain(r.path.iter().map(|&i| i as i64)).collect())
        .collect();
    let want_routes: Vec<Vec<i64>> = e["routes"].as_array().unwrap().iter().map(ints).collect();
    assert_eq!(routes, want_routes, "{name}: shelf routes");
    let mask: Vec<u32> = g.shelves.mask.iter().map(|&v| u32::from(v)).collect();
    same(name, "shelf mask", &mask, &unrle(e["shelfMask"].as_str().unwrap()), w);
    assert_eq!(fnv(&g.bed), e["bed"].as_u64().unwrap() as u32, "{name}: bed");
    let flat: Vec<u32> = g.flat.iter().map(|&f| u32::from(f)).collect();
    same(name, "flat", &flat, &unrle(e["flat"].as_str().unwrap()), w);
    let water: Vec<u32> = g.water.iter().map(|&v| u32::from(v)).collect();
    same(name, "water", &water, &unrle(e["water"].as_str().unwrap()), w);
    // the capture writes a flow as the side it leaves by (1 + its index in `neighbours`), 0 for none
    let flow: Vec<u32> = (0..n)
        .map(|i| match g.flow[i] {
            j if j < 0 => 0,
            j => 1 + neighbours(i, w, n).iter().position(|&k| k == j as isize).expect("a flow leads to a neighbour") as u32,
        })
        .collect();
    same(name, "flow", &flow, &unrle(e["flow"].as_str().unwrap()), w);
    let basin: Vec<u32> = g.basin_floor.iter().map(|&v| u32::from(v)).collect();
    same(name, "basin floor", &basin, &unrle(e["basinFloor"].as_str().unwrap()), w);
    let sources: Vec<i64> = g.sources.iter().map(|&i| i as i64).collect();
    assert_eq!(sources, ints(&e["sources"]), "{name}: sources");
    let region: Vec<u32> = g.region.iter().map(|&r| r as u32).collect();
    same(name, "region", &region, &unrle(e["region"].as_str().unwrap()), w);
    // Which biome each land region takes and its name no longer follow the playground: the draw is
    // evened out across the world (`regions::balance`) and named from the biome's name sets. A
    // biome on exactly the regions that had one there, and a name for every region.
    let has_biome: Vec<bool> = g.biomes.iter().map(Option::is_some).collect();
    let want_has_biome: Vec<bool> = e["biomes"].as_array().unwrap().iter().map(|b| b.is_string()).collect();
    assert_eq!(has_biome, want_has_biome, "{name}: regions with a biome");
    assert_eq!(g.names.len(), e["names"].as_array().unwrap().len(), "{name}: names");
    assert!(g.names.iter().all(|n| !n.is_empty()), "{name}: a region without a name");
    let mut sizes = vec![0i64; g.names.len()];
    for &r in &g.region {
        sizes[r] += 1;
    }
    assert_eq!(sizes, ints(&e["sizes"]), "{name}: region sizes");
}

#[test]
fn geography_matches_the_playground() {
    for case in cases() {
        let g = generate(case.hash, &case.scene, &case.sectors, &case.options);
        check(&case, &g);
    }
}

#[test]
fn the_same_seed_gives_the_same_geography() {
    for case in cases().into_iter().take(3) {
        let a = generate(case.hash, &case.scene, &case.sectors, &case.options);
        let b = generate(case.hash, &case.scene, &case.sectors, &case.options);
        assert_eq!(a.bed, b.bed);
        assert_eq!(a.water, b.water);
        assert_eq!(a.flow, b.flow);
        assert_eq!(a.region, b.region);
        assert_eq!(a.biomes, b.biomes);
        assert_eq!(a.names, b.names);
        assert_eq!(a.shelves, b.shelves);
    }
}
