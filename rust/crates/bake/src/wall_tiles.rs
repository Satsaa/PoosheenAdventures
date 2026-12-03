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
fn face_relief(face: FaceKind, along: f64, down: f64, height: f64, seed: f64, cut: bool) -> f64 {
    use FaceKind::*;
    let (x, y) = (pmod(along, 16.), pmod(down, height));
    let broad = pnoise(x, y * 16. / height, 4., seed, 16.);
    let grain = pnoise(x, y, 1., seed + 7., 16.);
    // In the projected diagonal's 23-pixel span three masonry blocks keep the
    // ordinary brick scale. The terminal stones bond into the adjoining straight wall.
    let length = if cut { 24. } else { 16. };
    let run = x * length / 16.;
    let relief = match face {
        Brick => {
            // The south projection is twice as deep as a side. Bed joints turn at the
            // same elevation, while head joints and surface grit retain their map scale.
            let bed = y * 16. / height;
            let course = (bed / 4.).floor();
            let offset = run + (course % 2.) * 4.;
            let mortar = distance_to_joint(offset, 8.).min(distance_to_joint(bed, 4.));
            let block = model::hash_n((offset / 8.).floor() % (length / 8.), course, seed);
            0.13 + ((mortar - 0.1) / 0.85).clamp(0., 1.) * (0.32 + 0.21 * block) + 0.13 * broad
        }
        Stairs => 0.18 + 0.62 * ((3.5 - pmod(y, 4.)) / 1.8).clamp(0., 1.) + 0.07 * broad,
        Wood => {
            let ring = libm::sin(std::f64::consts::PI * (run + 0.8 * broad));
            0.27 + 0.32 * distance_to_joint(run, 8.).clamp(0., 1.) + 0.10 * ring
        }
        Cloud => 0.22 + 0.62 * broad + 0.08 * libm::cos(std::f64::consts::PI * (run / 4. + y / 8.)),
        Water | Sea | Lava | Ice => {
            let frequency = if face == Ice { 0.5 } else { 1. };
            let streak = 0.5 + 0.5 * libm::cos(std::f64::consts::PI * frequency * run + 5.2 * broad);
            0.15 + 0.42 * broad + 0.37 * streak * streak
        }
        Earth | Sandstone | Rock | Cave => unreachable!("natural cliff relief comes from the grid tiles"),
    };
    relief + 0.12 * (grain - 0.5)
}

/// The canonical south-east cut joins (0,16) to (16,0). Its crown is displaced
/// (-16,-depth). Mask bit 0 continues into a south face, bit 1 into an east face.
pub const WALL_FRAME_COUNT: usize = 28;
pub(crate) const TALL_CORNERS: std::ops::Range<usize> = 24..WALL_FRAME_COUNT;
pub(crate) const WALL_PACKED_VARIANTS: [usize; 12] = [6, 7, 8, 9, 10, 11, 14, 15, 18, 19, 22, 23];

fn wall_variant(v: usize) -> (usize, usize, bool) {
    if v < 12 {
        (v % 6, 0, v >= 6)
    } else {
        let join = v - 12;
        (if join % 2 == 0 { 1 } else { 5 }, 1 + join / 4, join & 2 != 0)
    }
}

/// A single-storey cap is the first panel of the corresponding multi-storey tile.
pub(crate) fn wall_frames(packed: &[crate::Frame]) -> Vec<crate::Frame> {
    let mut frames: Vec<_> = (0..TALL_CORNERS.start)
        .map(|v| {
            let index = if v < 12 { v % 6 } else { 6 + (v - 12) / 4 * 2 + v % 2 };
            let mut frame = packed[index];
            if !wall_variant(v).2 {
                frame.h /= 2.;
            }
            frame
        })
        .collect();
    frames.extend_from_slice(&packed[WALL_PACKED_VARIANTS.len()..]);
    frames
}

pub fn has_cliff_strata(ground: u8) -> bool {
    let source = tile(ground).face_ground.unwrap_or(ground);
    matches!(tile(source).face, FaceKind::Earth | FaceKind::Rock | FaceKind::Sandstone | FaceKind::Cave)
}

pub fn uses_grid_tiles(ground: u8) -> bool {
    let source = tile(ground).face_ground.unwrap_or(ground);
    has_cliff_strata(ground) || tile(source).face == FaceKind::Brick
}

fn material_height(face: FaceKind, along: f64, depth: f64, panel: f64, seed: f64, body: bool, cut: bool) -> f64 {
    if matches!(face, FaceKind::Earth | FaceKind::Rock | FaceKind::Sandstone | FaceKind::Cave) {
        return strata::straight(along, depth, panel, body);
    }
    // Continuous brick courses span storeys. The ground contact provides the coping and foot.
    let edge = if body || face == FaceKind::Brick {
        0.
    } else {
        0.22 * (1. - depth / 1.3).clamp(0., 1.) - 0.30 * (1. - (panel - depth) / 1.8).clamp(0., 1.)
    };
    (face_relief(face, along, depth + if body { panel / 2. } else { 0. }, panel, seed, cut) + edge).clamp(0., 1.)
}

/// A square or rectangular turn contains the two cardinal wall fields. The corner
/// stone wraps the miter, where both faces share one height and one course of mortar.
fn panel_height(face: FaceKind, x: f64, y: f64, width: f64, height: f64, shape: usize, seed: f64, body: bool) -> f64 {
    let across = x * height / width;
    let side = (shape == 2 && y > across) || (shape == 3 && across > y);
    let (u, v, depth) = if side { (16. - y, x, width) } else { (x, y, height) };
    let regular = material_height(face, u, v, depth, seed, body, false);
    if face != FaceKind::Brick || !matches!(shape, 2 | 3) {
        return regular;
    }
    let fraction = v / depth;
    let tangent_span = if side { height } else { width };
    let seam = fraction * tangent_span;
    let along = if side { seam - y } else { x - seam };
    // End the quoin before the adjoining straight tile. Near the crown or foot
    // the whole wedge can be narrower than the usual three-pixel return.
    let reach = (if shape == 3 { seam } else { tangent_span - seam }).min(3.);
    if along.abs() >= reach {
        return regular;
    }
    let mix = 1. - along.abs() / reach;
    let weight = mix * mix * (3. - 2. * mix);
    let quoin = material_height(face, 2. + along, fraction * 16., 16., seed, body, false);
    regular + (quoin - regular) * weight
}

struct CutTile {
    depth: f64,
    ends: usize,
}

impl CutTile {
    /// Evaluate the top-down footprint directly in design pixels. Adjacent runs translate
    /// by (16,-16). The terminal tile also owns the triangular part of its cardinal arm.
    fn surface(&self, x: f64, y: f64, seed: f64, face: FaceKind, body: bool, margin: f64) -> (f64, bool) {
        let d = self.depth;
        let f = (16. - x - y) / (16. + d);
        let t = x / 16. + f;
        let left = self.ends & 1 != 0;
        let right = self.ends & 2 != 0;
        // The middle panel starts half a storey up the slope. Keep its cardinal
        // arms registered to the map-space grain of the neighboring straight wall.
        let south_along = x - if body { 8. } else { 0. };
        let east_along = -y + if body { d / 2. } else { 0. };
        let (height, level) = if left && t <= 0. {
            let level = (16. - y) / d;
            (material_height(face, south_along, (1. - level) * d, d, seed, body, false), level)
        } else if right && t >= 1. {
            let level = (16. - x) / 16.;
            (material_height(face, east_along, (1. - level) * 16., 16., seed, body, false), level)
        } else if matches!(face, FaceKind::Earth | FaceKind::Rock | FaceKind::Sandstone | FaceKind::Cave) {
            (strata::cut(x, y, d, self.ends, body), f)
        } else {
            let depth = (1. - f) * d;
            let run = material_height(face, t * 16., depth, d, seed, body, true);
            // Continue both material fields into the miter. Their normals, seams and
            // strata turn together, with the original field on either side of the join.
            let (arm, distance) = if left && t < 0.5 {
                (material_height(face, south_along, depth, d, seed, body, false), 2. * t)
            } else if right && t > 0.5 {
                (material_height(face, east_along, (1. - f) * 16., 16., seed, body, false), 2. * (1. - t))
            } else {
                (run, 1.)
            };
            let mix = distance.clamp(0., 1.);
            let mix = mix * mix * (3. - 2. * mix);
            (arm + (run - arm) * mix, f)
        };
        let inside =
            level >= -margin / 16. && level <= 1. + margin / 16. && (left || t >= -margin / 16.) && (right || t <= 1. + margin / 16.);
        (height, inside)
    }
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
    let corner = TALL_CORNERS.contains(&variant);
    let (shape, ends, joined) = if corner { (2 + variant % 2, 0, false) } else { wall_variant(variant) };
    let panel = if shape >= 4 || (corner && variant < 26) { 32 } else { 16 };
    let diagonal = matches!(shape, 1 | 5);
    let width = if diagonal || (corner && variant >= 26) { 32 } else { 16 };
    let w = width * scale;
    let panel_h = if diagonal { panel + 16 } else { panel } * scale;
    let h = panel_h * if joined { 2 } else { 1 };
    let (s, ph, seed) = (scale as f64, panel as f64, f64::from(g) * 73. + 5.);
    let cut = CutTile { depth: ph, ends };
    let mut relief = vec![0.; w * h];
    let mut coverage = vec![false; w * h];
    for ty in 0..h {
        for tx in 0..w {
            let (x, y) = ((tx as f64 + 0.5) / s, ((ty % panel_h) as f64 + 0.5) / s);
            let body = ty >= panel_h;
            let (z, inside) = if diagonal {
                cut.surface(x - 16., y - ph, seed, face, body, 0.75 / s)
            } else {
                (panel_height(face, x, y, width as f64, ph, shape, seed, body), true)
            };
            relief[ty * w + tx] = z;
            coverage[ty * w + tx] = inside;
        }
    }
    let mut sprite = Sprite::new(w, h, 0., 0.);
    sprite.scale = s;
    for ty in 0..h {
        let start = if ty >= panel_h { panel_h } else { 0 };
        let corner = matches!(shape, 2 | 3);
        let sample = |x: i32, y: i32| {
            let outside = !(0..w as i32).contains(&x) || !(0..panel_h as i32).contains(&y);
            if face == Brick && !diagonal && outside {
                // Continue the neighboring brick surface across the atlas edge so its
                // normal and relief stencil agrees with the next tile at every scale.
                return panel_height(face, (f64::from(x) + 0.5) / s, (f64::from(y) + 0.5) / s, width as f64, ph, shape, seed, start > 0);
            }
            if diagonal && outside {
                return cut
                    .surface((f64::from(x) + 0.5) / s - 16., (f64::from(y) + 0.5) / s - ph, seed, face, start > 0, 0.)
                    .0;
            }
            let column = if diagonal || corner {
                x.clamp(0, w as i32 - 1)
            } else {
                x.rem_euclid(w as i32)
            };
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
            if !coverage[i] {
                continue;
            }
            let z = relief[i];
            let (nx, ny) = ((sample(x - 1, y) - sample(x + 1, y)) * s, (sample(x, y - 1) - sample(x, y + 1)) * s);
            let value = ((z - 0.12) * 1.4).clamp(0., 1.) * (ramp.len() - 1) as f64;
            let lo = value.floor() as usize;
            let (a, b) = (ramp[lo], ramp[(lo + 1).min(ramp.len() - 1)]);
            let color = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (value - lo as f64));
            sprite.set(tx, ty, color, nx, ny, 1., z * 0.08, (face == Lava && z > 0.53).then_some(color), material);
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
            for variant in 0..WALL_FRAME_COUNT {
                for scale in [2, 4, 8] {
                    let wall = wall_tile(g, variant, scale);
                    let corner = TALL_CORNERS.contains(&variant);
                    let (shape, _, joined) = if corner { (2 + variant % 2, 0, false) } else { wall_variant(variant) };
                    let diagonal = matches!(shape, 1 | 5);
                    let w = if diagonal || (corner && variant >= 26) { 32 } else { 16 };
                    let panel = if shape >= 4 || (corner && variant < 26) { 32 } else { 16 };
                    let h = (panel + if diagonal { 16 } else { 0 }) * if joined { 2 } else { 1 };
                    assert_eq!((wall.w, wall.h), (w * scale, h * scale));
                    let mut variation = [0; 3];
                    for y in 0..h {
                        for x in 0..w {
                            let a = (y * wall.w + x) * scale;
                            let b = a + (scale - 1) * (wall.w + 1);
                            if wall.alb[4 * a + 3] == 0 || wall.alb[4 * b + 3] == 0 {
                                continue;
                            }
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
    #[test]
    fn masonry_turns_share_bed_joints_and_a_corner_stone_at_each_elevation() {
        let seed = f64::from(T::WALL) * 73. + 5.;
        for (w, h) in [(16., 16.), (16., 32.), (32., 16.)] {
            for shape in [2, 3] {
                let miter = |fraction: f64, dx: f64| {
                    panel_height(FaceKind::Brick, fraction * w + dx, fraction * h, w, h, shape, seed, false)
                };
                for i in 1..128 {
                    let f = (f64::from(i) + 0.25) / 128.;
                    assert!((miter(f, -1e-8) - miter(f, 1e-8)).abs() < 1e-5);
                }
                for course in 0..4 {
                    let mid = (f64::from(course) + 0.5) / 4.;
                    let seam = f64::from(course) / 4.;
                    assert!(miter(mid, 0.) > miter(seam, 0.) + 0.18);
                }
            }
        }
    }

    #[test]
    fn masonry_corner_arms_and_repeated_storeys_preserve_grain_and_normals() {
        for scale in [1, 2, 4, 8] {
            let short = wall_tile(T::WALL, 6, scale);
            let tall = wall_tile(T::WALL, 10, scale);
            for panel in [&short, &tall] {
                let h = panel.h / 2;
                for y in 0..h {
                    let cap = ((y + h / 2) % h) * panel.w * 4;
                    let body = (h + y) * panel.w * 4;
                    for pixels in [&panel.alb, &panel.nrm] {
                        assert_eq!(&pixels[cap..cap + 4 * panel.w], &pixels[body..body + 4 * panel.w]);
                    }
                }
            }
            for variant in [2, 3, 24, 25, 26, 27] {
                let corner = wall_tile(T::WALL, variant, scale);
                let mut coverage = [0; 2];
                for y in 0..corner.h {
                    for x in 0..corner.w {
                        let (u, v) = ((x as f64 + 0.5) / corner.w as f64, (y as f64 + 0.5) / corner.h as f64);
                        if (u - v).abs() < 0.38 {
                            continue;
                        } // outside the return and its normal stencil
                        let side = (variant % 2 == 0) == (v > u);
                        let (along, down, depth) =
                            if side { (16 * scale - 1 - y % (16 * scale), x, corner.w) } else { (x % (16 * scale), y, corner.h) };
                        let straight = if depth == 32 * scale { &tall } else { &short };
                        let i = (y * corner.w + x) * 4;
                        let j = (down * straight.w + along) * 4;
                        assert_eq!(&corner.alb[i..i + 4], &straight.alb[j..j + 4]);
                        let normal = &straight.nrm[j..j + 3];
                        let expected =
                            if side { [normal[1], 255 - normal[0], normal[2]] } else { [normal[0], normal[1], normal[2]] };
                        assert!(corner.nrm[i..i + 3].iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1));
                        coverage[usize::from(side)] += 1;
                    }
                }
                assert!(coverage.iter().all(|n| *n > 20 * scale * scale));
            }
        }
    }

    #[test]
    fn preprojected_terminal_tiles_bond_to_straight_and_diagonal_neighbors() {
        let scale = 4;
        for g in [T::SAND, T::STONE, T::WALL] {
            for (through, left, right, depth) in [(7, 14, 18, 16), (11, 15, 19, 32)] {
                let run = wall_tile(g, through, scale);
                let l = wall_tile(g, left, scale);
                let r = wall_tile(g, right, scale);
                let both = wall_tile(g, right + 4, scale);
                let south = wall_tile(g, if depth == 32 { 10 } else { 6 }, scale);
                let east = wall_tile(g, 6, scale);
                let mut count = [0; 4];
                for y in 0..run.h {
                    let body = usize::from(y >= run.h / 2);
                    let panel_y = y % (run.h / 2);
                    for x in 0..run.w {
                        let map_x = (x as f64 + 0.5) / scale as f64 - 16.;
                        let map_y = (panel_y as f64 + 0.5) / scale as f64 - depth as f64;
                        let fraction = (16. - map_x - map_y) / (16. + depth as f64);
                        let t = map_x / 16. + fraction;
                        let i = (y * run.w + x) * 4;
                        if t < -0.07 && map_y > 17. - depth as f64 && map_y < 15. {
                            let sx = (x + body * 8 * scale) % south.w;
                            let sy = body * south.h / 2 + panel_y - 16 * scale;
                            let j = 4 * (sy * south.w + sx);
                            assert_eq!(&l.alb[i..i + 4], &south.alb[j..j + 4]);
                            assert_eq!(&both.alb[i..i + 4], &south.alb[j..j + 4]);
                            assert_eq!(r.alb[i + 3], 0);
                            count[0] += 1;
                        } else if t > 1.07 && map_x > 1. && map_x < 15. {
                            let sx = (east.w - 1 - panel_y % east.w + body * depth / 2 * scale) % east.w;
                            let sy = body * east.h / 2 + x - 16 * scale;
                            let j = 4 * (sy * east.w + sx);
                            assert_eq!(&r.alb[i..i + 4], &east.alb[j..j + 4]);
                            assert_eq!(&both.alb[i..i + 4], &east.alb[j..j + 4]);
                            assert_eq!(l.alb[i + 3], 0);
                            count[1] += 1;
                        }
                        if !(0.05..0.95).contains(&fraction) || !(0.02..0.98).contains(&t) {
                            continue;
                        }
                        if t < 0.5 {
                            assert_eq!(&r.alb[i..i + 4], &run.alb[i..i + 4]);
                            assert_eq!(&both.alb[i..i + 4], &l.alb[i..i + 4]);
                            count[2] += usize::from(l.alb[i..i + 3] != run.alb[i..i + 3]);
                        } else {
                            assert_eq!(&l.alb[i..i + 4], &run.alb[i..i + 4]);
                            assert_eq!(&both.alb[i..i + 4], &r.alb[i..i + 4]);
                            count[3] += usize::from(r.alb[i..i + 3] != run.alb[i..i + 3]);
                        }
                    }
                }
                assert!(count.into_iter().all(|n| n > 100), "g={g} depth={depth} samples={count:?}");
            }
        }
    }

    #[test]
    fn exposed_caps_and_joined_frames_share_the_same_atlas_pixels() {
        let frames: Vec<_> = WALL_PACKED_VARIANTS
            .into_iter()
            .chain(TALL_CORNERS)
            .enumerate()
            .map(|(i, v)| {
                let sprite = wall_tile(T::STONE, v, 1);
                crate::sheet::frame_of(&sprite, i as f64 * 32., 0.)
            })
            .collect();
        let atlas = wall_frames(&frames);
        assert_eq!(atlas.len(), WALL_FRAME_COUNT);
        for (i, frame) in atlas.iter().enumerate() {
            let sprite = wall_tile(T::STONE, i, 1);
            assert_eq!((frame.w as usize, frame.h as usize), (sprite.w, sprite.h));
            if !TALL_CORNERS.contains(&i) && !wall_variant(i).2 {
                let stacked = &atlas[i + if i < 6 { 6 } else { 2 }];
                assert_eq!((frame.x, frame.y, frame.h * 2.), (stacked.x, stacked.y, stacked.h));
            }
        }
    }
}

mod strata;

#[cfg(test)]
mod south_turn;
