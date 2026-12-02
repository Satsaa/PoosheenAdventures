//! Test-only cliff tiles. POOSHEEN_WALL_TURN_DIR exports the map and its tile sheet.
use crate::ground::ground_tile;
use content::T;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

use super::strata::*;

const IDS: &[u8] = b"V<>JjAMBEKLTF";
const MAP: [&[u8; 8]; 13] = [
    b"...V++++",
    b"...V++++",
    b"..<>++++",
    b"..V+++++",
    b"..V+++++",
    b"..V+++++",
    b"..V+++++",
    b"..JA++++",
    b"..jMA+++",
    b"...BME++",
    b"....BKTT",
    b".....LFF",
    b"........",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pixel {
    Low,
    Rock([u8; 3]),
    High,
}
struct Cell {
    pixels: Vec<Pixel>,
}

// Signed colour changes at a chipped ledge are drawn in native tile space.
fn distance_to_line(line: Path16, x: f64, y: f64) -> f64 {
    line.windows(2)
        .map(|p| {
            let (ax, ay) = (f64::from(p[0].0), f64::from(p[0].1));
            let (dx, dy) = (f64::from(p[1].0 - p[0].0), f64::from(p[1].1 - p[0].1));
            let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            (x - ax - along * dx).hypot(y - ay - along * dy)
        })
        .fold(f64::INFINITY, f64::min)
}
fn cell(id: u8, scale: usize) -> Cell {
    let (paths, ox, oy, cap): (&[Path16], i16, i16, &[Point]) = match id {
        b'V' => (&SIDE, 0, 0, &[(16, 16), (16, 0)]),
        b'<' | b'>' => (&JOG, if id == b'<' { 0 } else { 16 }, 0, &[(32, 16), (32, 0)]),
        b'J' | b'j' => (&SIDE_END, 0, if id == b'J' { 0 } else { 16 }, &[(16, 0)]),
        b'A' | b'M' | b'B' => (
            &DIAGONAL,
            0,
            match id {
                b'A' => 0,
                b'M' => 16,
                _ => 32,
            },
            &[(16, 0), (0, 0)],
        ),
        b'E' | b'K' | b'L' => (
            &SOUTH_END,
            0,
            match id {
                b'E' => 0,
                b'K' => 16,
                _ => 32,
            },
            &[(16, 0), (0, 0)],
        ),
        b'T' | b'F' => (&SOUTH, 0, if id == b'T' { 0 } else { 16 }, &[(16, 0), (0, 0)]),
        _ => panic!("unknown cliff tile {}", id as char),
    };
    let shapes: Vec<Vec<Point>> = paths
        .iter()
        .map(|p| p.iter().chain(cap).map(|&(x, y)| (x - ox, y - oy)).collect())
        .collect();
    let n = 16 * scale;
    let mut pixels = Vec::with_capacity(n * n);
    for v in 0..n {
        for u in 0..n {
            let (x, y) = ((u as f64 + 0.5) / scale as f64, (v as f64 + 0.5) / scale as f64);
            let layer = shapes.iter().rposition(|poly| inside(poly, x, y));
            pixels.push(match layer {
                None => Pixel::Low,
                Some(8) => Pixel::High,
                Some(layer) => {
                    let mut k = layer;
                    let (px, py) = (x + f64::from(ox), y + f64::from(oy));
                    for &(piece, shade, poly) in CHIPS {
                        if piece == id && inside(poly, x, y) {
                            k = shade as usize;
                        }
                    }
                    let light = mineral_light(x, y, distance_to_line(paths[layer], px, py), distance_to_line(paths[layer+1], px, py));
                    Pixel::Rock(ROCK[k].map(|c| (f64::from(c) + light).round() as u8))
                }
            });
        }
    }
    Cell { pixels }
}
struct Atlas {
    n: usize,
    cells: Vec<Cell>,
    contact_alpha: Vec<u8>,
}
impl Atlas {
    fn new(scale: usize) -> Self {
        Self {
            n: 16 * scale,
            contact_alpha: (0..scale)
                .map(|i| (64. * (1. - (i as f64 + 0.5) / scale as f64)).round() as u8)
                .collect(),
            cells: IDS.iter().map(|&id| cell(id, scale)).collect(),
        }
    }
    fn get(&self, id: u8, x: usize, y: usize) -> Pixel {
        match id {
            b'.' => Pixel::Low,
            b'+' => Pixel::High,
            _ => self.cells[IDS.iter().position(|&i| i == id).unwrap()].pixels[y * self.n + x],
        }
    }
}
fn tile_id(col: i32, row: i32) -> u8 {
    if col < 0 || row >= MAP.len() as i32 {
        return b'.';
    }
    MAP[row.max(0) as usize][col.min(7) as usize]
}

#[derive(Clone, Copy)]
enum Facing {
    West,
    East,
}

fn placement(col: i32, u: usize, n: usize, facing: Facing) -> (i32, usize) {
    match facing {
        Facing::West => (col, u),
        Facing::East => (15 - col, n - 1 - u),
    }
}

// A one-design-pixel contact overlay can enter the adjoining flat tile only
// through an edge touching exposed rock. The underlying placement is unchanged.
fn contact(atlas: &Atlas, col: i32, row: i32, x: usize, y: usize) -> u8 {
    let n = atlas.n;
    let neighbors = [
        (x, -1, 0, n - 1, y),
        (n - 1 - x, 1, 0, 0, y),
        (y, 0, -1, x, n - 1),
        (n - 1 - y, 0, 1, x, 0),
    ];
    neighbors
        .into_iter()
        .filter_map(|(d, dx, dy, u, v)| {
            atlas
                .contact_alpha
                .get(d)
                .copied()
                .filter(|_| matches!(atlas.get(tile_id(col + dx, row + dy), u, v), Pixel::Rock(_)))
        })
        .max()
        .unwrap_or(0)
}

fn write_ppm(path: &Path, w: usize, h: usize, pixels: &[[u8; 3]]) {
    let mut f = BufWriter::new(File::create(path).unwrap());
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    for p in pixels {
        f.write_all(p).unwrap();
    }
    f.flush().unwrap();
}
fn preview(dir: &Path, a: &Atlas, scale: usize) {
    let n = a.n;
    let (w, h) = (16 * n, 16 * n);
    let grounds = |g| (0..16).map(|k| ground_tile(g, k as f64, scale as f64)).collect::<Vec<_>>();
    let grass = grounds(T::GRASS);
    let sand = grounds(T::SAND);
    let ground_variants: Vec<_> = (0..256)
        .map(|i| {
            let (x, y) = ((i % 16) as f64, (i / 16) as f64);
            [(0., 0.), (1., 0.), (0., 1.), (1., 1.)]
                .into_iter()
                .enumerate()
                .fold(0usize, |v, (k, (a, b))| {
                    v | (usize::from(model::hash_n(x + a, y + b, 29.) > 0.5) << k)
                })
        })
        .collect();
    for (facing, name) in [(Facing::West, "west"), (Facing::East, "east")] {
        let mut scene = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (col, row) = ((x / n) as i32, (y / n) as i32);
                let (u, v) = (x % n, y % n);
                let i = 4 * (v * n + u);
                let g = ground_variants[row as usize * 16 + col as usize];
                let mut color: [u8; 3] = grass[g].alb[i..i + 3].try_into().unwrap();
                let (col, u) = placement(col, u, n, facing);
                for (dx, dy, tint) in [(0, 2, 0.84), (5, -2, 1.)] {
                    let (cx, cy) = (col - dx, row - dy);
                    let floor = match a.get(tile_id(cx, cy), u, v) {
                        Pixel::Rock(rgb) => {
                            color = rgb;
                            continue;
                        }
                        Pixel::High => std::array::from_fn(|k| (f64::from(sand[g].alb[i + k]) * tint) as u8),
                        Pixel::Low => color,
                    };
                    let alpha = u16::from(contact(a, cx, cy, u, v));
                    color = floor.map(|c| ((u16::from(c) * (255 - alpha) + 127) / 255) as u8);
                }
                scene.push(color);
            }
        }
        write_ppm(&dir.join(format!("cliff-{name}-{scale}x.ppm")), w, h, &scene);
    }
    let mut sheet = vec![[38, 43, 41]; IDS.len() * n * n];
    for (i, &id) in IDS.iter().enumerate() {
        for y in 0..n {
            for x in 0..n {
                sheet[y * IDS.len() * n + i * n + x] = match a.get(id, x, y) {
                    Pixel::Rock(c) => c,
                    Pixel::Low => [51, 90, 54],
                    Pixel::High => [180, 154, 107],
                };
            }
        }
    }
    write_ppm(&dir.join(format!("cliff-tiles-{scale}x.ppm")), IDS.len() * n, n, &sheet);
}

#[test]
fn every_rock_bed_meets_its_neighbor_at_the_same_grid_edge() {
    for k in 0..SIDE.len() {
        let side = SIDE[k][0].0;
        assert_eq!(SIDE[k].last(), Some(&(side, 16)));
        assert_eq!(JOG[k][0], (side + 16, 0));
        assert_eq!(JOG[k].last(), Some(&(side, 16)));
        assert_eq!(SIDE_END[k][0], (side, 0));
        let (_, cut) = DIAGONAL[k][0];
        assert_eq!(SIDE_END[k].last(), Some(&(16, cut)));
        assert_eq!(DIAGONAL[k].last(), Some(&(16, cut + 16)));
        assert_eq!(SOUTH_END[k][0], (0, cut));
        let (_, south) = SOUTH[k][0];
        assert_eq!(SOUTH_END[k].last(), Some(&(16, 16 + south)));
        assert_eq!(SOUTH[k].last(), Some(&(16, south)));
    }
}

#[test]
fn straight_faces_fill_the_grid_and_the_contact_starts_at_its_edge() {
    for s in [1, 2, 4, 8] {
        let a = Atlas::new(s);
        let n = a.n;
        for v in 0..n {
            for u in 0..n {
                for id in b"VTF" {
                    assert!(matches!(a.get(*id, u, v), Pixel::Rock(_)));
                }
                assert_eq!(contact(&a, 1, 5, u, v) > 0, u >= n - s);
                assert_eq!(contact(&a, 7, 12, u, v) > 0, v < s);
            }
        }
        for y in 1..=s {
            assert!(contact(&a, 7, 12, n / 2, y - 1) > contact(&a, 7, 12, n / 2, y));
        }
        if let Some(dir) = std::env::var_os("POOSHEEN_WALL_TURN_DIR") {
            preview(Path::new(&dir), &a, s);
        }
    }
}

#[test]
fn copied_tiles_match_the_stepped_outline_and_south_offset() {
    for scale in [1, 2, 4, 8] {
        let a = Atlas::new(scale);
        let n = a.n;
        for row in 0..13 {
            for col in 0..8 {
                for v in 0..n {
                    for u in 0..n {
                        let x = (col as f64) + (u as f64 + 0.5) / n as f64;
                        let y = (row as f64) + (v as f64 + 0.5) / n as f64;
                        // Independent tracing of the two boundaries, in grid coordinates.
                        let side = if y < 2. {
                            3.
                        } else if y < 3. {
                            5. - y
                        } else {
                            2.
                        };
                        let foot = side + (y - 8.).clamp(0., 4.);
                        let crest = side + 1. + (y - 7.).clamp(0., 3.);
                        let expected = if y >= 12. || x < foot {
                            0
                        } else if y < 10. && x >= crest {
                            2
                        } else {
                            1
                        };
                        for (world_x, facing) in [
                            (col as usize * n + u, Facing::West),
                            (16 * n - 1 - (col as usize * n + u), Facing::East),
                        ] {
                            let (cx, ux) = placement((world_x / n) as i32, world_x % n, n, facing);
                            let actual = match a.get(tile_id(cx, row), ux, v) {
                                Pixel::Low => 0,
                                Pixel::Rock(_) => 1,
                                Pixel::High => 2,
                            };
                            assert_eq!(actual, expected, "cell {col},{row}, texel {u},{v}");
                        }
                    }
                }
            }
        }
        assert!(IDS.iter().all(|id| MAP.iter().any(|row| row.contains(id))));
    }
}
