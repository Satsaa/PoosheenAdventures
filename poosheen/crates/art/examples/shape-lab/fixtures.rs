//! Compound test solids in the same model space as the inspector's blade.
//! Each part is a convex feature. Only the renderer combines their images.
use super::*;

thread_local! {
    static GUARD: std::cell::Cell<[f32;3]> = const { std::cell::Cell::new([14.,2.,0.]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn guard(span: f32, thickness: f32, depth: f32) {
    GUARD.set([
        span.clamp(1., 48.),
        thickness.clamp(1., 12.),
        depth.clamp(-8., 8.),
    ]);
}

pub fn append(model: &mut Model, kind: u32, length: f32, half: f32, scale: &mut [f32; 3]) {
    let template = model.parts[0].clone();
    model.skins.push(Skin {
        ramp: Ref::new(1),
        ..model.skins[0].clone()
    });
    if kind == 6 {
        let [span, height, depth] = GUARD.get();
        // Undo the blade's flattening along its local depth axis.
        model.parts.push(Part {
            shape: Shape::Box(
                [
                    span / (2. * PX),
                    half + 0.4 / (PX * scale[1]),
                    height / (2. * PX),
                ],
                0.,
            ),
            at: [0., depth / (PX * scale[1]), -length * 0.24],
            skin: 1,
            ..template
        });
        return;
    }
    model.parts.clear();
    *scale = [1., 0.7, 1.];
    // Tapered, overlapping hexagonal sections. Coordinates are fractions
    // of the selected size. Each section retains its own longitudinal axis.
    let mut segment = |a: [f32; 2], b: [f32; 2], r0: f32, r1: f32, depth: f32, skin| {
        let (x, z) = (b[0] - a[0], b[1] - a[1]);
        model.parts.push(Part {
            shape: Shape::Crystal {
                sides: 6.,
                foot: r0 * length,
                wide: r1 * length,
                at: 1.,
                height: x.hypot(z) * length,
                tip: [0.; 2],
                cut: 0.,
                uneven: 0.,
            },
            at: [a[0] * length, depth * length, a[1] * length],
            turn: [0., x.atan2(z).to_degrees(), 0.],
            skin,
            ..template.clone()
        });
    };
    match kind {
        7 => {
            // Two swept horns with a broad root, a bend and a fine point.
            for s in [-1., 1.] {
                segment([s * 0.10, -0.32], [s * 0.30, -0.10], 0.13, 0.10, 0., 0);
                segment([s * 0.27, -0.15], [s * 0.36, 0.12], 0.11, 0.07, 0.01, 0);
                segment([s * 0.35, 0.09], [s * 0.32, 0.29], 0.075, 0.045, 0.02, 1);
                segment([s * 0.33, 0.26], [s * 0.19, 0.46], 0.05, 0., 0.02, 1);
            }
        }
        8 => {
            // Splayed fingers. A separate thumb crosses the near palm.
            segment([-0.02, -0.44], [0., 0.015], 0.17, 0.26, 0., 0);
            for (i, (x, z)) in [(-0.25, 0.36), (-0.075, 0.48), (0.10, 0.42), (0.27, 0.29)]
                .into_iter()
                .enumerate()
            {
                let root = (i as f32 - 1.5) * 0.12;
                segment([root, -0.045], [x, z], 0.063, 0.041, 0., 1);
            }
            segment([-0.14, -0.29], [-0.36, -0.12], 0.10, 0.07, 0.10, 1);
            segment([-0.33, -0.15], [-0.43, 0.055], 0.07, 0.045, 0.12, 1);
        }
        _ => {
            for s in [-1., 1.] {
                segment([s * 0.085, -0.44], [s * 0.19, -0.12], 0.064, 0.049, 0., 0);
                segment([s * 0.18, -0.15], [s * 0.37, 0.12], 0.05, 0.036, 0., 0);
                segment([s * 0.36, 0.095], [s * 0.42, 0.38], 0.04, 0., 0., 0);
                segment([s * 0.18, -0.13], [s * 0.10, 0.20], 0.044, 0., 0.02, 1);
                segment([s * 0.32, 0.055], [s * 0.245, 0.43], 0.037, 0., -0.01, 1);
                segment([s * 0.365, 0.135], [s * 0.50, 0.235], 0.035, 0., 0.01, 1);
            }
        }
    }
    model.bones[1].swell = scale.map(|v| v - 1.);
}

// Return local vertices and a local direction for balancing the feature.
// A zero direction lets a non-directional primitive use its screen bounds.
pub fn geometry(shape: Shape) -> (Vec<[f32; 3]>, [f32; 3]) {
    let mut points = Vec::new();
    let mut axis = [0.; 3];
    let mut ring = |count: u32, r: f32, z: f32| {
        for k in 0..count {
            let a = std::f32::consts::TAU * (k as f32 + 0.5) / count as f32;
            points.push([r * a.sin(), r * a.cos(), z]);
        }
    };
    match shape {
        Shape::Box([x, y, z], _) => {
            for a in [-x, x] {
                for b in [-y, y] {
                    for c in [-z, z] {
                        points.push([a, b, c])
                    }
                }
            }
            if x != z {
                axis[0] = 1.
            }
        }
        Shape::Drum { r, .. } => ring(1024, r, 0.),
        Shape::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            ..
        } => {
            ring(sides as u32, foot, 0.);
            if height > 0. {
                axis[2] = 1.;
                ring(sides as u32, wide, height * at);
                if at < 1. {
                    points.push([0., 0., height]);
                }
            }
        }
        _ => unreachable!(),
    }
    (points, axis)
}
