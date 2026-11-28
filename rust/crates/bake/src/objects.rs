//! Port of the objects half of `demo/src/render/bake/models.ts`: chests, gates, entrances, NPCs,
//! sources, the boss, waterfalls, bridge rails, torches, docks and archways.

use crate::models::{model, o, p, r, Part};
use crate::sdf::{box0, box_, capsule, cone_z, cyl_z, ellip, mat, noise3 as n3, smin, sph, torus_z, Mat, Model, Sdf};
use crate::sheet::MAT;
use jsnum::math;
use std::rc::Rc;

pub(crate) fn figure(body: Mat, extra: Vec<Part>, hat: Option<Part>) -> Model {
    let mut parts: Vec<Part> = vec![
        p(|x, y, z| smin(capsule(x, y, z, 0.5, 0.56, 0.08, 0.5, 0.56, 0.34, 0.15), ellip(x, y, z, 0.5, 0.56, 0.05, 0.2, 0.16, 0.08), 0.06), 0.0),
        p(|x, y, z| sph(x, y, z, 0.5, 0.56, 0.58, 0.15), 1.0),
        p(|x, y, z| math::min(sph(x, y, z, 0.45, 0.69, 0.6, 0.025), sph(x, y, z, 0.55, 0.69, 0.6, 0.025)), 2.0),
    ];
    parts.extend(hat);
    parts.extend(extra);
    model(
        vec![body, mat(r::SKIN), mat(r::DARK), mat(r::HELMET).id(MAT::GLOSS), mat(r::WOOD_LIGHT), mat(r::HERO), mat(r::MINT).emit([40.0, 200.0, 140.0])],
        parts,
        o(1.0, 0.15),
    )
}

pub struct ObjSpec {
    pub key: String,
    pub model: Model,
}

/// `(x, z) => distance` of an arch's opening
type Hole = Rc<dyn Fn(f64, f64) -> f64>;

pub(crate) fn hole2(w: f64, h: f64) -> Hole {
    Rc::new(move |x, z| {
        let r = w * 0.3;
        math::min(math::max(math::abs(x - 0.5) - r, math::abs(z - (h - r) / 2.0) - (h - r) / 2.0), math::hypot2(x - 0.5, z - (h - r)) - r)
    })
}

pub(crate) fn arch_f(w: f64, h: f64, t: f64) -> impl Fn(f64, f64, f64) -> f64 + 'static {
    let hole = hole2(w, h);
    move |x, y, z| math::max(box_(x, y, z, 0.5, 0.86, h / 2.0, w / 2.0, t, h / 2.0, 0.02), -math::max(hole(x, z), math::abs(y - 0.86) - t - 0.05))
}

pub(crate) fn arch(frame: Mat, inside: Mat, w: f64, h: f64) -> Model {
    let hole = hole2(w, h);
    model(vec![frame, inside], vec![p(arch_f(w, h, 0.1), 0.0), p(move |x, y, z| math::max(hole(x, z), math::abs(y - 0.9) - 0.03), 1.0)], o(h + 0.05, 0.1))
}

pub(crate) fn door(slab: Mat, w: f64, h: f64, extra: Vec<Part>) -> Model {
    let gold = mat(r::GOLD).id(MAT::GLOSS);
    let mut parts = vec![p(arch_f(w + 0.12, h + 0.06, 0.08), 0.0), p(move |x, y, z| box_(x, y, z, 0.5, 0.86, h * 0.45, w * 0.32, 0.05, h * 0.45, 0.01), 1.0)];
    parts.extend(extra);
    model(vec![mat(r::STONE), slab, gold, mat(r::BONE), mat(r::DARK)], parts, o(h + 0.1, 0.1))
}

fn ring_v(r: f64, t: f64, cz: f64) -> impl Fn(f64, f64, f64) -> f64 + 'static {
    move |x, y, z| math::hypot2(math::hypot2(x - 0.5, z - cz) - r, y - 0.6) - t
}

fn chests(add: &mut dyn FnMut(&str, Model)) {
    let dark = mat(r::DARK);
    let chest_wood = mat(&["#5a2e12", "#844a1c", "#ac6a2a", "#cc8a3c"]).bias(0.3);
    let chest_lid = mat(&["#6e3a16", "#9a5622", "#c27632", "#e09a4a"]).bias(0.6);
    let chest_gold = mat(r::GOLD).id(MAT::GLOSS).emit([90.0, 60.0, 8.0]).bias(0.5);
    // chests
    let chest_body = |x: f64, y: f64, z: f64| box_(x, y, z, 0.5, 0.56, 0.15, 0.3, 0.2, 0.15, 0.025);
    add(
        "o:chest",
        model(
            vec![chest_wood.clone(), chest_lid.clone(), chest_gold],
            vec![
                p(chest_body, 0.0),
                p(|x, y, z| box_(x, y, z, 0.5, 0.56, 0.35, 0.31, 0.21, 0.07, 0.06), 1.0),
                p(|x, y, z| math::min(box0(x, y, z, 0.5, 0.56, 0.28, 0.315, 0.215, 0.02), box0(x, y, z, 0.5, 0.77, 0.24, 0.05, 0.02, 0.06)), 2.0),
            ],
            o(0.5, 0.1),
        ),
    );
    add(
        "o:chest:done",
        model(
            vec![chest_wood, chest_lid, mat(r::GOLD).id(MAT::GLOSS), dark],
            vec![
                p(move |x, y, z| math::max(chest_body(x, y, z), -box0(x, y, z, 0.5, 0.56, 0.3, 0.26, 0.16, 0.1)), 0.0),
                p(|x, y, z| box_(x, y, z, 0.5, 0.33, 0.45, 0.31, 0.04, 0.17, 0.03), 1.0),
                p(|x, y, z| box0(x, y, z, 0.5, 0.56, 0.22, 0.26, 0.16, 0.01), 3.0),
                p(|x, y, z| box0(x, y, z, 0.5, 0.56, 0.29, 0.315, 0.215, 0.012), 2.0),
            ],
            o(0.65, 0.1),
        ),
    );
}

fn outdoor_gates(add: &mut dyn FnMut(&str, Model)) {
    let dark = mat(r::DARK);
    let wood_l = mat(r::WOOD_LIGHT);
    let wood = mat(r::WOOD);
    // gates
    let bush_f = |x: f64, y: f64, z: f64| {
        smin(smin(sph(x, y, z, 0.5, 0.56, 0.3, 0.33), sph(x, y, z, 0.3, 0.6, 0.22, 0.22), 0.1), sph(x, y, z, 0.7, 0.6, 0.22, 0.22), 0.1) + (n3(x * 10.0, y * 10.0, z * 10.0, 5.0) - 0.5) * 0.08
    };
    add(
        "o:gate:bush",
        model(
            vec![mat(r::LEAF).id(MAT::FOLIAGE).bias(0.7), mat(r::BERRY).bias(1.0)],
            vec![
                p(bush_f, 0.0),
                p(|x, y, z| math::min_n(&[sph(x, y, z, 0.36, 0.78, 0.3, 0.045), sph(x, y, z, 0.64, 0.74, 0.42, 0.045), sph(x, y, z, 0.52, 0.66, 0.6, 0.04)]), 1.0),
            ],
            o(0.7, 0.1),
        ),
    );
    add(
        "o:gate:bush:done",
        model(
            vec![mat(r::TRUNK), mat(r::LEAF).id(MAT::FOLIAGE)],
            vec![
                p(|x, y, z| cyl_z(x, y, z, 0.5, 0.58, 0.0, 0.08, 0.1), 0.0),
                p(|x, y, z| math::min_n(&[sph(x, y, z, 0.3, 0.7, 0.02, 0.05), sph(x, y, z, 0.68, 0.45, 0.02, 0.05), sph(x, y, z, 0.62, 0.78, 0.02, 0.04)]), 1.0),
            ],
            o(0.15, 0.05),
        ),
    );
    let boulder_f = |x: f64, y: f64, z: f64| sph(x, y, z, 0.5, 0.56, 0.32, 0.4) + (n3(x * 6.0, y * 6.0, z * 6.0, 9.0) - 0.5) * 0.14;
    add("o:gate:boulder", model(vec![mat(r::ROCK_WARM)], vec![p(boulder_f, 0.0)], o(0.8, 0.15).grain(0.3)));
    add(
        "o:gate:boulder:done",
        model(
            vec![mat(r::ROCK_WARM)],
            vec![p(|x, y, z| math::min_n(&[sph(x, y, z, 0.3, 0.65, 0.03, 0.08), sph(x, y, z, 0.65, 0.5, 0.03, 0.07), sph(x, y, z, 0.6, 0.78, 0.02, 0.06)]), 0.0)],
            o(0.15, 0.05),
        ),
    );
    // cracked: a rubble plate with a dark crack (drawn on the wall face when attached)
    add(
        "o:gate:cracked",
        model(
            vec![mat(r::ROCK), dark.clone()],
            vec![
                p(|x, y, z| box_(x, y, z, 0.5, 0.55, 0.0, 0.38, 0.38, 0.02, 0.01), 0.0),
                p(
                    |x, y, z| {
                        math::min_n(&[
                            capsule(x, y, z, 0.45, 0.2, 0.025, 0.55, 0.45, 0.025, 0.025),
                            capsule(x, y, z, 0.55, 0.45, 0.025, 0.4, 0.65, 0.025, 0.025),
                            capsule(x, y, z, 0.4, 0.65, 0.025, 0.52, 0.88, 0.025, 0.022),
                            capsule(x, y, z, 0.55, 0.45, 0.025, 0.8, 0.5, 0.025, 0.02),
                            capsule(x, y, z, 0.4, 0.65, 0.025, 0.2, 0.7, 0.025, 0.02),
                        ])
                    },
                    1.0,
                ),
            ],
            o(0.06, 0.0),
        ),
    );
    add(
        "o:gate:cracked:done",
        model(
            vec![dark.clone(), mat(r::ROCK)],
            vec![
                p(|x, y, z| ellip(x, y, z, 0.5, 0.55, 0.0, 0.32, 0.3, 0.02), 0.0),
                p(|x, y, z| math::min(sph(x, y, z, 0.2, 0.85, 0.02, 0.06), sph(x, y, z, 0.8, 0.82, 0.02, 0.05)), 1.0),
            ],
            o(0.08, 0.05),
        ),
    );
    add(
        "o:gate:water",
        model(
            vec![mat(r::CYAN).emit([30.0, 110.0, 150.0])],
            vec![p(|x, y, z| math::min(torus_z(x, y, z, 0.5, 0.55, 0.0, 0.32, 0.025), torus_z(x, y, z, 0.5, 0.55, 0.0, 0.16, 0.02)), 0.0)],
            o(0.05, 0.0).outline(0.0),
        ),
    );
    add(
        "o:gate:chasm",
        model(
            vec![dark.clone(), mat(r::ROCK)],
            vec![
                p(|x, y, z| box0(x, y, z, 0.5, 0.5, -0.02, 0.48, 0.46, 0.02), 0.0),
                p(
                    |x, y, z| {
                        math::min_n(&[sph(x, y, z, 0.1, 0.1, 0.0, 0.07), sph(x, y, z, 0.9, 0.15, 0.0, 0.06), sph(x, y, z, 0.85, 0.9, 0.0, 0.07), sph(x, y, z, 0.12, 0.88, 0.0, 0.05)])
                    },
                    1.0,
                ),
            ],
            o(0.08, 0.0),
        ),
    );
    add(
        "o:gate:chasm:done",
        model(
            vec![dark, wood_l, wood],
            vec![
                p(|x, y, z| box0(x, y, z, 0.5, 0.5, -0.02, 0.48, 0.46, 0.02), 0.0),
                p(
                    |x, y, z| {
                        let mut dd = 1e9;
                        for k in 0..4 {
                            dd = math::min(dd, box_(x, y, z, 0.5, 0.12 + f64::from(k) * 0.25, 0.03, 0.2, 0.09, 0.02, 0.01));
                        }
                        dd
                    },
                    1.0,
                ),
                p(|x, y, z| math::min(box0(x, y, z, 0.27, 0.5, 0.04, 0.025, 0.5, 0.025), box0(x, y, z, 0.73, 0.5, 0.04, 0.025, 0.5, 0.025)), 2.0),
            ],
            o(0.1, 0.0),
        ),
    );
}

fn doors(add: &mut dyn FnMut(&str, Model)) {
    let dark = mat(r::DARK);
    let wood = mat(r::WOOD);
    add("o:gate:dark", arch(mat(r::STALAG), dark.clone(), 0.86, 0.95));
    add("o:gate:dark:done", arch(mat(r::STALAG), mat(r::EMBER).emit([120.0, 70.0, 20.0]), 0.86, 0.95));
    let eye_block = |x: f64, y: f64, z: f64| box_(x, y, z, 0.5, 0.56, 0.3, 0.3, 0.3, 0.3, 0.05);
    add(
        "o:gate:eye",
        model(
            vec![mat(r::STONE), mat(r::BONE).bias(1.0), mat(r::EMBER).emit([255.0, 120.0, 20.0])],
            vec![p(eye_block, 0.0), p(|x, y, z| ellip(x, y, z, 0.5, 0.86, 0.34, 0.17, 0.04, 0.1), 1.0), p(|x, y, z| sph(x, y, z, 0.5, 0.89, 0.34, 0.06), 2.0)],
            o(0.65, 0.1),
        ),
    );
    add(
        "o:gate:eye:done",
        model(vec![mat(r::STONE), mat(r::MINT).emit([20.0, 160.0, 90.0])], vec![p(eye_block, 0.0), p(|x, y, z| box0(x, y, z, 0.5, 0.86, 0.32, 0.15, 0.03, 0.02), 1.0)], o(0.65, 0.1)),
    );
    add(
        "o:gate:locked",
        door(
            wood.clone(),
            0.78,
            0.86,
            vec![p(
                |x, y, z| {
                    math::min_n(&[
                        box_(x, y, z, 0.5, 0.9, 0.42, 0.07, 0.02, 0.09, 0.02),
                        box0(x, y, z, 0.5, 0.9, 0.62, 0.26, 0.015, 0.025),
                        box0(x, y, z, 0.5, 0.9, 0.2, 0.26, 0.015, 0.025),
                    ])
                },
                2.0,
            )],
        ),
    );
    add("o:gate:locked:done", arch(mat(r::STONE), dark.clone(), 0.9, 0.92));
    add(
        "o:gate:bossdoor",
        door(
            mat(r::RED),
            0.92,
            1.0,
            vec![
                p(|x, y, z| sph(x, y, z, 0.5, 0.9, 0.58, 0.11), 3.0),
                p(|x, y, z| math::min(box0(x, y, z, 0.5, 0.9, 0.3, 0.32, 0.015, 0.03), box0(x, y, z, 0.5, 0.9, 0.8, 0.28, 0.015, 0.03)), 2.0),
            ],
        ),
    );
    add("o:gate:bossdoor:done", arch(mat(r::RED), dark.clone(), 0.98, 1.0));
    add(
        "o:gate:seal",
        model(
            vec![mat(r::MAGENTA).emit([255.0, 70.0, 230.0]), mat(r::STONE)],
            vec![
                p(
                    |x, y, z| math::min_n(&[ring_v(0.34, 0.035, 0.45)(x, y, z), box0(x, y, z, 0.5, 0.6, 0.45, 0.25, 0.01, 0.025), box0(x, y, z, 0.5, 0.6, 0.45, 0.025, 0.01, 0.25)]),
                    0.0,
                ),
                p(|x, y, z| math::min(box0(x, y, z, 0.12, 0.6, 0.06, 0.08, 0.08, 0.06), box0(x, y, z, 0.88, 0.6, 0.06, 0.08, 0.08, 0.06)), 1.0),
            ],
            o(0.85, 0.1).outline(0.8),
        ),
    );
    add(
        "o:gate:seal:done",
        model(vec![mat(r::STONE)], vec![p(|x, y, z| math::min(box0(x, y, z, 0.12, 0.6, 0.06, 0.08, 0.08, 0.06), box0(x, y, z, 0.88, 0.6, 0.06, 0.08, 0.08, 0.06)), 0.0)], o(0.15, 0.1)),
    );
    add(
        "o:gate:portal",
        model(
            vec![mat(r::VIOLET).emit([180.0, 80.0, 255.0]), mat(r::DARK).emit([40.0, 10.0, 70.0]), mat(r::STONE)],
            vec![
                p(ring_v(0.36, 0.06, 0.5), 0.0),
                p(|x, y, z| if math::hypot2(x - 0.5, z - 0.5) < 0.31 { math::abs(y - 0.6) - 0.01 } else { 1e9 }, 1.0),
                p(|x, y, z| box_(x, y, z, 0.5, 0.6, 0.04, 0.4, 0.12, 0.04, 0.01), 2.0),
            ],
            o(0.95, 0.1),
        ),
    );
    add(
        "o:gate:portal:done",
        model(vec![mat(r::STONE), mat(r::VIOLET)], vec![p(|x, y, z| box_(x, y, z, 0.5, 0.6, 0.04, 0.4, 0.12, 0.04, 0.01), 0.0), p(ring_v(0.36, 0.05, 0.5), 1.0)], o(0.95, 0.1)),
    );
    let spear: Part = p(|x, y, z| math::min(cyl_z(x, y, z, 0.78, 0.6, 0.0, 0.95, 0.02), cone_z(x, y, z, 0.78, 0.6, 0.95, 0.15, 0.05)), 3.0);
    add("o:guard", figure(mat(r::CLOTH).id(MAT::TINT), vec![spear], Some(p(|x, y, z| math::max(sph(x, y, z, 0.5, 0.56, 0.62, 0.17), 0.6 - z), 3.0))));
    add(
        "o:gate:moon",
        door(
            mat(&["#1a2040", "#2a3260", "#3c4888", "#5a68b0"]),
            0.82,
            0.92,
            vec![p(|x, y, z| math::max(sph(x, y, z, 0.5, 0.9, 0.55, 0.13), -sph(x, y, z, 0.56, 0.86, 0.6, 0.11)), 2.0)],
        ),
    );
    add("o:gate:moon:done", arch(mat(r::STONE), mat(&["#202a50", "#3a4a80"]).emit([40.0, 60.0, 120.0]), 0.9, 0.92));
    add(
        "o:gate:sun",
        door(
            mat(&["#5a3a10", "#8a5a18", "#b07a22", "#d09a30"]),
            0.82,
            0.92,
            vec![p(
                |x, y, z| {
                    let mut d = sph(x, y, z, 0.5, 0.9, 0.55, 0.09);
                    for k in 0..8 {
                        let a = (f64::from(k) / 8.0) * math::PI * 2.0;
                        d = math::min(
                            d,
                            capsule(x, y, z, 0.5 + math::cos(a) * 0.12, 0.9, 0.55 + math::sin(a) * 0.12, 0.5 + math::cos(a) * 0.19, 0.9, 0.55 + math::sin(a) * 0.19, 0.02),
                        );
                    }
                    d
                },
                2.0,
            )],
        ),
    );
    add("o:gate:sun:done", arch(mat(r::STONE), mat(&["#6a4a10", "#a07a20"]).emit([120.0, 90.0, 30.0]), 0.9, 0.92));
    add(
        "o:gate:foes",
        door(
            wood,
            0.82,
            0.92,
            vec![
                p(
                    |x, y, z| {
                        let mut d = 1e9;
                        for k in 0..5 {
                            d = math::min(d, box0(x, y, z, 0.22 + f64::from(k) * 0.14, 0.92, 0.42, 0.018, 0.02, 0.42));
                        }
                        d
                    },
                    2.0,
                ),
                p(|x, y, z| sph(x, y, z, 0.5, 0.95, 0.68, 0.1), 3.0),
            ],
        ),
    );
    add("o:gate:foes:done", arch(mat(r::STONE), dark, 0.9, 0.92));
    // ledge chevrons (flat, glowing) per direction
    for dir in ['n', 'e', 's', 'w'] {
        let rot = move |x: f64, y: f64| -> (f64, f64) {
            let (u, v) = (x - 0.5, y - 0.5);
            match dir {
                's' => (u, v),
                'n' => (-u, -v),
                'e' => (v, -u),
                _ => (-v, u),
            }
        };
        add(
            &format!("o:ledge:{dir}"),
            model(
                vec![mat(r::GOLD).emit([200.0, 150.0, 30.0])],
                vec![p(
                    move |x, y, z| {
                        let (u, v) = rot(x, y);
                        let mut dd = 1e9;
                        for off in [-0.16, 0.12] {
                            let a = math::abs(u) * 0.8 + (off - v);
                            dd = math::min(dd, math::max_n(&[math::abs(a) - 0.05, math::abs(u) - 0.25, math::abs(z) - 0.02]));
                        }
                        dd
                    },
                    0.0,
                )],
                o(0.04, 0.0).outline(0.0),
            ),
        );
    }
}

pub fn object_models() -> Vec<ObjSpec> {
    let mut l: Vec<ObjSpec> = Vec::new();
    {
        let mut add = |key: &str, m: Model| l.push(ObjSpec { key: key.to_owned(), model: m });
        chests(&mut add);
        outdoor_gates(&mut add);
        doors(&mut add);
        crate::entrances::entrances(&mut add);
        crate::entrances::figures_and_things(&mut add);
        crate::fixtures::fixtures(&mut add);
    }
    // side-on variants for doors in north-south walls: the face-on model rotated a quarter turn and
    // mirrored through its door plane, so both faces carry the leaf, sigil, keyhole or bars
    let starts = |k: &str, of: &[&str]| of.iter().any(|q| k.starts_with(q));
    let plane = |k: &str| -> Option<f64> {
        if starts(k, &["o:gate:seal", "o:gate:portal"]) {
            Some(0.6)
        } else if k.starts_with("o:arch:") {
            Some(0.5)
        } else if starts(
            k,
            &[
                "o:gate:locked",
                "o:gate:bossdoor",
                "o:gate:moon",
                "o:gate:sun",
                "o:gate:foes",
                "o:gate:dark",
                "o:gate:eye",
                "o:gate:chasm",
                "o:ent:house",
                "o:ent:shop",
                "o:ent:dungeon",
                "o:ent:sanctum",
                "o:ent:cave",
                "o:ent:shrine",
            ],
        ) {
            Some(0.86)
        } else {
            None
        }
    };
    let n = l.len();
    for i in 0..n {
        let Some(pl) = plane(&l[i].key) else { continue };
        let key = l[i].key.clone();
        // an opened door seen edge-on: only the two jambs remain, the gap between them is clear floor
        let opened = ["o:gate:locked:done", "o:gate:bossdoor:done", "o:gate:moon:done", "o:gate:sun:done", "o:gate:foes:done", "o:gate:dark:done"].contains(&key.as_str());
        let m = if opened { jambs(if key.contains("bossdoor") { 1.0 } else { 0.9 }) } else { side_of(&l[i].model, pl) };
        l.push(ObjSpec { key: key + ":side", model: m });
    }
    l
}

fn jambs(h: f64) -> Model {
    model(
        vec![mat(&["#3e3a46", "#615d6c", "#8b8797", "#b9b5c3"]).bias(0.3)],
        vec![p(move |x, y, z| math::min(box_(x, y, z, 0.5, 0.09, h / 2.0, 0.11, 0.09, h / 2.0, 0.02), box_(x, y, z, 0.5, 0.91, h / 2.0, 0.11, 0.09, h / 2.0, 0.02)), 0.0)],
        o(h + 0.05, 0.1),
    )
}

/// rotate a face-on model a quarter turn about the tile centre, mirrored through its door plane `p0`
fn side_of(m: &Model, p0: f64) -> Model {
    // x is squashed 0.45x so the edge-on door is ~2.2x thicker than its face-on leaf: it must read at 2x zoom
    let map = move |x: f64, y: f64| (y, p0 + math::abs(x - 0.5) * 0.45);
    let (sdf, mt): (Sdf, Sdf) = (m.sdf.clone(), m.mat.clone());
    Model {
        pad_x: Some(math::max(m.pad_x.unwrap_or(0.25), 0.1)),
        sdf: Rc::new(move |x, y, z| {
            let (u, v) = map(x, y);
            sdf(u, v, z)
        }),
        mat: Rc::new(move |x, y, z| {
            let (u, v) = map(x, y);
            mt(u, v, z)
        }),
        ..m.clone()
    }
}
