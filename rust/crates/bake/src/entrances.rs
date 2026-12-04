//! Port of `demo/src/render/bake/models.ts`, continued: the entrances, NPC figures, sources and the boss
//! (`objectModels` adds them in this order, after the gates; see ./objects.rs).

use std::f64::consts::PI;
use crate::models::{model, o, r};
use crate::objects::{arch, arch_f, door};
use model::{box0, box_, capsule, cone_z, cyl_z, ellip, hash_n, mat, noise3 as n3, p, roof_x, smin, sph, torus_z, Model, MAT};

pub(crate) fn entrances(add: &mut dyn FnMut(&str, Model)) {
    let dark = mat(r::DARK);
    let gold = mat(r::GOLD).id(MAT::GLOSS);
    // entrances
    add("o:ent:house", door(mat(r::WOOD), 0.5, 0.62, vec![p(|x, y, z| sph(x, y, z, 0.6, 0.92, 0.3, 0.03), 2.0)]));
    add(
        "o:ent:shop",
        model(
            vec![mat(r::STONE), mat(r::CAP_GLOW), mat(r::CLOTH), mat(r::CAP_RED), gold.clone()],
            vec![
                p(arch_f(0.62, 0.7, 0.08), 0.0),
                p(|x, y, z| box_(x, y, z, 0.5, 0.86, 0.28, 0.2, 0.05, 0.28, 0.01), 1.0),
                p(|x, y, z| if ((x + 0.1) * 6.0).floor() % 2.0 != 0.0 { box0(x, y, z, 0.5, 0.95, 0.78, 0.48, 0.12, 0.03) } else { 1e9 }, 2.0),
                p(|x, y, z| if ((x + 0.1) * 6.0).floor() % 2.0 != 0.0 { 1e9 } else { box0(x, y, z, 0.5, 0.95, 0.78, 0.48, 0.12, 0.03) }, 3.0),
                p(|x, y, z| sph(x, y, z, 0.62, 0.92, 0.3, 0.03), 4.0),
            ],
            o(0.85, 0.1),
        ),
    );
    add(
        "o:ent:cave",
        model(
            vec![mat(r::ROCK_WARM), dark.clone()],
            vec![
                p(
                    |x, y, z| {
                        let mut dd: f64 = 1e9;
                        for k in 0..7 {
                            let a = PI * (f64::from(k) / 6.0);
                            dd = smin(dd, sph(x, y, z, 0.5 - libm::cos(a) * 0.4, 0.82, libm::sin(a) * 0.55 + 0.05, 0.15 + hash_n(f64::from(k), 1.0, 2.0) * 0.05), 0.08);
                        }
                        dd + (n3(x * 9.0, y * 9.0, z * 9.0, 3.0) - 0.5) * 0.06
                    },
                    0.0,
                ),
                p(|x, y, z| ellip(x, y, z, 0.5, 0.9, 0.0, 0.3, 0.03, 0.55).max(-z), 1.0),
            ],
            o(0.85, 0.15),
        ),
    );
    add("o:ent:dungeon", arch(mat(r::STONE), dark.clone(), 0.96, 1.05));
    add(
        "o:ent:shrine",
        model(
            vec![mat(r::WALL), dark.clone(), gold.clone()],
            vec![
                p(arch_f(0.9, 0.9, 0.1), 0.0),
                p(|x, y, z| box0(x, y, z, 0.5, 0.9, 0.3, 0.22, 0.04, 0.3), 1.0),
                p(|x, y, z| roof_x(x, y, z, 0.0, 1.0, 0.8, 0.2, 0.9, 0.3), 2.0),
            ],
            o(1.25, 0.1),
        ),
    );
    add("o:ent:sanctum", arch(mat(r::HELMET), mat(r::CAP_GLOW).emit([60.0, 140.0, 255.0]), 0.92, 1.0));
    let stairs = |up: bool| {
        model(
            vec![mat(r::STONE), mat(r::DARK)],
            vec![
                p(
                    move |x, y, z| {
                        let mut dd = box0(x, y, z, 0.5, 0.5, -0.02, 0.44, 0.44, 0.02);
                        for k in 0..4 {
                            let k = f64::from(k);
                            let zz = if up { 0.06 + (3.0 - k) * 0.07 } else { -0.08 - k * 0.08 };
                            dd = if up {
                                dd.min(box0(x, y, z, 0.5, 0.2 + k * 0.2, zz / 2.0, 0.36, 0.1, zz.abs() / 2.0))
                            } else {
                                dd.max(-box0(x, y, z, 0.5, 0.2 + k * 0.2, 0.0, 0.36, 0.1, -zz))
                            };
                        }
                        dd
                    },
                    0.0,
                ),
                p(move |x, y, z| if up { 1e9 } else { box0(x, y, z, 0.5, 0.5, -0.45, 0.36, 0.42, 0.02) }, 1.0),
            ],
            o(if up { 0.3 } else { 0.05 }, 0.05).z_min(if up { 0.0 } else { -0.45 }),
        )
    };
    add("o:ent:stairs-down", stairs(false));
    add("o:ent:stairs-up", stairs(true));
    // A low rosette with cupped petals and an open throat to burrow into.
    let mut bloom = vec![
        p(|x, y, z| ellip(x, y, z, 0.5, 0.5, 0.08, 0.46, 0.39, 0.10), 0.0),
        p(|x, y, z| torus_z(x, y, z, 0.5, 0.5, 0.25, 0.14, 0.045), 2.0),
        p(|x, y, z| ellip(x, y, z, 0.5, 0.5, 0.16, 0.14, 0.14, 0.04), 3.0),
    ];
    for petal in 0..7 {
        let angle = f64::from(petal) * 2.0 * PI / 7.0;
        let (sin, cos) = (libm::sin(angle), libm::cos(angle));
        bloom.push(p(move |x, y, z| {
            let along = (x - 0.5) * cos + (y - 0.5) * sin;
            let across = (y - 0.5) * cos - (x - 0.5) * sin;
            ellip(along, across, z - along * 0.35, 0.30, 0.0, 0.13, 0.18, 0.12, 0.085)
        }, 1.0));
    }
    add("o:ent:launch-flower", model(vec![mat(r::LEAF), mat(r::CAP_RED), gold, dark.clone()], bloom, o(0.42, 0.08)));
    add(
        "o:ent:beanstalk",
        model(
            vec![mat(r::LEAF).id(MAT::FOLIAGE).bias(0.4)],
            vec![p(
                |x, y, z| {
                    let mut dd: f64 = 1e9;
                    for k in 0..10 {
                        let (t0, t1) = (f64::from(k) / 10.0, f64::from(k + 1) / 10.0);
                        let pt = |t: f64| (0.5 + libm::cos(t * 9.0) * 0.18, 0.6 + libm::sin(t * 9.0) * 0.12, t * 2.0);
                        let ((ax, ay, az), (bx, by, bz)) = (pt(t0), pt(t1));
                        dd = dd.min(capsule(x, y, z, ax, ay, az, bx, by, bz, 0.09 - t0 * 0.04));
                    }
                    for k in 1..6 {
                        let t = f64::from(k) / 6.0;
                        dd = dd.min(ellip(x, y, z, 0.5 + libm::cos(t * 9.0 + 1.0) * 0.32, 0.6 + libm::sin(t * 9.0 + 1.0) * 0.2, t * 2.0 + 0.05, 0.14, 0.1, 0.04));
                    }
                    dd
                },
                0.0,
            )],
            o(2.1, 0.3),
        ),
    );
    add(
        "o:ent:exit",
        model(
            vec![mat(r::MINT).emit([30.0, 140.0, 90.0]), mat(r::STONE)],
            vec![
                p(|x, y, z| box_(x, y, z, 0.5, 0.55, 0.015, 0.34, 0.3, 0.015, 0.02), 1.0),
                p(|x, y, z| box0(x, y, z, 0.5, 0.55, 0.03, 0.26, 0.22, 0.01).max(-box0(x, y, z, 0.5, 0.55, 0.03, 0.2, 0.16, 0.05)), 0.0),
            ],
            o(0.06, 0.05),
        ),
    );
    // A grotto's hole: a round shaft dropping straight into the dark, ringed by a lip of trodden
    // earth and a few stones; no steps, no door. Nothing of it below the ground may show outside
    // the mouth (the sprite is drawn over the ground, unoccluded), so what lies below is cut to
    // what is seen through the mouth: a ray drops one tile north for every tile down.
    let mouth = |x: f64, y: f64, z: f64| (libm::hypot(x - 0.5, y - z - 0.52) - 0.4) * 0.7;
    add(
        "o:ent:grotto",
        model(
            vec![mat(r::ROCK_WARM), mat(r::STALAG), dark.clone(), mat(r::ROCK)],
            vec![
                p(|x, y, z| (torus_z(x, y, z, 0.5, 0.52, 0.0, 0.44, 0.05) + (n3(x * 11.0, y * 11.0, z * 11.0, 5.0) - 0.5) * 0.04).max(-z), 0.0),
                p(move |x, y, z| cyl_z(x, y, z, 0.5, 0.52, -0.55, -0.01, 0.46).max(-cyl_z(x, y, z, 0.5, 0.52, -0.6, 0.1, 0.4)).max(mouth(x, y, z)), 1.0),
                p(move |x, y, z| cyl_z(x, y, z, 0.5, 0.52, -0.58, -0.5, 0.42).max(mouth(x, y, z)), 2.0),
                p(
                    |x, y, z| {
                        let mut dd: f64 = 1e9;
                        for (k, a) in [0.6, 2.3, 3.9, 5.2].into_iter().enumerate() {
                            let r = 0.5 + hash_n(k as f64, 3.0, 7.0) * 0.04;
                            dd = dd.min(ellip(x, y, z, 0.5 + libm::cos(a) * r, 0.52 + libm::sin(a) * r, 0.02, 0.06, 0.05, 0.04));
                        }
                        dd
                    },
                    3.0,
                ),
            ],
            o(0.06, 0.16).z_min(-0.58),
        ),
    );
    // The pedestal a grotto is left by: a low round dais of two worn tiers, its top pale where the
    // shaft of light from the hole above falls on it.
    add(
        "o:ent:pedestal",
        model(
            vec![mat(r::ROCK), mat(r::STALAG)],
            vec![
                p(|x, y, z| smin(cyl_z(x, y, z, 0.5, 0.55, 0.0, 0.1, 0.42), cyl_z(x, y, z, 0.5, 0.55, 0.0, 0.2, 0.33), 0.03) + (n3(x * 9.0, y * 9.0, z * 9.0, 2.0) - 0.5) * 0.02, 0.0),
                p(|x, y, z| cyl_z(x, y, z, 0.5, 0.55, 0.19, 0.215, 0.29), 1.0),
            ],
            o(0.24, 0.05),
        ),
    );
}

pub(crate) fn figures_and_things(add: &mut dyn FnMut(&str, Model)) {
    let dark = mat(r::DARK);
    for (key, kind) in [("o:npc", content::CreatureId::Npc), ("o:start", content::CreatureId::Hero)] {
        add(key, crate::creatures::creature_model(kind, model::Dir::S, crate::creatures::ClipName::Idle, 0.0, 2.0));
    }
    // sources
    add("o:src:pot", pot());
    add(
        "o:src:grass",
        model(
            vec![mat(r::LEAF).id(MAT::FOLIAGE).bias(1.0)],
            vec![p(
                |x, y, z| {
                    let mut dd: f64 = 1e9;
                    for k in 0..9 {
                        let kf = f64::from(k);
                        dd = dd.min(cone_z(x, y, z, 0.25 + kf % 3.0 * 0.25 + hash_n(kf, 1.0, 9.0) * 0.08, 0.4 + (kf / 3.0).floor() * 0.2, 0.0, 0.3 + hash_n(kf, 2.0, 9.0) * 0.15, 0.05));
                    }
                    dd
                },
                0.0,
            )],
            o(0.5, 0.05),
        ),
    );
    add(
        "o:src:flower",
        model(
            vec![mat(r::LEAF).id(MAT::FOLIAGE), mat(r::PETAL).emit([90.0, 20.0, 60.0]), mat(r::GOLD)],
            vec![
                p(|x, y, z| cyl_z(x, y, z, 0.5, 0.58, 0.0, 0.32, 0.025), 0.0),
                p(
                    |x, y, z| {
                        let mut dd: f64 = 1e9;
                        for k in 0..5 {
                            let a = (f64::from(k) / 5.0) * PI * 2.0;
                            dd = dd.min(sph(x, y, z, 0.5 + libm::cos(a) * 0.1, 0.58 + libm::sin(a) * 0.1, 0.36, 0.075));
                        }
                        dd
                    },
                    1.0,
                ),
                p(|x, y, z| sph(x, y, z, 0.5, 0.58, 0.39, 0.05), 2.0),
            ],
            o(0.48, 0.05),
        ),
    );
    // boss
    add(
        "o:boss",
        model(
            vec![mat(r::BONE), dark, mat(r::RED).emit([255.0, 30.0, 40.0]), mat(r::STALAG)],
            vec![
                p(
                    |x, y, z| {
                        smin(sph(x, y, z, 0.5, 0.56, 0.5, 0.32), box_(x, y, z, 0.5, 0.68, 0.2, 0.18, 0.12, 0.12, 0.04), 0.08).max(-sph(x, y, z, 0.38, 0.86, 0.5, 0.09).min(sph(x, y, z, 0.62, 0.86, 0.5, 0.09)))
                    },
                    0.0,
                ),
                p(|x, y, z| box0(x, y, z, 0.5, 0.8, 0.17, 0.12, 0.01, 0.04), 1.0),
                p(|x, y, z| sph(x, y, z, 0.38, 0.8, 0.5, 0.045).min(sph(x, y, z, 0.62, 0.8, 0.5, 0.045)), 2.0),
                p(|x, y, z| capsule(x, y, z, 0.25, 0.55, 0.65, 0.08, 0.5, 1.0, 0.05).min(capsule(x, y, z, 0.75, 0.55, 0.65, 0.92, 0.5, 1.0, 0.05)), 3.0),
            ],
            o(1.08, 0.15),
        ),
    );
}

/// The same pottery art furnishes rooms and marks renewable sources.
pub(crate) fn pot() -> Model {
    model(
        vec![mat(r::CLAY), mat(r::DARK)],
        vec![
            p(
                |x, y, z| {
                    smin(ellip(x, y, z, 0.5, 0.56, 0.2, 0.22, 0.22, 0.2), cyl_z(x, y, z, 0.5, 0.56, 0.3, 0.46, 0.1), 0.05).max(-cyl_z(x, y, z, 0.5, 0.56, 0.35, 0.6, 0.07))
                },
                0.0,
            ),
            p(|x, y, z| cyl_z(x, y, z, 0.5, 0.56, 0.3, 0.4, 0.07), 1.0),
        ],
        o(0.5, 0.1),
    )
}
