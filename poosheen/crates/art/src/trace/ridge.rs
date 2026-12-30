//! A long bevel is one projected line. Sampling the faces independently
//! can put its highlight on alternating sides of the crease.
use crate::pose::Camera;
use crate::solid::Solid;
use crate::vec::{add, dot, mul, unit};
use content::model::{Shape, V3};

pub(crate) struct Ridge {
    pixels: Vec<u8>,
    normals: [V3; 3],
}

impl Ridge {
    pub fn of(solid: &Solid, camera: Camera, layer: &super::Layer) -> Option<Box<Self>> {
        let sight = camera.away();
        let m = solid.pieces.first()?;
        let p = &m.placed;
        if !m.cuts.is_empty() {
            return None;
        }
        // Each pair of visible box faces meets in one straight edge.
        // Project it once, with one normal for its entire run. Ignore
        // rounded, textured or cut surfaces and nearly edge-on faces.
        if let Shape::Box(half, 0.) = p.shape
            && solid.pieces.len() == 1
            && m.grain.is_none()
        {
            let view = p.way_in(sight);
            let corner: V3 = std::array::from_fn(|i| -view[i].signum() * half[i]);
            let axis = |i: usize| {
                let mut n = [0.; 3];
                n[i] = -view[i].signum();
                unit(p.way_out(n))
            };
            let mut out = None;
            let root = camera.flat(p.world(corner)).map(|d| d * camera.px);
            let sides: [_; 3] = std::array::from_fn(|i| {
                let mut far = corner;
                far[i] = -far[i];
                camera.flat(p.world(far)).map(|d| d * camera.px)
            });
            for k in 0..3 {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                let end = sides[k];
                let dx = end[0] - root[0];
                let dy = end[1] - root[1];
                let length = dx.hypot(dy);
                let breadth =
                    |s: usize| (dx * (sides[s][1] - root[1]) - dy * (sides[s][0] - root[0])).abs();
                if length < 1. || breadth(i).min(breadth(j)) < length {
                    continue;
                }
                let ridge = out.get_or_insert_with(|| Self::empty(layer));
                ridge.normals[k] = unit(add(axis(i), axis(j)));
                ridge.trace(layer, [root, end, end], k as u8);
            }
            return out;
        }
        let (points, normal) = match p.shape {
            // The common corner of the two visible faces of a four-sided
            // blade. Its projection follows the shoulder into the point.
            Shape::Crystal {
                sides: 4.,
                foot,
                wide,
                height,
                at,
                tip: [0., 0.],
                cut: 0.,
                uneven: 0.,
            } if solid.pieces.len() == 1 && foot == wide && height > wide && at > 0. && at < 1. => {
                let [x, y, z] = p.way_in(sight);
                if x.abs().min(y.abs()) < 1e-4 {
                    return None;
                }
                let (sx, sy) = (-x.signum(), -y.signum());
                let r = wide * std::f32::consts::FRAC_1_SQRT_2;
                let start = [sx * r, sy * r, 0.];
                let shoulder = [sx * r, sy * r, height * at];
                // A point leaning away can be hidden behind its shoulder.
                let end = if r * z < x.abs().min(y.abs()) * height * (1. - at) {
                    [0., 0., height]
                } else {
                    shoulder
                };
                let normal = add(unit(p.way_out([sx, 0., 0.])), unit(p.way_out([0., sy, 0.])));
                ([start, shoulder, end].map(|v| p.world(v)), unit(normal))
            }
            // Straight forged blades and spearheads are two mirrored leaves.
            // Intersect their outer planes rather than drawing down the axis
            // of the bone, which is behind the metal when viewed obliquely.
            Shape::Blade {
                length,
                thick,
                bend: 0.,
                ..
            } => {
                let [a, b] = &solid.pieces[..] else {
                    return None;
                };
                if a.part != b.part || !b.cuts.is_empty() || p.at != b.placed.at {
                    return None;
                }
                let u = p.way_out([0., 1., 0.]);
                let v = b.placed.way_out([0., 1., 0.]);
                if dot(u, sight) * dot(v, sight) <= 0. {
                    return None;
                }
                let normal = mul(unit(add(u, v)), -dot(u, sight).signum());
                let along = dot(u, normal).abs();
                if along < 1e-5 {
                    return None;
                }
                let offset = mul(normal, thick / along);
                let root = add(p.at, offset);
                let end = add(p.world([0., 0., length]), offset);
                ([root, end, end], normal)
            }
            _ => return None,
        };
        let points = points.map(|v| camera.flat(v).map(|d| d * camera.px));
        let mut ridge = Self::empty(layer);
        ridge.normals[0] = normal;
        ridge.trace(layer, points, 0);
        Some(ridge)
    }

    fn empty(layer: &super::Layer) -> Box<Self> {
        Box::new(Self {
            pixels: vec![u8::MAX; layer.away.len()],
            normals: [[0.; 3]; 3],
        })
    }

    fn trace(&mut self, layer: &super::Layer, points: [[f32; 2]; 3], edge: u8) {
        // Follow the same shoulder into the tip. If a centre falls outside
        // a clipped edge, choose the next nearest covered cell in this row.
        // Never paint a new silhouette pixel or resume beyond a gap.
        let mut last: Option<[i32; 2]> = None;
        'ridge: for (run, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
            let j = 1 - k;
            // The dominant axis can change at the shoulder. Continue
            // from the pixel actually occupied by the preceding run.
            let lo = last.map_or(a[k].floor() as i32, |prev| prev[k]);
            let hi = b[k].floor() as i32;
            if a == b {
                continue;
            }
            for step in 0..=(hi - lo).abs() {
                if run > 0 && step == 0 && last.is_some() {
                    continue; // The first half already owns the shoulder.
                }
                let mut at = [0; 2];
                at[k] = lo + step * (hi - lo).signum();
                let t = if lo == hi {
                    0.5
                } else {
                    ((at[k] as f32 + 0.5 - a[k]) / (b[k] - a[k])).clamp(0., 1.)
                };
                let other = a[j] + (b[j] - a[j]) * t;
                let near = (other - 0.00002).floor() as i32;
                let side = if other - near as f32 > 0.5 { 1 } else { -1 };
                // No sideways search at the heel or final point. Clamping
                // the endpoint to a neighbour there makes a small hook.
                let endpoint = (run == 0 && step == 0) || (run == 1 && at[k] == hi);
                let found = [near, near + side, near - side]
                    .into_iter()
                    .take(if endpoint { 1 } else { 3 })
                    .find_map(|value| {
                        at[j] = value;
                        if let Some(prev) = last
                            && (0..2).any(|axis| (prev[axis] - at[axis]).abs() > 1)
                        {
                            return None;
                        }
                        let i = layer.frame.index(at[0], at[1])?;
                        (layer.away[i] < super::NOTHING).then_some(i)
                    });
                if let Some(i) = found {
                    self.pixels[i] = edge;
                    last = Some(at);
                } else if last.is_some() {
                    break 'ridge;
                }
            }
        }
    }

    pub fn normal(&self, frame: super::Frame, x: i32, y: i32) -> Option<V3> {
        let i = frame.index(x, y)?;
        self.normals.get(self.pixels[i] as usize).copied()
    }
}
