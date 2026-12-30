//! The parts of a model gathered into solids: what flows together is one, and lines run between them.

use crate::grain::{lift, stands_out};
use crate::line::Joined;
use crate::pose::{Camera, Joint, Names, rest};
use crate::shape::{Faces, around, distance, thinnest};
use crate::vec::{Mat, add, dot, each, len, mul, sub};
use content::Model;
use content::bend::Bend;
use content::model::{Join, Shape, V3};
use std::cell::OnceCell;

/// Which parts make which solid. The same for every drawing of a model.
pub struct Plan {
    pub pieces: Vec<Piece>,
    pub solids: usize,
    /// Where limbs go on from one solid to another.
    pub links: Vec<Link>,
}

/// An end of a limb that is in another solid of the same body.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub piece: usize,
    pub other: usize,
    /// Its far end.
    pub far: bool,
    pub solids: [usize; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub part: usize,
    pub bone: usize,
    /// The bones that say where it ends, for a web both of its corners.
    pub ends: [Option<usize>; 2],
    pub mirrored: bool,
    /// None for what is taken out.
    pub solid: Option<usize>,
    /// How softly it flows into the pieces before it.
    pub soft: f32,
}

/// A shape placed in the world.
#[derive(Clone, Debug)]
pub struct Placed {
    pub shape: Shape,
    /// Of what is cut flat.
    pub faces: Option<Box<Faces>>,
    /// Of what is bent.
    pub bend: Option<Box<Bend>>,
    /// World to shape.
    into: Mat,
    shift: V3,
    /// Shape to world, scale included.
    out: Mat,
    pub at: V3,
    /// Smallest scale, by which distances shrink.
    pub scale: f32,
    /// Added all around, so that thin things do not fall between pixels.
    pub grown: f32,
}

impl Placed {
    pub fn new(
        shape: Shape,
        at: V3,
        turn: V3,
        mirrored: bool,
        joint: &Joint,
        camera: Camera,
    ) -> Option<Self> {
        let scale = joint.scale[0].min(joint.scale[1]).min(joint.scale[2]);
        if scale < 0.02 {
            return None;
        }
        let own = Mat::turn(turn);
        let mirror = Mat::scale([if mirrored { -1.0 } else { 1.0 }, 1.0, 1.0]);
        let sized = joint.turn.then(&Mat::scale(joint.scale)).then(&mirror);
        let into = own
            .flipped()
            .then(&mirror)
            .then(&Mat::scale(joint.scale.map(|s| 1.0 / s)))
            .then(&joint.turn.flipped());
        let mut placed = Self {
            shape,
            faces: Faces::of(&shape).map(Box::new),
            bend: Bend::of(&shape).map(Box::new),
            into,
            shift: [0.0; 3],
            out: sized.then(&own),
            at: add(joint.at, sized.times(at)),
            scale,
            grown: (0.5 / camera.px - thinnest(&shape) * scale).max(0.0),
        };
        placed.shift = mul(into.times(placed.at), -1.0);
        Some(placed)
    }

    /// The same limb or web, ending at these places instead, where there are any.
    pub fn toward(mut self, end: Option<V3>, and: Option<V3>) -> Self {
        let (end, and) = (end.map(|e| self.inside(e)), and.map(|e| self.inside(e)));
        match &mut self.shape {
            Shape::Limb { to, .. } => *to = end.unwrap_or(*to),
            Shape::Bough { to, .. } => {
                *to = end.unwrap_or(*to);
                self.bend = Bend::of(&self.shape).map(Box::new);
            }
            Shape::Web { a, b, .. } => (*a, *b) = (end.unwrap_or(*a), and.unwrap_or(*b)),
            _ => {}
        }
        self
    }

    pub fn inside(&self, world: V3) -> V3 {
        add(self.into.times(world), self.shift)
    }

    /// In the world, where a limb starts or ends.
    pub fn end(&self, far: bool) -> V3 {
        match self.shape {
            Shape::Limb { to, .. } | Shape::Bough { to, .. } if far => self.world(to),
            _ => self.at,
        }
    }

    pub fn way_in(&self, world: V3) -> V3 {
        self.into.times(world)
    }

    /// A surface's facing, from the shape's space to the world's.
    pub fn way_out(&self, facing: V3) -> V3 {
        self.into.flipped().times(facing)
    }

    pub fn distance(&self, inside: V3) -> f32 {
        let far = match (&self.faces, &self.bend) {
            (Some(f), _) => f.distance(inside),
            (_, Some(b)) => b.distance(inside),
            _ => distance(&self.shape, inside),
        };
        far * self.scale - self.grown
    }

    pub fn put_at(&mut self, at: V3) {
        self.at = at;
        self.shift = mul(self.into.times(at), -1.0);
    }

    pub fn world(&self, inside: V3) -> V3 {
        add(self.at, self.out.times(inside))
    }

    /// A ball around all of it, on this joint.
    fn within(&self, joint: &Joint) -> (V3, f32) {
        let (lo, hi) = around(&self.shape);
        let half = std::array::from_fn(|i| (hi[i] - lo[i]) * 0.5);
        let middle = self.world(std::array::from_fn(|i| (hi[i] + lo[i]) * 0.5));
        let scale = joint.scale.into_iter().fold(0.0, f32::max);
        (middle, len(half) * scale + self.grown)
    }

    /// A direction of the shape in the world, scale included.
    pub fn way_to_world(&self, inside: V3) -> V3 {
        self.out.times(inside)
    }

    /// Left, top, right and bottom on the picture plane, in tiles.
    pub fn reach(&self, camera: Camera) -> [f32; 4] {
        let c = camera.flat(self.at);
        let m = &self.out.0;
        let rows = [
            m[0],
            std::array::from_fn(|i| m[1][i] * camera.depth + m[2][i] * camera.rise()),
        ];
        let mut out = [0.0; 4];
        for (axis, row) in rows.into_iter().enumerate() {
            let disc = |r: f32| r * (row[0] * row[0] + row[1] * row[1]).sqrt();
            let (lo, hi) = match self.shape {
                Shape::Ball(r) => (-r * len(row), r * len(row)),
                Shape::Egg(h) => (-len(each(row, h)), len(each(row, h))),
                Shape::Limb { to, from_r, to_r } => {
                    let (l, end) = (len(row), dot(row, to));
                    (
                        (-from_r * l).min(end - to_r * l),
                        (from_r * l).max(end + to_r * l),
                    )
                }
                Shape::Drum { r, half, .. } => {
                    let e = disc(r) + half * row[2].abs();
                    (-e, e)
                }
                Shape::Cone { base, tip, height } => {
                    let end = height * row[2];
                    (
                        (-disc(base)).min(end - disc(tip)),
                        disc(base).max(end + disc(tip)),
                    )
                }
                Shape::Ring { r, tube } => {
                    let e = disc(r) + tube * len(row);
                    (-e, e)
                }
                Shape::Crystal { .. } | Shape::Web { .. } | Shape::Bough { .. } => {
                    (-self.shape.reach(row.map(|v| -v)), self.shape.reach(row))
                }
                Shape::Box(..) | Shape::Blade { .. } => {
                    let (a, b) = around(&self.shape);
                    let end = |far: bool| -> f32 {
                        (0..3)
                            .map(|i| {
                                let (p, q) = (row[i] * a[i], row[i] * b[i]);
                                if far { p.max(q) } else { p.min(q) }
                            })
                            .sum()
                    };
                    (end(false), end(true))
                }
            };
            out[axis] = c[axis] + lo - self.grown;
            out[axis + 2] = c[axis] + hi + self.grown;
        }
        out
    }
}

impl Plan {
    /// Of all that is drawn, or else of all that only marks a place.
    pub fn new(model: &Model, marks: bool) -> Self {
        let joints = rest(model);
        let names = Names::new(model);
        let camera = Camera {
            px: 64.0,
            depth: 1.0,
            under: false,
        };
        let mut pieces: Vec<Piece> = Vec::new();
        // Where each of them is at rest, worked out when it is first asked for: great creatures have hundreds.
        let mut resting: Vec<OnceCell<Option<Placed>>> = Vec::new();
        let place = |q: &Piece| {
            let p = &model.parts[q.part];
            let whole = Joint {
                scale: [1.0; 3],
                ..joints[q.bone]
            };
            let placed = Placed::new(p.shape, p.at, p.turn, q.mirrored, &whole, camera)?;
            let [end, and] = q.ends.map(|b| b.map(|b| joints[b].at));
            Some(placed.toward(end, and))
        };
        let mut solids = 0;
        for (i, part) in model.parts.iter().enumerate() {
            if model.skins[part.skin].is_mark() != marks {
                continue;
            }
            let on = names.of(&part.bone);
            let ends = [&part.toward, &part.and].map(|b| b.as_ref().map(|b| names.of(b)));
            let earlier = pieces.len();
            for mirrored in [false, true] {
                if mirrored && !part.mirror {
                    continue;
                }
                let mut piece = Piece {
                    part: i,
                    bone: on,
                    ends,
                    mirrored,
                    solid: None,
                    soft: 0.0,
                };
                match part.join {
                    Join::Cut => {}
                    Join::Soft(k) => {
                        piece.soft = k;
                        // Into the nearest solid of the same skin, which need not be the last one.
                        let whole = Joint {
                            scale: [1.0; 3],
                            ..joints[on]
                        };
                        let middle =
                            Placed::new(part.shape, part.at, part.turn, mirrored, &whole, camera)
                                .map_or(joints[on].at, |p| p.at);
                        let known = if mirrored {
                            &pieces[..]
                        } else {
                            &pieces[..earlier]
                        };
                        piece.solid = known
                            .iter()
                            .zip(&resting)
                            .filter(|(q, _)| {
                                q.solid.is_some() && model.parts[q.part].skin == part.skin
                            })
                            .map(|(q, at)| {
                                let placed = at.get_or_init(|| place(q)).as_ref();
                                let d = placed.map_or(f32::MAX, |p| p.distance(p.inside(middle)));
                                (d, q.solid)
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .and_then(|(_, s)| s)
                            .filter(|s| {
                                pieces.iter().filter(|q| q.solid == Some(*s)).count() < Solid::MOST
                            });
                        if piece.solid.is_none() {
                            piece.solid = Some(solids);
                            solids += 1;
                        }
                    }
                    Join::Hard => {
                        piece.solid = Some(solids);
                        solids += 1;
                    }
                }
                pieces.push(piece);
                resting.push(OnceCell::new());
            }
        }
        let links = Self::links(model, &pieces, &joints, |i| {
            resting[i].get_or_init(|| place(&pieces[i])).as_ref()
        });
        Self {
            pieces,
            solids,
            links,
        }
    }

    /// Limbs that move by themselves and come out of another part of their body, which at rest one of their ends is in.
    /// Not heads, which stand before what is behind them; not armor; and nothing that only tapers off, as horns do.
    fn links<'p>(
        model: &Model,
        pieces: &[Piece],
        joints: &[Joint],
        placed: impl Fn(usize) -> Option<&'p Placed>,
    ) -> Vec<Link> {
        let names = Names::new(model);
        let bone = |b: usize| b.checked_sub(1).map(|b| &model.bones[b]);
        let above = |b: usize| {
            bone(b)
                .and_then(|b| b.parent.as_deref())
                .map(|p| names.of(p))
        };
        let head = |b: usize| bone(b).is_some_and(|b| b.cheat != 0.0);
        let skin = |p: &Piece| &model.skins[model.parts[p.part].skin];
        let mut out: Vec<Link> = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            let (Shape::Limb { from_r, to_r, .. } | Shape::Bough { from_r, to_r, .. }) =
                model.parts[p.part].shape
            else {
                continue;
            };
            let (Some(own), false) = (p.solid, head(p.bone)) else {
                continue;
            };
            let Some(limb) = placed(i) else { continue };
            for (far, r) in [(false, from_r), (true, to_r)] {
                if r < from_r.max(to_r) * 0.45 {
                    continue;
                }
                let end = limb.end(far);
                for (k, q) in pieces.iter().enumerate() {
                    let Some(other) = q.solid else { continue };
                    if other == own || q.bone == p.bone || head(q.bone) {
                        continue;
                    }
                    let solids = [own, other];
                    let same = skin(p).ramp == skin(q).ramp;
                    // Of another color only what the limb itself ends in: a hand in a sleeve.
                    let next = above(p.bone) == Some(q.bone) || above(q.bone) == Some(p.bone);
                    let near = len(sub(end, joints[q.bone].at)) < r.max(0.03) * 1.5
                        || len(sub(end, joints[p.bone].at)) < r.max(0.03) * 1.5;
                    let soft = |p: &Piece| skin(p).shine < 0.4 && !skin(p).bare;
                    if !same && !(next && near && soft(p) && soft(q)) {
                        continue;
                    }
                    if placed(k).is_some_and(|o| o.distance(o.inside(end)) < r * 0.6) {
                        out.push(Link {
                            piece: i,
                            other: k,
                            far,
                            solids,
                        });
                    }
                }
            }
        }
        out
    }

    /// Where on a picture the limbs of a drawing are one with something else.
    pub fn joined(&self, solids: &[Solid], camera: Camera) -> Vec<Joined> {
        // An entire limb or a detail on a shared solid can disappear during
        // a clip. Only the two actual pieces that touched can erase a seam.
        let visible = |l: &&Link| {
            solids[l.solids[1]]
                .pieces
                .iter()
                .any(|m| m.piece == l.other)
        };
        let one = |l: &Link| {
            let own = solids[l.solids[0]]
                .pieces
                .iter()
                .find(|m| m.piece == l.piece)?;
            let (Shape::Limb { from_r, to_r, .. } | Shape::Bough { from_r, to_r, .. }) =
                own.placed.shape
            else {
                return None;
            };
            let r = if l.far { to_r } else { from_r } * own.placed.scale;
            // A stub that lies on what it comes out of, such as a short arm on a round belly, is one with that only where it
            // comes out: its paw is still to be told from what is behind it.
            let long = len(sub(own.placed.end(true), own.placed.end(false)));
            let both = |o: &&Link| o.piece == l.piece && o.solids == l.solids;
            let stub = long < r * 2.0
                && self
                    .links
                    .iter()
                    .filter(visible)
                    .filter(both)
                    .any(|o| o.far != l.far);
            if stub && l.far {
                return None;
            }
            let around = if stub { long * 0.4 } else { r * 1.4 };
            Some(Joined {
                solids: l.solids,
                at: camera.flat(own.placed.end(l.far)).map(|v| v * camera.px),
                around: around * camera.px + 1.0,
                stub,
            })
        };
        self.links.iter().filter(visible).filter_map(one).collect()
    }
}

/// A solid ready to be looked at.
pub struct Solid {
    pub pieces: Vec<Member>,
    pub softest: f32,
    /// A direction, and how far along it the solid is drawn. Beyond that it belongs to a neighbour.
    pub ends: Option<(V3, f32)>,
}

pub struct Member {
    pub placed: Placed,
    pub part: usize,
    /// Its number in the plan.
    pub piece: usize,
    pub bone: usize,
    /// All of it is so near this place in the world.
    within: (V3, f32),
    pub soft: f32,
    pub grain: Option<content::model::Grain>,
    /// Skin and shape of what is taken out of it.
    pub cuts: Vec<(usize, Placed)>,
}

/// What was met at a point of a solid.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub member: usize,
    /// The cut whose wall it is.
    pub cut: Option<usize>,
}

impl Solid {
    /// Members one solid can have: a bit each. What comes after starts another solid.
    pub const MOST: usize = 64;

    /// All solids of a drawing, by number. Hidden ones are empty.
    pub fn all(model: &Model, plan: &Plan, joints: &[Joint], camera: Camera) -> Vec<Self> {
        let place = |p: &Piece| {
            let part = &model.parts[p.part];
            Placed::new(
                part.shape,
                part.at,
                part.turn,
                p.mirrored,
                &joints[p.bone],
                camera,
            )
            .map(|q| {
                let [end, and] = p.ends.map(|b| b.map(|b| joints[b].at));
                q.toward(end, and)
            })
        };
        let mut out: Vec<Self> = (0..plan.solids)
            .map(|_| Self {
                pieces: Vec::new(),
                softest: 0.0,
                ends: None,
            })
            .collect();
        let holes: Vec<usize> = (0..plan.pieces.len())
            .filter(|&i| plan.pieces[i].solid.is_none())
            .collect();
        for (i, piece) in plan.pieces.iter().enumerate() {
            let (Some(solid), Some(placed)) = (piece.solid, place(piece)) else {
                continue;
            };
            let cuts = holes[holes.partition_point(|&c| c <= i)..]
                .iter()
                .map(|&c| &plan.pieces[c])
                .filter(|c| c.bone == piece.bone)
                .filter_map(|c| Some((model.parts[c.part].skin, place(c)?)))
                .collect();
            let solid = &mut out[solid];
            solid.softest = solid.softest.max(piece.soft);
            solid.ends = solid.ends.or_else(|| {
                let joint = &joints[piece.bone];
                let way = joint.turn.times([1.0, 0.0, 0.0]);
                joint.ends.map(|far| (way, dot(way, joint.at) + far))
            });
            let within = placed.within(&joints[piece.bone]);
            solid.pieces.push(Member {
                within,
                placed,
                part: piece.part,
                piece: i,
                bone: piece.bone,
                soft: piece.soft,
                grain: model.skins[model.parts[piece.part].skin].grain,
                cuts,
            });
        }
        for solid in &mut out {
            solid.settle(camera);
        }
        out
    }

    /// Small round things sit squarely on whole pixels, or they come out lopsided.
    fn settle(&mut self, camera: Camera) {
        let camera = camera.upright();
        let [only] = &mut self.pieces[..] else {
            return;
        };
        let p = &mut only.placed;
        if !matches!(p.shape, Shape::Ball(_) | Shape::Egg(_)) {
            return;
        }
        let r = p.reach(camera);
        if (r[2] - r[0]).max(r[3] - r[1]) * camera.px > 8.0 {
            return;
        }
        let shift: [f32; 2] = std::array::from_fn(|a| {
            let (lo, hi) = (r[a] * camera.px, r[a + 2] * camera.px);
            let middle = (lo + hi) * 0.5;
            if a == 0 && middle.abs() < 0.26 {
                // Stays on the axis everything else is symmetric about.
                return -middle / camera.px;
            }
            let size = (hi - lo).round().max(1.0);
            ((middle - size * 0.5).round() + size * 0.5 - middle) / camera.px
        });
        p.put_at([p.at[0] + shift[0], p.at[1], p.at[2] - shift[1]]);
    }

    /// Left, top, right and bottom in tiles, with room for what bulges.
    pub fn reach(&self, camera: Camera) -> Option<[f32; 4]> {
        self.pieces
            .iter()
            .map(|m| {
                let r = m.placed.reach(camera);
                let more = self.softest * 0.25 + stands_out(m.grain);
                [r[0] - more, r[1] - more, r[2] + more, r[3] + more]
            })
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
    }

    /// About how far away it begins.
    pub fn nearest(&self, camera: Camera) -> f32 {
        let one = |m: &Member| {
            let (lo, hi) = around(&m.placed.shape);
            let most = (0..3).map(|i| hi[i] - lo[i]).fold(f32::MAX, f32::min);
            dot(m.placed.at, camera.away()) - most * 0.5 * m.placed.scale
        };
        self.pieces.iter().map(one).fold(f32::MAX, f32::min)
    }

    /// The members that have a say in the surface within `reach` of a point.
    pub fn near(&self, world: V3, among: u64, reach: f32) -> u64 {
        // Of so many, those that are nowhere near are passed over before asking how far exactly.
        const MANY: usize = 16;
        let one = self.pieces.len() == 1;
        let many = self.pieces.len() > MANY;
        let mut out = 0;
        for (i, m) in self.pieces.iter().enumerate() {
            let most = self.softest + stands_out(m.grain) + reach * 2.0;
            let (middle, ball) = m.within;
            let off = sub(world, middle);
            if many && dot(off, off) > (ball + most) * (ball + most) {
                continue;
            }
            if one || m.placed.distance(m.placed.inside(world)) < most {
                out |= 1 << i;
            }
        }
        if out == 0 { among } else { out }
    }

    /// Distance to the members named by the bits of `among`, and which one it is.
    pub fn distance(&self, world: V3, among: u64) -> (f32, Touch) {
        let mut all = f32::MAX;
        let mut touch = Touch {
            member: 0,
            cut: None,
        };
        let mut nearest = f32::MAX;
        let mut left = among;
        while left != 0 {
            let i = left.trailing_zeros() as usize;
            left &= left - 1;
            let m = &self.pieces[i];
            let inside = m.placed.inside(world);
            // The search bounds allow half a pixel of slack. The visible
            // surface keeps its authored dimensions. Membranes need the
            // minimum thickness over the entire sheet, not just its edges.
            let mut d = m.placed.distance(inside);
            if !matches!(m.placed.shape, Shape::Web { .. }) {
                d += m.placed.grown;
            }
            if m.grain.is_some() {
                let most = stands_out(m.grain);
                if most > 0.0 {
                    // Working out the lift is dear: only where this one can be the nearest.
                    let matters = d < most * 1.5 && d - most < all + self.softest;
                    d -= if matters { lift(m.grain, inside) } else { most };
                }
            }
            let mut cut = None;
            for (n, (_, c)) in m.cuts.iter().enumerate() {
                let into = -c.distance(c.inside(world));
                if into > d {
                    d = into;
                    cut = Some(n);
                }
            }
            if d < nearest {
                nearest = d;
                touch = Touch { member: i, cut };
            }
            all = if all == f32::MAX {
                d
            } else {
                let h = (m.soft - (all - d).abs()).max(0.0);
                let bulge = if m.soft > 0.0 {
                    h * h / (4.0 * m.soft)
                } else {
                    0.0
                };
                all.min(d) - bulge
            };
        }
        (all, touch)
    }
}
