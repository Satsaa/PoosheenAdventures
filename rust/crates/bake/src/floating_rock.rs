//! Connected floating rock silhouette and exposed underside, sampled in design space at the requested resolution.
use crate::{
    ground::{ground_ramp, pnoise},
    sdf::rgb,
    Sprite,
};
use content::T;
use model::MAT;

fn outline(mask: u32, x: f64, y: f64, inset: f64) -> f64 {
    let edge =
        |dist: f64, along: f64, seed: f64| dist - inset - 1.6 * pnoise(along, 0., 4., seed, 16.);
    let n = if mask & 1 != 0 {
        32.
    } else {
        edge(y - 0.8, x, 9.)
    };
    let e = if mask & 2 != 0 {
        32.
    } else {
        edge(15.1 - x, y, 17.)
    };
    let s = if mask & 4 != 0 {
        32.
    } else {
        edge(12.1 - y, x, 23.)
    };
    let w = if mask & 8 != 0 {
        32.
    } else {
        edge(x - 1., y, 31.)
    };
    let (a, b) = (e.min(w), n.min(s));
    a.min(b)
        .min((a + b - 1.6) * std::f64::consts::FRAC_1_SQRT_2)
}

pub fn floating_rock(mask: u32, scale: usize, top_mask: bool) -> Sprite {
    let size = 16 * scale;
    let mut sprite = Sprite::new(size, size, 0., 0.);
    sprite.scale = scale as f64;
    let ramp: Vec<_> = ground_ramp(T::FLOATSTONE).iter().map(|c| rgb(c)).collect();
    for ty in 0..size {
        for tx in 0..size {
            let x = (tx as f64 + 0.5) / scale as f64;
            let y = (ty as f64 + 0.5) / scale as f64;
            let top = outline(mask, x, y, 0.);
            if top >= 0. {
                if top_mask {
                    sprite.alb[4 * (ty * size + tx) + 3] = 255;
                }
                continue;
            }
            if top_mask {
                continue;
            }
            let drop = 2.8 + 1.6 * pnoise(x, 0., 4., 42., 16.);
            let bottom = outline(mask, x, y - drop, 1.1);
            if bottom < 0. {
                continue;
            }
            let depth = -top / (bottom - top);
            let facet = pnoise(x + depth * 2., y, 2., 55., 16.);
            let grit = pnoise(x, y, 0.5, 73., 16.);
            let ledge = if top > -0.55 { 0.9 } else { 0. };
            let value = (1.65 + facet + grit * 0.25 - depth * 1.95 + ledge).clamp(0., 2.99);
            let k = value.floor() as usize;
            let t = value - k as f64;
            let color = std::array::from_fn(|i| ramp[k][i] + (ramp[k + 1][i] - ramp[k][i]) * t);
            sprite.set(
                tx,
                ty,
                color,
                (facet - 0.5) * 0.9,
                0.55 + depth * 0.55,
                0.8,
                -0.72 * depth,
                None,
                MAT::DIFFUSE,
            );
            sprite.top[2 * (ty * size + tx) + 1] = (255. * value / 3.).round() as u8;
        }
    }
    sprite
}
