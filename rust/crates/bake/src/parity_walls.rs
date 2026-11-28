//! The `bake.walls` parity stage: the Rust side of `wallsDump` in `parity/ts/bake.ts` (read it for what
//! the stage covers).

use crate::parity::{frame_cv, sheet_cv};
use crate::sheet::AssetSheet;
use crate::walls::{WallBaker, WallPiece, WallShapeData};
use canon::{Canon, CV};
use content::{is_void, tile};
use jsnum::{fround, to_i16};
use pcore::types::{DimKind, Dimension, World};
use shape::shape::{lift_of, patterns_for, tile_fits, tile_kinds, ve_at, WallPatterns, DEFAULT_WALLS, KIND};

/// the atlas scales the stage bakes wall pieces at
pub const WALL_SCALES: [f64; 2] = [1.0, 2.0];

/// What the renderer's layout holds for a dimension's shape: lit/compose.ts `layout(dim, ...computeVe(dim))`
/// with the default wall shape. (A harness copy of those two until the render crate ports them: computeVe
/// keeps its heights in a Float32Array, and layout takes VOID tiles to the lift of `voidElev` itself.)
fn layout_of(dim: &Dimension) -> (Vec<i16>, Vec<u8>, Vec<u8>, WallPatterns) {
    let n = (dim.w * dim.h) as usize;
    let ve: Vec<f64> = (0..n).map(|i| fround(ve_at(dim, i))).collect();
    let (mut min_e, mut max_e) = (999.0, -999.0);
    for i in 0..n {
        if is_void(dim.ground[i]) {
            continue;
        }
        if ve[i] < min_e {
            min_e = ve[i];
        }
        if ve[i] > max_e {
            max_e = ve[i];
        }
    }
    if min_e == 999.0 {
        min_e = 0.0;
    }
    let void_elev = min_e
        - match dim.kind {
            DimKind::Sky => 2.4,
            DimKind::Overworld => 0.7,
            _ => 0.9,
        };
    let lift_px: Vec<i16> = (0..n).map(|i| to_i16(if is_void(dim.ground[i]) { lift_of(void_elev) } else { lift_of(ve[i]) })).collect();
    let kind = tile_kinds(dim, &lift_px);
    let walls = patterns_for(dim.kind, &DEFAULT_WALLS);
    let fits = tile_fits(dim, &lift_px, &kind, walls);
    (lift_px, kind, fits, walls)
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
        let mut got = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let g = dim.ground[i];
                if is_void(g) || !sheet.frames.has(&format!("g:{g}")) {
                    continue;
                }
                if !(kind[i] & KIND::SLOPED != 0 && sheet.frames.has(&format!("f:{g}"))) {
                    continue;
                }
                let fg = tile(g).face_ground.unwrap_or(g);
                let fl = sheet.frames.get(&format!("f:{fg}")).or_else(|| sheet.frames.get(&format!("f:{g}"))).expect("a sloped tile's ground has a face");
                let face = fl[0];
                let r = match baker.wall_sprite(&mut sheet, w, h, &sh, x, y, face, &format!("{fg}:0")) {
                    WallPiece::Frame(f) => frame_cv(&f),
                    WallPiece::NoFace => CV::Str("none".into()),
                    WallPiece::Null => CV::Null,
                };
                got.push(CV::Arr(vec![CV::Num(i as f64), r]));
            }
        }
        let stats = CV::Obj(vec![("baked".into(), CV::Num(baker.stats.baked - before.baked)), ("full".into(), CV::Num(baker.stats.full - before.full))]);
        let layout = CV::Obj(vec![
            ("liftPx".into(), CV::Ta("i16", lift_px.len(), lift_px.iter().flat_map(|v| v.to_le_bytes()).collect())),
            ("kind".into(), CV::Ta("u8", kind.len(), kind.clone())),
            ("fits".into(), CV::Ta("u8", fits.len(), fits.clone())),
            ("walls".into(), walls.to_cv()),
        ]);
        emit(&dim.id, CV::Obj(vec![("layout".into(), layout), ("got".into(), CV::Arr(got)), ("wallStats".into(), stats), ("sheet".into(), sheet_cv(sheet))]));
    }
}
