//! What a creature model is made with (from `demo/src/render/bake/creatures.ts`).
//!
//! A creature is a tiny articulated SDF model with a few pose parameters (phase of the walk cycle,
//! breathing, wing beat), drawn for 3 facings (s, e, n; west = east mirrored). Its model is a
//! [`CreatureFn`] of the pose and facing, named by its entry in content's creature registry; bake
//! renders it into the frames of each clip.

use crate::sdf::{Mat, Model, Part};
use std::f64::consts::PI;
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

/// Where a model is in its clip: `walk` and `idle` are the phase (0..1) of the cycle, `moving`
/// whether the clip is the walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub walk: f64,
    pub idle: f64,
    pub moving: bool,
}

/// A creature's model: its look in a pose, facing a direction.
pub type CreatureFn = fn(Pose, Dir) -> Model;

/// The point a creature stands on (its footprint's centre; models face +y, south).
pub const CX: f64 = 0.5;
pub const CY: f64 = 0.56;

/// A creature's model from its parts (each part's material indexes `mats`), turned to face `dir`.
pub fn build(mats: Vec<Mat>, parts: Vec<Part>, dir: Dir, z_max: f64, pad_x: f64) -> Model {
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

/// legs swinging for walk cycles: returns the forward offset of leg k (0..n-1)
pub fn leg_swing(p: Pose, k: f64, n: f64, amp: f64) -> f64 {
    if p.moving {
        libm::sin(p.walk * PI * 2.0 + (k * PI * 2.0) / n) * amp
    } else {
        0.0
    }
}

/// the body's rise: a hop per step when walking, a slow breath when idle
pub fn bob(p: Pose, a: f64) -> f64 {
    if p.moving {
        libm::sin(p.walk * PI * 2.0).abs() * a
    } else {
        libm::sin(p.idle * PI * 2.0) * a * 0.5
    }
}
