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

mod fixtures;

const PX: f32 = 32.;
// Half the longest projected diagonal of a 48 px cube, plus offset and ink.
const N: usize = 96;

#[unsafe(no_mangle)]
pub extern "C" fn stride() -> usize {
    N
}

thread_local! {
    static OFFSETS: RefCell<Vec<[f32; 2]>> = const { RefCell::new(Vec::new()) };
    static MASK: RefCell<[u16;N*N]> = const {RefCell::new([0;N*N])};
    #[cfg(test)]
    static GAME: std::cell::Cell<Option<pa_art::Raster>> = const { std::cell::Cell::new(None) };
    #[cfg(test)]
    static REVERSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    #[cfg(test)]
    static RIDGE: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// One bit per solid, computed from the projected vertices by the inspector.
#[unsafe(no_mangle)]
pub extern "C" fn mask() -> *mut u16 {
    MASK.with_borrow_mut(|m| m.as_mut_ptr())
}

/// Subpixel offsets for span samples whose centres miss the projected face.
#[unsafe(no_mangle)]
pub extern "C" fn offsets() -> *mut [f32; 2] {
    OFFSETS.with_borrow_mut(|m| m.as_mut_ptr())
}

fn pixel(x: i32, y: i32) -> Option<usize> {
    let col = x + N as i32 / 2;
    let row = y + N as i32 / 2;
    ((0..N as i32).contains(&col) && (0..N as i32).contains(&row))
        .then(|| row as usize * N + col as usize)
}

/// RGB and coverage per game pixel, then the projected vertices of the
/// solids in pixel units, as pairs of floats. Followed by part count and
/// the vertex count per part. The next bake replaces it.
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
    area: u32,
) -> *const u8 {
    let len = size.clamp(2., 48.) / PX;
    let pair = kind == 4 || kind == 5;
    let r = if pair { len / 4. } else { len / 2. };
    let half = width.clamp(1., size.max(1.).min(48.)) / (2. * PX);
    let sides = sides.clamp(3, 8);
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
    let mut scale = [1.; 3];
    let (shape, at, turn) = match kind {
        0 => (
            Shape::Drum {
                r,
                half: 0.,
                round: 0.,
            },
            [0.; 3],
            [-90., 0., 0.],
        ),
        1 => (Shape::Box([r; 3], 0.), [0.; 3], [0.; 3]),
        2 | 4 | 5 => (prism(sides, r, 0., 1.), [0.; 3], [-90., 0., 0.]),
        _ => {
            // A single closed solid, straight from the heel to the shoulders.
            // Only the last fifth narrows. No internal seam at the point.
            let radius = half * std::f32::consts::SQRT_2;
            let shoulder = 0.8;
            scale[1] = 0.35;
            (prism(4, radius, len, shoulder), [0., 0., -r], [0.; 3])
        }
    };
    let offset = [x.clamp(-1., 1.) / PX, 0., -y.clamp(-1., 1.) / PX];
    let base = [tilt, spin, 0.];
    let local = [0., 0., yaw];
    let mut model = Model {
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
    if pair {
        // The two coplanar polygons face one another. Their centres are one
        // apothem from the shared edge, or one radius from the shared vertex.
        let angle = if kind == 4 { 0. } else { 180. / sides as f32 };
        let gap = if kind == 4 {
            r * (std::f32::consts::PI / sides as f32).cos()
        } else {
            r
        };
        model.skins.push(Skin {
            ramp: Ref::new(1),
            ..model.skins[0].clone()
        });
        for i in 0..2 {
            let part = Part {
                skin: i,
                at: [0., 0., if i == 0 { gap } else { -gap }],
                turn: [-90., angle + 180. * i as f32, 0.],
                ..model.parts[0].clone()
            };
            if i == 0 {
                model.parts[0] = part;
            } else {
                model.parts.push(part);
            }
        }
    }
    if kind >= 6 {
        fixtures::append(&mut model, kind, len, half, &mut scale);
    }
    #[cfg(test)]
    if REVERSE.get() {
        model.parts.reverse();
    }
    let orient = Mat::turn(base).then(&Mat::turn(local));
    let mut vertices = Vec::new();
    let mut ranges = Vec::new();
    assert!(model.parts.len() <= u16::BITS as usize);
    for part in &model.parts {
        let rotation = Mat::turn(part.turn);
        let points = fixtures::geometry(part.shape);
        ranges.push(points.len() as u32);
        for v in points {
            let p = add(
                offset,
                orient.times(each(scale, add(part.at, rotation.times(v)))),
            );
            vertices.push([p[0] * PX, -p[2] * PX]);
        }
    }
    OFFSETS.with_borrow_mut(|samples| samples.resize(model.parts.len() * N * N, [0.; 2]));
    let baker = Baker::new(&model, PX as u16).continuous(continuous != 0);
    #[cfg(test)]
    let baker = if let Some(options) = GAME.get() {
        baker.raster(options)
    } else {
        baker
    };
    let b = if area != 0 {
        MASK.with_borrow(|mask| {
            let keep =
                |s: usize, x: i32, y: i32| pixel(x, y).is_some_and(|i| mask[i] & (1 << s) != 0);
            let baker = baker.coverage(&keep);
            if area == 2 {
                OFFSETS.with_borrow(|samples| {
                    let offset =
                        |s: usize, x, y| pixel(x, y).map_or([0.; 2], |i| samples[s * N * N + i]);
                    baker.sample_offsets(&offset).bake("idle", 0, Dir8::S)
                })
            } else {
                baker.bake("idle", 0, Dir8::S)
            }
        })
    } else {
        baker.bake("idle", 0, Dir8::S)
    };
    let palette = Palette {
        rows: vec![
            [
                [47, 40, 82, 255],
                [52, 68, 124, 255],
                [55, 107, 158, 255],
                [75, 158, 188, 255],
                [110, 204, 217, 255],
                [165, 234, 225, 255],
                [229, 255, 234, 255],
                [19, 15, 37, 255],
            ],
            [
                [80, 37, 78, 255],
                [132, 48, 84, 255],
                [181, 63, 90, 255],
                [216, 94, 98, 255],
                [248, 139, 112, 255],
                [255, 182, 134, 255],
                [255, 224, 177, 255],
                [36, 17, 45, 255],
            ],
        ],
        scum: vec![],
    };
    #[cfg(test)]
    RIDGE.with_borrow_mut(|cells| cells.clear());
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
            #[cfg(test)]
            if t.tone == 255 && t.cover == Cover::Full {
                RIDGE.with_borrow_mut(|cells| cells.push(j / 4));
            }
            let rgb = lit(t, [0.; 3], &palette, &Sky::DAY, &[]).map(|v| (255. * v).round() as u8);
            out[j..j + 3].copy_from_slice(&rgb);
            out[j + 3] = t.cover as u8;
        }
        // Keep this independent of tracing, minimum thickness and the ink pass.
        out.extend((vertices.len() as u32).to_le_bytes());
        for v in vertices {
            for d in v {
                out.extend(d.to_le_bytes());
            }
        }
        out.extend((ranges.len() as u32).to_le_bytes());
        for count in ranges {
            out.extend(count.to_le_bytes());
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
        bake(0, 346.2, 31.1, 0., 18., 1., 5, 0., 0., 0, 1, 0);
        assert_eq!(fill().len(), 222);
        // Pixel centres lie on both sides of this blade. Only one side owns them.
        bake(3, 0., 0., 0., 18., 1., 5, 0., 0., 0, 1, 0);
        assert_eq!(fill().len(), 18);
    }

    fn filled_colors() -> BTreeSet<[u8; 3]> {
        OUTPUT.with_borrow(|buf| {
            buf[..N * N * 4]
                .chunks_exact(4)
                .filter(|p| p[3] == 255)
                .map(|p| [p[0], p[1], p[2]])
                .collect()
        })
    }

    #[test]
    fn game_baker_matches_inspector_fill_counts() {
        // Reference counts from the inspector's independent polygon clipper
        // with external masks disabled here. Both models of a pair count.
        for (kind, turn, tilt, yaw, size, width, counts) in [
            (4, 342.4, 180., 0., 18., 4., [98, 98, 98]),
            (5, 64.7, -10.9, -19.8, 18., 4., [92, 92, 92]),
            (3, 0., 0., 0., 18., 1., [0, 0, 16]),
            (3, 0., 0., 0., 18., 4., [64, 64, 66]),
            (1, 44.7, 140.2, -13.1, 28., 4., [1220, 1220, 1220]),
            (2, 244.6, 157.4, 0., 18., 4., [179, 179, 179]),
        ] {
            for (i, expected) in counts.into_iter().enumerate() {
                GAME.set(Some(pa_art::Raster {
                    area: true,
                    trim: i > 0,
                    balance: i == 2,
                    continuous: false,
                    ink: false,
                    ..Default::default()
                }));
                bake(kind, turn, tilt, yaw, size, width, 5, 0., 0., 1, 1, 0);
                GAME.set(None);
                assert_eq!(fill().len(), expected, "kind {kind} at {turn}° mode {i}");
            }
        }
    }

    #[test]
    fn coplanar_edges_have_no_preferred_side() {
        for (turn, tilt, yaw) in [
            (342.4, 180., 0.),
            (15., 0., 12.),
            (17., 62., -15.),
            (37., 85., 15.),
        ] {
            for sides in 3..=8 {
                let draw = |reverse, ink| {
                    REVERSE.set(reverse);
                    bake(4, turn, tilt, yaw, 18., 4., sides, 0., 0., ink, 1, 0);
                    REVERSE.set(false);
                    OUTPUT.with_borrow(|buf| {
                        buf[..N * N * 4]
                            .chunks_exact(4)
                            .map(|px| {
                                if px[3] == 255 {
                                    [px[0], px[1], px[2]]
                                } else {
                                    [0; 3]
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                };
                let bare = draw(false, 0);
                for reverse in [false, true] {
                    let inked = draw(reverse, 1);
                    assert!(
                        bare == inked,
                        "shared edge darkened at {turn}°, {sides} sides, reverse={reverse}"
                    );
                }
            }
        }
    }

    #[test]
    fn point_contact_has_no_third_color() {
        bake(5, 78., 0., 0., 28., 4., 5, 0.19, 0.38, 1, 1, 0);
        assert_eq!(filled_colors().len(), 2);
    }

    #[test]
    fn sharp_box_has_one_continuous_bevel_between_two_flat_colors() {
        for ink in [0, 1] {
            bake(1, 49.1, 0., -10.9, 28., 4., 5, 0.19, 0.38, ink, 1, 0);
            let line = RIDGE.with_borrow(|cells| cells.iter().copied().collect::<BTreeSet<_>>());
            assert!(line.len() >= 20);
            connected(line, 49);
            assert_eq!(filled_colors().len(), 3);
        }
    }

    #[test]
    fn nearer_guard_wins_the_crossing() {
        let color = |depth| {
            fixtures::guard(20., 4., depth);
            bake(6, 0., 0., 0., 32., 4., 5, 0., 0., 0, 1, 0);
            let i = 4 * ((N / 2 + 7) * N + N / 2);
            OUTPUT.with_borrow(|buf| [buf[i], buf[i + 2]])
        };
        let [red, blue] = color(2.);
        assert!(red > blue);
        let [red, blue] = color(-2.);
        assert!(blue > red);
    }

    #[test]
    fn polygons_have_no_side_walls() {
        for kind in [0, 2, 4, 5] {
            for sides in 3..=8 {
                bake(kind, 27., 90., 0., 28., 1., sides, 0., 0., 0, 0, 0);
                assert!(fill().is_empty(), "edge-on {kind} with {sides} sides");
                bake(kind, 27., 0., 0., 28., 1., sides, 0., 0., 0, 0, 0);
                assert!(!fill().is_empty());
                bake(kind, 27., 55., 12., 28., 1., sides, 0., 0., 0, 1, 0);
                let colors = filled_colors();
                assert_eq!(colors.len(), if kind >= 4 { 2 } else { 1 });
            }
        }
    }

    #[test]
    fn broad_blades_keep_their_own_tips() {
        for spin in 0..180 {
            bake(3, spin as f32, 0., 27., 48., 10., 5, 0.25, 0.4, 0, 0, 0);
            let edges = fill();
            bake(3, spin as f32, 0., 27., 48., 10., 5, 0.25, 0.4, 0, 1, 0);
            assert_eq!(fill(), edges);
        }
    }

    #[test]
    fn ridge_stays_connected() {
        for yaw in [22., 45., 62., 70.] {
            for spin in 0..360 {
                bake(3, spin as f32, 0., yaw, 48., 10., 5, 0., 0., 0, 1, 0);
                let ridge =
                    RIDGE.with_borrow(|cells| cells.iter().copied().collect::<BTreeSet<_>>());
                assert!(
                    ridge.len() >= 30,
                    "short ridge at {spin}, {yaw}: {}",
                    ridge.len()
                );
                connected(ridge, spin);
            }
        }
    }

    #[test]
    fn flat_faces_only_need_a_path_when_projected_thin() {
        // An empty diagnostic mask exposes every sample added by continuity.
        MASK.with_borrow_mut(|m| m.fill(0));
        for (turn, tilt, sides) in [(244.6, 157.4, 5), (43., 45., 6)] {
            bake(2, turn, tilt, 0., 18., 4., sides, 0., 0., 0, 1, 1);
            assert!(fill().is_empty());
        }
        bake(2, 43., 89., 0., 18., 4., 6, 0., 0., 0, 1, 1);
        connected(fill(), 43);
    }

    #[test]
    fn continuity_can_repair_a_strict_area_mask() {
        // The entire edge-on projection is narrower than half a pixel.
        MASK.with_borrow_mut(|m| m.fill(0));
        for continuous in [0, 1] {
            bake(3, 165., 0., 90., 18., 1., 5, 0., 0., 0, continuous, 1);
            if continuous == 0 {
                assert!(fill().is_empty());
            } else {
                assert!(fill().len() >= 17);
                connected(fill(), 165);
            }
        }
    }

    #[test]
    fn thin_blade_stays_connected() {
        for spin in 0..360 {
            bake(3, spin as f32, 0., 68., 18., 1., 5, 0.25, 0.4, 0, 1, 0);
            connected(fill(), spin);
        }
    }

    fn connected(mut cells: BTreeSet<usize>, spin: i32) {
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
