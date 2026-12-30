//! Reusable palette layers for two independently configurable views of a pose.
//! A file contains a palette, then a base frame, texture candidates and sparse
//! stamps per drawing. The browser resolves texture history before marking eyes.
use super::{Baker, Canvas, Dir8, Palette, Path, Sky};
use art::{PreviewLayers, Texel, preview::lit};
use std::collections::HashMap;

fn word(out: &mut Vec<u8>, n: usize) {
    out.extend(u16::try_from(n).expect("layer limit").to_le_bytes())
}
fn index(out: &mut Vec<u8>, n: usize) {
    out.extend(u32::try_from(n).unwrap().to_le_bytes())
}

pub(super) fn write(model: &content::Model, clip: &str, px: u16, palette: &Palette, path: &Path) {
    let baker = Baker::reference(model, px).paced(2.).grain_density(32);
    let at = Dir8::SE;
    let room = baker.room(clip, at);
    let track = &model.clips[clip];
    let n = art::drawings(track, 2.);
    let eye = model
        .marks
        .iter()
        .find(|m| m.look.is_some() || m.glint.is_some());
    let head = eye.map_or("head", |e| e.on.as_ref().unwrap_or(&e.bone).as_str());
    let zoom = (32. / px as f32).log2();
    let mut filters = vec![None];
    let mut lookup = Vec::new();
    for nearest in [true, false] {
        for half in -2..=4 {
            let lod = (zoom + half as f32 / 2.).clamp(0., 3.);
            let lod = Some(if nearest { lod.round() } else { lod });
            let i = filters.iter().position(|f| *f == lod).unwrap_or_else(|| {
                filters.push(lod);
                filters.len() - 1
            });
            lookup.push(i as u8);
        }
    }
    let eyes = [0., 0.5, 1., 2.]
        .into_iter()
        .flat_map(|grid| (0..=45).map(move |d| (d as f32, grid)))
        .collect();
    let mut layers = PreviewLayers {
        filters,
        eyes,
        ..Default::default()
    };
    let mut colors = Vec::new();
    let mut ids = HashMap::new();
    let mut color = |rgb: [f32; 3]| {
        let c = rgb.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        *ids.entry(c).or_insert_with(|| {
            colors.push(c);
            colors.len() - 1
        })
    };
    let mut surfaces = HashMap::new();
    let mut bytes = Vec::new();
    let shade = |t: &Texel| lit(t, [0.; 3], palette, &Sky::DAY, &[]);
    baker.preview_layers(clip, at, &mut layers, |f, base, layers| {
        let p = baker.spot(clip, f, at, head).unwrap().0;
        for v in [p.x + room.pivot.x, p.y + room.pivot.y] {
            bytes.extend((v as i16).to_le_bytes());
        }
        let mut frame = Canvas::new(room.w as usize, room.h as usize, [0.14, 0.135, 0.22]);
        frame.put(base, room.pivot.x, room.pivot.y, palette, &Sky::DAY, &[]);
        for rgb in frame.pixels {
            word(&mut bytes, color(rgb));
        }
        index(&mut bytes, layers.texture.len());
        for pixel in &layers.texture {
            index(&mut bytes, pixel.index);
            let key = (pixel.piece, pixel.skin, pixel.plain.ramp);
            let next = surfaces.len() + 1;
            word(&mut bytes, *surfaces.entry(key).or_insert(next));
            word(&mut bytes, color(shade(&pixel.plain)));
            assert_eq!(base.texels[pixel.index], pixel.samples[0][0]);
            for row in &pixel.samples {
                for tap in row {
                    word(&mut bytes, color(shade(tap)));
                }
            }
        }
        for ink in &layers.ink {
            word(&mut bytes, ink.len());
            for &(i, t) in ink {
                index(&mut bytes, i);
                word(&mut bytes, color(shade(&t)));
            }
        }
    });
    let mut file = b"LAB1".to_vec();
    for v in [
        room.w,
        room.h,
        n,
        (1000. * track.seconds / f32::from(n)).round() as u16,
    ] {
        file.extend(v.to_le_bytes());
    }
    file.push(layers.filters.len() as u8);
    file.extend(lookup);
    word(&mut file, colors.len());
    for c in colors {
        file.extend(c);
    }
    file.append(&mut bytes);
    std::fs::write(path, file).unwrap();
    println!("{} {}x{} x{n}", path.display(), room.w, room.h);
}
