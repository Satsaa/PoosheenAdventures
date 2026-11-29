//! Port of `demo/src/render/bake/creatures.ts`.
//!
//! Articulated characters (enemies, NPCs, the player marker): tiny SDF models with a few pose
//! parameters (phase of the walk cycle, breathing, wing beat), rendered into animation frames for
//! 3 facings (s, e, n; west = east mirrored). This is the "model-based" half of the hybrid: a real
//! skinned-mesh renderer can later replace `creature_model` + the baker and fill the same clip/frame
//! layout (see Clip in ./sheet.rs).

use crate::models::{p, Part};
use crate::sdf::{capsule, cone_z, ellip, mat, noise3, smin, sph, Mat, Model};
use crate::sheet::MAT;
use jsnum::{math, rem};
use std::rc::Rc;

/// a facing: s, e, n
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    S,
    E,
    N,
}

impl Dir {
    pub fn name(self) -> &'static str {
        match self {
            Dir::S => "s",
            Dir::E => "e",
            Dir::N => "n",
        }
    }
}

pub const DIRS: [Dir; 3] = [Dir::S, Dir::E, Dir::N];

/// an animation clip
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipName {
    Idle,
    Walk,
}

impl ClipName {
    pub fn name(self) -> &'static str {
        match self {
            ClipName::Idle => "idle",
            ClipName::Walk => "walk",
        }
    }
    /// `CLIPS[clip]`: how long one cycle lasts, in seconds, and the most frames it is drawn in
    pub fn cycle(self) -> f64 {
        match self {
            ClipName::Idle => 0.8,
            ClipName::Walk => 4.0 / 7.0,
        }
    }
    pub fn max_frames(self) -> f64 {
        match self {
            ClipName::Idle => 2.0,
            ClipName::Walk => 10.0,
        }
    }
}

pub const DEFAULT_ANIM_FPS: f64 = 7.0;
/// frames of a clip at a frame rate: as many as its cycle holds, within what the atlas has room for
pub fn clip_frames(clip: ClipName, fps: f64) -> f64 {
    math::max(2.0, math::min(clip.max_frames(), math::round(clip.cycle() * fps)))
}

/// kinds with baked animation; unknown enemy ids fall back to 'generic'
pub const CREATURES: [&str; 12] = ["knoblin", "snapjaw", "frostmite", "dustling", "rockback", "bat", "wisp", "puff", "pinjata", "generic", "npc", "hero"];

const CX: f64 = 0.5;
const CY: f64 = 0.56;

#[derive(Clone, Copy)]
struct Pose {
    walk: f64,
    idle: f64,
    moving: bool,
}

fn build(mats: Vec<Mat>, parts: Vec<Part>, dir: Dir, z_max: f64, pad_x: f64) -> Model {
    // canonical models face +y (south, toward the camera); rotate the query point for other facings
    let rot = move |x: f64, y: f64| -> (f64, f64) {
        let (dx, dy) = (x - CX, y - CY);
        match dir {
            Dir::E => (CX - dy, CY + dx),
            Dir::N => (CX - dx, CY - dy),
            Dir::S => (x, y),
        }
    };
    let parts = Rc::new(parts);
    let ps = parts.clone();
    Model {
        fw: None,
        fh: None,
        z_min: None,
        mats,
        z_max,
        pad_x: Some(pad_x),
        outline: Some(0.5),
        grain: Some(0.35),
        sdf: Rc::new(move |x, y, z| {
            let (u, v) = rot(x, y);
            let mut d = 1e9;
            for p in ps.iter() {
                let q = (p.0)(u, v, z);
                if q < d {
                    d = q;
                }
            }
            d
        }),
        mat: Rc::new(move |x, y, z| {
            let (u, v) = rot(x, y);
            let (mut d, mut m) = (1e9, 0.0);
            for p in parts.iter() {
                let q = (p.0)(u, v, z);
                if q < d {
                    d = q;
                    m = p.1;
                }
            }
            m
        }),
    }
}

mod r {
    pub const GOBLIN: &[&str] = &["#1f3a12", "#2f5a1a", "#467c26", "#62a034"];
    pub const CLOTH: &[&str] = &["#3a2414", "#5a3820", "#7a5030"];
    pub const EYE: &[&str] = &["#ffd23a", "#fff0a0"];
    pub const DARK: &[&str] = &["#06040a", "#120c18"];
    pub const SHELL: &[&str] = &["#1f2a12", "#38461a", "#566a24", "#7a9032"];
    pub const SKIN_T: &[&str] = &["#4a5a2a", "#6a7e3a", "#8ea24e"];
    pub const ICE: &[&str] = &["#3a5a8a", "#5a86c0", "#8ec0ee", "#d8f2ff"];
    pub const SAND: &[&str] = &["#6a4a2a", "#94703c", "#c09a56", "#e0c27a"];
    pub const ROCK: &[&str] = &["#26222c", "#3c3644", "#58505f", "#776d80"];
    pub const LAVA: &[&str] = &["#ff7a1a", "#ffc050"];
    pub const BAT_W: &[&str] = &["#1a1020", "#2e1c3a", "#4a2e5c"];
    pub const WISP: &[&str] = &["#3a8ab0", "#7ad0f0", "#d8f8ff"];
    pub const CLOUD: &[&str] = &["#8a98c8", "#b6c2ea", "#e4eaff", "#ffffff"];
    pub const PINK: &[&str] = &["#8a1a5a", "#d03a8a", "#ff7ac0"];
    pub const YELLOW: &[&str] = &["#8a6a0a", "#d0a81a", "#ffe04a"];
    pub const TEAL: &[&str] = &["#0a5a5a", "#1a9a9a", "#4ae0d0"];
    pub const SKIN: &[&str] = &["#7a4a34", "#b07856", "#e0a882"];
    pub const PLAIN: &[&str] = &["#6a6a74", "#9a9aa6", "#cfcfda", "#f0f0f6"];
    pub const HERO: &[&str] = &["#0e3a1c", "#1a6430", "#2c8e44", "#48b05a"];
    pub const HAIR: &[&str] = &["#3a2414", "#5a3a20"];
}

/// legs swinging for walk cycles: returns the forward offset of leg k (0..n-1)
fn leg_swing(p: Pose, k: f64, n: f64, amp: f64) -> f64 {
    if p.moving {
        math::sin(p.walk * math::PI * 2.0 + (k * math::PI * 2.0) / n) * amp
    } else {
        0.0
    }
}
fn bob(p: Pose, a: f64) -> f64 {
    if p.moving {
        math::abs(math::sin(p.walk * math::PI * 2.0)) * a
    } else {
        math::sin(p.idle * math::PI * 2.0) * a * 0.5
    }
}

#[derive(Default)]
struct BipedOpts {
    ears: bool,
    club: bool,
    hat: Option<Mat>,
    scale: Option<f64>,
    eye: Option<Mat>,
}

fn biped(p_: Pose, body: Mat, head: Mat, opts: BipedOpts) -> (Vec<Mat>, Vec<Part>, f64) {
    let k = opts.scale.unwrap_or(1.0);
    let b = bob(p_, 0.03);
    let breathe = 1.0 + if p_.moving { 0.0 } else { math::sin(p_.idle * math::PI * 2.0) * 0.04 };
    let has_hat = opts.hat.is_some();
    let mats = vec![body, head, opts.eye.unwrap_or(mat(r::DARK)), mat(r::CLOTH), opts.hat.unwrap_or(mat(r::HAIR))];
    let mut parts: Vec<Part> = Vec::new();
    let hz = 0.22 * k;
    for i in 0..2 {
        let sx = CX + (if i != 0 { 0.08 } else { -0.08 }) * k;
        let sw = leg_swing(p_, f64::from(i), 2.0, 0.08);
        parts.push(p(move |x, y, z| capsule(x, y, z, sx, CY, 0.03, sx, CY + sw, hz - 0.02, 0.045 * k), 3.0));
    }
    parts.push(p(move |x, y, z| ellip(x, y, z, CX, CY, hz + 0.13 * k + b, 0.15 * k * breathe, 0.12 * k * breathe, 0.15 * k), 0.0));
    for i in 0..2 {
        let sx = CX + (if i != 0 { 0.17 } else { -0.17 }) * k;
        let sw = -leg_swing(p_, f64::from(i), 2.0, 0.07);
        let ex = sx + if i != 0 { 0.03 } else { -0.03 };
        parts.push(p(move |x, y, z| capsule(x, y, z, sx, CY, hz + 0.2 * k + b, ex, CY + sw, hz + 0.06 * k + b, 0.035 * k), 0.0));
    }
    let hz2 = hz + 0.36 * k + b;
    parts.push(p(move |x, y, z| sph(x, y, z, CX, CY + 0.01, hz2, 0.14 * k), 1.0));
    parts.push(p(move |x, y, z| math::min(sph(x, y, z, CX - 0.05 * k, CY + 0.13 * k, hz2 + 0.02, 0.028 * k), sph(x, y, z, CX + 0.05 * k, CY + 0.13 * k, hz2 + 0.02, 0.028 * k)), 2.0));
    if opts.ears {
        parts.push(p(
            move |x, y, z| {
                math::min(
                    capsule(x, y, z, CX - 0.12 * k, CY, hz2 + 0.03, CX - 0.27 * k, CY - 0.02, hz2 + 0.1, 0.03 * k),
                    capsule(x, y, z, CX + 0.12 * k, CY, hz2 + 0.03, CX + 0.27 * k, CY - 0.02, hz2 + 0.1, 0.03 * k),
                )
            },
            1.0,
        ));
    }
    if opts.club {
        parts.push(p(move |x, y, z| capsule(x, y, z, CX + 0.2 * k, CY + 0.02, hz + 0.08 * k + b, CX + 0.24 * k, CY + 0.08, hz + 0.38 * k + b, 0.04 * k), 3.0));
    }
    if has_hat {
        parts.push(p(move |x, y, z| cone_z(x, y, z, CX, CY - 0.01, hz2 + 0.07 * k, 0.26 * k, 0.15 * k), 4.0));
    }
    (mats, parts, hz2 + 0.4 * k)
}

type CreatureFn = fn(Pose, Dir) -> Model;

/// The creature models by kind (`CREATURES`); anything else is the generic one.
const CREATURE_MODELS: &[(&str, CreatureFn)] = &[
    ("knoblin", knoblin),
    ("npc", npc),
    ("hero", hero),
    ("snapjaw", snapjaw),
    ("frostmite", frostmite),
    ("dustling", dustling),
    ("rockback", rockback),
    ("bat", bat),
    ("wisp", wisp),
    ("puff", puff),
    ("pinjata", pinjata),
];

pub fn creature_model(kind: &str, dir: Dir, clip: ClipName, frame: f64, n_f: f64) -> Model {
    let pose = Pose { walk: frame / n_f, idle: frame / n_f, moving: clip == ClipName::Walk };
    match CREATURE_MODELS.iter().find(|(k, _)| *k == kind) {
        Some((_, f)) => f(pose, dir),
        None => generic(pose, dir),
    }
}

fn knoblin(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(
        p_,
        mat(r::GOBLIN),
        mat(r::GOBLIN).bias(0.3),
        BipedOpts { ears: true, club: true, eye: Some(mat(r::EYE).emit([140.0, 110.0, 20.0])), scale: Some(0.9), ..BipedOpts::default() },
    );
    build(m, parts, dir, z, 0.18)
}

fn npc(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(p_, mat(r::PLAIN).id(MAT::TINT), mat(r::SKIN), BipedOpts { hat: Some(mat(r::HAIR)), ..BipedOpts::default() });
    build(m, parts, dir, z, 0.18)
}

fn hero(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(p_, mat(r::HERO), mat(r::SKIN), BipedOpts { hat: Some(mat(r::HERO).bias(0.4)), ..BipedOpts::default() });
    build(m, parts, dir, z, 0.18)
}

fn snapjaw(p_: Pose, dir: Dir) -> Model {
    let jaw = if p_.moving { 0.0 } else { math::max(0.0, math::sin(p_.idle * math::PI * 2.0)) * 0.06 };
    let b = bob(p_, 0.02);
    let mut parts: Vec<Part> = vec![
        p(move |x, y, z| ellip(x, y, z, CX, CY - 0.04, 0.17 + b, 0.3, 0.27, 0.15) + (noise3(x * 14.0, y * 14.0, z * 14.0, 3.0) - 0.5) * 0.03, 0.0),
        p(move |x, y, z| ellip(x, y, z, CX, CY + 0.26, 0.14, 0.13, 0.11, 0.07 + jaw * 0.3), 1.0),
        p(|x, y, z| math::min(sph(x, y, z, CX - 0.06, CY + 0.31, 0.2, 0.03), sph(x, y, z, CX + 0.06, CY + 0.31, 0.2, 0.03)), 2.0),
    ];
    for i in 0..4 {
        let odd = i % 2 != 0;
        let lx = CX + if odd { 0.22 } else { -0.22 };
        let ly = CY + if i < 2 { -0.14 } else { 0.1 };
        let sw = leg_swing(p_, f64::from(i), 4.0, 0.06);
        let ex = lx + if odd { 0.06 } else { -0.06 };
        parts.push(p(move |x, y, z| capsule(x, y, z, lx, ly, 0.1, ex, ly + sw, 0.02, 0.045), 1.0));
    }
    build(vec![mat(r::SHELL), mat(r::SKIN_T), mat(r::EYE).emit([120.0, 100.0, 10.0])], parts, dir, 0.4, 0.2)
}

fn frostmite(p_: Pose, dir: Dir) -> Model {
    let b = bob(p_, 0.02);
    let mut parts: Vec<Part> = vec![
        p(move |x, y, z| ellip(x, y, z, CX, CY, 0.16 + b, 0.22, 0.26, 0.13), 0.0),
        p(
            |x, y, z| {
                let mut d = 1e9;
                for i in 0..3 {
                    let fi = f64::from(i);
                    let odd = f64::from(i % 2);
                    d = math::min(d, cone_z(x, y, z, CX + (fi - 1.0) * 0.1, CY - 0.05 + odd * 0.08, 0.22, 0.22 + odd * 0.08, 0.05));
                }
                d
            },
            1.0,
        ),
        p(|x, y, z| math::min(sph(x, y, z, CX - 0.06, CY + 0.24, 0.17, 0.03), sph(x, y, z, CX + 0.06, CY + 0.24, 0.17, 0.03)), 2.0),
    ];
    for i in 0..6 {
        let side = if i % 2 != 0 { 1.0 } else { -1.0 };
        let ly = CY - 0.15 + math::floor(f64::from(i) / 2.0) * 0.15;
        let sw = leg_swing(p_, f64::from(i), 3.0, 0.05);
        parts.push(p(move |x, y, z| capsule(x, y, z, CX + side * 0.16, ly, 0.13, CX + side * 0.3, ly + sw, 0.0, 0.025), 0.0));
    }
    build(vec![mat(r::ICE), mat(r::ICE).id(MAT::GLOSS).emit([30.0, 70.0, 110.0]).bias(0.6), mat(r::DARK)], parts, dir, 0.55, 0.22)
}

fn dustling(p_: Pose, dir: Dir) -> Model {
    let tw = p_.walk * math::PI * 2.0 + p_.idle;
    build(
        vec![mat(r::SAND), mat(r::EYE).emit([160.0, 110.0, 20.0])],
        vec![
            p(
                move |x, y, z| {
                    let r = 0.06 + z * 0.32;
                    let cx = CX + math::sin(z * 9.0 + tw) * 0.05;
                    let cy = CY + math::cos(z * 9.0 + tw) * 0.03;
                    math::max_n(&[math::hypot2(x - cx, y - cy) - r + (noise3(x * 10.0, y * 10.0, z * 10.0 + tw, 5.0) - 0.5) * 0.05, z - 0.62, -z])
                },
                0.0,
            ),
            p(|x, y, z| math::min(sph(x, y, z, CX - 0.06, CY + 0.17, 0.46, 0.035), sph(x, y, z, CX + 0.06, CY + 0.17, 0.46, 0.035)), 1.0),
        ],
        dir,
        0.66,
        0.2,
    )
}

fn rockback(p_: Pose, dir: Dir) -> Model {
    let b = bob(p_, 0.02);
    let mut parts: Vec<Part> = vec![
        p(
            move |x, y, z| {
                let mut d = 1e9;
                for i in 0..3 {
                    d = smin(d, sph(x, y, z, CX, CY - 0.18 + f64::from(i) * 0.16, 0.2 + b + if i == 1 { 0.04 } else { 0.0 }, 0.2), 0.04);
                }
                d + (noise3(x * 9.0, y * 9.0, z * 9.0, 7.0) - 0.5) * 0.08
            },
            0.0,
        ),
        p(|x, y, z| ellip(x, y, z, CX, CY + 0.28, 0.12, 0.1, 0.09, 0.07), 1.0),
        p(|x, y, z| math::min(sph(x, y, z, CX - 0.05, CY + 0.35, 0.14, 0.022), sph(x, y, z, CX + 0.05, CY + 0.35, 0.14, 0.022)), 2.0),
    ];
    for i in 0..4 {
        let side = if i % 2 != 0 { 1.0 } else { -1.0 };
        let ly = CY - 0.12 + if i < 2 { 0.0 } else { 0.22 };
        let sw = leg_swing(p_, f64::from(i), 4.0, 0.06);
        parts.push(p(move |x, y, z| capsule(x, y, z, CX + side * 0.16, ly, 0.1, CX + side * 0.26, ly + sw, 0.0, 0.04), 1.0));
    }
    build(vec![mat(r::ROCK), mat(r::ROCK).bias(0.6), mat(r::LAVA).emit([255.0, 120.0, 20.0])], parts, dir, 0.5, 0.15)
}

fn bat(p_: Pose, dir: Dir) -> Model {
    let flap = math::sin((if p_.moving { p_.walk } else { p_.idle }) * math::PI * 2.0) * 0.12;
    let zc = 0.55 + flap * 0.3;
    let wing = |side: f64| {
        move |x: f64, y: f64, z: f64| {
            let (tip_x, tip_z) = (CX + side * 0.34, zc + flap * 1.4);
            let d = capsule(x, y, z, CX + side * 0.06, CY, zc, tip_x, CY - 0.02, tip_z, 0.02);
            let memb = math::max_n(&[
                math::abs(y - CY) - 0.01,
                side * (CX - x),
                math::abs(x - CX) - 0.34,
                z - math::max(zc, tip_z) - 0.02,
                zc - 0.13 - z + math::abs(x - CX) * 0.2,
            ]);
            math::min(d, memb)
        }
    };
    build(
        vec![mat(r::BAT_W), mat(r::PINK).emit([200.0, 30.0, 60.0])],
        vec![
            p(move |x, y, z| ellip(x, y, z, CX, CY, zc, 0.07, 0.07, 0.09), 0.0),
            p(wing(1.0), 0.0),
            p(wing(-1.0), 0.0),
            p(move |x, y, z| math::min(sph(x, y, z, CX - 0.03, CY + 0.065, zc + 0.03, 0.02), sph(x, y, z, CX + 0.03, CY + 0.065, zc + 0.03, 0.02)), 1.0),
        ],
        dir,
        0.95,
        0.25,
    )
}

fn wisp(p_: Pose, dir: Dir) -> Model {
    let pulse = 1.0 + math::sin((if p_.moving { p_.walk } else { p_.idle }) * math::PI * 2.0) * 0.12;
    let walk = p_.walk;
    #[allow(clippy::approx_constant)] // (the TS's own literal, not TAU)
    let k = 6.28;
    build(
        vec![mat(r::WISP).emit([90.0, 200.0, 255.0]).bias(1.0), mat(r::WISP).emit([40.0, 120.0, 180.0])],
        vec![
            p(move |x, y, z| sph(x, y, z, CX, CY, 0.55, 0.12 * pulse), 0.0),
            p(move |x, y, z| capsule(x, y, z, CX, CY - 0.02, 0.5, CX + math::sin(walk * k) * 0.06, CY - 0.18, 0.32, 0.04), 1.0),
        ],
        dir,
        0.72,
        0.2,
    )
}

fn puff(p_: Pose, dir: Dir) -> Model {
    let s = 1.0 + math::sin((if p_.moving { p_.walk } else { p_.idle }) * math::PI * 2.0) * 0.05;
    build(
        vec![mat(r::CLOUD).bias(0.4), mat(r::DARK), mat(r::PINK)],
        vec![
            p(move |x, y, z| smin(smin(sph(x, y, z, CX, CY, 0.4, 0.2 * s), sph(x, y, z, CX - 0.17, CY, 0.34, 0.12 * s), 0.08), sph(x, y, z, CX + 0.17, CY, 0.36, 0.13 * s), 0.08), 0.0),
            p(|x, y, z| math::min(sph(x, y, z, CX - 0.07, CY + 0.18, 0.44, 0.03), sph(x, y, z, CX + 0.07, CY + 0.18, 0.44, 0.03)), 1.0),
            p(|x, y, z| math::min(sph(x, y, z, CX - 0.13, CY + 0.15, 0.37, 0.03), sph(x, y, z, CX + 0.13, CY + 0.15, 0.37, 0.03)), 2.0),
        ],
        dir,
        0.66,
        0.2,
    )
}

fn pinjata(p_: Pose, dir: Dir) -> Model {
    let b = bob(p_, 0.03);
    let stripe = |z: f64| rem(math::floor(z * 18.0), 3.0);
    let band = move |want: f64| {
        move |x: f64, y: f64, z: f64| {
            let d = ellip(x, y, z, CX, CY - 0.02, 0.3 + b, 0.13, 0.24, 0.12);
            if stripe(z) == want {
                d
            } else {
                1e9
            }
        }
    };
    let mut parts: Vec<Part> = vec![
        p(band(0.0), 0.0),
        p(band(1.0), 1.0),
        p(band(2.0), 2.0),
        p(move |x, y, z| capsule(x, y, z, CX, CY + 0.17, 0.33 + b, CX, CY + 0.22, 0.56 + b, 0.06), 0.0),
        p(move |x, y, z| ellip(x, y, z, CX, CY + 0.28, 0.58 + b, 0.07, 0.1, 0.06), 1.0),
        p(
            move |x, y, z| {
                math::min(
                    capsule(x, y, z, CX - 0.04, CY + 0.2, 0.62 + b, CX - 0.05, CY + 0.18, 0.72 + b, 0.02),
                    capsule(x, y, z, CX + 0.04, CY + 0.2, 0.62 + b, CX + 0.05, CY + 0.18, 0.72 + b, 0.02),
                )
            },
            2.0,
        ),
    ];
    for i in 0..4 {
        let lx = CX + if i % 2 != 0 { 0.07 } else { -0.07 };
        let ly = CY + if i < 2 { -0.15 } else { 0.1 };
        let sw = leg_swing(p_, f64::from(i), 4.0, 0.05);
        parts.push(p(move |x, y, z| capsule(x, y, z, lx, ly, 0.2 + b, lx, ly + sw, 0.02, 0.03), f64::from(i % 3)));
    }
    build(vec![mat(r::PINK), mat(r::YELLOW), mat(r::TEAL)], parts, dir, 0.8, 0.18)
}

/// generic fallback: a hopping blob with eyes
fn generic(p_: Pose, dir: Dir) -> Model {
    let hop = if p_.moving { math::abs(math::sin(p_.walk * math::PI * 2.0)) * 0.08 } else { 0.0 };
    build(
        vec![mat(r::PINK).bias(0.3), mat(r::EYE).emit([120.0, 90.0, 10.0])],
        vec![
            p(move |x, y, z| ellip(x, y, z, CX, CY, 0.16 + hop, 0.2, 0.18, 0.16 - hop * 0.3), 0.0),
            p(move |x, y, z| math::min(sph(x, y, z, CX - 0.07, CY + 0.15, 0.22 + hop, 0.035), sph(x, y, z, CX + 0.07, CY + 0.15, 0.22 + hop, 0.035)), 1.0),
        ],
        dir,
        0.48,
        0.15,
    )
}

/// the creature kind used for an enemy id
pub fn creature_for(enemy: Option<&str>) -> &'static str {
    match enemy {
        Some(e) => CREATURES.iter().find(|&&k| k == e).copied().unwrap_or("generic"),
        None => "generic",
    }
}

/// enemies that hover (no ground contact: their shadow is offset)
pub const FLYERS: [&str; 3] = ["bat", "wisp", "puff"];
