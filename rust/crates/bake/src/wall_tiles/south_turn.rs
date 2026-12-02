//! South-facing wall turn experiment. POOSHEEN_WALL_TURN_DIR saves both test bakes as PPM.
use super::{ground_ramp, material_height, rgb, tile, T};
use crate::ground::ground_tile;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

type Point = [f64; 2];
#[derive(Clone, Copy)]
struct Section {
    crest: Point,
    foot: Point,
}
const fn section(cx: f64, cy: f64, fx: f64, fy: f64) -> Section {
    Section {
        crest: [cx, cy],
        foot: [fx, fy],
    }
}

// One half of the headland in tile coordinates, following the crest from east to south.
// The side jog uses horizontal tile boundaries. The last side tile lowers its foot one
// tile at the turn. The diagonal leads into a two-tile south face on vertical boundaries.
const SECTIONS: [Section; 9] = [
    section(5., -4., 6., -4.),
    section(5., 1., 6., 1.),
    section(4., 2., 5., 2.),
    section(4., 3., 5., 3.),
    section(4., 4., 5., 5.),
    section(3., 5., 3., 7.),
    section(2., 6., 2., 8.),
    section(1., 7., 1., 9.),
    section(0., 7., 0., 9.),
];

fn diff(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn point(a: Point, b: Point, t: f64) -> Point {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}

#[derive(Clone, Copy)]
struct Patch {
    a: Section,
    b: Section,
}
fn patches() -> impl Iterator<Item = Patch> {
    SECTIONS.windows(2).map(|p| Patch { a: p[0], b: p[1] })
}
impl Patch {
    // At a given depth the crest and foot are parallel. Interpolating their two
    // endpoints reconstructs even the trapezoidal terminal tile without a triangle seam.
    fn uv(self, p: Point) -> (f64, f64) {
        let edge = diff(self.b.crest, self.a.crest);
        let d = cross(edge, diff(p, self.a.crest)) / cross(edge, diff(self.a.foot, self.a.crest));
        let a = point(self.a.crest, self.a.foot, d);
        let b = point(self.b.crest, self.b.foot, d);
        let axis = usize::from(edge[0] == 0.);
        ((p[axis] - a[axis]) / (b[axis] - a[axis]), d)
    }
    fn relief(self, t: f64, d: f64, g: u8) -> f64 {
        // A side profile stays one tile deep until the turn. In the joiner the
        // sampled depth increases from 16 to 32 design pixels, bending the strata.
        let depth = |s: Section| if s.foot[0] == s.crest[0] { 32. } else { 16. };
        let smooth = t * t * (3. - 2. * t);
        let panel = mix(depth(self.a), depth(self.b), smooth);
        let e = diff(self.b.crest, self.a.crest);
        let length = e[0].abs().max(e[1].abs());
        material_height(
            tile(g).face,
            -16. * length * t,
            panel * d,
            panel,
            f64::from(g) * 73. + 5.,
            false,
            false,
        )
    }
}

fn inside(p: Point, outline: &[Point]) -> bool {
    let mut hit = false;
    for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < mix(a[0], b[0], (p[1] - a[1]) / (b[1] - a[1])) {
            hit = !hit;
        }
    }
    hit
}

#[test]
fn shared_edges_keep_the_crest_toe_and_material_registered() {
    let p: Vec<_> = patches().collect();
    for (i, pair) in p.windows(2).enumerate() {
        let seam = SECTIONS[i + 1];
        for k in 0..=32 {
            let d = f64::from(k) / 32.;
            let q = point(seam.crest, seam.foot, d);
            for (patch, end) in [(pair[0], 1.), (pair[1], 0.)] {
                assert_eq!(patch.uv(q), (end, d));
            }
            for g in [T::STONE, T::SAND, T::WALL] {
                assert!((pair[0].relief(1., d, g) - pair[1].relief(0., d, g)).abs() < 1e-8);
            }
        }
        let offset = diff(seam.foot, seam.crest);
        if i + 1 == 4 {
            assert_eq!(offset, [1., 1.]);
        } else {
            assert!(offset == [1., 0.] || offset == [0., 2.]);
        }
    }
}

struct BakedHalf {
    n: usize,
    // Grid-aligned 1×1 tiles. Each face texel is baked at the requested scale.
    tiles: Vec<Vec<Option<[u8; 3]>>>,
}
const W: usize = 7;
const H: usize = 13;
impl BakedHalf {
    fn bake(scale: usize, g: u8) -> Self {
        let n = 16 * scale;
        let mut tiles = vec![vec![None; n * n]; W * H];
        let ramp: Vec<_> = ground_ramp(g).iter().map(|c| rgb(c)).collect();
        for (i, tile) in tiles.iter_mut().enumerate() {
            for (j, pixel) in tile.iter_mut().enumerate() {
                let p = [
                    (i % W) as f64 + ((j % n) as f64 + 0.5) / n as f64,
                    (i / W) as f64 - 4. + ((j / n) as f64 + 0.5) / n as f64,
                ];
                for patch in patches() {
                    let (t, d) = patch.uv(p);
                    if !(0.0..1.0).contains(&t) || !(0.0..1.0).contains(&d) {
                        continue;
                    }
                    assert!(pixel.is_none(), "overlap at {p:?}");
                    let z = patch.relief(t, d, g);
                    let value = ((z - 0.12) * 1.4).clamp(0., 1.) * (ramp.len() - 1) as f64;
                    let lo = value.floor() as usize;
                    let hi = (lo + 1).min(ramp.len() - 1);
                    *pixel = Some(std::array::from_fn(|k| {
                        crate::sheet::byte(mix(ramp[lo][k], ramp[hi][k], value - lo as f64))
                    }));
                }
            }
        }
        Self { n, tiles }
    }
    fn at(&self, x: usize, y: usize) -> Option<[u8; 3]> {
        self.tiles[(y / self.n) * W + x / self.n][(y % self.n) * self.n + x % self.n]
    }
}

fn shelf_pixel(x: usize, y: usize, dx: usize, dy: usize, n: usize) -> Option<(usize, usize)> {
    let center = 11 * n;
    let half = if x < center { center - 1 - x } else { x - center };
    // Extend the south wall across the middle with its repeating straight tile.
    let lx = half.checked_sub(dx).unwrap_or(half % n);
    let ly = y + 4 * n - dy;
    (lx < W * n && ly < H * n).then_some((lx, ly))
}

#[test]
fn mirrored_terraces_meet_the_shipped_straight_tiles() {
    for scale in [1, 2, 4] {
        let n = 16 * scale;
        let baked = BakedHalf::bake(scale, T::STONE);
        let side = super::wall_tile(T::STONE, 0, scale);
        let south = super::wall_tile(T::STONE, 4, scale);
        for offset in [0, 4 * n] {
            for y in 0..2 * n {
                for x in 0..n {
                    let right = 11 * n + offset;
                    let check = |wx, wy, atlas: &crate::Sprite, i: usize| {
                        for column in [wx, 22 * n - 1 - wx] {
                            let (lx, ly) = shelf_pixel(column, wy, offset, offset, n).unwrap();
                            assert_eq!(baked.at(lx, ly).unwrap().as_slice(), &atlas.alb[4 * i..4 * i + 3]);
                        }
                    };
                    if y < n {
                        check(right + 5 * n + x, offset + y, &side, x * n + n - 1 - y);
                    }
                    check(right + x, offset + 7 * n + y, &south, y * n + x);
                    if offset > 0 {
                        check(11 * n + x, offset + 7 * n + y, &south, y * n + x);
                    }
                }
            }
            // Scan the reference's offset over the last side tile and the turn.
            for (row, start, end) in [(3.5, 4., 5.), (4.5, 3.5, 5.), (5.5, 2.5, 4.5)] {
                let y = (row * n as f64) as usize;
                for x in 0..7 * n {
                    let column = 11 * n + offset + x;
                    for wx in [column, 22 * n - 1 - column] {
                        let value = shelf_pixel(wx, offset + y, offset, offset, n).and_then(|(lx, ly)| baked.at(lx, ly));
                        // Skip the one boundary texel intersected by the slant.
                        let pos = (x as f64 + 0.5) / n as f64;
                        if (pos - start).abs() > 1. / n as f64 && (pos - end).abs() > 1. / n as f64 {
                            assert_eq!(value.is_some(), pos > start && pos < end);
                        }
                    }
                }
            }
        }
    }
}

// Compose two mirrored shelves, each one level high, from the baked cells.
// The same tile pixels are reused on both sides and on both terraces.
fn save_preview(dir: &Path, scale: usize, bake: &BakedHalf) {
    let n = bake.n;
    let (w, h) = (22 * n, 14 * n);
    let grass = ground_tile(T::GRASS, 0., scale as f64);
    let sand = ground_tile(T::SAND, 0., scale as f64);
    let water = ground_tile(T::WATER, 0., scale as f64);
    let mut crest: Vec<_> = SECTIONS.iter().map(|s| s.crest).collect();
    crest.push([0., -4.]);
    let mut out = BufWriter::new(File::create(dir.join(format!("south-turn-{scale}x.ppm"))).unwrap());
    write!(out, "P6\n{w} {h}\n255\n").unwrap();
    let mut row = vec![0; 3 * w];
    for y in 0..h {
        for x in 0..w {
            let mut floor = &water;
            let mut wall = None;
            for (dx, dy, ground) in [(4 * n, 4 * n, &sand), (0, 0, &grass)] {
                if let Some((lx, ly)) = shelf_pixel(x, y, dx, dy, n) {
                    if let Some(rgb) = bake.at(lx, ly) {
                        wall = Some(rgb);
                        break;
                    }
                    if inside([(lx as f64 + 0.5) / n as f64, (ly as f64 + 0.5) / n as f64 - 4.], &crest) {
                        floor = ground;
                    }
                }
            }
            let at = ((y % n) * n + x % n) * 4;
            row[3 * x..3 * x + 3].copy_from_slice(wall.as_ref().map_or(&floor.alb[at..at + 3], |rgb| rgb.as_slice()));
        }
        out.write_all(&row).unwrap();
    }
    out.flush().unwrap();
}

#[test]
fn baked_tiles_cover_the_wall_outline_at_each_resolution() {
    let mut outline: Vec<_> = SECTIONS.iter().map(|s| s.crest).collect();
    outline.extend(SECTIONS.iter().rev().map(|s| s.foot));
    for scale in [1, 2, 4] {
        let bake = BakedHalf::bake(scale, T::STONE);
        let n = bake.n;
        for y in 0..H * n {
            for x in 0..W * n {
                // Bias exact diagonal pixel centers infinitesimally toward the toe
                // to match the half-open raster rule at the crest and foot.
                let q = [(x as f64 + 0.5) / n as f64 + 1e-8, (y as f64 + 0.5) / n as f64 - 4. + 1e-8];
                assert_eq!(bake.at(x, y).is_some(), inside(q, &outline), "pixel {x},{y} at {scale}x");
            }
        }
        if let Some(dir) = std::env::var_os("POOSHEEN_WALL_TURN_DIR") {
            save_preview(Path::new(&dir), scale, &bake);
        }
    }
}
