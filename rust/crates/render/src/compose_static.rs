//! `buildStatic` of `demo/src/render/lit/compose.ts` (split from `compose.rs` for size): the sprite
//! instances of the static terrain, in global painter order.

use crate::compose::{auto, flag, torch_at, variant, InstBuf, Layout, StaticFeatures, P};
use crate::palette::pal;
use crate::terrain::KIND;
use crate::util::hash2;
use shape::shape::MAX_REACH;
use bake::sheet::{AssetSheet, Frame};
use bake::walls::{FaceKey, WallBaker, WallPiece, WallShapeData};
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

/// a frame list of the sheet, copied out (the sheet takes wall pieces while the chunk is built)
fn get(sheet: &AssetSheet, k: &str) -> Option<Vec<Frame>> {
    sheet.frames.get(k).cloned()
}

/// the name of a corner shape, as the sheet's keys spell it
fn shape_str(s: content::CornerShape) -> String {
    match s.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!("a string union"),
    }
}

/// Sprite instances for the tiles in `rect` (inclusive-exclusive), in global painter order.
/// (`baker` is the module state of bake/walls.ts: keep one for the session)
pub fn build_static(dim: &Dimension, lay: &Layout, sheet: &mut AssetSheet, baker: &mut WallBaker, seed: f64, rect: Option<TileRect>, out: Option<InstBuf>) -> StaticOut {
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
    let g_at = |x: i64, y: i64| if x < 0 || y < 0 || x >= wi || y >= hi { T::VOID } else { ground[idx(x, y)] };
    let l_at = |x: i64, y: i64| if x < 0 || y < 0 || x >= wi || y >= hi { void_lift_px } else { f64::from(lift_px[idx(x, y)]) };
    // the ground whose face texture a wall under ground g shows: earth under anything that grows or is trodden
    let face_ground = |g: u8| -> u8 { tile(g).face_ground.unwrap_or(g) };
    // which corners of tile (x, y) are another ground's, cut at 45 degrees (bit 0 NE, 1 SE, 2 SW, 3 NW)
    let flat_cuts = |x: i64, y: i64| -> u32 {
        let g = g_at(x, y);
        if g == T::VOID {
            return 0;
        }
        let (p, l) = (pal(g), l_at(x, y));
        if p.liquid {
            return 0;
        }
        let mut out = 0;
        for c in 0..4 {
            let sx = if c < 2 { 1 } else { -1 };
            let sy = if c == 1 || c == 2 { 1 } else { -1 };
            let b = g_at(x + sx, y);
            if b == g || b == T::VOID || b != g_at(x, y + sy) || l_at(x + sx, y) != l || l_at(x, y + sy) != l {
                continue;
            }
            if g_at(x - sx, y) == b || g_at(x, y - sy) == b {
                continue;
            }
            let q = pal(b);
            if q.liquid || (q.prio > p.prio && p.prio >= 0.0) {
                out |= 1 << c;
            }
        }
        out
    };
    // is the land tile at (nx, ny) cut at 45 degrees along its edge with the water tile at (x, y)?
    let cut_toward = |nx: i64, ny: i64, x: i64, y: i64| -> bool {
        let cuts = flat_cuts(nx, ny);
        for c in 0..4 {
            if cuts & (1 << c) == 0 {
                continue;
            }
            let sx = if c < 2 { 1 } else { -1 };
            let sy = if c == 1 || c == 2 { 1 } else { -1 };
            if (nx + sx == x && ny == y) || (nx == x && ny + sy == y) {
                return true;
            }
        }
        false
    };
    // corner textures in the sheet win; a sheet without them falls back to shader-drawn rims
    let art = sheet.frames.contains_key("wm:round:0");
    let lay_kind = lay.kind.as_ref();
    // the wall pieces the tiles below will ask for, baked ahead on all threads (where there are threads)
    if let (Some(kind), Some(fits), Some(walls)) = (lay.kind.as_ref(), lay.fits.as_ref(), lay.walls) {
        if pcore::par::threads() > 1 {
            let mut tiles = Vec::new();
            for y in ry0..ry1 {
                for x in rx0..rx1 {
                    let (i, g) = (idx(x, y), ground[idx(x, y)]);
                    if g == T::VOID || kind[i] & KIND::SLOPED == 0 || !sheet.frames.contains_key(&format!("g:{g}")) || !sheet.frames.contains_key(&format!("f:{g}")) {
                        continue;
                    }
                    let fg = face_ground(g);
                    let ff = sheet.frames.get(&format!("f:{fg}")).or_else(|| sheet.frames.get(&format!("f:{g}"))).unwrap()[0];
                    tiles.push((x as usize, y as usize, ff, FaceKey { ground: fg, variant: 0 }));
                }
            }
            let sh = WallShapeData { lift_px, kind, fits, walls };
            baker.prebake(sheet, dim.w, dim.h, &sh, &tiles);
        }
    }
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            let i = idx(x, y);
            let g = ground[i];
            if g == T::VOID {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            let l = f64::from(lift_px[i]);
            // (a flat grid: every tile is drawn in its own place, whatever its height)
            let (px, py) = (xf * P, top + yf * P);
            let Some(gl) = get(sheet, &format!("g:{g}")) else { continue };
            let p = pal(g);
            // sides that slope down to lower ground are drawn by one "slope" instance; the top keeps
            // only what is really at the top, and loses the rims and corner cuts of a box-shaped tile
            let sloped = lay_kind.is_some_and(|k| k[i] & KIND::SLOPED != 0) && sheet.frames.contains_key(&format!("f:{g}"));
            // the wall faces on this tile: a baked sprite, shared by every tile with the same surroundings.
            // (Only if the sheet has no room left are they drawn straight from the model.)
            let (mut wf, mut face_f, mut no_face): (Option<Frame>, Option<Frame>, bool) = (None, None, false);
            if sloped {
                // one face material along a wall, whatever ground lies on top of it (a path, a patch of sand)
                let fg = face_ground(g);
                let fl = get(sheet, &format!("f:{fg}")).or_else(|| get(sheet, &format!("f:{g}"))).unwrap();
                let fv = 0; // (one face texture per ground: half as many wall pieces to bake and keep)
                let ff = fl[fv];
                let sh = WallShapeData { lift_px, kind: lay.kind.as_ref().unwrap(), fits: lay.fits.as_ref().unwrap(), walls: lay.walls.unwrap() };
                match baker.wall_sprite(sheet, dim.w, dim.h, &sh, x as usize, y as usize, ff, FaceKey { ground: fg, variant: fv as u8 }) {
                    WallPiece::NoFace => no_face = true,
                    WallPiece::Frame(f) => wf = Some(f),
                    WallPiece::Null => {}
                }
                face_f = Some(ff);
            }
            let mut flags: u32 = if sloped && wf.is_none() && !no_face { flag::SLOPED } else { 0 };
            // (the void beside a map is not lower ground: no rim, no corner cut and no wall foot toward it)
            let lv = |xx: i64, yy: i64| if g_at(xx, yy) == T::VOID { l } else { l_at(xx, yy) };
            let (l_n, l_w, l_e, l_nw, l_ne) = (lv(x, y - 1), lv(x - 1, y), lv(x + 1, y), lv(x - 1, y - 1), lv(x + 1, y - 1));
            if !p.liquid && !sloped {
                // raised edges: rims, outer corner cuts and inner corners from the 8-neighbourhood
                if l_n < l {
                    flags |= flag::BEV_N;
                }
                if l_w < l {
                    flags |= flag::BEV_W;
                }
                if l_e < l {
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
            let f0 = gl[variant(xf, yf, seed + f64::from(g), gl.len() as f64) as usize];
            let mut flip: u32 = if tile(g).flip && hash2(xf, yf, seed + 13.0) < 0.5 { 128 } else { 0 };
            // corner textures from the sheet (fallback: shader rims from the flags above)
            let (l_s, l_sw, l_se) = (lv(x, y + 1), lv(x - 1, y + 1), lv(x + 1, y + 1));
            let mut top_mask_f: Option<Frame> = None;
            let mut rims: Vec<Frame> = Vec::new();
            if art && !p.liquid && !sloped {
                let cut = (if l_n < l && l_w < l && l_nw < l { 1 } else { 0 }) | (if l_n < l && l_e < l && l_ne < l { 2 } else { 0 }) | (if l_s < l && l_e < l && l_se < l { 4 } else { 0 }) | (if l_s < l && l_w < l && l_sw < l { 8 } else { 0 });
                top_mask_f = if cut != 0 { get(sheet, &format!("wm:{}:{cut}", shape_str(tile(g).shape))).and_then(|l| l.first().copied()) } else { None };
                if top_mask_f.is_some() {
                    flip = 0;
                }
                let mut r = |k: &str| {
                    if let Some(f) = get(sheet, &format!("w:{g}:{k}")).and_then(|l| l.first().copied()) {
                        rims.push(f);
                    }
                };
                if l_n < l {
                    r("e0");
                }
                if l_e < l {
                    r("e1");
                }
                if l_s < l {
                    r("e2");
                }
                if l_w < l {
                    r("e3");
                }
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
                // wall-foot base piece instead of shader skirting
                // the dark line at the foot of a wall: only under a straight wall. Beside a tile cut at 45
                // degrees the wall's foot is the diagonal, and a line along the tile edge would stick out past it.
                let cut_at = |xx: i64, yy: i64| xx >= 0 && yy >= 0 && xx < wi && yy < hi && lay_kind.is_some_and(|k| k[idx(xx, yy)] & KIND::CUT != 0);
                let bb = (if l_n > l && !cut_at(x, y - 1) { 1 } else { 0 }) | (if l_e > l && !cut_at(x + 1, y) { 2 } else { 0 }) | (if l_w > l && !cut_at(x - 1, y) { 4 } else { 0 });
                let bf = if bb != 0 { get(sheet, &format!("wb:{bb}")).and_then(|l| l.first().copied()) } else { None };
                flags &= !(flag::BEV_N | flag::BEV_W | flag::BEV_E | auto::CUT_NW | auto::CUT_NE | auto::IN_NW | auto::IN_NE | auto::SK_N | auto::SK_E | auto::SK_W | auto::SK_NW | auto::SK_NE);
                let (mx, my) = top_mask_f.as_ref().map_or((-1.0, 0.0), |m| (m.x, m.y));
                if let Some(bf) = bf {
                    inst.push(px, py, P, P, f0.x, f0.y, mx, my, l / P, xf, yf, f64::from(flags | flip | auto::BASE), bf.x, bf.y, 1.0, 1.0);
                } else {
                    inst.push(px, py, P, P, f0.x, f0.y, mx, my, l / P, xf, yf, f64::from(flags | flip), 1.0, 1.0, 1.0, 1.0);
                }
            } else {
                let my = if flags & (flag::BEV_N | flag::BEV_W | flag::BEV_E | auto::IN_NW | auto::IN_NE) != 0 { tile(g).corner_r } else { 0.0 };
                inst.push(px, py, P, P, f0.x, f0.y, -1.0, my, l / P, xf, yf, f64::from(flags | flip), 1.0, 1.0, 1.0, 1.0);
            }
            // blends of other grounds over this tile are height blends: the tint carries this tile's own
            // ground frame (and whether it is drawn flipped) for the shader to weigh the two grounds' relief
            let hb = [f0.x, f0.y, if flip != 0 { -2.0 } else { -1.0 }, 1.0];
            // edge blends with higher-priority neighbours on the same level
            if p.prio >= 0.0 {
                let nbs: [(i64, i64, i64); 4] = [(x, y - 1, 0), (x + 1, y, 1), (x, y + 1, 2), (x - 1, y, 3)];
                for (nx, ny, dir) in nbs {
                    let ng = g_at(nx, ny);
                    if ng == g || ng == T::VOID {
                        continue;
                    }
                    let q = pal(ng);
                    if l_at(nx, ny) != l {
                        // (no surf against a wall: the wall's own foot is the shore there)
                        continue;
                    }
                    if p.liquid && !q.liquid && cut_toward(nx, ny, x, y) {
                        continue; // the shore there is the diagonal
                    }
                    if p.liquid && !q.liquid {
                        let fm = get(sheet, &format!("fm:{dir}")).unwrap();
                        let mv = &fm[variant(nx.min(x) as f64, ny.min(y) as f64, seed + 7.0 + dir as f64, fm.len() as f64) as usize];
                        let tint = tile(g).shore_tint.unwrap_or([1.0, 1.0, 1.0]);
                        inst.push(px, py, P, P, mv.x, mv.y, -1.0, -1.0, l / P, xf, yf, f64::from(flag::TINTALL), tint[0], tint[1], tint[2], 1.0);
                        if q.prio < 0.0 {
                            continue;
                        }
                    }
                    if q.prio <= p.prio {
                        continue;
                    }
                    if p.liquid && q.liquid {
                        continue;
                    }
                    let (Some(ngl), Some(mk)) = (get(sheet, &format!("g:{ng}")), get(sheet, &format!("m:{dir}"))) else { continue };
                    let nf = &ngl[variant(nx as f64, ny as f64, seed + f64::from(ng), ngl.len() as f64) as usize];
                    let mv = &mk[variant(nx.min(x) as f64, ny.min(y) as f64, seed + 3.0 + dir as f64, mk.len() as f64) as usize];
                    inst.push(px, py, P, P, nf.x, nf.y, mv.x, mv.y, l / P, xf, yf, f64::from(flags & !(auto::CUT_NW | auto::CUT_NE)), hb[0], hb[1], hb[2], hb[3]);
                }
                // outer corners: a diagonal neighbour of higher priority whose two orthogonal neighbours are not it
                let cns: [(i64, i64, i64); 4] = [(-1, -1, 0), (1, -1, 1), (1, 1, 2), (-1, 1, 3)];
                for (dx, dy, c) in cns {
                    let ng = g_at(x + dx, y + dy);
                    let og = g_at(x + dx, y);
                    if flat_cuts(x, y) == 0 && !cut_toward(x + dx, y, x, y) && !cut_toward(x, y + dy, x, y) && og != g && og != T::VOID && og == g_at(x, y + dy) && pal(og).prio > p.prio && !(p.liquid && pal(og).liquid) && l_at(x + dx, y) == l && l_at(x, y + dy) == l {
                        // inner corner: two edges of the same neighbour meet; fill the concave corner
                        if let (Some(ngl), Some(mk)) = (get(sheet, &format!("g:{og}")), get(sheet, &format!("mi:{c}"))) {
                            let v = variant((x + dx) as f64, yf, seed + f64::from(og), ngl.len() as f64) as usize;
                            inst.push(px, py, P, P, ngl[v].x, ngl[v].y, mk[0].x, mk[0].y, l / P, xf, yf, 0.0, hb[0], hb[1], hb[2], hb[3]);
                        }
                    }
                    if ng == g || ng == T::VOID || g_at(x + dx, y) == ng || g_at(x, y + dy) == ng {
                        continue;
                    }
                    if flat_cuts(x + dx, y + dy) != 0 || flat_cuts(x, y) != 0 {
                        continue; // a 45 degree line passes here: no corner blend across it
                    }
                    let q = pal(ng);
                    if q.prio <= p.prio || (p.liquid && q.liquid) || l_at(x + dx, y + dy) != l || l_at(x + dx, y) != l || l_at(x, y + dy) != l {
                        continue;
                    }
                    let (Some(ngl), Some(mk)) = (get(sheet, &format!("g:{ng}")), get(sheet, &format!("mc:{c}"))) else { continue };
                    let nf = &ngl[variant((x + dx) as f64, (y + dy) as f64, seed + f64::from(ng), ngl.len() as f64) as usize];
                    let mv = &mk[variant(xf, yf, seed + 5.0 + c as f64, mk.len() as f64) as usize];
                    inst.push(px, py, P, P, nf.x, nf.y, mv.x, mv.y, l / P, xf, yf, f64::from(flags & !(auto::CUT_NW | auto::CUT_NE)), hb[0], hb[1], hb[2], hb[3]);
                }
            }
            // ground that ends in a 45 degree line: where the same other ground lies on two sides that meet
            // (and not on the other two), that corner's half of the tile is the other ground. Water takes
            // the corner of land, and of two kinds of land the one that blends over the other does.
            let cuts = flat_cuts(x, y);
            for c in 0..4 {
                if cuts & (1 << c) == 0 {
                    continue;
                }
                let og = g_at(x + if c < 2 { 1 } else { -1 }, y);
                let (Some(ogl), Some(mk)) = (get(sheet, &format!("g:{og}")), get(sheet, &format!("dg:{c}"))) else { continue };
                let nf = &ogl[variant(xf, yf, seed + f64::from(og), ogl.len() as f64) as usize];
                inst.push(px, py, P, P, nf.x, nf.y, mk[0].x, mk[0].y, l / P, xf, yf, 0.0, hb[0], hb[1], hb[2], hb[3]);
            }
            for rf in &rims {
                let (mx, my) = top_mask_f.as_ref().map_or((-1.0, 0.0), |m| (m.x, m.y));
                inst.push(px, py, P, P, rf.x, rf.y, mx, my, l / P, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
            }
            // foam where a waterfall lands (the water tile north of this one is higher)
            if tile(g).fall_foam && g_at(x, y - 1) == g && l_at(x, y - 1) > l {
                if let Some(fm) = get(sheet, "fm:0") {
                    let mv = &fm[variant(xf, yf, seed + 21.0, fm.len() as f64) as usize];
                    inst.push(px, py, P, P, mv.x, mv.y, -1.0, -1.0, l / P, xf, yf, f64::from(flag::TINTALL), 1.0, 1.0, 1.0, 1.0);
                }
            }
            // cliff face below
            if sloped {
                let kind = lay_kind.unwrap();
                // everything this tile's sloped sides can project to: from its top row at full lift down
                // to its bottom row at the lift of the lowest ground around it
                let mut low = l;
                for dy in -3..=3 {
                    for dx in -3..=3 {
                        let (xx, yy) = (x + dx, y + dy);
                        if xx < 0 || yy < 0 || xx >= wi || yy >= hi || (kind[idx(xx, yy)] & 3) == KIND::VOID {
                            continue;
                        }
                        low = low.min(f64::from(lift_px[idx(xx, yy)]));
                    }
                }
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
                        if let (Some(lfs), Some(mk)) = (get(sheet, &format!("g:{lg}")), get(sheet, &format!("dg:{c}"))) {
                            let f = &lfs[variant(nx as f64, ny as f64, seed + f64::from(lg), lfs.len() as f64) as usize];
                            inst.push(px, py, P, P, f.x, f.y, mk[0].x, mk[0].y, ll / P, nx as f64, ny as f64, 0.0, 1.0, 1.0, 1.0, 1.0);
                        }
                    }
                }
                if let Some(wf) = &wf {
                    // a wall face is seen from the lower ground it looks at: it counts as that ground's tile, so
                    // it clears of fog with the place in front of it, while the top above keeps its own
                    // (as far off as lower ground can shape this tile: a face runs further the more levels it falls)
                    let r = i64::from(pats.reach(l).clamp(1, MAX_REACH));
                    let (mut fx, mut fy) = (x, y);
                    let mut best = f64::INFINITY;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let (xx, yy) = (x + dx, y + dy);
                            let d2 = (dx * dx + dy * dy) as f64 - if dy > 0 { 0.5 } else { 0.0 }; // (of two as near, the one to the south: that face is the one seen most)
                            if d2 >= best || xx < 0 || yy < 0 || xx >= wi || yy >= hi || ground[idx(xx, yy)] == T::VOID || f64::from(lift_px[idx(xx, yy)]) >= l {
                                continue;
                            }
                            best = d2;
                            fx = xx;
                            fy = yy;
                        }
                    }
                    inst.push(px, py, P, P, wf.x, wf.y, -1.0, 0.0, l / P, fx as f64, fy as f64, f64::from(auto::WALLFACE), 1.0, 1.0, 1.0, 1.0);
                } else if !no_face {
                    let ff = face_f.as_ref().unwrap();
                    inst.push(px, py, P, P, ff.x, ff.y, -3.0, 1.0, l / P, xf, yf, 0.0, low, 1.0, 1.0, 1.0);
                }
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
                if let Some(dl) = get(sheet, &format!("d:{d}")) {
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
                let rl = if ns || ew { get(sheet, if ns { "rail:ns" } else { "rail:ew" }) } else { None };
                if let Some(rl) = rl {
                    inst.sprite(&rl[0], xf, yf, xf, yf, 0.0, top, 0.0, [1.0, 1.0, 1.0], 1.0, 0.0);
                }
            }
            // wall torches on south-facing interior walls
            if torch_at(dim, x as usize, y as usize) {
                let tl = get(sheet, "torch");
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
