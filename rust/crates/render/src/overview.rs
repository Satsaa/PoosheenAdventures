//! Port of `demo/src/render/overview.ts`, and of the overview colours the lit renderer takes from
//! the atlas (`atlasColors` in `demo/src/render/lit/renderer.ts`, here so the renderer and the
//! parity stage share it).
//!
//! Low-resolution overview of a whole dimension, built straight from tile data (no sprites):
//! 1-4 px per tile with the same elevation lift and cliff faces as the full-res terrain.
//! Used for zoomed-out views, as the placeholder for chunks not composed yet, and as the
//! source of the stacked-world ghost layer. Shared by the lit (G-buffer layers) and flat
//! (pre-shaded RGBA) paths.

use crate::terrain::{surface_px, WallPatterns, KIND};
use crate::util::hash2;
use bake::ground::ground_mat;
use bake::sheet::AssetSheet;
use canon::{Canon, U8a};
use content::{prop, prop_key, tile, CRYSTAL_LIGHT, T};
use jsnum::{math, to_u8};
use pcore::types::Dimension;
use std::collections::HashMap;

pub type Rgb = [f64; 3];

pub trait OverviewColors {
    fn ground(&mut self, g: u8) -> Rgb;
    fn face(&mut self, g: u8) -> Rgb;
    /// colour a prop adds to its tile (None = none)
    fn deco(&mut self, d: u8, g: u8) -> Option<Rgb>;
    /// emitted colour of a tile (lava, crystals, windows)
    fn emit(&mut self, g: u8, d: u8, x: f64, y: f64) -> Option<Rgb>;
    /// material id of a ground (lit path)
    fn mat(&mut self, g: u8) -> f64;
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Overview {
    /** px per tile */
    pub opx: f64,
    pub w: f64,
    pub h: f64,
    /** tiles above row 0 */
    pub top_t: f64,
    pub alb: U8a,
    /** world normal + height (lit only) */
    pub nrm: Option<U8a>,
    pub emi: Option<U8a>,
    pub tid: Option<U8a>,
    #[canon(skip)]
    pub ms: f64,
}

pub fn overview_px(w: f64, h: f64, max_tex: f64) -> f64 {
    let by_mem = math::floor(math::sqrt(1.6e6 / math::max(1.0, w * h)));
    let by_tex = math::floor((max_tex - 8.0) / math::max(w, h + 8.0));
    math::max(1.0, math::min(4.0, math::min(by_mem, by_tex)))
}

/// the sloped sides of raised ground, as the full-detail terrain draws them
pub struct OverviewShape<'a> {
    pub lift_px: &'a [i16],
    pub kind: &'a [u8],
    pub fits: &'a [u8],
    pub walls: &'a WallPatterns,
}

/// - `lift`: per-tile lift in tiles (same as the full-res renderer uses)
/// - `void_lift`: lift of VOID / out-of-map (for faces at the map edge)
/// - `top_t`: tiles of margin above row 0 (must match the renderer's layout top / 16)
/// - `extra_t`: tiles of margin below the last row
pub fn build_overview(dim: &Dimension, lift: &[f32], void_lift: f64, top_t: f64, extra_t: f64, opx: f64, col: &mut dyn OverviewColors, lit: bool, shape: Option<&OverviewShape>) -> Overview {
    let t0 = pcore::env::perf_now();
    let (w, h) = (dim.w, dim.h);
    let (ground, deco) = (&dim.ground, &dim.deco);
    let ow = dim.w as f64 * opx;
    let oh = math::ceil((top_t + dim.h as f64 + extra_t) * opx);
    let n = (ow * oh) as usize;
    let mut alb = U8a::new(n * 4);
    let mut nrm = lit.then(|| U8a::new(n * 4));
    let mut emi = lit.then(|| U8a::new(n * 4));
    let mut tid = lit.then(|| U8a::new(n * 4));

    let mut put = |px: f64, py: f64, c: Rgb, top: bool, hgt: f64, e: Option<Rgb>, mat: f64, tx: f64, ty: f64, _shade: f64| {
        if px < 0.0 || py < 0.0 || px >= ow || py >= oh {
            return;
        }
        let o = ((py * ow + px) * 4.0) as usize;
        alb[o] = to_u8(c[0]);
        alb[o + 1] = to_u8(c[1]);
        alb[o + 2] = to_u8(c[2]);
        alb[o + 3] = 255;
        if let Some(nrm) = nrm.as_mut() {
            nrm[o] = 128;
            nrm[o + 1] = if top { 128 } else { 255 };
            nrm[o + 2] = if top { 255 } else { 128 };
            nrm[o + 3] = to_u8(math::max(0.0, math::min(255.0, math::round((hgt + 1.0) * 40.0))));
            let emi = emi.as_mut().unwrap();
            emi[o] = e.map_or(0, |e| to_u8(e[0]));
            emi[o + 1] = e.map_or(0, |e| to_u8(e[1]));
            emi[o + 2] = e.map_or(0, |e| to_u8(e[2]));
            emi[o + 3] = to_u8(mat);
            let tid = tid.as_mut().unwrap();
            tid[o] = to_u8(f64::from(jsnum::conv::and(tx, 255.0)));
            tid[o + 1] = to_u8(f64::from(jsnum::conv::and(ty, 255.0)));
            tid[o + 2] = to_u8(f64::from(jsnum::shr(tx, 8.0)) + f64::from(jsnum::shr(ty, 8.0)) * 16.0);
            tid[o + 3] = 0;
        }
    };
    let mix = |a: Rgb, b: Rgb, t: f64| -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] };
    // (the TS caches the mixes by colour object: the same values either way)
    let mixed = |a: Rgb, b: Rgb| mix(a, b, 0.75);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let g = ground[i];
            if g == T::VOID {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            let l = f64::from(lift[i]);
            let oy0 = math::round((top_t + yf) * opx);
            let ls = if y + 1 < h && ground[i + w] != T::VOID { f64::from(lift[i + w]) } else { void_lift };
            let _oy1 = math::round((top_t + yf + 1.0 - math::min(l, ls)) * opx);
            let base = col.ground(g);
            let d = deco[i];
            let dc = if d != 0 { col.deco(d, g) } else { None };
            let e = col.emit(g, d, xf, yf);
            let mat = col.mat(g);
            let shade_top = 1.0 + math::max(-0.3, math::min(0.25, l * 0.12));
            let jit = 0.94 + hash2(xf, yf, 5.0) * 0.12;
            let sloped = shape.is_some_and(|s| (s.kind[i] & KIND::SLOPED) != 0);
            if sloped {
                // sample the surface north to south and put every sample where the projection takes it:
                // a face that leans toward the camera stretches, so there are three samples per pixel row
                let sh = shape.unwrap();
                let (fc, rows, lpx) = (col.face(g), opx, f64::from(sh.lift_px[i]));
                let mut sy = 0.0;
                while sy < rows {
                    let mut px = 0.0;
                    while px < opx {
                        let (fx, fy) = (((px + 0.5) / opx) * 16.0, ((sy + 0.5) / rows) * 16.0);
                        let hh = surface_px(dim, sh.lift_px, sh.kind, sh.fits, *sh.walls, x as i32, y as i32, fx, fy);
                        let top = hh >= lpx - 0.3;
                        let row = oy0 + sy;
                        let mut c = if top { base } else { fc };
                        if let (true, Some(dc)) = (top, dc) {
                            if opx == 1.0 || (px + sy) % 2.0 == 0.0 {
                                c = mixed(base, dc);
                            }
                        }
                        put(xf * opx + px, row, c, top, hh / 16.0, if top { e } else { None }, if top { mat } else { 0.0 }, xf, yf, if top { shade_top * jit } else { 0.62 });
                        px += 1.0;
                    }
                    sy += 1.0;
                }
            } else {
                let mut py = 0.0;
                while py < opx {
                    let mut px = 0.0;
                    while px < opx {
                        let mut c = base;
                        if let Some(dc) = dc {
                            if opx == 1.0 || (px + py) % 2.0 == 0.0 || py == 0.0 {
                                c = mixed(base, dc);
                            }
                        }
                        put(xf * opx + px, oy0 + py, c, true, l, e, mat, xf, yf, shade_top * jit);
                        px += 1.0;
                    }
                    py += 1.0;
                }
            }
            // (the TS keeps a switched-off branch here that drew the cliff face below: `if (false && ...)`)
            // tall props poke above their tile
            let up = prop(d).and_then(|p| p.pokes).unwrap_or(0.0);
            if let (Some(dc), true) = (dc, up != 0.0 && !up.is_nan()) {
                let n2 = math::max(1.0, math::round(up * opx));
                let mut py = 1.0;
                while py <= n2 {
                    let mut px = 0.0;
                    while px < opx {
                        if opx < 3.0 || (px > 0.0 && px < opx - 1.0) {
                            put(xf * opx + px, oy0 - py, dc, true, l + 0.5, e, 5.0, xf, yf, 1.05 * jit);
                        }
                        px += 1.0;
                    }
                    py += 1.0;
                }
            }
        }
    }
    Overview { opx, w: ow, h: oh, top_t, alb, nrm, emi, tid, ms: pcore::env::perf_now() - t0 }
}

// ------------------------------------------------------------------ atlasColors (lit/renderer.ts)

/// average sprite colours of the atlas, for the overview
pub struct AtlasColors<'s> {
    sheet: &'s AssetSheet,
    under: bool,
    // (all looked up only, never iterated)
    cache: HashMap<AvgKey, Option<Rgb>>,
    g_c: HashMap<u8, Rgb>,
    f_c: HashMap<u8, Rgb>,
    d_c: HashMap<u32, Option<Rgb>>,
}

/// what `avg` averages: a frame's key, the layer, and the rows of it
type AvgKey = (String, Layer, Option<(u32, u32)>);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    Alb,
    Emi,
}

pub fn atlas_colors(sheet: &AssetSheet, under: bool) -> AtlasColors<'_> {
    AtlasColors { sheet, under, cache: HashMap::new(), g_c: HashMap::new(), f_c: HashMap::new(), d_c: HashMap::new() }
}

impl AtlasColors<'_> {
    /// the average colour of a frame's opaque texels (`rows`: only rows from..to of it)
    fn avg(&mut self, key: &str, layer: Layer, rows: Option<(u32, u32)>) -> Option<Rgb> {
        let ck = (key.to_owned(), layer, rows);
        if let Some(c) = self.cache.get(&ck) {
            return *c;
        }
        let s = self.sheet;
        let f = s.frames.get(key).and_then(|l| l.first());
        let (mut r, mut g, mut b, mut n) = (0.0, 0.0, 0.0, 0.0);
        if let Some(f) = f {
            let src = if layer == Layer::Alb { &s.albedo } else { &s.emissive };
            // (a frame's size is in px; its texels are f.s times as many)
            let y_end = rows.map_or(f.h, |r| math::min(f.h, f64::from(r.1))) * f.s;
            let mut y = rows.map_or(0.0, |r| f64::from(r.0)) * f.s;
            while y < y_end {
                let mut x = 0.0;
                while x < f.w * f.s {
                    let o = (((f.y + y) * s.w as f64 + f.x + x) * 4.0) as usize;
                    x += 1.0;
                    if s.albedo[o + 3] == 0 {
                        continue;
                    }
                    r += f64::from(src[o]);
                    g += f64::from(src[o + 1]);
                    b += f64::from(src[o + 2]);
                    n += 1.0;
                }
                y += 1.0;
            }
        }
        let c = if n != 0.0 { Some([r / n, g / n, b / n]) } else { None };
        self.cache.insert(ck, c);
        c
    }
}

impl OverviewColors for AtlasColors<'_> {
    fn ground(&mut self, g: u8) -> Rgb {
        if let Some(c) = self.g_c.get(&g) {
            return *c;
        }
        let c = self.avg(&format!("g:{g}"), Layer::Alb, None).unwrap_or([90.0, 90.0, 90.0]);
        self.g_c.insert(g, c);
        c
    }
    fn face(&mut self, g: u8) -> Rgb {
        if let Some(c) = self.f_c.get(&g) {
            return *c;
        }
        let c = self.avg(&format!("f:{g}"), Layer::Alb, Some((3, 14))).unwrap_or([40.0, 30.0, 30.0]);
        self.f_c.insert(g, c);
        c
    }
    fn deco(&mut self, d: u8, g: u8) -> Option<Rgb> {
        let ck = u32::from(d) * 32 + u32::from(g);
        if let Some(c) = self.d_c.get(&ck) {
            return *c;
        }
        let c = match prop(d).and_then(|p| p.overview_color) {
            Some(oc) => Some([oc[0], oc[1], oc[2]]),
            None => self.avg(&prop_key(d, g, self.under), Layer::Alb, None),
        };
        self.d_c.insert(ck, c);
        c
    }
    fn emit(&mut self, g: u8, d: u8, x: f64, y: f64) -> Option<Rgb> {
        if tile(g).glows {
            return self.avg(&format!("g:{g}"), Layer::Emi, None);
        }
        let pe = prop(d).and_then(|p| p.emit)?;
        if pe.under && !self.under {
            return None;
        }
        if pe.crystal {
            let c = CRYSTAL_LIGHT[((x * 7.0 + y * 13.0) % CRYSTAL_LIGHT.len() as f64) as usize];
            return Some([c[0] * 140.0, c[1] * 140.0, c[2] * 140.0]);
        }
        let rgb = pe.rgb.unwrap();
        Some([rgb[0], rgb[1], rgb[2]])
    }
    fn mat(&mut self, g: u8) -> f64 {
        ground_mat(g)
    }
}
