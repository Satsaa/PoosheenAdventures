//! Port of `demo/src/content/creatures.ts` and the models of `demo/src/render/bake/creatures.ts`.
//!
//! THE CREATURE REGISTRY: the creatures a character can be drawn as ([`CREATURES`]), each one entry
//! that holds its behaviour flags and its model, written below the registry in the same order. To
//! add a creature, add its entry and its model function here: bake draws every entry, so nothing
//! else changes. Enemy kinds name the creature they are drawn as (see ./enemies.rs).
//!
//! A model is a tiny articulated SDF model (see the `model` crate) of the pose (phase of the walk
//! cycle, breathing, wing beat) and the facing: canonical models face +y (south) around
//! ([`CX`], [`CY`]), and [`build`] turns them for the other facings.

use model::{bob, build, capsule, cone_z, ellip, leg_swing, mat, noise3, p, smin, sph, CreatureFn, Dir, Mat, Model, Part, Pose, CX, CY, MAT};
use std::f64::consts::PI;

/// A creature: one model with its clips, drawn for every enemy kind, NPC or marker that uses it.
#[derive(Clone, Copy, Debug)]
pub struct Creature {
    pub id: CreatureId,
    /// its model, in a pose and facing (bake renders it into the frames of each clip)
    pub model: CreatureFn,
    /// hovers: no ground contact, so its shadow is offset
    pub flies: bool,
    /// has a walk clip (else it only idles)
    pub walks: bool,
    /// how fast it wanders about its spot on the map (cycles per second)
    pub wander: f64,
    /// shines brighter at night
    pub glows: bool,
}

/// What a creature leaves out: it walks on the ground at the usual pace and does not glow. (Every
/// entry names its own model; a test checks that only the generic creature is drawn as the blob.)
const CREATURE: Creature = Creature { id: CreatureId::Generic, model: generic, flies: false, walks: true, wander: 0.45, glows: false };

pcore::registry! {
    /// A creature model (see [`Creature`]). Enemy kinds name one: the knoblin is also the Snow
    /// Knoblin and the Castle Guard.
    CreatureId;
    /// Every creature, in the order the character atlas bakes them.
    CREATURES: [Creature] {
        Knoblin = "knoblin" { model: knoblin, ..CREATURE },
        Snapjaw = "snapjaw" { model: snapjaw, ..CREATURE },
        Frostmite = "frostmite" { model: frostmite, ..CREATURE },
        Dustling = "dustling" { model: dustling, ..CREATURE },
        Rockback = "rockback" { model: rockback, ..CREATURE },
        Bat = "bat" { model: bat, flies: true, ..CREATURE },
        Wisp = "wisp" { model: wisp, flies: true, wander: 0.25, glows: true, ..CREATURE },
        Puff = "puff" { model: puff, flies: true, ..CREATURE },
        Pinjata = "pinjata" { model: pinjata, ..CREATURE },
        Generic = "generic" { model: generic, ..CREATURE },
        Npc = "npc" { model: npc, walks: false, ..CREATURE },
        Hero = "hero" { model: hero, walks: false, ..CREATURE },
    }
}

impl CreatureId {
    /// The creature an enemy id is drawn as (an id that names none: the generic one).
    pub fn of_enemy(enemy: Option<&str>) -> CreatureId {
        enemy.and_then(CreatureId::from_name).unwrap_or(CreatureId::Generic)
    }
}

// ---------------------------------------------------------------- the models

/// the colour ramps the creatures share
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

#[derive(Default)]
struct BipedOpts {
    ears: bool,
    club: bool,
    hat: Option<Mat>,
    scale: Option<f64>,
    eye: Option<Mat>,
}

/// a two-legged body with arms and a head (the knoblin, NPCs, the hero)
fn biped(p_: Pose, body: Mat, head: Mat, opts: BipedOpts) -> (Vec<Mat>, Vec<Part>, f64) {
    let k = opts.scale.unwrap_or(1.0);
    let b = bob(p_, 0.03);
    let breathe = 1.0 + if p_.moving { 0.0 } else { libm::sin(p_.idle * PI * 2.0) * 0.04 };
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
    parts.push(p(move |x, y, z| sph(x, y, z, CX - 0.05 * k, CY + 0.13 * k, hz2 + 0.02, 0.028 * k).min(sph(x, y, z, CX + 0.05 * k, CY + 0.13 * k, hz2 + 0.02, 0.028 * k)), 2.0));
    if opts.ears {
        parts.push(p(
            move |x, y, z| {
                capsule(x, y, z, CX - 0.12 * k, CY, hz2 + 0.03, CX - 0.27 * k, CY - 0.02, hz2 + 0.1, 0.03 * k).min(capsule(x, y, z, CX + 0.12 * k, CY, hz2 + 0.03, CX + 0.27 * k, CY - 0.02, hz2 + 0.1, 0.03 * k))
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

fn knoblin(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(
        p_,
        mat(r::GOBLIN),
        mat(r::GOBLIN).bias(0.3),
        BipedOpts { ears: true, club: true, eye: Some(mat(r::EYE).emit([140.0, 110.0, 20.0])), scale: Some(0.9), ..BipedOpts::default() },
    );
    build(m, parts, dir, z, 0.18)
}

fn snapjaw(p_: Pose, dir: Dir) -> Model {
    let jaw = if p_.moving { 0.0 } else { libm::sin(p_.idle * PI * 2.0).max(0.0) * 0.06 };
    let b = bob(p_, 0.02);
    let mut parts: Vec<Part> = vec![
        p(move |x, y, z| ellip(x, y, z, CX, CY - 0.04, 0.17 + b, 0.3, 0.27, 0.15) + (noise3(x * 14.0, y * 14.0, z * 14.0, 3.0) - 0.5) * 0.03, 0.0),
        p(move |x, y, z| ellip(x, y, z, CX, CY + 0.26, 0.14, 0.13, 0.11, 0.07 + jaw * 0.3), 1.0),
        p(|x, y, z| sph(x, y, z, CX - 0.06, CY + 0.31, 0.2, 0.03).min(sph(x, y, z, CX + 0.06, CY + 0.31, 0.2, 0.03)), 2.0),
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
                let mut d: f64 = 1e9;
                for i in 0..3 {
                    let fi = f64::from(i);
                    let odd = f64::from(i % 2);
                    d = d.min(cone_z(x, y, z, CX + (fi - 1.0) * 0.1, CY - 0.05 + odd * 0.08, 0.22, 0.22 + odd * 0.08, 0.05));
                }
                d
            },
            1.0,
        ),
        p(|x, y, z| sph(x, y, z, CX - 0.06, CY + 0.24, 0.17, 0.03).min(sph(x, y, z, CX + 0.06, CY + 0.24, 0.17, 0.03)), 2.0),
    ];
    for i in 0..6 {
        let side = if i % 2 != 0 { 1.0 } else { -1.0 };
        let ly = CY - 0.15 + (f64::from(i) / 2.0).floor() * 0.15;
        let sw = leg_swing(p_, f64::from(i), 3.0, 0.05);
        parts.push(p(move |x, y, z| capsule(x, y, z, CX + side * 0.16, ly, 0.13, CX + side * 0.3, ly + sw, 0.0, 0.025), 0.0));
    }
    build(vec![mat(r::ICE), mat(r::ICE).id(MAT::GLOSS).emit([30.0, 70.0, 110.0]).bias(0.6), mat(r::DARK)], parts, dir, 0.55, 0.22)
}

fn dustling(p_: Pose, dir: Dir) -> Model {
    let tw = p_.walk * PI * 2.0 + p_.idle;
    build(
        vec![mat(r::SAND), mat(r::EYE).emit([160.0, 110.0, 20.0])],
        vec![
            p(
                move |x, y, z| {
                    let r = 0.06 + z * 0.32;
                    let cx = CX + libm::sin(z * 9.0 + tw) * 0.05;
                    let cy = CY + libm::cos(z * 9.0 + tw) * 0.03;
                    (libm::hypot(x - cx, y - cy) - r + (noise3(x * 10.0, y * 10.0, z * 10.0 + tw, 5.0) - 0.5) * 0.05).max(z - 0.62).max(-z)
                },
                0.0,
            ),
            p(|x, y, z| sph(x, y, z, CX - 0.06, CY + 0.17, 0.46, 0.035).min(sph(x, y, z, CX + 0.06, CY + 0.17, 0.46, 0.035)), 1.0),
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
        p(|x, y, z| sph(x, y, z, CX - 0.05, CY + 0.35, 0.14, 0.022).min(sph(x, y, z, CX + 0.05, CY + 0.35, 0.14, 0.022)), 2.0),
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
    let flap = libm::sin((if p_.moving { p_.walk } else { p_.idle }) * PI * 2.0) * 0.12;
    let zc = 0.55 + flap * 0.3;
    let wing = |side: f64| {
        move |x: f64, y: f64, z: f64| {
            let (tip_x, tip_z) = (CX + side * 0.34, zc + flap * 1.4);
            let d = capsule(x, y, z, CX + side * 0.06, CY, zc, tip_x, CY - 0.02, tip_z, 0.02);
            let memb = ((y - CY).abs() - 0.01).max(side * (CX - x)).max((x - CX).abs() - 0.34).max(z - zc.max(tip_z) - 0.02).max(zc - 0.13 - z + (x - CX).abs() * 0.2);
            d.min(memb)
        }
    };
    build(
        vec![mat(r::BAT_W), mat(r::PINK).emit([200.0, 30.0, 60.0])],
        vec![
            p(move |x, y, z| ellip(x, y, z, CX, CY, zc, 0.07, 0.07, 0.09), 0.0),
            p(wing(1.0), 0.0),
            p(wing(-1.0), 0.0),
            p(move |x, y, z| sph(x, y, z, CX - 0.03, CY + 0.065, zc + 0.03, 0.02).min(sph(x, y, z, CX + 0.03, CY + 0.065, zc + 0.03, 0.02)), 1.0),
        ],
        dir,
        0.95,
        0.25,
    )
}

fn wisp(p_: Pose, dir: Dir) -> Model {
    let pulse = 1.0 + libm::sin((if p_.moving { p_.walk } else { p_.idle }) * PI * 2.0) * 0.12;
    let walk = p_.walk;
    let k = PI * 2.0;
    build(
        vec![mat(r::WISP).emit([90.0, 200.0, 255.0]).bias(1.0), mat(r::WISP).emit([40.0, 120.0, 180.0])],
        vec![
            p(move |x, y, z| sph(x, y, z, CX, CY, 0.55, 0.12 * pulse), 0.0),
            p(move |x, y, z| capsule(x, y, z, CX, CY - 0.02, 0.5, CX + libm::sin(walk * k) * 0.06, CY - 0.18, 0.32, 0.04), 1.0),
        ],
        dir,
        0.72,
        0.2,
    )
}

fn puff(p_: Pose, dir: Dir) -> Model {
    let s = 1.0 + libm::sin((if p_.moving { p_.walk } else { p_.idle }) * PI * 2.0) * 0.05;
    build(
        vec![mat(r::CLOUD).bias(0.4), mat(r::DARK), mat(r::PINK)],
        vec![
            p(move |x, y, z| smin(smin(sph(x, y, z, CX, CY, 0.4, 0.2 * s), sph(x, y, z, CX - 0.17, CY, 0.34, 0.12 * s), 0.08), sph(x, y, z, CX + 0.17, CY, 0.36, 0.13 * s), 0.08), 0.0),
            p(|x, y, z| sph(x, y, z, CX - 0.07, CY + 0.18, 0.44, 0.03).min(sph(x, y, z, CX + 0.07, CY + 0.18, 0.44, 0.03)), 1.0),
            p(|x, y, z| sph(x, y, z, CX - 0.13, CY + 0.15, 0.37, 0.03).min(sph(x, y, z, CX + 0.13, CY + 0.15, 0.37, 0.03)), 2.0),
        ],
        dir,
        0.66,
        0.2,
    )
}

fn pinjata(p_: Pose, dir: Dir) -> Model {
    let b = bob(p_, 0.03);
    let stripe = |z: f64| (z * 18.0).floor() % 3.0;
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
                capsule(x, y, z, CX - 0.04, CY + 0.2, 0.62 + b, CX - 0.05, CY + 0.18, 0.72 + b, 0.02).min(capsule(x, y, z, CX + 0.04, CY + 0.2, 0.62 + b, CX + 0.05, CY + 0.18, 0.72 + b, 0.02))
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
    let hop = if p_.moving { libm::sin(p_.walk * PI * 2.0).abs() * 0.08 } else { 0.0 };
    build(
        vec![mat(r::PINK).bias(0.3), mat(r::EYE).emit([120.0, 90.0, 10.0])],
        vec![
            p(move |x, y, z| ellip(x, y, z, CX, CY, 0.16 + hop, 0.2, 0.18, 0.16 - hop * 0.3), 0.0),
            p(move |x, y, z| sph(x, y, z, CX - 0.07, CY + 0.15, 0.22 + hop, 0.035).min(sph(x, y, z, CX + 0.07, CY + 0.15, 0.22 + hop, 0.035)), 1.0),
        ],
        dir,
        0.48,
        0.15,
    )
}

fn npc(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(p_, mat(r::PLAIN).id(MAT::TINT), mat(r::SKIN), BipedOpts { hat: Some(mat(r::HAIR)), ..BipedOpts::default() });
    build(m, parts, dir, z, 0.18)
}

fn hero(p_: Pose, dir: Dir) -> Model {
    let (m, parts, z) = biped(p_, mat(r::HERO), mat(r::SKIN), BipedOpts { hat: Some(mat(r::HERO).bias(0.4)), ..BipedOpts::default() });
    build(m, parts, dir, z, 0.18)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creature_ids_round_trip_and_index_the_table() {
        assert_eq!(CREATURES.len(), CreatureId::ALL.len());
        for (i, &c) in CreatureId::ALL.iter().enumerate() {
            assert_eq!(CreatureId::from_name(c.name()), Some(c));
            assert_eq!(CREATURES[i].id, c);
            assert_eq!(c.def().id, c);
            assert_eq!(CREATURES.iter().filter(|d| d.id == c).count(), 1, "{c}");
        }
        assert_eq!(CreatureId::from_name("nope"), None);
        assert_eq!(CreatureId::of_enemy(Some("wisp")), CreatureId::Wisp);
        assert_eq!(CreatureId::of_enemy(Some("nope")), CreatureId::Generic);
        assert_eq!(CreatureId::of_enemy(None), CreatureId::Generic);
    }

    #[test]
    fn every_creature_but_the_generic_one_names_its_own_model() {
        // (an entry that leaves out `model` is drawn as the generic blob)
        let blob: CreatureFn = generic;
        for c in CREATURES.iter().filter(|c| c.id != CreatureId::Generic) {
            assert!(!std::ptr::fn_addr_eq(c.model, blob), "{} names no model", c.id);
        }
    }
}
