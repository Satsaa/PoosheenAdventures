mod ink;
mod subjects;
use bake::{
    sdf::render_model,
    sheet::{Sprite, HEIGHT_OFF, HEIGHT_SCALE, TILE_PX},
};
use model::{Model, MAT};
use std::{fs::File, io::BufWriter, time::Instant};

const SIZE: usize = 96;
fn save(name: &str, pixels: &[u8]) {
    let mut p = png::Encoder::new(
        BufWriter::new(File::create(format!("{name}.png")).unwrap()),
        SIZE as u32,
        SIZE as u32,
    );
    p.set_color(png::ColorType::Rgba);
    p.set_depth(png::BitDepth::Eight);
    p.write_header().unwrap().write_image_data(pixels).unwrap();
}

fn shade(s: &Sprite, i: usize) -> [f64; 3] {
    let [x, y, z] = std::array::from_fn(|k| s.nrm[4 * i + k] as f64 / 127.5 - 1.);
    let h = s.nrm[4 * i + 3] as f64 / HEIGHT_SCALE - HEIGHT_OFF;
    let gold = s.emi[4 * i + 3] == MAT::GLOSS as u8;
    let key = (-0.52 * x + 0.33 * y + 0.79 * z).max(0.);
    let rim = (0.8 * x - 0.52 * y + 0.3 * z).max(0.).powi(3);
    let glint = (-0.295 * x + 0.55 * y + 0.781 * z).max(0.).powi(18);
    // Sample neighboring depth along eight directions. Only nearer surfaces
    // cast a contact shadow. Flat slopes receive no edge shading.
    let mut ao = 0.;
    for (u, v) in [
        (0, 1),
        (1, 0),
        (0, -1),
        (-1, 0),
        (1, 1),
        (1, -1),
        (-1, -1),
        (-1, 1),
    ] {
        let r = (s.scale * 0.52) as isize;
        if let Some(&j) = s
            .nrm
            .get(((i as isize + r * (u + v * s.w as isize)) * 4 + 3) as usize)
        {
            let dh = (j as f64 - s.nrm[4 * i + 3] as f64) / HEIGHT_SCALE;
            ao += ((dh - 0.034) / 0.07).clamp(0., 1.) / 8.;
        }
    }
    std::array::from_fn(|c| {
        let base = s.alb[4 * i + c] as f64;
        let diffuse = [0.6, 0.55, 0.64][c] + key * [0.53, 0.53, 0.43][c];
        let spec = if gold {
            88. * glint + 28. * z.max(0.) + [16., 5., 0.][c]
        } else {
            8. * glint
        };
        (base * diffuse + spec + rim * [58., 45., 25.][c])
            * (1. - 0.65 * ao)
            * (0.86 + 0.14 * (h / 0.13).clamp(0., 1.))
    })
}

fn finish(s: &Sprite, hero: bool) -> Vec<u8> {
    let scale = s.scale * TILE_PX;
    let (width, vertical, x_center, bottom) = if hero {
        (68., 58., 0.5, 0.69)
    } else {
        (84., 62., 0.5, 0.755)
    };
    let mut image = vec![0; SIZE * SIZE * 4];
    let colors: Vec<_> = (0..s.w * s.h)
        .map(|i| {
            if s.alb[4 * i + 3] == 0 {
                [0.; 3]
            } else {
                shade(s, i)
            }
        })
        .collect();
    let index = |x: f64, y: f64| {
        let u = s.ox + (x_center + (x - 48.) / width) * scale;
        let v = s.oy + (bottom + (y - 81.) / vertical) * scale;
        if u < 0. || v < 0. || u >= s.w as f64 || v >= s.h as f64 {
            return None;
        }
        let k = u as usize + v as usize * s.w;
        (s.alb[k * 4 + 3] != 0).then_some(k)
    };
    let ring: Vec<_> = (0..12)
        .map(|a| {
            let t = a as f64 * std::f64::consts::TAU / 12.;
            (1.35 * t.cos(), 1.35 * t.sin())
        })
        .collect();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut sum = [0.; 3];
            let mut alpha = 0.;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f64 + (sx as f64 + 0.5) / 4.;
                    let py = y as f64 + (sy as f64 + 0.5) / 4.;
                    let (rgb, a) = if let Some(k) = index(px, py) {
                        (colors[k], 1.)
                    } else if ring.iter().any(|&(u, v)| index(px + u, py + v).is_some()) {
                        ([46., 29., 41.], 1.)
                    } else {
                        let dx = (px - if hero { 44. } else { 48. }) / if hero { 25. } else { 34. };
                        let dy = (py - 79.5) / 5.;
                        (
                            [31., 21., 46.],
                            (0.45 * (-dx.powi(4) - dy * dy).exp() - 0.01).max(0.),
                        )
                    };
                    for c in 0..3 {
                        sum[c] += a * rgb[c];
                    }
                    alpha += a;
                }
            }
            let k = 4 * (y * SIZE + x);
            if alpha > 0. {
                for c in 0..3 {
                    image[k + c] = (sum[c] / alpha).round() as u8;
                }
                image[k + 3] = (255. * alpha / 16.).round() as u8;
            }
        }
    }
    image
}
fn main() {
    let start = Instant::now();
    let models = [
        ("cat", subjects::cat()),
        ("chest", subjects::chest(false)),
        ("open", subjects::chest(true)),
    ];
    if std::env::args().any(|a| a == "--rim") {
        ink::rim::maps::palette();
        let mut body = ink::ChestBase::default();
        for (name, model) in models.into_iter().chain([("ready", subjects::ready())]) {
            ink::rim::bake(name, model, &mut body);
        }
        return;
    }
    let ink = std::env::args().any(|a| a == "--ink");
    let mut body = ink::ChestBase::default();
    for (name, m) in models {
        let t = Instant::now();
        if ink {
            ink::bake(name, m, &mut body);
            continue;
        }
        let s = render_model(&m, 1., if name == "cat" { 11. } else { 15. });
        let rendered = t.elapsed();
        let out = finish(&s, name == "cat");
        save(name, &out);
        println!(
            "{name}: bake {rendered:.2?}, with finishing and encoding {:.2?}",
            t.elapsed()
        );
    }
    println!("Total {:.2?}", start.elapsed());
}
