//! Looks at each solid by itself: how far away it is at every pixel, whether or not something is in front.

pub(crate) mod coverage;
mod path;
mod ridge;
mod spans;
use ridge::Ridge;

use crate::grain::stands_out;
use crate::pose::Camera;
use crate::shape::{Faces, around};
use crate::solid::{Member, Solid};
use crate::vec::{add, dot, each, len, mul, sub, unit};
use content::bend::Bend;
use content::model::{Shape, V3};

pub const NOTHING: f32 = f32::INFINITY;

/// A rectangle of pixels, right and bottom excluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Frame {
    pub fn of(reach: [f32; 4], px: f32) -> Self {
        Self {
            x0: (reach[0] * px + 0.01).floor() as i32,
            y0: (reach[1] * px + 0.01).floor() as i32,
            x1: (reach[2] * px - 0.01).ceil() as i32,
            y1: (reach[3] * px - 0.01).ceil() as i32,
        }
    }

    pub fn with(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn wide(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn high(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1)
            .then(|| (y - self.y0) as usize * self.wide() + (x - self.x0) as usize)
    }
}

/// Optional per-pose coverage. The normal bake samples pixel centres.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sampling<'a> {
    pub keep: Option<&'a (dyn Fn(usize, i32, i32) -> bool + Sync)>,
    pub offset: Option<&'a (dyn Fn(usize, i32, i32) -> [f32; 2] + Sync)>,
}

impl Sampling<'_> {
    #[inline]
    pub fn origin(&self, solid: usize, x: i32, y: i32, camera: Camera) -> V3 {
        let mut ray = start(x, y, camera);
        if let Some(offset) = self.offset {
            let [dx, dy] = offset(solid, x, y);
            ray[0] += dx / camera.px;
            ray[2] += camera.rise() * dy / camera.px;
        }
        ray
    }
}

/// One solid seen alone. Distances are in tiles, away from the viewer.
pub struct Layer {
    pub frame: Frame,
    pub away: Vec<f32>,
    sights: Vec<Sight>,
    pub ridge: Option<Box<Ridge>>,
    // Unit normal and a point on an infinitely thin face.
    plane: Option<(V3, V3)>,
    ends: Option<(V3, f32)>,
}

impl Layer {
    /// Compare the actual planes, not the depths of two different pixels.
    /// Even a flat sheet can have a large depth gradient seen edge on.
    pub fn coplanar(&self, other: &Self) -> bool {
        let (Some((a, p)), Some((b, q))) = (self.plane, other.plane) else {
            return false;
        };
        len(crate::vec::cross(a, b)) < 1e-5
            && dot(a, sub(p, q)).abs().max(dot(b, sub(p, q)).abs()) < 1e-6
    }

    pub fn planar(&self) -> bool {
        self.plane.is_some()
    }

    /// Whether what is seen at this pixel lies past the solid's end, where a neighbour goes on with it.
    pub fn beyond(&self, x: i32, y: i32, camera: Camera) -> bool {
        self.ends.is_some_and(|(way, far)| {
            let world = add(start(x, y, camera), mul(camera.away(), self.at(x, y)));
            // Half open, so that of two neighbours exactly one draws the pixel between them.
            let past = dot(way, world) - far;
            past > 1e-3 || (past > -1e-3 && way[0] + way[1] > 0.0)
        })
    }

    pub fn at(&self, x: i32, y: i32) -> f32 {
        self.frame.index(x, y).map_or(NOTHING, |i| self.away[i])
    }

    /// The members the line of sight through a pixel may meet farther away than `first`, a bit each.
    pub fn among(&self, x: i32, y: i32, first: f32) -> u64 {
        let sight = self.frame.index(x, y).and_then(|i| self.sights.get(i));
        sight.filter(|s| s.far > first).map_or(0, |s| s.among)
    }

    /// Layers of all solids. The nearest are looked at first, so that what they hide need not be.
    pub fn all(
        solids: &[Solid],
        camera: Camera,
        above: Option<f32>,
        frame: Frame,
        continuous: bool,
        sampling: Sampling<'_>,
        opaque: impl Fn(usize) -> bool,
    ) -> Vec<Self> {
        let mut order: Vec<(f32, usize)> = solids
            .iter()
            .enumerate()
            .map(|(i, s)| (s.nearest(camera), i))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut veil = Veil::new(frame);
        let mut out: Vec<Option<Self>> = solids.iter().map(|_| None).collect();
        for (_, i) in order {
            let layer = Self::new(&solids[i], camera, above, &veil, continuous, sampling, i);
            if opaque(i) {
                veil.draw_before(&layer);
            }
            out[i] = Some(layer);
        }
        out.into_iter().flatten().collect()
    }

    /// Where the veil hides the solid for certain, nothing is found.
    fn new(
        solid: &Solid,
        camera: Camera,
        above: Option<f32>,
        veil: &Veil,
        continuous: bool,
        sampling: Sampling<'_>,
        index: usize,
    ) -> Self {
        let Some(reach) = solid.reach(camera) else {
            return Self {
                frame: Frame {
                    x0: 0,
                    y0: 0,
                    x1: 0,
                    y1: 0,
                },
                away: Vec::new(),
                sights: Vec::new(),
                ridge: None,
                plane: None,
                ends: None,
            };
        };
        let frame = Frame::of(reach, camera.px);
        let mut layer = Self {
            frame,
            away: vec![NOTHING; frame.wide() * frame.high()],
            sights: Vec::new(),
            ends: solid.ends,
            plane: match solid.pieces.as_slice() {
                [m] if matches!(
                    m.placed.shape,
                    Shape::Crystal { height: 0., .. } | Shape::Drum { half: 0., .. }
                ) =>
                {
                    let u = m.placed.way_to_world([1., 0., 0.]);
                    let v = m.placed.way_to_world([0., 1., 0.]);
                    Some((unit(crate::vec::cross(u, v)), m.placed.at))
                }
                _ => None,
            },
            ridge: None,
        };
        let away = camera.away();
        // A compound part can contain both exact and sculpted pieces. Only
        // use the padded search hull where we need to trace a blend or cut.
        let blend = solid.pieces.len() > 1 && solid.softest > 0.;
        let mut exact = 0u64;
        let mut boxes: Vec<(usize, Hull)> = Vec::with_capacity(solid.pieces.len());
        for (n, m) in solid.pieces.iter().enumerate() {
            let analytic = Hull::exact(m);
            if analytic {
                exact |= 1 << n;
            }
            match &m.placed.bend {
                // A bent limb leaves most of its box empty: one for each stretch of it.
                Some(b) => {
                    boxes.extend(Hull::along(b, m, solid.softest, away, camera).map(|h| (n, h)))
                }
                None => boxes.push((
                    n,
                    Hull::new(m, solid.softest, away, camera, analytic && !blend),
                )),
            }
        }
        // Each member is looked for only where its box is on the picture: great creatures have many small ones.
        let mut sights = vec![Sight::NOTHING; layer.away.len()];
        for (n, hull) in boxes {
            let m = &solid.pieces[n];
            let f = hull.seen(m, camera, frame);
            let bias = bias(m, camera);
            for y in f.y0..f.y1 {
                for x in f.x0..f.x1 {
                    let met = hull.crossed(
                        m.placed
                            .inside(add(sampling.origin(index, x, y, camera), bias)),
                    );
                    if let (Some((near, far)), Some(i)) = (met, frame.index(x, y)) {
                        sights[i].meets(n, near, far);
                    }
                }
            }
        }
        let hidden = veil.hides(frame, &sights);
        let mut i = 0;
        for y in frame.y0..frame.y1 {
            for x in frame.x0..frame.x1 {
                let from = sampling.origin(index, x, y, camera);
                let seen = sights[i].among != 0 && !hidden.as_ref().is_some_and(|h| h[i]);
                let sight = &sights[i];
                let d = if !seen {
                    NOTHING
                } else if sight.among & !exact == 0 && !blend {
                    sight.near
                } else if sight.among & !exact == 0 && sight.among.is_power_of_two() {
                    // A soft join elsewhere cannot grow this exposed edge.
                    let m = &solid.pieces[sight.among.trailing_zeros() as usize];
                    let hull = Hull::new(m, 0., away, camera, true);
                    hull.crossed(m.placed.inside(add(from, bias(m, camera))))
                        .map_or(NOTHING, |hit| hit.0)
                } else {
                    follow(solid, sight, from, away, camera.px)
                };
                if d < NOTHING
                    && sampling.keep.is_none_or(|keep| keep(index, x, y))
                    && above.is_none_or(|a| add(from, mul(away, d))[2] >= a)
                {
                    layer.away[i] = d;
                }
                i += 1;
            }
        }
        layer.sights = sights;
        // Never edit the silhouette with a screen-space notch filter. It
        // cannot tell a missed thin feature from a real gap or a cut.
        if continuous {
            path::connect(&mut layer, solid, camera, above, exact);
        }
        layer.ridge = Ridge::of(solid, camera, &layer);
        layer
    }
}

// Assign pixel centres on shared planes to just one side.
fn bias(m: &Member, camera: Camera) -> V3 {
    if matches!(m.placed.shape, Shape::Crystal { .. } | Shape::Box(..)) {
        [0.00002 / camera.px, 0., camera.rise() * 0.00001 / camera.px]
    } else {
        [0.; 3]
    }
}

/// Where the line of sight through a pixel's middle crosses the plane y = 0.
pub fn start(x: i32, y: i32, camera: Camera) -> V3 {
    [
        (x as f32 + 0.5) / camera.px,
        0.0,
        camera.rise() * (y as f32 + 0.5) / camera.px,
    ]
}

/// What a member keeps within, seen along the line of sight. Most pixels are settled here, and the rest
/// start close to the surface.
struct Hull<'a> {
    lo: V3,
    hi: V3,
    way: V3,
    round: Round<'a>,
}

/// Tighter than the box for shapes that leave its corners empty.
enum Round<'a> {
    No,
    /// Exact but for being this much larger on every side.
    Faces(&'a Faces, f32),
    /// One over half its size.
    Egg(V3),
    /// A place on its axis, the direction of that and its thickness.
    Rod(V3, V3, f32),
    Taper(Shape),
}

impl<'a> Hull<'a> {
    /// What a member is larger by than its shape.
    fn more(m: &Member, soft: f32, camera: Camera) -> f32 {
        (soft * 0.5 + stands_out(m.grain) + m.placed.grown + 0.02 / camera.px) / m.placed.scale
    }

    /// Those of the stretches of a bent limb.
    fn along(
        bend: &Bend,
        m: &Member,
        soft: f32,
        away: V3,
        camera: Camera,
    ) -> impl Iterator<Item = Self> {
        let way = m.placed.way_in(away);
        let all = bend.stretches(0.02).count() - 1;
        let more = Self::more(m, soft, camera) + bend.off(all);
        let part = move |i: usize| i as f32 / all as f32;
        (0..all).map(move |i| {
            let (a, b) = (bend.at(part(i)), bend.at(part(i + 1)));
            let r = bend.radius(part(i)).max(bend.radius(part(i + 1))) + more;
            let to = sub(b, a);
            Self {
                lo: std::array::from_fn(|k| a[k].min(b[k]) - r),
                hi: std::array::from_fn(|k| a[k].max(b[k]) + r),
                way,
                round: if len(to) > 1e-6 {
                    Round::Rod(a, unit(to), r)
                } else {
                    Round::No
                },
            }
        })
    }

    fn exact(m: &Member) -> bool {
        m.cuts.is_empty()
            && stands_out(m.grain) == 0.
            && match m.placed.shape {
                Shape::Box(_, round) | Shape::Drum { round, .. } => round == 0.,
                Shape::Crystal { .. } => m.placed.faces.is_some(),
                Shape::Ball(_) | Shape::Egg(_) | Shape::Cone { .. } | Shape::Limb { .. } => true,
                _ => false,
            }
    }

    fn new(m: &'a Member, soft: f32, away: V3, camera: Camera, exact: bool) -> Self {
        let (lo, hi) = around(&m.placed.shape);
        let more = if exact {
            0.
        } else {
            Self::more(m, soft, camera)
        };
        let egg = |half: V3| {
            // An egg made larger on every side is not quite an egg: the more uneven, the more it needs.
            let (a, b) = (
                half[0].min(half[1]).min(half[2]),
                half[0].max(half[1]).max(half[2]),
            );
            let more = more * (a + b) / (2.0 * (a * b).sqrt()) * 1.01;
            Round::Egg(half.map(|h| 1.0 / (h + more)))
        };
        Self {
            lo: lo.map(|v| v - more),
            hi: hi.map(|v| v + more),
            way: m.placed.way_in(away),
            round: match m.placed.shape {
                Shape::Crystal { .. } => {
                    (m.placed.faces.as_ref()).map_or(Round::No, |f| Round::Faces(f, more))
                }
                // The two slabs perpendicular to z provide the end caps.
                Shape::Drum { r, .. } if exact => Round::Rod([0.; 3], [0., 0., 1.], r),
                Shape::Cone { .. } | Shape::Limb { .. } if exact => Round::Taper(m.placed.shape),
                Shape::Ball(r) => egg([r; 3]),
                Shape::Egg(half) => egg(half),
                Shape::Limb { to, from_r, to_r } if to != [0.0; 3] => {
                    Round::Rod([0.0; 3], unit(to), from_r.max(to_r) + more)
                }
                _ => Round::No,
            },
        }
    }

    /// The pixels of a frame through which it may be met, and one more on each side.
    fn seen(&self, m: &Member, camera: Camera, frame: Frame) -> Frame {
        if matches!(self.round, Round::Faces(..)) {
            // Its corners are farther out than those of the box.
            return frame;
        }
        let middle = std::array::from_fn(|i| (self.lo[i] + self.hi[i]) * 0.5);
        let middle = camera.flat(m.placed.world(middle));
        let mut half = [0.0f32; 2];
        for i in 0..3 {
            let mut side = [0.0; 3];
            side[i] = (self.hi[i] - self.lo[i]) * 0.5;
            let side = camera.flat(m.placed.way_to_world(side));
            half = [half[0] + side[0].abs(), half[1] + side[1].abs()];
        }
        let at = |v: f32| (v * camera.px).floor() as i32;
        Frame {
            x0: frame.x0.max(at(middle[0] - half[0]) - 1),
            y0: frame.y0.max(at(middle[1] - half[1]) - 1),
            x1: frame.x1.min(at(middle[0] + half[0]) + 2),
            y1: frame.y1.min(at(middle[1] + half[1]) + 2),
        }
    }

    fn crossed(&self, from: V3) -> Option<(f32, f32)> {
        let round = match self.round {
            Round::No => (f32::MIN, f32::MAX),
            Round::Faces(faces, more) => return faces.crossed(from, self.way, more),
            Round::Taper(shape) => return crate::depth::crossed(&shape, from, self.way, 0.),
            Round::Egg(scale) => through(each(from, scale), each(self.way, scale), 1.0)?,
            Round::Rod(foot, axis, r) => {
                let off = |v: V3| sub(v, mul(axis, dot(v, axis)));
                through(off(sub(from, foot)), off(self.way), r)?
            }
        };
        let (mut near, mut far) = round;
        for i in 0..3 {
            if self.way[i].abs() < 1e-7 {
                if from[i] < self.lo[i] || from[i] > self.hi[i] {
                    return None;
                }
                continue;
            }
            let w = 1.0 / self.way[i];
            let (a, b) = ((self.lo[i] - from[i]) * w, (self.hi[i] - from[i]) * w);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some((near, far))
    }
}

/// Where a line passes through a ball around the origin.
pub fn through(from: V3, way: V3, r: f32) -> Option<(f32, f32)> {
    let (a, b, c) = (dot(way, way), dot(from, way), dot(from, from) - r * r);
    if a < 1e-9 {
        return (c <= 0.0).then_some((f32::MIN, f32::MAX));
    }
    let under = b * b - a * c;
    (under >= 0.0).then(|| {
        let root = under.sqrt();
        ((-b - root) / a, (-b + root) / a)
    })
}

/// Between which distances a line of sight can meet a solid, and which of its members.
#[derive(Clone, Copy)]
struct Sight {
    near: f32,
    far: f32,
    among: u64,
}

impl Sight {
    const NOTHING: Self = Self {
        near: NOTHING,
        far: f32::MIN,
        among: 0,
    };

    fn meets(&mut self, member: usize, near: f32, far: f32) {
        self.near = self.near.min(near);
        self.far = self.far.max(far);
        self.among |= 1 << member;
    }
}

/// The nearest surface drawn so far, pixel by pixel.
struct Veil {
    frame: Frame,
    away: Vec<f32>,
}

impl Veil {
    fn new(frame: Frame) -> Self {
        Self {
            frame,
            away: vec![NOTHING; frame.wide() * frame.high()],
        }
    }

    fn draw_before(&mut self, layer: &Layer) {
        let f = layer.frame;
        let mut i = 0;
        for y in f.y0..f.y1 {
            for x in f.x0..f.x1 {
                if let Some(k) = self.frame.index(x, y) {
                    self.away[k] = self.away[k].min(layer.away[i]);
                }
                i += 1;
            }
        }
    }

    /// Pixels where neither the solid nor anything it does to pixels up to two away can be seen: lines and
    /// smooth edges look that far. None when it is in the open.
    fn hides(&self, frame: Frame, sights: &[Sight]) -> Option<Vec<bool>> {
        let (w, h) = (frame.wide(), frame.high());
        let at = |x: usize, y: usize| {
            let k = self.frame.index(frame.x0 + x as i32, frame.y0 + y as i32);
            k.map_or(NOTHING, |k| self.away[k])
        };
        let mut behind = false;
        // Keep the neighbours of exposed edges available for shading.
        let across = spread(sights.iter().map(|s| s.near).collect(), w, 1, f32::min);
        let mut open = Vec::with_capacity(across.len());
        for (i, near) in across.into_iter().enumerate() {
            let over = near > at(i % w, i / w);
            behind |= over && near < NOTHING;
            open.push(!over);
        }
        debug_assert_eq!(open.len(), w * h);
        behind.then(|| {
            let open = spread(open, w, 2, |a, b| a | b);
            open.into_iter().map(|o| !o).collect()
        })
    }
}

/// Each cell joined with those up to `far` away, to the sides and up and down.
fn spread<T: Copy>(cells: Vec<T>, wide: usize, far: usize, join: impl Fn(T, T) -> T) -> Vec<T> {
    let high = cells.len() / wide.max(1);
    let mut across = cells.clone();
    for (row, from) in across.chunks_mut(wide).zip(cells.chunks(wide)) {
        for by in 1..=far.min(wide - 1) {
            for x in by..wide {
                row[x] = join(row[x], from[x - by]);
                row[x - by] = join(row[x - by], from[x]);
            }
        }
    }
    let mut out = across.clone();
    for by in 1..=far {
        for i in by * wide..wide * high {
            out[i] = join(out[i], across[i - by * wide]);
            out[i - by * wide] = join(out[i - by * wide], across[i]);
        }
    }
    out
}

fn follow(solid: &Solid, sight: &Sight, from: V3, way: V3, px: f32) -> f32 {
    let Sight { near, far, among } = *sight;
    let close = 0.001 / px;
    let mut t = near;
    let mut last = (f32::MAX, 1.0);
    for _ in 0..64 {
        let (d, _) = solid.distance(add(from, mul(way, t)), among);
        if d < close {
            return t;
        }
        // Close to a surface met fairly squarely, the last step tells where it is.
        let slope = (last.0 - d) / last.1;
        if d < 0.4 / px && slope > 0.25 && slope <= 1.01 {
            // An extrapolated step may pass the rim without touching it.
            let hit = t + d / slope;
            if hit <= far && solid.distance(add(from, mul(way, hit)), among).0 < close {
                return hit;
            }
        }
        last = (d, d.max(close));
        t += last.1;
        if t > far {
            return NOTHING;
        }
    }
    let (d, _) = solid.distance(add(from, mul(way, t)), among);
    if d < close { t } else { NOTHING }
}
