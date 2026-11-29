//! The `bake.walls` parity stage: the Rust side of `wallsDump` in `parity/ts/bake.ts` (read it for what
//! the stage covers). (Here rather than in the bake crate: it takes the layout from the render crate.)

use bake::parity::{frame_cv, sheet_cv};
use bake::sheet::AssetSheet;
use bake::walls::{FaceKey, WallBaker, WallPiece, WallShapeData, WallTile};
use canon::{Canon, CV};
use content::{is_void, tile};
use pcore::types::{Dimension, World};
use render::compose::layout;
use render::terrain::{compute_ve, WallPatterns, KIND};

/// the atlas scales the stage bakes wall pieces at
pub const WALL_SCALES: [f64; 2] = [1.0, 2.0];

/// What the renderer's layout holds for a dimension's shape: lit/compose.ts `layout(dim, ...computeVe(dim))`
/// with the default wall shape.
fn layout_of(dim: &Dimension) -> (Vec<i16>, Vec<u8>, Vec<u8>, WallPatterns) {
    let ve = compute_ve(dim);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    (lay.lift_px.0, lay.kind.unwrap().0, lay.fits.unwrap().0, lay.walls.unwrap())
}

/// Per dimension of `world`: the wall pieces baked as lit/compose.ts buildStatic bakes them, on a copy of
/// `base` (the atlas at one scale). Calls `emit(dim id, value)`.
pub fn walls_dump(world: &World, base: &AssetSheet, baker: &mut WallBaker, emit: &mut dyn FnMut(&str, CV)) {
    for dim in &world.dims {
        let mut sheet = base.clone();
        let (lift_px, kind, fits, walls) = layout_of(dim);
        let before = baker.stats;
        let (w, h) = (dim.w as usize, dim.h as usize);
        let sh = WallShapeData { lift_px: &lift_px, kind: &kind, fits: &fits, walls };
        // the tiles that may have a piece, with their face texture
        let mut tiles: Vec<WallTile> = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let g = dim.ground[i];
                if is_void(g) || !sheet.frames.contains_key(&format!("g:{g}")) {
                    continue;
                }
                if !(kind[i] & KIND::SLOPED != 0 && sheet.frames.contains_key(&format!("f:{g}"))) {
                    continue;
                }
                let fg = tile(g).face_ground.unwrap_or(g);
                let fl = sheet.frames.get(&format!("f:{fg}")).or_else(|| sheet.frames.get(&format!("f:{g}"))).expect("a sloped tile's ground has a face");
                tiles.push((x, y, fl[0], FaceKey { ground: fg, variant: 0 }));
            }
        }
        baker.prebake(&sheet, w, h, &sh, &tiles);
        let mut got = Vec::new();
        for (x, y, face, face_key) in tiles {
            let r = match baker.wall_sprite(&mut sheet, w, h, &sh, x, y, face, face_key) {
                WallPiece::Frame(f) => frame_cv(&f),
                WallPiece::NoFace => CV::Str("none".into()),
                WallPiece::Null => CV::Null,
            };
            got.push(CV::Arr(vec![CV::Num((y * w + x) as f64), r]));
        }
        let stats = CV::Obj(vec![("baked".into(), CV::Num(f64::from(baker.stats.baked - before.baked))), ("full".into(), CV::Num(f64::from(baker.stats.full - before.full)))]);
        let layout = CV::Obj(vec![
            ("liftPx".into(), CV::Ta("i16", lift_px.len(), lift_px.iter().flat_map(|v| v.to_le_bytes()).collect())),
            ("kind".into(), CV::Ta("u8", kind.len(), kind.clone())),
            ("fits".into(), CV::Ta("u8", fits.len(), fits.clone())),
            ("walls".into(), walls.to_cv()),
        ]);
        emit(&dim.id, CV::Obj(vec![("layout".into(), layout), ("got".into(), CV::Arr(got)), ("wallStats".into(), stats), ("sheet".into(), sheet_cv(sheet))]));
    }
}
