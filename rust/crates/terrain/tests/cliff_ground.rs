use pterrain::art::{Layer, BLEND_BOTH, BLEND_OFF};
use pterrain::geometry::{compile, Ground, Tile};
use pterrain::{Contour, Scene, Sector};

fn layer(w: usize, h: usize, tiles: Vec<Tile>, biome: &[u8]) -> Layer {
    let n = w * h;
    Layer::new(
        w,
        h,
        tiles,
        &vec![0; n],
        &vec![-1; n],
        &vec![0; n],
        biome,
        &vec![0; n],
    )
}

#[test]
fn grass_meets_the_entire_foot_of_a_desert_cliff() {
    // All wall-cell centres are desert. Only the actual lower landing owns grass.
    let scene = Scene {
        w: 12,
        h: 10,
        local_terraces: false,
        contours: vec![Contour {
            level: 1,
            closed: true,
            hole: false,
            toe: vec![
                [4, 1],
                [7, 1],
                [9, 3],
                [9, 5],
                [7, 7],
                [4, 7],
                [2, 5],
                [2, 3],
            ],
            crest: vec![
                [4, 2],
                [7, 2],
                [8, 3],
                [8, 4],
                [7, 5],
                [4, 5],
                [3, 4],
                [3, 3],
            ],
        }],
    };
    let tiles = compile(&scene);
    let biome: Vec<_> = tiles
        .iter()
        .map(|t| {
            if t.sectors.iter().all(|s| s.lower()) {
                0
            } else {
                4
            }
        })
        .collect();
    let map = Layer::decode(&layer(scene.w, scene.h, tiles, &biome).encode()).unwrap();
    for size in [16, 32, 64, 128] {
        let mut slopes = std::collections::BTreeSet::new();
        for row in 5..=7 {
            for x in 1..=9 {
                let id = map.tile_id(row * scene.w + x);
                let tile = &map.recipe(id).tile;
                let ground = map.bake_tile(id, size, BLEND_OFF);
                let blend = map.bake_tile(id, size, pterrain::art::BLEND_BOTTOM);
                for y in 0..size {
                    for x in 0..size {
                        let sector = match (x >= y, x + y + 1 >= size) {
                            (true, false) => 0,
                            (true, true) => 1,
                            (false, true) => 2,
                            (false, false) => 3,
                        };
                        let s = tile.sectors[sector];
                        let i = (y * size + x) * 4;
                        if s.lower() || (s.wall && ground[i..i + 3] != blend[i..i + 3]) {
                            assert!(
                                blend[i + 1] > blend[i],
                                "sand leaked onto grass at {size}px, row {row}, ({x},{y})"
                            );
                            if s.wall {
                                slopes.insert(s.nx);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(
            slopes,
            [-1, 0, 1].into_iter().collect(),
            "both diagonal toes and the straight run"
        );
    }
}

#[test]
fn every_tread_in_an_angled_flight_uses_the_same_axis_even_across_a_turn() {
    for nx in [-1, 1] {
        let diagonal = Sector {
            wall: true,
            nx,
            ny: -1,
            offset: 1,
            depth: 2,
            level: 1,
            ..Sector::default()
        };
        let straight = Sector { nx: 0, ..diagonal };
        let tile = |sectors| Tile {
            sectors,
            low: Ground::Sand,
            variant: 0,
            corners: 0,
            contacts: vec![],
            borders: vec![],
        };
        let tiles = vec![
            tile([diagonal; 4]),
            tile([straight, straight, diagonal, diagonal]),
            tile([Sector::default(); 4]),
        ];
        let mut map = layer(3, 1, tiles, &[4; 3]);
        let rock = map.clone();
        map.apply_stairs(&[true; 3]);
        let map = Layer::decode(&map.encode()).unwrap();
        for col in 0..3 {
            let id = map.tile_id(col);
            assert_eq!(map.recipe(id).stairs, Some((nx, -1)));
            for size in [16, 32, 64, 128] {
                let (steps, heights) = map.bake_tile_info(id, size, BLEND_BOTH);
                let (base, old_heights) = rock.bake_tile_info(rock.tile_id(col), size, BLEND_BOTH);
                assert_eq!(heights, old_heights);
                let finish = content::stairs::finish(content::BiomeId::Desert);
                for y in 0..size {
                    for x in 0..size {
                        let p = 4 * (y * size + x);
                        let u = (col as f64 + (x as f64 + 0.5) / size as f64) * 16.;
                        let v = (y as f64 + 0.5) / size as f64 * 16.;
                        let grain = (f64::from(base[p] % 9) - 4.) * 0.7;
                        let expected =
                            finish.texel(-u - f64::from(nx) * v, f64::from(nx) * u - v, grain);
                        assert_eq!(
                            steps[p..p + 3],
                            expected,
                            "flight {nx}, tile {col}, {size}px ({x},{y})"
                        );
                    }
                }
            }
        }
    }
}
