//! Looks at each solid by itself: how far away it is at every pixel, whether or not something is in front.

use crate::grain::stands_out;
use crate::pose::Camera;
use crate::shape::around;
use crate::solid::{Member, Solid};
use crate::vec::{add, dot, each, mul, sub, unit};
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

    pub fn new(solid: &Solid, camera: Camera, above: Option<f32>) -> Self {
        let Some(reach) = solid.reach(camera) else {
            return Self {
                frame: Frame {
                    x0: 0,
                    y0: 0,
                    x1: 0,
                    y1: 0,
                },
                away: Vec::new(),
                ends: None,
            };
        };
        let frame = Frame::of(reach, camera.px);
        let mut layer = Self {
            frame,
            away: vec![NOTHING; frame.wide() * frame.high()],
            ends: solid.ends,
        };
        let away = camera.away();
        let boxes: Vec<Hull> = solid
            .pieces
            .iter()
            .map(|m| Hull::new(m, solid.softest, away, camera))
            .collect();
        let mut i = 0;
        for y in frame.y0..frame.y1 {
            for x in frame.x0..frame.x1 {
                let from = start(x, y, camera);
                let d = follow(solid, &boxes, from, away, camera.px);
                if d < NOTHING && above.is_none_or(|a| add(from, mul(away, d))[2] >= a) {
                    layer.away[i] = d;
                }
                i += 1;
            }
        }
        layer.tidy(solid, camera);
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
        -(y as f32 + 0.5) / camera.px,
    ]
}

/// What a member keeps within, seen along the line of sight. Most pixels are settled here, and the rest
/// start close to the surface.
struct Hull {
    lo: V3,
    hi: V3,
    way: V3,
    round: Round,
}

/// Tighter than the box for shapes that leave its corners empty.
enum Round {
    No,
    /// One over half its size.
    Egg(V3),
    /// Direction of its axis and its thickness.
    Rod(V3, f32),
}

impl Hull {
    fn new(m: &Member, soft: f32, away: V3, camera: Camera) -> Self {
        let (lo, hi) = around(&m.placed.shape);
        let more =
            (soft * 0.5 + stands_out(m.grain) + m.placed.grown + 0.02 / camera.px) / m.placed.scale;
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
                Shape::Ball(r) => egg([r; 3]),
                Shape::Egg(half) => egg(half),
                Shape::Limb { to, from_r, to_r } if to != [0.0; 3] => {
                    Round::Rod(unit(to), from_r.max(to_r) + more)
                }
                _ => Round::No,
            },
        }
    }

    fn crossed(&self, from: V3) -> Option<(f32, f32)> {
        let round = match self.round {
            Round::No => (f32::MIN, f32::MAX),
            Round::Egg(scale) => through(each(from, scale), each(self.way, scale), 1.0)?,
            Round::Rod(axis, r) => {
                let off = |v: V3| sub(v, mul(axis, dot(v, axis)));
                through(off(from), off(self.way), r)?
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
fn through(from: V3, way: V3, r: f32) -> Option<(f32, f32)> {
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

fn follow(solid: &Solid, boxes: &[Hull], from: V3, way: V3, px: f32) -> f32 {
    let (mut near, mut far, mut among) = (f32::MAX, f32::MIN, 0u64);
    for (i, (m, b)) in solid.pieces.iter().zip(boxes).enumerate() {
        if let Some((a, z)) = b.crossed(m.placed.inside(from)) {
            near = near.min(a);
            far = far.max(z);
            among |= 1 << i;
        }
    }
    if among == 0 {
        return NOTHING;
    }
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
