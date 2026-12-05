//! Does each boundary's treatment really draw it? The map's terrain is composed as the renderer
//! composes it (`build_static` on the game's sheet), and each boundary is looked for in it: the
//! pieces its treatment names are in the sheet and not blank, and an instance of them is drawn on
//! the tile (or on the neighbours in the relation, for what is drawn over the void or the sky).

use super::edges::treatment;
use bake::{AssetSheet, Frame};
use content::{art_draws, Piece, Relation, Rule, Treatment};
use render::terrain_art::Drawn as ArtDrawn;
use pcore::types::Dimension;
use render::compose::{auto, build_static, Layout, StaticOut, FLOATS};
use render::edges::{piece_keys, seen};
use render::terrain_art::ArtMask;
use shape::boundary::{Boundary, N8};
use shape::shape::{KIND, MAX_REACH};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Yes,
    No,
}

/// a frame's place in the sheet, as a key
fn at(x: f64, y: f64) -> (i64, i64) {
    (x as i64, y as i64)
}

/// Are the keys in the sheet?
fn keys_ok(sheet: &AssetSheet, keys: &[String]) -> bool {
    keys.iter().all(|k| sheet.frames.get(k).is_some_and(|fs| !fs.is_empty()))
}

/// Has the frame at least one texel that is not blank?
fn not_blank(sheet: &AssetSheet, f: &Frame) -> bool {
    (f.y as usize..(f.y + f.h) as usize).any(|y| (f.x as usize..(f.x + f.w) as usize).any(|x| sheet.albedo[(y * sheet.w + x) * 4 + 3] != 0))
}

/// What was drawn on each tile: the sheet families of its instances' frames and masks, and flags.
struct Composed {
    /// per tile: (frame family, mask family, flags, mask x) of each instance it owns
    by_tile: Vec<Vec<(u32, u32, u32, f64)>>,
}

/// The map's terrain composed as the renderer composes it, on the game's sheet (scale 1: a texel a px).
pub fn compose(dim: &Dimension, lay: &Layout, sheet: &AssetSheet) -> StaticOut {
    build_static(dim, lay, sheet, 1.0, None, None)
}

/// Is tile `i` held to `content::WHOLE_TILE`? Every tile one can stand on: not a drop, not a wall,
/// not a tile the landform art draws, and not a sloped tile (whose faces are the wall tile model's).
pub fn whole(dim: &Dimension, lay: &Layout, art: &ArtMask, i: usize) -> bool {
    let g = dim.ground[i];
    !content::is_drop(g) && !content::tile(g).wall && art.at(i) == ArtDrawn::All && lay.kind.as_ref().is_some_and(|k| k[i] & KIND::SLOPED == 0)
}

/// `content::WHOLE_TILE`: how many px of the top of each tile `whole` holds to it its own instances
/// leave undrawn (0 for any other tile). A px is drawn where an instance the tile owns, of a top of
/// ground one can stand on (`g:<ground>` not a drop, or stairs; not a piece over it, and not a blend
/// of another ground or a contact mask, which lie over a top), has a texel there that is not blank,
/// kept as SPRITE_FS keeps it: through its mask if it has one, and outside the corner the shader
/// rounds off where a raised top has corner cut flags.
pub fn undrawn_px(dim: &Dimension, lay: &Layout, sheet: &AssetSheet, st: &StaticOut, art: &ArtMask) -> Vec<u32> {
    let n = dim.w * dim.h;
    let check: Vec<bool> = (0..n).map(|i| whole(dim, lay, art, i)).collect();
    let mut cover = vec![0u16; n * 16];
    let tops: std::collections::HashSet<(i64, i64)> = sheet
        .frames
        .iter()
        .filter(|(k, _)| k.starts_with("stairs:") || k.strip_prefix("g:").and_then(|g| g.parse::<u8>().ok()).is_some_and(|g| !content::is_drop(g)))
        .flat_map(|(_, fs)| fs.iter().map(|f| at(f.x, f.y)))
        .collect();
    let alpha = |x: f64, y: f64, min: u8| -> bool {
        let (x, y) = (x as usize, y as usize);
        x < sheet.w && y * sheet.w + x < sheet.albedo.len() / 4 && sheet.albedo[(y * sheet.w + x) * 4 + 3] >= min
    };
    let f = &st.inst.f;
    for k in 0..st.inst.n {
        let o = k * FLOATS;
        let v = |j: usize| f64::from(f[o + j]);
        let flags = v(11);
        let (mx, my) = (v(6), v(7));
        // (a face's triangle or a contact strip, a contact mask, a height blend: not a top)
        if flags < 0.0 || flags >= f64::from(auto::WALLFACE) && flags < 16908288.0 || mx <= -1.5 || mx >= 0.0 && v(14) < 0.0 {
            continue;
        }
        let (tx, ty) = (v(9), v(10));
        if tx < 0.0 || ty < 0.0 || tx >= dim.w as f64 || ty >= dim.h as f64 {
            continue;
        }
        let i = ty as usize * dim.w + tx as usize;
        if !check[i] {
            continue;
        }
        let (dx, dy, w, h, sx, sy) = (v(0), v(1), v(2), v(3), v(4), v(5));
        if !tops.contains(&at(sx, sy)) {
            continue;
        }
        let fl = flags as u32;
        // SPRITE_FS's outer corner cut: radius `my` (16 and over: a chamfer)
        let (chamfer, cr) = if my >= 15.5 { (true, my - 16.0) } else { (false, my) };
        let cut_off = |x: f64, y: f64| {
            (0..2).any(|c| {
                if fl & if c == 0 { auto::CUT_NW } else { auto::CUT_NE } == 0 || cr <= 0.0 || mx >= 0.0 {
                    return false;
                }
                let q = (if c == 0 { x } else { 16.0 - x }, y);
                if q.0 >= cr || q.1 >= cr {
                    return false;
                }
                // (outside the arc: further than `cr` from its centre)
                if chamfer { q.0 + q.1 < cr } else { (cr - q.0) * (cr - q.0) + (cr - q.1) * (cr - q.1) > cr * cr }
            })
        };
        let (px, py) = (tx * 16.0, lay.top + ty * 16.0);
        for yy in 0..16u8 {
            for xx in 0..16u8 {
                let (lx, ly) = (px + f64::from(xx) - dx, py + f64::from(yy) - dy);
                if lx < 0.0 || ly < 0.0 || lx >= w || ly >= h {
                    continue;
                }
                let kept = if mx >= 0.0 { alpha(mx + lx, my + ly, 128) } else { !cut_off(f64::from(xx) + 0.5, f64::from(yy) + 0.5) };
                if kept && alpha(sx + lx, sy + ly, 1) {
                    cover[i * 16 + usize::from(yy)] |= 1 << xx;
                }
            }
        }
    }
    (0..n).map(|i| if check[i] { cover[i * 16..][..16].iter().map(|r| 16 - r.count_ones()).sum() } else { 0 }).collect()
}

/// `content::FACE_BELOW`: for each drop tile with ground on its north side that ends over a drop in a
/// piece set (its entry's `edges.void`; not a tile the landform art draws), that ground and how many
/// px of the drop tile's top row, the edge the ground ends in, are left undrawn by the pieces of that
/// set the drop tile owns (a texel that is not cut out, through its mask if it has one, as SPRITE_FS
/// keeps it). None for any other tile.
pub fn unfaced_px(dim: &Dimension, lay: &Layout, sheet: &AssetSheet, st: &StaticOut, art: &ArtMask) -> Vec<Option<(u8, u32)>> {
    let n = dim.w * dim.h;
    let above: Vec<Option<(u8, Piece)>> = (0..n)
        .map(|i| {
            if i < dim.w || !content::is_drop(dim.ground[i]) || art.at(i - dim.w) != ArtDrawn::All {
                return None;
            }
            let g = dim.ground[i - dim.w];
            match content::tile(g).edges.void {
                Treatment::Pieces { piece } if !content::is_drop(g) => Some((g, piece)),
                _ => None,
            }
        })
        .collect();
    // the frames of each ground's piece set
    let mut frames: HashMap<(u8, Piece), Vec<Frame>> = HashMap::new();
    for &(g, piece) in above.iter().flatten() {
        frames.entry((g, piece)).or_insert_with(|| piece_keys(piece, g).iter().filter_map(|k| sheet.frames.get(k)).flatten().copied().collect());
    }
    let within = |fs: &[Frame], x: f64, y: f64| fs.iter().any(|f| x >= f.x && y >= f.y && x < f.x + f.w && y < f.y + f.h);
    let alpha = |x: f64, y: f64| -> bool {
        let (x, y) = (x as usize, y as usize);
        x < sheet.w && y * sheet.w + x < sheet.albedo.len() / 4 && sheet.albedo[(y * sheet.w + x) * 4 + 3] >= 128
    };
    let mut cover = vec![0u16; n];
    let f = &st.inst.f;
    for k in 0..st.inst.n {
        let o = k * FLOATS;
        let v = |j: usize| f64::from(f[o + j]);
        let (tx, ty, flags) = (v(9), v(10), v(11));
        if flags != 0.0 || tx < 0.0 || ty < 0.0 || tx >= dim.w as f64 || ty >= dim.h as f64 {
            continue;
        }
        let i = ty as usize * dim.w + tx as usize;
        let Some(key) = above[i] else { continue };
        let (dx, dy, w, h, sx, sy, mx, my) = (v(0), v(1), v(2), v(3), v(4), v(5), v(6), v(7));
        let fs = &frames[&key];
        if !(within(fs, sx, sy) || mx >= 0.0 && within(fs, mx, my)) {
            continue;
        }
        let ly = lay.top + ty * 16.0 - dy;
        if ly < 0.0 || ly >= h {
            continue;
        }
        for xx in 0..16u8 {
            let lx = tx * 16.0 + f64::from(xx) - dx;
            if lx >= 0.0 && lx < w && alpha(sx + lx, sy + ly) && (mx < 0.0 || alpha(mx + lx, my + ly)) {
                cover[i] |= 1 << xx;
            }
        }
    }
    (0..n).map(|i| above[i].map(|(g, _)| (g, 16 - cover[i].count_ones()))).collect()
}

pub fn check_drawn(dim: &Dimension, lay: &Layout, sheet: &AssetSheet, st: &StaticOut, bs: &[Boundary], art: &ArtMask) -> Vec<Drawn> {
    // every frame of the sheet by its place: the family it belongs to (the key before its first ':'
    // for most; whole keys for the families the table names)
    let mut families: Vec<String> = Vec::new();
    let mut fam_of: HashMap<(i64, i64), u32> = HashMap::new();
    let mut frame_at: HashMap<(i64, i64), Frame> = HashMap::new();
    for (k, fs) in &sheet.frames {
        let fam = k.clone();
        let id = families.iter().position(|f| *f == fam).unwrap_or_else(|| {
            families.push(fam);
            families.len() - 1
        }) as u32;
        for f in fs {
            fam_of.entry(at(f.x, f.y)).or_insert(id);
            frame_at.entry(at(f.x, f.y)).or_insert(*f);
        }
    }
    let n = dim.w * dim.h;
    let mut c = Composed { by_tile: vec![Vec::new(); n] };
    let f: Vec<f64> = st.inst.f[..st.inst.n * FLOATS].iter().map(|&v| f64::from(v)).collect();
    // the family of the sheet frame at a place, if the frame there is not blank (a blank frame draws
    // nothing, so it counts as no piece)
    let mut blank: HashMap<(i64, i64), bool> = HashMap::new();
    let mut family = |x: f64, y: f64| -> u32 {
        let p = at(x, y);
        let Some(fr) = frame_at.get(&p) else { return u32::MAX };
        if *blank.entry(p).or_insert_with(|| !not_blank(sheet, fr)) {
            return u32::MAX;
        }
        fam_of[&p]
    };
    for k in 0..st.inst.n {
        let o = k * FLOATS;
        let flags = f[o + 11];
        let (tx, ty) = (f[o + 9], f[o + 10]);
        let face = flags >= f64::from(auto::WALLFACE) && flags < 16908288.0;
        let (tx, ty) = if face { ((tx as i64) & 4095, (ty as i64) & 4095) } else { (tx as i64, ty as i64) };
        if tx < 0 || ty < 0 || tx >= dim.w as i64 || ty >= dim.h as i64 {
            continue;
        }
        let fam = if face { u32::MAX - 1 } else { family(f[o + 4], f[o + 5]) };
        let mask = family(f[o + 6], f[o + 7]);
        c.by_tile[ty as usize * dim.w + tx as usize].push((fam, mask, if flags < 0.0 { 0 } else { flags as u32 }, f[o + 6]));
    }
    let fam_id = |name: &str| families.iter().position(|f| f == name).map(|p| p as u32);
    // A step's face is one surface over the sloped tiles (the wall tile model), cut into triangles
    // each owned by one tile up to `MAX_REACH` tiles from the step: a step is faced where its upper
    // tile is sloped and a face triangle is owned within that reach.
    let kind = lay.kind.as_ref().expect("a layout has its kinds");
    let mut face_near = vec![false; n];
    let r = MAX_REACH as usize;
    for (j, owned) in c.by_tile.iter().enumerate() {
        if owned.iter().any(|&(fam, _, _, _)| fam == u32::MAX - 1) {
            let (x, y) = (j % dim.w, j / dim.w);
            for yy in y.saturating_sub(r)..(y + r + 1).min(dim.h) {
                for xx in x.saturating_sub(r)..(x + r + 1).min(dim.w) {
                    face_near[yy * dim.w + xx] = true;
                }
            }
        }
    }
    let mut keys_cache: HashMap<(Piece, u8), bool> = HashMap::new();
    let w = dim.w as i32;
    // the open drops of a boundary's mask
    let open = |b: &Boundary| -> u8 {
        let (x, y) = ((b.i % dim.w) as i32, (b.i / dim.w) as i32);
        N8.iter().enumerate().fold(0, |m, (k, (dx, dy))| {
            let (nx, ny) = (x + dx, y + dy);
            let on = nx >= 0 && ny >= 0 && nx < w && ny < dim.h as i32;
            if on && content::tile(dim.ground[(ny * w + nx) as usize]).open { m | 1 << k } else { m }
        })
    };
    let near = |b: &Boundary| -> Vec<usize> {
        let (x, y) = ((b.i % dim.w) as i32, (b.i / dim.w) as i32);
        let mut v = vec![b.i];
        for (k, (dx, dy)) in N8.iter().enumerate() {
            let (nx, ny) = (x + dx, y + dy);
            if b.mask & (1 << k) != 0 && nx >= 0 && ny >= 0 && nx < w && ny < dim.h as i32 {
                v.push((ny * w + nx) as usize);
            }
        }
        v
    };
    bs.iter()
        .map(|b| {
            let t = treatment(dim, b, art);
            let ok = match t {
                Treatment::Nothing { .. } | Treatment::Never { .. } => true,
                Treatment::Rule { rule: Rule::Landform | Rule::Surroundings | Rule::Sky | Rule::Mass } => true,
                Treatment::Rule { rule: Rule::Blend | Rule::Shore } => {
                    // a blend layer (a texel-wise mask on the material beneath) or a 45 degree cut half
                    let dg = (0..4).filter_map(|q| fam_id(&format!("dg:{q}"))).collect::<Vec<_>>();
                    near(b).iter().any(|&j| c.by_tile[j].iter().any(|&(fam, mask, _, mx)| mx <= -4.0 || dg.contains(&mask) || dg.contains(&fam)))
                        || !c.by_tile[b.i].is_empty() && b.relation == Relation::Blend
                }
                Treatment::Pieces { piece } if !seen(piece, b.ground, b.mask, open(b)) => true,
                Treatment::Pieces { piece } => {
                    let keys = piece_keys(piece, b.ground);
                    let in_sheet = *keys_cache.entry((piece, b.ground)).or_insert_with(|| keys_ok(sheet, &keys));
                    let ids: Vec<u32> = keys.iter().filter_map(|k| fam_id(k)).collect();
                    let drawn = near(b).iter().any(|&j| {
                        c.by_tile[j].iter().any(|&(fam, mask, flags, _)| {
                            ids.contains(&fam)
                                || ids.contains(&mask)
                                || piece == Piece::WallFace && (fam == u32::MAX - 1 || flags & auto::BASE != 0)
                        })
                    }) || piece == Piece::WallFace && kind[b.i] & KIND::SLOPED != 0 && face_near[b.i];
                    in_sheet && drawn
                }
            };
            // and the tile itself is drawn: a ground from the sheet, not blank (the landform art draws
            // its own tiles)
            let covered = art.at(b.i) != ArtDrawn::All && art_draws(dim.kind).is_some() || c.by_tile[b.i].iter().any(|&(fam, _, _, _)| fam != u32::MAX);
            if ok && covered {
                Drawn::Yes
            } else {
                Drawn::No
            }
        })
        .collect()
}
