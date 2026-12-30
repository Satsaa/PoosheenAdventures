//! Live baker for the shape inspector. Build with
//! cargo build --release -p pa_art --example shape-lab --target wasm32-unknown-unknown
//! Serve this directory with the resulting shape_lab.wasm beside index.html.
use content::{
    Model, Ref,
    model::{Bone, Clip, Part, Shape, Skin},
};
use core_::Dir8;
use pa_art::{
    Baker, Cover, Palette,
    preview::{Sky, lit},
    vec::{Mat, add, each},
};
use std::cell::RefCell;

const PX: f32 = 32.;
// Half the longest projected diagonal of a 48 px cube, plus offset and ink.
const N: usize = 96;

#[unsafe(no_mangle)]
pub extern "C" fn stride() -> usize {
    N
}

thread_local! {
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// RGB and coverage per game pixel, then the projected vertices of the
/// ideal solid in pixel units, as pairs of floats. The next bake replaces it.
#[unsafe(no_mangle)]
pub extern "C" fn bake(
    kind: u32,
    spin: f32,
    tilt: f32,
    yaw: f32,
    size: f32,
    width: f32,
    sides: u32,
    x: f32,
    y: f32,
    ink: u32,
    continuous: u32,
) -> *const u8 {
    let len = size.clamp(2., 48.) / PX;
    let r = len / 2.;
    let half = width.clamp(1., size.max(1.).min(48.)) / (2. * PX);
    let sides = sides.clamp(3, 8);
    let mut points = Vec::new();
    let mut ring = |count: u32, radius: f32, z: f32| {
        for k in 0..count {
            let t = std::f32::consts::TAU * (k as f32 + 0.5) / count as f32;
            points.push([radius * t.sin(), radius * t.cos(), z]);
        }
    };
    let prism = |sides: u32, radius: f32, height: f32, at: f32| Shape::Crystal {
        sides: sides as f32,
        foot: radius,
        wide: radius,
        at,
        height,
        tip: [0.; 2],
        cut: 0.,
        uneven: 0.,
    };
    let thick = (0.12 * r).max(0.65 / PX);
    let mut scale = [1.; 3];
    let (shape, at, turn) = match kind {
        0 => {
            for z in [-thick, thick] {
                ring(160, r, z);
            }
            (
                Shape::Drum {
                    r,
                    half: thick,
                    round: 0.,
                },
                [0.; 3],
                [-90., 0., 0.],
            )
        }
        1 => {
            for a in [-r, r] {
                for b in [-r, r] {
                    for c in [-r, r] {
                        points.push([a, b, c])
                    }
                }
            }
            (Shape::Box([r; 3], 0.), [0.; 3], [0.; 3])
        }
        2 => {
            for z in [0., 2. * thick] {
                ring(sides, r, z);
            }
            (
                prism(sides, r, 2. * thick, 1.),
                [0., -thick, 0.],
                [-90., 0., 0.],
            )
        }
        _ => {
            // A single closed solid, straight from the heel to the shoulders.
            // Only the last fifth narrows. No internal seam at the point.
            let radius = half * std::f32::consts::SQRT_2;
            let shoulder = 0.8;
            for z in [0., len * shoulder] {
                ring(4, radius, z);
            }
            points.push([0., 0., len]);
            scale[1] = 0.35;
            (prism(4, radius, len, shoulder), [0., 0., -r], [0.; 3])
        }
    };
    let offset = [x.clamp(-1., 1.) / PX, 0., -y.clamp(-1., 1.) / PX];
    let base = [tilt, spin, 0.];
    let local = [0., 0., yaw];
    let model = Model {
        front: 1.,
        clips: [("idle".into(), Clip::still())].into(),
        skins: vec![Skin {
            ramp: Ref::new(0),
            shine: 0.22,
            polish: 0.25,
            glow: 0.,
            grain: None,
            bare: ink == 0,
            pressed: false,
            sheds: None,
            beams: false,
            sheer: 0.,
            flow: None,
        }],
        bones: vec![
            Bone {
                name: "pivot".into(),
                at: offset,
                turn: base,
                ..Default::default()
            },
            Bone {
                name: "solid".into(),
                parent: Some("pivot".into()),
                turn: local,
                swell: scale.map(|v| v - 1.),
                ..Default::default()
            },
        ],
        parts: vec![Part {
            bone: "solid".into(),
            skin: 0,
            shape,
            at,
            turn,
            mirror: false,
            join: Default::default(),
            toward: None,
            and: None,
            link: false,
        }],
        ..Default::default()
    };
    let b = Baker::new(&model, PX as u16)
        .continuous(continuous != 0)
        .bake("idle", 0, Dir8::S);
    let palette = Palette {
        rows: vec![[
            [47, 40, 82, 255],
            [52, 68, 124, 255],
            [55, 107, 158, 255],
            [75, 158, 188, 255],
            [110, 204, 217, 255],
            [165, 234, 225, 255],
            [229, 255, 234, 255],
            [19, 15, 37, 255],
        ]],
        scum: vec![],
    };
    OUTPUT.with_borrow_mut(|out| {
        out.clear();
        out.resize(N * N * 4, 0);
        for (i, t) in b.texels.iter().enumerate() {
            if t.cover == Cover::None {
                continue;
            }
            let col = (i % b.w as usize) as i32 - b.pivot.x + N as i32 / 2;
            let row = (i / b.w as usize) as i32 - b.pivot.y + N as i32 / 2;
            if !(0..N as i32).contains(&col) || !(0..N as i32).contains(&row) {
                continue;
            }
            let j = 4 * (row as usize * N + col as usize);
            let rgb = lit(t, [0.; 3], &palette, &Sky::DAY, &[]).map(|v| (255. * v).round() as u8);
            out[j..j + 3].copy_from_slice(&rgb);
            out[j + 3] = t.cover as u8;
        }
        // Keep this independent of tracing, minimum thickness and the ink pass.
        let orient = Mat::turn(base).then(&Mat::turn(local));
        out.extend((points.len() as u32).to_le_bytes());
        for v in points {
            let p = add(
                offset,
                orient.times(each(scale, add(at, Mat::turn(turn).times(v)))),
            );
            for d in [p[0], -p[2]] {
                out.extend((d * PX).to_le_bytes());
            }
        }
        out.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn fill() -> BTreeSet<usize> {
        OUTPUT.with_borrow(|buf| {
            buf[..N * N * 4]
                .chunks_exact(4)
                .enumerate()
                .filter_map(|(i, rgba)| (rgba[3] == 255).then_some(i))
                .collect()
        })
    }

    #[test]
    fn exact_edges() {
        bake(0, 346.2, 31.1, 0., 18., 1., 5, 0., 0., 0, 1);
        assert_eq!(fill().len(), 236);
        // Pixel centres lie on both sides of this blade. Only one side owns them.
        bake(3, 0., 0., 0., 18., 1., 5, 0., 0., 0, 1);
        assert_eq!(fill().len(), 18);
    }

    #[test]
    fn thin_blade_stays_connected() {
        for spin in 0..360 {
            bake(3, spin as f32, 0., 68., 18., 1., 5, 0.25, 0.4, 0, 1);
            let mut cells = fill();
            let mut stack = vec![cells.pop_first().expect("visible blade")];
            while let Some(p) = stack.pop() {
                for row in [p - N, p, p + N] {
                    for q in row - 1..=row + 1 {
                        if cells.remove(&q) {
                            stack.push(q)
                        }
                    }
                }
            }
            assert!(cells.is_empty(), "gap at {spin} degrees");
        }
    }
}
