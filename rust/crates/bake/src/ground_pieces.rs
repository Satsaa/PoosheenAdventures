//! Port of `demo/src/render/bake/ground.ts`, continued: the blend masks and the autotile pieces for
//! raised edges.

use crate::ground::{dp, ground_mat, ground_ramp, pmod, pnoise, N};
use crate::sdf::rgb;
use crate::sheet::{to_alpha, Sprite};
use model::{hash_n, MAT};
use content::{tile, CornerShape, GROUND_IDS};

/// Corner blend mask: a rounded quarter blob in corner `c` (0 NW, 1 NE, 2 SE, 3 SW) where a diagonal neighbour bleeds in.
pub fn corner_mask(c: u32, v: f64, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    let r = 4.5 + hash_n(f64::from(c), v, 95.0) * 2.0;
    for ty in 0..ns {
        for tx in 0..ns {
            let (x, y) = (dp(tx as f64, scale), dp(ty as f64, scale));
            let u = if c == 0 || c == 3 { x + 0.5 } else { N - (x + 0.5) };
            let w = if c == 0 || c == 1 { y + 0.5 } else { N - (y + 0.5) };
            soft_set(&mut s, tx, ty, libm::hypot(u, w) - r);
        }
    }
    s
}

/// How wide (design px) the soft band of a blend mask is on either side of its outline.
const BLEND_BAND: f64 = 3.5;
/// A blend mask texel from the signed distance to the mask's outline (negative inside): alpha is the
/// blend weight, 0.5 on the outline, falling to 0 and rising to 1 over BLEND_BAND px either side. A
/// hard cut (alpha below 0.5 discarded) is the outline itself; a height blend lets each ground's own
/// relief move the line within the band.
fn soft_set(s: &mut Sprite, tx: usize, ty: usize, sd: f64) {
    let wgt = (0.5 - sd / (2.0 * BLEND_BAND)).clamp(0.0, 1.0);
    if wgt <= 0.0 {
        return;
    }
    s.set(tx, ty, [255.0, 255.0, 255.0], 0.0, 0.0, 1.0, 0.0, None, 0.0);
    s.alb[(ty * s.w + tx) * 4 + 3] = to_alpha(wgt);
}

/// Edge blend mask: alpha = where the neighbour on side `dir` (0 N, 1 E, 2 S, 3 W) bleeds in. foam=true -> wider foam ring.
pub fn edge_mask(dir: u32, v: f64, foam: bool, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for k in 0..4 {
        let k = f64::from(k);
        let t = (k + 0.2 + hash_n(k, v, 91.0) * 0.6) / 4.0;
        let depth = 0.5 + hash_n(k, v, 92.0) * 1.8;
        let rad = 2.4 + hash_n(k, v, 93.0) * 2.0 + if foam { 1.3 } else { 0.0 };
        pts.push([t * N, depth - rad * 0.35, rad]);
    }
    for ty in 0..ns {
        for tx in 0..ns {
            let (x, y) = (dp(tx as f64, scale), dp(ty as f64, scale));
            // rotate so dir 0 is the north edge
            let (mut u, mut w) = (x + 0.5, y + 0.5);
            if dir == 1 {
                u = y + 0.5;
                w = N - (x + 0.5);
            } else if dir == 2 {
                u = N - (x + 0.5);
                w = N - (y + 0.5);
            } else if dir == 3 {
                u = N - (y + 0.5);
                w = x + 0.5;
            }
            // signed distance to the outline: the strip along the edge and the round bites into the tile
            let mut sd = w - if foam { 1.9 } else { 0.6 };
            for &[px, py, r] in &pts {
                sd = sd.min(libm::hypot(u - px, w - py) - r);
            }
            if foam {
                if sd < 0.0 {
                    s.set(tx, ty, [178.0, 198.0, 208.0], 0.0, 0.0, 1.0, 0.01, None, MAT::FOAM);
                }
            } else {
                soft_set(&mut s, tx, ty, sd);
            }
        }
    }
    s
}

// ---------------------------------------------------------------- autotile pieces for raised edges
// Every raised edge (dungeon wall, cave wall, cliff of any ground) is drawn from sheet pieces chosen by
// the composer from the 8 neighbours. All pieces are 16 px heightfield sprites like the ground tiles
// (albedo, normal, height, emissive), so lighting and shadows use them; real art can replace any key.

pub type Shape = CornerShape;
/// outer-corner radius in px per shape
pub fn shape_r(shape: Shape) -> f64 {
    match shape {
        Shape::Round => 3.0,
        Shape::Chamfer => 3.0,
        Shape::Rock => 5.0,
    }
}
/// `round` | `chamfer` | `rock`
pub fn shape_name(shape: Shape) -> &'static str {
    match shape {
        Shape::Round => "round",
        Shape::Chamfer => "chamfer",
        Shape::Rock => "rock",
    }
}
pub fn shape_of(g: u8) -> Shape {
    tile(g).shape
}
/// grounds that get raised-edge pieces
pub fn edge_grounds() -> Vec<u8> {
    GROUND_IDS.iter().copied().filter(|&g| tile(g).rims).collect()
}

/// is pixel (x, y) of a tile inside the cut-away part of corner c (0 NW, 1 NE, 2 SE, 3 SW)?
pub fn in_cut(shape: Shape, c: u32, x: f64, y: f64) -> bool {
    let r = shape_r(shape);
    let u = if c == 0 || c == 3 { x } else { N - x };
    let v = if c <= 1 { y } else { N - y };
    if u >= r || v >= r {
        return false;
    }
    if shape == Shape::Chamfer {
        u + v < r
    } else {
        libm::hypot(r - u, r - v) > r
    }
}
/// distance from pixel (x, y) to the cut edge of corner c (only meaningful near the corner)
fn arc_dist(shape: Shape, c: u32, x: f64, y: f64) -> f64 {
    let r = shape_r(shape);
    let u = if c == 0 || c == 3 { x } else { N - x };
    let v = if c <= 1 { y } else { N - y };
    if u >= r + 3.0 || v >= r + 3.0 {
        return 99.0;
    }
    if shape == Shape::Chamfer {
        #[allow(clippy::approx_constant)] // (the TS's own literal, not SQRT1_2)
        let k: f64 = 0.7071;
        (u + v - r) * k
    } else {
        r - libm::hypot(r - u, r - v)
    }
}

/// top silhouette mask `wm:<shape>:<bits>` (bits: 1 NW, 2 NE, 4 SE, 8 SW corners cut away)
pub fn top_mask(shape: Shape, bits: u32, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..ns {
        for tx in 0..ns {
            let (x, y) = (dp(tx as f64, scale), dp(ty as f64, scale));
            let mut cut = false;
            for c in 0..4 {
                if bits & (1 << c) != 0 && in_cut(shape, c, x + 0.5, y + 0.5) {
                    cut = true;
                }
            }
            if !cut {
                s.set(tx, ty, [255.0, 255.0, 255.0], 0.0, 0.0, 1.0, 0.0, None, 0.0);
            }
        }
    }
    s
}

/// The kind of a rim piece: a straight edge, an outer corner or an inner corner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RimKind {
    E,
    Oc,
    Ic,
}

/// Rim piece of a raised top: `w:<g>:e<0-3>` straight edge N E S W, `w:<g>:oc<0-3>` outer corner (rim
/// along the cut), `w:<g>:ic<0-3>` inner corner (the rim turning a concave corner). Corners 0 NW 1 NE 2 SE 3 SW.
pub fn rim_piece(g: u8, kind: RimKind, i: u32, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    let ramp = tile(g).coping.unwrap_or_else(|| ground_ramp(g));
    let top = ramp.len() as f64 - 1.0;
    let shape = shape_of(g);
    let wall = shape == Shape::Chamfer;
    let rw = if wall { 3.0 } else { 2.0 };
    let mat = if ground_mat(g) == MAT::FOLIAGE { MAT::FOLIAGE } else { MAT::DIFFUSE };
    let put = |s: &mut Sprite, x: usize, y: usize, st: f64, nx: f64, ny: f64, h: f64| s.set(x, y, rgb(ramp[top.min(st).max(0.0) as usize]), nx, ny, 1.0, h, None, mat);
    let fi = f64::from(i);
    for ty in 0..ns {
        for tx in 0..ns {
            let (x, y) = (dp(tx as f64, scale), dp(ty as f64, scale));
            let (px, py) = (x + 0.5, y + 0.5);
            // per-texel grain
            let j = if hash_n(tx as f64, ty as f64, f64::from(g) * 7.0 + fi) < 0.2 { -1.0 } else { 0.0 };
            match kind {
                RimKind::E => {
                    // lit lip on north / west, a dark seam on east, a thin highlight on the south lip
                    if i == 0 && py < rw {
                        put(&mut s, tx, ty, top + j, 0.0, -0.8, 0.04);
                    } else if i == 0 && py < rw + 1.0 {
                        put(&mut s, tx, ty, 0.0, 0.0, 0.3, 0.0);
                    } else if i == 3 && px < rw {
                        put(&mut s, tx, ty, top - 1.0 + j, -0.8, 0.0, 0.04);
                    } else if i == 3 && px < rw + 1.0 {
                        put(&mut s, tx, ty, 0.0, 0.3, 0.0, 0.0);
                    } else if i == 1 && px > N - 1.5 {
                        put(&mut s, tx, ty, 0.0, 0.9, 0.0, 0.0);
                    } else if i == 2 && py > N - 1.5 {
                        put(&mut s, tx, ty, top - 1.0, 0.0, 0.8, 0.02);
                    }
                }
                RimKind::Oc => {
                    if in_cut(shape, i, px, py) {
                        continue;
                    }
                    let d = arc_dist(shape, i, px, py);
                    let north = i <= 1;
                    let nx = if i == 0 || i == 3 { -0.6 } else { 0.6 };
                    let ny = if north { -0.6 } else { 0.6 };
                    if d < (if north { rw } else { 1.2 }) {
                        put(&mut s, tx, ty, if north { top + j } else { top - 2.0 }, nx, ny, 0.03);
                    } else if north && d < rw + 1.0 {
                        put(&mut s, tx, ty, 0.0, 0.0, 0.0, 0.0);
                    }
                }
                RimKind::Ic => {
                    let u = if i == 0 || i == 3 { px } else { N - px };
                    let v = if i <= 1 { py } else { N - py };
                    if u < rw && v < rw {
                        put(&mut s, tx, ty, if i <= 1 { top + j } else { top - 2.0 }, if i == 0 || i == 3 { -0.5 } else { 0.5 }, if i <= 1 { -0.5 } else { 0.5 }, 0.03);
                    }
                }
            }
        }
    }
    s
}

/// Grounds whose raised tops carry a parapet under the open sky: built walls that stand as ramparts.
pub fn parapet_grounds() -> Vec<u8> {
    GROUND_IDS.iter().copied().filter(|&g| tile(g).walls.is_some_and(|w| w.overworld == Some(content::WallStyleName::Rampart))).collect()
}

/// Parapet piece of a rampart's walk, `pp:<g>:<0-3>`: the battlement along the walk's N E S W edge,
/// where the wall's face begins. Merlons six px long stand two px apart, in step from tile to tile
/// and whole at every corner; each is a block over the walk (its height is in the sprite, so the
/// lighting shades it), with the shadow it casts on the walk behind it along the north and west.
pub fn parapet_piece(g: u8, dir: u32, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    let ramp = tile(g).coping.unwrap_or_else(|| ground_ramp(g));
    let top = ramp.len() - 1;
    for ty in 0..ns {
        for tx in 0..ns {
            let (px, py) = (dp(tx as f64, scale) + 0.5, dp(ty as f64, scale) + 0.5);
            // across: px in from the walk's edge; along: px along it
            let (across, along) = match dir {
                0 => (py, px),
                1 => (N - px, py),
                2 => (N - py, px),
                _ => (px, py),
            };
            let merlon = pmod(along + 3.0, 8.0) < 6.0;
            // (lit from the north-west: an outward normal on the lit sides, the far sides in shade)
            let (nx, ny) = match dir {
                0 => (0.0, -0.5),
                1 => (0.5, 0.0),
                2 => (0.0, 0.5),
                _ => (-0.5, 0.0),
            };
            let grain = if hash_n(tx as f64, ty as f64, f64::from(g) * 11.0 + f64::from(dir)) < 0.18 { 1 } else { 0 };
            if across < 3.0 {
                if merlon {
                    // the block's top, its inner edge a step darker so it reads as standing
                    let tone = if across >= 2.0 && dir != 0 && dir != 3 { top } else if across >= 2.0 { top - 1 } else { top - grain };
                    s.set(tx, ty, rgb(ramp[tone]), nx * 0.4, ny * 0.4, 1.0, 0.16, None, MAT::DIFFUSE);
                } else {
                    // the embrasure: the low wall between two merlons
                    s.set(tx, ty, rgb(ramp[1]), nx, ny, 1.0, 0.05, None, MAT::DIFFUSE);
                }
            } else if across < 4.0 && dir % 3 == 0 && merlon {
                s.set(tx, ty, rgb(ramp[0]), 0.0, 0.0, 1.0, 0.0, None, MAT::DIFFUSE);
            }
        }
    }
    s
}

/// Bake the wall-foot shadow or upper lip at the output texel centres, including the corner union.
pub fn wall_overlay(bits: u32, upper: bool, scale: f64) -> Sprite {
    let n = (N*scale) as usize;
    let mut sprite = Sprite::new(n,n,0.,0.);
    sprite.scale = scale;
    for y in 0..n { for x in 0..n {
        let u = (x as f64+0.5)/scale;
        let v = (y as f64+0.5)/scale;
        let mut alpha:f64 = 0.;
        for (dir,(distance,along)) in [(v,u),(N-u,v),(N-v,N-u),(u,N-v)].into_iter().enumerate() {
            if bits & (1<<dir)==0 {continue;}
            let grain = pnoise(along,0.,2.,if upper {39.} else {19.},N);
            let width = if upper {1.15+grain*0.65} else {2.85+grain*1.15};
            let t = (1.-distance/width).max(0.);
            alpha = alpha.max(t*t*(3.-2.*t)*(0.72+0.28*grain));
        }
        sprite.alb[(y*n+x)*4+3]=(255.*alpha).round() as u8;
    }}
    sprite
}

/// Native cliff contact on the adjoining flat grid cell. The red channel identifies
/// the shaded crest profile to the sprite shader, including when it overlays a material blend.
pub fn cliff_contact(bits: u32, scale: f64) -> Sprite {
    let n = (N * scale) as usize;
    let mut sprite = Sprite::new(n, n, 0., 0.);
    sprite.scale = scale;
    for y in 0..n {
        for x in 0..n {
            let d = [y, n - 1 - x, n - 1 - y, x].into_iter().enumerate()
                .filter_map(|(dir, d)| (bits & (1 << dir) != 0).then_some(d))
                .min().unwrap_or(n);
            if (d as f64) < scale {
                let i = (y*n+x)*4;
                sprite.alb[i] = 255;
                sprite.alb[i+3] = (64. * (1.-(d as f64+0.5)/scale)).round() as u8;
            }
        }
    }
    sprite
}

/// Inner-corner blend mask `mi:<c>`: fills the concave corner where two edges of the same neighbour meet.
pub fn inner_mask(c: u32, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..ns {
        for tx in 0..ns {
            let (x, y) = (dp(tx as f64, scale), dp(ty as f64, scale));
            let u = if c == 0 || c == 3 { x + 0.5 } else { N - (x + 0.5) };
            let v = if c <= 1 { y + 0.5 } else { N - (y + 0.5) };
            // inside: u < 7, v < 7 and outside the round of radius 3.5 about (7, 7)
            soft_set(&mut s, tx, ty, (u - 7.0).max(v - 7.0).max(3.5 - libm::hypot(7.0 - u, 7.0 - v)));
        }
    }
    s
}
