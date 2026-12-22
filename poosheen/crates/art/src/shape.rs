//! Distances to the solid shapes, and the boxes they fit in.

use crate::vec::{dot, len, sub};
use content::model::{Shape, V3};

fn length2(a: f32, b: f32) -> f32 {
    (a * a + b * b).sqrt()
}

/// How far `p` is from the shape, negative inside. Never much more than the truth, so a ray can step by it.
pub fn distance(shape: &Shape, p: V3) -> f32 {
    match *shape {
        Shape::Ball(r) => len(p) - r,
        Shape::Egg(half) => {
            let q = [p[0] / half[0], p[1] / half[1], p[2] / half[2]];
            let k = len(q);
            if k < 1e-3 {
                return -half[0].min(half[1]).min(half[2]);
            }
            let g = len([q[0] / half[0], q[1] / half[1], q[2] / half[2]]);
            k * (k - 1.0) / g
        }
        Shape::Box(half, round) => {
            let round = round.min(half[0]).min(half[1]).min(half[2]);
            let q: V3 = std::array::from_fn(|i| p[i].abs() - half[i] + round);
            len(q.map(|v| v.max(0.0))) + q[0].max(q[1]).max(q[2]).min(0.0) - round
        }
        Shape::Limb { to, from_r, to_r } => limb(p, to, from_r, to_r),
        Shape::Drum { r, half, round } => {
            let round = round.min(r).min(half);
            let (a, b) = (length2(p[0], p[1]) - r + round, p[2].abs() - half + round);
            a.max(b).min(0.0) + length2(a.max(0.0), b.max(0.0)) - round
        }
        Shape::Cone { base, tip, height } => {
            let h = height * 0.5;
            let q = [length2(p[0], p[1]), p[2] - h];
            let k = [tip - base, 2.0 * h];
            let cap = [
                q[0] - q[0].min(if q[1] < 0.0 { base } else { tip }),
                q[1].abs() - h,
            ];
            let along = ((tip - q[0]) * k[0] + (h - q[1]) * k[1]) / (k[0] * k[0] + k[1] * k[1]);
            let along = along.clamp(0.0, 1.0);
            let side = [q[0] - tip + k[0] * along, q[1] - h + k[1] * along];
            let inside = side[0] < 0.0 && cap[1] < 0.0;
            let d = (cap[0] * cap[0] + cap[1] * cap[1])
                .min(side[0] * side[0] + side[1] * side[1])
                .sqrt();
            if inside { -d } else { d }
        }
        Shape::Ring { r, tube } => length2(length2(p[0], p[1]) - r, p[2]) - tube,
        Shape::Blade {
            half,
            length,
            thick,
            bend,
        } => {
            let s = (p[2] / length).clamp(0.0, 1.0);
            let wide = half * (1.0 - s * s);
            let across = p[1] - bend * s * s;
            let steep = 1.0 + (2.0 * bend.abs().max(half) / length);
            (p[0].abs() - wide)
                .max(across.abs() - thick)
                .max(-p[2])
                .max(p[2] - length)
                / steep
        }
    }
}

/// A cone with a ball at each end.
fn limb(p: V3, to: V3, r1: f32, r2: f32) -> f32 {
    let l2 = dot(to, to);
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    if a2 <= 1e-9 {
        return (len(p) - r1).min(len(sub(p, to)) - r2);
    }
    let il2 = 1.0 / l2;
    let y = dot(p, to);
    let z = y - l2;
    let q: V3 = std::array::from_fn(|i| p[i] * l2 - to[i] * y);
    let x2 = dot(q, q);
    let (y2, z2) = (y * y * l2, z * z * l2);
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        (x2 + z2).sqrt() * il2 - r2
    } else if y.signum() * a2 * y2 < k {
        (x2 + y2).sqrt() * il2 - r1
    } else {
        ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
    }
}

/// The corners of the box around it, in its own space.
pub fn around(shape: &Shape) -> (V3, V3) {
    let even = |h: V3| (h.map(|v| -v), h);
    match *shape {
        Shape::Ball(r) => even([r; 3]),
        Shape::Egg(h) | Shape::Box(h, _) => even(h),
        Shape::Limb { to, from_r, to_r } => (
            to.map(|v| (-from_r).min(v - to_r)),
            to.map(|v| from_r.max(v + to_r)),
        ),
        Shape::Drum { r, half, .. } => even([r, r, half]),
        Shape::Cone { base, tip, height } => {
            let r = base.max(tip);
            ([-r, -r, 0.0], [r, r, height])
        }
        Shape::Ring { r, tube } => even([r + tube, r + tube, tube]),
        Shape::Blade {
            half,
            length,
            thick,
            bend,
        } => (
            [-half, bend.min(0.0) - thick, 0.0],
            [half, bend.max(0.0) + thick, length],
        ),
    }
}

/// Half its thinnest measure: what decides whether it would slip between pixels.
pub fn thinnest(shape: &Shape) -> f32 {
    match *shape {
        Shape::Ball(r) => r,
        Shape::Egg(h) | Shape::Box(h, _) => h[0].min(h[1]).min(h[2]),
        Shape::Limb { from_r, to_r, .. } => from_r.min(to_r),
        Shape::Drum { r, half, .. } => r.min(half),
        Shape::Cone { base, tip, height } => base.max(tip).min(height * 0.5),
        Shape::Ring { tube, .. } => tube,
        Shape::Blade { half, thick, .. } => half.min(thick),
    }
}
