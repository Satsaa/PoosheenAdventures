//! Port of `demo/src/render/bake/walls.ts`.
//!
//! Wall tiles as baked sprites.
//!
//! The map is a flat grid of tiles. A tile of raised ground that a wall face crosses gets a sprite
//! of its own, baked here from the terrain model (shape crate, `core/shape.ts`): for every texel the
//! height of the surface there, the face it belongs to, and from those the face texture, its shading
//! and its normal. Two tiles with the same surroundings share one sprite, so a straight wall is a
//! handful of pieces repeated, and a hand-drawn sheet can replace them key for key.
//!   key: wl:<ground>:<variant>:<shape of the surroundings>
//! The top of the tile (where the surface is at full height) is left empty: the ground tile under
//! it shows there.

use crate::sheet::{add_to_sheet, or1, AssetSheet, Frame, Sprite};
use jsnum::{math, rem, to_js_string, JsSet};
use shape::shape::{lows_of, over_info, Field, Low, WallPatterns, KIND};
use std::collections::{HashMap, HashSet};

/// What the renderer's layout knows of a dimension's shape (compose.ts `Layout`).
pub struct WallShapeData<'a> {
    /// lift in px per tile (Int16Array)
    pub lift_px: &'a [i16],
    pub kind: &'a [u8],
    pub fits: &'a [u8],
    pub walls: WallPatterns,
}

/// Forget every wall piece baked so far and give their room back. Wall pieces belong to a world:
/// when another world is shown, the last one's pieces would only fill the sheet until none fit,
/// and walls without a piece are drawn the slow way.
pub fn reset_wall_sprites(sheet: &mut AssetSheet) {
    let (Some(spare), Some(_)) = (sheet.spare_start, sheet.cursor) else { return };
    let keys: Vec<String> = sheet.frames.keys().filter(|k| k.starts_with("wl:")).cloned().collect();
    for k in keys {
        sheet.frames.delete(&k);
    }
    sheet.cursor = Some(spare);
}

/// What `wall_sprite` gives: the piece's frame, nothing (`null`: the sheet is full, or has no room
/// for pieces) or `NO_FACE` (the tile turns out to have no wall face on it: nothing is drawn for it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallPiece {
    Frame(Frame),
    Null,
    NoFace,
}

/// how many wall tiles were baked, and how many found the sheet full (those are drawn the slow way)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallStats {
    pub baked: f64,
    pub full: f64,
}

/// The module state of walls.ts: the keys found blank, and `wallStats`. Keep one for the session.
#[derive(Default)]
pub struct WallBaker {
    blank: JsSet<String>,
    /// pieces baked ahead (`prebake`), by key; None: blank
    ready: HashMap<String, Option<Sprite>>,
    pub stats: WallStats,
}

fn sig(lows: &[&Low], l: f64) -> String {
    let s = to_js_string;
    lows.iter()
        .map(|q| {
            let mut t = format!("{},{},{},{},{}", s(q.ox / 16.0), s(q.oy / 16.0), s(l - q.lq), s(q.rx), s(q.ry));
            if let (Some(cx), Some(cy)) = (q.cx, q.cy) {
                t += &format!(",{},{}", s(cx / 16.0), s(cy / 16.0));
            }
            t
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Only the lower ground that shapes this tile: what is too far for its wall to reach the tile is
/// left out, and so is what lies behind other lower ground that is at least as low (a straight wall
/// is shaped by the row beside it, not by the tiles further along). What is left names the piece,
/// so every tile of a straight wall is the same sprite.
fn relevant(lows: &[Low], sx: f64, sy: f64) -> Vec<&Low> {
    let near: Vec<&Low> = lows
        .iter()
        .filter(|q| {
            let gx = math::max_n(&[q.ox - 16.0, -q.ox - 16.0, 0.0]);
            let gy = math::max_n(&[q.oy - 16.0, -q.oy - 16.0, 0.0]);
            let (rx, ry) = (q.rx * sx, q.ry * sy);
            let mut d = math::max(if gx <= 0.0 { 0.0 } else if rx < 0.25 { 9.0 } else { gx / rx }, if gy <= 0.0 { 0.0 } else if ry < 0.25 { 9.0 } else { gy / ry });
            if let (Some(cx), Some(cy)) = (q.cx, q.cy) {
                // the nearest the tile comes to the cut's diagonal
                let u = math::max_n(&[cx - 16.0, -cx, 0.0]);
                let v = math::max_n(&[cy - 16.0, -cy, 0.0]);
                let (rd, past) = (rx + ry, u + v - 16.0);
                d = math::max(d, if past <= 0.0 { 0.0 } else if rd < 0.25 { 9.0 } else { past / rd });
            }
            d < 1.0
        })
        .collect();
    let sign = math::sign;
    near.iter()
        .enumerate()
        .filter(|&(qi, q)| {
            q.cx.is_some()
                || !near.iter().enumerate().any(|(oi, o)| {
                    oi != qi
                        && o.cx.is_none()
                        && o.lq <= q.lq
                        && math::abs(o.ox) <= math::abs(q.ox)
                        && math::abs(o.oy) <= math::abs(q.oy)
                        && (o.ox == 0.0 || sign(o.ox) == sign(q.ox))
                        && (o.oy == 0.0 || sign(o.oy) == sign(q.oy))
                        && (math::abs(o.ox) < math::abs(q.ox) || math::abs(o.oy) < math::abs(q.oy))
                })
        })
        .map(|(_, q)| *q)
        .collect()
}

/// What names a tile's piece, and what it is baked from.
struct Plan {
    key: String,
    lows: Vec<Low>,
    l: f64,
    sx: f64,
    sy: f64,
}

/// The piece for the wall faces on tile (x, y): None when the tile has none.
fn plan(dim_w: usize, dim_h: usize, sh: &WallShapeData, x: usize, y: usize, face_key: &str) -> Option<Plan> {
    let i = y * dim_w + x;
    let l = f64::from(sh.lift_px[i]);
    let f = Field { w: dim_w as i32, h: dim_h as i32, lift: Box::new(|j| f64::from(sh.lift_px[j])), kind: Box::new(|j| sh.kind[j]), pat: sh.walls };
    let (sx, sy) = (f64::from(sh.fits[i * 2]) / 255.0, f64::from(sh.fits[i * 2 + 1]) / 255.0);
    let all = lows_of(&f, x as i32, y as i32);
    let lows = relevant(&all, sx, sy);
    if lows.is_empty() {
        return None;
    }
    let key = format!("wl:{face_key}:{}:{},{}:{}", if sh.kind[i] & KIND::LIP != 0 { 1 } else { 0 }, sh.fits[i * 2], sh.fits[i * 2 + 1], sig(&lows, l));
    Some(Plan { key, lows: lows.iter().map(|q| **q).collect(), l, sx, sy })
}

/// a tile that may get a wall piece: (x, y, its face texture, the face's key)
pub type WallTile = (usize, usize, Frame, String);

impl WallBaker {
    /// Bakes on all threads the pieces `wall_sprite` would bake for `tiles` (a piece is the same
    /// whoever bakes it). `wall_sprite` still adds them to the sheet one at a time, in its own order,
    /// so the sheet comes out byte for byte the same.
    pub fn prebake(&mut self, sheet: &AssetSheet, dim_w: usize, dim_h: usize, sh: &WallShapeData, tiles: &[WallTile]) {
        if sheet.cursor.is_none() || tiles.len() < 2 || pcore::par::threads() <= 1 {
            return;
        }
        let plans = pcore::par::map(tiles.len(), |k| plan(dim_w, dim_h, sh, tiles[k].0, tiles[k].1, &tiles[k].3));
        let mut todo: Vec<(&Plan, Frame)> = Vec::new();
        let mut seen = HashSet::new();
        for (p, t) in plans.iter().zip(tiles) {
            if let Some(p) = p {
                if !sheet.frames.has(&p.key) && !self.blank.has(&p.key) && !self.ready.contains_key(&p.key) && seen.insert(&p.key) {
                    todo.push((p, t.2));
                }
            }
        }
        let made = pcore::par::map(todo.len(), |k| paint(sheet, todo[k].0, todo[k].1));
        for ((p, _), s) in todo.into_iter().zip(made) {
            self.ready.insert(p.key.clone(), s);
        }
    }

    /// The baked sprite of the wall faces on tile (x, y), or Null when the tile has none or the sheet is full.
    #[allow(clippy::too_many_arguments)]
    pub fn wall_sprite(&mut self, sheet: &mut AssetSheet, dim_w: usize, dim_h: usize, sh: &WallShapeData, x: usize, y: usize, face: Frame, face_key: &str) -> WallPiece {
        if sheet.cursor.is_none() {
            return WallPiece::Null;
        }
        let Some(p) = plan(dim_w, dim_h, sh, x, y, face_key) else { return WallPiece::NoFace };
        if let Some(had) = sheet.frames.get(&p.key) {
            return WallPiece::Frame(had[0]);
        }
        if self.blank.has(&p.key) {
            return WallPiece::NoFace;
        }
        let made = match self.ready.remove(&p.key) {
            Some(s) => s,
            None => paint(sheet, &p, face),
        };
        let Some(s) = made else {
            self.blank.add(p.key);
            return WallPiece::NoFace;
        };
        if !add_to_sheet(sheet, &p.key, &s) {
            self.stats.full += 1.0;
            return WallPiece::Null;
        }
        self.stats.baked += 1.0;
        WallPiece::Frame(sheet.frames.get(&p.key).expect("a piece just added")[0])
    }
}

/// A piece's sprite, from its face texture in `sheet`: None when no texel of it is face (the tile
/// is all top).
fn paint(sheet: &AssetSheet, p: &Plan, face: Frame) -> Option<Sprite> {
    let (l, sx, sy, owned) = (p.l, p.sx, p.sy, &p.lows);
    {
        let s_ = face.s;
        let n = (16.0 * s_) as usize;
        let big_w = sheet.w as f64;
        let mut s = Sprite::new(n, n, 0.0, 0.0);
        s.scale = s_;
        let mut any = false;
        for ty in 0..n {
            for tx in 0..n {
                let (px, py) = ((tx as f64 + 0.5) / s_, (ty as f64 + 0.5) / s_);
                let o = over_info(l, owned, px, py, sx, sy);
                if o.h >= l - 0.3 {
                    continue; // the top: the ground tile shows
                }
                let d_l = math::max(l - o.low_l, 0.01);
                let frac = math::min(1.0, math::max(0.0, (o.h - o.low_l) / d_l));
                if o.dir >= 5.0 && frac < 0.02 {
                    continue; // the cut half of a diagonal tile: the lower ground shows (drawn under this)
                }
                let cut = o.dir;
                let dir = if o.dir >= 5.0 {
                    if o.dir == 6.0 || o.dir == 7.0 {
                        1.0
                    } else {
                        2.0
                    }
                } else {
                    o.dir
                };
                let ext = math::max(o.run, 2.0);
                let down = (1.0 - frac) * ext;
                // lay the face texture down the face at an even scale: across it along the wall, down it from the top edge
                let u_f = math::min(15.999, math::max(0.0, if dir <= 2.0 { px } else { py }));
                let mut v_f = down;
                if v_f >= 48.0 {
                    v_f = 4.0 + rem(v_f - 4.0, 44.0);
                }
                let at = (((face.y + math::floor(v_f * s_)) * big_w + face.x + math::floor(u_f * s_)) * 4.0) as usize;
                let (mut k, mut add) = (1.0, 0.0);
                if down < 1.5 {
                    k = 1.35;
                    add = 15.0; // the coping along the top edge
                } else if down < 2.5 && ext > 6.0 {
                    k = 0.7;
                }
                if frac * ext < 1.5 {
                    k *= 0.72; // where it meets the ground
                }
                let alb = |c: usize| math::min(255.0, f64::from(sheet.albedo[at + c]) * k + add);
                let rgb = [alb(0), alb(1), alb(2)];
                // the face's own slope, with the texture's relief turned to lie on it
                let mut pn = if dir == 1.0 {
                    [0.0, d_l, o.run]
                } else if dir == 2.0 {
                    [0.0, -d_l, o.run]
                } else if dir == 3.0 {
                    [-d_l, 0.0, o.run]
                } else {
                    [d_l, 0.0, o.run]
                };
                if cut >= 5.0 {
                    pn = [(if cut <= 6.0 { 0.707 } else { -0.707 }) * d_l, (if cut == 6.0 || cut == 7.0 { 0.707 } else { -0.707 }) * d_l, o.run];
                }
                let pl = or1(math::hypot3(pn[0], pn[1], pn[2]));
                let nrm = |c: usize| f64::from(sheet.normal[at + c]) / 127.5 - 1.0;
                let (dx0, dy0, dz0) = (nrm(0), nrm(1) - 1.0, nrm(2));
                let det = if dir == 1.0 {
                    [dx0, dy0, dz0]
                } else if dir == 2.0 {
                    [-dx0, -dy0, dz0]
                } else if dir == 3.0 {
                    [-dy0, dx0, dz0]
                } else {
                    [dy0, -dx0, dz0]
                };
                let (er, eg, eb) = (f64::from(sheet.emissive[at]), f64::from(sheet.emissive[at + 1]), f64::from(sheet.emissive[at + 2]));
                let emit = if er != 0.0 || eg != 0.0 || eb != 0.0 { Some([er, eg, eb]) } else { None };
                s.set(
                    tx,
                    ty,
                    rgb,
                    pn[0] / pl + det[0] * 0.6,
                    pn[1] / pl + det[1] * 0.6,
                    pn[2] / pl + det[2] * 0.6,
                    (o.h - l) / 16.0,
                    emit,
                    f64::from(sheet.emissive[at + 3]),
                );
                any = true;
            }
        }
        any.then_some(s)
    }
}
