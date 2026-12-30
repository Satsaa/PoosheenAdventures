//! Minimum coverage for projected geometry. Walk the centre of each thin
//! feature in its posed coordinate system. Only an empty cell can gain a
//! sample, and that sample still goes through cuts, clipping and depth tests.

use super::{Hull, Layer, NOTHING, Sight, follow};
use crate::pose::Camera;
use crate::solid::{Placed, Solid};
use crate::vec::{add, mul, sub};
use content::model::{Shape, V3};

pub(super) fn connect(
    layer: &mut Layer,
    solid: &Solid,
    camera: Camera,
    above: Option<f32>,
    exact: u64,
) {
    let away = camera.away();
    for (n, m) in solid.pieces.iter().enumerate() {
        let p = &m.placed;
        let analytic = exact & (1 << n) != 0;
        // The hull is needed only if a pixel was actually missed.
        let mut hull = None;
        let mut sample = |pos: V3| {
            let world = p.world(pos);
            let [x, y] = camera
                .flat(world)
                .map(|v| (v * camera.px - 0.00002).floor() as i32);
            let Some(i) = layer.frame.index(x, y) else {
                return;
            };
            if layer.away[i] != NOTHING {
                return;
            }
            let hull = hull.get_or_insert_with(|| Hull::new(m, 0., away, camera, analytic));
            let Some((near, far)) = hull.crossed(pos) else {
                return;
            };
            let depth = world[1] / away[1];
            let hit = if analytic {
                near
            } else {
                // A bounding box may contain empty space, e.g. a slanted
                // break in a crystal or a hole drilled through the shaft.
                let ray = Sight {
                    near,
                    far,
                    among: 1 << n,
                };
                follow(solid, &ray, world, away, camera.px)
            };
            if hit < NOTHING && above.is_none_or(|a| world[2] + away[2] * hit >= a) {
                layer.away[i] = depth + hit;
                layer.sights[i].meets(n, depth + hit, depth + far);
            }
        };
        walk(p, camera, &mut sample);
    }
}

fn walk(p: &Placed, camera: Camera, sample: &mut impl FnMut(V3)) {
    let project = |v| camera.flat(p.way_to_world(v)).map(|d| d * camera.px);
    let speed = |v| {
        let [x, y] = project(v);
        x.abs().max(y.abs())
    };
    // A straight run gets one pixel per row or column. Sampling at
    // pixel centres keeps diagonals thin and independent of travel order.
    let line = |a, b, emit: &mut dyn FnMut(V3)| {
        let [from, to] = [a, b].map(|v| camera.flat(p.world(v)).map(|d| d * camera.px));
        let major = usize::from((to[1] - from[1]).abs() > (to[0] - from[0]).abs());
        let delta = to[major] - from[major];
        let first = from[major].min(to[major]);
        let last = from[major].max(to[major]);
        let lo = (first - 0.5).ceil() as i32;
        let hi = (last - 0.5).ceil() as i32;
        if hi <= lo {
            emit(mul(add(a, b), 0.5));
            return;
        }
        for i in lo..hi {
            let t = ((i as f32 + 0.5 - first) / delta.abs()).clamp(0., 1.);
            let t = if delta < 0. { 1. - t } else { t };
            emit(add(a, mul(sub(b, a), t)));
        }
    };
    // No step on a curved path spans more than one pixel in either
    // direction. Evaluate on the curve itself, never a chord across it.
    let curve = |bound: f32, at: &dyn Fn(f32) -> V3, emit: &mut dyn FnMut(V3)| {
        let steps = bound.ceil().max(1.) as usize;
        for i in 0..steps {
            emit(at((i as f32 + 0.5) / steps as f32));
        }
    };
    let thin = |radius: f32| radius * p.scale * camera.px <= 0.71;
    // A broad blade ending in a point is not a hairline. Measure the
    // shaft perpendicular to its projected length, so it can still be
    // protected when seen edge-on. A half diagonal reaches any pixel.
    let slender = |rx: f32, ry: f32| {
        let [dx, dy] = project([0., 0., 1.]);
        let [xx, xy] = project([rx, 0., 0.]);
        let [yx, yy] = project([0., ry, 0.]);
        let width = (dx * xy - dy * xx).hypot(dx * yy - dy * yx);
        width <= 0.71 * dx.hypot(dy)
    };
    let origin = [0.; 3];
    match p.shape {
        Shape::Crystal {
            height,
            tip,
            at,
            cut,
            foot,
            wide,
            ..
        } if height > foot.max(wide) => {
            if !slender(wide, wide) {
                return;
            }
            let left = 1. - cut;
            let shoulder = [0., 0., height * at.min(left)];
            let along = ((left - at) / (1. - at).max(1e-6)).max(0.);
            let tip = [tip[0] * along, tip[1] * along, height * left];
            if tip[0] == 0. && tip[1] == 0. {
                line(origin, tip, sample);
            } else {
                if shoulder != origin {
                    line(origin, shoulder, sample);
                }
                line(shoulder, tip, sample);
            }
        }
        Shape::Limb { to, from_r, to_r } if thin(from_r.min(to_r)) => line(origin, to, sample),
        Shape::Bough {
            to,
            bow,
            sway,
            from_r,
            to_r,
        } if thin(from_r.min(to_r)) => {
            if let Some(bend) = &p.bend {
                let bound = speed(to) + 4. * speed(bow) + 10.393 * speed(sway);
                curve(bound, &|t| bend.at(t), sample);
            }
        }
        Shape::Blade {
            length,
            bend,
            half,
            thick,
        } if slender(half, thick) => {
            let tip = [0., bend, length];
            if bend == 0. {
                line(origin, tip, sample);
            } else {
                let bound = speed([0., 0., length]).max(speed([0., 2. * bend, length]));
                curve(bound, &|t| [0., bend * t * t, length * t], sample);
            }
        }
        Shape::Cone { height, base, tip } if thin(base.min(tip)) => {
            line(origin, [0., 0., height], sample)
        }
        Shape::Ring { r, tube } if thin(tube) => {
            let x = project([r, 0., 0.]);
            let y = project([0., r, 0.]);
            let bound = std::f32::consts::TAU * x[0].hypot(y[0]).max(x[1].hypot(y[1]));
            curve(
                bound,
                &|t| {
                    let (s, c) = libm::sincosf(t * std::f32::consts::TAU);
                    [r * c, r * s, 0.]
                },
                sample,
            );
        }
        Shape::Web { a, b, thick, .. } if thin(thick) => {
            line(origin, a, sample);
            line(origin, b, sample);
        }
        Shape::Ball(r) if thin(r) => sample(origin),
        Shape::Egg(_) | Shape::Box(..) | Shape::Crystal { .. } | Shape::Drum { .. }
            if thin(crate::shape::thinnest(&p.shape)) =>
        {
            let (lo, hi) = crate::shape::around(&p.shape);
            let middle = mul(add(lo, hi), 0.5);
            let mut best = 0.;
            let mut axis = origin;
            let (mut xx, mut xy, mut yy) = (0., 0., 0.);
            for k in 0..3 {
                let mut v = origin;
                v[k] = (hi[k] - lo[k]) * 0.5;
                let [x, y] = project(v);
                xx += x * x;
                xy += x * y;
                yy += y * y;
                if x * x + y * y > best {
                    axis = v;
                    best = x * x + y * y;
                }
            }
            // Flat shapes have zero depth even when their faces cover many
            // pixels. Use the smaller squared radius of the projected
            // ellipsoid (the minor eigenvalue of the two screen axes).
            let minor_sq = 0.5 * (xx + yy - (xx - yy).hypot(2. * xy));
            if minor_sq <= 0.71 * 0.71 {
                line(sub(middle, axis), add(middle, axis), sample);
            }
        }
        _ => {}
    }
}
