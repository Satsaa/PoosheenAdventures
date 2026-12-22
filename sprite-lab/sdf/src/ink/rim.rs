// Dramatic lighting pass. Work directly from the material and geometry buffers.
// Each ramp moves from cold occlusion through local color into the key light.
use super::{dot, material_buffer, sample, write, ChestBase, Model, Paint, Pixel};
use std::fs;
use Paint::*;
pub mod maps;

fn ramp(p: Paint) -> [u32; 5] {
    match p {
        Fur => [0x302049, 0x524279, 0x7765a8, 0xbfb1d3, 0xffecd4],
        Stripe => [0x201536, 0x392655, 0x554376, 0x67679a, 0x939ed2],
        Cream => [0x482448, 0x773f67, 0xc17b87, 0xffbd9b, 0xfff1c8],
        Gold | Luster => [0x662044, 0xb83132, 0xf58a2e, 0xffc442, 0xffffac],
        Wood => [0x260d31, 0x5b123e, 0xb71834, 0xf9442b, 0xff9451],
        Cloth => [0x4a1041, 0x971440, 0xda163a, 0xff4326, 0xff9556],
        Trim | Rose => [0x7d1b50, 0xc5224a, 0xff4355, 0xff7c4c, 0xffce73],
        Velvet => [0x150f2b, 0x2d0e35, 0x571642, 0x91204c, 0xc33b54],
        Shade | Groove => [0x140e29, 0x2b1237, 0x591e3d, 0x8c2939, 0xc54d32],
        Glint => [0xffffab; 5],
        Ink | Void => [0x100c27; 5],
        Air => [0; 5],
    }
}

// Walk back toward the source through the actual signed surfaces. A cheek,
// sleeve or raised lid can block light even outside the camera's view.
fn blocked(model: &Model, pos: [f64; 3], n: [f64; 3], dir: [f64; 3]) -> bool {
    let mut t = 0.024;
    for _ in 0..32 {
        let [x, y, z] = std::array::from_fn(|k| pos[k] + 0.012 * n[k] + dir[k] * t);
        let d = (model.sdf)(x, y, z);
        if d < 0.001 {
            return true;
        }
        t += d.max(0.006);
        if t > 1.5 {
            break;
        }
    }
    false
}

#[derive(Default, Clone, Copy)]
struct Light {
    band: usize,
    rim: Option<u32>,
    contact: bool,
    shadow: bool,
}

fn lighting(model: &Model, g: &[Pixel], i: usize, pitch: usize, hero: bool, side: f64) -> Light {
    let key_dir = [-0.74 * side, 0.11, 0.663];
    let back = [0.87 * side, -0.46, 0.18];
    let p = g[i];
    let w = pitch * 3 / 2;
    let x = ((i % w) as f64 + if hero { 0. } else { 0.5 }) / pitch as f64 - 0.25;
    let pos = [
        x,
        ((i / w) as f64 + 0.5) / pitch as f64 - 0.625 + p.height,
        p.height,
    ];
    let n = p.normal;
    let key = dot(n, key_dir);
    let shadow = key > 0. && blocked(model, pos, n, key_dir);
    let mut exposed = [0.; 2];
    let mut contact = false;
    for (j, u, v) in [
        (i + 1, 1., 0.),
        (i - 1, -1., 0.),
        (i + w, 0., 1.),
        (i - w, 0., -1.),
    ] {
        let q = g[j];
        // An occluding lip can carry a rim. The recessed surface gets a
        // contact shadow only when the two tangent planes actually separate.
        let dh = (q.height - p.height) * pitch as f64;
        let delta = [u, v + dh, dh];
        let split = dot(n, delta).abs().min(dot(q.normal, delta).abs()) > 0.83;
        if q.paint == Air || split && dh < 0. {
            exposed[0] += u;
            exposed[1] += v;
        } else if split && dh > 0. {
            contact = true;
        }
    }
    exposed[0] *= side;
    let level = if shadow {
        key * 0.14 - 0.14
    } else if p.paint == Wood {
        key * 1.5 - 0.22
    } else if matches!(p.paint, Gold | Luster) {
        key + 0.21 * n[1]
    } else {
        key + 0.17 * n[1]
    };
    let band: usize = if level > 0.78 {
        4
    } else if level > 0.45 {
        3
    } else if level > 0.14 {
        2
    } else if level > -0.2 {
        1
    } else {
        0
    };
    let band = if contact && band < 4 {
        band.saturating_sub(1)
    } else {
        band
    };
    let metal = matches!(p.paint, Gold | Luster);
    let textile = matches!(p.paint, Cloth | Trim);
    let hard = matches!(p.paint, Ink | Glint | Void | Velvet | Groove);
    let rim = if hard {
        None
    } else if exposed[0] - 0.45 * exposed[1] > 0.54
        && dot(n, back) > -0.32
        && !blocked(model, pos, n, back)
    {
        Some(if metal {
            0xffefa0
        } else if p.paint == Wood {
            0xff6339
        } else if textile {
            0xff9451
        } else {
            0x57ffef
        })
    } else if -exposed[0] - exposed[1] > 0.9 && level > 0.41 {
        Some(if metal {
            0xffffca
        } else if textile {
            0xffae57
        } else if p.paint == Wood {
            0xff9f58
        } else {
            0xfff3cf
        })
    } else if metal && dot(n, [-0.43 * side, 0.51, 0.746]) > 0.946 && !shadow {
        Some(0xffffcc)
    } else if p.paint == Wood && n[2] > 0.885 && n[2] < 0.98 && n[1] > 0. && !shadow {
        Some(0xff8653)
    } else if exposed[0] > 0. && band <= 1 && matches!(p.paint, Fur | Stripe | Cream) {
        Some(0x586cc2)
    } else {
        None
    };
    Light {
        band,
        rim,
        contact,
        shadow,
    }
}

fn put(out: &mut [u8], i: usize, c: u32) {
    out[i * 4..i * 4 + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
}

pub fn bake(name: &str, mut model: Model, body: &mut ChestBase) {
    let hero = name == "cat";
    let s = material_buffer(&mut model);
    for pitch in [16, 32] {
        let w = pitch * 3 / 2;
        let g: Vec<_> = (0..w * w)
            .map(|i| sample(&s, i % w, i / w, pitch, hero))
            .collect();
        maps::export(name, pitch, &g, body);
        for (dir, side) in [("left", 1.), ("right", -1.)] {
            let mut final_image = vec![0; 4 * w * w];
            let mut flat = final_image.clone();
            let mut light_map = flat.clone();
            let mut rims = flat.clone();
            for (i, p) in g.iter().enumerate() {
                if p.paint == Air {
                    continue;
                }
                assert!(
                    i % w > 0 && i % w < w - 1 && i >= w && i < w * (w - 1),
                    "{name} touches frame {i} on {w}"
                );
                let l = lighting(&model, &g, i, pitch, hero, side);
                let colors = ramp(p.paint);
                put(&mut final_image, i, l.rim.unwrap_or(colors[l.band]));
                put(&mut flat, i, colors[2]);
                put(
                    &mut light_map,
                    i,
                    if l.shadow {
                        0x8a3766
                    } else if l.contact {
                        0x484883
                    } else {
                        [0x18152c, 0x443952, 0x8a7488, 0xcdacb4, 0xffefcf][l.band]
                    },
                );
                if let Some(c) = l.rim {
                    put(&mut rims, i, c);
                }
            }
            let output = format!("../rim/{dir}/{pitch}");
            fs::create_dir_all(&output).unwrap();
            for (suffix, mut bytes) in [
                ("", final_image),
                ("-flat", flat),
                ("-light", light_map),
                ("-rim", rims),
            ] {
                body.apply(name, (dir, pitch, suffix), &mut bytes);
                write(&format!("{output}/{name}{suffix}.png"), w, &bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subjects;

    #[test]
    fn raised_lid_changes_light_visibility() {
        let start = [0.5, 0.55, 0.15];
        let up = [0., 0., 1.];
        assert!(blocked(&subjects::chest(false), start, up, up));
        assert!(!blocked(&subjects::chest(true), start, up, up));
    }

    #[test]
    fn reversing_light_moves_the_rim_without_changing_the_face() {
        let mut cat = subjects::cat();
        let s = material_buffer(&mut cat);
        for pitch in [16, 32] {
            let w = pitch * 3 / 2;
            let grid: Vec<_> = (0..w * w)
                .map(|i| sample(&s, i % w, i / w, pitch, true))
                .collect();
            let mut delta = 0;
            let mut markings = 0;
            for (i, p) in grid.iter().enumerate() {
                if p.paint == Air {
                    continue;
                }
                let a = lighting(&cat, &grid, i, pitch, true, 1.);
                let b = lighting(&cat, &grid, i, pitch, true, -1.);
                if a.rim != b.rim {
                    delta += 1;
                }
                if p.paint == Ink {
                    assert!(a.rim.is_none() && b.rim.is_none());
                    markings += 1;
                }
            }
            assert!(delta > 0 && markings > 0);
        }
    }
}
