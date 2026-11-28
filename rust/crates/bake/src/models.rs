//! Port of `demo/src/render/bake/models.ts` (the deco props and building pieces; the objects are in
//! ./objects.rs).
//!
//! One small 3D model definition per asset. Each returns a Model (SDF + material ramps) that
//! ./sdf.rs renders into a pixel sprite. To improve an asset, edit its definition here, or replace
//! the whole sheet with real pre-rendered sprites (see ./sheet.rs).

use crate::sdf::{box_, capsule, cone_z, cyl_z, ellip, hash_n, mat, noise3 as n3, smin, sph, Mat, Model, Sdf};
use crate::sheet::MAT;
use content::{prop, PROP_IDS};
use jsnum::{math, rem};
use std::rc::Rc;

pub(crate) type Part = (Sdf, f64);

/// `[f, m]`: a part
pub(crate) fn p(f: impl Fn(f64, f64, f64) -> f64 + 'static, m: f64) -> Part {
    (Rc::new(f), m)
}

/// The fields of `Partial<Model> & { zMax }` a model is given.
#[derive(Clone, Copy, Default)]
pub(crate) struct O {
    pub z_max: f64,
    pub pad_x: Option<f64>,
    pub fh: Option<f64>,
    pub z_min: Option<f64>,
    pub outline: Option<f64>,
    pub grain: Option<f64>,
}

/// `{ zMax, padX }`
pub(crate) fn o(z_max: f64, pad_x: f64) -> O {
    O { z_max, pad_x: Some(pad_x), ..O::default() }
}

impl O {
    pub fn outline(mut self, v: f64) -> Self {
        self.outline = Some(v);
        self
    }
    pub fn grain(mut self, v: f64) -> Self {
        self.grain = Some(v);
        self
    }
    pub fn fh(mut self, v: f64) -> Self {
        self.fh = Some(v);
        self
    }
    pub fn z_min(mut self, v: f64) -> Self {
        self.z_min = Some(v);
        self
    }
}

pub(crate) fn model(mats: Vec<Mat>, parts: Vec<Part>, o: O) -> Model {
    let parts = Rc::new(parts);
    let ps = parts.clone();
    Model {
        fw: None,
        fh: o.fh,
        pad_x: o.pad_x,
        z_max: o.z_max,
        z_min: o.z_min,
        outline: o.outline,
        grain: o.grain,
        mats,
        sdf: Rc::new(move |x, y, z| {
            let mut d = 1e9;
            for k in 0..ps.len() {
                let v = (ps[k].0)(x, y, z);
                if v < d {
                    d = v;
                }
            }
            d
        }),
        mat: Rc::new(move |x, y, z| {
            let (mut d, mut m) = (1e9, 0.0);
            for k in 0..parts.len() {
                let v = (parts[k].0)(x, y, z);
                if v < d {
                    d = v;
                    m = parts[k].1;
                }
            }
            m
        }),
    }
}

// ---------------------------------------------------------------- ramps
#[allow(dead_code)]
pub(crate) mod r {
    pub const LEAF: &[&str] = &["#10301e", "#19482a", "#276333", "#3b823e", "#5ea448"];
    pub const LEAF_DARK: &[&str] = &["#0b2621", "#123a2f", "#1b5240", "#286a4c"];
    pub const AUTUMN: &[&str] = &["#3e130a", "#66240e", "#8f3a12", "#b45a1e", "#cc7e2e"];
    pub const GOLDEN: &[&str] = &["#3a2a0b", "#614910", "#8a6e16", "#ad9224"];
    pub const PINE: &[&str] = &["#0a2220", "#103630", "#184e3f", "#25684f"];
    pub const TRUNK: &[&str] = &["#20130b", "#352113", "#4d321c"];
    pub const BARK: &[&str] = &["#2c2622", "#433a33", "#5d5249", "#7a6d62"];
    pub const ROCK: &[&str] = &["#211f28", "#33303c", "#4a4655", "#645f72"];
    pub const ROCK_WARM: &[&str] = &["#2a221e", "#40342c", "#5a4a3e", "#776352"];
    pub const SNOW: &[&str] = &["#9fb6d8", "#cddcef", "#f2f7ff"];
    pub const CACTUS: &[&str] = &["#103522", "#1a5532", "#297543", "#449a54"];
    pub const CYAN: &[&str] = &["#0a4566", "#167fae", "#43c9ef", "#c4f6ff"];
    pub const MAGENTA: &[&str] = &["#470a57", "#86199d", "#cc47de", "#f6c6ff"];
    pub const CAP_RED: &[&str] = &["#530d10", "#931c19", "#d13629", "#ef6a50"];
    pub const CAP_GLOW: &[&str] = &["#08365a", "#16679a", "#35ace0", "#9ae2ff"];
    pub const STEM: &[&str] = &["#7a6c5c", "#b3a38c", "#e2d6c0"];
    pub const STONE: &[&str] = &["#3e3a46", "#615d6c", "#8b8797", "#b9b5c3"];
    pub const REED: &[&str] = &["#253512", "#39541b", "#557528"];
    pub const CATTAIL: &[&str] = &["#331a0c", "#542d14"];
    pub const STALAG: &[&str] = &["#1b1626", "#2b233c", "#433856", "#5c4e75"];
    pub const WALL: &[&str] = &["#5c4c3c", "#8c765a", "#b8a17d", "#d8c39d"];
    pub const TIMBER: &[&str] = &["#241509", "#3a2412"];
    pub const ROOF: &[&str] = &["#2a0c0c", "#461512", "#661f18", "#86301f"];
    pub const GLASS: &[&str] = &["#ffb040", "#ffd27a"];
    pub const WOOD: &[&str] = &["#2c190c", "#462a14", "#64401f", "#83582c"];
    pub const WOOD_LIGHT: &[&str] = &["#4a2c14", "#6e4320", "#93602e", "#b47c3e"];
    pub const GOLD: &[&str] = &["#6a4208", "#a8700e", "#e0aa22", "#ffe07a"];
    pub const DARK: &[&str] = &["#030205", "#08060c"];
    pub const BONE: &[&str] = &["#6e6456", "#a89c88", "#dcd2bf", "#f6efe0"];
    pub const SKIN: &[&str] = &["#8a5a44", "#c08866", "#e8b892"];
    pub const CLOTH: &[&str] = &["#7c7c84", "#a6a6ae", "#d0d0d8", "#f2f2f6"];
    pub const HELMET: &[&str] = &["#3a4050", "#626b80", "#9aa3b8", "#d4dae6"];
    pub const CLAY: &[&str] = &["#4a2414", "#72381c", "#9a5228", "#c07038"];
    pub const BERRY: &[&str] = &["#6a0a1c", "#c01a3a", "#ff4a6a"];
    pub const PETAL: &[&str] = &["#7a1a5a", "#c43a8a", "#ff7ac8"];
    pub const MINT: &[&str] = &["#0e5a44", "#1a9a72", "#5ae0b0"];
    pub const HERO: &[&str] = &["#0e3a1c", "#1a6430", "#2c8e44", "#48b05a"];
    pub const VIOLET: &[&str] = &["#2a0a4a", "#5a1a8a", "#9a4ae0", "#d8a8ff"];
    pub const RED: &[&str] = &["#3a0610", "#6e0c1c", "#a8162a", "#d83040"];
    pub const EMBER: &[&str] = &["#ff9a2a", "#ffd070"];
}

// ---------------------------------------------------------------- deco
/// colours of crystal light (content/props.ts)
pub use content::CRYSTAL_LIGHT;

/// What a prop model is made from: d the prop, v the variant, the extra looks, s its noise seed.
pub(crate) struct DecoArgs {
    d: f64,
    v: f64,
    snow: bool,
    glow: bool,
    s: f64,
}

impl DecoArgs {
    /// its jitter
    fn j(&self, k: f64) -> f64 {
        hash_n(self.v, k, self.d) - 0.5
    }
}

type DecoModel = fn(&DecoArgs) -> Model;

/// The prop models by name (content/props.ts names a prop's model).
const DECO_MODELS: &[(&str, DecoModel)] = &[
    ("tree", tree),
    ("pine", pine),
    ("palm", palm),
    ("deadtree", deadtree),
    ("rock", rock),
    ("tuft", tuft),
    ("flower", flower),
    ("cactus", cactus),
    ("crystal", crystal),
    ("mushroom", mushroom),
    ("pillar", pillar),
    ("reed", reed),
    ("stalag", stalag),
];

fn tree(a: &DecoArgs) -> Model {
    let (d, v, s) = (a.d, a.v, a.s);
    let ramp = if v == 3.0 { r::AUTUMN } else if v == 4.0 { r::GOLDEN } else if v == 2.0 { r::LEAF_DARK } else { r::LEAF };
    let (ox, oy, sc) = (a.j(1.0) * 0.08, a.j(2.0) * 0.06, 0.9 + hash_n(v, 3.0, d) * 0.2);
    let blobs: [[f64; 4]; 5] = [[0.5, 0.56, 0.78, 0.34], [0.3, 0.62, 0.64, 0.24], [0.7, 0.62, 0.66, 0.24], [0.48, 0.48, 1.0, 0.23], [0.62, 0.5, 0.86, 0.2]];
    let fol = move |x: f64, y: f64, z: f64| {
        let mut dd = 1e9;
        for [bx, by, bz, br] in blobs {
            dd = smin(dd, sph(x, y, z, bx + ox, by + oy, bz * sc, br * sc), 0.12);
        }
        dd + (n3(x * 9.0, y * 9.0, z * 9.0, s) - 0.5) * 0.07
    };
    model(vec![mat(r::TRUNK), mat(ramp).id(MAT::FOLIAGE)], vec![p(|x, y, z| cyl_z(x, y, z, 0.5, 0.62, 0.0, 0.6, 0.07), 0.0), p(fol, 1.0)], o(1.3 * sc, 0.25))
}

fn pine(a: &DecoArgs) -> Model {
    let (d, v, s) = (a.d, a.v, a.s);
    let sc = 0.9 + hash_n(v, 4.0, d) * 0.25;
    let tiers: [[f64; 3]; 3] = [[0.18, 0.6, 0.38], [0.48, 0.52, 0.3], [0.76, 0.46, 0.21]];
    let fol = Rc::new(move |x: f64, y: f64, z: f64| {
        let mut dd = 1e9;
        for [z0, h, r] in tiers {
            dd = math::min(dd, cone_z(x, y, z, 0.5, 0.56, z0 * sc, h * sc, r));
        }
        dd + (n3(x * 12.0, y * 12.0, z * 12.0, s) - 0.5) * 0.04
    });
    let f1 = fol.clone();
    let mut parts = vec![p(|x, y, z| cyl_z(x, y, z, 0.5, 0.58, 0.0, 0.3, 0.06), 0.0), p(move |x, y, z| f1(x, y, z), 1.0)];
    if a.snow {
        parts.push(p(move |x, y, z| fol(x, y, z - 0.035) + if n3(x * 10.0, y * 10.0, z * 10.0, s + 1.0) > 0.5 { 0.0 } else { 0.05 }, 2.0));
    }
    model(vec![mat(r::TRUNK), mat(r::PINE).id(MAT::FOLIAGE), mat(r::SNOW)], parts, o(1.3 * sc, 0.15))
}

fn palm(a: &DecoArgs) -> Model {
    let v = a.v;
    let (tx, ty, tz) = (0.5 + a.j(1.0) * 0.1, 0.5, 1.05);
    let mut parts: Vec<Part> = vec![p(
        move |x, y, z| smin(capsule(x, y, z, 0.42, 0.62, 0.0, 0.52, 0.58, 0.55, 0.065), capsule(x, y, z, 0.52, 0.58, 0.55, tx, ty, tz, 0.055), 0.05),
        0.0,
    )];
    for k in 0..6 {
        let an = (f64::from(k) / 6.0) * math::PI * 2.0 + v;
        let (ex, ey, ez) = (tx + math::cos(an) * 0.42, ty + math::sin(an) * 0.34, tz - 0.22);
        parts.push(p(
            move |x, y, z| {
                smin(
                    capsule(x, y, z, tx, ty, tz, (tx + ex) / 2.0, (ty + ey) / 2.0, tz + 0.04, 0.05),
                    capsule(x, y, z, (tx + ex) / 2.0, (ty + ey) / 2.0, tz + 0.04, ex, ey, ez, 0.04),
                    0.03,
                )
            },
            1.0,
        ));
    }
    model(vec![mat(r::BARK), mat(r::LEAF).id(MAT::FOLIAGE).bias(0.5)], parts, o(1.25, 0.4))
}

fn deadtree(_a: &DecoArgs) -> Model {
    model(
        vec![mat(r::BARK)],
        vec![p(
            |x, y, z| {
                math::min_n(&[
                    capsule(x, y, z, 0.5, 0.6, 0.0, 0.52, 0.56, 0.75, 0.07),
                    capsule(x, y, z, 0.51, 0.57, 0.45, 0.25, 0.55, 0.85, 0.035),
                    capsule(x, y, z, 0.52, 0.56, 0.6, 0.78, 0.52, 0.95, 0.03),
                    capsule(x, y, z, 0.52, 0.56, 0.75, 0.56, 0.5, 1.1, 0.025),
                ])
            },
            0.0,
        )],
        o(1.15, 0.2),
    )
}

fn rock(a: &DecoArgs) -> Model {
    let (s, sc) = (a.s, 0.8 + hash_n(a.v, 5.0, a.d) * 0.35);
    model(
        vec![mat(if a.glow { r::STALAG } else { r::ROCK })],
        vec![p(move |x, y, z| ellip(x, y, z, 0.5, 0.58, 0.08, 0.36 * sc, 0.3 * sc, 0.28 * sc) + (n3(x * 7.0, y * 7.0, z * 7.0, s) - 0.5) * 0.12, 0.0)],
        o(0.4 * sc, 0.1).grain(0.3),
    )
}

fn tuft(a: &DecoArgs) -> Model {
    let v = a.v;
    let mut blades: Vec<[f64; 3]> = Vec::new();
    for k in 0..7 {
        let k = f64::from(k);
        blades.push([0.3 + hash_n(v, k, 1.0) * 0.4, 0.45 + hash_n(v, k, 2.0) * 0.35, 0.16 + hash_n(v, k, 3.0) * 0.14]);
    }
    model(
        vec![mat(r::LEAF).id(MAT::FOLIAGE).bias(0.6)],
        vec![p(
            move |x, y, z| {
                let mut dd = 1e9;
                for &[bx, by, h] in &blades {
                    dd = math::min(dd, cone_z(x, y, z, bx, by, 0.0, h, 0.035));
                }
                dd
            },
            0.0,
        )],
        o(0.32, 0.05).outline(0.75),
    )
}

fn flower(a: &DecoArgs) -> Model {
    let v = a.v;
    let ramps = [r::PETAL, r::BERRY, r::GOLD, r::CLOTH, r::VIOLET];
    let ramp = ramps[rem(v, ramps.len() as f64) as usize];
    let mut fl: Vec<[f64; 2]> = Vec::new();
    for k in 0..5 {
        let k = f64::from(k);
        fl.push([0.2 + hash_n(v, k, 4.0) * 0.6, 0.3 + hash_n(v, k, 5.0) * 0.55]);
    }
    let fl = Rc::new(fl);
    let f2 = fl.clone();
    model(
        vec![mat(r::LEAF).id(MAT::FOLIAGE), mat(ramp).bias(0.6)],
        vec![
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[fx, fy] in fl.iter() {
                        dd = math::min(dd, cyl_z(x, y, z, fx, fy, 0.0, 0.1, 0.018));
                    }
                    dd
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[fx, fy] in f2.iter() {
                        dd = math::min(dd, sph(x, y, z, fx, fy, 0.13, 0.065));
                    }
                    dd
                },
                1.0,
            ),
        ],
        o(0.22, 0.05).outline(0.7),
    )
}

fn cactus(_a: &DecoArgs) -> Model {
    model(
        vec![mat(r::CACTUS), mat(r::PETAL)],
        vec![
            p(
                |x, y, z| {
                    math::min_n(&[
                        capsule(x, y, z, 0.5, 0.56, 0.0, 0.5, 0.56, 0.78, 0.11),
                        smin(capsule(x, y, z, 0.5, 0.56, 0.38, 0.26, 0.56, 0.4, 0.065), capsule(x, y, z, 0.26, 0.56, 0.4, 0.26, 0.56, 0.62, 0.065), 0.05),
                        smin(capsule(x, y, z, 0.5, 0.56, 0.5, 0.74, 0.56, 0.52, 0.06), capsule(x, y, z, 0.74, 0.56, 0.52, 0.74, 0.56, 0.7, 0.06), 0.05),
                    ])
                },
                0.0,
            ),
            p(|x, y, z| sph(x, y, z, 0.5, 0.56, 0.9, 0.05), 1.0),
        ],
        o(0.98, 0.1),
    )
}

fn crystal(a: &DecoArgs) -> Model {
    let odd = rem(a.v, 2.0) != 0.0;
    let ramp = if odd { r::MAGENTA } else { r::CYAN };
    let em = if odd { [150.0, 40.0, 170.0] } else { [30.0, 130.0, 180.0] };
    let sh: [[f64; 4]; 4] = [[0.5, 0.56, 0.78, 0.15], [0.31, 0.62, 0.48, 0.1], [0.68, 0.5, 0.55, 0.11], [0.56, 0.7, 0.3, 0.08]];
    model(
        vec![mat(ramp).id(MAT::GLOSS).emit(em).bias(0.4)],
        vec![p(
            move |x, y, z| {
                let mut dd = 1e9;
                for [cx, cy, h, r] in sh {
                    dd = math::min(dd, cone_z(x, y, z, cx, cy, 0.0, h, r));
                }
                dd
            },
            0.0,
        )],
        o(0.8, 0.1).grain(0.2),
    )
}

fn mushroom(a: &DecoArgs) -> Model {
    let all: [[f64; 3]; 3] = [[0.42, 0.55, 1.0], [0.66, 0.66, 0.65], [0.3, 0.72, 0.5]];
    let caps: Rc<Vec<[f64; 3]>> = Rc::new(all[..(1.0 + rem(a.v, 3.0)) as usize].to_vec());
    let c2 = caps.clone();
    let cap = if a.glow { mat(r::CAP_GLOW).emit([20.0, 110.0, 200.0]).id(MAT::GLOSS) } else { mat(r::CAP_RED) };
    model(
        vec![mat(r::STEM), cap],
        vec![
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[cx, cy, k] in caps.iter() {
                        dd = math::min(dd, cyl_z(x, y, z, cx, cy, 0.0, 0.22 * k, 0.045 * k));
                    }
                    dd
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[cx, cy, k] in c2.iter() {
                        dd = math::min(dd, math::max(ellip(x, y, z, cx, cy, 0.2 * k, 0.17 * k, 0.17 * k, 0.12 * k), 0.2 * k - z));
                    }
                    dd
                },
                1.0,
            ),
        ],
        o(0.36, 0.1),
    )
}

fn pillar(_a: &DecoArgs) -> Model {
    model(
        vec![mat(r::STONE)],
        vec![p(
            |x, y, z| {
                math::min_n(&[
                    cyl_z(x, y, z, 0.5, 0.56, 0.0, 1.25, 0.19) + math::max(0.0, math::cos(math::atan2(y - 0.56, x - 0.5) * 8.0)) * 0.015,
                    box_(x, y, z, 0.5, 0.56, 0.06, 0.28, 0.28, 0.06, 0.01),
                    box_(x, y, z, 0.5, 0.56, 1.3, 0.28, 0.28, 0.07, 0.01),
                ])
            },
            0.0,
        )],
        o(1.4, 0.1).grain(0.3),
    )
}

fn reed(a: &DecoArgs) -> Model {
    let v = a.v;
    let mut rs: Vec<[f64; 3]> = Vec::new();
    for k in 0..6 {
        let k = f64::from(k);
        rs.push([0.2 + hash_n(v, k, 6.0) * 0.6, 0.4 + hash_n(v, k, 7.0) * 0.45, 0.3 + hash_n(v, k, 8.0) * 0.35]);
    }
    let rs = Rc::new(rs);
    let r2 = rs.clone();
    model(
        vec![mat(r::REED).id(MAT::FOLIAGE), mat(r::CATTAIL)],
        vec![
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[rx, ry, h] in rs.iter() {
                        dd = math::min(dd, cyl_z(x, y, z, rx, ry, 0.0, h, 0.018));
                    }
                    dd
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let mut dd = 1e9;
                    for &[rx, ry, h] in r2.iter() {
                        if h > 0.45 {
                            dd = math::min(dd, capsule(x, y, z, rx, ry, h - 0.12, rx, ry, h - 0.02, 0.035));
                        }
                    }
                    dd
                },
                1.0,
            ),
        ],
        o(0.7, 0.05).outline(0.7),
    )
}

fn stalag(a: &DecoArgs) -> Model {
    let (s, j3, j4) = (a.s, a.j(3.0), a.j(4.0));
    model(
        vec![mat(r::STALAG)],
        vec![p(
            move |x, y, z| {
                math::min(cone_z(x, y, z, 0.5, 0.58, 0.0, 0.95 + j3 * 0.2, 0.22), cone_z(x, y, z, 0.3 + j4 * 0.1, 0.7, 0.0, 0.45, 0.12))
                    + (n3(x * 10.0, y * 10.0, z * 10.0, s) - 0.5) * 0.03
            },
            0.0,
        )],
        o(1.1, 0.1),
    )
}

/// The model of prop d, variant v, with the extra looks asked for (`opt.snow`, `opt.glow`); None for a
/// prop without a model.
pub fn deco_model(d: u8, v: f64, snow: bool, glow: bool) -> Option<Model> {
    let df = f64::from(d);
    let s = v * 13.0 + df * 7.0;
    let name = prop(d).and_then(|p| p.model)?;
    let make = DECO_MODELS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)?;
    Some(make(&DecoArgs { d: df, v, snow, glow, s }))
}

/// Modular building pieces: one per footprint tile, chosen by which of its 4 neighbours are also part
/// of the building (mask bits N=1 E=2 S=4 W=8). Walls stand on exposed sides; the roof is a hip roof
/// whose height grows with the distance from the nearest exposed edge, so rectangles, L and T shapes
/// all get continuous roofs with ridges, hips and valleys. The roof is MAT.TINT (style colour per
/// instance); `wall` picks plaster+timber or stone.
pub const WALL_KINDS: [&str; 2] = ["plaster", "stone"];

pub fn house_piece(mask: u32, floors: u32, wall: &str) -> Model {
    // Every dimension is a whole number of source pixels (1/16 tile) so edges land on pixel boundaries;
    // roof pitch 1:1 in ground units gives clean 1:2 / 2:1 steps in this projection.
    let px = 1.0 / 16.0;
    let (ex_n, ex_e, ex_s, ex_w) = (mask & 1 == 0, mask & 2 == 0, mask & 4 == 0, mask & 8 == 0);
    let inset = px;
    let wall_h = (if floors >= 2 { 16.0 } else { 10.0 }) * px;
    let max_rise = 7.0 * px;
    let x0 = if ex_w { inset } else { -px };
    let x1 = if ex_e { 1.0 - inset } else { 1.0 + px };
    let y0 = if ex_n { inset } else { -px };
    let y1 = if ex_s { 1.0 - inset } else { 1.0 + px };
    let rx0 = if ex_w { 0.0 } else { -px };
    let rx1 = if ex_e { 1.0 } else { 1.0 + px };
    let ry0 = if ex_n { 0.0 } else { -px };
    let ry1 = if ex_s { 1.0 } else { 1.0 + px };
    let d_edge = move |x: f64, y: f64| math::min_n(&[if ex_w { x - rx0 } else { 9.0 }, if ex_e { rx1 - x } else { 9.0 }, if ex_n { y - ry0 } else { 9.0 }, if ex_s { ry1 - y } else { 9.0 }]);
    let roof_h = move |x: f64, y: f64| wall_h + math::min(max_rise, d_edge(x, y));
    let rect_d = |x: f64, y: f64, ax: f64, bx: f64, ay: f64, by: f64| math::max_n(&[ax - x, x - bx, ay - y, y - by]);
    // box given by pixel edges (ground x0..x1, y0..y1, height z0..z1, all in px)
    let pbox = move |x: f64, y: f64, z: f64, ax: f64, bx: f64, ay: f64, by: f64, az: f64, bz: f64| {
        math::max_n(&[ax * px - x, x - bx * px, ay * px - y, y - by * px, az * px - z, z - bz * px])
    };
    let wall_m = if wall == "stone" { mat(&["#3c3844", "#57525f", "#76707e", "#958e9c"]).bias(0.3) } else { mat(&["#6a5a44", "#9a8466", "#c8b08a", "#e2cfa6"]).bias(0.3) };
    let mut parts: Vec<Part> = vec![
        p(move |x, y, z| math::max_n(&[rect_d(x, y, x0, x1, y0, y1), z - wall_h, -z]), 0.0),
        // hip roof as a height field; 0.7 keeps the SDF conservative on the 1:1 slopes
        p(move |x, y, z| math::max_n(&[rect_d(x, y, rx0, rx1, ry0, ry1), (z - roof_h(x, y)) * 0.7, wall_h - px - z]), 1.0),
    ];
    let w = math::round(wall_h * 16.0);
    if wall == "plaster" && ex_s {
        // timber frame: eave beam and corner posts, each exactly 1 px
        parts.push(p(
            move |x, y, z| {
                let mut d = pbox(x, y, z, if ex_w { 1.0 } else { -1.0 }, if ex_e { 15.0 } else { 17.0 }, 14.5, 16.0, w - 2.0, w - 1.0);
                if ex_w {
                    d = math::min(d, pbox(x, y, z, 1.0, 2.0, 14.5, 16.0, 0.0, w));
                }
                if ex_e {
                    d = math::min(d, pbox(x, y, z, 14.0, 15.0, 14.5, 16.0, 0.0, w));
                }
                d
            },
            2.0,
        ));
    }
    if ex_s {
        // windows on the south face (lit at night through the instance emissive scale)
        parts.push(p(
            move |x, y, z| {
                let zb = if floors >= 2 { 9.0 } else { 3.0 };
                let mut d = math::min(pbox(x, y, z, 3.0, 6.0, 14.5, 15.6, zb, zb + 3.0), pbox(x, y, z, 10.0, 13.0, 14.5, 15.6, zb, zb + 3.0));
                if floors >= 2 {
                    d = math::min_n(&[d, pbox(x, y, z, 3.0, 6.0, 14.5, 15.6, 3.0, 6.0), pbox(x, y, z, 10.0, 13.0, 14.5, 15.6, 3.0, 6.0)]);
                }
                d
            },
            3.0,
        ));
    }
    model(
        vec![
            wall_m,
            mat(&["#5a5a5a", "#828282", "#ababab", "#d2d2d2"]).id(MAT::TINT).bias(0.2),
            mat(&["#24160a", "#3a2412"]),
            mat(&["#ffb040", "#ffd27a"]).emit([255.0, 165.0, 60.0]),
        ],
        parts,
        o(wall_h + max_rise + px, 1.0 / 16.0).outline(0.0).grain(0.25),
    )
}

/// roof colour per structure style (unknown styles hash into ROOF_COLORS)
pub const ROOF_COLORS: &[(&str, [f64; 3])] =
    &[("timber-red", [0.86, 0.32, 0.24]), ("timber-blue", [0.34, 0.5, 0.86]), ("stone-moss", [0.42, 0.62, 0.36]), ("marble", [0.88, 0.86, 0.8]), ("thatch", [0.86, 0.7, 0.36])];
pub const ROOF_FALLBACK: &[[f64; 3]] = &[[0.86, 0.32, 0.24], [0.34, 0.5, 0.86], [0.6, 0.36, 0.7], [0.86, 0.7, 0.36], [0.42, 0.62, 0.36]];

/// how many variants of each prop are baked (content/props.ts), in id order (`Object.entries`)
pub fn deco_variants() -> Vec<(u8, f64)> {
    PROP_IDS.iter().filter_map(|&d| prop(d).and_then(|p| p.variants).filter(|&n| n != 0.0).map(|n| (d, n))).collect()
}
