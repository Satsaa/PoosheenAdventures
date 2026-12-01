//! The `bake.walls` parity stage, mirrored in `parity/ts/bake.ts`.
use bake::parity::frame_cv;
use bake::sheet::{AssetSheet, Frame};
use bake::wall_tiles::WALL_FRAME_COUNT;
use canon::CV;
use content::{tile, T};
use pcore::types::World;
use std::collections::BTreeSet;

pub const WALL_SCALES: [f64; 2] = [1.0, 2.0];

/// Sample the center of each design pixel so different resolutions cover the same artwork.
fn wall_frame(sheet: &AssetSheet, frame: &Frame) -> CV {
    let (w, h) = (frame.w as usize, frame.h as usize);
    let mut pixels = Vec::with_capacity(w * h * 12);
    for y in 0..h {
        for x in 0..w {
            let sx = frame.x as usize + ((x as f64 + 0.5) * frame.s) as usize;
            let sy = frame.y as usize + ((y as f64 + 0.5) * frame.s) as usize;
            let at = (sy * sheet.w + sx) * 4;
            for layer in [&sheet.albedo, &sheet.normal, &sheet.emissive] {
                pixels.extend_from_slice(&layer[at..at + 4]);
            }
        }
    }
    CV::Obj(vec![
        ("frame".into(), frame_cv(frame)),
        ("pixels".into(), CV::Ta("u8", pixels.len(), pixels)),
    ])
}

pub fn walls_dump(world: &World, sheet: &AssetSheet, emit: &mut dyn FnMut(&str, CV)) {
    for dim in &world.dims {
        let mut got = Vec::new();
        let mut used = BTreeSet::new();
        for (i, &g) in dim.ground.iter().enumerate() {
            let (x, y) = (i % dim.w, i / dim.w);
            let lower = |j| dim.elev[j] < dim.elev[i];
            let has_drop =
                x > 0 && lower(i - 1) || x + 1 < dim.w && lower(i + 1) || y > 0 && lower(i - dim.w) || y + 1 < dim.h && lower(i + dim.w);
            if g == T::VOID || !has_drop {
                continue;
            }
            let material = tile(g).face_ground.unwrap_or(g);
            got.push(CV::Arr(vec![CV::Num(i as f64), CV::Num(f64::from(material))]));
            used.insert(material);
        }
        let materials = used
            .into_iter()
            .map(|g| {
                let frames = &sheet.frames[&format!("wall:{g}")];
                assert_eq!(frames.len(), WALL_FRAME_COUNT, "incomplete wall:{g} tileset");
                CV::Arr(vec![
                    CV::Num(f64::from(g)),
                    CV::Arr(frames.iter().map(|f| wall_frame(sheet, f)).collect()),
                ])
            })
            .collect();
        emit(
            &dim.id,
            CV::Obj(vec![("got".into(), CV::Arr(got)), ("materials".into(), CV::Arr(materials))]),
        );
    }
}
