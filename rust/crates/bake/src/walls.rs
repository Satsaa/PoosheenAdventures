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
use shape::shape::{lows_of, over_info, Field, Low, WallPatterns, KIND};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};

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
    sheet.walls.clear();
    sheet.cursor = sheet.spare_start;
}

/// What `wall_sprite` gives: the piece's frame, nothing (`null`: the sheet is full) or `NO_FACE`
/// (the tile turns out to have no wall face on it: nothing is drawn for it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallPiece {
    Frame(Frame),
    Null,
    NoFace,
}

/// how many wall tiles were baked, and how many found the sheet full (those are drawn the slow way)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallStats {
    pub baked: u32,
    pub full: u32,
}

/// The face texture a piece is painted with: the ground whose face it is, and which of its variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceKey {
    pub ground: u8,
    pub variant: u8,
}
impl fmt::Display for FaceKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.ground, self.variant)
    }
}

/// A number in a key: two are the same key exactly when they write the same (0 and -0 are one).
#[derive(Clone, Copy, Debug)]
struct KeyNum(f64);
impl KeyNum {
    fn bits(self) -> u64 {
        if self.0 == 0.0 {
            0
        } else if self.0.is_nan() {
            f64::NAN.to_bits()
        } else {
            self.0.to_bits()
        }
    }
}
impl PartialEq for KeyNum {
    fn eq(&self, o: &Self) -> bool {
        self.bits() == o.bits()
    }
}
impl Eq for KeyNum {}
impl Hash for KeyNum {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.bits().hash(h);
    }
}
impl fmt::Display for KeyNum {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // (+ 0.0: -0 writes as 0, the key it equals)
        write!(f, "{}", self.0 + 0.0)
    }
}

/// One piece of lower ground as a piece's key has it, relative to the tile's own top `l`: where it
/// lies in tiles, how far below, its runs, and the corner of a cut half.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LowSig {
    at: [KeyNum; 5],
    corner: Option<[KeyNum; 2]>,
}
impl LowSig {
    fn of(q: &Low, l: f64) -> Self {
        LowSig { at: [q.ox / 16.0, q.oy / 16.0, l - q.lq, q.rx, q.ry].map(KeyNum), corner: q.cx.zip(q.cy).map(|(cx, cy)| [cx / 16.0, cy / 16.0].map(KeyNum)) }
    }
}
impl fmt::Display for LowSig {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c, d, e] = self.at;
        write!(f, "{a},{b},{c},{d},{e}")?;
        if let Some([cx, cy]) = self.corner {
            write!(f, ",{cx},{cy}")?;
        }
        Ok(())
    }
}

/// What names a wall piece: its face texture, whether the tile is a lip, its fit and the lower
/// ground that shapes it. Its text (`Display`) is the TS's key, `wl:...`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WallKey {
    face: FaceKey,
    lip: bool,
    fit: [u8; 2],
    lows: Vec<LowSig>,
}
impl fmt::Display for WallKey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "wl:{}:{}:{},{}:", self.face, u8::from(self.lip), self.fit[0], self.fit[1])?;
        for (k, q) in self.lows.iter().enumerate() {
            if k > 0 {
                f.write_str(";")?;
            }
            write!(f, "{q}")?;
        }
        Ok(())
    }
}

/// The module state of walls.ts: the keys found blank, and `wallStats`. Keep one for the session.
#[derive(Default)]
pub struct WallBaker {
    /// the texels per px the pieces below were made at: a key names a piece at any scale, but
    /// whether it is blank, and its sprite, are the scale's
    scale: f64,
    blank: HashSet<WallKey>,
    /// pieces baked ahead (`prebake`), by key; None: blank
    ready: HashMap<WallKey, Option<(Sprite, Vec<u8>)>>,
    pub stats: WallStats,
    worker: Option<WorkerWalls>,
}

pub struct WallPatch {
    pub frame: Frame,
    pub sprite: Sprite,
    pub faces: Vec<u8>,
}

struct WorkerWalls {
    materials: HashMap<(usize, usize), FaceKey>,
    strips: HashMap<FaceKey, Sprite>,
    patches: Vec<WallPatch>,
}

/// Only the lower ground that shapes this tile: what is too far for its wall to reach the tile is
/// left out, and so is what lies behind other lower ground that is at least as low (a straight wall
/// is shaped by the row beside it, not by the tiles further along). What is left names the piece,
/// so every tile of a straight wall is the same sprite.
fn relevant(lows: &[Low], sx: f64, sy: f64) -> Vec<&Low> {
    let near: Vec<&Low> = lows
        .iter()
        .filter(|q| {
            let gx = (q.ox - 16.0).max(-q.ox - 16.0).max(0.0);
            let gy = (q.oy - 16.0).max(-q.oy - 16.0).max(0.0);
            let (rx, ry) = (q.rx * sx, q.ry * sy);
            let mut d = (if gx <= 0.0 { 0.0 } else if rx < 0.25 { 9.0 } else { gx / rx }).max(if gy <= 0.0 { 0.0 } else if ry < 0.25 { 9.0 } else { gy / ry });
            if let (Some(cx), Some(cy)) = (q.cx, q.cy) {
                // the nearest the tile comes to the cut's diagonal
                let u = (cx - 16.0).max(-cx).max(0.0);
                let v = (cy - 16.0).max(-cy).max(0.0);
                let (rd, past) = (rx + ry, u + v - 16.0);
                d = d.max(if past <= 0.0 { 0.0 } else if rd < 0.25 { 9.0 } else { past / rd });
            }
            d < 1.0
        })
        .collect();
    near.iter()
        .enumerate()
        .filter(|&(qi, q)| {
            q.cx.is_some()
                || !near.iter().enumerate().any(|(oi, o)| {
                    oi != qi
                        && o.cx.is_none()
                        && o.lq <= q.lq
                        && o.ox.abs() <= q.ox.abs()
                        && o.oy.abs() <= q.oy.abs()
                        && (o.ox == 0.0 || o.ox.signum() == q.ox.signum())
                        && (o.oy == 0.0 || o.oy.signum() == q.oy.signum())
                        && (o.ox.abs() < q.ox.abs() || o.oy.abs() < q.oy.abs())
                })
        })
        .map(|(_, q)| *q)
        .collect()
}

/// What names a tile's piece, and what it is baked from.
struct Plan {
    key: WallKey,
    lows: Vec<Low>,
    l: f64,
    sx: f64,
    sy: f64,
}

/// The piece for the wall faces on tile (x, y): None when the tile has none.
fn plan(dim_w: usize, dim_h: usize, sh: &WallShapeData, x: usize, y: usize, face: FaceKey) -> Option<Plan> {
    let i = y * dim_w + x;
    let l = f64::from(sh.lift_px[i]);
    let f = Field::of_arrays(dim_w as i32, dim_h as i32, sh.lift_px, sh.kind, sh.walls);
    let fit = [sh.fits[i * 2], sh.fits[i * 2 + 1]];
    let (sx, sy) = (f64::from(fit[0]) / 255.0, f64::from(fit[1]) / 255.0);
    let all = lows_of(&f, x as i32, y as i32);
    let lows = relevant(&all, sx, sy);
    if lows.is_empty() {
        return None;
    }
    let key = WallKey { face, lip: sh.kind[i] & KIND::LIP != 0, fit, lows: lows.iter().map(|q| LowSig::of(q, l)).collect() };
    Some(Plan { key, lows: lows.into_iter().copied().collect(), l, sx, sy })
}

/// a tile that may get a wall piece: (x, y, its face texture, the face's key)
pub type WallTile = (usize, usize, Frame, FaceKey);

impl WallBaker {
    pub fn for_chunk_worker(sheet: &AssetSheet) -> Self {
        let mut materials = HashMap::new();
        for (key, variants) in &sheet.frames {
            let Some(ground) = key.strip_prefix("f:").and_then(|s| s.parse().ok()) else { continue };
            for (variant, f) in variants.iter().enumerate() {
                materials.insert((f.x as usize, f.y as usize), FaceKey { ground, variant: variant as u8 });
            }
        }
        Self { worker: Some(WorkerWalls { materials, strips: HashMap::new(), patches: Vec::new() }), ..Self::default() }
    }

    pub fn take_patches(&mut self) -> Vec<WallPatch> {
        std::mem::take(&mut self.worker.as_mut().expect("chunk worker").patches)
    }

    /// Forget what was found for the last world's pieces (with `reset_wall_sprites`).
    pub fn reset(&mut self) {
        self.blank.clear();
        self.ready.clear();
    }

    /// Pieces are about to be made at `scale`: what was found at another scale does not hold.
    fn use_scale(&mut self, scale: f64) {
        if self.scale != scale {
            self.reset();
            self.scale = scale;
        }
    }

    /// Bakes on all threads the pieces `wall_sprite` would bake for `tiles` (a piece is the same
    /// whoever bakes it). `wall_sprite` still adds them to the sheet one at a time, in its own order,
    /// so the sheet comes out byte for byte the same.
    pub fn prebake(&mut self, sheet: &AssetSheet, dim_w: usize, dim_h: usize, sh: &WallShapeData, tiles: &[WallTile]) {
        if self.worker.is_some() || tiles.len() < 2 || pcore::par::threads() <= 1 {
            return;
        }
        self.use_scale(tiles[0].2.s); // (the faces of one call are all from one sheet)
        let plans = pcore::par::map(tiles.len(), |k| plan(dim_w, dim_h, sh, tiles[k].0, tiles[k].1, tiles[k].3));
        let mut todo: Vec<(&Plan, Frame)> = Vec::new();
        let mut seen = HashSet::new();
        for (p, t) in plans.iter().zip(tiles) {
            if let Some(p) = p {
                if !sheet.walls.contains_key(&p.key) && !self.blank.contains(&p.key) && !self.ready.contains_key(&p.key) && seen.insert(&p.key) {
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
    pub fn wall_sprite(&mut self, sheet: &mut AssetSheet, dim_w: usize, dim_h: usize, sh: &WallShapeData, x: usize, y: usize, face: Frame, face_key: FaceKey) -> WallPiece {
        let Some(p) = plan(dim_w, dim_h, sh, x, y, face_key) else { return WallPiece::NoFace };
        self.use_scale(face.s);
        if let Some(&had) = sheet.walls.get(&p.key) {
            return WallPiece::Frame(had);
        }
        if self.blank.contains(&p.key) {
            return WallPiece::NoFace;
        }
        let made = match self.ready.remove(&p.key) {
            Some(s) => s,
            None => match &mut self.worker {
                Some(w) => {
                    let k = w.materials[&(face.x as usize, face.y as usize)];
                    let strip = w.strips.entry(k).or_insert_with(|| crate::ground::face_strip(k.ground, f64::from(k.variant), face.s));
                    paint_layers(strip.w, [&strip.alb, &strip.nrm, &strip.emi], &p, Frame { x: 0.0, y: 0.0, ..face })
                }
                None => paint(sheet, &p, face),
            },
        };
        let Some((s, faces)) = made else {
            self.blank.insert(p.key);
            return WallPiece::NoFace;
        };
        if let Some(worker) = &mut self.worker {
            let Some(frame) = crate::sheet::place_sprite(&mut sheet.cursor, sheet.w, sheet.h, &s) else {
                return WallPiece::Null;
            };
            worker.patches.push(WallPatch { frame, sprite: s, faces });
            sheet.walls.insert(p.key, frame);
            return WallPiece::Frame(frame);
        }
        let Some(fr) = add_to_sheet(sheet, &s) else {
            self.stats.full += 1;
            return WallPiece::Null;
        };
        if sheet.face.len() != sheet.w * sheet.h * 2 {
            sheet.face = vec![0; sheet.w * sheet.h * 2];
        }
        for r in 0..s.h {
            let d = ((fr.y as usize + r) * sheet.w + fr.x as usize) * 2;
            sheet.face[d..d + s.w * 2].copy_from_slice(&faces[r * s.w * 2..(r + 1) * s.w * 2]);
        }
        sheet.walls.insert(p.key, fr);
        self.stats.baked += 1;
        WallPiece::Frame(fr)
    }
}

/// What a point light needs of the face a texel of a piece shows, as the renderer keeps it (2 bytes;
/// SPRITE_FS copies them into the g-buffer, LIGHT_FS reads them there). The face is upright along its
/// foot, the edge (or, cut at 45 degrees, the diagonal) of the lower tile it rises from; it is drawn
/// as a ramp inside the raised tile, rising back from that foot.
///   byte 0: (dir - 1) * 32 + 1 + how far the drawn ramp leans back from upright, atan(rise / run) in
///     30 steps of a right angle (dir as `over_info` gives it: 1 S, 2 N, 3 W, 4 E, 5..8 NE, SE, SW, NW;
///     its low 5 bits are never 0, which tells a face from a texel with none recorded)
///   byte 1: 1 (a face) + 16 * how far the texel is from the foot along the ground, in half tiles
/// `frac`: how far up the face the texel is (0 at its foot); `rise`, `run`: the face's, in px (for a
/// cut, `over_info`'s run is 0.354 of its run across the diagonal).
pub fn face_code(dir: u8, frac: f64, rise: f64, run: f64) -> [u8; 2] {
    let across = if dir >= 5 { run / (0.354 * std::f64::consts::SQRT_2) } else { run };
    let dist = frac * across / 16.0;
    let lean = (libm::atan2(rise, run.max(0.01)) / std::f64::consts::FRAC_PI_2 * 30.0 + 0.5).floor().clamp(0.0, 30.0) as u8 + 1;
    let half = (dist * 2.0 + 0.5).floor().clamp(0.0, 15.0) as u8;
    [(dir - 1) * 32 + lean, 1 + half * 16]
}

/// A piece's sprite, from its face texture in `sheet`, and its texels' faces (`face_code`, 2 bytes
/// a texel): None when no texel of it is face (the tile is all top).
fn paint(sheet: &AssetSheet, p: &Plan, face: Frame) -> Option<(Sprite, Vec<u8>)> {
    paint_layers(sheet.w, [&sheet.albedo, &sheet.normal, &sheet.emissive], p, face)
}

fn paint_layers(width: usize, [albedo, normal, emissive]: [&[u8]; 3], p: &Plan, face: Frame) -> Option<(Sprite, Vec<u8>)> {
    let (l, sx, sy, owned) = (p.l, p.sx, p.sy, &p.lows);
    let s_ = face.s;
    let n = (16.0 * s_) as usize;
    let big_w = width as f64;
    let mut s = Sprite::new(n, n, 0.0, 0.0);
    s.scale = s_;
    let mut faces = vec![0; n * n * 2];
    let mut any = false;
    for ty in 0..n {
        for tx in 0..n {
            let (px, py) = ((tx as f64 + 0.5) / s_, (ty as f64 + 0.5) / s_);
            let o = over_info(l, owned, px, py, sx, sy);
            if o.h >= l - 0.3 {
                continue; // the top: the ground tile shows
            }
            let d_l = (l - o.low_l).max(0.01);
            let frac = ((o.h - o.low_l) / d_l).clamp(0.0, 1.0);
            let cut = o.dir;
            if cut >= 5 && frac < 0.02 {
                continue; // the cut half of a diagonal tile: the lower ground shows (drawn under this)
            }
            // a cut is laid out as the straight face it looks most like: south (SE, SW) or north
            let dir = match cut {
                6 | 7 => 1,
                5 | 8 => 2,
                d => d,
            };
            let ext = o.run.max(2.0);
            let down = (1.0 - frac) * ext;
            // lay the face texture down the face at an even scale: across it along the wall, down it from the top edge
            let along = match cut {
                5 | 7 => px + py,
                6 | 8 => px - py,
                _ if dir <= 2 => px,
                _ => py,
            };
            let u_f = along.rem_euclid(16.0);
            let levels = shape::shape::levels_in(d_l);
            let v_f = ((1.0-frac)*levels).min(levels-0.00001).fract() * 16.0;
            let at = (((face.y + (v_f * s_).floor()) * big_w + face.x + (u_f * s_).floor()) * 4.0) as usize;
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
            let alb = |c: usize| (f64::from(albedo[at + c]) * k + add).min(255.0);
            let rgb = [alb(0), alb(1), alb(2)];
            // the face's own slope, with the texture's relief turned to lie on it
            let mut pn = if dir == 1 {
                [0.0, d_l, o.run]
            } else if dir == 2 {
                [0.0, -d_l, o.run]
            } else if dir == 3 {
                [-d_l, 0.0, o.run]
            } else {
                [d_l, 0.0, o.run]
            };
            if cut >= 5 {
                pn = [(if cut <= 6 { 0.707 } else { -0.707 }) * d_l, (if cut == 6 || cut == 7 { 0.707 } else { -0.707 }) * d_l, o.run];
            }
            let pl = or1(libm::hypot(libm::hypot(pn[0], pn[1]), pn[2]));
            let nrm = |c: usize| f64::from(normal[at + c]) / 127.5 - 1.0;
            let (dx0, dy0, dz0) = (nrm(0), nrm(1) - 1.0, nrm(2));
            let det = if cut >= 5 {
                let outward_x = if cut <= 6 { 1.0 } else { -1.0 };
                let outward_y = if cut == 6 || cut == 7 { 1.0 } else { -1.0 };
                let tangent_y = if cut == 5 || cut == 7 { 1.0 } else { -1.0 };
                [0.707 * (dx0 + dy0*outward_x), 0.707 * (dx0*tangent_y + dy0*outward_y), dz0]
            } else if dir == 1 {
                [dx0, dy0, dz0]
            } else if dir == 2 {
                [-dx0, -dy0, dz0]
            } else if dir == 3 {
                [-dy0, dx0, dz0]
            } else {
                [dy0, -dx0, dz0]
            };
            let (er, eg, eb) = (f64::from(emissive[at]), f64::from(emissive[at + 1]), f64::from(emissive[at + 2]));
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
                f64::from(emissive[at + 3]),
            );
            faces[(ty * n + tx) * 2..(ty * n + tx) * 2 + 2].copy_from_slice(&face_code(cut, frac, d_l, o.run));
            any = true;
        }
    }
    any.then_some((s, faces))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(g: u8) -> WallKey {
        WallKey { face: FaceKey { ground: g, variant: 0 }, lip: false, fit: [255, 255], lows: vec![] }
    }

    /// What was found blank (or baked ahead) at one scale is forgotten at another, and on a reset.
    #[test]
    fn blank_pieces_belong_to_their_scale_and_world() {
        let mut b = WallBaker::default();
        b.use_scale(1.0);
        b.blank.insert(key(1));
        b.ready.insert(key(2), None);
        b.use_scale(1.0);
        assert!(b.blank.contains(&key(1)) && b.ready.contains_key(&key(2)), "kept at the same scale");
        b.use_scale(4.0);
        assert!(b.blank.is_empty() && b.ready.is_empty(), "kept across scales");
        b.blank.insert(key(3));
        b.reset();
        assert!(b.blank.is_empty(), "kept across worlds");
    }
}
