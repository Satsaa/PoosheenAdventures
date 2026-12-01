//! Port of `demo/src/render/bake/ground.ts` (ground tiles and cliff face strips; the masks and the
//! autotile pieces for raised edges are in ./ground_pieces.rs).
//!
//! Ground tiles (heightfields), cliff face strips and edge masks, rendered into 16 px sprites.

use crate::sdf::rgb;
use crate::sheet::{Sprite, TILE_PX};
use model::{hash_n, MAT};
use content::{tile, BakeRecipe, FaceKind, GroundMat, T};

pub(crate) const N: f64 = TILE_PX;
/// Side length in tiles of the repeating ground material.
pub const GROUND_PERIOD: usize = 4;
const PERIOD_PX: f64 = N * GROUND_PERIOD as f64;

// Resolution independence: every generator takes a last `scale` argument (texels per design px; the
// tile grid has 16 design px per tile). Continuous parts (noise, voronoi, sines, distances, mask shapes,
// brick / plank lines) are evaluated at the texel centre in design px, `dp(t, scale)`, which equals the
// integer pixel index at scale 1, so a 1x bake is exactly the original pixel art. Per-pixel random grain
// becomes per-texel grain (finer speckle); discrete features chosen per design pixel or per cell (pebble
// cells, brick / plank ids, drip columns) keep using the design pixel `Math.floor(t / scale)`, so the
// layout is the same at every scale.

/// design-px coordinate of the centre of texel t (== t at scale 1)
pub(crate) fn dp(t: f64, scale: f64) -> f64 {
    (t + 0.5) / scale - 0.5
}
/// positive modulo
pub(crate) fn pmod(a: f64, m: f64) -> f64 {
    (a % m + m) % m
}

/// periodic value noise on the 16 px tile: cell = lattice spacing in px (divides 16)
fn pnoise(x: f64, y: f64, cell: f64, seed: f64, period: f64) -> f64 {
    let p = period / cell;
    let (fx, fy) = (x / cell, y / cell);
    let (xi, yi) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - xi, fy - yi);
    let ux = tx * tx * (3.0 - 2.0 * tx);
    let uy = ty * ty * (3.0 - 2.0 * ty);
    let h = |a: f64, b: f64| hash_n((a % p + p) % p, (b % p + p) % p, seed);
    let (a, b, c, d) = (h(xi, yi), h(xi + 1.0, yi), h(xi, yi + 1.0), h(xi + 1.0, yi + 1.0));
    a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy
}

/// periodic Voronoi: [distance to nearest, distance to 2nd nearest, cell id] in px
fn voro(x: f64, y: f64, cells: f64, seed: f64) -> (f64, f64, f64) {
    let cs = N / cells;
    let cells = cells * GROUND_PERIOD as f64;
    let (cx, cy) = ((x / cs).floor(), (y / cs).floor());
    let (mut d1, mut d2, mut id) = (1e9, 1e9, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + f64::from(i), cy + f64::from(j));
            let (wx, wy) = ((gx % cells + cells) % cells, (gy % cells + cells) % cells);
            let px = (gx + 0.2 + hash_n(wx, wy, seed) * 0.6) * cs;
            let py = (gy + 0.2 + hash_n(wx, wy, seed + 7.0) * 0.6) * cs;
            let d = libm::hypot(x - px, y - py);
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = wx + wy * cells;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id)
}

/// the ground textures' colour ramps (content/tiles.ts), by ground: `GROUND_RAMP[g] || GROUND_RAMP[T.STONE]`
pub(crate) fn ground_ramp(g: u8) -> &'static [&'static str] {
    tile(g).ramp.or(tile(T::STONE).ramp).expect("the stone ground has a ramp")
}

/// `FACE_RAMP[kind]`
fn face_ramp(kind: FaceKind) -> &'static [&'static str] {
    match kind {
        FaceKind::Earth => &["#3a2316", "#55331f", "#74482b", "#91603a", "#ad7a4c"],
        FaceKind::Sandstone => &["#6a4a30", "#8a6440", "#aa8052", "#c89c66"],
        FaceKind::Rock => &["#34343f", "#474856", "#5d5f70", "#76798c"],
        FaceKind::Ice => &["#3c4a6c", "#52648a", "#6e84ac", "#94a8cc"],
        FaceKind::Brick => &["#2a2433", "#3a3346", "#4b425a", "#5e546e"],
        FaceKind::Cave => &["#221c2c", "#2e263b", "#3b304b", "#4a3d5d"],
        FaceKind::Cloud => &["#7b8ac0", "#97a6d6", "#b8c5ec", "#dce4fb"],
        FaceKind::Wood => &["#1e1209", "#2e1c0e", "#432a15"],
        FaceKind::Stairs => &["#26222e", "#3b3644", "#58526a", "#7a7390", "#9d97b2"],
        // (no ramp in the TS: those kinds never reach it)
        FaceKind::Water | FaceKind::Sea | FaceKind::Lava => panic!("FACE_RAMP has no {kind:?}"),
    }
}

/// ground material id of a tile
pub fn ground_mat(g: u8) -> f64 {
    match tile(g).mat {
        GroundMat::Diffuse => MAT::DIFFUSE,
        GroundMat::Water => MAT::WATER,
        GroundMat::Lava => MAT::LAVA,
        GroundMat::Cloud => MAT::CLOUD,
        GroundMat::Foliage => MAT::FOLIAGE,
    }
}

/// One texel of a ground texture as a recipe sees it; the recipe sets h (height) and st (ramp step).
struct Texel<'a> {
    /// continuous design px
    x: f64,
    y: f64,
    /// the design pixel the texel lies in
    xi: f64,
    yi: f64,
    n1: f64,
    n2: f64,
    /// per-texel grain
    r: f64,
    top: f64,
    seed: f64,
    scale: f64,
    /// texel index, emissive and material arrays of the tile
    i: usize,
    e: &'a mut [Option<[f64; 3]>],
    m: &'a mut [u8],
    h: f64,
    st: f64,
}

/// How each kind of ground recipe (content/tiles.ts BakeRecipe) turns a texel into height and ramp step.
fn recipe(t: &mut Texel, rc: BakeRecipe) {
    match rc {
        BakeRecipe::Grass => {
            let (n1, n2, r, top, scale) = (t.n1, t.n2, t.r, t.top, t.scale);
            t.h = n1 * 0.03;
            t.st = top * 0.5 + (n1 - 0.5) * 1.1 + (n2 - 0.5) * 0.5;
            // grain bump: its height shrinks with the texel so its slope (normal) matches the 1x look
            if r < 0.12 {
                t.h += 0.05 / scale;
                t.st += 1.0;
            } else if r > 0.95 {
                t.st -= 1.0;
            }
        }
        BakeRecipe::Ripples => {
            let (x, y, n1, n2, r, top) = (t.x, t.y, t.n1, t.n2, t.r, t.top);
            let rip = libm::sin(std::f64::consts::TAU * (12.0*x + 5.0*y) / PERIOD_PX + n1 * 6.5);
            t.h = rip * 0.004 + n2 * 0.008;
            t.st = top * 0.66 + (n1 - 0.5) * 0.55 + rip * 0.20 + if r < 0.04 { -0.5 } else if r > 0.97 { 0.45 } else { 0.0 };
        }
        BakeRecipe::Pebbles { cells, seed: rs } => {
            let (x, y, xi, yi, n1, r, seed) = (t.x, t.y, t.xi, t.yi, t.n1, t.r, t.seed);
            let (d1, _, _) = voro(x, y, cells, seed + rs);
            let peb = d1 < 1.3 && hash_n((xi / 4.0).floor(), (yi / 4.0).floor(), seed) < 0.55;
            t.h = n1 * 0.02 + if peb { 0.03 } else { 0.0 };
            t.st += if peb { 1.3 } else { 0.0 };
            if r < 0.08 {
                t.st -= 1.2;
            }
        }
        BakeRecipe::Slabs { cells, seed: rs, shared } => {
            let (x, y, n2, top, seed) = (t.x, t.y, t.n2, t.top, t.seed);
            let (d1, d2, _) = voro(x, y, cells, shared.unwrap_or(seed + rs));
            let e = d2 - d1;
            t.h = e.min(2.5) * 0.015;
            t.st = top * 0.55 + e.min(3.0) * 0.2 - 0.3 + (n2 - 0.5) * 0.6;
            if e < 0.7 {
                t.st -= 0.8;
            }
        }
        BakeRecipe::Snow => {
            let (n1, n2, r, top) = (t.n1, t.n2, t.r, t.top);
            t.h = n1 * 0.03 + n2 * 0.01;
            t.st = top * 0.62 + (n1 - 0.5) * 1.0 + (n2 - 0.5) * 0.6 + if r > 0.97 { 1.0 } else { 0.0 };
        }
        BakeRecipe::Calm => {
            // Long, intermittent glints follow the water, with broader swells supplied by lighting.
            let wave = libm::sin(std::f64::consts::TAU * (t.x + 7.0*t.y) / PERIOD_PX + 3.2*t.n1);
            t.h = wave * 0.0015;
            t.st = t.top*0.55 + (t.n1-0.5)*0.65 + (t.n2-0.5)*0.2 + (wave-0.72).max(0.0)*1.1;
        }
        BakeRecipe::Chop => {
            // rough: dark, choppy ridges with whitecaps
            let (x, y, n1, n2, top) = (t.x, t.y, t.n1, t.n2, t.top);
            let ridge = libm::sin(std::f64::consts::TAU * (11.0*x + 19.0*y) / PERIOD_PX + n1 * 8.4);
            t.h = ridge * 0.01;
            t.st = top * 0.4 + (n2 - 0.5) * 1.4 + ridge * 0.5;
        }
        BakeRecipe::Tiles { size: s } => {
            let (x, y, xi, yi, n2, seed) = (t.x, t.y, t.xi, t.yi, t.n2, t.seed);
            let (bx, by) = ((xi / s).floor(), (yi / s).floor());
            let (gx, gy) = (x - bx * s, y - by * s); // in [-0.5, S - 0.5): grout line centred on 0
            let grout = gx < 0.5 || gy < 0.5;
            t.h = if grout { 0.0 } else { 0.02 + if gx < 1.5 || gy < 1.5 { 0.005 } else { 0.0 } };
            t.st = if grout { 0.0 } else { 1.6 + hash_n(bx, by, seed) * 1.4 + (n2 - 0.5) * 0.7 };
        }
        BakeRecipe::Flagstones { size: s } => {
            // flagstone wall top on an 8 px grid (2 x 2 per tile, rows offset by 4): seamless across tiles,
            // so thick walls read as one paved mass; the coping rim is added on exposed edges by the composer
            let (x, y, xi, yi, n2, seed) = (t.x, t.y, t.xi, t.yi, t.n2, t.seed);
            let row = (yi / s).floor();
            let off = (row as i64 & 1) as f64 * (s / 2.0);
            let bx = ((xi + off) / s).floor();
            let (gx, gy) = (x + off - bx * s, y - row * s);
            let grout = gx < 0.5 || gy < 0.5;
            t.h = if grout { 0.0 } else { 0.02 };
            t.st = if grout { 0.6 } else { 1.6 + hash_n(pmod(bx, PERIOD_PX / s), row, seed) * 1.1 + (n2 - 0.5) * 0.4 };
        }
        BakeRecipe::Cells { cells, seed: rs } => {
            let (x, y, n1, r, top, seed) = (t.x, t.y, t.n1, t.r, t.top, t.seed);
            let (d1, d2, _) = voro(x, y, cells, seed + rs);
            let e = d2 - d1;
            t.h = n1 * 0.02 + e.min(2.0) * 0.015;
            t.st = top * 0.5 + (n1 - 0.5) * 0.9 + e.min(2.0) * 0.35 - 0.35 + if r < 0.06 { 1.0 } else { 0.0 };
            if e < 0.6 {
                t.st -= 1.0;
            }
        }
        BakeRecipe::Puffs => {
            let (x, y, n1, top) = (t.x, t.y, t.n1, t.top);
            let p = (1.0 - libm::hypot(pmod(x, 8.0) - 4.0, pmod(y, 8.0) - 4.0) / 5.2).max(0.0);
            t.h = p * 0.06 + n1 * 0.03;
            t.st = top * 0.55 + p * 1.6 + (n1 - 0.5) * 0.8;
        }
        BakeRecipe::Magma { cells, seed: rs } => {
            let (x, y, n1, n2, top, seed, i) = (t.x, t.y, t.n1, t.n2, t.top, t.seed, t.i);
            let (d1, d2, _) = voro(x, y, cells, seed + rs);
            let e = d2 - d1;
            let crust = e > 1.6 && n2 > 0.35;
            t.h = if crust { 0.03 } else { 0.0 };
            t.st = if crust { 0.6 + (n1 - 0.5) } else { top - (if e < 0.8 { 0.0 } else { 1.0 }) };
            if !crust {
                let k = if e < 0.9 { 1.0 } else { 0.6 };
                t.e[i] = Some([255.0 * k, (110.0 + 80.0 * (1.0 - (e / 2.0).min(1.0))) * k, 20.0 * k]);
            }
            t.m[i] = MAT::LAVA as u8;
        }
        BakeRecipe::Planks => {
            let (x, y, xi, yi, n2, seed) = (t.x, t.y, t.xi, t.yi, t.n2, t.seed);
            let row = (yi / 4.0).floor();
            let plank = ((xi + row * 4.0) / 16.0).floor();
            let (gy, gx) = (y - row * 4.0, x + row * 4.0 - plank * 16.0);
            let gap = gy < 0.5;
            let seam = gx < 0.5;
            t.h = if gap || seam { 0.0 } else { 0.02 };
            t.st = if gap || seam { 0.0 } else { 1.4 + hash_n(row, pmod(plank, PERIOD_PX / 16.0), seed) * 1.2 + (n2 - 0.5) * 0.8 };
            // knot: one pixel at 1x, a small round dot at finer scales
            if !gap && libm::hypot(gx - 2.0, gy - 2.0) < 0.7 {
                t.st = 3.0;
            }
        }
        BakeRecipe::Pools => {
            let (n1, n2, r, i) = (t.n1, t.n2, t.r, t.i);
            let pool = n1 < 0.38;
            t.h = if pool { 0.0 } else { 0.02 + n2 * 0.02 };
            t.st = if pool { 0.5 } else { 1.5 + (n2 - 0.5) * 1.5 + if r < 0.12 { 1.0 } else { 0.0 } };
            if pool {
                t.m[i] = MAT::MARSH_POOL as u8;
            }
        }
    }
}

/// Sample a rectangular patch of the periodic material. The halo supplies normals on all four
/// sides, including the wrap from the last atlas patch to the first.
fn ground_patch(g: u8, ox: usize, oy: usize, size: usize, scale: f64) -> Sprite {
    let period = (PERIOD_PX * scale) as usize;
    let stride = size + 2;
    let len = stride * stride;
    let mut sprite = Sprite::new(size, size, 0.0, 0.0);
    sprite.scale = scale;
    let ramp = ground_ramp(g);
    let top = ramp.len() as f64 - 1.0;
    let seed = f64::from(g) * 101.0 + 3.0;
    let mut height = vec![0f32; len];
    let mut steps = vec![0f32; len];
    let mut emission = vec![None; len];
    let def = tile(g);
    let base_mat = if def.water == Some(content::WaterKind::Deep) { MAT::SEA } else { ground_mat(g) };
    let mut material = vec![base_mat as u8; len];
    for ty in 0..stride {
        for tx in 0..stride {
            let i = ty * stride + tx;
            let wx = ((ox + tx + period - 1) % period) as f64;
            let wy = ((oy + ty + period - 1) % period) as f64;
            let (x, y) = (dp(wx, scale), dp(wy, scale));
            let n1 = pnoise(x, y, 8.0, seed, PERIOD_PX);
            let n2 = pnoise(x, y, 4.0, seed + 1.0, PERIOD_PX);
            let mut t = Texel { x, y, xi: (wx/scale).floor(), yi: (wy/scale).floor(), n1, n2,
                r: hash_n(wx, wy, seed + 2.0), top, seed, scale, i, e: &mut emission, m: &mut material,
                h: 0.0, st: top * 0.5 + (n1 - 0.5) * 1.4 + (n2 - 0.5) * 0.8 };
            if let Some(rc) = def.bake { recipe(&mut t, rc); }
            height[i] = t.h as f32;
            steps[i] = t.st as f32;
        }
    }
    let k = 0.5 * N * 2.2 * scale;
    for y in 0..size {
        for x in 0..size {
            let i = (y + 1) * stride + x + 1;
            let hx = f64::from(height[i+1]) - f64::from(height[i-1]);
            let hy = f64::from(height[i+stride]) - f64::from(height[i-stride]);
            let h = f64::from(height[i]);
            let step = f64::from(steps[i]);
            let color = if matches!(def.bake, Some(BakeRecipe::Calm | BakeRecipe::Ripples | BakeRecipe::Pools)) {
                let v = ((step.clamp(0.0, top)*4.0 + 0.5).floor()) / 4.0;
                let (a,b) = (rgb(ramp[v.floor() as usize]), rgb(ramp[v.ceil() as usize]));
                std::array::from_fn(|k| a[k] + (b[k]-a[k])*v.fract())
            } else { rgb(ramp[(step + 0.5).floor().clamp(0.0, top) as usize]) };
            sprite.set(x, y, color, -hx*k, -hy*k, 1.0, h, emission[i], material[i] as f64);
            // A common height range across all patches also keeps transition outlines continuous.
            let relief = if def.liquid { 0.3 } else { (h*12.0 + step/top*0.55).clamp(0.0, 1.0) };
            sprite.top[(y*size + x)*2+1] = (relief*255.0 + 0.5).floor() as u8;
        }
    }
    sprite
}

pub fn ground_tile(g: u8, v: f64, scale: f64) -> Sprite {
    let size = (N * scale) as usize;
    let v = v as usize;
    ground_patch(g, (v % GROUND_PERIOD) * size, (v / GROUND_PERIOD) * size, size, scale)
}

pub const FACE_PX: f64 = 48.0;
/// design px of face per step of a flight of stairs (a tread and its riser)
const STEP_PX: f64 = 4.0;

/// Cliff face strip (16 x 48) below a tile of ground g: lip of the top material, then the wall.
pub fn face_strip(g: u8, v: f64, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let rows = (FACE_PX * scale) as usize;
    let mut s = Sprite::new(ns, rows, 0.0, 0.0);
    s.scale = scale;
    let kind = tile(g).face;
    let gf = f64::from(g);
    let seed = gf * 73.0 + v * 11.0 + 5.0;
    let lip_ramp = ground_ramp(g);
    let has_lip = tile(g).lip;
    for tr in 0..rows {
        for tx in 0..ns {
            let (txf, trf) = (tx as f64, tr as f64);
            // x, r: continuous design px; xi, ri: the design pixel this texel lies in
            let (x, r, xi, ri) = (dp(txf, scale), dp(trf, scale), (txf / scale).floor(), (trf / scale).floor());
            let blk = (ri / 16.0).floor();
            // rr: per-texel grain
            let (n1, rr) = (pnoise(x, r - blk * 16.0, 8.0, seed + blk, N), hash_n(txf, trf, seed));
            // drips of the lip (one length per 2 design px column)
            let lip_len = if has_lip { 1.0 + (hash_n((xi as i64 >> 1) as f64, 0.0, seed) * 3.0).floor() } else { 0.0 };
            if r < lip_len - 0.5 {
                let st = (lip_ramp.len() as f64 - 1.0).min(2.0 + if r < 0.5 { 1.0 } else { 0.0 });
                let gm = ground_mat(g);
                s.set(tx, tr, rgb(lip_ramp[st as usize]), 0.0, 0.5, 0.85, 0.0, None, if gm == MAT::WATER { MAT::DIFFUSE } else { gm });
                continue;
            }
            if kind == FaceKind::Water || kind == FaceKind::Sea {
                let streak = hash_n(xi, 0.0, seed) < 0.3 || rr < 0.08;
                let st = if streak { 3.0 } else { 1.0 + (n1 + 0.5).floor() };
                let deep = kind == FaceKind::Sea;
                s.set(tx, tr, rgb(tile(g).ramp.expect("a water ground has a ramp")[st.min(3.0) as usize]), 0.0, 1.0, 0.15, 0.0, if streak { Some([40.0, 70.0, 90.0]) } else { None }, if deep { MAT::WATER } else { MAT::FALL });
                continue;
            }
            if kind == FaceKind::Lava {
                let streak = hash_n(xi, 0.0, seed) < 0.45;
                let ramp = tile(g).ramp.expect("a lava ground has a ramp");
                s.set(tx, tr, rgb(ramp[if streak { 3 } else { 2 }]), 0.0, 1.0, 0.0, 0.0, Some(if streak { [255.0, 150.0, 40.0] } else { [190.0, 60.0, 10.0] }), MAT::LAVA);
                continue;
            }
            let ramp = face_ramp(kind);
            let top = ramp.len() as f64 - 1.0;
            let mut st: f64;
            let (mut nx, mut nz) = (0.0, 0.0);
            if kind == FaceKind::Brick {
                let row = (ri / 5.0).floor();
                let off = (row as i64 & 1) as f64 * 4.0;
                let bx = ((xi + off) / 8.0).floor();
                let (gx, gy) = (x + off - bx * 8.0, r - row * 4.0); // grout lines centred on 0
                let grout = gx < 0.5 || gy < 0.5;
                st = if grout { 0.0 } else { 1.0 + hash_n(bx, row, seed) * 2.0 };
                if gy < 1.5 && !grout {
                    nz = 0.6;
                    st += 0.6;
                }
                if gx < 1.5 && !grout {
                    nx = -0.5;
                }
            } else if kind == FaceKind::Wood {
                let post = (1.5..4.5).contains(&x) || (10.5..13.5).contains(&x);
                st = if post { 2.0 } else { 0.0 };
                // between the posts: the dark gap under the bridge deck
                if !post {
                    s.set(tx, tr, if r < 2.5 { [20.0, 12.0, 6.0] } else { [10.0, 18.0, 30.0] }, 0.0, 1.0, 0.0, 0.0, None, 0.0);
                    continue;
                }
                // round posts: the normal turns smoothly across the post (-0.6, 0, 0.6 on the three 1x columns)
                let pu = if x < 8.0 { x - 3.0 } else { x - 12.0 };
                nx = if pu < -0.5 { -0.6 } else if pu >= 0.5 { 0.6 } else { 0.0 };
                if scale > 1.0 {
                    nx = pu * 0.6;
                }
            } else if kind == FaceKind::Stairs {
                // treads and risers across the run, one step every STEP_PX down the face: the tread
                // looks up (lit, its front edge brightest), the riser under it looks out and is in shade
                let k = (r / STEP_PX).floor();
                let u = r - k * STEP_PX;
                let tread = u < STEP_PX - 1.0;
                st = if tread { 2.6 + (hash_n((xi as i64 >> 2) as f64, k, seed) - 0.5) * 0.8 + (n1 - 0.5) * 0.6 } else { 0.6 };
                if tread {
                    nz = 0.9;
                    if u >= STEP_PX - 2.0 {
                        st += 1.0; // the nosing
                    }
                }
            } else if kind == FaceKind::Cloud {
                st = 2.0 + (n1 - 0.5) * 2.0;
                nz = -0.3;
            } else {
                // rock strata with blocky ledges
                // band ids and their offsets are design features: picked per design pixel row / 4 px column group
                let jo = hash_n((xi as i64 >> 2) as f64, 3.0, seed);
                let band = ((ri + jo * 3.0) / 5.0).floor();
                let lt = pmod(r + (jo * 3.0).floor(), 5.0);
                let band_top = !(0.5..4.5).contains(&lt);
                st = top * 0.5 + (hash_n(band, (xi as i64 >> 3) as f64, seed) - 0.5) * 1.6 + (n1 - 0.5) * 1.2;
                if band_top {
                    nz = 0.8;
                    st += 1.2;
                }
                if rr < 0.05 {
                    st -= 1.5;
                }
                // cracks: a 1 px column at 1x; at finer scales thinner and wandering a little
                let cxw = x + band * 3.0 + if scale > 1.0 { 0.3 * libm::sin(r * 0.9 + band * 1.7) } else { 0.0 };
                let ck = (cxw / 7.0 + 0.5).floor();
                let crack = (cxw - ck * 7.0).abs() < (if scale > 1.0 { 0.35 } else { 0.5 }) && hash_n(band, ck * 7.0 - band * 3.0, seed) < 0.5;
                if crack {
                    st -= 2.0;
                    nx = 0.5;
                }
            }
            st = top.min((st + 0.5).floor()).max(0.0);
            s.set(tx, tr, rgb(ramp[st as usize]), nx, 1.0, nz, 0.0, None, if kind == FaceKind::Cloud { MAT::CLOUD } else { 0.0 });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::{ground_patch, ground_tile, GROUND_PERIOD};

    #[test]
    fn wet_texels_keep_their_water_kind_across_the_shore() {
        let sea = ground_tile(content::T::DEEP,0.0,1.0);
        assert!(sea.emi.chunks_exact(4).all(|p| p[3] == model::MAT::SEA as u8));
        let mut pool = false;
        for v in 0..GROUND_PERIOD*GROUND_PERIOD {
            let marsh = ground_tile(content::T::SWAMP,v as f64,1.0);
            for p in marsh.emi.chunks_exact(4) {
                pool |= p[3] == model::MAT::MARSH_POOL as u8;
                assert!(p[3] == model::MAT::MARSH_POOL as u8 || p[3] == model::MAT::DIFFUSE as u8);
            }
        }
        assert!(pool);
    }

    #[test]
    fn atlas_patches_reassemble_the_continuous_material() {
        for &g in content::GROUND_IDS.iter() {
            for scale in [1.0, 2.0] {
                let size = (16.0 * scale) as usize;
                let width = GROUND_PERIOD * size;
                // Start on the last patch in each axis, crossing both periodic seams.
                let origin = width - size;
                let whole = ground_patch(g, origin, origin, width, scale);
                for py in 0..GROUND_PERIOD {
                    for px in 0..GROUND_PERIOD {
                        let phase = (px + GROUND_PERIOD-1)%GROUND_PERIOD + GROUND_PERIOD*((py+GROUND_PERIOD-1)%GROUND_PERIOD);
                        let piece = ground_tile(g,phase as f64,scale);
                        for (a,b,bytes) in [(&whole.alb,&piece.alb,4),(&whole.nrm,&piece.nrm,4),(&whole.emi,&piece.emi,4),(&whole.top,&piece.top,2)] {
                            for y in 0..size {
                                let src = ((py*size+y)*width+px*size)*bytes;
                                let dst = y*size*bytes;
                                assert_eq!(&a[src..src+size*bytes],&b[dst..dst+size*bytes],"ground {g}, {scale}x, phase {phase}, row {y}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// Every texel of every ground tile is drawn (no step value leaves one out).
    #[test]
    fn ground_tiles_are_opaque() {
        for &g in content::GROUND_IDS.iter() {
            for scale in [1.0, 2.0] {
                for v in [0.0, 1.0, 2.0] {
                    let s = ground_tile(g, v, scale);
                    assert!(s.alb.chunks(4).all(|p| p[3] == 255), "ground {g} variant {v} at {scale}x has a hole");
                }
            }
        }
    }
}
