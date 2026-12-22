//! Where the bones are at one drawing of a clip.

use crate::vec::{Mat, add, each, sub};
use content::Model;
use content::model::{Clip, Motion, Track, V3};
use core_::geom::Dir8;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub at: V3,
    pub turn: Mat,
    pub scale: V3,
}

/// The picture plane: how many pixels to a tile of the model, its size included, and how much of the
/// ground's depth shows.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub px: f32,
    pub depth: f32,
}

impl Camera {
    pub fn new(model: &Model, px: u16) -> Self {
        Self {
            px: f32::from(px.max(1)) * model.size,
            depth: 1.0 - model.front.clamp(0.0, 1.0),
        }
    }

    /// Tiles right and down on the picture.
    pub fn flat(&self, p: V3) -> [f32; 2] {
        [p[0], p[1] * self.depth - p[2]]
    }

    /// Away from the viewer.
    pub fn away(&self) -> V3 {
        let n = (1.0 + self.depth * self.depth).sqrt();
        [0.0, -1.0 / n, -self.depth / n]
    }
}

/// Number of a bone by name. 0 is the root, which every model has.
pub fn bone(model: &Model, name: &str) -> usize {
    model
        .bones
        .iter()
        .position(|b| b.name == name)
        .map_or(0, |i| i + 1)
}

/// The time of a drawing, 0 to 1. A loop's last drawing leads into its first; a clip played once ends on
/// its final pose.
pub fn time(clip: &Clip, frame: u16) -> f32 {
    let n = clip.frames.max(1);
    if clip.once {
        f32::from(frame.min(n - 1)) / f32::from((n - 1).max(1))
    } else {
        f32::from(frame % n) / f32::from(n)
    }
}

fn value(track: &Track, once: bool, t: f32) -> V3 {
    let mut out = [0.0; 3];
    for w in &track.waves {
        let s = libm::sinf(TAU * (f32::from(w.turns) * t + w.phase));
        for i in 0..3 {
            out[i] += w.amount[i] * s;
        }
    }
    let (Some(&first), Some(&last)) = (track.keys.first(), track.keys.last()) else {
        return out;
    };
    let next = track.keys.iter().position(|k| k.0 > t);
    let (a, b) = match next {
        Some(0) if once => (first, first),
        Some(0) => ((last.0 - 1.0, last.1), first),
        Some(i) => (track.keys[i - 1], track.keys[i]),
        None if once => (last, last),
        None => (last, (first.0 + 1.0, first.1)),
    };
    let s = if b.0 - a.0 > 1e-6 {
        ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let s = s * s * (3.0 - 2.0 * s);
    for i in 0..3 {
        out[i] += a.1[i] + (b.1[i] - a.1[i]) * s;
    }
    out
}

fn joints(model: &Model, clip: Option<(&Clip, f32, Camera)>, view: Dir8) -> Vec<Joint> {
    // A model faces south; the other views are the model turned.
    let facing = Mat::turn([0.0, 0.0, (view as i32 - Dir8::S as i32) as f32 * 45.0]);
    let mut out = Vec::with_capacity(model.bones.len() + 1);
    for i in 0..=model.bones.len() {
        let rest = i.checked_sub(1).map(|i| &model.bones[i]);
        let zero = [0.0; 3];
        let (mut at, mut turn, mut swell) =
            rest.map_or((zero, zero, zero), |b| (b.at, b.turn, b.swell));
        let mut tread = zero;
        if let Some((clip, t, _)) = clip {
            for track in clip.tracks.iter().filter(|k| bone(model, &k.bone) == i) {
                let v = value(track, clip.once, t);
                match track.of {
                    Motion::Move => at = add(at, v),
                    Motion::Turn => turn = add(turn, v),
                    Motion::Swell => swell = add(swell, v),
                    Motion::Tread => tread = add(tread, v),
                }
            }
        }
        let parent = match rest {
            None => Joint {
                at: zero,
                turn: facing,
                scale: [1.0; 3],
            },
            Some(b) => out[b.parent.as_ref().map_or(0, |p| bone(model, p)).min(i - 1)],
        };
        let mut tread = parent.turn.times(tread);
        if let Some((.., camera)) = clip {
            tread[1] /= camera.depth.max(0.1);
        }
        let from = add(parent.at, tread);
        out.push(Joint {
            at: add(from, parent.turn.times(each(parent.scale, at))),
            turn: parent.turn.then(&Mat::turn(turn)),
            scale: swell.map(|s| (1.0 + s).max(0.0)),
        });
    }
    out
}

/// The joints at a time of a clip. They travel by whole pixels from where they rest: a drawing that moves
/// as a whole is then the same drawing moved, and its lines do not crawl.
pub fn pose(model: &Model, clip: &Clip, t: f32, view: Dir8, camera: Camera) -> Vec<Joint> {
    let rest = joints(model, None, view);
    let mut now = joints(model, Some((clip, t, camera)), view);
    for (j, r) in now.iter_mut().zip(&rest) {
        let went = camera.flat(sub(j.at, r.at));
        // Halves go up, on both sides of 0: three steps of a pixel around it must not come out as 1, 2 and 0.
        let [dx, dy] = went.map(|d| (d * camera.px + 0.501).floor() / camera.px - d);
        j.at[0] += dx;
        j.at[2] -= dy;
    }
    now
}

pub fn rest(model: &Model) -> Vec<Joint> {
    joints(model, None, Dir8::S)
}
