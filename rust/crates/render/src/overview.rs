//! Port of `demo/src/render/overview.ts`, and of the overview colours the lit renderer takes from
//! the atlas (`atlasColors` in `demo/src/render/lit/renderer.ts`, here so the renderer and the
//! parity stage share it).
//!
//! Low-resolution overview of a whole dimension, built straight from tile data (no sprites):
//! 1-4 px per tile with the same elevation lift and cliff faces as the full-res terrain.
//! Used for zoomed-out views, as the placeholder for chunks not composed yet, and as the
//! source of the stacked-world ghost layer. Shared by the lit (G-buffer layers) and flat
//! (pre-shaded RGBA) paths.

use crate::terrain::{WallPatterns, KIND};
use crate::terrain_art::{ArtMask, Drawn, TerrainArt};
use shape::shape::{lows_of, over_info, Field, OverInfo};
use crate::compose::variant;
use bake::ground::ground_mat;
use bake::sheet::AssetSheet;
use canon::{Canon, U8a};
use content::{prop, prop_key, tile, CRYSTAL_LIGHT, T};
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

/// The cloud at map point (x, y) of open sky (tiles; `step` tiles an overview px) for cloud of colour
/// `c`: its soft fringe (the cloud's own colour, its rim lit where it faces up or to the side and in
/// shade where it faces down) over the billows of the body its ground hangs below it (`body`:
/// `shape::cloud_body`, as the composer draws them, in their tiers' own colours), with how far below
/// the ground's lift it is (tiles). None: sky.
fn cloud_px<F: Fn(i64, i64) -> bool>(soft: &shape::cloud_edge::Soft<F>, x: f64, y: f64, step: f64, c: Rgb, body: Option<&content::Underside>) -> Option<(Rgb, f64)> {
    let shade = |k: f64| c.map(|v| (v * k).min(255.));
    if let Some(up) = soft.rim(x, y, step) {
        return Some((shade(if up { 1.14 } else { 0.82 }), 0.));
    }
    if soft.inside(x, y) {
        return Some((c, 0.));
    }
    let body = body?;
    shape::cloud_body::at(body, &soft.ground, x * 16., y * 16.).map(|(t, px)| (bake::sheet::hex_to_rgb(body.tiers[t].tones[px.tone]), -0.2 - 0.25 * t as f64))
}

pub fn overview_px(w: f64, h: f64, max_tex: f64) -> f64 {
    let by_mem = (1.6e6 / (w * h).max(1.0)).sqrt().floor();
    let by_tex = ((max_tex - 8.0) / w.max(h + 8.0)).floor();
    by_mem.min(by_tex).clamp(1.0, 4.0)
}

/// the sloped sides of raised ground, as the full-detail terrain draws them
pub struct OverviewShape<'a> {
    pub lift_px: &'a [i16],
    pub kind: &'a [u8],
    pub fits: &'a [u8],
    pub walls: &'a WallPatterns,
    /// the dimension's baked terrain tiles, each recipe at the overview's `opx * opx`
    /// (`TerrainArt::small`): those tiles show their art, as the full-detail terrain does
    pub art: Option<(&'a TerrainArt, &'a [[u8; 3]])>,
}

/// - `lift`: per-tile lift in tiles (same as the full-res renderer uses)
/// - `top_t`: tiles of margin above row 0 (must match the renderer's layout top / 16)
/// - `extra_t`: tiles of margin below the last row
pub fn build_overview(dim: &Dimension, lift: &[f32], top_t: f64, extra_t: f64, opx: f64, col: &mut dyn OverviewColors, lit: bool, shape: Option<&OverviewShape>) -> Overview {
    let t0 = pcore::env::perf_now();
    let (w, h) = (dim.w, dim.h);
    let mut doors = HashMap::new();
    if dim.is_room_floor() {
        for o in &dim.objects {
            if let Some(dir) = dim.wall_door(o) {
                let wall = if dim.is_dungeon_floor() { T::WALL } else { T::CAVEWALL };
                let frame = bake::doorway::section(dir, o.style.as_deref(), wall, opx / 16.);
                let i = o.y as usize * w + o.x as usize;
                doors.insert(i, (frame, shape::shape::lift_of(f64::from(dim.elev[i])) / 16.));
            }
        }
    }
    let surface = crate::compose::room_masonry(dim);
    let dim = surface.as_ref();
    let (ground, deco) = (&dim.ground, &dim.deco);
    let ow = dim.w as f64 * opx;
    let oh = ((top_t + dim.h as f64 + extra_t) * opx).ceil();
    let n = (ow * oh) as usize;
    let mut alb = U8a::new(n * 4);
    let mut nrm = lit.then(|| U8a::new(n * 4));
    let mut emi = lit.then(|| U8a::new(n * 4));
    let mut tid = lit.then(|| U8a::new(n * 4));

    let field = shape.map(|s| Field::of_arrays(w as i32, h as i32, s.lift_px, s.kind, *s.walls));
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let facing = [[0.,0.], [0.,1.], [0.,-1.], [-1.,0.], [1.,0.], [diagonal,-diagonal], [diagonal,diagonal], [-diagonal,diagonal], [-diagonal,-diagonal]];
    let mut put = |px: f64, py: f64, c: Rgb, hgt: f64, e: Option<Rgb>, mat: f64, tx: usize, ty: usize, face: Option<(OverInfo, f64)>| {
        if px < 0.0 || py < 0.0 || px >= ow || py >= oh {
            return;
        }
        let o = ((py * ow + px) * 4.0) as usize;
        alb[o] = c[0] as u8;
        alb[o + 1] = c[1] as u8;
        alb[o + 2] = c[2] as u8;
        alb[o + 3] = 255;
        if let Some(nrm) = nrm.as_mut() {
            nrm[o] = 128;
            nrm[o + 1] = 128;
            nrm[o + 2] = 255;
            nrm[o + 3] = ((hgt + 1.0) * 40.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            let emi = emi.as_mut().unwrap();
            emi[o] = e.map_or(0, |e| e[0] as u8);
            emi[o + 1] = e.map_or(0, |e| e[1] as u8);
            emi[o + 2] = e.map_or(0, |e| e[2] as u8);
            emi[o + 3] = mat as u8;
            let tid = tid.as_mut().unwrap();
            // the tile's low bytes, and its high nibbles packed in the third
            let (tx, ty) = (tx as u32, ty as u32);
            tid[o] = (tx & 255) as u8;
            tid[o + 1] = (ty & 255) as u8;
            tid[o + 2] = ((tx >> 8) + (ty >> 8) * 16) as u8;
            tid[o + 3] = 0;
            if let Some((f, crest)) = face {
                let rise = crest - f.low_l;
                let len = rise.hypot(f.run);
                let [dx, dy] = facing[f.dir as usize];
                nrm[o] = (127.5 * (1. + dx * rise / len)).round() as u8;
                nrm[o+1] = (127.5 * (1. + dy * rise / len)).round() as u8;
                nrm[o+2] = (127.5 * (1. + f.run / len)).round() as u8;
                let lean = 1 + (rise.atan2(f.run) * 30. / std::f64::consts::FRAC_PI_2).round() as u8;
                tid[o+2] |= 128;
                tid[o+3] = (f.dir - 1) * 32 + lean;
                let distance = (f.h - f.low_l) / rise * f.run / 16.;
                emi[o+3] |= ((distance * 2.).round().min(15.) as u8) << 4;
            }
        }
    };
    let mix = |a: Rgb, b: Rgb, t: f64| -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] };
    let mixed = |a: Rgb, b: Rgb| mix(a, b, 0.75);
    let art = shape.and_then(|s| s.art);
    // (from the layer the caller already decoded: `ArtMask::of` would decode it again)
    let drawn = art.map_or_else(ArtMask::none, |(a, _)| ArtMask::with(dim, Some(a)));
    let on = opx as usize;
    let ground_at = |xx: i64, yy: i64| (xx >= 0 && yy >= 0 && xx < w as i64 && yy < h as i64).then(|| ground[yy as usize * w + xx as usize]);
    let clouded = crate::edges::clouded;
    // the cloud's border drawn soft, as a tile is only a few px across here (`cloud_edge::Soft`): its
    // fringe lies over the open sky beside it, and a cloud tile is drawn whole
    let soft = shape::cloud_edge::Soft { ground: |xx: i64, yy: i64| ground_at(xx, yy).is_some_and(clouded) };
    let step = 1. / opx;
    // how far below a cloud (tiles) the deepest body hangs
    let body_reach = crate::edges::bodies().map(|(_, u)| shape::cloud_body::reach(u)).max().unwrap_or(1);
    // the props wider than their tile, drawn over the terrain once it is all down
    let mut columns: Vec<(usize, usize, &content::PropDef, Rgb, f64, Option<Rgb>)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let g = ground[i];
            let (xf, yf) = (x as f64, y as f64);
            let oy0 = ((top_t + yf) * opx + 0.5).floor();
            if content::is_drop(g) {
                // open sky beside cloud or below it: the cloud's fringe bulges out over it, and the
                // cloud's body hangs into it
                let (xi, yi) = (x as i64, y as i64);
                let near = shape::boundary::N8.iter().map(|&(dx, dy)| (xi + i64::from(dx), yi + i64::from(dy)));
                let above = (2..=body_reach).flat_map(|dy| (-1..=1).map(move |dx| (xi + dx, yi - dy)));
                let by = near.chain(above).find(|&(xx, yy)| ground_at(xx, yy).is_some_and(clouded));
                if let Some((xx, yy)) = by {
                    let (cg, cl) = (ground[yy as usize * w + xx as usize], f64::from(lift[yy as usize * w + xx as usize]));
                    for py in 0..on {
                        for px in 0..on {
                            let (mx, my) = (xf + (px as f64 + 0.5) * step, yf + (py as f64 + 0.5) * step);
                            if let Some(c) = cloud_px(&soft, mx, my, step, col.ground(cg), tile(cg).underside.as_ref()) {
                                put(xf * opx + px as f64, oy0 + py as f64, c.0, cl + c.1, None, col.mat(cg), x, y, None);
                            }
                        }
                    }
                }
                continue;
            }
            let l = f64::from(lift[i]);
            let base = col.ground(g);
            let d = deco[i];
            let dc = if d != 0 { col.deco(d, g) } else { None };
            let e = col.emit(g, d, xf, yf);
            let mat = col.mat(g);
            // (the art paints the landform's faces where they fall: only built walls keep theirs)
            let slope = shape.filter(|s| s.kind[i] & KIND::SLOPED != 0 && drawn.at(i) == Drawn::All);
            let painted = art.filter(|_| drawn.at(i) == Drawn::Art).map(|(a, small)| &small[a.id(i) * on * on..][..on * on]);
            let surface = slope.zip(field.as_ref()).map(|(s, field)| {
                let lows = lows_of(field, x as i32, y as i32);
                (field, lows, f64::from(s.lift_px[i]), f64::from(s.fits[i*2])/255., f64::from(s.fits[i*2+1])/255.)
            });
            for py in 0..opx as usize {
                for px in 0..opx as usize {
                    let ox = xf * opx + px as f64;
                    let oy = oy0 + py as f64;
                    if let Some((door, threshold)) = doors.get(&i) {
                        let j = (py * on + px) * 4;
                        if door.alb[j + 3] != 0 {
                            let rgb = [door.alb[j], door.alb[j + 1], door.alb[j + 2]].map(f64::from);
                            let height = threshold + f64::from(door.nrm[j + 3]) / 40. - 1.;
                            put(ox, oy, rgb, height, None, 0., x, y, None);
                            continue;
                        }
                    }
                    if let Some((field, lows, crest, sx, sy)) = &surface {
                        let f = over_info(*crest, lows, (px as f64 + 0.5)*16./opx, (py as f64 + 0.5)*16./opx, *sx, *sy);
                        if let Some(index) = f.source {
                            let [tx, ty] = lows[index].owner(field, x as i32, y as i32).map(|v| v as usize);
                            if f.h > f.low_l {
                                let material = crate::wall_material::material(field,ground,x as i32,y as i32,lows[index],f.dir,0).unwrap_or(g);
                                put(ox, oy, col.face(material), f.h/16., None, 0., tx, ty, Some((f, *crest)));
                            } else {
                                let g = ground[ty*w+tx];
                                put(ox, oy, col.ground(g), f.h/16., col.emit(g, 0, tx as f64, ty as f64), col.mat(g), tx, ty, None);
                            }
                            continue;
                        }
                    }
                    let base = painted.map_or(base, |p| p[py * on + px].map(f64::from));
                    let color = dc.filter(|_| opx == 1. || (px+py)%2 == 0 || (slope.is_none() && py==0)).map_or(base, |d| mixed(base,d));
                    put(ox, oy, color, l, e, mat, x, y, None);
                }
            }
            // tall props poke above their tile (and the wider ones stand over the tiles round it)
            let up = prop(d).and_then(|p| p.pokes).unwrap_or(0.0);
            if let (Some(dc), Some(p)) = (dc, prop(d).filter(|p| p.spans.is_some_and(|s| s > 1.0))) {
                columns.push((x, y, p, dc, l, e));
            } else if let (Some(dc), true) = (dc, up != 0.0 && !up.is_nan()) {
                let n2 = (up * opx + 0.5).floor().max(1.0);
                let mut py = 1.0;
                while py <= n2 {
                    let mut px = 0.0;
                    while px < opx {
                        if opx < 3.0 || (px > 0.0 && px < opx - 1.0) {
                            put(xf * opx + px, oy0 - py, dc, l + 0.5, e, 5.0, x, y, None);
                        }
                        px += 1.0;
                    }
                    py += 1.0;
                }
            }
        }
    }
    // A prop wider than its tile (a castle tower's drum) stands as an upright column `spans` tiles
    // across over the middle of its tile, its top `pokes` above the ground: its top in its colour,
    // its front side below in shade.
    for (x, y, p, c, l, e) in columns {
        let (r, up) = (p.spans.unwrap_or(1.0) * 0.5 * opx, p.pokes.unwrap_or(0.0) * opx);
        let (cx, cy) = ((x as f64 + 0.5) * opx, (top_t + y as f64 + 0.5) * opx);
        let side = c.map(|v| v * 0.6);
        let (x0, x1) = ((cx - r).floor() as i64, (cx + r).ceil() as i64);
        for px in x0..x1 {
            let dx = px as f64 + 0.5 - cx;
            if dx.abs() > r {
                continue;
            }
            let half = (r * r - dx * dx).sqrt();
            let (top, bottom) = ((cy - up - half).round() as i64, (cy + half).round() as i64);
            for py in top..bottom {
                let cap = (py as f64 + 0.5) <= cy - up + half;
                put(px as f64, py as f64, if cap { c } else { side }, l + p.pokes.unwrap_or(0.0), e, 5.0, x, y, None);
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
    /// the world's render seed, which picks each prop's variant (a crystal's colour among them)
    seed: f64,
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

pub fn atlas_colors(sheet: &AssetSheet, under: bool, seed: f64) -> AtlasColors<'_> {
    AtlasColors { sheet, under, seed, cache: HashMap::new(), g_c: HashMap::new(), f_c: HashMap::new(), d_c: HashMap::new() }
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
            let y_end = rows.map_or(f.h, |r| f.h.min(f64::from(r.1))) * f.s;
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
        let c = self.avg(&format!("wall:{g}"), Layer::Alb, None).unwrap_or([40.0, 30.0, 30.0]);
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
            // the colour of the variant drawn there, as its light has
            let n = self.sheet.frames.get(&format!("d:{d}")).map_or(2.0, |l| l.len() as f64);
            let v = variant(x, y, self.seed + f64::from(d) * 7.0, n);
            let c = CRYSTAL_LIGHT[(v % CRYSTAL_LIGHT.len() as f64) as usize];
            return Some([c[0] * 140.0, c[1] * 140.0, c[2] * 140.0]);
        }
        let rgb = pe.rgb.unwrap();
        Some([rgb[0], rgb[1], rgb[2]])
    }
    fn mat(&mut self, g: u8) -> f64 {
        ground_mat(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compose::layout, terrain::compute_ve};
    use gen::tile_util::new_dim;
    use pcore::types::DimKind;

    struct Colors;
    impl OverviewColors for Colors {
        fn ground(&mut self, g:u8)->Rgb { [f64::from(g),0.,0.] }
        fn face(&mut self, g:u8)->Rgb { [0.,f64::from(g),0.] }
        fn deco(&mut self,_:u8,_:u8)->Option<Rgb>{None}
        fn emit(&mut self,_:u8,_:u8,_:f64,_:f64)->Option<Rgb>{None}
        fn mat(&mut self,_:u8)->f64{0.}
    }

    #[test]
    fn overview_exposes_the_floor_and_lights_all_four_diagonal_faces() {
        let w=18;
        let mut d=new_dim("test","test",DimKind::Overworld,w,w,w,w,None);
        d.ground.fill(T::SAND);
        d.solid.fill(0);
        d.cut=Some(U8a::new(w*w));
        for y in 4..14 { for x in 4..14 {
            let i=y*w+x;
            d.ground[i]=T::STONE;
            d.elev[i]=1;
            d.solid[i]=1;
            if [4,13].contains(&x)&&[4,13].contains(&y) {d.cut.as_mut().unwrap()[i]=1;}
        }}
        let ve=compute_ve(&d);
        let lay=layout(&d,&ve.ve,ve.void_elev);
        let lifts:Vec<_>=lay.lift_px.iter().map(|&v| f32::from(v)/16.).collect();
        let walls=lay.walls.unwrap();
        let s=OverviewShape{lift_px:&lay.lift_px,kind:lay.kind.as_ref().unwrap(),fits:lay.fits.as_ref().unwrap(),walls:&walls,art:None};
        let ov=build_overview(&d,&lifts,0.,0.,4.,&mut Colors,true,Some(&s));
        for (x,y,px,py,dir,nx,ny) in [(13,4,3,0,5,1,-1),(13,13,3,3,6,1,1),(4,13,0,3,7,-1,1),(4,4,0,0,8,-1,-1)] {
            let lo=4*((y*4+py)*w*4+x*4+px);
            assert_eq!(ov.alb[lo],T::SAND,"a cut's lower half must expose the surrounding floor");
            assert_eq!(ov.tid.as_ref().unwrap()[lo+2]&128,0);
            let mut matching=0;
            for (p,id) in ov.tid.as_ref().unwrap().chunks_exact(4).enumerate() {
                if id[2]&128==0 || 1+(id[3]>>5)!=dir {continue;}
                let n=&ov.nrm.as_ref().unwrap()[p*4..p*4+4];
                assert_eq!((i32::from(n[0])-128).signum(),nx);
                assert_eq!((i32::from(n[1])-128).signum(),ny);
                matching+=1;
            }
            assert!(matching>=4,"no diagonal face in overview for direction {dir}");
        }
    }

    #[test]
    fn overview_paints_the_art_where_the_terrain_shows_it() {
        let w=16;
        let mut d=new_dim("test","test",DimKind::Overworld,w,w,1,1,None);
        d.ground.fill(T::GRASS);
        d.deco.fill(0);
        for y in 4..12 { for x in 4..12 { d.elev[y*w+x]=1; }}
        d.ground[w+1]=T::WATER;
        d.terrain_tiles=Some(U8a(crate::terrain_art::sample_layer(w,w)));
        let art=crate::terrain_art::TerrainArt::of(&d).unwrap().unwrap();
        let ve=compute_ve(&d);
        let lay=layout(&d,&ve.ve,ve.void_elev);
        let lifts:Vec<_>=lay.lift_px.iter().map(|&v| f32::from(v)/16.).collect();
        let walls=lay.walls.unwrap();
        let opx=2;
        let small=art.small(opx,3);
        let s=OverviewShape{lift_px:&lay.lift_px,kind:lay.kind.as_ref().unwrap(),fits:lay.fits.as_ref().unwrap(),walls:&walls,art:Some((&art,&small))};
        let ov=build_overview(&d,&lifts,0.,0.,opx as f64,&mut Colors,true,Some(&s));
        let ow=w*opx;
        let px=|x:usize,y:usize,px:usize,py:usize| { let o=4*((y*opx+py)*ow+x*opx+px); [ov.alb[o],ov.alb[o+1],ov.alb[o+2]] };
        for (x,y) in [(0,0),(8,1),(7,7),(9,12)] {
            for (sx,sy) in [(0,0),(1,0),(0,1),(1,1)] {
                assert_eq!(px(x,y,sx,sy),small[(art.id(y*w+x)*opx+sy)*opx+sx],"tile {x},{y}");
            }
        }
        assert_eq!(px(1,1,0,0),[T::WATER,0,0],"water keeps its own colour");
    }

    /// Far out, where a tile is a pixel or two, a castle tower's drum still shows: every prop the
    /// registry says is wider than its tile stands over the tiles round it, its top above them.
    #[test]
    fn a_castles_drums_stand_out_of_the_far_overview() {
        struct Drums;
        impl OverviewColors for Drums {
            fn ground(&mut self, _:u8)->Rgb { [10.,10.,10.] }
            fn face(&mut self, _:u8)->Rgb { [10.,10.,10.] }
            fn deco(&mut self,d:u8,_:u8)->Option<Rgb>{ (d!=0).then_some([200.,200.,200.]) }
            fn emit(&mut self,_:u8,_:u8,_:f64,_:f64)->Option<Rgb>{None}
            fn mat(&mut self,_:u8)->f64{0.}
        }
        let drums: Vec<_> = content::PROP_IDS.iter().copied().filter(|&d| prop(d).and_then(|p| p.spans).is_some_and(|s| s > 1.)).collect();
        assert!(drums.contains(&content::D::TURRET) && drums.contains(&content::D::BARTIZAN), "{drums:?}");
        for d in drums {
            let (w, p) = (16, prop(d).unwrap());
            let mut dim=new_dim("test","test",DimKind::Overworld,w,w,1,1,None);
            dim.ground.fill(T::GRASS);
            dim.deco.fill(0);
            dim.deco[8*w+8]=d;
            let lifts=vec![0f32;w*w];
            for opx in [1usize, 2] {
                let ov=build_overview(&dim,&lifts,0.,0.,opx as f64,&mut Drums,false,None);
                let ow=w*opx;
                let lit=|x:usize,y:usize| ov.alb[4*(y*ow+x)] > 100;
                // the top: across the drum's width, above its tile by its height
                let (mid, half) = (8*opx + opx/2, (p.spans.unwrap()*0.5*opx as f64) as usize);
                let top = ((8.5 - p.pokes.unwrap()) * opx as f64) as usize;
                for x in mid + 1 - half.max(1)..mid + half.max(1) {
                    assert!(lit(x, top), "prop {d} at {opx} px a tile: no top at {x},{top}");
                }
                assert!(!lit(mid, top - half - 2) && !lit(mid - half - 2, top), "prop {d}: drawn wider or taller than it is");
            }
        }
    }
}
