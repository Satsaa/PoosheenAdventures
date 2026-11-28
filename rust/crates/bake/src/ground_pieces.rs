//! Port of `demo/src/render/bake/ground.ts`, continued: the blend masks and the autotile pieces for
//! raised edges.

use crate::ground::{dp, face_strip, ground_mat, ground_ramp, FACE_PX, N};
use crate::sdf::{hash_n, rgb};
use crate::sheet::{to_alpha, Sprite, MAT};
use content::{tile, CornerShape, GROUND_IDS};
use jsnum::{math, to_u8_clamped};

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
            soft_set(&mut s, tx, ty, math::hypot2(u, w) - r);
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
    let wgt = math::max(0.0, math::min(1.0, 0.5 - sd / (2.0 * BLEND_BAND)));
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
                sd = math::min(sd, math::hypot2(u - px, w - py) - r);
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
        math::hypot2(r - u, r - v) > r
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
        let k = 0.7071;
        (u + v - r) * k
    } else {
        r - math::hypot2(r - u, r - v)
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
    let put = |s: &mut Sprite, x: usize, y: usize, st: f64, nx: f64, ny: f64, h: f64| s.set(x, y, rgb(ramp[math::max(0.0, math::min(top, st)) as usize]), nx, ny, 1.0, h, None, mat);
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

pub const FACE_OFF: f64 = 3.0;
/// South face piece `wf:<g>:<L><R>` with end types p (continues), o (outer corner: the face follows the
/// rounded / chamfered top corner, columns recede and shift up), i (inner corner: a darker crease).
/// FACE_OFF extra rows on top hold the shifted columns of 'o' ends; rows FACE_OFF.. match `f:<g>` rows.
pub fn face_piece(g: u8, v: f64, l: char, r_: char, scale: f64) -> Sprite {
    let base = face_strip(g, v, scale);
    let ns = (N * scale) as usize;
    let fo = (FACE_OFF * scale) as usize;
    let fp = (FACE_PX * scale) as usize;
    let mut s = Sprite::new(ns, fp + fo, 0.0, fo as f64);
    s.scale = scale;
    let shape = shape_of(g);
    let r = shape_r(shape);
    let recede = |u: f64| {
        if u >= r {
            0.0
        } else if shape == Shape::Chamfer {
            r - u
        } else {
            r - math::sqrt(math::max(0.0, r * r - (r - u) * (r - u)))
        }
    };
    for x in 0..ns {
        let xd = dp(x as f64, scale);
        let (ul, ur) = (xd + 0.5, N - xd - 0.5);
        // upward shift of this column, in texels
        let d = math::round(math::max(if l == 'o' { recede(ul) } else { 0.0 }, if r_ == 'o' { recede(ur) } else { 0.0 }) * scale);
        let shade_l = if l == 'o' && ul < r {
            1.25
        } else if l == 'i' && ul < 2.0 {
            if ul < 1.0 {
                0.5
            } else {
                0.72
            }
        } else {
            1.0
        };
        let shade_r = if r_ == 'o' && ur < r {
            0.6
        } else if r_ == 'i' && ur < 2.0 {
            if ur < 1.0 {
                0.5
            } else {
                0.72
            }
        } else {
            1.0
        };
        let k = shade_l * shade_r;
        for row in 0..fp {
            let so = (row * ns + x) * 4;
            if base.alb[so + 3] == 0 {
                continue;
            }
            let dr = (row + fo) as f64 - d;
            if dr < 0.0 || dr >= (fp + fo) as f64 - d {
                continue;
            }
            let di = (dr as usize * ns + x) * 4;
            s.alb[di] = to_u8_clamped(math::min(255.0, f64::from(base.alb[so]) * k));
            s.alb[di + 1] = to_u8_clamped(math::min(255.0, f64::from(base.alb[so + 1]) * k));
            s.alb[di + 2] = to_u8_clamped(math::min(255.0, f64::from(base.alb[so + 2]) * k));
            s.alb[di + 3] = 255;
            let mut nx = f64::from(base.nrm[so]) / 127.5 - 1.0;
            if l == 'o' && ul < r {
                nx -= 0.7;
            }
            if r_ == 'o' && ur < r {
                nx += 0.7;
            }
            if l == 'i' && ul < 2.0 {
                nx += 0.5;
            }
            if r_ == 'i' && ur < 2.0 {
                nx -= 0.5;
            }
            let ny = f64::from(base.nrm[so + 1]) / 127.5 - 1.0;
            let nz = f64::from(base.nrm[so + 2]) / 127.5 - 1.0;
            let ln = crate::sheet::or1(math::hypot3(nx, ny, nz));
            s.nrm[di] = to_u8_clamped((nx / ln) * 127.5 + 127.5);
            s.nrm[di + 1] = to_u8_clamped((ny / ln) * 127.5 + 127.5);
            s.nrm[di + 2] = to_u8_clamped((nz / ln) * 127.5 + 127.5);
            s.nrm[di + 3] = base.nrm[so + 3];
            for c in 0..4 {
                s.emi[di + c] = base.emi[so + c];
            }
        }
    }
    s
}

/// Wall-foot base `wb:<bits>` (bits 1 N, 2 E, 4 W, 8 NW, 16 NE: which neighbours are higher): an albedo
/// multiplier for the ground at the foot of a wall or cliff (white = unchanged), with matching inner and
/// outer corners.
pub fn base_piece(bits: u32, scale: f64) -> Sprite {
    let ns = (N * scale) as usize;
    let mut s = Sprite::new(ns, ns, 0.0, 0.0);
    s.scale = scale;
    for ty in 0..ns {
        for tx in 0..ns {
            let (px, py) = (dp(tx as f64, scale) + 0.5, dp(ty as f64, scale) + 0.5);
            let mut k = 0.0;
            if bits & 1 != 0 {
                k = math::max(k, 1.0 - py / 3.5);
            }
            if bits & 2 != 0 {
                k = math::max(k, 1.0 - (N - px) / 2.5);
            }
            if bits & 4 != 0 {
                k = math::max(k, 1.0 - px / 2.5);
            }
            if bits & 8 != 0 {
                k = math::max(k, 1.0 - math::hypot2(px, py) / 3.5);
            }
            if bits & 16 != 0 {
                k = math::max(k, 1.0 - math::hypot2(N - px, py) / 3.5);
            }
            let m = math::round(255.0 * (1.0 - math::max(0.0, math::min(1.0, k)) * 0.45));
            s.set(tx, ty, [m, m, math::min(255.0, m + 6.0)], 0.0, 0.0, 1.0, 0.0, None, 0.0);
        }
    }
    s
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
            soft_set(&mut s, tx, ty, math::max_n(&[u - 7.0, v - 7.0, 3.5 - math::hypot2(7.0 - u, 7.0 - v)]));
        }
    }
    s
}
