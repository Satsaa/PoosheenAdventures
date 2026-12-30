//! A model as a body of its own, to be seen from all around and at any moment of a clip, rather than drawn in pixels.
//!
//! Shapes, joints, cuts, poses, grain and marks are those of the drawings ([`solid`](crate::solid),
//! [`pose`](crate::pose), [`grain`](crate::grain)): each part gets a skin once ([`net`](crate::net)), painted once, and
//! then goes along with its bone. Only where a part flows into one of another bone does its skin change with the pose:
//! there it is laid onto the joined surface anew. What the baker draws is so what one sees here, and a new shape or
//! grain needs nothing more.

use crate::face::LIGHT;
use crate::grain::{relief, stands_out};
use crate::net::{Grid, Net, slope};
use crate::pose::{Camera, Joint, RigSnap, bone, free, moment};
use crate::shape::{around, thinnest};
use crate::solid::{Member, Placed, Plan, Solid};
use crate::vec::{Mat, add, cross, dot, each, len, mul, sub, unit};
use crate::web::{Spread, Web};
use content::model::{Clip, Gaze, Grain, Shape, V3};
use content::{Model, Ramp, Ref, Shed};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

/// A corner of a patch.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    /// In the space of its bone, or, for what is [`Form::loose`], where it is.
    pub at: V3,
    /// The way out, 127 long, and how open it is to the light.
    pub normal: [i8; 4],
}

/// What stays the same about a corner.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Place {
    /// On the [`Sheet`], in halves of a texel.
    pub on: [u16; 2],
    /// The number of its bone, from bit 12 on that of the one that says where it ends, and [`Place::LOOSE`].
    pub bone: u32,
}

impl Place {
    pub const LOOSE: u32 = 1 << 31;
}

/// Where a bone is, as the card reads it: three rows of bone to world, three of the ways out, and beyond how much of
/// which way nothing is drawn.
pub type Row = [[f32; 4]; 7];

/// The paint of all patches side by side.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub w: u32,
    pub h: u32,
    /// Which of the model's skins.
    pub skin: Vec<u8>,
    /// How the grain leans, 128 for not at all, in the space of the bone, and the tone as in a drawing.
    pub grain: Vec<[u8; 4]>,
}

/// Something that burns or beams.
#[derive(Clone, Debug, PartialEq)]
pub struct Flame {
    /// The middle of its foot.
    pub foot: V3,
    pub half: f32,
    pub high: f32,
    pub ramp: Ref<Ramp>,
    pub sheds: Option<Shed>,
    pub beam: bool,
}

/// The skin of one piece.
struct Skin {
    piece: usize,
    bone: usize,
    solid: usize,
    /// It alone, with what is cut out of it, in the space of its bone.
    own: Solid,
    /// Its points in that space, and in the space of its shape.
    points: Vec<V3>,
    inside: Vec<V3>,
    open: Vec<f32>,
    quads: Vec<[u32; 4]>,
    facing: Vec<[V3; 4]>,
    /// How a web is divided.
    web: Option<Web>,
    /// Where its corners begin.
    first: usize,
    loose: bool,
    sheer: bool,
}

struct Tile {
    skin: usize,
    quad: usize,
    side: u16,
    at: (u32, u32),
    /// A mark that moves may come here, and one is here.
    may: bool,
    is: bool,
}

/// Of a mark that must stay readable: which solid it is on, its middle, and what else is in it.
type Kept = (usize, V3, Vec<Speck>);

/// A glint or a pupil: its skin, its tone, its middle, and how far it reaches along and up.
type Speck = (usize, u8, V3, [f32; 2]);

/// What is in an eye so wide and high, the topmost first. The skins are its own and that of the dark.
fn gaze(
    look: Gaze,
    (own, dark): (usize, usize),
    at: V3,
    [w, h]: [f32; 2],
    great: bool,
) -> Vec<Speck> {
    let to = |x: f32, z: f32| add(at, [w * x * at[0].signum(), 0.0, h * z]);
    let all = (dark, 128, at, [w, h]);
    match look {
        Gaze::Ember => vec![
            (own, LIGHT, at, [w * 0.14, h * 0.14]),
            (own, 128, at, [w * 0.27, h * 0.27]),
            all,
        ],
        Gaze::Scowl => {
            let mut out = vec![(dark, 128, to(-0.15, 0.55), [w * 0.62, h * 0.42])];
            if great {
                out.push((dark, 128, to(0.0, -0.14), [w * 0.08, h * 0.16]));
            }
            out.push((own, LIGHT, to(0.25, -0.05), [w * 0.1, h * 0.1]));
            out
        }
        // Two short cuts, the outer one higher.
        Gaze::Slit | Gaze::Cat => vec![
            (own, LIGHT, at, [w * 0.2, h * 0.08]),
            (own, 128, to(0.18, 0.07), [w * 0.28, h * 0.13]),
            (own, 128, to(-0.18, -0.07), [w * 0.28, h * 0.13]),
            all,
        ],
    }
}

/// A mark where it is, in the space of the bone it is on.
struct Laid {
    mark: usize,
    on: usize,
    placed: Placed,
    keep: Option<Kept>,
    /// How far from its middle it may paint.
    reach: f32,
}

pub struct Form {
    snap: Option<(RigSnap, Camera)>,
    model: Arc<Model>,
    plan: Plan,
    burns: Option<Plan>,
    camera: Camera,
    /// The longest side of it.
    pub extent: f32,
    skins: Vec<Skin>,
    tiles: Vec<Tile>,
    /// Which solid each kept mark is on, by its number and side.
    sits: BTreeMap<(usize, bool), usize>,
    /// Joints of moving marks when the sheet was last painted.
    painted: Vec<Joint>,
    pub corners: Vec<Corner>,
    pub places: Vec<Place>,
    /// The corners that change with the pose.
    pub loose: Range<usize>,
    /// From this corner on it lets light through.
    pub sheer: usize,
    pub sheet: Sheet,
    /// The rows of the sheet that were painted anew by the last pose.
    pub fresh: Vec<Range<u32>>,
    pub bones: Vec<Row>,
    pub flames: Vec<Flame>,
    /// Nothing below this is drawn.
    pub above: Option<f32>,
}

/// Pixels to a tile that marks are made for: thinner ones are widened, as in a drawing.
const DRAWN: f32 = 32.0;
/// Cells along the longest side of a model.
const FINE: f32 = 64.0;
/// Texels along it.
const TEXELS: f32 = 500.0;
/// The least cells across a part.
const LEAST: f32 = 7.0;
/// How far a kept mark may be from the surface, in tiles.
const WITHIN: f32 = 0.14;

const UNIT: Joint = Joint {
    at: [0.0; 3],
    turn: Mat::ONE,
    scale: [1.0; 3],
    ends: None,
};

/// One bone in the space of another.
fn seen_from(on: &Joint, own: &Joint) -> Joint {
    let back = on.turn.flipped();
    let by = on.scale.map(|s| 1.0 / s.max(0.02));
    Joint {
        at: each(by, back.times(sub(own.at, on.at))),
        turn: back.then(&own.turn),
        scale: each(own.scale, by),
        ends: None,
    }
}

fn hidden(j: &Joint) -> bool {
    j.scale.iter().any(|s| *s < 0.02)
}

/// A ball around a shape.
fn ball(p: &Placed) -> (V3, f32) {
    let (lo, hi) = around(&p.shape);
    let middle = p.world(mul(add(lo, hi), 0.5));
    let corner = |i: usize| {
        p.world(std::array::from_fn(|k| {
            if i >> k & 1 == 0 { lo[k] } else { hi[k] }
        }))
    };
    let far = (0..8).map(|i| len(sub(corner(i), middle)));
    (middle, far.fold(0.0, f32::max) + p.grown)
}

/// A point of a limb when the limb leads elsewhere.
fn bent(p: V3, from: V3, to: V3) -> V3 {
    let (a, b) = (len(from), len(to));
    if a < 1e-6 || b < 1e-6 {
        return p;
    }
    let (from, to) = (mul(from, 1.0 / a), mul(to, 1.0 / b));
    let along = dot(p, from);
    let aside = sub(p, mul(from, along));
    let along = if along < 0.0 {
        along
    } else if along > a {
        b + along - a
    } else {
        along * b / a
    };
    let same = 1.0 + dot(from, to);
    let aside = if same > 1e-3 {
        sub(aside, mul(add(from, to), dot(aside, to) / same))
    } else {
        aside
    };
    add(mul(to, along), aside)
}

/// A web as it is spread now, as thick as it is drawn.
fn spread(p: &Placed) -> Option<Spread> {
    let Shape::Web { a, b, thick, sag } = p.shape else {
        return None;
    };
    let thick = thick + p.grown / p.scale;
    Some(Spread { a, b, thick, sag })
}

/// The skin of a web.
fn sheets(web: Web, at: &Spread, placed: &Placed) -> Net {
    let (points, normals): (Vec<V3>, Vec<V3>) = (web.points(at).into_iter())
        .map(|(p, way)| (placed.world(p), unit(placed.way_out(way))))
        .unzip();
    let quads = web.quads();
    let facing = quads
        .iter()
        .map(|q| q.map(|i| normals[i as usize]))
        .collect();
    Net {
        points,
        normals,
        quads,
        facing,
    }
}

/// The grid a part is spun on: along its own axes, or, for what leads somewhere, along the way there.
fn grid(m: &Member, fine: f32) -> Grid {
    let shape = &m.placed.shape;
    let more = stands_out(m.grain) + m.placed.grown;
    let along = |to: V3| {
        let way = unit(to);
        let least = (0..3).fold(0, |a, i| if way[i].abs() < way[a].abs() { i } else { a });
        let aside = unit(cross(
            way,
            std::array::from_fn(|i| f32::from(u8::from(i == least))),
        ));
        [aside, cross(way, aside), way]
    };
    let (axes, lo, hi) = match *shape {
        Shape::Bough { to, .. } if len(to) > 1e-6 => {
            let axes = along(to);
            (
                axes,
                axes.map(|a| -shape.reach(mul(a, -1.0))),
                axes.map(|a| shape.reach(a)),
            )
        }
        Shape::Limb { to, from_r, to_r } if len(to) > 1e-6 => {
            let r = from_r.max(to_r);
            let long = len(to);
            (
                along(to),
                [-r, -r, (-from_r).min(long - to_r)],
                [r, r, from_r.max(long + to_r)],
            )
        }
        _ => {
            let (lo, hi) = around(shape);
            (Mat::ONE.0, lo, hi)
        }
    };
    let mut cell: V3 = std::array::from_fn(|i| {
        // What is bent is not as thick as the room it takes.
        let long = match *shape {
            Shape::Bough { from_r, to_r, .. } if i < 2 => from_r.max(to_r) * 2.0,
            _ => hi[i] - lo[i],
        } + 2.0 * more;
        // Walls that are left by a cut are thinner than the part.
        let least = if m.cuts.is_empty() {
            LEAST
        } else {
            LEAST * 3.0
        };
        fine.min(long / least)
    });
    if let Shape::Ring { .. } = shape {
        cell = cell.map(|c| c.min((thinnest(shape) + more) * 0.7));
    }
    if let Some(Grain::Leaves(size)) = m.grain {
        cell = cell.map(|c| c.min((size * 0.3).max(fine * 0.55)));
    }
    // A cell more on each side, and never on a face of the shape itself.
    let many = std::array::from_fn(|i| {
        (((hi[i] - lo[i] + 2.0 * more) / cell[i]).ceil() as usize + 2).min(110)
    });
    let middle: V3 = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    for i in 0..3 {
        cell[i] = cell[i].max((hi[i] - lo[i] + 2.0 * more) / (many[i] as f32 - 2.0)) * 1.003;
    }
    let from: V3 = std::array::from_fn(|i| middle[i] - cell[i] * many[i] as f32 * 0.5);
    let corner = (0..3).fold([0.0; 3], |s, i| add(s, mul(axes[i], from[i])));
    let zero = m.placed.world([0.0; 3]);
    Grid {
        corner: m.placed.world(corner),
        axes: axes.map(|a| sub(m.placed.world(a), zero)),
        cell,
        many,
    }
}

impl Form {
    pub fn new(model: Arc<Model>) -> Self {
        let [left, top, right, low] = crate::measure(&model);
        let extent = ((right - left).max(low - top) / model.size.max(0.01)).max(0.02);
        // So thin that it would hardly be seen on a whole screen.
        let camera = Camera {
            px: TEXELS * 0.7 / extent,
            depth: Camera::new(&model, 1).depth,
            under: false,
        };
        let plan = Plan::new(&model, false);
        let marks = model.skins.iter().any(|s| s.is_mark());
        let mut form = Self {
            snap: None,
            burns: marks.then(|| Plan::new(&model, true)),
            camera,
            extent,
            skins: Vec::new(),
            tiles: Vec::new(),
            sits: BTreeMap::new(),
            painted: Vec::new(),
            corners: Vec::new(),
            places: Vec::new(),
            loose: 0..0,
            sheer: 0,
            sheet: Sheet::default(),
            fresh: Vec::new(),
            bones: Vec::new(),
            flames: Vec::new(),
            above: None,
            plan,
            model,
        };
        let still = Clip::still();
        let idle = form.model.clips.get("idle").unwrap_or(&still);
        let rest = free(&form.model, idle, 0.0, camera);
        let wide = form.widest(&rest);
        form.spin(&rest, &wide);
        form.sort();
        form.open(&rest, &wide);
        form.lay(&rest);
        form.pose("idle", 0.0);
        form
    }

    /// The bones that say where a part ends, for a web both of its corners.
    fn ends(&self, part: usize) -> [Option<usize>; 2] {
        let p = &self.model.parts[part];
        [&p.toward, &p.and].map(|b| b.as_ref().map(|b| bone(&self.model, b)))
    }

    /// The pose in which webs between bones are spread the widest: at rest they may be folded shut, and nothing could be
    /// painted on them.
    fn widest(&self, rest: &[Joint]) -> Vec<Joint> {
        const TIMES: u8 = 8;
        let parts = &self.model.parts;
        let folds = |i: usize| {
            self.ends(i).iter().any(Option::is_some) && matches!(parts[i].shape, Shape::Web { .. })
        };
        let mut widest = rest.to_vec();
        if !(0..parts.len()).any(folds) {
            return widest;
        }
        let wide = |joints: &[Joint]| -> f32 {
            let solids = Solid::all(&self.model, &self.plan, joints, self.camera);
            let members = solids.iter().flat_map(|s| &s.pieces);
            let area = members
                .filter(|m| folds(m.part))
                .map(|m| match m.placed.shape {
                    Shape::Web { a, b, .. } => len(cross(a, b)),
                    _ => 0.0,
                });
            area.sum()
        };
        let mut most = wide(rest);
        for clip in self.model.clips.values() {
            for k in 0..TIMES {
                let joints = free(
                    &self.model,
                    clip,
                    f32::from(k) / f32::from(TIMES),
                    self.camera,
                );
                let now = wide(&joints);
                if now > most * 1.001 {
                    (most, widest) = (now, joints);
                }
            }
        }
        widest
    }

    /// Every piece alone in the space of its bone.
    fn alone(&self, rest: &[Joint], wide: &[Joint]) -> Vec<Option<Solid>> {
        let joints = vec![UNIT; self.model.bones.len() + 1];
        let all = Solid::all(&self.model, &self.plan, &joints, self.camera);
        let mut left: Vec<_> = all.into_iter().map(|s| s.pieces.into_iter()).collect();
        let mut one = |p: &crate::solid::Piece| {
            let mut m = left[p.solid?].next()?;
            let web = matches!(m.placed.shape, Shape::Web { .. });
            let joints = if web { wide } else { rest };
            let [end, and] =
                (self.ends(p.part)).map(|b| b.map(|b| seen_from(&joints[p.bone], &joints[b]).at));
            m.placed = m.placed.toward(end, and);
            Some(Solid {
                pieces: vec![m],
                softest: 0.0,
                ends: None,
            })
        };
        self.plan.pieces.iter().map(&mut one).collect()
    }

    fn spin(&mut self, rest: &[Joint], wide: &[Joint]) {
        let fine = self.extent / FINE;
        let alone = self.alone(rest, wide);
        for (i, own) in alone.into_iter().enumerate() {
            let (Some(own), Some(solid)) = (own, self.plan.pieces[i].solid) else {
                continue;
            };
            let piece = self.plan.pieces[i];
            let far = |p: V3| own.distance(p, 1).0;
            let leafy = matches!(own.pieces[0].grain, Some(Grain::Leaves(_)));
            let web = spread(&own.pieces[0].placed).map(|at| (Web::new(&at, fine * 1.5), at));
            let Net {
                mut points,
                quads,
                mut facing,
                ..
            } = match &web {
                Some((web, at)) => sheets(*web, at, &own.pieces[0].placed),
                None => grid(&own.pieces[0], fine).spin(far, if leafy { 1.5 } else { 1.0 }),
            };
            let part = &self.model.parts[piece.part];
            let others = self.plan.pieces.iter().enumerate();
            let others: Vec<_> = others
                .filter(|(k, q)| *k != i && q.solid == Some(solid))
                .map(|(_, q)| q)
                .collect();
            let leads = |q: &crate::solid::Piece| self.ends(q.part).iter().any(Option::is_some);
            let loose = leads(&piece) || others.iter().any(|q| q.bone != piece.bone || leads(q));
            if !loose && !others.is_empty() {
                // They never move against each other: joined once and for all.
                let joints = vec![UNIT; rest.len()];
                let whole =
                    Solid::all(&self.model, &self.plan, &joints, self.camera).swap_remove(solid);
                let me = self.plan.pieces[..i]
                    .iter()
                    .filter(|q| q.solid == Some(solid))
                    .count();
                let balls: Vec<_> = whole.pieces.iter().map(|m| ball(&m.placed)).collect();
                let mut moved: Vec<Option<V3>> = vec![None; points.len()];
                for (k, p) in points.iter_mut().enumerate() {
                    if let Some((at, way)) = joined(&whole, &balls, me, *p, false, fine) {
                        *p = at;
                        moved[k] = Some(way);
                    }
                }
                for (q, f) in quads.iter().zip(&mut facing) {
                    for (i, f) in q.iter().zip(f) {
                        *f = moved[*i as usize].unwrap_or(*f);
                    }
                }
            }
            let m = &own.pieces[0];
            self.skins.push(Skin {
                piece: i,
                bone: piece.bone,
                solid,
                inside: points.iter().map(|p| m.placed.inside(*p)).collect(),
                open: vec![1.0; points.len()],
                points,
                quads,
                facing,
                web: web.map(|w| w.0),
                first: 0,
                loose,
                sheer: self.model.skins[part.skin].sheer > 0.0,
                own,
            });
        }
    }

    /// Puts what lets light through last, and all that is loose side by side.
    fn sort(&mut self) {
        self.skins.sort_by_key(|s| (s.sheer, s.loose != s.sheer));
        let mut first = 0;
        let (mut loose, mut sheer) = (None::<Range<usize>>, None);
        for s in &mut self.skins {
            s.first = first;
            first += s.quads.len() * 4;
            if s.loose {
                let from = loose.as_ref().map_or(s.first, |l| l.start);
                loose = Some(from..first);
            }
            if s.sheer {
                sheer.get_or_insert(s.first);
            }
        }
        self.loose = loose.unwrap_or(0..0);
        self.sheer = sheer.unwrap_or(first);
    }

    /// How much light gets to each point past what is around it, as it stands at rest, and to webs when they are spread.
    fn open(&mut self, rest: &[Joint], wide: &[Joint]) {
        self.shade(rest, false);
        if self.skins.iter().any(|s| s.loose && s.web.is_some()) {
            self.shade(wide, true);
        }
    }

    /// The same for those that are loose webs, or for all others.
    fn shade(&mut self, rest: &[Joint], webs: bool) {
        let solids = Solid::all(&self.model, &self.plan, rest, self.camera);
        let clear = |s: &Solid| {
            let first = s.pieces.first();
            first.is_none_or(|m| {
                let k = &self.model.skins[self.model.parts[m.part].skin];
                k.sheer > 0.0 || k.glow > 0.5
            })
        };
        let balls: Vec<(V3, f32, &Member)> = solids
            .iter()
            .filter(|s| !clear(s))
            .flat_map(|s| &s.pieces)
            .map(|m| {
                let (at, r) = ball(&m.placed);
                (at, r, m)
            })
            .collect();
        let steps = [0.02, 0.05, 0.11].map(|s| s * self.extent);
        let of = |s: &&mut Skin| (s.loose && s.web.is_some()) == webs;
        for s in self.skins.iter_mut().filter(of) {
            let j = &rest[s.bone];
            if hidden(j) {
                continue;
            }
            let mut ways = vec![[0.0; 3]; s.points.len()];
            for (q, f) in s.quads.iter().zip(&s.facing) {
                for (i, f) in q.iter().zip(f) {
                    ways[*i as usize] = add(ways[*i as usize], *f);
                }
            }
            for (k, p) in s.points.iter().enumerate() {
                let at = add(j.at, j.turn.times(each(j.scale, *p)));
                let way = j.turn.times(unit(ways[k]));
                let mut shut = 0.0;
                for (h, much) in steps.iter().zip([0.3, 0.35, 0.35]) {
                    let to = add(at, mul(way, *h));
                    let mut near = *h;
                    for (middle, r, m) in &balls {
                        if len(sub(to, *middle)) - r < near {
                            near = near.min(m.placed.distance(m.placed.inside(to)));
                        }
                    }
                    shut += much * (1.0 - near.max(0.0) / h);
                }
                s.open[k] = 1.0 - shut;
            }
        }
    }

    /// Marks where they are in the spaces of the bones they paint.
    fn marks(&self, joints: &[Joint], moving: bool) -> Vec<Laid> {
        let mut out = Vec::new();
        for (i, m) in self.model.marks.iter().enumerate() {
            let own = bone(&self.model, &m.bone);
            let on = m.on.as_ref().map_or(own, |b| bone(&self.model, b));
            if moving && own == on || hidden(&joints[on]) {
                continue;
            }
            let joint = if own == on {
                UNIT
            } else {
                seen_from(&joints[on], &joints[own])
            };
            let camera = if m.keep {
                Camera {
                    px: DRAWN * self.model.size,
                    depth: 0.0,
                    under: false,
                }
            } else {
                self.camera
            };
            let offset = if m.keep && crate::face::socket(&self.model, m) {
                crate::face::socket_offset(&self.model, m, joints, own, on)
            } else {
                m.at
            };
            for mirrored in [false, true] {
                if mirrored && !m.mirror {
                    continue;
                }
                let Some(placed) = Placed::new(m.shape, offset, m.turn, mirrored, &joint, camera)
                else {
                    continue;
                };
                let (middle, reach) = ball(&placed);
                let keep = m.keep.then(|| {
                    let r = placed.reach(camera);
                    let (w, h) = (r[2] - r[0], r[3] - r[1]);
                    let big = |v: f32| (v * camera.px).round();
                    let mut specks = Vec::new();
                    if let Some((look, dark)) = m.look {
                        specks = gaze(look, (m.skin, dark), middle, [w, h], big(w) >= 8.0);
                    }
                    if let Some(skin) = m.glint.filter(|_| big(w) >= 2.0 && big(h) >= 3.0) {
                        let at = add(middle, [-w * 0.2, 0.0, h * 0.22]);
                        specks.push((skin, 128, at, [w.min(h) * 0.17; 2]));
                    }
                    let sits = self.sits.get(&(i, mirrored)).copied();
                    (sits.unwrap_or(usize::MAX), middle, specks)
                });
                out.push(Laid {
                    mark: i,
                    on,
                    reach: reach + if m.keep { WITHIN } else { 0.0 },
                    placed,
                    keep,
                });
            }
        }
        out
    }

    /// Finds the solid each kept mark is on: the first one met from where the mark looks out.
    fn sit(&mut self, rest: &[Joint]) {
        for (i, m) in self.model.marks.iter().enumerate().filter(|m| m.1.keep) {
            let own = bone(&self.model, &m.bone);
            let on = m.on.as_ref().map_or(own, |b| bone(&self.model, b));
            let whole = Joint {
                scale: [1.0; 3],
                ..rest[own]
            };
            let ground = Joint {
                scale: [1.0; 3],
                ..rest[on]
            };
            let joint = if own == on {
                UNIT
            } else {
                seen_from(&ground, &whole)
            };
            for mirrored in [false, true] {
                let Some(p) = Placed::new(m.shape, m.at, m.turn, mirrored, &joint, self.camera)
                else {
                    continue;
                };
                let middle = ball(&p).0;
                let on_it = || self.skins.iter().filter(|s| s.bone == on && !s.sheer);
                let met = (0..=28).find_map(|k| {
                    let along = WITHIN * (1.0 - k as f32 / 14.0);
                    let at = add(middle, mul(outward(middle), along));
                    on_it()
                        .find(|s| s.own.distance(at, 1).0 <= 0.0)
                        .map(|s| s.solid)
                });
                if let Some(s) = met {
                    self.sits.insert((i, mirrored), s);
                }
            }
        }
    }

    /// Lays all patches out on the sheet and paints them.
    fn lay(&mut self, rest: &[Joint]) {
        self.sit(rest);
        let marks = self.marks(rest, false);
        // Wherever moving ones ever come: some moments of every clip.
        let mut ways = Vec::new();
        let moves = |m: &content::model::Mark| m.on.as_ref().is_some_and(|b| *b != m.bone);
        if self.model.marks.iter().any(moves) {
            for clip in self.model.clips.values() {
                for f in 0..clip.frames.min(16) {
                    let t = f32::from(f) / f32::from(clip.frames.min(16));
                    let now = free(&self.model, clip, t, self.camera);
                    let near = |l: Laid| (l.on, ball(&l.placed).0, l.reach);
                    ways.extend(self.marks(&now, true).into_iter().map(near));
                }
            }
        }
        let texel = self.extent / TEXELS;
        let mut tiles = Vec::new();
        for (n, s) in self.skins.iter().enumerate() {
            let m = &s.own.pieces[0];
            let skin = &self.model.skins[self.model.parts[m.part].skin];
            let fine = skin.grain.is_some() || !m.cuts.is_empty() || m.placed.faces.is_some();
            for (k, q) in s.quads.iter().enumerate() {
                let p = q.map(|i| s.points[i as usize]);
                let middle = mul(p.iter().fold([0.0; 3], |s, p| add(s, *p)), 0.25);
                let half = p.iter().map(|p| len(sub(*p, middle))).fold(0.0, f32::max);
                let near = |on: usize, at: V3, reach: f32| {
                    on == s.bone && len(sub(at, middle)) < reach + half
                };
                let may = ways.iter().any(|w| near(w.0, w.1, w.2));
                let marked = may || marks.iter().any(|l| near(l.on, ball(&l.placed).0, l.reach));
                let by = if marked {
                    texel * 0.5
                } else if fine {
                    texel
                } else {
                    f32::MAX
                };
                let side = (half * 1.42 / by).ceil() as u16 + 1;
                tiles.push(Tile {
                    skin: n,
                    quad: k,
                    side: side.next_multiple_of(2).clamp(2, 16),
                    at: (0, 0),
                    may,
                    is: false,
                });
            }
        }
        // Great and small in rows of their own.
        let mut order: Vec<usize> = (0..tiles.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(tiles[*i].side));
        let all: u64 = tiles
            .iter()
            .map(|t| u64::from(t.side) * u64::from(t.side))
            .sum();
        let w = if all > 1 << 20 { 2048 } else { 1024 };
        let (mut x, mut y, mut high) = (0, 0, 0);
        for i in order {
            let side = u32::from(tiles[i].side);
            if x + side > w || side != high {
                (x, y, high) = (0, y + high, side);
            }
            tiles[i].at = (x, y);
            x += side;
        }
        let h = (y + high).max(1);
        self.sheet = Sheet {
            w,
            h,
            skin: vec![0; (w * h) as usize],
            grain: vec![[128, 128, 128, 128]; (w * h) as usize],
        };
        // The same order as the corners.
        self.places.clear();
        let ends = |s: &Skin| {
            let of = self.plan.pieces.iter().filter(|p| p.solid == Some(s.solid));
            let mut of = of.map(|p| p.bone);
            of.find(|b| rest[*b].ends.is_some()).unwrap_or(s.bone)
        };
        for t in &tiles {
            let s = &self.skins[t.skin];
            let bone =
                s.bone as u32 | (ends(s) as u32) << 12 | if s.loose { Place::LOOSE } else { 0 };
            let (a, b) = (1, t.side * 2 - 1);
            for [u, v] in [[a, a], [b, a], [b, b], [a, b]] {
                self.places.push(Place {
                    on: [t.at.0 as u16 * 2 + u, t.at.1 as u16 * 2 + v],
                    bone,
                });
            }
        }
        for t in &mut tiles {
            t.is = t.may;
        }
        self.tiles = tiles;
        for t in 0..self.tiles.len() {
            let paint = self.paint(&self.tiles[t], &marks);
            self.put(t, &paint);
        }
        self.painted = self.moving(rest);
        self.corners = Vec::with_capacity(self.places.len());
        for s in &self.skins {
            for (q, f) in s.quads.iter().zip(&s.facing) {
                for (i, f) in q.iter().zip(f) {
                    self.corners
                        .push(corner(s.points[*i as usize], *f, s.open[*i as usize]));
                }
            }
        }
    }

    fn moving(&self, joints: &[Joint]) -> Vec<Joint> {
        let of = self.model.marks.iter().filter_map(|m| {
            let (own, on) = (
                bone(&self.model, &m.bone),
                bone(&self.model, m.on.as_ref()?),
            );
            (own != on).then(|| seen_from(&joints[on], &joints[own]))
        });
        of.collect()
    }

    /// The paint of one patch: skins, and lean with tone.
    fn paint(&self, t: &Tile, marks: &[Laid]) -> Vec<(u8, [u8; 4])> {
        let s = &self.skins[t.skin];
        let p = s.quads[t.quad].map(|i| s.points[i as usize]);
        let n = s.facing[t.quad];
        let middle = mul(p.iter().fold([0.0; 3], |s, p| add(s, *p)), 0.25);
        let half = p.iter().map(|p| len(sub(*p, middle))).fold(0.0, f32::max);
        let near: Vec<&Laid> = marks
            .iter()
            .filter(|l| l.on == s.bone && len(sub(ball(&l.placed).0, middle)) < l.reach + half)
            .collect();
        let side = usize::from(t.side);
        let mut out = Vec::with_capacity(side * side);
        for y in 0..side {
            for x in 0..side {
                let [u, v] = [x, y].map(|v| v as f32 / (side - 1) as f32);
                let mix = |c: [V3; 4]| {
                    let by = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
                    (0..4).fold([0.0; 3], |s, i| add(s, mul(c[i], by[i])))
                };
                out.push(self.color(s, mix(p), unit(mix(n)), &near));
            }
        }
        out
    }

    /// What a point of a skin is covered with, in the space of its bone: as the drawings have it, but for what depends
    /// on where one looks from.
    fn color(&self, s: &Skin, p: V3, normal: V3, marks: &[&Laid]) -> (u8, [u8; 4]) {
        let m = &s.own.pieces[0];
        let mut skin = self.model.parts[m.part].skin;
        let mut placed = &m.placed;
        let mut own = true;
        if !m.cuts.is_empty()
            && let Some(c) = s.own.distance(p, 1).1.cut
        {
            skin = m.cuts[c].0;
            placed = &m.cuts[c].1;
            own = false;
        }
        if own {
            for l in marks.iter().filter(|l| l.keep.is_none()) {
                if l.placed.distance(l.placed.inside(p)) <= 0.0 {
                    skin = self.model.marks[l.mark].skin;
                }
            }
        }
        for l in marks {
            let Some((solid, middle, specks)) = &l.keep else {
                continue;
            };
            let out = outward(*middle);
            let along = dot(sub(*middle, p), out);
            if *solid != s.solid || along.abs() > WITHIN || dot(normal, out) < 0.1 {
                continue;
            }
            // Seen from where it looks to, whatever the surface under it does.
            let flat = add(p, mul(out, along));
            if l.placed.distance(l.placed.inside(flat)) <= 0.0 {
                skin = self.model.marks[l.mark].skin;
                let mut tone = 128;
                for (other, its, at, [along, up]) in specks {
                    let off = sub(flat, *at);
                    if len([off[0] / along, 0.0, off[2] / up]) < 1.0 {
                        (skin, tone) = (*other, *its);
                        break;
                    }
                }
                // Plain paint, whatever it is on.
                return (skin as u8, [tone; 4]);
            }
        }
        let skin_of = &self.model.skins[skin];
        // A line in a drawing is a pixel wide. Here it is as wide as one of a drawing with somewhat more of them.
        let pixel = (1.0 / (DRAWN * 1.5 * self.model.size)).min(self.extent / 90.0);
        let mut tone = 0.0;
        let mut lean = [0.0; 3];
        if let Some(faces) = m.placed.faces.as_ref().filter(|_| own) {
            let inside = placed.inside(p);
            if faces.to_edge(inside) * placed.scale < pixel * 0.5 {
                tone += 0.6 + skin_of.polish;
            } else {
                let sight = mul(faces.facing(inside), -1.0);
                if let Some((near, far)) = faces.crossed(inside, sight, 0.0) {
                    let deep = ((far - near) / faces.wide()).min(1.0);
                    tone += (0.5 - deep) * 1.2 * skin_of.polish;
                }
            }
        }
        if let Some(grain) = skin_of.grain {
            let facing = placed.way_in(normal);
            let r = relief(
                grain,
                &placed.shape,
                placed.inside(p),
                facing,
                pixel / placed.scale,
            );
            tone += r.tone;
            if r.lean != [0.0; 3] {
                lean = placed.way_out(r.lean);
            }
        }
        let [x, y, z] = lean.map(|v| (128.0 + v * 100.0).clamp(0.0, 255.0) as u8);
        let tone = (128.0 + tone * crate::bake::STEP).clamp(0.0, 255.0) as u8;
        (skin as u8, [x, y, z, tone])
    }

    fn put(&mut self, t: usize, paint: &[(u8, [u8; 4])]) {
        let Tile { at, side, .. } = self.tiles[t];
        for (i, (skin, grain)) in paint.iter().enumerate() {
            let (x, y) = (i as u32 % u32::from(side), i as u32 / u32::from(side));
            let k = ((at.1 + y) * self.sheet.w + at.0 + x) as usize;
            self.sheet.skin[k] = *skin;
            self.sheet.grain[k] = *grain;
        }
    }

    fn clip(&self, name: &str) -> Clip {
        let clips = &self.model.clips;
        let known = clips.get(name).or_else(|| clips.get("idle"));
        known.cloned().unwrap_or_else(Clip::still)
    }

    pub const fn model(&self) -> &Arc<Model> {
        &self.model
    }

    /// How far along a clip is after so many seconds, 0 to 1.
    pub fn along(&self, clip: &str, seconds: f64) -> f32 {
        moment(&self.clip(clip), seconds)
    }

    /// Keep mesh tessellation independent of the chosen game pixel grid.
    /// Both framing and playback must use the same poses.
    #[must_use]
    pub fn rig_snap(mut self, snap: RigSnap, px: u16) -> Self {
        self.snap = (snap != RigSnap::default()).then(|| (snap, Camera::new(&self.model, px)));
        self.pose("idle", 0.0);
        self
    }

    fn posed(&self, clip: &Clip, t: f32) -> Vec<Joint> {
        match self.snap {
            Some((snap, camera)) => snap.pose(&self.model, clip, t, core_::Dir8::S, camera),
            None => free(&self.model, clip, t, self.camera),
        }
    }

    /// Left, back, low and right, front, high of all it does in a clip, in its own tiles.
    pub fn reach(&self, clip: &str) -> (V3, V3) {
        const TIMES: u8 = 8;
        let clip = self.clip(clip);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for k in 0..TIMES {
            let t = f32::from(k) / f32::from(TIMES - u8::from(clip.once));
            let joints = self.posed(&clip, t);
            for s in self.skins.iter().filter(|s| !hidden(&joints[s.bone])) {
                let j = &joints[s.bone];
                let ends = self.ends(self.plan.pieces[s.piece].part);
                let points: Vec<V3> = if s.web.is_some() && ends.iter().any(Option::is_some) {
                    // It was spun as it is spread the widest. Now it is no farther out than its bones.
                    ends.iter()
                        .flatten()
                        .map(|b| joints[*b].at)
                        .chain([j.at])
                        .collect()
                } else {
                    let out = |p: &V3| add(j.at, j.turn.times(each(j.scale, *p)));
                    s.points.iter().step_by(5).map(out).collect()
                };
                for mut p in points {
                    p[2] = p[2].max(clip.above.unwrap_or(f32::MIN));
                    for i in 0..3 {
                        lo[i] = lo[i].min(p[i]);
                        hi[i] = hi[i].max(p[i]);
                    }
                }
            }
            for f in self.burning(&joints) {
                lo[2] = lo[2].min(f.foot[2]);
                for i in 0..3 {
                    // Flames and smoke rise well above their foot.
                    let up = if f.beam { f.high } else { f.half * 4.0 };
                    let more = if i == 2 { up } else { f.half };
                    lo[i] = lo[i].min(f.foot[i] - if i == 2 { 0.0 } else { f.half });
                    hi[i] = hi[i].max(f.foot[i] + more);
                }
            }
        }
        if lo[0] > hi[0] {
            return ([-0.5; 3], [0.5; 3]);
        }
        (lo, hi)
    }

    fn burning(&self, joints: &[Joint]) -> Vec<Flame> {
        let Some(plan) = &self.burns else {
            return Vec::new();
        };
        // Straight from the front.
        let camera = Camera {
            depth: 0.0,
            ..self.camera
        };
        let flame = |s: &Solid| {
            let [left, top, right, low] = s.reach(camera)?;
            let m = s.pieces.first()?;
            let skin = &self.model.skins[self.model.parts[m.part].skin];
            let half = (right - left) * 0.5;
            // Clips put a flame out by making it as good as nothing.
            (half * DRAWN * self.model.size > 0.4).then(|| Flame {
                foot: [(left + right) * 0.5, ball(&m.placed).0[1], -low],
                half,
                high: low - top,
                ramp: skin.ramp,
                sheds: skin.sheds.clone(),
                beam: skin.beams,
            })
        };
        let solids = Solid::all(&self.model, plan, joints, camera);
        solids.iter().filter_map(flame).collect()
    }

    /// Takes the pose of a moment, so many seconds into a clip. Of the corners only the [`Form::loose`] ones change.
    pub fn pose(&mut self, clip: &str, seconds: f64) {
        let clip = self.clip(clip);
        let joints = self.posed(&clip, moment(&clip, seconds));
        self.above = clip.above;
        self.bones = joints.iter().map(row).collect();
        self.flames = self.burning(&joints);
        self.flow(&joints);
        self.fresh.clear();
        let now = self.moving(&joints);
        if now == self.painted {
            return;
        }
        self.painted = now;
        let marks = self.marks(&joints, false);
        let movers: Vec<_> = marks
            .iter()
            .filter(|l| {
                let m = &self.model.marks[l.mark];
                m.on.as_ref().is_some_and(|b| *b != m.bone)
            })
            .map(|l| (l.on, ball(&l.placed).0, l.reach))
            .collect();
        for t in 0..self.tiles.len() {
            if !self.tiles[t].may {
                continue;
            }
            let s = &self.skins[self.tiles[t].skin];
            let p = s.quads[self.tiles[t].quad].map(|i| s.points[i as usize]);
            let half = len(sub(p[0], p[2])).max(len(sub(p[1], p[3])));
            let is = movers
                .iter()
                .any(|m| m.0 == s.bone && len(sub(m.1, p[0])) < m.2 + half);
            let was = std::mem::replace(&mut self.tiles[t].is, is);
            if is || was {
                let paint = self.paint(&self.tiles[t], &marks);
                self.put(t, &paint);
                let (from, side) = (self.tiles[t].at.1, u32::from(self.tiles[t].side));
                self.fresh.push(from..from + side);
            }
        }
        self.fresh.sort_by_key(|r| r.start);
        self.fresh.dedup_by(|b, a| {
            let meets = b.start <= a.end;
            if meets {
                a.end = a.end.max(b.end);
            }
            meets
        });
    }

    /// Lays what is loose onto the surface of its solid.
    fn flow(&mut self, joints: &[Joint]) {
        if self.loose.is_empty() {
            return;
        }
        let solids = Solid::all(&self.model, &self.plan, joints, self.camera);
        let balls: Vec<Vec<_>> = solids
            .iter()
            .map(|s| s.pieces.iter().map(|m| ball(&m.placed)).collect())
            .collect();
        let fine = self.extent / FINE;
        let mut at: Vec<(V3, Option<V3>)> = Vec::new();
        for s in self.skins.iter().filter(|s| s.loose) {
            let corners = &mut self.corners[s.first..s.first + s.quads.len() * 4];
            let joint = &joints[s.bone];
            if hidden(joint) {
                corners.iter_mut().for_each(|c| c.at = joint.at);
                continue;
            }
            let before = self.plan.pieces[..s.piece].iter();
            let me = before
                .filter(|q| q.solid == Some(s.solid) && !hidden(&joints[q.bone]))
                .count();
            let solid = &solids[s.solid];
            let m = &solid.pieces[me];
            let leads = match (s.own.pieces[0].placed.shape, m.placed.shape) {
                (Shape::Limb { to: was, .. }, Shape::Limb { to, .. })
                | (Shape::Bough { to: was, .. }, Shape::Bough { to, .. })
                    if self.model.parts[m.part].toward.is_some() =>
                {
                    Some((was, to))
                }
                _ => None,
            };
            at.clear();
            if let (Some(web), Some(now)) = (s.web, spread(&m.placed)) {
                let stands = stands_out(m.grain) > 0.0;
                at.extend(web.points(&now).into_iter().map(|(p, way)| {
                    let (p, way) = (m.placed.world(p), unit(m.placed.way_out(way)));
                    let (p, way) =
                        joined(solid, &balls[s.solid], me, p, stands, fine).unwrap_or((p, way));
                    (p, Some(way))
                }));
            } else {
                at.extend(s.inside.iter().map(|p| {
                    let p = leads.map_or(*p, |(was, to)| bent(*p, was, to));
                    let p = m.placed.world(p);
                    match joined(solid, &balls[s.solid], me, p, leads.is_some(), fine) {
                        Some((p, way)) => (p, Some(way)),
                        None => (p, None),
                    }
                }));
            }
            let turn = joint.turn.then(&Mat::scale(joint.scale.map(|s| 1.0 / s)));
            for (k, (q, f)) in s.quads.iter().zip(&s.facing).enumerate() {
                for (c, (i, f)) in q.iter().zip(f).enumerate() {
                    let (p, way) = at[*i as usize];
                    let way = way.unwrap_or_else(|| unit(turn.times(*f)));
                    corners[k * 4 + c] = corner(p, way, s.open[*i as usize]);
                }
            }
        }
    }
}

/// Which way a mark at this place of a bone looks out: to the side it is on, and hardly up or down.
fn outward(middle: V3) -> V3 {
    let way = [middle[0], middle[1], middle[2] * 0.3];
    if len(way) < 1e-3 {
        [0.0, 1.0, 0.0]
    } else {
        unit(way)
    }
}

fn corner(at: V3, way: V3, open: f32) -> Corner {
    let [x, y, z] = way.map(|v| (v * 127.0).round() as i8);
    Corner {
        at,
        normal: [x, y, z, (open.clamp(0.0, 1.0) * 127.0) as i8],
    }
}

fn row(j: &Joint) -> Row {
    let whole = !hidden(j);
    let (scale, back) = if whole {
        (j.scale, j.scale.map(|s| 1.0 / s))
    } else {
        ([0.0; 3], [1.0; 3])
    };
    let (out, ways) = (
        j.turn.then(&Mat::scale(scale)).0,
        j.turn.then(&Mat::scale(back)).0,
    );
    let with = |v: V3, w: f32| [v[0], v[1], v[2], w];
    let end = j.ends.map_or([0.0, 0.0, 0.0, 1e9], |far| {
        let way = j.turn.times([1.0, 0.0, 0.0]);
        with(way, dot(way, j.at) + far)
    });
    [
        with(out[0], j.at[0]),
        with(out[1], j.at[1]),
        with(out[2], j.at[2]),
        with(ways[0], 0.0),
        with(ways[1], 0.0),
        with(ways[2], 0.0),
        end,
    ]
}

/// Where a point of one member comes to lie on the surface they all make together, and the way out there. None where the
/// others have no say.
fn joined(
    s: &Solid,
    balls: &[(V3, f32)],
    me: usize,
    p: V3,
    always: bool,
    fine: f32,
) -> Option<(V3, V3)> {
    let soft = s.softest;
    let (mut among, mut least) = (1u64 << me, f32::MAX);
    for (i, (m, (middle, r))) in s.pieces.iter().zip(balls).enumerate() {
        let more = soft + stands_out(m.grain);
        if i == me || len(sub(p, *middle)) - r > more {
            continue;
        }
        let d = m.placed.distance(m.placed.inside(p));
        if d < more {
            among |= 1 << i;
            least = least.min(d);
        }
    }
    if among == 1 << me && !always {
        return None;
    }
    let far = |p: V3| s.distance(p, among).0;
    if far(p) < -0.6 * soft - 0.1 * fine {
        // Deep inside the others, where nobody sees it.
        return Some((p, [0.0, 0.0, 1.0]));
    }
    // What the other has a skin for as well stays a little under that one.
    let level = 0.15 * least.min(0.0);
    let (e, most) = (fine * 0.1, soft * 0.6 + fine);
    let mut p = p;
    for _ in 0..2 {
        let (way, d) = slope(far, p, e);
        p = sub(p, mul(way, (d - level).clamp(-most, most)));
    }
    Some((p, slope(far, p, e).0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Baker;
    use content::Content;
    use core_::geom::Dir8;

    fn all(content: &Content, every: usize) {
        let mut seen = 0;
        for (_, name, model) in content.models.iter().step_by(every) {
            if model.parts.iter().all(|p| model.skins[p.skin].is_mark()) {
                continue;
            }
            let mut form = Form::new(Arc::new(model.clone()));
            assert!(!form.corners.is_empty(), "{name} is nothing");
            let baker = Baker::new(model, 32);
            let camera = Camera::new(model, 32);
            for (word, clip) in &model.clips {
                for f in [0, clip.frames / 2] {
                    let seconds = f64::from(clip.seconds) * f64::from(f) / f64::from(clip.frames);
                    form.pose(word, seconds + 1e-7);
                    let mut room = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    for (c, l) in form.corners.iter().zip(&form.places) {
                        let j = &form.bones[(l.bone & 0xfff) as usize];
                        // Clips put things away by making them as good as nothing.
                        let size = |i: usize| (0..3).map(|r| j[r][i] * j[r][i]).sum::<f32>().sqrt();
                        if l.bone & Place::LOOSE == 0 && (0..3).any(|i| size(i) < 0.02) {
                            continue;
                        }
                        let p = if l.bone & Place::LOOSE != 0 {
                            c.at
                        } else {
                            let v = [c.at[0], c.at[1], c.at[2], 1.0];
                            [0, 1, 2].map(|r| (0..4).map(|i| j[r][i] * v[i]).sum())
                        };
                        assert!(p.iter().all(|v| v.is_finite()), "{name} {word} {f}");
                        let end = form.bones[(l.bone >> 12 & 0xfff) as usize][6];
                        if form.above.is_some_and(|a| p[2] < a)
                            || dot(p, [end[0], end[1], end[2]]) > end[3]
                        {
                            continue;
                        }
                        let [x, y] = camera.flat(p).map(|v| v * camera.px);
                        room = [
                            room[0].min(x),
                            room[1].min(y),
                            room[2].max(x),
                            room[3].max(y),
                        ];
                    }
                    let b = baker.bake(word, f, Dir8::S);
                    let mut drawn = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
                    for y in 0..i32::from(b.h) {
                        for x in 0..i32::from(b.w) {
                            if b.get(x, y).is_some_and(|t| t.cover == crate::Cover::Full) {
                                let (x, y) = (x - b.pivot.x, y - b.pivot.y);
                                drawn = [
                                    drawn[0].min(x),
                                    drawn[1].min(y),
                                    drawn[2].max(x + 1),
                                    drawn[3].max(y + 1),
                                ];
                            }
                        }
                    }
                    if drawn[0] > drawn[2] {
                        continue;
                    }
                    assert!(room[0] < room[2], "{name} {word} {f}: nothing to see");
                    for i in 0..4 {
                        let off = room[i] - drawn[i] as f32;
                        assert!(
                            off.abs() < 3.5,
                            "{name} {word} {f}: {room:?} is not {drawn:?}"
                        );
                    }
                    seen += 1;
                }
            }
        }
        assert!(seen > 0);
    }

    /// Some of all models, in every clip: they are there, and as large and in the same place as their drawings.
    #[test]
    fn a_form_is_where_its_drawing_is() {
        all(&Content::embedded().expect("content"), 23);
    }

    /// Webs between bones lie on what the drawings show of them at every moment, open or folded.
    #[test]
    fn webs_go_along_with_their_bones() {
        // Only creatures have wings, and they are not among the models: a wing alone, that beats.
        let wing = r#"(
            front: 0.5,
            skins: [(ramp: "bark"), (ramp: "leaf")],
            bones: [
                (name: "wrist", at: (0.2, 0, 0.9)),
                (name: "hold", at: (0, 0, 0.3)),
                (name: "rib{i}", times: 3, parent: "wrist"),
                (name: "tip{i}", times: 3, parent: "rib{i}", at: ("0.7 * cos(30 * i - 30)", "-0.05 * i", "-0.7 * sin(30 * i - 30)")),
            ],
            parts: [
                (bone: "rib{i}", times: 2, skin: 1, shape: Web(a: (0.1, 0, 0), b: (0, 0, -0.1), thick: 0.013, sag: 0.2), toward: "tip{i}", and: "tip{i+1}"),
                (bone: "wrist", skin: 1, shape: Web(a: (0.1, 0, 0), b: (0, 0, -0.1), thick: 0.013, sag: 0.2), toward: "tip3", and: "hold"),
                (bone: "rib{i}", times: 3, skin: 0, shape: Limb(to: (0.1, 0, 0), from_r: 0.03, to_r: 0.012), toward: "tip{i}"),
            ],
            clips: {"idle": (seconds: 1, frames: 8, tracks: [
                (bone: "rib1", of: Turn, waves: [(amount: (0, 22, 0))]),
                (bone: "rib3", of: Turn, waves: [(amount: (0, -22, 0))]),
            ])},
        )"#;
        let content = Content::embedded_with(&[("models/test-wing.ron", wing)]).expect("content");
        let named = content.models.iter().find(|m| m.1 == "test-wing");
        let model = named.expect("the wing").2;
        let (word, clip) = model.clips.iter().next().expect("a clip");
        let mut form = Form::new(Arc::new(model.clone()));
        let mut seen = 0;
        for k in 0..4 {
            let seconds = f64::from(clip.seconds) * f64::from(k) / 4.0;
            form.pose(word, seconds);
            let joints = free(model, clip, moment(clip, seconds), form.camera);
            let solids = Solid::all(&form.model, &form.plan, &joints, form.camera);
            for s in form.skins.iter().filter(|s| s.loose && s.web.is_some()) {
                let part = form.plan.pieces[s.piece].part;
                let [m] = &solids[s.solid].pieces[..] else {
                    panic!("a web that flows into something else");
                };
                assert_eq!(m.part, part);
                let thick = thinnest(&m.placed.shape) * m.placed.scale + m.placed.grown;
                for c in &form.corners[s.first..s.first + s.quads.len() * 4] {
                    let d = m.placed.distance(m.placed.inside(c.at));
                    // Where its edge would hang in beyond its foot, nothing is left of it but there.
                    let foot = len(sub(c.at, m.placed.at)) < thick * 2.0;
                    let on = d < thick * 0.2 + stands_out(m.grain) + 1e-4;
                    assert!(on || (foot && d.is_finite()), "{word} {seconds}: {d} off");
                    seen += 1;
                }
            }
        }
        assert!(seen > 1000, "{seen}");
    }

    #[test]
    #[ignore = "minutes long: every model there is"]
    fn every_form_is_where_its_drawing_is() {
        all(&Content::embedded().expect("content"), 1);
    }
}
