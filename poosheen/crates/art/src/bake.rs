//! One drawing of a model.

use crate::depth::Behind;
use crate::face::{Dot, Stamp, near, stamps};
use crate::grain::relief;
use crate::line::{Drawn, Line, Scene};
use crate::pose::{Camera, Joint, Names, drawings, pose, rest, time};
use crate::sheet::{Bitmap, Cover, Texel};
use crate::solid::{Placed, Plan, Solid};
use crate::trace::{Frame, Layer, NOTHING, start};
use crate::vec::{add, dot, mul, unit};
use content::model::{Clip, Grain, Skin, V3};
use content::{Model, Ramp, Ref, Shed};
use core_::geom::{Dir8, Point};

/// How far a mark may be moved along the picture to stay on the face, nearest first.
const SHIFTS: [i32; 5] = [0, -1, 1, -2, 2];

/// A step of the ramp, as a share of a texel's tone.
pub const STEP: f32 = 255.0 / 6.0;

/// A model prepared for baking, at one size.
pub struct Baker<'a> {
    model: &'a Model,
    plan: Plan,
    camera: Camera,
    px: u16,
    /// See [`Baker::paced`].
    pace: f32,
}

/// The room a clip needs in one view, the same for all its drawings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub w: u16,
    pub h: u16,
    pub pivot: Point,
}

/// How far [`Baker::room_soon`] got.
#[derive(Clone, Copy, Debug, Default)]
pub struct Measured {
    drawings: u16,
    all: Option<Frame>,
}

/// Something that burns or sends up light, on a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    /// The middle of its foot, in pixels right and down from the pivot.
    pub foot: Point,
    /// Half its width in pixels.
    pub half: f32,
    /// Its height in pixels.
    pub high: f32,
    pub ramp: Ref<Ramp>,
    /// What it gives off. A beam of light gives off none.
    pub sheds: Option<Shed>,
    pub beam: bool,
}

/// A bitmap and what its lines are, for looking into them.
pub struct Drawing {
    pub bitmap: Bitmap,
    pub lines: Vec<Option<Line>>,
}

impl<'a> Baker<'a> {
    pub fn new(model: &'a Model, px: u16) -> Self {
        Self {
            model,
            plan: Plan::new(model, false),
            camera: Camera::new(model, px),
            px,
            pace: 1.0,
        }
    }

    /// The same with so many times the drawings to each motion, which takes as long as before: see [`drawings`].
    #[must_use]
    pub const fn paced(mut self, pace: f32) -> Self {
        self.pace = pace;
        self
    }

    fn many(&self, clip: &Clip) -> u16 {
        drawings(clip, self.pace)
    }

    fn time(&self, clip: &Clip, frame: u16) -> f32 {
        time(clip.once, self.many(clip), frame)
    }

    /// The same model as still water sees it: from as far below the ground as the viewer is above it. A pixel's row is
    /// that of the ground right under what it shows, and as much farther down as that is high.
    pub fn mirrored(model: &'a Model, px: u16) -> Self {
        let mut baker = Self::new(model, px);
        baker.camera.under = true;
        baker
    }

    pub const fn px(&self) -> u16 {
        self.px
    }

    /// A clip by name. A model without it stands idle instead, so any clip can be asked of any model.
    fn clip(&self, name: &str) -> Option<&'a Clip> {
        self.model
            .clips
            .get(name)
            .or_else(|| self.model.clips.get("idle"))
    }

    fn view(&self, view: Dir8) -> Dir8 {
        if self.model.views == 1 { Dir8::S } else { view }
    }

    fn solids(&self, clip: &Clip, frame: u16, view: Dir8) -> (Vec<Joint>, Vec<Solid>) {
        let joints = pose(self.model, clip, self.time(clip, frame), view, self.camera);
        let solids = Solid::all(self.model, &self.plan, &joints, self.camera);
        (joints, solids)
    }

    fn frame(&self, clip: &Clip, view: Dir8) -> Frame {
        Self::framed(self.reach(clip, view, 0..self.many(clip)))
    }

    /// How far some of its drawings reach.
    fn reach(&self, clip: &Clip, view: Dir8, drawings: std::ops::Range<u16>) -> Option<Frame> {
        drawings
            .flat_map(|f| self.solids(clip, f, view).1)
            .filter_map(|s| s.reach(self.camera))
            .map(|r| Frame::of(r, self.camera.px))
            .reduce(Frame::with)
    }

    fn framed(all: Option<Frame>) -> Frame {
        let empty = Frame {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        };
        let all = all.unwrap_or(empty);
        // One pixel for the outline and one that stays empty.
        Frame {
            x0: all.x0 - 2,
            y0: all.y0 - 2,
            x1: all.x1 + 2,
            y1: all.y1 + 2,
        }
    }

    /// Where the joint of a bone is on the picture, in pixels right and down from the pivot, and how high above
    /// the ground. For what is held, thrown or hit there.
    pub fn spot(&self, clip: &str, frame: u16, view: Dir8, on: &str) -> Option<(Point, i32)> {
        let i = self.model.bones.iter().position(|b| b.name == on)? + 1;
        let clip = self.clip(clip)?;
        let view = self.view(view);
        let at = pose(self.model, clip, self.time(clip, frame), view, self.camera)[i].at;
        // Halves go up, as in the pose: what rests on one must not jump about it.
        let whole = |v: f32| (v * self.camera.px + 0.501).floor();
        let [x, y] = self.camera.flat(at).map(whole);
        let high = whole(at[2]) as i32;
        Some((Point::new(x as i32, y as i32), high))
    }

    /// What burns or beams in each drawing of a clip. None of it is on the pictures.
    pub fn fires(&self, clip: &str, view: Dir8) -> Vec<Vec<Fire>> {
        let Some(c) = self.clip(clip) else {
            return Vec::new();
        };
        if !self.model.skins.iter().any(|s| s.is_mark()) {
            return Vec::new();
        }
        let plan = Plan::new(self.model, true);
        let px = self.camera.px;
        (0..self.many(c))
            .map(|f| {
                let t = self.time(c, f);
                let joints = pose(self.model, c, t, self.view(view), self.camera);
                let solids = Solid::all(self.model, &plan, &joints, self.camera);
                let fire = |s: &Solid| {
                    let [left, top, right, low] = s.reach(self.camera)?;
                    let part = &self.model.parts[s.pieces.first()?.part];
                    // Clips put a flame out by making it as good as nothing.
                    let half = (right - left) * px * 0.5;
                    let skin = &self.model.skins[part.skin];
                    (half > 0.4).then(|| Fire {
                        foot: Point::new(
                            ((left + right) * px * 0.5).floor() as i32,
                            (low * px).floor() as i32,
                        ),
                        half,
                        high: (low - top) * px,
                        ramp: skin.ramp,
                        sheds: skin.sheds.clone(),
                        beam: skin.beams,
                    })
                };
                solids.iter().filter_map(fire).collect()
            })
            .collect()
    }

    pub fn room(&self, clip: &str, view: Dir8) -> Room {
        self.clip(clip).map_or(
            Room {
                w: 0,
                h: 0,
                pivot: Point::new(0, 0),
            },
            |c| room(&self.frame(c, self.view(view))),
        )
    }

    /// The same bit by bit: looks at one drawing more, and has it once all were looked at.
    pub fn room_soon(&self, clip: &str, view: Dir8, so_far: &mut Measured) -> Option<Room> {
        let Some(c) = self.clip(clip) else {
            return Some(self.room(clip, view));
        };
        let i = so_far.drawings;
        if i < self.many(c) {
            let more = self.reach(c, self.view(view), i..i + 1);
            so_far.all = so_far.all.into_iter().chain(more).reduce(Frame::with);
            so_far.drawings += 1;
        }
        (so_far.drawings >= self.many(c)).then(|| room(&Self::framed(so_far.all)))
    }

    pub fn bake(&self, clip: &str, frame: u16, view: Dir8) -> Bitmap {
        self.draw(clip, frame, view).bitmap
    }

    pub fn draw(&self, clip: &str, frame: u16, view: Dir8) -> Drawing {
        let view = self.view(view);
        match self.clip(clip) {
            Some(c) => self.drawing(c, frame, view, self.frame(c, view)),
            None => Drawing {
                bitmap: Bitmap::default(),
                lines: Vec::new(),
            },
        }
    }

    /// All drawings of a clip in one view.
    pub fn strip(&self, clip: &str, view: Dir8) -> Vec<Bitmap> {
        let view = self.view(view);
        let Some(c) = self.clip(clip) else {
            return Vec::new();
        };
        let frame = self.frame(c, view);
        // Bones move by whole pixels, so a sway stands still for a drawing or comes back to where it was.
        // That is the same drawing again, unless its colors move by themselves.
        let flows = self.model.skins.iter().any(|s| s.flow.is_some());
        // Bones that carry nothing but a flame do not count: that is on no picture.
        let seen = self.seen();
        let mut poses: Vec<Vec<Joint>> = Vec::new();
        let mut strip: Vec<Bitmap> = Vec::new();
        for f in 0..self.many(c) {
            let mut now = pose(self.model, c, self.time(c, f), view, self.camera);
            let mut on = seen.iter();
            now.retain(|_| on.next().copied().unwrap_or(false));
            let known = poses.iter().position(|then| *then == now);
            let known = known.filter(|_| !flows);
            let bitmap = match known {
                Some(i) => strip[i].clone(),
                None => self.drawing(c, f, view, frame).bitmap,
            };
            strip.push(bitmap);
            poses.push(now);
        }
        strip
    }

    /// Which joints decide how a drawing looks.
    fn seen(&self) -> Vec<bool> {
        let mut seen = vec![false; self.model.bones.len() + 1];
        let names = Names::new(self.model);
        let mut see = |name: &str| seen[names.of(name)] = true;
        let drawn = |p: &&content::model::Part| !self.model.skins[p.skin].is_mark();
        for p in self.model.parts.iter().filter(drawn) {
            see(&p.bone);
            p.toward.iter().chain(&p.and).for_each(|b| see(b));
        }
        for m in &self.model.marks {
            see(&m.bone);
            m.on.iter().for_each(|b| see(b));
        }
        seen
    }

    fn drawing(&self, clip: &Clip, number: u16, view: Dir8, frame: Frame) -> Drawing {
        let (joints, solids) = self.solids(clip, number, view);
        let skin = |s: &Solid| {
            s.pieces
                .first()
                .map(|m| &self.model.skins[self.model.parts[m.part].skin])
        };
        let layers = Layer::all(&solids, self.camera, clip.above, frame, |s| {
            skin(&solids[s]).is_none_or(|k| k.sheer <= 0.0)
        });
        let bare: Vec<bool> = solids
            .iter()
            .map(|s| skin(s).is_some_and(|k| k.bare || k.pressed || k.sheer > 0.0))
            .collect();
        let tufted: Vec<bool> = solids
            .iter()
            .map(|s| skin(s).is_some_and(|k| matches!(k.grain, Some(Grain::Leaves(_)))))
            .collect();
        let top = nearest(&layers, frame, |s, x, y| {
            skin(&solids[s]).is_none_or(|k| k.sheer <= sieve(x, y))
        });
        let lines = Scene {
            frame,
            layers: &layers,
            top: &top,
            bare: &bare,
            ground: self.model.ground,
            tufted: &tufted,
            joints: &self.plan.joined(&solids, self.camera),
        }
        .lines();

        let paint = Paint {
            baker: self,
            solids: &solids,
            layers: &layers,
            frame,
            top: &top,
            behind: Behind::new(&solids, &layers, frame, self.camera),
            marks: self.marks(&joints),
            time: self.time(clip, number),
        };
        let room = room(&frame);
        let mut bitmap = Bitmap::new(room.w, room.h, room.pivot);
        if !self.camera.under {
            bitmap.parts = crate::cast::parts(self.model, &solids, self.camera);
        }
        let mut lines = lines;
        let mut i = 0;
        for y in frame.y0..frame.y1 {
            for x in frame.x0..frame.x1 {
                let beyond = |s: usize, x: i32, y: i32| layers[s].beyond(x, y, self.camera);
                // The line of what lies past the end is the neighbour's, but what it would cover here is not.
                lines[i] = lines[i].filter(|d| !beyond(d.solid, d.x, d.y));
                bitmap.texels[i] = match (lines[i], top[i]) {
                    (_, Some(s)) if beyond(usize::from(s), x, y) => Texel::default(),
                    (Some(d), here) => paint.line(d, here.map(|h| (usize::from(h), x, y))),
                    (None, Some(s)) => paint.surface(usize::from(s), x, y),
                    (None, None) => Texel::default(),
                };
                i += 1;
            }
        }
        let mut lines: Vec<_> = lines
            .into_iter()
            .zip(&bitmap.texels)
            .map(|(d, t)| d.filter(|_| t.cover != Cover::None).map(|d| d.line))
            .collect();
        self.stamp(
            &joints,
            &solids,
            &layers,
            &top,
            frame,
            &mut bitmap,
            &mut lines,
        );
        Drawing { bitmap, lines }
    }

    /// Marks that are plain paint, by the bone they are on.
    fn marks(&self, joints: &[Joint]) -> Vec<(usize, usize, Placed)> {
        let mut out = Vec::new();
        let names = Names::new(self.model);
        for m in &self.model.marks {
            if m.keep || self.px < m.from {
                continue;
            }
            let own = names.of(&m.bone);
            let on = m.on.as_ref().map_or(own, |b| names.of(b));
            for mirrored in [false, true] {
                if !mirrored || m.mirror {
                    let placed =
                        Placed::new(m.shape, m.at, m.turn, mirrored, &joints[own], self.camera);
                    out.extend(placed.map(|p| (on, m.skin, p)));
                }
            }
        }
        out
    }

    fn stamp(
        &self,
        joints: &[Joint],
        solids: &[Solid],
        layers: &[Layer],
        top: &[Option<u16>],
        frame: Frame,
        bitmap: &mut Bitmap,
        lines: &mut [Option<Line>],
    ) {
        let stamps = stamps(self.model, joints, self.camera, self.px);
        let solid = |s: &Stamp, lines: &[Option<Line>], x: i32, y: i32| {
            let i = frame.index(x, y)?;
            let t = usize::from(top[i]?);
            let hidden = matches!(lines[i], Some(Line::Outline | Line::Overlap));
            (!hidden && solids[t].pieces.iter().any(|m| m.bone == s.on)).then_some((i, t))
        };
        // The solid each is on, and how well it fits there moved so many pixels along.
        let place = |s: &Stamp| {
            let solid = |x: i32, y: i32| solid(s, lines, x, y);
            // Only on the side that is turned this way.
            if dot(s.out, self.camera.away()) > -0.02 {
                return None;
            }
            let from = start(s.at.0, s.at.1, self.camera);
            let to_middle: V3 = std::array::from_fn(|i| s.middle[i] - from[i]);
            let depth = dot(to_middle, self.camera.away());
            // At the rim the middle itself may be just outside: then a pixel nearer the bone decides.
            let mut found = None;
            for shift in SHIFTS {
                let Some((_, t)) = solid(s.at.0 + shift, s.at.1) else {
                    continue;
                };
                let surface = layers[t].at(s.at.0 + shift, s.at.1);
                if (surface - depth).abs() < s.within + shift.abs() as f32 * 0.08 {
                    found = Some(t);
                    break;
                }
            }
            let t = found?;
            // An eye that touches the outline is lost in it, so a pixel of face beside it counts too.
            let fits = |shift: i32| {
                let on = |x: i32, y: i32| solid(x, y).is_some_and(|(_, u)| u == t);
                let at = || s.pixels.iter().map(|p| (p.at.0 + shift, p.at.1));
                let whole = at().filter(|&(x, y)| on(x, y)).count();
                let free = at().filter(|&(x, y)| on(x - 1, y) && on(x + 1, y)).count();
                whole * 2 + free
            };
            Some((t, SHIFTS.map(fits)))
        };
        let places: Vec<Option<(usize, [usize; 5])>> = stamps.iter().map(place).collect();
        let best = |fits: [usize; 5]| {
            let all = SHIFTS.into_iter().zip(fits);
            all.max_by_key(|&(k, n)| (n, -k.abs())).map_or(0, |b| b.0)
        };
        let mut shifts: Vec<i32> = places.iter().map(|p| p.map_or(0, |p| best(p.1))).collect();
        // Two eyes that would each be moved into the other keep their distance, and are moved as one.
        for i in 1..stamps.len() {
            if let (Some(a), Some(b)) = (places[i - 1], places[i])
                && stamps[i].paired
                && stamps[i].meets(shifts[i], &stamps[i - 1], shifts[i - 1])
            {
                let both = best(std::array::from_fn(|k| a.1[k] + b.1[k]));
                (shifts[i - 1], shifts[i]) = (both, both);
            }
        }
        let ramp = |skin: usize| self.model.skins[skin].ramp.index;
        let placed = || stamps.iter().zip(&places).zip(&shifts);
        let lights: Vec<_> = placed()
            .filter(|((_, place), _)| place.is_some())
            .flat_map(|((s, _), shift)| {
                let lit = s.pixels.iter().find(|p| Some(p.skin) != s.dark);
                let ramp = lit.map(|p| ramp(p.skin));
                s.lit(*shift).into_iter().map(move |at| (at, ramp, s))
            })
            .collect();
        for ((s, place), &shift) in placed() {
            let Some((t, _)) = *place else { continue };
            // A tooth right under an eye of its own color would be part of the eye.
            let lost = |p: &Dot| {
                let at = (p.at.0 + shift, p.at.1);
                let gives_way = |to: &Stamp| {
                    let above = to.own != s.own && to.at.1 < s.at.1;
                    to.dark.is_some() || above && to.pixels.len() > s.pixels.len()
                };
                s.dark.is_none()
                    && (lights.iter())
                        .any(|l| near(l.0, at) && l.1 == Some(ramp(p.skin)) && gives_way(l.2))
            };
            let here: Vec<_> = s
                .pixels
                .iter()
                .filter(|p| !lost(p))
                .filter_map(|p| Some((*p, solid(s, lines, p.at.0 + shift, p.at.1)?)))
                .filter(|(_, (_, u))| *u == t)
                .map(|(p, (i, _))| (p, i))
                .collect();
            for (p, i) in here {
                let skin = &self.model.skins[p.skin];
                lines[i] = None;
                let texel = &mut bitmap.texels[i];
                texel.ramp = skin.ramp.index.to_le_bytes();
                texel.tone = p.tone;
                texel.cover = Cover::Full;
                texel.shine = byte(skin.shine);
                texel.polish = byte(skin.polish);
                texel.glow = byte(skin.glow);
            }
        }
    }
}

/// Left, top, right and bottom of a model at rest on the picture, in tiles from where it stands.
pub fn measure(model: &Model) -> [f32; 4] {
    around(model, |_| true)
}

/// The same of a way in, whose height is that of the arch over its middle: a chimney or whatever grows beside it does not
/// make a door higher.
pub fn measure_way(model: &Model) -> [f32; 4] {
    const MIDDLE: f32 = 0.2;
    let [left, _, right, bottom] = measure(model);
    let middle = MIDDLE / model.size.max(0.01);
    let [_, top, _, _] = around(model, |r| r[0] < middle && r[2] > -middle);
    [left, top, right, bottom]
}

fn around(model: &Model, counts: impl Fn(&[f32; 4]) -> bool) -> [f32; 4] {
    let camera = Camera::new(model, 32);
    Solid::all(model, &Plan::new(model, false), &rest(model), camera)
        .iter()
        .filter_map(|s| s.reach(camera))
        .filter(counts)
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .unwrap_or_default()
        .map(|v| v * model.size)
}

fn room(frame: &Frame) -> Room {
    Room {
        w: frame.wide() as u16,
        h: frame.high() as u16,
        pivot: Point::new(-frame.x0, -frame.y0),
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Thresholds that leave out an even share of pixels.
fn sieve(x: i32, y: i32) -> f32 {
    const ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (f32::from(ORDER[y.rem_euclid(4) as usize][x.rem_euclid(4) as usize]) + 0.5) / 16.0
}

/// The nearest solid of each pixel of the frame. `shows` says whether a solid is there at all.
fn nearest(
    layers: &[Layer],
    frame: Frame,
    shows: impl Fn(usize, i32, i32) -> bool,
) -> Vec<Option<u16>> {
    let mut top = vec![None; frame.wide() * frame.high()];
    let mut depth = vec![NOTHING; top.len()];
    for (s, layer) in layers.iter().enumerate() {
        let f = layer.frame;
        let mut i = 0;
        for y in f.y0..f.y1 {
            for x in f.x0..f.x1 {
                let d = layer.away[i];
                i += 1;
                if d == NOTHING || !shows(s, x, y) {
                    continue;
                }
                if let Some(k) = frame.index(x, y)
                    && d < depth[k]
                {
                    depth[k] = d;
                    top[k] = Some(s as u16);
                }
            }
        }
    }
    top
}

struct Paint<'a> {
    baker: &'a Baker<'a>,
    solids: &'a [Solid],
    layers: &'a [Layer],
    frame: Frame,
    /// The nearest solid of each pixel.
    top: &'a [Option<u16>],
    behind: Behind,
    marks: Vec<(usize, usize, Placed)>,
    /// Of the clip, 0 to 1.
    time: f32,
}

/// The ramp of a skin at a place and a time.
fn ramp(skin: &Skin, world: V3, time: f32) -> [u8; 2] {
    let ramp = skin.flow.as_ref().map_or(skin.ramp, |f| {
        let n = f.ramps.len();
        let along = (world[2] + world[0] * 0.5) / f.band - time * n as f32 * f32::from(f.turns);
        f.ramps[(along.floor() as i32).rem_euclid(n as i32) as usize]
    });
    ramp.index.to_le_bytes()
}

impl Paint<'_> {
    /// Whether what a pixel shows is pressed into the ground.
    fn pressed(&self, x: i32, y: i32) -> bool {
        let model = self.baker.model;
        let top = self.frame.index(x, y).and_then(|i| self.top[i]);
        let first = top.and_then(|s| self.solids[usize::from(s)].pieces.first());
        first.is_some_and(|m| model.skins[model.parts[m.part].skin].pressed)
    }

    /// How the ground of a hollow lies, whose shape would lie like this if it were laid there instead. The sides of most
    /// are narrower than a pixel, so whatever is at the rim slopes down from it.
    fn hollow(&self, x: i32, y: i32, normal: V3) -> V3 {
        const RIM: f32 = 0.3;
        let mut lies = [-normal[0], -normal[1], normal[2].max(0.2)];
        for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
            if !self.pressed(x + dx, y + dy) {
                lies[0] -= RIM * dx as f32;
                lies[1] -= RIM * dy as f32;
            }
        }
        unit(lies)
    }

    /// A line: the ink of what it is the rim of, or, where things merely touch or fold, the surface itself
    /// some steps darker. So lines grow fainter toward where two things become one.
    fn line(&self, d: Drawn, here: Option<(usize, i32, i32)>) -> Texel {
        if let Line::Seam | Line::Fold = d.line {
            // Nothing is behind a pinhole: it is closed with what is around it.
            let (s, x, y) = here.unwrap_or((d.solid, d.x, d.y));
            let mut t = self.surface(s, x, y);
            let down = if d.line == Line::Seam { 2.0 } else { 1.5 };
            t.tone = (f32::from(t.tone) - down * STEP).max(0.0) as u8;
            t.shine = 0;
            return t;
        }
        Texel {
            cover: Cover::Line,
            tone: 0,
            shine: 0,
            polish: 0,
            glow: 0,
            ..self.surface(d.solid, d.x, d.y)
        }
    }

    fn surface(&self, s: usize, x: i32, y: i32) -> Texel {
        let camera = self.baker.camera;
        let solid = &self.solids[s];
        let away = camera.away();
        let first = self.layers[s].at(x, y);
        let world = add(start(x, y, camera), mul(away, first));
        let through = self
            .behind
            .through_all(self.solids, self.layers, (x, y), first);
        let all = if solid.pieces.len() >= Solid::MOST {
            u64::MAX
        } else {
            (1 << solid.pieces.len()) - 1
        };
        let near = solid.near(world, all, 0.5 / camera.px);
        let (_, touch) = solid.distance(world, near);
        let m = &solid.pieces[touch.member];
        let placed = touch.cut.map_or(&m.placed, |c| &m.cuts[c].1);
        // The slope over most of a pixel, so that what is smaller than one does not flicker in the light.
        let e = 0.35 / camera.px;
        let mut normal = [0.0; 3];
        for k in [
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [1.0; 3],
        ] {
            let (d, _) = solid.distance(add(world, mul(k, e)), near);
            normal = add(normal, mul(k, d));
        }
        let mut normal = unit(normal);
        let toward = dot(normal, away);
        if toward > 0.0 {
            // Sampled at a filled notch or a skimmed rim: it cannot face away and be seen.
            normal = unit(add(normal, mul(away, -toward * 1.01)));
        }

        let mut skin = self.baker.model.parts[m.part].skin;
        if let Some(c) = touch.cut {
            skin = m.cuts[c].0;
        } else {
            for (on, painted, mark) in &self.marks {
                if *on == m.bone && mark.distance(mark.inside(world)) <= 0.0 {
                    skin = *painted;
                }
            }
        }
        let skin = &self.baker.model.skins[skin];
        let mut tone = 128.0;
        if skin.pressed {
            normal = self.hollow(x, y, normal);
            // Less light finds its way down there.
            if skin.glow <= 0.0 {
                tone -= STEP;
            }
        }
        if camera.under {
            // No light finds its way to what looks down.
            tone -= (-normal[2]).max(0.0) * 1.5 * STEP;
        }
        if let Some(faces) = placed.faces.as_ref().filter(|_| touch.cut.is_none()) {
            // A face is flat up to its edge, and the edge catches the light: the more, the smoother it is.
            let inside = placed.inside(world);
            if solid.softest <= 0.0 {
                normal = unit(placed.way_out(faces.facing(inside)));
            }
            let step = |v: V3| placed.way_in(mul(v, 1.0 / camera.px));
            let (right, down) = (step([1.0, 0.0, 0.0]), step([0.0, 0.0, -1.0]));
            let sight = placed.way_in(away);
            if faces.edge(inside, sight, right, down) {
                tone += (0.6 + skin.polish) * STEP;
            } else if let Some((near, far)) = faces.crossed(inside, sight, 0.0) {
                // Clear as it is, the more of it one looks through, the darker it is.
                let deep = ((far - near) / faces.wide()).min(1.0);
                tone += (0.5 - deep) * 1.2 * skin.polish * STEP;
            }
        }
        if let Some(grain) = skin.grain {
            let r = relief(
                grain,
                &placed.shape,
                placed.inside(world),
                placed.way_in(normal),
                1.0 / (camera.px * placed.scale),
            );
            tone += r.tone * STEP;
            if r.lean != [0.0; 3] {
                normal = unit(add(normal, placed.way_out(r.lean)));
            }
        }
        Texel {
            ramp: ramp(skin, world, self.time),
            tone: tone.clamp(0.0, 255.0) as u8,
            cover: Cover::Full,
            normal: normal.map(|v| (128.0 + v * 127.0).round() as u8),
            height: if skin.pressed {
                0
            } else {
                (world[2] * camera.px).round().clamp(0.0, 255.0) as u8
            },
            shine: byte(skin.shine),
            polish: byte(skin.polish),
            glow: byte(skin.glow),
            // Models that show more of their front are as deep as they are, not as they look.
            deep: (through * -away[1] * camera.px).round().clamp(1.0, 255.0) as u8,
        }
    }
}
