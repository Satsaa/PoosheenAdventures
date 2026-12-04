//! `buildStatic` of `demo/src/render/lit/compose.ts` (split from `compose.rs` for size): the sprite
//! instances of the static terrain, in global painter order.

use crate::compose::{auto, flag, torch_at, variant, InstBuf, Layout, StaticFeatures, FLOATS, P};
use crate::palette::pal;
use crate::terrain::KIND;
use crate::terrain_art::{ArtMask, Drawn};
use crate::flat_material::{phase, FlatField};
use indexmap::IndexMap;
use bake::sheet::{AssetSheet, Frame};
use shape::shape::Field;
use canon::{Canon, CV};
use content::{prop, tile, T};
use pcore::types::{DimKind, Dimension};

/// `{ x0, y0, x1, y1 }`: a rect of tiles (inclusive-exclusive)
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct TileRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct StaticOut {
    pub inst: InstBuf,
    /** world positions (tiles; z = height) of wall torches and lit house windows */
    pub torches: Vec<[f64; 3]>,
    pub windows: Vec<[f64; 3]>,
}

impl StaticOut {
    pub fn features(&self) -> StaticFeatures {
        StaticFeatures { torches: self.torches.clone(), windows: self.windows.clone() }
    }
}

/// the name of a corner shape, as the sheet's keys spell it
fn shape_str(s: content::CornerShape) -> String {
    match s.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!("a string union"),
    }
}

/// Sprite instances for the tiles in `rect` (inclusive-exclusive), in global painter order.
pub fn build_static(dim: &Dimension, lay: &Layout, sheet: &AssetSheet, seed: f64, rect: Option<TileRect>, out: Option<InstBuf>) -> StaticOut {
    build_static_with_frames(dim, lay, &sheet.frames, seed, rect, out)
}

/// Chunk workers receive the atlas coordinates and never allocate its pixel layers.
pub fn build_static_with_frames(
    dim: &Dimension, lay: &Layout, atlas: &IndexMap<String, Vec<Frame>>, seed: f64, rect: Option<TileRect>, out: Option<InstBuf>,
) -> StaticOut {
    build_static_masked(dim, lay, atlas, seed, rect, out, &ArtMask::of(dim))
}

/// [`build_static_with_frames`] with the dimension's [`ArtMask`] already made: `ArtMask::of`
/// decodes the whole terrain tile layer, so callers that compose chunk after chunk of one
/// dimension (the renderer, the chunk worker) make it once and pass it here.
#[allow(clippy::too_many_arguments)]
pub fn build_static_masked(
    dim: &Dimension, lay: &Layout, atlas: &IndexMap<String, Vec<Frame>>, seed: f64, rect: Option<TileRect>, out: Option<InstBuf>, drawn: &ArtMask,
) -> StaticOut {
    let gameplay = dim;
    let surface = crate::compose::room_masonry(dim);
    let dim = surface.as_ref();
    let mut doors = std::collections::HashMap::new();
    if gameplay.is_room_floor() {
        for o in &gameplay.objects {
            let Some(dir) = gameplay.wall_door(o) else { continue };
            let inside = match o.style.as_deref() {
                Some("stairs-up") => "up",
                Some("stairs-down") => "down",
                _ => "open",
            };
            // (in the doorway family of the wall it is cut through, which the masonry puts back here)
            let Some(prefix) = tile(dim.ground[o.y as usize * dim.w + o.x as usize]).doorway else { continue };
            let frame = format!("{prefix}:{}:{inside}", crate::compose::dir_str(Some(dir)));
            if let Some(f) = atlas.get(&frame).and_then(|frames| frames.first()) {
                doors.insert(o.y as usize * dim.w + o.x as usize, *f);
            }
        }
    }
    let (w, h) = (dim.w as f64, dim.h as f64);
    let (ground, deco) = (&dim.ground, &dim.deco);
    let rx0 = rect.map_or(0.0, |r| r.x0).max(0.0) as i64;
    let ry0 = rect.map_or(0.0, |r| r.y0).max(0.0) as i64;
    let rx1 = w.min(rect.map_or(w, |r| r.x1)) as i64;
    let ry1 = h.min(rect.map_or(h, |r| r.y1)) as i64;
    let (lift_px, top, void_lift_px) = (&lay.lift_px, lay.top, lay.void_lift_px);
    let pats = lay.walls.unwrap_or_else(|| crate::terrain::wall_patterns(dim));
    let mut inst = out.unwrap_or_default();
    inst.n = 0;
    let mut torches: Vec<[f64; 3]> = Vec::new();
    let windows: Vec<[f64; 3]> = Vec::new();
    let (wi, hi) = (w as i64, h as i64);
    let idx = |x: i64, y: i64| (y * wi + x) as usize;
    // (open sky is drawn as nothing: the ground beside it ends over it as over the void)
    let g_at = |x: i64, y: i64| if x < 0 || y < 0 || x >= wi || y >= hi || tile(ground[idx(x, y)]).open { T::VOID } else { ground[idx(x, y)] };
    let on_map = |x: i64, y: i64| (x >= 0 && y >= 0 && x < wi && y < hi).then(|| ground[idx(x, y)]);
    let drops = crate::edges::Drops::new(atlas);
    let l_at = |x: i64, y: i64| if x < 0 || y < 0 || x >= wi || y >= hi { void_lift_px } else { f64::from(lift_px[idx(x, y)]) };
    // the ground a pit's faces come from: the map's, or past its edge the mass's (where that is mass)
    let mass = crate::edges::Mass::of(dim, lay);
    let rim_at = |x: i64, y: i64| match on_map(x, y) {
        Some(g) => (!content::is_drop(g)).then(|| (g, l_at(x, y))),
        None => mass.as_ref().and_then(|m| m.at(x, y)),
    };
    // the ground whose face texture a wall under ground g shows: earth under anything that grows or is trodden
    let face_ground = |g: u8| -> u8 { tile(g).face_ground.unwrap_or(g) };
    // Each flight, a connected patch of steps, is cut into the face of the ground it climbs to
    // (`stairs:{g}`, see bake's atlas_pieces: the face its top landing's ground shows), climbs
    // along the axis most of its steps rise on, the way its landings rise, and has a parapet on
    // each long side no step of the same flight continues; its top and bottom steps are marked
    // where the flight meets its landings (`stairs-end:{g}:{dir}:{end}`).
    struct Flight {
        east_west: bool,
        /** the way up: 0 N, 1 E, 2 S, 3 W */
        up: usize,
        face: u8,
    }
    let flights: Vec<Option<Flight>> = {
        let n = ground.len();
        let mut out: Vec<Option<Flight>> = (0..n).map(|_| None).collect();
        let mut seen = vec![false; n];
        let landing = |x: i64, y: i64| (x >= 0 && y >= 0 && x < wi && y < hi && dim.solid[idx(x, y)] == 0 && ground[idx(x, y)] != T::STAIRS).then(|| idx(x, y));
        for start in 0..n {
            if seen[start] || ground[start] != T::STAIRS { continue; }
            seen[start] = true;
            let mut patch = vec![start];
            let mut k = 0;
            while k < patch.len() {
                let (x, y) = ((patch[k] % dim.w) as i64, (patch[k] / dim.w) as i64);
                k += 1;
                for (xx, yy) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    if xx >= 0 && yy >= 0 && xx < wi && yy < hi && !seen[idx(xx, yy)] && ground[idx(xx, yy)] == T::STAIRS {
                        seen[idx(xx, yy)] = true;
                        patch.push(idx(xx, yy));
                    }
                }
            }
            // (per axis: how many landings differ in height from the step, and how much higher
            // the landings on its positive side lie)
            let (mut ew, mut ns, mut rise_e, mut rise_s) = (0, 0, 0i64, 0i64);
            let mut top: Option<usize> = None;
            for &t in &patch {
                let (x, y) = ((t % dim.w) as i64, (t / dim.w) as i64);
                let e = i64::from(dim.elev[t]);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let Some(j) = landing(x + dx, y + dy) else { continue };
                    let d = i64::from(dim.elev[j]) - e;
                    if d != 0 {
                        if dx != 0 { ew += 1; rise_e += d * dx; } else { ns += 1; rise_s += d * dy; }
                    }
                    if top.is_none_or(|h| dim.elev[j] > dim.elev[h]) {
                        top = Some(j);
                    }
                }
            }
            let east_west = ew > ns;
            let up = if east_west { if rise_e >= 0 { 1 } else { 3 } } else if rise_s > 0 { 2 } else { 0 };
            let face = top.map_or(T::STAIRS, |j| face_ground(ground[j]));
            for &t in &patch {
                out[t] = Some(Flight { east_west, up, face });
            }
        }
        out
    };
    let flight = |x: i64, y: i64| (x >= 0 && y >= 0 && x < wi && y < hi).then(|| flights[idx(x, y)].as_ref()).flatten();
    let stair_frames = |i: usize| flights[i].as_ref().and_then(|f| atlas.get(&format!("stairs:{}", f.face)));
    let stair_top = |x: i64, y: i64| -> Option<Frame> {
        let frames = stair_frames(idx(x, y))?;
        let east_west = flight(x, y)?.east_west;
        let same = |xx: i64, yy: i64| flight(xx, yy).is_some_and(|f| f.east_west == east_west);
        let (first, second) = if east_west { (same(x, y - 1), same(x, y + 1)) } else { (same(x - 1, y), same(x + 1, y)) };
        let frame = usize::from(east_west) * 4 + usize::from(!first) + 2 * usize::from(!second);
        frames.get(frame).or(frames.first()).copied()
    };
    // (the marks of a flight's ends on a step: the lip where its top meets the landing above,
    // the foot where its bottom meets the ground below)
    let stair_ends = |x: i64, y: i64| -> Vec<Frame> {
        let Some(f) = flight(x, y) else { return Vec::new() };
        let step = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let mut out = Vec::new();
        for (end, dir) in [(0, f.up), (1, (f.up + 2) % 4)] {
            let (dx, dy) = step[dir];
            if flight(x + dx, y + dy).is_none() {
                if let Some(fr) = atlas.get(&format!("stairs-end:{}:{dir}:{end}", f.face)).and_then(|l| l.first().copied()) {
                    out.push(fr);
                }
            }
        }
        out
    };
    let stair_frame = |i: usize| stair_frames(i).and_then(|f| f.first()).copied();
    let flat = FlatField::new(rx0, ry0, rx1, ry1, g_at, l_at);
    // corner textures in the sheet win; a sheet without them falls back to shader-drawn rims
    let art = atlas.contains_key("wm:round:0");
    let lay_kind = lay.kind.as_ref();
    let outdoors = matches!(dim.kind, DimKind::Overworld | DimKind::Sky);
    let wall_field = lay.kind.as_ref().map(|kind| Field::of_arrays(dim.w as i32,dim.h as i32,lift_px,kind,pats));
    let contact_frame = |key| if art { atlas.get(key).and_then(|frames| frames.first()).copied() } else { None };
    let mut contacts = crate::wall_contacts::WallContacts::new(wi as i32,hi as i32,contact_frame("wb:1"),contact_frame("wc:1"),contact_frame("cliff-contact:1"));
    let mut wall_atlas = [&[][..]; 256];
    for &g in content::GROUND_IDS.iter() {
        if let Some(frames) = atlas.get(&format!("wall:{}",face_ground(g))) {
            wall_atlas[g as usize] = frames.as_slice();
        }
    }
    // With baked terrain tiles the art is the ground: what is left to compose is said per tile (`drawn`).
    let mut faces = InstBuf::new();
    let mut ranges = std::collections::HashMap::new();
    // An edge just outside a chunk can paint its first row of flat ground.
    if let (Some(field), Some(kind)) = (&wall_field, lay_kind) {
        for y in (ry0-1).max(0)..(ry1+1).min(hi) {
            for x in (rx0-1).max(0)..(rx1+1).min(wi) {
                let i = idx(x,y);
                // (a flight is drawn flat, as its treads climbing their way, never as a face)
                if kind[i] & KIND::SLOPED == 0 || drawn.at(i) != Drawn::All || ground[i] == T::STAIRS { continue; }
                let Some(frames) = atlas.get(&format!("wall:{}",face_ground(ground[i]))) else { continue };
                if frames.len() < 4 { continue; }
                let fit = lay.fits.as_ref().map_or([1.0; 2], |f| [f64::from(f[2*i])/255.0, f64::from(f[2*i+1])/255.0]);
                let start = faces.n;
                crate::wall_tiles::draw(&mut faces,&wall_atlas,ground,field,x as i32,y as i32,top+y as f64*P,fit,&mut contacts,stair_frame(i));
                ranges.insert(i,(start,faces.n));
            }
        }
    }
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            let i = idx(x, y);
            let g = ground[i];
            if g == T::VOID || tile(g).open {
                // nothing of its own: the faces going down into it, and the cloud's fringe over it
                let (px, py) = (x as f64 * P, top + y as f64 * P);
                drops.pit(&mut inst, rim_at, tile(g).open, x, y, px, py);
                drops.cloud_body(&mut inst, on_map, l_at, x, y, px, py);
                drops.cloud_fringe(&mut inst, on_map, l_at, seed, x, y, px, py);
                continue;
            }
            if drawn.at(i) == Drawn::Art {
                // Only the stroke of a path beside it, where it crosses this tile's corner: flat dry art
                // carries it, so a diagonal path is one band from corner to corner over the art.
                if let Some(layer) = (drawn.carries_path(i) && flat.crosses_corner(x, y)).then(|| flat.path_layer(x, y)).flatten() {
                    let Some(frames) = atlas.get(&format!("g:{}", T::PATH)) else { continue };
                    let f = frames[phase(x, y, seed, frames.len())];
                    let (mx, my) = layer.mask();
                    let l = f64::from(lift_px[i]);
                    for (under, wedges) in flat.substrates(x, y) {
                        if tile(under).is != content::TileIs::Floor {
                            continue;
                        }
                        let Some(frames) = atlas.get(&format!("g:{under}")) else { continue };
                        let u = frames[phase(x, y, seed, frames.len())];
                        let (ux, uy) = (u.x as u32, u.y as u32);
                        let packed = [1024.0 + f64::from(ux & 1023), 32.0 + f64::from(ux >> 10), 1024.0 + f64::from(uy & 1023), 8.0 + f64::from(uy >> 10)];
                        inst.push(x as f64 * P, top + y as f64 * P, P, P, f.x, f.y, mx - f64::from(wedges << 20), my, l / P, x as f64, y as f64, 0.0, packed[0], packed[1], packed[2], packed[3]);
                    }
                }
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            let l = f64::from(lift_px[i]);
            // (a flat grid: every tile is drawn in its own place, whatever its height)
            let (px, py) = (xf * P, top + yf * P);
            let base = flat.base(x,y);
            let Some(gl) = atlas.get(&format!("g:{base}")) else { continue };
            let f0 = stair_top(x, y).unwrap_or_else(|| gl[phase(x,y,seed,gl.len())]);
            let p = pal(g);
            // Over the art a top is drawn flat in its square: the art already draws the landform's
            // edges, cut halves, feet and faces, which the composed ones would draw again.
            let plain = drawn.at(i) == Drawn::Top;
            let wall_frames = if !plain && g != T::STAIRS && lay_kind.is_some_and(|k| k[i] & KIND::SLOPED != 0) {
                atlas.get(&format!("wall:{}",face_ground(g)))
            } else {None};
            let sloped = wall_frames.is_some_and(|frames|frames.len()>=4);
            let mut flags = 0u32;
            // (the void beside a map is not lower ground: no rim, no corner cut and no wall foot toward
            // it; a pit on the map is, so a floor tile beside it has its rim there, where only its
            // south face falls into the pit)
            let pit = |xx: i64, yy: i64| on_map(xx, yy).is_some_and(|g| content::is_drop(g) && !tile(g).open);
            let lv = |xx: i64, yy: i64| if g_at(xx, yy) == T::VOID { l } else { l_at(xx, yy) };
            let (l_n, l_w, l_e, l_nw, l_ne) = (lv(x, y - 1), lv(x - 1, y), lv(x + 1, y), lv(x - 1, y - 1), lv(x + 1, y - 1));
            if !p.liquid && !sloped && !plain {
                // raised edges: rims, outer corner cuts and inner corners from the 8-neighbourhood
                // (the rim, not the corner cut: the top stays whole over the pit)
                if l_n < l || pit(x, y - 1) {
                    flags |= flag::BEV_N;
                }
                if l_w < l || pit(x - 1, y) {
                    flags |= flag::BEV_W;
                }
                if l_e < l || pit(x + 1, y) {
                    flags |= flag::BEV_E;
                }
                if l_n < l && l_w < l && l_nw < l {
                    flags |= auto::CUT_NW;
                }
                if l_n < l && l_e < l && l_ne < l {
                    flags |= auto::CUT_NE;
                }
                if l_n >= l && l_w >= l && l_nw < l {
                    flags |= auto::IN_NW;
                }
                if l_n >= l && l_e >= l && l_ne < l {
                    flags |= auto::IN_NE;
                }
                // contact skirting at the foot of higher ground (south faces of the row above, sides, corners)
                if l_n > l {
                    flags |= auto::SK_N;
                }
                if l_w > l {
                    flags |= auto::SK_W;
                }
                if l_e > l {
                    flags |= auto::SK_E;
                }
                if l_n <= l && l_w <= l && l_nw > l {
                    flags |= auto::SK_NW;
                }
                if l_n <= l && l_e <= l && l_ne > l {
                    flags |= auto::SK_NE;
                }
            }
            // corner textures from the sheet (fallback: shader rims from the flags above)
            let (l_s, l_sw, l_se) = (lv(x, y + 1), lv(x - 1, y + 1), lv(x + 1, y + 1));
            let mut top_mask_f: Option<Frame> = None;
            let mut clip = 0;
            let mut rims: Vec<Frame> = stair_ends(x, y);
            // A rampart's walk has a parapet along every edge its face falls away from. A rampart is
            // one surface, walk and faces alike, so the walk is read from the surface itself: a tile
            // level at its middle, beside one whose middle is lower.
            if art && sloped && outdoors && tile(g).walls.is_some_and(|w| w.overworld == Some(content::WallStyleName::Rampart)) {
                if let (Some(kind), Some(fits)) = (lay_kind, &lay.fits) {
                    let mid = |tx: i64, ty: i64| crate::terrain::surface_px(dim, lift_px, kind, fits, pats, tx as i32, ty as i32, 8.0, 8.0);
                    if mid(x, y) >= l - 0.5 {
                        for (dir, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
                            let (nx, ny) = (x + dx, y + dy);
                            if g_at(nx, ny) == T::VOID || mid(nx, ny) >= l - 0.5 {
                                continue;
                            }
                            if let Some(f) = atlas.get(&format!("pp:{g}:{dir}")).and_then(|l| l.first().copied()) {
                                rims.push(f);
                            }
                        }
                    }
                }
            }
            if art && !p.liquid && !sloped && !plain {
                let cut = (if l_n < l && l_w < l && l_nw < l { 1 } else { 0 }) | (if l_n < l && l_e < l && l_ne < l { 2 } else { 0 }) | (if l_s < l && l_e < l && l_se < l { 4 } else { 0 }) | (if l_s < l && l_w < l && l_sw < l { 8 } else { 0 });
                top_mask_f = if cut != 0 { atlas.get(&format!("wm:{}:{cut}", shape_str(tile(g).shape))).and_then(|l| l.first().copied()) } else { None };
                if top_mask_f.is_some() {
                    let shape = match tile(g).shape { content::CornerShape::Round => 0, content::CornerShape::Chamfer => 1, content::CornerShape::Rock => 2 };
                    clip = cut | (shape << 4);
                }
                let mut r = |k: &str| {
                    if let Some(f) = atlas.get(&format!("w:{g}:{k}")).and_then(|l| l.first().copied()) {
                        rims.push(f);
                    }
                };
                for c in 0..4 {
                    if cut & (1 << c) != 0 {
                        r(&format!("oc{c}"));
                    }
                }
                if l_n >= l && l_w >= l && l_nw < l {
                    r("ic0");
                }
                if l_n >= l && l_e >= l && l_ne < l {
                    r("ic1");
                }
                if l_s >= l && l_e >= l && l_se < l {
                    r("ic2");
                }
                if l_s >= l && l_w >= l && l_sw < l {
                    r("ic3");
                }
                flags &= !(flag::BEV_N | flag::BEV_W | flag::BEV_E | auto::CUT_NW | auto::CUT_NE | auto::IN_NW | auto::IN_NE | auto::SK_N | auto::SK_E | auto::SK_W | auto::SK_NW | auto::SK_NE);
            }
            let mut foot = 0;
            let mut cliff_foot = 0;
            let mut cap = 0;
            if art && !plain && crate::compose::stand_of(lay, i) == l {
                for (dir, (dx, dy)) in [(0,-1), (1,0), (0,1), (-1,0)].into_iter().enumerate() {
                    let (nx, ny) = (x+dx,y+dy);
                    if g_at(nx,ny) == T::VOID { continue; }
                    let j = idx(nx,ny);
                    let neighbor = crate::compose::stand_of(lay,j);
                    if neighbor == l { continue; }
                    if let (Some(kind),Some(fits)) = (lay_kind,&lay.fits) {
                        if contacts.diagonal.contains(&i) || contacts.diagonal.contains(&j) {
                            let h = crate::terrain::surface_px(dim,lift_px,kind,fits,pats,nx as i32,ny as i32,8.-dx as f64*7.875,8.-dy as f64*7.875);
                            if (neighbor > l && h <= l+1e-6) || (neighbor < l && h >= l-1e-6) { continue; }
                        }
                    }
                    if neighbor > l {
                        foot |= 1 << dir;
                        if bake::wall_tiles::has_cliff_strata(g_at(nx,ny)) { cliff_foot |= 1 << dir; }
                    }
                    if neighbor < l && !p.liquid { cap |= 1 << dir; }
                }
            }
            let bevel = flags & (flag::BEV_N | flag::BEV_W | flag::BEV_E | auto::IN_NW | auto::IN_NE) != 0;
            let (mx,my) = top_mask_f.as_ref().map_or((-1.0, if bevel { tile(g).corner_r } else { 0.0 }), |m| (m.x,m.y));
            let mut tint = [1.0; 4];
            if foot != 0 || cap != 0 {
                let contact = |bits, cliff, fallback| {
                    let profile = if cliff { atlas.get(&format!("cliff-contact:{bits}")) } else { None };
                    profile.or_else(|| atlas.get(&format!("{fallback}:{bits}")))
                };
                if let (Some(b),Some(c)) = (contact(foot,cliff_foot == foot,"wb"), contact(cap,bake::wall_tiles::has_cliff_strata(g),"wc")) {
                    flags |= auto::BASE;
                    tint = [b[0].x,b[0].y,c[0].x,c[0].y];
                }
            }
            // A road over the art is its stroke alone (the layers below), on the art's own ground: the
            // sheet's ground under it would show as a square around every tile of a diagonal road.
            if !(plain && g == T::PATH) {
                inst.push(px, py, P, P, f0.x, f0.y, mx, my, l / P, xf, yf, f64::from(flags), tint[0], tint[1], tint[2], tint[3]);
            }
            if !plain {
                contacts.ground(&mut inst,i,l);
            }
            // (a top over the art blends only with the tops beside it: the art's ground is not the sheet's)
            for layer in flat.layers(x, y, base, |nx,ny| g_at(nx,ny) != T::VOID && l_at(nx,ny) == l && !(plain && drawn.at(idx(nx,ny)) == Drawn::Art)) {
                let Some(frames) = atlas.get(&format!("g:{}", layer.ground)) else { continue };
                let f = frames[phase(x,y,seed,frames.len())];
                let (mx,my) = layer.mask();
                // Compare relief with the substrate on this side of a cut.
                for (under, wedges) in flat.substrates(x,y) {
                    if my < 0.0 && tile(under).is != content::TileIs::Floor { continue; }
                    let Some(frames) = atlas.get(&format!("g:{under}")) else { continue };
                    let u = frames[phase(x,y,seed,frames.len())];
                    let (ux,uy) = (u.x as u32,u.y as u32);
                    let water = if tile(under).molten { 2 } else if tile(under).liquid { 1 } else { 0 };
                    // Pack the substrate UV beside the four original wall mask coordinates. Each
                    // integer remains exact even at the largest supported (8192 texel) atlas.
                    let packed = [tint[0]*1024.0 + f64::from(ux & 1023), tint[1]*32.0 + f64::from((ux >> 10) | (water << 3)),
                                  tint[2]*1024.0 + f64::from(uy & 1023), tint[3]*8.0 + f64::from(uy >> 10)];
                    let mask = mx - f64::from((clip << 14) | (wedges << 20));
                    inst.push(px,py,P,P,f.x,f.y,mask,my,l/P,xf,yf,f64::from(flags),packed[0],packed[1],packed[2],packed[3]);
                    if !plain {
                        contacts.ground(&mut inst,i,l);
                    }
                }
            }
            for rf in &rims {
                let (mx, my) = top_mask_f.as_ref().map_or((-1.0, 0.0), |m| (m.x, m.y));
                inst.push(px, py, P, P, rf.x, rf.y, mx, my, l / P, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
            }
            if content::is_drop(g) {
                // a pit with a floor of its own (a chasm): the faces going down into it, over its floor
                drops.pit(&mut inst, rim_at, false, x, y, px, py);
            }
            // foam where a waterfall lands (the water tile north of this one is higher)
            if tile(g).fall_foam && g_at(x, y - 1) == g && l_at(x, y - 1) > l {
                if let Some(fm) = atlas.get("fm:0") {
                    let mv = &fm[variant(xf, yf, seed + 21.0, fm.len() as f64) as usize];
                    inst.push(px, py, P, P, mv.x, mv.y, -1.0, -1.0, l / P, xf, yf, f64::from(flag::TINTALL), 1.0, 1.0, 1.0, 1.0);
                }
            }
            // cliff face below
            if sloped {
                let kind = lay_kind.unwrap();
                if kind[i] & KIND::CUT != 0 {
                    // a tile cut at 45 degrees: the cut half is the lower ground beside it (land or water). It is
                    // drawn as that neighbour's ground and counts as that neighbour's tile (its fog, its water).
                    for c in 0..4 {
                        let sx = if c < 2 { 1 } else { -1 };
                        let sy = if c == 1 || c == 2 { 1 } else { -1 };
                        let (la, lb, ga, gb) = (l_at(x + sx, y), l_at(x, y + sy), g_at(x + sx, y), g_at(x, y + sy));
                        if ga == T::VOID || gb == T::VOID || la >= l || lb >= l {
                            continue;
                        }
                        let (nx, ny, lg, ll) = if la >= lb { (x + sx, y, ga, la) } else { (x, y + sy, gb, lb) };
                        if let (Some(lfs), Some(mk)) = (atlas.get(&format!("g:{lg}")), atlas.get(&format!("dg:{c}"))) {
                            let f = &lfs[phase(x,y,seed,lfs.len())];
                            inst.push(px, py, P, P, f.x, f.y, mk[0].x, mk[0].y, ll / P, nx as f64, ny as f64, 0.0, 1.0, 1.0, 1.0, 1.0);
                            contacts.ground(&mut inst,i,ll);
                        }
                    }
                }
                if let Some(&(start,end)) = ranges.get(&i) {
                    inst.append(&faces.f[start*FLOATS..end*FLOATS]);
                }
            }
            if let Some(f) = doors.get(&i) {
                let floor = shape::shape::lift_at(gameplay, i);
                inst.push(px, py, P, P, f.x, f.y, -1., -1., floor / P, xf, yf, 0., 1., 1., 1., 1.);
            }
            // (no upright faces below a tile: in a flat grid a wall is the tiles it stands on)
        }
        // props of this row
        for x in rx0..rx1 {
            let i = idx(x, y);
            let d = deco[i];
            if ground[i] == T::VOID {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            // standing props are per-frame sprite instances (props.ts); only flat decals stay in the chunk
            if d != 0 && prop(d).is_some_and(|p| p.decal) {
                if let Some(dl) = atlas.get(&format!("d:{d}")) {
                    let f = &dl[variant(xf, yf, seed + f64::from(d) * 7.0, dl.len() as f64) as usize];
                    inst.sprite(f, xf, yf, xf, yf, 0.0, top, 0.0, [1.0, 1.0, 1.0], 1.0, 0.0);
                }
            }
            // bridge rails on plank tiles spanning water
            if tile(ground[i]).bridge && dim.kind != DimKind::Interior {
                let wet = |xx: i64, yy: i64| {
                    let gg = g_at(xx, yy);
                    tile(gg).water.is_some() || gg == T::VOID
                };
                let ns = wet(x - 1, y) && wet(x + 1, y);
                let ew = wet(x, y - 1) && wet(x, y + 1);
                let rl = if ns || ew { atlas.get(if ns { "rail:ns" } else { "rail:ew" }) } else { None };
                if let Some(rl) = rl {
                    inst.sprite(&rl[0], xf, yf, xf, yf, 0.0, top, 0.0, [1.0, 1.0, 1.0], 1.0, 0.0);
                }
            }
            // wall torches on south-facing interior walls
            if torch_at(dim, x as usize, y as usize) {
                let tl = atlas.get("torch");
                let ls = f64::from(lift_px[i + w as usize]);
                if let Some(tl) = tl {
                    let f = &tl[0];
                    inst.push(xf * P - f.ox, top + yf * P - f.oy, f.w, f.h, f.x, f.y, -1.0, -1.0, ls / P, xf, yf, f64::from(auto::FIXTURE), 1.0, 1.0, 1.0, 1.0);
                    torches.push([xf + 0.5, yf + 1.05, ls / P + 0.6]);
                }
            }
        }
    }
    StaticOut { inst, torches, windows }
}
