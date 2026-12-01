//! Native composer inputs for parity/ts/wall-texture-check.mjs.
use bake::{index::bake_atlas, sheet::AssetSheet};
use canon::serde_json::{json, Value};
use content::T;
use gen::tile_util::{lay_flight, new_dim};
use pcore::types::{DimKind, Dimension};
use render::{
    compose::{build_static, layout},
    terrain::compute_ve,
};
use std::{fs, path::Path};

fn blank(name: &str, kind: DimKind, w: usize, h: usize, ground: u8) -> Dimension {
    let mut dim = new_dim(name, name, kind, w, h, w, h, None);
    dim.ground.fill(ground);
    dim.solid.fill(0);
    dim.cut = Some(canon::U8a::new(w * h));
    dim
}

fn block(dim: &mut Dimension, x: usize, y: usize, ground: u8, elev: i8) {
    let i = y * dim.w + x;
    dim.ground[i] = ground;
    dim.solid[i] = 1;
    dim.elev[i] = elev;
}

fn cliffs() -> Dimension {
    let mut d = blank("cliffs", DimKind::Overworld, 32, 19, T::GRASS);
    for y in 2..16 {
        for x in 2..16 {
            if x < 10 || y < 9 {
                block(&mut d, x, y, T::STONE, 2);
            }
        }
        // A separate plateau with all four diagonals.
        for x in 19..30 {
            block(&mut d, x, y, T::STONE, 1);
            if [19, 29].contains(&x) && [2, 15].contains(&y) {
                d.cut.as_mut().unwrap()[y * d.w + x] = 1;
            }
        }
    }
    let foot = 15 * d.w + 6;
    let flight = lay_flight(&mut d, foot, (0, -1), 2.0, 2.0);
    assert_eq!(flight.len(), 4);
    d
}

fn dungeon() -> Dimension {
    let mut d = blank("dungeon", DimKind::Interior, 13, 11, T::FLOOR);
    for y in 2..9 {
        for x in 2..11 {
            block(&mut d, x, y, T::WALL, 1);
        }
    }
    let foot = 8 * d.w + 6;
    assert_eq!(lay_flight(&mut d, foot, (0, -1), 1.0, 1.0).len(), 1);
    d
}

// The reference comes from the game's terrain model, independent of the triangles and UVs.
fn reference_faces(d: &Dimension, lay: &render::compose::Layout) -> Vec<u8> {
    use shape::shape::{field_of, lows_of, over_info};
    let field = field_of(d);
    let fits = lay.fits.as_ref().unwrap();
    let mut reference = vec![0; d.w * d.h * 32 * 32 * 3];
    for y in 0..d.h {
        for x in 0..d.w {
            let i = y * d.w + x;
            let top = f64::from(lay.lift_px[i]);
            let lows = lows_of(&field, x as i32, y as i32);
            if lows.is_empty() {
                continue;
            }
            for py in 0..32 {
                for px in 0..32 {
                    let info = over_info(
                        top,
                        &lows,
                        (px as f64 + 0.5) / 2.0,
                        (py as f64 + 0.5) / 2.0,
                        f64::from(fits[2 * i]) / 255.0,
                        f64::from(fits[2 * i + 1]) / 255.0,
                    );
                    // Exclude the subpixel transitions at the toe and crown.
                    if info.h - info.low_l < 0.6 || top - info.h < 0.6 {
                        continue;
                    }
                    let j = ((y * 32 + py) * d.w * 32 + x * 32 + px) * 3;
                    reference[j] = info.dir;
                    reference[j + 1] = ((info.h / 16.0 + 1.0) * 40.0).round() as u8;
                    // over_info stores a diagonal run as 0.354*(rx+ry). The physical
                    // distance normal to that edge is (rx+ry)/sqrt(2).
                    let run = if info.dir >= 5 {
                        info.run / (0.354 * 2f64.sqrt())
                    } else {
                        info.run
                    };
                    reference[j + 2] = 1 + ((top - info.low_l).atan2(run) / std::f64::consts::FRAC_PI_2 * 30.).round() as u8;
                }
            }
        }
    }
    reference
}

fn capture(dir: &Path, sheet: &AssetSheet, d: Dimension) -> Value {
    let ve = compute_ve(&d);
    let lay = layout(&d, &ve.ve, ve.void_elev);
    let mut lift = vec![0u8; d.w * d.h * 4];
    for (i, dst) in lift.chunks_exact_mut(4).enumerate() {
        dst.copy_from_slice(&[lay.lift_px[i].clamp(0, 255) as u8, lay.kind.as_ref().unwrap()[i], 255, 255]);
    }
    fs::write(dir.join(format!("{}.lift", d.id)), lift).unwrap();
    let facets = build_static(&d, &lay, sheet, 23.0, None, None);
    fs::write(dir.join(format!("{}.reference", d.id)), reference_faces(&d, &lay)).unwrap();
    let bytes: Vec<_> = facets.inst.f[..facets.inst.n * 16].iter().flat_map(|f| f.to_le_bytes()).collect();
    fs::write(dir.join(format!("{}.instances", d.id)), bytes).unwrap();
    json!({"id": d.id, "w": d.w, "h": d.h, "top": lay.top})
}

fn main() {
    let out = std::env::args_os().nth(1).expect("fixture output directory");
    let dir = Path::new(&out);
    let sheet = bake_atlas(2.0);
    let scenes = [capture(dir, &sheet, cliffs()), capture(dir, &sheet, dungeon())];
    let mut frames = Vec::new();
    for (key, list) in &sheet.frames {
        if key.starts_with("wall:") || key.starts_with("wb:") || key.starts_with("wc:") {
            for (variant, f) in list.iter().enumerate() {
                frames.push(json!({"key":key, "variant":variant, "x":f.x, "y":f.y, "w":f.w*f.s, "h":f.h*f.s}));
            }
        }
    }
    for (name, data) in [
        ("albedo", &sheet.albedo),
        ("normal", &sheet.normal),
        ("emissive", &sheet.emissive),
        ("top", &sheet.top),
    ] {
        fs::write(dir.join(name), data).unwrap();
    }
    let manifest = json!({
        "scenes": scenes, "w": sheet.w, "h": sheet.h, "scale": 2, "frames": frames,
        "stairs": format!("wall:{}", T::STAIRS), "stone": format!("wall:{}", T::STONE), "brick": format!("wall:{}", T::WALL),
    });
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}
