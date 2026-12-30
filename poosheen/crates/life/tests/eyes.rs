//! Test the finished material pixels, including occlusion, outline and the
//! animation transform. The oracle projects a dense drawing forwards, without
//! consulting the baker's inverse mapping, integer templates or stamp limits.
//!
//! Run with `cargo test -p pa_life --test eyes`. Setting EYE_REPORT to
//! an existing directory also appends measurements and masks for review.
use art::{Baker, Bitmap, Cover};
use content::model::{Bone, Clip, Gaze, Mark, Part, Shape, Skin};
use content::{Model, Ref};
use core_::geom::Dir8;
use std::collections::{BTreeMap, BTreeSet};

type Pixel = (i32, i32);
type Mask = BTreeSet<Pixel>;
fn near((x, y): Pixel) -> [Pixel; 4] {
    [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
}

// A short slash may need two tips, a cross has four.
fn tips(mask: &Mask) -> usize {
    mask.iter()
        .filter(|&&p| near(p).iter().filter(|q| mask.contains(q)).count() == 1)
        .count()
}

fn patch(mut mask: Mask) -> Mask {
    let mut largest = Mask::new();
    while let Some(p) = mask.pop_first() {
        let mut part = Mask::from([p]);
        let mut queue = vec![p];
        while let Some(p) = queue.pop() {
            for q in near(p) {
                if mask.remove(&q) {
                    part.insert(q);
                    queue.push(q)
                }
            }
        }
        if part.len() > largest.len() {
            largest = part
        }
    }
    largest
}

// An enclosed pupil belongs to the aperture, the exterior lid does not.
fn holes(mask: &Mask) -> Mask {
    if mask.is_empty() {
        return Mask::new();
    }
    let (xmin, xmax, ymin, ymax) = bounds(mask);
    let mut free: Mask = (xmin - 1..=xmax + 1)
        .flat_map(|x| (ymin - 1..=ymax + 1).map(move |y| (x, y)))
        .filter(|p| !mask.contains(p))
        .collect();
    let mut queue = vec![(xmin - 1, ymin - 1)];
    while let Some(p) = queue.pop() {
        if free.remove(&p) {
            queue.extend(near(p))
        }
    }
    free
}
fn bounds(mask: &Mask) -> (i32, i32, i32, i32) {
    mask.iter().fold(
        (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
        |(a, b, c, d), &(x, y)| (a.min(x), b.max(x), c.min(y), d.max(y)),
    )
}
fn pixels(bitmap: &Bitmap, ramp: u16) -> Mask {
    bitmap
        .texels
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            (t.cover == Cover::Full && t.ramp == ramp.to_le_bytes()).then_some((
                (i % bitmap.w as usize) as i32 - bitmap.pivot.x,
                (i / bitmap.w as usize) as i32 - bitmap.pivot.y,
            ))
        })
        .collect()
}

// A lone socket on a broad face so hair and other equipment cannot occlude
// the measurement. Tilt and yaw are applied to the bone, never the bitmap.
fn plate(gaze: Gaze, width: f32, height: f32, yaw: f32, roll: f32, offset: f32) -> Model {
    let skin = |n| Skin {
        ramp: Ref::new(n),
        shine: 0.,
        polish: 0.,
        glow: 0.,
        grain: None,
        bare: false,
        pressed: false,
        sheds: None,
        beams: false,
        sheer: 0.,
        flow: None,
    };
    let mut m = Model::default();
    m.front = 0.75;
    m.skins = vec![skin(0), skin(1), skin(2)];
    m.clips.insert("idle".into(), Clip::still());
    m.bones.push(Bone {
        name: "head".into(),
        turn: [0., roll, yaw],
        at: [offset / 32., 0., -offset / 32.],
        ..Default::default()
    });
    m.parts.push(Part {
        bone: "head".into(),
        skin: 0,
        shape: Shape::Box([0.49, 0.125, 0.49], 0.0),
        at: [0.; 3],
        turn: [0.; 3],
        mirror: false,
        join: Default::default(),
        toward: None,
        and: None,
        link: false,
    });
    m.marks.push(Mark {
        bone: "head".into(),
        skin: 1,
        shape: Shape::Egg([width / 64., 0.02, height / 64.]),
        at: [0.00001, 0.125, 0.],
        turn: [0.; 3],
        mirror: false,
        keep: true,
        on: None,
        from: 0,
        glint: None,
        look: Some((gaze, 2)),
    });
    m
}

#[derive(Default)]
struct Moments {
    n: f64,
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}
impl Moments {
    fn add(&mut self, x: f64, y: f64) {
        self.n += 1.;
        self.x += x;
        self.y += y;
        self.xx += x * x;
        self.yy += y * y;
        self.xy += x * y;
    }
    fn center(&self) -> [f64; 2] {
        [self.x / self.n, self.y / self.n]
    }
    // Four standard deviations equals the diameter for a filled ellipse.
    // Include the finite square area of a pixel in the observed moments.
    fn span(&self, angle: f64, pixels: bool) -> f64 {
        let (s, c) = angle.sin_cos();
        let mean = (c * self.x + s * self.y) / self.n;
        let var = (c * c * self.xx + s * s * self.yy + 2. * s * c * self.xy) / self.n - mean * mean;
        4. * (var + if pixels { 1. / 12. } else { 0. }).max(0.).sqrt()
    }
}
fn record(tag: &str, line: &str) {
    if let Some(dir) = std::env::var_os("EYE_REPORT") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(std::path::Path::new(&dir).join(format!("{tag}.txt")))
            .unwrap();
        writeln!(file, "{line}").unwrap();
    }
}

#[test]
fn proportions_through_turn_and_roll() {
    let mut errors = Vec::new();
    for gaze in [Gaze::Scowl, Gaze::Slit, Gaze::Ember] {
        for (w, h) in [(6., 6.), (8., 8.), (10., 8.), (14., 14.)] {
            for yaw in [-52., -30., 0., 30., 52.] {
                for roll in [-30., -15., 0., 15., 30.] {
                    for offset in [0., 0.375] {
                        let model = plate(gaze, w, h, yaw, roll, offset);
                        let bitmap = Baker::reference(&model, 32).bake("idle", 0, Dir8::S);
                        let lit = pixels(&bitmap, 1);
                        let dark = pixels(&bitmap, 2);
                        let pupil = holes(&lit);
                        let aperture = &lit | &pupil;
                        let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
                        let (sr, cr) = f64::from(roll).to_radians().sin_cos();
                        let ox = f64::from(offset) - 4. * sy;
                        let oy = f64::from(offset) + cy;
                        // Camera sees x and one quarter of depth minus height.
                        let (a, b, c, d) = (
                            -cy * cr,
                            -cy * sr,
                            -sr - 0.25 * sy * cr,
                            cr - 0.25 * sy * sr,
                        );
                        let det = (a * d - b * c).abs();
                        let mut reference = Moments::default();
                        let mut observed = Moments::default();
                        for &(x, y) in &aperture {
                            observed.add(x as f64 + 0.5, y as f64 + 0.5)
                        }
                        let mut bins = BTreeMap::<Pixel, u32>::new();
                        const N: i32 = 96;
                        for j in 0..N {
                            for i in 0..N {
                                let u = (2 * i + 1 - N) as f64 / N as f64;
                                let v = (2 * j + 1 - N) as f64 / N as f64;
                                let inside = match gaze {
                                    Gaze::Scowl => u * u + v * v <= 1. && v > -0.3 + 0.45 * u,
                                    Gaze::Slit => {
                                        (v - 0.05 - 0.32 * u).abs() < 0.34 * (1. - 0.8 * u * u)
                                    }
                                    Gaze::Ember => {
                                        (u - 0.10).hypot(v - 0.05)
                                            < if w >= 8. { 0.62 } else { 0.46 }
                                    }
                                    Gaze::Cat => unreachable!(),
                                };
                                if inside {
                                    let (x, y) = (u * f64::from(w) * 0.5, v * f64::from(h) * 0.5);
                                    let (px, py) = (ox + a * x + b * y, oy + c * x + d * y);
                                    reference.add(px, py);
                                    if gaze == Gaze::Slit {
                                        *bins
                                            .entry((px.floor() as i32, py.floor() as i32))
                                            .or_default() += 1;
                                    }
                                }
                            }
                        }
                        let sample_area = f64::from(w * h) * det / f64::from(N * N);
                        let area = reference.n * sample_area;
                        // A filled corner of a staircase has two edge neighbours,
                        // so neither the tip nor the connectivity check catches it.
                        // Allow 10 percentage points for sampling near half coverage.
                        let weak_corner = gaze == Gaze::Slit
                            && aperture.iter().any(|&(x, y)| {
                                let hits = bins.get(&(x, y)).copied().unwrap_or(0);
                                if f64::from(hits) * sample_area >= 0.40 {
                                    return false;
                                }
                                let neighbours: Vec<_> = near((x, y))
                                    .into_iter()
                                    .filter(|q| aperture.contains(q))
                                    .collect();
                                matches!(neighbours.as_slice(),[(a,b),(c,d)]
                                if a!=c && b!=d && aperture.contains(&(a+c-x,b+d-y)))
                            });
                        let [x, y] = reference.center();
                        let [xx, yy] = observed.center();
                        let shift = (xx - x).hypot(yy - y);
                        let span = (0..12)
                            .map(|k| {
                                let t = k as f64 * std::f64::consts::PI / 12.;
                                (reference.span(t, false) - observed.span(t, true)).abs()
                            })
                            .fold(0., f64::max);
                        let missing = lit
                            .iter()
                            .flat_map(|&p| near(p))
                            .filter(|p| !lit.contains(p) && !dark.contains(p))
                            .count();
                        let fragments = aperture.len() - patch(aperture.clone()).len();
                        let expected = if gaze == Gaze::Scowl && w >= 8. {
                            0.057 * f64::from(w * h) * det
                        } else {
                            0.
                        };
                        let delta = (observed.n - area).abs();
                        let pupil_diff = (pupil.len() as f64 - expected).abs();
                        // An intact pupil can still slide away from its place
                        // as the lids tilt. Check its centre independently.
                        let mut pupil_moments = Moments::default();
                        for &(x, y) in &pupil {
                            pupil_moments.add(x as f64 + 0.5, y as f64 + 0.5);
                        }
                        let moved = !pupil.is_empty() && {
                            let [px, py] = pupil_moments.center();
                            let down = 0.31 * f64::from(h) * 0.5;
                            (px - ox - b * down).hypot(py - oy - d * down) > 0.7
                        };
                        let bad = lit.is_empty()
                            || weak_corner
                            || moved
                            || tips(&pupil) > 2
                            || (gaze != Gaze::Slit && aperture.len() > 4 && tips(&aperture) > 2)
                            || shift > 0.6
                            || span > 1.3
                            || delta > 1.5 + 0.055 * area
                            || fragments > 0
                            || missing > 0
                            || pupil_diff > 1.2 + 0.14 * expected
                            || expected > 1.5 && pupil.is_empty()
                            || !pupil.is_subset(&dark)
                            || patch(pupil.clone()) != pupil;
                        let line = format!(
                            "{gaze:?} {w} {h} {yaw} {roll} {offset} {area:.3} {} {shift:.3} {span:.3} {expected:.2} {} {fragments} {missing} {bad}",
                            aperture.len(),
                            pupil.len()
                        );
                        if bad {
                            errors.push(line.clone())
                        }
                        if std::env::var_os("EYE_REPORT").is_some() {
                            let mask: String = (-13..13)
                                .flat_map(|y| (-13..13).map(move |x| (x, y)))
                                .map(|p| {
                                    if lit.contains(&p) {
                                        'i'
                                    } else if pupil.contains(&p) {
                                        'p'
                                    } else if dark.contains(&p) {
                                        'd'
                                    } else {
                                        '.'
                                    }
                                })
                                .collect();
                            record("sweep", &format!("{line} {mask}"));
                        }
                    }
                }
            }
        }
    }
    assert!(
        errors.is_empty(),
        "{} failed. First cases: {:#?}",
        errors.len(),
        &errors[..errors.len().min(10)]
    );
}

#[test]
fn reported_eyes_on_animated_heads() {
    use art::pose::{Camera, bone, pose, time};
    use content::{Content, Role};

    use pa_life::{Asks, Circumstances, Species};
    let content = Content::embedded().unwrap();
    // Seeds after the bestiary's choice of terrain. Pin the source,
    // not the final bitmap, so animation and shading may keep changing.
    for (plan, seed, tags, features, reported, center, size, area) in [
        (
            "quadruped",
            16653064967843329031,
            &["open", "settled"][..],
            ["eyes-brow", ""],
            2,
            [11, 8],
            [8, 6],
            41,
        ),
        (
            "stalker",
            6095943332100185222,
            &["high", "cold", "rocky"],
            ["eyes-uneven", ""],
            9,
            [8, 8],
            [12, 8],
            73,
        ),
        (
            "dragon",
            3437609625246775652,
            &["shore", "hot", "beach"],
            ["head-dragon-heavy", "eyes-slit"],
            12,
            [-7, -2],
            [7, 6],
            21,
        ),
    ] {
        let c = Circumstances {
            tags: tags.iter().map(|t| t.to_string()).collect(),
            rank: Role::Boss,
            threat: 0.6,
            asks: Asks(features.map(|name| {
                (!name.is_empty()).then(|| ("features", content.features.find(name).unwrap().index))
            })),
            ..Default::default()
        };

        let m =
            Species::new(content.plans.find(plan).unwrap(), &c, seed, &content).member(0, &content);

        let mut m = m.model;
        // Label the eye materials so a tooth or a highlight with the
        // same palette cannot accidentally count as a pupil or a lid.
        let mut on = String::new();
        for mark in &mut m.marks {
            if let Some((_, dark)) = &mut mark.look {
                if on.is_empty() {
                    on = mark.on.as_ref().unwrap_or(&mark.bone).clone()
                }

                for (skin, ramp) in [(&mut mark.skin, 65000), (dark, 65001)] {
                    let mut fresh = m.skins[*skin].clone();
                    fresh.ramp = Ref::new(ramp);
                    *skin = m.skins.len();
                    m.skins.push(fresh);
                }
            }
        }
        let camera = Camera::new(&m, 32);
        let track = &m.clips["idle"];
        let baker = Baker::new(&m, 32);
        assert!(reported < track.frames);
        for frame in 0..track.frames {
            let pose = pose(
                &m,
                track,
                time(track.once, track.frames, frame),
                Dir8::SE,
                camera,
            );
            let [x, y] = camera
                .flat(pose[bone(&m, &on)].at)
                .map(|p| (p * camera.px).round() as i32);
            let b = baker.bake("idle", frame, Dir8::SE);
            let iris = pixels(&b, 65000);
            let dark = pixels(&b, 65001);
            let piece = patch(iris);
            // The hound and Gaunt blink once, the dragon holds its blink.
            let shut = if plan == "dragon" {
                (10..=11).contains(&frame)
            } else {
                frame == 12
            };
            assert_eq!(piece.is_empty(), shut, "{plan} frame {frame}");
            if shut {
                record("real", &format!("{plan} {frame} shut"));
                continue;
            }
            let pupil = holes(&piece);
            let (a, b, c, d) = bounds(&piece);
            let missing = piece
                .iter()
                .flat_map(|&p| near(p))
                .filter(|q| !piece.contains(q) && !dark.contains(q))
                .count();
            let n = piece.len() + pupil.len();
            let context = format!(
                "{plan} frame {frame}: {n} px, {} pupil, {missing} open edges",
                pupil.len()
            );
            assert!(
                tips(&pupil) <= 2 && pupil.is_subset(&dark) && patch(pupil.clone()) == pupil,
                "{context}"
            );
            if plan == "dragon" {
                assert!(pupil.is_empty() && n >= 12 && missing == 0, "{context}");
            } else if n >= 32 {
                // In the near eye a connected pupil occupies about a tenth
                // of the opening. The smaller side eye can lose it in profile.
                assert!(
                    (0.07..=0.15).contains(&(pupil.len() as f32 / n as f32)),
                    "{context}"
                );
            }
            if frame == reported {
                let [cx, cy] = center;
                let [w, h] = size;
                assert_eq!(missing, 0, "{context}");
                assert!(n.abs_diff(area) <= area / 8, "{context}");
                assert!(
                    (b - a + 1 - w).abs() <= 1 && (d - c + 1 - h).abs() <= 1,
                    "{context}"
                );
                assert!(
                    (a + b + 1 - 2 * (x + cx)).abs() <= 2 && (c + d + 1 - 2 * (y + cy)).abs() <= 2,
                    "{context}"
                );
            }
            record(
                "real",
                &format!(
                    "{plan} {frame} {} {} {} {} {} {} {missing}",
                    piece.len(),
                    pupil.len(),
                    a - x,
                    b - x,
                    c - y,
                    d - y
                ),
            );
        }
    }
}

// A sixth pixel at the upper left turns a diagonal into a solid
// triangle. Both versions have two tips and pass the area check.
#[test]
fn short_slit_follows_the_diagonal_without_filling_the_corner() {
    for (offset, x, y) in [(0.375, -4, 0), (0., -3, 1)] {
        let model = plate(Gaze::Slit, 6., 6., 52., -15., offset);
        let bitmap = Baker::reference(&model, 32).bake("idle", 0, Dir8::S);
        let lit = pixels(&bitmap, 1);
        let dark = pixels(&bitmap, 2);
        // Keep the outside corner dark, with the original taper intact.
        assert!(!lit.contains(&(x, y)), "{offset}: {lit:?}");
        assert!(dark.contains(&(x, y)), "{offset}: {dark:?}");
        assert_eq!(lit.len(), 5);
    }
}

// Exercise both controls independently. A small roll and a fraction of a
// pixel of drift should not move the locked design. A larger tilt must.
#[test]
fn eye_rotation_and_position_can_hold_independently() {
    fn frame(roll: f32, offset: f32, step: f32, snap: bool) -> Mask {
        let m = plate(Gaze::Slit, 10., 8., 0., roll, offset);
        pixels(
            &Baker::new(&m, 32)
                .eye_snap(step, snap)
                .bake("idle", 0, Dir8::S),
            1,
        )
    }
    let base = frame(0., 0., 15., true);
    assert!(!base.is_empty());
    assert_eq!(frame(-6., 0., 15., false), frame(6., 0., 15., false));
    assert_ne!(frame(-6., 0., 0., true), frame(6., 0., 0., true));
    assert_eq!(frame(3., -0.4, 0., true), frame(3., 0.4, 0., true));
    assert_ne!(frame(3., -0.4, 15., false), frame(3., 0.4, 15., false));
    assert_eq!(frame(-6., -0.4, 15., true), base);
    assert_eq!(frame(6., 0.4, 15., true), base);
    assert_ne!(frame(9., 0., 15., true), base);
    assert_ne!(frame(0., 0.6, 15., true), base);
}

/// Optional mask strips for the interactive angle and pixel controls.
/// Run with EYE_MOTION pointing at the desired output file.
#[test]
#[ignore = "exports the motion comparison"]
fn export_eye_motion() {
    use std::io::{BufWriter, Write};
    let mut out =
        BufWriter::new(std::fs::File::create(std::env::var_os("EYE_MOTION").unwrap()).unwrap());
    for (name, gaze) in [("cut", Gaze::Slit), ("pupil", Gaze::Scowl)] {
        for (motion, tilt, drift) in [("micro", 6., 0.4), ("tilt", 35., 0.), ("move", 0., 1.4)] {
            for step in (0..=45).step_by(5) {
                for snap in [false, true] {
                    for f in 0..40 {
                        let t = std::f32::consts::TAU * f as f32 / 40.;
                        let (angle, shift) = (tilt * t.sin(), drift * (t * 2.).sin());
                        let m = plate(gaze, 10., 8., 0., angle, shift);
                        let b =
                            Baker::new(&m, 32)
                                .eye_snap(step as f32, snap)
                                .bake("idle", 0, Dir8::S);
                        let lit = pixels(&b, 1);
                        let dark = pixels(&b, 2);
                        assert!(!lit.is_empty());
                        let mask: String = (-8..10)
                            .flat_map(|y| (-9..9).map(move |x| (x, y)))
                            .map(|p| {
                                if lit.contains(&p) {
                                    'i'
                                } else if dark.contains(&p) {
                                    'd'
                                } else {
                                    '.'
                                }
                            })
                            .collect();
                        writeln!(
                            out,
                            "{name} {motion} {step} {} {f} {angle:.2} {shift:.3} {mask}",
                            u8::from(snap)
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn interactive_layers_match_direct_bakes_with_contours_held_fixed() {
    let mut m = plate(Gaze::Scowl, 12., 10., 21., 13., 0.4);
    m.skins[0].grain = Some(content::model::Grain::Scales(0.13));
    let mut layers = art::PreviewLayers {
        filters: vec![None, Some(1.), Some(0.5)],
        eyes: vec![(0., 0.), (15., 1.), (28., 0.)],
        ..Default::default()
    };
    let bake = || Baker::reference(&m, 32);
    let mut seen = 0;
    bake().preview_layers("idle", Dir8::S, &mut layers, |f, base, layers| {
        seen += 1;
        assert!(!layers.texture.is_empty());
        for (i, &(angle, grid)) in layers.eyes.iter().enumerate() {
            assert!(!layers.ink[i].is_empty());
            for (j, baker) in [bake(), bake().bilinear(0.5), bake().trilinear(0.5)]
                .into_iter()
                .enumerate()
            {
                let mut texels = base.texels.clone();
                for p in &layers.texture {
                    texels[p.index] = p.samples[j][0];
                }
                for &(at, mark) in &layers.ink[i] {
                    texels[at] = mark;
                }
                let drawing = baker.eye_snap(angle, grid == 1.).draw("idle", f, Dir8::S);
                let direct = drawing.bitmap;
                assert_eq!(texels.len(), direct.texels.len());
                for (at, (a, b)) in texels.iter().zip(&direct.texels).enumerate() {
                    assert_eq!(a, b, "pixel {at}, stamp {i}, filter {j}");
                }
            }
        }
    });
    assert!(seen > 0);
}

#[test]
fn game_sprites_match_the_selected_lab_layers() {
    for px in [16, 24, 32] {
        let mut m = plate(Gaze::Scowl, 14., 12., 22., 14., 0.4);
        m.skins[0].grain = Some(content::model::Grain::Scales(0.13));
        let mut layers = art::PreviewLayers {
            filters: vec![Some(if px == 16 { 1. } else { 0. })],
            eyes: vec![(15., 1.)],
            ..Default::default()
        };
        let reference = Baker::reference(&m, px).grain_density(32);
        reference.preview_layers("idle", Dir8::S, &mut layers, |f, base, layers| {
            let mut selected = base.texels.clone();
            assert!(!layers.ink[0].is_empty());
            assert!(!layers.texture.is_empty());
            for p in &layers.texture {
                selected[p.index] = p.samples[0][0];
            }
            for &(i, mark) in &layers.ink[0] {
                selected[i] = mark;
            }
            let game = Baker::new(&m, px).bake("idle", f, Dir8::S);
            assert_eq!(selected.len(), game.texels.len());
            for (i, (actual, expected)) in game.texels.iter().zip(selected).enumerate() {
                assert_eq!(*actual, expected, "sprite size {px}, pixel {i}");
            }
        });
    }
}

/// A child driving a blink must render in the same place as a mark painted
/// directly on the finished head, with only the aperture made smaller.
#[test]
fn eye_socket_follows_the_final_head_before_its_own_snapping() {
    use art::pose::RigSnap;
    use content::model::{Motion, Track};
    let movement = |bone: &str, of, value| Track {
        bone: bone.into(),
        of,
        waves: vec![],
        keys: vec![(0., value)],
    };
    for gaze in [Gaze::Scowl, Gaze::Slit] {
        let mut m = plate(gaze, 8., 8., 0., 0., 0.2);
        m.bones.push(Bone {
            name: "eyes".into(),
            parent: Some("head".into()),
            at: [0.0625, 0., 0.0625],
            ..Default::default()
        });
        let mark = &mut m.marks[0];
        mark.bone = "eyes".into();
        mark.on = Some("head".into());
        mark.at = [0.03125, 0.125, 0.125];
        let clip = m.clips.get_mut("idle").unwrap();
        clip.tracks = vec![
            movement("head", Motion::Turn, [0., 24., 0.]),
            movement("head", Motion::Move, [0.079, 0., -0.02]),
            movement("eyes", Motion::Swell, [0., 0., -0.5]),
        ];
        let mut painted = m.clone();
        let mark = &mut painted.marks[0];
        mark.bone = "head".into();
        mark.on = None;
        mark.at = [0.09375, 0.125, 0.1875];
        mark.shape = Shape::Egg([0.125, 0.02, 0.0625]);
        for (degrees, pixels_on) in [
            (0., None),
            (0., Some(false)),
            (15., Some(true)),
            (45., Some(true)),
            (30., Some(false)),
        ] {
            for (step, grid) in [(0., false), (15., true), (15., false), (0., true)] {
                let draw = |model: &Model| {
                    let b = Baker::new(model, 32)
                        .rig_snap(RigSnap {
                            degrees,
                            pixels: pixels_on,
                        })
                        .eye_snap(step, grid)
                        .bake("idle", 0, Dir8::S);
                    (pixels(&b, 1), pixels(&b, 2))
                };
                let eye = draw(&m);
                assert!(!eye.0.is_empty());
                assert_eq!(
                    eye,
                    draw(&painted),
                    "{gaze:?}, rig {degrees} {pixels_on:?}, eyes {step} {grid}"
                );
            }
        }
    }
}
