//! Looks at each solid by itself: how far away it is at every pixel, whether or not something is in front.

use crate::grain::stands_out;
use crate::pose::Camera;
use crate::shape::{Faces, around};
use crate::solid::{Member, Solid};
use crate::vec::{add, dot, each, len, mul, sub, unit};
use content::bend::Bend;
use content::model::{Grain, Shape, V3};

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

/// One solid seen alone. Distances are in tiles, away from the viewer.
pub struct Layer {
    pub frame: Frame,
    pub away: Vec<f32>,
    sights: Vec<Sight>,
    ends: Option<(V3, f32)>,
}

impl Layer {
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
            let layer = Self::new(&solids[i], camera, above, &veil, continuous);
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
    ) -> Self {
        let exact = matches!(&solid.pieces[..], [m] if Hull::exact(m));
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
                ends: None,
            };
        };
        let frame = Frame::of(reach, camera.px);
        let mut layer = Self {
            frame,
            away: vec![NOTHING; frame.wide() * frame.high()],
            sights: Vec::new(),
            ends: solid.ends,
        };
        let away = camera.away();
        // A single unmodified convex primitive has an exact ray interval.
        // Its first intersection is already the depth. Neither the safety
        // margin used to find candidates nor edge cleanup belongs in its mask.
        let mut boxes: Vec<(usize, Hull)> = Vec::with_capacity(solid.pieces.len());
        for (n, m) in solid.pieces.iter().enumerate() {
            match &m.placed.bend {
                // A bent limb leaves most of its box empty: one for each stretch of it.
                Some(b) => {
                    boxes.extend(Hull::along(b, m, solid.softest, away, camera).map(|h| (n, h)))
                }
                None => boxes.push((n, Hull::new(m, solid.softest, away, camera, exact))),
            }
        }
        // Each member is looked for only where its box is on the picture: great creatures have many small ones.
        let mut sights = vec![Sight::NOTHING; layer.away.len()];
        for (n, hull) in boxes {
            let m = &solid.pieces[n];
            let f = hull.seen(m, camera, frame);
            // Give an edge lying exactly through pixel centres to just one
            // side. Otherwise a 1 px strip at an integer centre can hit two
            // columns (or miss both after a roundoff in its face planes).
            let bias = if exact && matches!(m.placed.shape, Shape::Crystal { .. } | Shape::Box(..))
            {
                [0.00002 / camera.px, 0., camera.rise() * 0.00001 / camera.px]
            } else {
                [0.; 3]
            };
            for y in f.y0..f.y1 {
                for x in f.x0..f.x1 {
                    let met = hull.crossed(m.placed.inside(add(start(x, y, camera), bias)));
                    if let (Some((near, far)), Some(i)) = (met, frame.index(x, y)) {
                        sights[i].meets(n, near, far);
                    }
                }
            }
            if continuous && exact {
                hull.connect(m, camera, frame, &mut sights);
            }
        }
        let hidden = veil.hides(frame, &sights);
        let mut i = 0;
        for y in frame.y0..frame.y1 {
            for x in frame.x0..frame.x1 {
                let from = start(x, y, camera);
                let seen = sights[i].among != 0 && !hidden.as_ref().is_some_and(|h| h[i]);
                let d = if seen && exact {
                    sights[i].near
                } else if seen {
                    follow(solid, &sights[i], from, away, camera.px)
                } else {
                    NOTHING
                };
                if d < NOTHING && above.is_none_or(|a| add(from, mul(away, d))[2] >= a) {
                    layer.away[i] = d;
                }
                i += 1;
            }
        }
        layer.sights = sights;
        if !exact {
            layer.tidy(solid, camera);
        }
        layer
    }

    /// Takes single pixels off flat edges and fills single notches in them: what sampling leaves on a
    /// smooth edge, and a hand would not draw. Tips, teeth and thin things are left alone.
    fn tidy(&mut self, solid: &Solid, camera: Camera) {
        let thin = |m: &Member| m.placed.grown > 0.0 || matches!(m.grain, Some(Grain::Leaves(_)));
        if solid.pieces.iter().any(thin) || camera.px < 8.0 {
            return;
        }
        let before = self.away.clone();
        let f = self.frame;
        let at = |x: i32, y: i32| f.index(x, y).map_or(NOTHING, |i| before[i]);
        let mut i = 0;
        for y in f.y0..f.y1 {
            for x in f.x0..f.x1 {
                let full = before[i] < NOTHING;
                for (ux, uy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    // `u` is out of the edge, `s` along it.
                    let (sx, sy) = (uy, ux);
                    let is =
                        |a: i32, b: i32| at(x + ux * a + sx * b, y + uy * a + sy * b) < NOTHING;
                    if full {
                        let lone = !is(1, 0) && !is(0, 1) && !is(0, -1);
                        if lone && (-2..=2).all(|b| is(-1, b)) {
                            self.away[i] = NOTHING;
                        }
                    } else if !is(1, 0) && (-2..=2).all(|b| b == 0 || is(0, b)) && is(-1, 0) {
                        self.away[i] = at(x - ux, y - uy);
                    }
                }
                i += 1;
            }
        }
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
                Shape::Ball(_) | Shape::Egg(_) => m.placed.grown == 0.,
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

    /// Keep a projected centre line through a thin solid. Take one sample
    /// per row (or column on a shallow slope), so successive cells touch.
    /// This happens before the depth test, never across occluders or cuts.
    fn connect(&self, member: &Member, camera: Camera, frame: Frame, sights: &mut [Sight]) {
        let placed = &member.placed;
        let endpoints = match placed.shape {
            Shape::Crystal {
                height,
                tip,
                cut,
                foot,
                wide,
                ..
            } if cut == 0. && tip == [0.; 2] && height > foot.max(wide) => {
                [[0.; 3], [0., 0., height]]
            }
            Shape::Box(_, _) | Shape::Crystal { .. } | Shape::Drum { .. } if placed.grown > 0. => {
                // Pick the longest projected axis, including edge-on discs.
                let middle = mul(add(self.lo, self.hi), 0.5);
                let mut best = 0.;
                let mut axis = [0.; 3];
                for k in 0..3 {
                    let mut v = [0.; 3];
                    v[k] = (self.hi[k] - self.lo[k]) * 0.5;
                    let [x, y] = camera.flat(placed.way_to_world(v));
                    if x * x + y * y > best {
                        axis = v;
                        best = x * x + y * y;
                    }
                }
                [sub(middle, axis), add(middle, axis)]
            }
            _ => return,
        };
        let [a, b] = endpoints.map(|v| camera.flat(placed.world(v)).map(|d| d * camera.px));
        let major = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
        let delta = b[major] - a[major];
        let first = a[major].min(b[major]);
        let last = a[major].max(b[major]);
        let lo = (first - 0.5).ceil() as i32;
        let hi = (last - 0.5).ceil() as i32;
        for i in lo..hi.max(lo + 1) {
            let t = if hi <= lo {
                0.5
            } else {
                ((i as f32 + 0.5 - first) / delta.abs()).clamp(0., 1.)
            };
            let t = if delta < 0. { 1. - t } else { t };
            let pos = add(endpoints[0], mul(sub(endpoints[1], endpoints[0]), t));
            let [x, y] = camera
                .flat(placed.world(pos))
                .map(|v| (v * camera.px - 0.00002).floor() as i32);
            let Some(ix) = frame.index(x, y) else {
                continue;
            };
            if sights[ix].among != 0 {
                continue;
            }
            // Use the surface depth at the subpixel sample, so the repair
            // can still be hidden by a closer piece of the model.
            let world = placed.world(pos);
            let depth = world[1] / camera.away()[1];
            if let Some((near, far)) = self.crossed(pos) {
                sights[ix].meets(0, depth + near, depth + far);
            }
        }
    }

    fn crossed(&self, from: V3) -> Option<(f32, f32)> {
        let round = match self.round {
            Round::No => (f32::MIN, f32::MAX),
            Round::Faces(faces, more) => return faces.crossed(from, self.way, more),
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
        // A filled notch is as near as what is beside it.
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
    let close = 0.02 / px;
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
            return t + d / slope;
        }
        last = (d, d.max(close));
        t += last.1;
        if t > far {
            return NOTHING;
        }
    }
    // Skimming along a surface: it is as good as touched.
    let (d, _) = solid.distance(add(from, mul(way, t)), among);
    if d < 0.2 / px { t } else { NOTHING }
}
