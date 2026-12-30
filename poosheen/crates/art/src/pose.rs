//! Where the bones are at one drawing of a clip.

use crate::solve::Posed;
use crate::vec::{Mat, add, each, sub};
use content::Model;
use content::limb::Landing;
use content::model::{Clip, Motion, Shape, Track, V3};
use core_::geom::Dir8;
use std::collections::HashMap;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub at: V3,
    pub turn: Mat,
    pub scale: V3,
    /// Nothing of it is drawn farther along its x than this.
    pub ends: Option<f32>,
}

/// Fine enough not to be seen, and coarse enough that a pose a sway comes back to is the very same one.
fn grid(v: V3) -> V3 {
    v.map(|c| (c * 65536.0 + 0.5).floor() / 65536.0)
}

/// The picture plane: how many pixels to a tile of the model, its size included, and how much of the
/// ground's depth shows.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub px: f32,
    pub depth: f32,
    /// Looks up from below the ground, as still water sees what is over it.
    pub under: bool,
}

impl Camera {
    pub fn new(model: &Model, px: u16) -> Self {
        Self {
            px: f32::from(px.max(1)) * model.size,
            depth: 1.0 - model.front.clamp(0.0, 1.0),
            under: false,
        }
    }

    /// The one that looks down. It decides the pose, whoever looks at it.
    pub const fn upright(self) -> Self {
        Self {
            under: false,
            ..self
        }
    }

    /// Which way on the picture a height goes: up, or down where all hangs from the ground.
    pub const fn rise(&self) -> f32 {
        if self.under { 1.0 } else { -1.0 }
    }

    /// Tiles right and down on the picture.
    pub fn flat(&self, p: V3) -> [f32; 2] {
        [p[0], p[1] * self.depth + p[2] * self.rise()]
    }

    /// Away from the viewer.
    pub fn away(&self) -> V3 {
        let n = (1.0 + self.depth * self.depth).sqrt();
        [0.0, -1.0 / n, self.depth / n * self.rise()]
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

/// The numbers of all bones by name, for who asks for many.
pub struct Names<'a>(HashMap<&'a str, usize>);

impl<'a> Names<'a> {
    pub fn new(model: &'a Model) -> Self {
        let mut all = HashMap::with_capacity(model.bones.len());
        for (i, b) in model.bones.iter().enumerate() {
            all.entry(b.name.as_str()).or_insert(i + 1);
        }
        Self(all)
    }

    /// The same as [`bone`].
    pub fn of(&self, name: &str) -> usize {
        self.0.get(name).copied().unwrap_or(0)
    }
}

/// How many drawings a clip has where there are so many times as many as usual, for the same motion in the same time.
/// With none at all a loop stands still as it begins. What plays once keeps its first drawing and its last, for it stays
/// as it ends.
pub fn drawings(clip: &Clip, pace: f32) -> u16 {
    let least = if clip.once { 2 } else { 1 };
    if clip.frames <= 1 {
        return clip.frames;
    }
    (libm::roundf(f32::from(clip.frames) * pace) as u16).max(least)
}

/// The time of a drawing among so many, 0 to 1. A loop's last drawing leads into its first; a clip played once ends on
/// its final pose.
pub fn time(once: bool, drawings: u16, number: u16) -> f32 {
    let n = drawings.max(1);
    if once {
        f32::from(number.min(n - 1)) / f32::from((n - 1).max(1))
    } else {
        f32::from(number % n) / f32::from(n)
    }
}

/// What keys say at a time, eased between two of them.
pub(crate) fn keyed(keys: &[(f32, V3)], once: bool, t: f32) -> Option<V3> {
    let (&first, &last) = (keys.first()?, keys.last()?);
    let next = keys.iter().position(|k| k.0 > t);
    let (a, b) = match next {
        Some(0) if once => (first, first),
        Some(0) => ((last.0 - 1.0, last.1), first),
        Some(i) => (keys[i - 1], keys[i]),
        None if once => (last, last),
        None => (last, (first.0 + 1.0, first.1)),
    };
    let s = if b.0 - a.0 > 1e-6 {
        ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let s = s * s * (3.0 - 2.0 * s);
    Some(std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * s))
}

fn value(track: &Track, once: bool, t: f32) -> V3 {
    let mut out = [0.0; 3];
    for w in &track.waves {
        let s = libm::sinf(TAU * (f32::from(w.turns) * t + w.phase));
        for i in 0..3 {
            out[i] += w.amount[i] * s;
        }
    }
    keyed(&track.keys, once, t).map_or(out, |v| add(out, v))
}

/// Quantize animation controls, keeping authored rest angles and solved joints intact.
/// The zero-step, usual combination is the original drawing mode.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RigSnap {
    pub degrees: f32,
    /// None rounds travel relative to rest, false leaves motion continuous,
    /// true locks moving pivots to the projected game pixel grid.
    pub pixels: Option<bool>,
}

impl RigSnap {
    fn turn(self, rest: V3, turn: V3) -> V3 {
        if self.degrees > 0. {
            let step = self.degrees.clamp(0.1, 90.);
            add(rest, sub(turn, rest).map(|d| (d / step).round() * step))
        } else {
            turn
        }
    }
}

/// Where a bone is on its parent at some moment.
pub(crate) struct Local {
    /// The number of its parent. The root has none.
    pub parent: Option<usize>,
    at: V3,
    shift: V3,
    moving: bool,
    cheat: Mat,
    turn: Mat,
    swell: V3,
    tread: V3,
    upright: bool,
    ends: Option<f32>,
}

impl Local {
    /// The joint on that of its parent, where so much of the ground's depth shows.
    pub(crate) fn on(&self, parent: &Joint, facing: Mat, depth: f32) -> Joint {
        let mut tread = parent.turn.times(self.tread);
        tread[1] /= depth;
        let hidden = parent.scale.iter().all(|s| *s < 0.02);
        let from = if self.upright { facing } else { parent.turn };
        Joint {
            at: add(
                add(add(parent.at, tread), self.shift),
                parent.turn.times(each(parent.scale, self.at)),
            ),
            turn: from.then(&self.cheat).then(&self.turn),
            scale: (self.swell).map(|s| if hidden { 0.0 } else { (1.0 + s).max(0.0) }),
            ends: self.ends,
        }
    }

    /// How much farther it treads toward the viewer there than on ground seen in full.
    pub(crate) fn more(&self, parent: &Joint, depth: f32) -> f32 {
        let y = parent.turn.times(self.tread)[1];
        y / depth - y
    }
}

/// A model faces south; the other views are the model turned.
pub(crate) fn facing(view: Dir8) -> Mat {
    Mat::turn([0.0, 0.0, (view as i32 - Dir8::S as i32) as f32 * 45.0])
}

/// What the root is on.
pub(crate) const fn ground(facing: Mat) -> Joint {
    Joint {
        at: [0.0; 3],
        turn: facing,
        scale: [1.0; 3],
        ends: None,
    }
}

fn locals(
    model: &Model,
    names: &Names<'_>,
    clip: Option<(&Clip, f32)>,
    view: Dir8,
    snap: RigSnap,
) -> Vec<Local> {
    let eighths = view as i32 - Dir8::S as i32;
    // How much of its cheat a bone uses: fully from the side, not at all from the front or behind. Half
    // turned away it goes the other way, so that one ear does not hide behind the head there either.
    let cheats = match eighths.abs() {
        1 => 0.6,
        2 => 1.0,
        3 => -0.6,
        _ => 0.0,
    } * -eighths.signum() as f32;
    let moved: Vec<(usize, &Track)> = clip.map_or_else(Vec::new, |(c, _)| {
        // What moves a bone that is not there, such as a link's when nothing is linked, moves nothing.
        let tracks = c.tracks.iter().map(|k| (names.of(&k.bone), k));
        tracks.filter(|(i, k)| *i > 0 || k.bone == "root").collect()
    });
    let one = |i: usize| {
        let rest = i.checked_sub(1).map(|i| &model.bones[i]);
        let zero = [0.0; 3];
        let (mut at, mut turn, mut swell) =
            rest.map_or((zero, zero, zero), |b| (b.at, b.turn, b.swell));
        let mut tread = zero;
        let mut moving = false;
        let base = turn;
        if let Some((clip, t)) = clip {
            for (_, track) in moved.iter().filter(|k| k.0 == i) {
                moving |= !matches!(track.of, Motion::Swell);
                let v = value(track, clip.once, t);
                match track.of {
                    Motion::Move => at = add(at, v),
                    Motion::Turn => turn = add(turn, v),
                    Motion::Swell => swell = add(swell, v),
                    Motion::Tread => tread = add(tread, v),
                }
            }
        }
        Local {
            parent: rest.map(|b| b.parent.as_ref().map_or(0, |p| names.of(p)).min(i - 1)),
            at,
            moving,
            shift: zero,
            cheat: Mat::turn([0.0, 0.0, cheats * rest.map_or(0.0, |b| b.cheat)]),
            turn: Mat::turn(snap.turn(base, turn)),
            swell,
            tread,
            upright: rest.is_some_and(|b| b.upright),
            ends: rest.and_then(|b| b.ends),
        }
    };
    (0..=model.bones.len()).map(one).collect()
}

/// Where all bones are. `lands` is whether what lies where something comes down is taken there.
fn joints(
    model: &Model,
    clip: Option<(&Clip, f32, Camera)>,
    view: Dir8,
    lands: bool,
    snap: RigSnap,
) -> Vec<Joint> {
    let names = Names::new(model);
    let facing = facing(view);
    let ground = ground(facing);
    let chain = |locals: &[Local], depth: f32| {
        let mut out: Vec<Joint> = Vec::with_capacity(locals.len());
        for l in locals {
            let parent = l.parent.map_or(ground, |p| out[p]);
            out.push(l.on(&parent, facing, depth));
        }
        out
    };
    let mut own = locals(model, &names, clip.map(|(c, t, _)| (c, t)), view, snap);
    let Some((clip, t, camera)) = clip else {
        return chain(&own, 1.0);
    };
    let depth = camera.depth.max(0.1);
    let rest_pose = || chain(&locals(model, &names, None, view, snap), 1.0);
    // Quantize the drivers in screen space, before solving in uncompressed
    // space. Keep the correction on the local so follow() carries it through
    // a sinking hip. Rigid attachments just travel with their parent.
    let relative = snap.pixels.is_none() && snap.degrees > 0.;
    let rest = relative.then(rest_pose);
    if relative || snap.pixels == Some(true) {
        let mut screen: Vec<Joint> = Vec::with_capacity(own.len());
        for (i, l) in own.iter_mut().enumerate() {
            let parent = l.parent.map_or(ground, |p| screen[p]);
            let mut j = l.on(&parent, facing, depth);
            if l.moving {
                let origin = rest.as_ref().map_or([0.; 3], |r| r[i].at);
                let [dx, dy] = camera
                    .flat(sub(j.at, origin))
                    .map(|v| (v * camera.px + 0.501).floor() / camera.px - v);
                l.shift = [dx, 0., -dy];
                j.at = add(j.at, l.shift);
            }
            screen.push(j);
        }
    }
    if model.limbs.is_empty() && clip.goals.is_empty() {
        return chain(&own, depth);
    }
    // Limbs are as long as they are on ground that is not foreshortened, so they are solved there.
    let plain = chain(&own, 1.0);
    let rest = rest.unwrap_or_else(rest_pose);
    let mut posed = Posed::new(&own, plain, &rest, facing, depth);
    posed.solve(model, &names, clip, t);
    let mut out = posed.done();
    if lands {
        land(model, &names, clip, view, camera, &mut out, snap);
    }
    out
}

/// Takes what lies where something came down to that place, which is the same all through a clip.
fn land(
    model: &Model,
    names: &Names<'_>,
    clip: &Clip,
    view: Dir8,
    camera: Camera,
    out: &mut [Joint],
    snap: RigSnap,
) {
    let mut known: Vec<(&Landing, Option<V3>)> = Vec::new();
    for (i, g) in clip.goals.iter().enumerate() {
        let (Some(l), Some((_, made))) = (&g.lands, g.keys.first()) else {
            continue;
        };
        // The last wish is the one that counts.
        if clip.goals[i + 1..]
            .iter()
            .any(|o| o.lands.is_some() && o.bone == g.bone)
        {
            continue;
        }
        let there = known.iter().find(|k| k.0 == l).map(|k| k.1);
        let there = there.unwrap_or_else(|| {
            let hits = model.clips.get(&l.clip).and_then(|c| {
                let then = joints(model, Some((c, l.time, camera)), view, false, snap);
                let of: Vec<usize> = l.of.iter().map(|b| names.of(b)).collect();
                lowest(model, names, &then, &of)
            });
            known.push((l, hits));
            hits
        });
        let bone = names.of(&g.bone);
        if let (Some(there), true) = (there, bone > 0) {
            let made = add(out[0].at, facing(view).times(*made));
            let mut by = sub(there, made);
            // What is driven into the ground breaks it there, and not above.
            by[2] = there[2] - out[0].at[2];
            out[bone].at = add(out[bone].at, by);
        }
    }
}

/// The lowest place of what is on some bones or hangs on them. Of places about as low as each other, the middle. How high
/// it is only counts below the ground.
fn lowest(model: &Model, names: &Names<'_>, joints: &[Joint], of: &[usize]) -> Option<V3> {
    const AS_LOW: f32 = 0.05;
    let up = |b: &usize| {
        let parent = b.checked_sub(1).map(|b| model.bones[b].parent.as_deref());
        parent.map(|p| p.map_or(0, |p| names.of(p)))
    };
    let on = |b: usize| std::iter::successors(Some(b), up).any(|b| of.contains(&b));
    // How low each comes, and where its middle is.
    let mut all: Vec<(f32, V3)> = Vec::new();
    for p in model
        .parts
        .iter()
        .filter(|p| !model.skins[p.skin].is_mark())
    {
        let b = names.of(&p.bone);
        let j = &joints[b];
        if j.scale.iter().any(|s| *s < 0.02) || !on(b) {
            continue;
        }
        let own = Mat::turn(p.turn);
        for x in if p.mirror { vec![1.0, -1.0] } else { vec![1.0] } {
            let place = |v: V3| {
                let v = each(j.scale, [v[0] * x, v[1], v[2]]);
                add(j.at, j.turn.times(v))
            };
            let mut push = |at: V3, deep: f32| all.push((at[2] - deep, at));
            match p.shape {
                Shape::Limb { to, from_r, to_r }
                | Shape::Bough {
                    to, from_r, to_r, ..
                } => {
                    push(place(p.at), from_r * j.scale[2]);
                    if p.toward.is_none() {
                        push(place(add(p.at, own.times(to))), to_r * j.scale[2]);
                    }
                }
                shape => {
                    let down = j.turn.flipped().times([0.0, 0.0, -1.0]);
                    let down = each(j.scale, down);
                    let down = own.flipped().times([down[0] * x, down[1], down[2]]);
                    push(place(p.at), shape.reach(down));
                }
            }
        }
    }
    let low = all.iter().map(|v| v.0).reduce(f32::min)?;
    all.retain(|v| v.0 < low + AS_LOW);
    let n = all.len() as f32;
    let [x, y, _] = all.iter().fold([0.0; 3], |a, v| add(a, v.1)).map(|v| v / n);
    Some([x, y, low.min(0.0)])
}

/// The joints at a time of a clip. They travel by whole pixels from where they rest: a drawing that moves
/// as a whole is then the same drawing moved, and its lines do not crawl.
pub fn pose(model: &Model, clip: &Clip, t: f32, view: Dir8, camera: Camera) -> Vec<Joint> {
    RigSnap::default().pose(model, clip, t, view, camera)
}

impl RigSnap {
    pub fn pose(
        self,
        model: &Model,
        clip: &Clip,
        t: f32,
        view: Dir8,
        camera: Camera,
    ) -> Vec<Joint> {
        let camera = camera.upright();
        let mut now = joints(model, Some((clip, t, camera)), view, true, self);
        if self == Self::default() {
            let rest = joints(model, None, view, false, self);
            for (j, r) in now.iter_mut().zip(&rest) {
                let went = camera.flat(sub(j.at, r.at));
                // Halves go up, on both sides of 0: three steps of a pixel around it must not come out as 1, 2 and 0.
                let [dx, dy] = went.map(|d| (d * camera.px + 0.501).floor() / camera.px - d);
                j.at[0] += dx;
                j.at[2] -= dy;
                j.at = grid(j.at);
                j.scale = grid(j.scale);
                j.turn = Mat(j.turn.0.map(grid));
            }
        }
        // A rigid eye pivot is a point on the finished head. Independent
        // travel rounding above can otherwise move it a pixel when the head
        // turns. Preserve authored gaze motion and the aperture's own scale.
        for mark in model.marks.iter().filter(|m| m.keep) {
            let Some(parent) = mark.on.as_deref() else {
                continue;
            };
            let own = bone(model, &mark.bone);
            if own == 0 || !crate::face::socket(model, mark) {
                continue;
            }
            let socket = &model.bones[own - 1];
            if socket.parent.as_deref().unwrap_or("root") != parent
                || clip
                    .tracks
                    .iter()
                    .any(|k| k.bone == mark.bone && matches!(k.of, Motion::Move | Motion::Tread))
            {
                continue;
            }
            let head = now[bone(model, parent)];
            now[own].at = add(head.at, head.turn.times(each(head.scale, socket.at)));
        }
        now
    }
}

/// The same between the drawings and not held to pixels: for what is not drawn in them. It faces south.
pub fn free(model: &Model, clip: &Clip, t: f32, camera: Camera) -> Vec<Joint> {
    joints(
        model,
        Some((clip, t, camera)),
        Dir8::S,
        true,
        RigSnap::default(),
    )
}

/// The time of a clip, 0 to 1, so many seconds after it began. At the moment a drawing comes up it is the [`time`] of
/// that drawing; one that plays once then stays at its end.
pub fn moment(clip: &Clip, seconds: f64) -> f32 {
    let along = seconds / f64::from(clip.seconds.max(0.01));
    if clip.once {
        let n = f64::from(clip.frames.max(1));
        (along * n / (n - 1.0).max(1.0)).clamp(0.0, 1.0) as f32
    } else {
        along.rem_euclid(1.0) as f32
    }
}

pub fn rest(model: &Model) -> Vec<Joint> {
    joints(model, None, Dir8::S, false, RigSnap::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec::len;
    use content::Content;

    /// Where a drawing is, the free pose is as well, but for the way to the next whole pixel.
    #[test]
    fn the_free_pose_goes_through_every_drawing() {
        let content = Content::embedded().expect("content");
        let mut seen = 0;
        for (_, name, model) in content.models.iter() {
            let camera = Camera::new(model, 32);
            for (word, clip) in &model.clips {
                for f in 0..clip.frames {
                    let drawn = pose(
                        model,
                        clip,
                        time(clip.once, clip.frames, f),
                        Dir8::S,
                        camera,
                    );
                    let seconds = f64::from(clip.seconds) * f64::from(f) / f64::from(clip.frames);
                    let free = free(model, clip, moment(clip, seconds + 1e-7), camera);
                    for (a, b) in drawn.iter().zip(&free) {
                        let [x, y] = camera.flat(sub(a.at, b.at));
                        let off = x.abs().max(y.abs()) * camera.px;
                        assert!(off < 0.6, "{name} {word} {f}: {off} pixels off");
                        let turned = (0..3).map(|i| len(sub(a.turn.0[i], b.turn.0[i])));
                        assert!(
                            turned.fold(0.0, f32::max) < 2e-3,
                            "{name} {word} {f} turned"
                        );
                        assert!(len(sub(a.scale, b.scale)) < 2e-3, "{name} {word} {f} sized");
                    }
                    seen += 1;
                }
            }
        }
        assert!(seen > 1000);
    }
}
