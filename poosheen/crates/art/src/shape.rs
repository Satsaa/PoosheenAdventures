//! Distances to the solid shapes, and the boxes they fit in.

use crate::vec::{cross, dot, len, mul, sub};
use content::bend::Bend;
use content::model::{Shape, V3};

/// The flat faces a crystal is cut into, made ready for many looks at it.
#[derive(Clone, Debug)]
pub struct Faces {
    /// The way each looks, and how far that way it is.
    planes: [(V3, f32); Self::MOST],
    many: usize,
    /// From side to side where it is widest.
    wide: f32,
}

impl Faces {
    /// Two rings of sides, the foot, the top and the break.
    const MOST: usize = Shape::SIDES as usize * 2 + 3;

    /// None of what is round.
    pub fn of(shape: &Shape) -> Option<Self> {
        let Shape::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            tip,
            cut,
            uneven,
        } = *shape
        else {
            return None;
        };
        // How much nearer each face is than the farthest: broad ones between narrow ones.
        const NEARER: [f32; Shape::SIDES as usize] = [0.0, 0.33, 0.05, 0.4, 0.14, 0.27, 0.02, 0.36];
        let sides = (sides.round() as usize).clamp(3, Shape::SIDES.into());
        let mut out = Self {
            planes: [([0.0; 3], 0.0); Self::MOST],
            many: 0,
            wide: foot.max(wide) * 2.0,
        };
        let (low, high) = (height * at, height * (1.0 - at));
        let step = std::f32::consts::TAU / sides as f32;
        for k in 0..sides {
            let (sin, cos) = libm::sincosf(step * k as f32);
            let way = [if uneven < 0.0 { sin } else { -sin }, cos];
            let near = libm::cosf(step * 0.5) * (1.0 - uneven.abs() * NEARER[k]);
            let (foot, wide) = (foot * near, wide * near);
            // The inspector can supply one planar polygon. Constrain its
            // in-plane perimeter even though both z bounds coincide.
            if height == 0. {
                out.add([way[0], way[1], 0.], [0.; 3], foot);
            } else if low > 1e-5 {
                out.add([way[0], way[1], (foot - wide) / low], [0.0; 3], foot);
            }
            if high > 1e-5 {
                let aside = way[0] * tip[0] + way[1] * tip[1];
                let up = [way[0], way[1], (wide - aside) / high];
                out.add(up, [0.0, 0.0, low], wide);
            }
        }
        out.add([0.0, 0.0, -1.0], [0.0; 3], 0.0);
        if high <= 1e-5 {
            out.add([0.0, 0.0, 1.0], [0.0; 3], height);
        }
        if cut > 0.0 {
            // Through the middle line of the point.
            let left = height * (1.0 - cut);
            let along = ((left - low) / high.max(1e-5)).max(0.0);
            out.add([0.0, 0.7, 1.0], [tip[0] * along, tip[1] * along, left], 0.0);
        }
        Some(out)
    }

    /// A face that looks this way, `beyond` farther along it than a point.
    fn add(&mut self, way: V3, through: V3, beyond: f32) {
        let long = len(way);
        let far = (dot(way, through) + beyond) / long;
        self.planes[self.many] = (way.map(|v| v / long), far);
        self.many += 1;
    }

    pub(crate) fn all(&self) -> &[(V3, f32)] {
        &self.planes[..self.many]
    }

    pub const fn wide(&self) -> f32 {
        self.wide
    }

    pub fn distance(&self, p: V3) -> f32 {
        let far = |f: &(V3, f32)| dot(f.0, p) - f.1;
        self.all().iter().map(far).fold(f32::MIN, f32::max)
    }

    /// Between which distances a line is inside, when each face is `more` farther out.
    pub fn crossed(&self, from: V3, way: V3, more: f32) -> Option<(f32, f32)> {
        let (mut near, mut far) = (f32::MIN, f32::MAX);
        for (facing, at) in self.all() {
            let (goes, left) = (dot(*facing, way), at + more - dot(*facing, from));
            if goes.abs() < 1e-7 {
                if left < 0.0 {
                    return None;
                }
            } else if goes < 0.0 {
                near = near.max(left / goes);
            } else {
                far = far.min(left / goes);
            }
        }
        (near <= far).then_some((near, far))
    }

    /// The way the face looks that a point is on.
    pub fn facing(&self, p: V3) -> V3 {
        self.all()[self.on(p)].0
    }

    /// How far a point on a face is from the nearest edge of that face.
    pub fn to_edge(&self, p: V3) -> f32 {
        let on = self.on(p);
        let facing = self.planes[on].0;
        let mut nearest = f32::MAX;
        for (k, (other, at)) in self.all().iter().enumerate() {
            let cos = dot(*other, facing);
            let sin = (1.0 - cos * cos).max(0.0).sqrt();
            if k != on && sin > 1e-3 {
                nearest = nearest.min((at - dot(*other, p)).max(0.0) / sin);
            }
        }
        nearest
    }

    fn on(&self, p: V3) -> usize {
        let far = |k: usize| dot(self.planes[k].0, p) - self.planes[k].1;
        (0..self.many).fold(0, |a, k| if far(k) > far(a) { k } else { a })
    }

    /// Whether the edge to another face that is seen runs between this pixel and the next. `sight`, `right` and `down`
    /// are the line of sight and one pixel's steps. Steep edges are looked for to the side and flat ones below, so
    /// that each is one pixel wide.
    pub fn edge(&self, p: V3, sight: V3, right: V3, down: V3) -> bool {
        let on = self.on(p);
        let (facing, _) = self.planes[on];
        let turned = dot(facing, sight);
        if turned > -1e-3 {
            return false;
        }
        // What a step on the picture is on this face.
        let along = |step: V3| {
            let back = dot(facing, step) / turned;
            [0, 1, 2].map(|i| step[i] - sight[i] * back)
        };
        let (right, down) = (along(right), along(down));
        let mut nearest = (1.0, false);
        for (k, (other, at)) in self.all().iter().enumerate() {
            if k == on {
                continue;
            }
            let left = at - dot(*other, p);
            let (x, y) = (dot(*other, right), dot(*other, down));
            let goes = if x.abs() >= y.abs() { x } else { y };
            if goes > 1e-6 && left / goes < nearest.0 {
                nearest = (left / goes, dot(*other, sight) < -1e-3);
            }
        }
        nearest.1
    }
}

fn length2(a: f32, b: f32) -> f32 {
    (a * a + b * b).sqrt()
}

/// How far `p` is from the shape, negative inside. Never much more than the truth, so a ray can step by it.
pub fn distance(shape: &Shape, p: V3) -> f32 {
    match *shape {
        Shape::Ball(r) => len(p) - r,
        Shape::Egg(half) => {
            let q = [p[0] / half[0], p[1] / half[1], p[2] / half[2]];
            let k = len(q);
            if k < 1e-3 {
                return -half[0].min(half[1]).min(half[2]);
            }
            let g = len([q[0] / half[0], q[1] / half[1], q[2] / half[2]]);
            k * (k - 1.0) / g
        }
        Shape::Box(half, round) => {
            let round = round.min(half[0]).min(half[1]).min(half[2]);
            let q: V3 = std::array::from_fn(|i| p[i].abs() - half[i] + round);
            len(q.map(|v| v.max(0.0))) + q[0].max(q[1]).max(q[2]).min(0.0) - round
        }
        Shape::Limb { to, from_r, to_r } => limb(p, to, from_r, to_r),
        Shape::Bough { .. } => Bend::of(shape).map_or(f32::MAX, |b| b.distance(p)),
        Shape::Drum { r, half, round } => {
            let round = round.min(r).min(half);
            let (a, b) = (length2(p[0], p[1]) - r + round, p[2].abs() - half + round);
            a.max(b).min(0.0) + length2(a.max(0.0), b.max(0.0)) - round
        }
        Shape::Cone { base, tip, height } => {
            let h = height * 0.5;
            let q = [length2(p[0], p[1]), p[2] - h];
            let k = [tip - base, 2.0 * h];
            let cap = [
                q[0] - q[0].min(if q[1] < 0.0 { base } else { tip }),
                q[1].abs() - h,
            ];
            let along = ((tip - q[0]) * k[0] + (h - q[1]) * k[1]) / (k[0] * k[0] + k[1] * k[1]);
            let along = along.clamp(0.0, 1.0);
            let side = [q[0] - tip + k[0] * along, q[1] - h + k[1] * along];
            let inside = side[0] < 0.0 && cap[1] < 0.0;
            let d = (cap[0] * cap[0] + cap[1] * cap[1])
                .min(side[0] * side[0] + side[1] * side[1])
                .sqrt();
            if inside { -d } else { d }
        }
        Shape::Ring { r, tube } => length2(length2(p[0], p[1]) - r, p[2]) - tube,
        Shape::Blade {
            half,
            length,
            thick,
            bend,
        } => {
            let s = (p[2] / length).clamp(0.0, 1.0);
            let wide = half * (1.0 - s * s);
            let across = p[1] - bend * s * s;
            let steep = 1.0 + (2.0 * bend.abs().max(half) / length);
            (p[0].abs() - wide)
                .max(across.abs() - thick)
                .max(-p[2])
                .max(p[2] - length)
                / steep
        }
        Shape::Crystal { .. } => Faces::of(shape).map_or(f32::MAX, |f| f.distance(p)),
        Shape::Web { a, b, thick, sag } => web(p, a, b, sag) - thick,
    }
}

/// How far from the skin between the origin, `a` and `b`, whose edge from `a` to `b` hangs in.
fn web(p: V3, a: V3, b: V3, sag: f32) -> f32 {
    let along = |p: V3, to: V3| (dot(p, to) / dot(to, to).max(1e-9)).clamp(0.0, 1.0);
    let edge = |p: V3, to: V3| len(sub(p, mul(to, along(p, to))));
    let across = sub(b, a);
    let facing = cross(a, b);
    let wide = len(facing);
    // Folded shut it is no more than its bones.
    if wide < 1e-5 {
        return edge(p, a).min(edge(p, b));
    }
    let facing = mul(facing, 1.0 / wide);
    // Out of the skin over each edge, along the skin.
    let over = |from: V3, way: V3| dot(cross(way, facing), sub(p, from));
    let inside = over([0.0; 3], a) < 0.0 && over(a, across) < 0.0 && over(b, mul(b, -1.0)) < 0.0;
    let flat = if inside {
        dot(p, facing).abs()
    } else {
        edge(p, a).min(edge(p, b)).min(edge(sub(p, a), across))
    };
    let long = len(across);
    if sag <= 0.0 || long < 1e-5 {
        return flat;
    }
    let s = along(sub(p, a), across);
    let hangs = sag * long * 4.0 * s * (1.0 - s);
    let beyond = over(a, across) / long + hangs;
    flat.max(beyond / (1.0 + 16.0 * sag * sag).sqrt())
}

/// A cone with a ball at each end.
fn limb(p: V3, to: V3, r1: f32, r2: f32) -> f32 {
    let l2 = dot(to, to);
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    if a2 <= 1e-9 {
        return (len(p) - r1).min(len(sub(p, to)) - r2);
    }
    let il2 = 1.0 / l2;
    let y = dot(p, to);
    let z = y - l2;
    let q: V3 = std::array::from_fn(|i| p[i] * l2 - to[i] * y);
    let x2 = dot(q, q);
    let (y2, z2) = (y * y * l2, z * z * l2);
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        (x2 + z2).sqrt() * il2 - r2
    } else if y.signum() * a2 * y2 < k {
        (x2 + y2).sqrt() * il2 - r1
    } else {
        ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
    }
}

/// The corners of the box around it, in its own space.
pub fn around(shape: &Shape) -> (V3, V3) {
    let even = |h: V3| (h.map(|v| -v), h);
    match *shape {
        Shape::Ball(r) => even([r; 3]),
        Shape::Egg(h) | Shape::Box(h, _) => even(h),
        Shape::Limb { to, from_r, to_r } => (
            to.map(|v| (-from_r).min(v - to_r)),
            to.map(|v| from_r.max(v + to_r)),
        ),
        Shape::Bough { .. } => {
            let far = |k: usize, way: f32| {
                let mut side = [0.0; 3];
                side[k] = way;
                way * shape.reach(side)
            };
            (
                std::array::from_fn(|k| far(k, -1.0)),
                std::array::from_fn(|k| far(k, 1.0)),
            )
        }
        Shape::Drum { r, half, .. } => even([r, r, half]),
        Shape::Cone { base, tip, height } => {
            let r = base.max(tip);
            ([-r, -r, 0.0], [r, r, height])
        }
        Shape::Ring { r, tube } => even([r + tube, r + tube, tube]),
        Shape::Blade {
            half,
            length,
            thick,
            bend,
        } => (
            [-half, bend.min(0.0) - thick, 0.0],
            [half, bend.max(0.0) + thick, length],
        ),
        Shape::Crystal {
            foot,
            wide,
            height,
            tip,
            ..
        } => {
            let r = foot.max(wide);
            (
                [tip[0].min(-r), tip[1].min(-r), 0.0],
                [tip[0].max(r), tip[1].max(r), height],
            )
        }
        Shape::Web { a, b, thick, .. } => (
            std::array::from_fn(|k| a[k].min(b[k]).min(0.0) - thick),
            std::array::from_fn(|k| a[k].max(b[k]).max(0.0) + thick),
        ),
    }
}

/// Half its thinnest measure: what decides whether it would slip between pixels.
pub fn thinnest(shape: &Shape) -> f32 {
    match *shape {
        Shape::Ball(r) => r,
        Shape::Egg(h) | Shape::Box(h, _) => h[0].min(h[1]).min(h[2]),
        Shape::Limb { from_r, to_r, .. } | Shape::Bough { from_r, to_r, .. } => from_r.min(to_r),
        Shape::Drum { r, half, .. } => r.min(half),
        Shape::Cone { base, tip, height } => base.max(tip).min(height * 0.5),
        Shape::Ring { tube, .. } => tube,
        Shape::Blade { half, thick, .. } => half.min(thick),
        Shape::Crystal {
            foot, wide, height, ..
        } => foot.max(wide).min(height * 0.5),
        Shape::Web { thick, .. } => thick,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRISM: Shape = Shape::Crystal {
        sides: 6.0,
        foot: 0.15,
        wide: 0.2,
        at: 0.7,
        height: 1.0,
        tip: [0.05, -0.03],
        cut: 0.0,
        uneven: 0.5,
    };

    #[test]
    fn a_crystal_fits_in_its_box_and_reaches_its_point() {
        let (lo, hi) = around(&PRISM);
        for i in 0..4000 {
            let v = |k: i32| ((i * k) % 211) as f32 / 211.0;
            let p = [v(37) * 0.8 - 0.4, v(53) * 0.8 - 0.4, v(71) * 1.4 - 0.2];
            if distance(&PRISM, p) < 0.0 {
                assert!((0..3).all(|k| p[k] > lo[k] && p[k] < hi[k]), "{p:?}");
            }
        }
        assert!(distance(&PRISM, [0.05, -0.03, 1.0]).abs() < 1e-5);
        assert!(distance(&PRISM, [0.05, -0.03, 1.1]) > 0.0);
        assert!(distance(&PRISM, [0.0, 0.0, 0.0]).abs() < 1e-5);
    }

    /// The skin of a wing reaches its bones, hangs in between their ends, and is nothing but bones when shut.
    #[test]
    fn a_web_spans_its_bones() {
        let (a, b) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.2]);
        let skin = |b: V3, p: V3| {
            let web = Shape::Web {
                a,
                b,
                thick: 0.01,
                sag: 0.2,
            };
            distance(&web, p)
        };
        for p in [[0.0; 3], a, b, [0.5, 0.0, 0.0], [0.2, 0.2, 0.04]] {
            assert!(skin(b, p) < 0.0, "{p:?}");
        }
        assert!(skin(b, [0.5, 0.5, 0.1]) > 0.1, "its edge hangs in");
        assert!(skin(b, [0.2, 0.2, 0.3]) > 0.2);
        assert!(skin(b, [-0.5, 0.0, 0.0]) > 0.4);
        assert!(skin(a, [0.5, 0.0, 0.0]) < 0.0 && skin(a, [0.5, 0.3, 0.0]) > 0.2);
        // Never more than the truth: no step of a ray goes through it.
        for i in 0..4000 {
            let v = |k: i32| ((i * k) % 211) as f32 / 211.0 * 2.0 - 0.5;
            let (p, q) = ([v(37), v(53), v(71)], [v(41), v(59), v(73)]);
            let apart = len(sub(p, q)) + 1e-4;
            assert!(
                (skin(b, p) - skin(b, q)).abs() <= apart * 1.05,
                "{p:?} {q:?}"
            );
        }
    }

    /// What is broken off is gone, and nothing else is.
    #[test]
    fn a_break_takes_only_the_point() {
        let Shape::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            tip,
            uneven,
            ..
        } = PRISM
        else {
            unreachable!()
        };
        let broken = Shape::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            tip,
            cut: 0.15,
            uneven,
        };
        let mut lost = 0;
        for i in 0..4000 {
            let v = |k: i32| ((i * k) % 211) as f32 / 211.0;
            let p = [v(37) * 0.5 - 0.25, v(53) * 0.5 - 0.25, v(71) * 1.1];
            // The slant goes through the middle of the point at 0.85 of the height, half way up it.
            let above = 0.7 * (p[1] + 0.015) + p[2] - 0.85 > 0.0;
            let was = distance(&PRISM, p) < 0.0;
            assert_eq!(distance(&broken, p) < 0.0, was && !above, "{p:?}");
            lost += usize::from(was && above);
        }
        assert!(lost > 0);
    }

    /// All over a face it looks one way, and the way out is that way.
    #[test]
    fn faces_are_flat() {
        let faces = Faces::of(&PRISM).expect("a crystal has faces");
        let mut seen: Vec<V3> = Vec::new();
        for i in 0..200 {
            let turn = i as f32 * 0.1;
            let from = [turn.cos(), turn.sin(), 0.3];
            let way = [-turn.cos(), -turn.sin(), 0.0];
            let (near, _) = faces.crossed(from, way, 0.0).expect("aimed at its axis");
            let p: V3 = std::array::from_fn(|k| from[k] + way[k] * near);
            assert!(faces.distance(p).abs() < 1e-4);
            let facing = faces.facing(p);
            assert!((len(facing) - 1.0).abs() < 1e-4 && dot(facing, way) < 0.0);
            if !seen.contains(&facing) {
                seen.push(facing);
            }
        }
        assert_eq!(seen.len(), 6);
    }

    /// Seen from the front, a line across it meets an edge once for each two faces it sees beside each other.
    #[test]
    fn an_edge_is_one_pixel_wide() {
        let faces = Faces::of(&PRISM).expect("a crystal has faces");
        let sight = [0.0, -1.0, 0.0];
        let (right, down) = ([0.01, 0.0, 0.0], [0.0, 0.0, -0.01]);
        let (mut edges, mut turns, mut last) = (0, 0, None);
        for x in -30..30 {
            let from = [x as f32 * 0.01 + 0.003, 1.0, 0.3];
            let Some((near, _)) = faces.crossed(from, sight, 0.0) else {
                continue;
            };
            let p = [from[0], 1.0 - near, 0.3];
            edges += usize::from(faces.edge(p, sight, right, down));
            turns += usize::from(last.is_some_and(|l| l != faces.facing(p)));
            last = Some(faces.facing(p));
        }
        assert!(turns >= 2 && edges == turns, "{edges} edges, {turns} turns");
    }
}
