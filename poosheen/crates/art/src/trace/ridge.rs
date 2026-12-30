//! A long bevel is one projected line. Sampling the faces independently
//! can put its highlight on alternating sides of the crease.
use crate::pose::Camera;
use crate::solid::Solid;
use crate::vec::{add, dot, mul, unit};
use content::model::{Shape, V3};

pub(crate) struct Ridge {
    pixels: Vec<bool>,
    pub normal: V3,
}

impl Ridge {
    pub fn of(solid: &Solid, camera: Camera, layer: &super::Layer) -> Option<Box<Self>> {
        let sight = camera.away();
        let m = solid.pieces.first()?;
        let p = &m.placed;
        if !m.cuts.is_empty() {
            return None;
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
        let mut pixels = vec![false; layer.away.len()];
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
                    pixels[i] = true;
                    last = Some(at);
                } else if last.is_some() {
                    break 'ridge;
                }
            }
        }
        Some(Box::new(Self { pixels, normal }))
    }

    pub fn contains(&self, frame: super::Frame, x: i32, y: i32) -> bool {
        frame.index(x, y).is_some_and(|i| self.pixels[i])
    }
}
