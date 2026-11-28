//! Port of `demo/src/render/terrain.ts`.
//! Per-dimension terrain metadata shared by the renderer and the view: visual elevation (walls raised
//! above their floor), cliff face heights, the zone that owns each tile (for fog) and the coastline
//! outline used by the stacked-world ghost overlay.

use canon::{F32a, I32a};
use content::{is_land, T};
use jsnum::{fround, math};
use pcore::types::{DimKind, Dimension};
use std::cell::RefCell;
use std::collections::HashMap;

// ------------------------------------------------------------------ the shape of raised ground
// The model itself lives in core/shape.ts, shared with the tile checker and the generator.
// Here: the face sizes the graphics settings choose (the picture may differ from the rules'
// defaults, the model never does).
pub use shape::shape::{is_wall_g, surface_px, tile_fits, tile_kinds, WallPattern, WallPatterns, WallShape, KIND};
use shape::shape::{patterns_for, ve_at, DEFAULT_WALLS};

pub struct DimRender<'a> {
    pub dim: &'a Dimension,
    /** bake px per tile */
    pub s: f64,
    /** bake px per elevation step */
    pub h: f64,
    /** elevation step in tile units (H / S) */
    pub h_t: f64,
    /** visual elevation per tile; VOID tiles hold voidElev */
    pub ve: F32a,
    pub void_elev: f64,
    pub max_ve: f64,
    /** bake px above row 0 */
    pub top: f64,
    pub seed: f64,
    /** total bake height in px (the bake itself is painted in chunks, see flatChunks.ts) */
    pub h_px: f64,
    /** zone index owning each tile (solid tiles: majority of walkable neighbours), -1 none */
    pub owner: I32a,
    /** face height (elev units) below each tile */
    pub face_h: F32a,
    /** world-space vertical bounds (tile units) of the bake */
    pub y0: f64,
    pub y1: f64,
}

/// Flat bake resolution: fixed, the bake is chunked so dimension size does not matter.
fn bake_size(_dim: &Dimension) -> f64 {
    20.0
}

/// `computeVe`: `{ ve, voidElev, maxVe }`
pub struct Ve {
    pub ve: F32a,
    pub void_elev: f64,
    pub max_ve: f64,
}

pub fn compute_ve(dim: &Dimension) -> Ve {
    let n = (dim.w * dim.h) as usize;
    let ground = &dim.ground;
    let mut ve = F32a::new(n);
    // one rule for how high a tile is drawn, shared with everything that reasons about the terrain
    for i in 0..n {
        ve[i] = fround(ve_at(dim, i)) as f32;
    }
    let (mut min_e, mut max_e) = (999.0, -999.0);
    for i in 0..n {
        if ground[i] == T::VOID {
            continue;
        }
        let v = f64::from(ve[i]);
        if v < min_e {
            min_e = v;
        }
        if v > max_e {
            max_e = v;
        }
    }
    if min_e == 999.0 {
        min_e = 0.0;
        max_e = 0.0;
    }
    let void_elev = min_e
        - match dim.kind {
            DimKind::Sky => 2.4,
            DimKind::Overworld => 0.7,
            _ => 0.9,
        };
    for i in 0..n {
        if ground[i] == T::VOID {
            ve[i] = fround(void_elev) as f32;
        }
    }
    Ve { ve, void_elev, max_ve: max_e }
}

pub fn compute_owner(dim: &Dimension) -> I32a {
    let (w, h) = (dim.w as usize, dim.h as usize);
    let (zone, ground) = (&dim.zone, &dim.ground);
    let n = w * h;
    let mut owner = I32a(vec![-1; n]);
    for i in 0..n {
        if zone[i] >= 0 {
            owner[i] = zone[i];
        }
    }
    let mut q: Vec<usize> = Vec::new();
    // (looked up only, never iterated)
    let mut counts: HashMap<i32, i32> = HashMap::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if owner[i] >= 0 || ground[i] == T::VOID {
                continue;
            }
            counts.clear();
            let (mut best, mut bc) = (-1, 0);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (xx, yy) = (x as i64 + dx, y as i64 + dy);
                    if (dx == 0 && dy == 0) || xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                        continue;
                    }
                    let z = zone[yy as usize * w + xx as usize];
                    if z < 0 {
                        continue;
                    }
                    let c = counts.get(&z).copied().unwrap_or(0) + 1;
                    counts.insert(z, c);
                    if c > bc {
                        bc = c;
                        best = z;
                    }
                }
            }
            if best >= 0 {
                owner[i] = best;
            }
        }
    }
    for i in 0..n {
        if owner[i] >= 0 {
            q.push(i);
        }
    }
    let mut qi = 0;
    while qi < q.len() {
        let i = q[qi];
        qi += 1;
        let (x, y) = (i % w, i / w);
        let nb = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
        for j in nb.into_iter().flatten() {
            if owner[j] >= 0 || ground[j] == T::VOID {
                continue;
            }
            owner[j] = owner[i];
            q.push(j);
        }
    }
    owner
}

// ------------------------------------------------------------------ bake

/// Metadata (elevation, faces, owner zones, bounds) without painting; paint lazily with paintDimRender.
pub fn build_dim_render(dim: &Dimension, seed: f64) -> DimRender<'_> {
    let s = bake_size(dim);
    let hh = math::round(s * 0.4);
    let (w, h) = (dim.w as usize, dim.h as usize);
    let Ve { ve, void_elev, max_ve } = compute_ve(dim);
    let top = math::ceil(math::max(0.0, max_ve) * hh + s * 1.1);
    let bottom = math::ceil((max_ve - void_elev) * hh + s * 0.5);
    let mut face_h = F32a::new(w * h);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if dim.ground[i] == T::VOID {
                continue;
            }
            let e_s = if y + 1 < h { f64::from(ve[i + w]) } else { void_elev };
            if e_s < f64::from(ve[i]) {
                face_h[i] = fround(f64::from(ve[i]) - e_s) as f32;
            }
        }
    }
    let ch = top + dim.h * s + bottom;
    DimRender { dim, s, h: hh, h_t: hh / s, ve, void_elev, max_ve, top, seed, h_px: ch, owner: compute_owner(dim), face_h, y0: -top / s, y1: (ch - top) / s }
}

// ------------------------------------------------------------------ ghost layers

/// Coastline / land outline of a dimension in tile units. The TS builds a `Path2D` of
/// `moveTo(a, b); lineTo(c, d)` segments; here each segment is `[a, b, c, d]`, in the same order.
pub fn build_outline(src: &Dimension) -> Vec<[f64; 4]> {
    let (w, h) = (src.w as i64, src.h as i64);
    let land = |x: i64, y: i64| -> bool {
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        is_land(src.ground[(y * w + x) as usize])
    };
    let mut p = Vec::new();
    for y in 0..=h {
        let mut run = -1;
        for x in 0..=w {
            let edge = x < w && land(x, y - 1) != land(x, y);
            if edge && run < 0 {
                run = x;
            }
            if !edge && run >= 0 {
                p.push([run as f64, y as f64, x as f64, y as f64]);
                run = -1;
            }
        }
    }
    for x in 0..=w {
        let mut run = -1;
        for y in 0..=h {
            let edge = y < h && land(x - 1, y) != land(x, y);
            if edge && run < 0 {
                run = y;
            }
            if !edge && run >= 0 {
                p.push([x as f64, run as f64, x as f64, y as f64]);
                run = -1;
            }
        }
    }
    p
}

thread_local! {
    static WALL_SHAPE: RefCell<WallShape> = const { RefCell::new(DEFAULT_WALLS) };
}

pub fn wall_patterns(dim: &Dimension) -> WallPatterns {
    WALL_SHAPE.with(|s| patterns_for(dim.kind, &s.borrow()))
}

/// Returns true if the shape changed, in which case layouts and terrain chunks must be rebuilt.
pub fn set_wall_shape(next: WallShape) -> bool {
    WALL_SHAPE.with(|s| {
        let same = *s.borrow() == next;
        *s.borrow_mut() = next;
        !same
    })
}
