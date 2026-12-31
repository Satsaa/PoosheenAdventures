//! One drawing of a model.

use crate::depth::Behind;
use crate::face::{Dot, near, stamps};
use crate::grain::relief;
use crate::line::{Drawn, Line, Scene};
use crate::pose::{Camera, Joint, Names, RigSnap, drawings, rest, time};
use crate::sheet::{Bitmap, Cover, Texel};
use crate::solid::{Placed, Plan, Solid};
use crate::trace::{Frame, Layer, NOTHING, Sampling, start};
use crate::vec::{add, dot, mul, unit};
use content::model::{Clip, Grain, Shape, Skin, V3};
use content::{Model, Ramp, Ref, Shed};
use core_::geom::{Dir8, Point};

/// A step of the ramp, as a share of a texel's tone.
pub const STEP: f32 = 255.0 / 6.0;

/// Sampling controls used by foreground and background sprite bakers.
/// The extra passes are opt-in. Area gates trim and balance, and balance
/// gates local corner directions. Preserve the underlying choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Raster {
    pub ink: bool,
    pub continuous: bool,
    pub area: bool,
    pub trim: bool,
    pub balance: bool,
    pub local: bool,
}

impl Default for Raster {
    fn default() -> Self {
        Self {
            ink: true,
            continuous: true,
            area: false,
            trim: true,
            balance: false,
            local: true,
        }
    }
}

core_::wire! { Raster { ink, continuous, area, trim, balance, local } }

/// A model prepared for baking, at one size.
pub struct Baker<'a> {
    model: &'a Model,
    plan: Plan,
    camera: Camera,
    px: u16,
    /// See [`Baker::paced`].
    pace: f32,
    grain_px: u16,
    grain_lod: Option<f32>,
    eye_snap: crate::face::EyeSnap,
    rig_snap: RigSnap,
    raster: Raster,
    sampling: Sampling<'a>,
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

/// A preview of the grain at the four quadrant centres of one projected
/// pixel. The geometry, material and depth all come from its centre ray.
#[derive(Clone, Copy)]
pub struct TextureQuad {
    pub piece: usize,
    pub skin: usize,
    pub taps: [Texel; 4],
}

/// Independent layers for the interactive comparison. Each texture entry
/// has one centre sample and four quadrant samples per requested filter.
/// Each ink entry replaces the underlying texel, including during blinks.
#[derive(Default)]
pub struct PreviewLayers {
    pub filters: Vec<Option<f32>>,
    pub eyes: Vec<(f32, f32)>,
    pub texture: Vec<PreviewPixel>,
    pub ink: Vec<Vec<(usize, Texel)>>,
}

pub struct PreviewPixel {
    pub index: usize,
    pub piece: usize,
    pub skin: usize,
    pub plain: Texel,
    pub samples: Vec<[Texel; 5]>,
}

impl<'a> Baker<'a> {
    /// Shared by world sprites, reflections, the book and background baking.
    /// Use the same material grid at every resolution. A 16 px tile sees
    /// mip 1 of the 32 px source, and a 32 px tile sees mip 0.
    pub fn new(model: &'a Model, px: u16) -> Self {
        Self::reference(model, px)
            .eye_snap(15., true)
            .grain_density(32)
            .bilinear(0.)
    }

    /// Continuous eye placement and point sampling for reference comparisons.
    pub fn reference(model: &'a Model, px: u16) -> Self {
        Self {
            model,
            plan: Plan::new(model, false),
            camera: Camera::new(model, px),
            px,
            pace: 1.0,
            grain_px: px,
            grain_lod: None,
            eye_snap: Default::default(),
            rig_snap: RigSnap::default(),
            raster: Raster::default(),
            sampling: Sampling::default(),
        }
    }

    /// The same with so many times the drawings to each motion, which takes as long as before: see [`drawings`].
    #[must_use]
    pub const fn paced(mut self, pace: f32) -> Self {
        self.pace = pace;
        self
    }

    /// Apply to all poses including bounds, attachments and reflection strips.
    #[must_use]
    pub const fn rig_snap(mut self, snap: RigSnap) -> Self {
        self.rig_snap = snap;
        self
    }

    #[must_use]
    pub const fn raster(mut self, options: Raster) -> Self {
        self.raster = options;
        self
    }

    /// Keep a one-pixel path through thin solids. Disable for coverage diagnostics.
    #[must_use]
    pub const fn continuous(mut self, enabled: bool) -> Self {
        self.raster.continuous = enabled;
        self
    }

    /// Inspector only. Reject centre hits before continuity, occlusion and ink.
    #[must_use]
    pub fn coverage(mut self, accept: &'a (dyn Fn(usize, i32, i32) -> bool + Sync)) -> Self {
        self.sampling.keep = Some(accept);
        self
    }

    /// Inspector only. Shift each solid’s ray within its cell in pixel units. Use the
    /// same hit position for occlusion and surface lighting.
    #[must_use]
    pub fn sample_offsets(
        mut self,
        offset: &'a (dyn Fn(usize, i32, i32) -> [f32; 2] + Sync),
    ) -> Self {
        self.sampling.offset = Some(offset);
        self
    }

    /// Optional eye controls. Zero degrees preserves continuous
    /// rotation. Position snapping applies to the screen-space centre.
    #[must_use]
    pub fn eye_snap(mut self, degrees: f32, pixels: bool) -> Self {
        self.eye_snap = crate::face::EyeSnap {
            degrees: degrees.clamp(0., 45.),
            grid: if pixels { 1. } else { 0. },
        };
        self
    }

    /// Interpolate relief within each material before shading. Does not resample outlines or colors.
    #[must_use]
    pub const fn filtered(mut self) -> Self {
        self.grain_lod = Some(0.0);
        self
    }

    /// Keep a fixed source material density across different output resolutions.
    #[must_use]
    pub fn grain_density(mut self, px: u16) -> Self {
        self.grain_px = px.max(1);
        self
    }

    /// Interpolate within the nearest mip only. Resolve halfway cases
    /// towards the coarser texture, matching the preview's bias control.
    #[must_use]
    pub fn bilinear(self, bias: f32) -> Self {
        let mut baker = self.trilinear(bias);
        baker.grain_lod = baker.grain_lod.map(f32::round);
        baker
    }

    /// Sample a pair of mip levels, using a coarser one for each positive
    /// step of bias. Only the baked relief changes with the filter.
    #[must_use]
    pub fn trilinear(mut self, bias: f32) -> Self {
        let footprint = f32::from(self.grain_px) / f32::from(self.px);
        self.grain_lod = Some(footprint.log2() + bias);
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
        let joints =
            self.rig_snap
                .pose(self.model, clip, self.time(clip, frame), view, self.camera);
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
        let at = self
            .rig_snap
            .pose(self.model, clip, self.time(clip, frame), view, self.camera)[i]
            .at;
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
                let joints = self
                    .rig_snap
                    .pose(self.model, c, t, self.view(view), self.camera);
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
            let mut now = self
                .rig_snap
                .pose(self.model, c, self.time(c, f), view, self.camera);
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

    /// Stream one clip for texture experiments. Never reuse an earlier
    /// resolved drawing just because the pose happens to repeat.
    pub fn texture_preview(
        &self,
        clip: &str,
        view: Dir8,
        mut visit: impl FnMut(&Bitmap, &[Option<TextureQuad>]),
    ) {
        let Some(c) = self.clip(clip) else { return };
        let view = self.view(view);
        let frame = self.frame(c, view);
        let bounds = room(&frame);
        let mut quads = vec![None; usize::from(bounds.w) * usize::from(bounds.h)];
        for f in 0..self.many(c) {
            quads.fill(None);
            let d = self.draw_samples(c, f, view, frame, Some(&mut quads), None);
            visit(&d.bitmap, &quads);
        }
    }

    fn drawing(&self, clip: &Clip, number: u16, view: Dir8, frame: Frame) -> Drawing {
        self.draw_samples(clip, number, view, frame, None, None)
    }

    /// Trace geometry only once per pose. The browser can then compare
    /// any pair of options without re-tracing or baking their cross product.
    pub fn preview_layers(
        &self,
        clip: &str,
        view: Dir8,
        layers: &mut PreviewLayers,
        mut visit: impl FnMut(u16, &Bitmap, &PreviewLayers),
    ) {
        let Some(c) = self.clip(clip) else { return };
        let view = self.view(view);
        let frame = self.frame(c, view);
        for f in 0..self.many(c) {
            layers.texture.clear();
            layers.ink.clear();
            let d = self.draw_samples(c, f, view, frame, None, Some(layers));
            visit(f, &d.bitmap, layers);
        }
    }

    fn draw_samples(
        &self,
        clip: &Clip,
        number: u16,
        view: Dir8,
        frame: Frame,
        mut quads: Option<&mut [Option<TextureQuad>]>,
        mut preview: Option<&mut PreviewLayers>,
    ) -> Drawing {
        let (joints, solids) = self.solids(clip, number, view);
        let skin = |s: &Solid| {
            s.pieces
                .first()
                .map(|m| &self.model.skins[self.model.parts[m.part].skin])
        };
        // A mask belongs to this pose only. Pass the same subpixel rays
        // through depth testing and lighting, then discard the masks.
        let masks = (self.raster.area && self.sampling.keep.is_none())
            .then(|| crate::trace::coverage::masks(&solids, self.camera, self.raster));
        let keep = |s: usize, x, y| masks.as_ref().unwrap()[s].keep(x, y);
        let offset = |s: usize, x, y| masks.as_ref().unwrap()[s].offset(x, y);
        let sampling = if masks.is_some() {
            Sampling {
                keep: Some(&keep),
                offset: Some(&offset),
            }
        } else {
            self.sampling
        };
        let layers = Layer::all(
            &solids,
            self.camera,
            clip.above,
            frame,
            self.raster.continuous,
            sampling,
            |s| skin(&solids[s]).is_none_or(|k| k.sheer <= 0.0),
        );
        let bare: Vec<bool> = solids
            .iter()
            .map(|s| skin(s).is_some_and(|k| k.bare || k.pressed || k.sheer > 0.0))
            .collect();
        let skip_fold: Vec<bool> = solids
            .iter()
            .map(|s| {
                // A steep flat face can jump in depth at its silhouette,
                // but an uncut convex polyhedron cannot fold over itself.
                skin(s).is_some_and(|k| matches!(k.grain, Some(Grain::Leaves(_))))
                    || matches!(s.pieces.as_slice(), [m] if m.cuts.is_empty() && m.grain.is_none()
                        && matches!(m.placed.shape,Shape::Box(_,0.)|Shape::Crystal{..}))
            })
            .collect();
        let top = nearest(&layers, frame, |s, x, y| {
            skin(&solids[s]).is_none_or(|k| k.sheer <= sieve(x, y))
        });
        let lines = if self.raster.ink {
            Scene {
                frame,
                layers: &layers,
                top: &top,
                bare: &bare,
                ground: self.model.ground,
                skip_fold: &skip_fold,
                joints: &self.plan.joined(&solids, self.camera),
            }
            .lines()
        } else {
            vec![None; top.len()]
        };

        let paint = Paint {
            sampling,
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
                    (None, Some(s)) => {
                        paint
                            .surface(
                                usize::from(s),
                                x,
                                y,
                                self.grain_lod,
                                quads.as_deref_mut().map(|q| &mut q[i]),
                                preview.as_deref_mut().map(|v| (i, v)),
                            )
                            .0
                    }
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
        let mut stamp = |snap: crate::face::EyeSnap, ink: Option<&mut Vec<(usize, Texel)>>| {
            self.stamp(
                &joints,
                &paint,
                &mut bitmap,
                &mut lines,
                quads.as_deref_mut(),
                snap,
                ink,
            )
        };
        if let Some(out) = preview {
            for &(degrees, grid) in &out.eyes {
                let mut ink = Vec::new();
                stamp(crate::face::EyeSnap { degrees, grid }, Some(&mut ink));
                out.ink.push(ink);
            }
        } else {
            stamp(self.eye_snap, None);
        }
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
        paint: &Paint<'_>,
        bitmap: &mut Bitmap,
        lines: &mut [Option<Line>],
        mut quads: Option<&mut [Option<TextureQuad>]>,
        snap: crate::face::EyeSnap,
        mut ink: Option<&mut Vec<(usize, Texel)>>,
    ) {
        let (solids, layers, top, frame) = (paint.solids, paint.layers, paint.top, paint.frame);
        // Clip at the actual surface under each pixel. A muzzle may belong to
        // the same solid as the skull, yet be well in front of an eye.
        let mut stamps = stamps(self.model, joints, self.camera, self.px, snap);
        for s in &mut stamps {
            let (on, middle, within) = (s.on, s.middle, s.within);
            s.clip(|(x, y)| {
                let Some(i) = frame.index(x, y) else {
                    return false;
                };
                let Some(t) = top[i].map(usize::from) else {
                    return false;
                };
                if matches!(lines[i], Some(Line::Outline | Line::Overlap))
                    || !solids[t].pieces.iter().any(|m| m.bone == on)
                {
                    return false;
                }
                let from = start(x, y, self.camera);
                let delta: V3 = std::array::from_fn(|i| middle[i] - from[i]);
                (layers[t].at(x, y) - dot(delta, self.camera.away())).abs() < within
            });
        }
        stamps.retain(|s| !s.pixels.is_empty());
        let ramp = |skin: usize| self.model.skins[skin].ramp.index;
        for s in &stamps {
            // A tooth right under an eye of its own color would be part of the eye.
            let lost = |p: &Dot| {
                s.dark.is_none()
                    && stamps.iter().any(|to| {
                        let above = to.own != s.own && to.at.1 < s.at.1;
                        (to.dark.is_some() || above && to.pixels.len() > s.pixels.len())
                            && to.pixels.iter().any(|q| {
                                Some(q.skin) != to.dark
                                    && near(q.at, p.at)
                                    && ramp(q.skin) == ramp(p.skin)
                            })
                    })
            };
            for p in &s.pixels {
                if lost(p) {
                    continue;
                }
                let i = frame.index(p.at.0, p.at.1).expect("clipped mark");
                let skin = &self.model.skins[p.skin];
                // Ink inherits the original surface normal. Sampling the grain
                // underneath it must not change the shading of a pupil or tooth.
                let mut texel = bitmap.texels[i];
                if self.grain_lod.is_some()
                    && lines[i].is_none()
                    && let Some(s) = top[i]
                {
                    texel.normal = paint
                        .surface(usize::from(s), p.at.0, p.at.1, None, None, None)
                        .0
                        .normal;
                }
                if ink.is_none() {
                    lines[i] = None;
                }
                // Stamped eyes, teeth and other marks replace the surface.
                if let Some(q) = &mut quads {
                    q[i] = None;
                }
                texel.ramp = skin.ramp.index.to_le_bytes();
                texel.tone = p.tone;
                texel.cover = Cover::Full;
                texel.shine = byte(skin.shine);
                texel.polish = byte(skin.polish);
                texel.glow = byte(skin.glow);
                if let Some(list) = &mut ink {
                    list.push((i, texel));
                } else {
                    bitmap.texels[i] = texel;
                }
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
    sampling: Sampling<'a>,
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
            let (mut t, _) = self.surface(s, x, y, None, None, None);
            let down = if d.line == Line::Seam { 2.0 } else { 1.5 };
            t.tone = (f32::from(t.tone) - down * STEP).max(0.0) as u8;
            t.shine = 0;
            return t;
        }
        let (surface, skin) = self.surface(d.solid, d.x, d.y, None, None, None);
        // Keep the entire silhouette. At the foot of an embedded base use a
        // dark shade of the actual material instead of the palette's ink.
        let contact = d.line == Line::Outline
            && f32::from(surface.height) <= (self.baker.camera.px * 0.1).round()
            && self.baker.model.ground_skins.contains(&skin);
        Texel {
            cover: if contact { Cover::Full } else { Cover::Line },
            tone: if contact { STEP as u8 } else { 0 },
            shine: 0,
            polish: 0,
            glow: 0,
            ..surface
        }
    }

    /// The sample and its visible skin after cuts and painted markings.
    fn surface(
        &self,
        s: usize,
        x: i32,
        y: i32,
        mut lod: Option<f32>,
        mut quad: Option<&mut Option<TextureQuad>>,
        mut preview: Option<(usize, &mut PreviewLayers)>,
    ) -> (Texel, usize) {
        let camera = self.baker.camera;
        let solid = &self.solids[s];
        let away = camera.away();
        let first = self.layers[s].at(x, y);
        let from = self.sampling.origin(s, x, y, camera);
        let world = add(from, mul(away, first));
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
        // Sharp box faces have a constant normal up to the crease. A
        // finite difference spanning that crease varies with subpixel phase.
        if let Shape::Box(half, 0.) = placed.shape
            && m.cuts.is_empty()
            && solid.pieces.len() == 1
            && m.grain.is_none()
        {
            let point = placed.inside(world);
            let view = placed.way_in(away);
            let distance = |i: usize| (point[i] + half[i] * view[i].signum()).abs();
            if let Some(i) = (0..3)
                .filter(|&i| view[i].abs() > 1e-6)
                .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
            {
                let mut face = [0.; 3];
                face[i] = -view[i].signum();
                normal = unit(placed.way_out(face));
            }
        }
        // An unrounded cylinder has a sharp crease. Sampling a neighbourhood
        // across the crease mixes the cap and wall into a spurious highlight.
        if let Shape::Drum { r, half, round: 0. } = placed.shape
            && touch.cut.is_none()
            && m.cuts.is_empty()
            && (solid.pieces.len() == 1 || solid.softest == 0.)
            && crate::grain::stands_out(m.grain) == 0.
        {
            let [x, y, z] = placed.inside(world);
            let facing = if half == 0. || half - z.abs() <= r - x.hypot(y) {
                [0., 0., -placed.way_in(away)[2].signum()]
            } else {
                [x, y, 0.]
            };
            normal = unit(placed.way_out(facing));
        }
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
                    lod = None;
                    quad = None;
                    preview = None;
                }
            }
        }
        let skin_id = skin;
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
        if let Shape::Crystal { height: 0., .. } = placed.shape {
            // A two-sided planar face has no bevel or rim of its own.
            normal = unit(placed.way_out([0., 0., -placed.way_in(away)[2].signum()]));
        } else if let Some(faces) = placed.faces.as_ref().filter(|_| touch.cut.is_none()) {
            // A face is flat up to its edge, and the edge catches the light: the more, the smoother it is.
            let inside = placed.inside(world);
            if solid.softest <= 0.0 {
                normal = unit(placed.way_out(faces.facing(inside)));
            }
            let step = |v: V3| placed.way_in(mul(v, 1.0 / camera.px));
            let (right, down) = (step([1.0, 0.0, 0.0]), step([0.0, 0.0, -1.0]));
            let sight = placed.way_in(away);
            if self.layers[s].ridge.is_none() && faces.edge(inside, sight, right, down) {
                tone += (0.6 + skin.polish) * STEP;
            } else if let Some((near, far)) = faces.crossed(inside, sight, 0.0) {
                // Clear as it is, the more of it one looks through, the darker it is.
                let deep = ((far - near) / faces.wide()).min(1.0);
                tone += (0.5 - deep) * 1.2 * skin.polish * STEP;
            }
        }
        // Change only the light on the winning surface. Cuts, strict
        // area coverage, outlines and nearer pieces still own their pixels.
        if let Some(ridge) = &self.layers[s].ridge
            && let Some(direction) = ridge.normal(self.layers[s].frame, x, y)
            && skin_id == self.baker.model.parts[m.part].skin
        {
            normal = direction;
            tone = 255.;
        }
        let base = Texel {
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
        };
        let Some(grain) = skin.grain else {
            return (base, skin_id);
        };
        let position = placed.inside(world);
        let facing = placed.way_in(normal);
        let pixel = 1.0 / (camera.px * placed.scale)
            * (f32::from(self.baker.px) / f32::from(self.baker.grain_px));
        let textured = |at, lod| {
            let r = match lod {
                None => relief(grain, &placed.shape, at, facing, pixel),
                Some(lod) => crate::grain::trilinear(grain, &placed.shape, at, facing, pixel, lod),
            };
            let n = if r.lean == [0.; 3] {
                normal
            } else {
                unit(add(normal, placed.way_out(r.lean)))
            };
            Texel {
                tone: (tone + r.tone * STEP).clamp(0., 255.) as u8,
                normal: n.map(|v| (128.0 + v * 127.0).round() as u8),
                ..base
            }
        };
        if quad.is_some() || preview.is_some() {
            // Intersect quarter-pixel rays with the local tangent plane.
            // Bound the footprint at a grazing angle instead of reaching
            // across the model. Only the texture coordinates are offset.
            let step = 0.25 / camera.px;
            let denom = dot(away, normal).min(-0.2);
            let taps = [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)].map(|(dx, dy)| {
                let v = [dx * step, 0., dy * step * camera.rise()];
                let tangent = add(v, mul(away, -dot(v, normal) / denom));
                add(position, placed.way_in(tangent))
            });
            if let Some(dst) = quad {
                *dst = Some(TextureQuad {
                    piece: m.piece,
                    skin: skin_id,
                    taps: taps.map(|p| textured(p, lod)),
                });
            }
            if let Some((index, out)) = preview {
                let samples = out
                    .filters
                    .iter()
                    .map(|&level| {
                        let [a, b, c, d] = taps;
                        [position, a, b, c, d].map(|p| textured(p, level))
                    })
                    .collect();
                out.texture.push(PreviewPixel {
                    index,
                    piece: m.piece,
                    skin: skin_id,
                    plain: base,
                    samples,
                });
            }
        }
        (textured(position, lod), skin_id)
    }
}
