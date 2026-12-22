// Inputs for relighting the same native texels, before any direct light or rim.
use super::{ramp, write, ChestBase, Paint, Pixel};
use crate::subjects::SWATCHES;
use std::fs;
use Paint::*;

const MAX_HEIGHT: f64 = 1.25;

fn gloss(p: Paint) -> (u8, u8) {
    // Peak response and half-vector exponent. Paint and fur stay matte.
    match p {
        Gold | Luster => (255, 48),
        Wood => (85, 20),
        Shade => (32, 18),
        _ => (0, 0),
    }
}

fn unorm(value: f64) -> u8 {
    (value.clamp(0., 1.) * 255.).round() as u8
}

fn encode(p: Pixel) -> [[u8; 4]; 3] {
    if p.paint == Air {
        return [[0; 4]; 3];
    }
    let [x, y, z] = p.normal.map(|n| unorm(n * 0.5 + 0.5));
    let h = unorm(p.height / MAX_HEIGHT);
    let (spec, power) = gloss(p.paint);
    [
        [x, y, z, 255],
        [h, h, h, 255],
        [p.paint as u8, spec, power, 255],
    ]
}

pub(super) fn export(name: &str, pitch: usize, grid: &[Pixel], body: &mut ChestBase) {
    let dir = format!("../rim/maps/{pitch}");
    fs::create_dir_all(&dir).unwrap();
    let w = pitch * 3 / 2;
    let mut maps = [const { Vec::new() }; 3];
    for &p in grid {
        for (map, rgba) in maps.iter_mut().zip(encode(p)) {
            map.extend_from_slice(&rgba);
        }
    }
    for (suffix, bytes) in ["normal", "height", "surface"].into_iter().zip(&mut maps) {
        body.apply(name, ("maps", pitch, suffix), bytes);
        write(&format!("{dir}/{name}-{suffix}.png"), w, bytes);
    }
}

pub fn palette() {
    fs::create_dir_all("../rim/maps").unwrap();
    let colors = SWATCHES
        .iter()
        .map(|&paint| {
            let stops = ramp(paint);
            format!(r#"{{"name":"{paint:?}","ramp":{stops:?}}}"#)
        })
        .collect::<Vec<_>>()
        .join(",\n");
    fs::write(
        "../rim/maps/palette.json",
        format!(r#"{{"maxHeight":{MAX_HEIGHT},"paints":[{colors}]}}"#),
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channels_encode_geometry_without_lighting() {
        let p = Pixel {
            normal: [-1., 0., 0.],
            height: 0.5,
            paint: Gold,
            ..Default::default()
        };
        let [n, h, s] = encode(p);
        assert_eq!(n, [0, 128, 128, 255]);
        assert_eq!(h, [102, 102, 102, 255]);
        assert_eq!(s, [Gold as u8, 255, 48, 255]);
        assert_eq!(encode(Pixel { shade: 3, ..p }), [n, h, s]);
        assert_eq!(encode(Pixel::default()), [[0; 4]; 3]);
    }
    #[test]
    fn highlights_are_material_specific() {
        assert!(gloss(Gold).0 > gloss(Wood).0 && gloss(Wood).0 > 0);
        for p in [Fur, Stripe, Cloth, Ink, Void] {
            assert_eq!(gloss(p).0, 0);
        }
    }
}
