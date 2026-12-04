//! Ground material heightfields and repeating 16-pixel atlas tiles.

use crate::sdf::rgb;
use crate::sheet::{Sprite, TILE_PX};
use model::{hash_n, MAT};
use content::{tile, BakeRecipe, GroundMat, T};

pub(crate) const N: f64 = TILE_PX;
/// Two corner colours, in NW, NE, SW, SE bit order.
pub const GROUND_VARIANTS: usize = 16;
const GROUND_PERIOD: usize = 4;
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
pub(crate) fn pnoise(x: f64, y: f64, cell: f64, seed: f64, period: f64) -> f64 {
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
struct Texel {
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
    emission: Option<[f64; 3]>,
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
        BakeRecipe::Chasm => {
            let distant_rock = pnoise(t.x, t.y, 16.0, t.seed + 128.0, PERIOD_PX);
            t.h = -0.85 + distant_rock * 0.02;
            t.st = distant_rock * t.top + (t.n1 - 0.5) * 0.4;
        }
        BakeRecipe::Puffs => {
            // puffs of many sizes about scattered centres (no grid), over a few broad soft swells
            let (x, y, n1, top, seed) = (t.x, t.y, t.n1, t.top, t.seed);
            let (d1, _, id) = voro(x, y, 2.0, seed + 17.0);
            let r = 3.2 + hash_n(id, 3.0, seed) * 3.4;
            let p = (1.0 - d1 / r).max(0.0);
            let swell = pnoise(x, y, 16.0, seed + 40.0, PERIOD_PX);
            t.h = p * 0.045 + swell * 0.05 + n1 * 0.02;
            t.st = top * 0.5 + p * 1.2 + (swell - 0.5) * 1.6 + (n1 - 0.5) * 0.6;
        }
        BakeRecipe::Magma { cells, seed: rs } => {
            let (x, y, n1, n2, top, seed) = (t.x, t.y, t.n1, t.n2, t.top, t.seed);
            let (d1, d2, _) = voro(x, y, cells, seed + rs);
            let e = d2 - d1;
            let crust = e > 1.6 && n2 > 0.35;
            t.h = if crust { 0.03 } else { 0.0 };
            t.st = if crust { 0.6 + (n1 - 0.5) } else { top - (if e < 0.8 { 0.0 } else { 1.0 }) };
            if !crust {
                let k = if e < 0.9 { 1.0 } else { 0.6 };
                t.emission = Some([255.0 * k, (110.0 + 80.0 * (1.0 - (e / 2.0).min(1.0))) * k, 20.0 * k]);
            }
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
        BakeRecipe::Pools => {} // Choose wet or dry after blending the pool field below.

    }
}

/// Keep the edge and its normal stencil entirely in the shared edge field, then
/// feather into the tile's independent interior over three design pixels.
fn edge_weight(position: f64) -> f64 {
    let u = ((4.5 - position.min(N - position)) / 3.0).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

pub fn ground_tile(g: u8, v: f64, scale: f64) -> Sprite {
    let size = (N * scale) as usize;
    let code = v as usize;
    let bit = |corner| (code >> corner) & 1usize;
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
            let (u, v) = ((tx as f64 - 0.5) / scale, (ty as f64 - 0.5) / scale);
            let (ew, eh) = (edge_weight(u), edge_weight(v));
            let (east, south) = (usize::from(u >= N / 2.0), usize::from(v >= N / 2.0));
            let mut h = 0.0;
            let mut st = 0.0;
            let mut pooled_noise = [0.0; 3];
            let mut light = [0.0; 3];
            let sources = [
                ((1.0 - ew) * (1.0 - eh), 10 + code, 0, 0),
                (ew * (1.0 - eh), 6 + bit(east) + 2 * bit(east + 2), east, 0),
                ((1.0 - ew) * eh, 2 + bit(2 * south) + 2 * bit(2 * south + 1), 0, south),
                (ew * eh, bit(2 * south + east), east, south),
            ];
            for (w, source, anchor_x, anchor_y) in sources {
                if w == 0.0 { continue }
                // Independent interiors, four fields for each edge orientation, and two vertices.
                // All source offsets are whole tiles so grain and masonry retain their direction.
                let seed = seed + (source * 131) as f64;
                let origin = 13 * source + 3;
                let wx = ((origin % 4) * size + tx + 4 * size - anchor_x * size - 1) % (4 * size);
                let wy = ((origin / 4 % 4) * size + ty + 4 * size - anchor_y * size - 1) % (4 * size);
                let (wx, wy) = (wx as f64, wy as f64);
                let (x, y) = (dp(wx, scale), dp(wy, scale));
                let n1 = pnoise(x, y, 8.0, seed, PERIOD_PX);
                let n2 = pnoise(x, y, 4.0, seed + 1.0, PERIOD_PX);
                let mut t = Texel { x, y, xi: (wx/scale).floor(), yi: (wy/scale).floor(), n1, n2,
                    r: hash_n(wx, wy, seed + 2.0), top, seed, scale, emission: None,
                    h: 0.0, st: top * 0.5 + (n1 - 0.5) * 1.4 + (n2 - 0.5) * 0.8 };
                if let Some(rc) = def.bake { recipe(&mut t, rc); }
                h += w * t.h;
                st += w * t.st;
                if matches!(def.bake, Some(BakeRecipe::Pools)) {
                    pooled_noise[0] += w * n1;
                    pooled_noise[1] += w * n2;
                    pooled_noise[2] += w * f64::from(t.r < 0.12);
                }
                if let Some(rgb) = t.emission {
                    for channel in 0..3 { light[channel] += rgb[channel] * w; }
                }
            }
            material[i] = base_mat as u8;
            if matches!(def.bake, Some(BakeRecipe::Pools)) {
                let [n1, n2, grain] = pooled_noise;
                if n1 < 0.38 {
                    h = 0.0;
                    st = 0.5;
                    material[i] = MAT::MARSH_POOL as u8;
                } else {
                    h = 0.02 + n2 * 0.02;
                    st = 1.5 + (n2 - 0.5) * 1.5 + grain;
                }
            }
            height[i] = h as f32;
            steps[i] = st as f32;
            if light != [0.0; 3] { emission[i] = Some(light); }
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
            let color = if matches!(def.bake, Some(BakeRecipe::Calm | BakeRecipe::Ripples | BakeRecipe::Pools | BakeRecipe::Chasm)) {
                let v = if matches!(def.bake, Some(BakeRecipe::Chasm)) { step.clamp(0.0, top) } else { ((step.clamp(0.0, top)*4.0 + 0.5).floor()) / 4.0 };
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

#[cfg(test)]
mod tests {
    use super::{ground_tile, GROUND_VARIANTS};

    #[test]
    fn wet_texels_keep_their_water_kind_across_the_shore() {
        let sea = ground_tile(content::T::DEEP,0.0,1.0);
        assert!(sea.emi.chunks_exact(4).all(|p| p[3] == model::MAT::SEA as u8));
        let mut pool = false;
        for v in 0..GROUND_VARIANTS {
            let marsh = ground_tile(content::T::SWAMP,v as f64,1.0);
            for p in marsh.emi.chunks_exact(4) {
                pool |= p[3] == model::MAT::MARSH_POOL as u8;
                assert!(p[3] == model::MAT::MARSH_POOL as u8 || p[3] == model::MAT::DIFFUSE as u8);
            }
        }
        assert!(pool);
    }

    #[test]
    fn compatible_corner_codes_have_identical_edge_stencils() {
        for &g in content::GROUND_IDS.iter() {
            for scale in [1.0, 2.0] {
                let frames: Vec<_> = (0..GROUND_VARIANTS).map(|v| ground_tile(g, v as f64, scale)).collect();
                for (i, a) in frames.iter().enumerate() {
                    for (j, b) in frames.iter().enumerate() {
                        for (mask, vertical, end) in [(5, true, false), (10, true, true), (3, false, false), (12, false, true)] {
                            if (i ^ j) & mask != 0 { continue }
                            for t in 0..a.w {
                                let edge = if end { a.w - 1 } else { 0 };
                                let p = if vertical { t * a.w + edge } else { edge * a.w + t };
                                for (ap, bp, bytes) in [(&a.alb,&b.alb,4),(&a.nrm,&b.nrm,4),(&a.emi,&b.emi,4),(&a.top,&b.top,2)] {
                                    assert_eq!(&ap[p*bytes..(p+1)*bytes], &bp[p*bytes..(p+1)*bytes], "ground {g}, {scale}x, codes {i}/{j}");
                                }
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
