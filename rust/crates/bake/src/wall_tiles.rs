//! Material relief and atlas frames for the sloped terrain faces.
use crate::ground::{ground_ramp, pmod, pnoise};
use crate::sdf::rgb;
use crate::sheet::Sprite;
use content::{tile, FaceKind, T};
use model::MAT;

fn distance_to_joint(v: f64, period: f64) -> f64 {
    (pmod(v + period / 2., period) - period / 2.).abs()
}

/// Relief in wall coordinates. All features repeat across a panel's sides and through its connector.
fn face_relief(face: FaceKind, along: f64, down: f64, height: f64, seed: f64) -> f64 {
    use FaceKind::*;
    let (x, y) = (pmod(along, 16.), pmod(down, height));
    let broad = pnoise(x, y * 16. / height, 4., seed, 16.);
    let grain = pnoise(x, y, 1., seed + 7., 16.);
    let course = (y / 4.).floor();
    let relief = match face {
        Brick => {
            let offset = x + (course % 2.) * 4.;
            let mortar = distance_to_joint(offset, 8.).min(distance_to_joint(y, 4.));
            let block = model::hash_n((offset / 8.).floor() % 2., course, seed);
            0.13 + ((mortar - 0.1) / 0.85).clamp(0., 1.) * (0.32 + 0.21 * block) + 0.13 * broad
        }
        Stairs => 0.18 + 0.62 * ((3.5 - pmod(y, 4.)) / 1.8).clamp(0., 1.) + 0.07 * broad,
        Wood => {
            let ring = libm::sin(std::f64::consts::PI * (x + 0.8 * broad));
            0.27 + 0.32 * distance_to_joint(x, 8.).clamp(0., 1.) + 0.10 * ring
        }
        Cloud => 0.22 + 0.62 * broad + 0.08 * libm::cos(std::f64::consts::PI * (x / 4. + y / 8.)),
        Water | Sea | Lava | Ice => {
            let frequency = if face == Ice { 0.5 } else { 1. };
            let streak = 0.5 + 0.5 * libm::cos(std::f64::consts::PI * frequency * x + 5.2 * broad);
            0.15 + 0.42 * broad + 0.37 * streak * streak
        }
        Earth | Sandstone | Rock | Cave => {
            let tilt = if matches!(face, Rock | Cave) { 0.25 } else { 0. };
            let bed = pmod(y + x * tilt + 2.8 * broad, 4.);
            let ledge = (bed / 0.65).clamp(0., 1.) * ((4. - bed) / 1.75).clamp(0., 1.);
            let fissure = (1. - distance_to_joint(x + 2.5 * broad + course * 2., 8.) / 0.55).clamp(0., 1.);
            0.14 + 0.35 * ledge + 0.35 * broad - 0.20 * fissure * ledge
        }
    };
    relief + 0.12 * (grain - 0.5)
}

pub fn wall_tile(ground: u8, variant: usize, scale: usize) -> Sprite {
    use FaceKind::*;
    let g = tile(ground).face_ground.unwrap_or(ground);
    let face = tile(g).face;
    let ramp: Vec<_> = ground_ramp(if face == Earth { T::DIRT } else { g })
        .iter()
        .map(|c| rgb(c))
        .collect();
    let material = match face {
        Water => MAT::FALL,
        Sea => MAT::SEA,
        Lava => MAT::LAVA,
        Cloud => MAT::CLOUD,
        _ => MAT::DIFFUSE,
    };
    let shape = variant % 6;
    let panel = if shape >= 4 { 32 } else { 16 };
    let (w, panel_h) = (16 * scale, panel * scale);
    let h = panel_h * if variant >= 6 { 2 } else { 1 };
    let diagonal = matches!(shape, 1 | 5);
    let mut relief = vec![0.; w * h];
    let (s, ph) = (scale as f64, panel as f64);
    for ty in 0..h {
        for tx in 0..w {
            let (x, y) = ((tx as f64 + 0.5) / s, ((ty % panel_h) as f64 + 0.5) / s);
            let (along, down) = if diagonal {
                (8. + x - y, pmod(x + y - 0.5 / s, ph))
            } else if (shape == 2 && y > x) || (shape == 3 && x > y) {
                (16. - y, x)
            } else {
                (x, y)
            };
            let body = ty >= panel_h;
            let z = if body { down + ph / 2. } else { down };
            let edge = if body {
                0.
            } else {
                0.22 * (1. - down / 1.3).clamp(0., 1.) - 0.30 * (1. - (ph - down) / 1.8).clamp(0., 1.)
            };
            relief[ty * w + tx] = (face_relief(face, along, z, ph, f64::from(g) * 73. + 5.) + edge).clamp(0., 1.);
        }
    }
    let mut sprite = Sprite::new(w, h, 0., 0.);
    sprite.scale = s;
    for ty in 0..h {
        let start = if ty >= panel_h { panel_h } else { 0 };
        let corner = matches!(shape, 2 | 3);
        let sample = |x: i32, mut y: i32| {
            if diagonal && !(0..w as i32).contains(&x) {
                y += w as i32;
            }
            let column = if corner { x.clamp(0, w as i32 - 1) } else { x.rem_euclid(w as i32) };
            let row = if diagonal || (start > 0 && !corner) {
                y.rem_euclid(panel_h as i32)
            } else {
                y.clamp(0, panel_h as i32 - 1)
            };
            relief[(start + row as usize) * w + column as usize]
        };
        for tx in 0..w {
            let (x, y) = (tx as i32, (ty - start) as i32);
            let i = ty * w + tx;
            let z = relief[i];
            let (nx, ny) = ((sample(x - 1, y) - sample(x + 1, y)) * s, (sample(x, y - 1) - sample(x, y + 1)) * s);
            let value = ((z - 0.12) * 1.4).clamp(0., 1.) * (ramp.len() - 1) as f64;
            let lo = value.floor() as usize;
            let (a, b) = (ramp[lo], ramp[(lo + 1).min(ramp.len() - 1)]);
            let color = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (value - lo as f64));
            sprite.set(
                tx,
                ty,
                color,
                nx,
                ny,
                1.,
                z * 0.08,
                (face == Lava && z > 0.53).then_some(color),
                material,
            );
            let span = 2 * scale as i32;
            let mean = (sample(x - span, y) + sample(x + span, y) + sample(x, y - span) + sample(x, y + span)) * 0.25;
            sprite.top[2 * i + 1] = ((0.5 + (z - mean) * 2.).clamp(0., 1.) * 255.).round() as u8;
        }
    }
    sprite
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_face_gains_color_normal_and_relief_detail_at_finer_resolutions() {
        for g in [
            T::GRASS,
            T::SAND,
            T::STONE,
            T::SNOW,
            T::WALL,
            T::CAVEWALL,
            T::CLOUD,
            T::PLANK,
            T::STAIRS,
            T::WATER,
            T::DEEP,
            T::LAVA,
        ] {
            for variant in 0..12 {
                for scale in [2, 4, 8] {
                    let wall = wall_tile(g, variant, scale);
                    let panel = if variant % 6 >= 4 { 32 } else { 16 };
                    let h = panel * if variant >= 6 { 2 } else { 1 };
                    assert_eq!((wall.w, wall.h), (16 * scale, h * scale));
                    let mut variation = [0; 3];
                    for y in 0..h {
                        for x in 0..16 {
                            let a = (y * wall.w + x) * scale;
                            let b = a + (scale - 1) * (wall.w + 1);
                            variation[0] += usize::from(wall.alb[4 * a..4 * a + 3] != wall.alb[4 * b..4 * b + 3]);
                            variation[1] += usize::from(wall.nrm[4 * a..4 * a + 3] != wall.nrm[4 * b..4 * b + 3]);
                            variation[2] += usize::from(wall.top[2 * a + 1] != wall.top[2 * b + 1]);
                        }
                    }
                    assert!(
                        variation.iter().all(|&n| n > h * 4),
                        "ground={g} variant={variant} scale={scale} detail={variation:?}"
                    );
                }
            }
        }
        assert_eq!(wall_tile(T::PATH, 0, 1).alb, wall_tile(T::GRASS, 0, 1).alb);
    }
}
