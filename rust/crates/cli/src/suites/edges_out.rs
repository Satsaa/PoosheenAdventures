//! Does each boundary's treatment really draw it? The map's terrain is composed as the renderer
//! composes it (`build_static` on the game's sheet), and each boundary is looked for in it: the
//! pieces its treatment names are in the sheet and not blank, and an instance of them is drawn on
//! the tile (or on the neighbours in the relation, for what is drawn over the void or the sky).

use super::edges::treatment;
use bake::{AssetSheet, Frame};
use content::{art_draws, Piece, Relation, Rule, Treatment};
use render::terrain_art::Drawn as ArtDrawn;
use pcore::types::Dimension;
use render::compose::{auto, build_static, Layout, FLOATS};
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

pub fn check_drawn(dim: &Dimension, lay: &Layout, sheet: &AssetSheet, bs: &[Boundary], art: &ArtMask) -> Vec<Drawn> {
    let st = build_static(dim, lay, sheet, 1.0, None, None);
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
                Treatment::Pieces { piece } if !seen(piece, b.mask) => true,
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
