//! How far things go on behind what is seen of them, for their shadows.
//!
//! This is worked out from the shapes alone, where the line of sight leaves each, without feeling along the inside:
//! grain, dents and soft joints matter to what is seen, but not to how thick a shadow is.

use crate::grain::stands_out;
use crate::pose::Camera;
use crate::shape::{Faces, around};
use crate::solid::Solid;
use crate::trace::{Frame, Layer, start, through};
use crate::vec::{add, dot, each, len, mul, sub};
use content::bend::Bend;
use content::model::{Shape, V3};

/// Stretches of the line of sight looked at for one pixel. Hardly any pixel has a quarter of it behind it.
const MOST: usize = 64;
/// Pixels along the side of a cell.
const CELL: i32 = 8;

/// A stretch of a bent limb: from where, how far it goes and how thick it is at its ends.
type Rod = (V3, V3, [f32; 2]);

/// All that may lie behind a pixel, made ready for many.
pub struct Behind {
    /// For each solid its members: the direction of sight in the member's own space, and what it is larger by there.
    ways: Vec<Vec<(V3, f32)>>,
    /// The straight stretches of those that bend, in the same order. None for the others.
    bent: Vec<Vec<Vec<Rod>>>,
    /// The solids that may be met in each cell of the picture, in their order: great creatures have hundreds.
    cells: Vec<Vec<usize>>,
    /// Of the picture.
    frame: Frame,
    camera: Camera,
}

impl Behind {
    pub fn new(solids: &[Solid], layers: &[Layer], frame: Frame, camera: Camera) -> Self {
        let away = camera.away();
        let ways = |s: &Solid| {
            let one = |m: &crate::solid::Member| {
                let more = (m.placed.grown + stands_out(m.grain) * 0.5) / m.placed.scale;
                (m.placed.way_in(away), more)
            };
            s.pieces.iter().map(one).collect()
        };
        let bent = |s: &Solid| {
            let one = |m: &crate::solid::Member| {
                (m.placed.bend.as_deref()).map_or_else(Vec::new, |b| rods(b).collect())
            };
            s.pieces.iter().map(one).collect()
        };
        let mut out = Self {
            ways: solids.iter().map(ways).collect(),
            bent: solids.iter().map(bent).collect(),
            cells: Vec::new(),
            frame,
            camera,
        };
        let (wide, high) = out.size();
        out.cells.resize(wide * high, Vec::new());
        for (i, f) in layers.iter().map(|l| l.frame).enumerate() {
            if f.x0 >= f.x1 || f.y0 >= f.y1 {
                continue;
            }
            let ((x0, y0), (x1, y1)) = (out.cell(f.x0, f.y0), out.cell(f.x1 - 1, f.y1 - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    out.cells[y * wide + x].push(i);
                }
            }
        }
        out
    }

    /// Cells across and down.
    fn size(&self) -> (usize, usize) {
        let cells = |n: usize| n / CELL as usize + 1;
        (cells(self.frame.wide()), cells(self.frame.high()))
    }

    /// The cell a pixel is in. What is outside the picture belongs to those at its edge.
    fn cell(&self, x: i32, y: i32) -> (usize, usize) {
        let (wide, high) = self.size();
        let one = |v: i32, most: usize| ((v / CELL).max(0) as usize).min(most - 1);
        (one(x - self.frame.x0, wide), one(y - self.frame.y0, high))
    }

    /// From where the line of sight through a pixel first meets something, `first`, to where it comes out into the air,
    /// through all that touch on the way. In tiles along that line.
    pub fn through_all(
        &self,
        solids: &[Solid],
        layers: &[Layer],
        (x, y): (i32, i32),
        first: f32,
    ) -> f32 {
        let from = start(x, y, self.camera);
        let mut met = [(0.0f32, 0.0f32); MOST];
        let mut n = 0;
        let (column, row) = self.cell(x, y);
        for &s in &self.cells[row * self.size().0 + column] {
            let (solid, ways) = (&solids[s], &self.ways[s]);
            let mut among = layers[s].among(x, y, first);
            while among != 0 && n < MOST {
                let i = among.trailing_zeros() as usize;
                among &= among - 1;
                let placed = &solid.pieces[i].placed;
                let (way, more) = ways[i];
                let from = placed.inside(from);
                let within = match &placed.faces {
                    Some(f) => f.crossed(from, way, more),
                    None if placed.bend.is_some() => {
                        along(self.bent[s][i].iter().copied(), from, way, more)
                    }
                    None => crossed(&placed.shape, from, way, more),
                };
                if let Some((near, far)) = within
                    && far > first
                {
                    // Where a soft joint fills the gap there is no air.
                    met[n] = (near - solid.softest * 0.25, far);
                    n += 1;
                }
            }
        }
        let gap = 0.5 / self.camera.px;
        let mut t = first;
        loop {
            let next = met[..n].iter().filter(|m| m.0 <= t + gap);
            let far = next.map(|m| m.1).fold(t, f32::max);
            if far <= t {
                return t - first;
            }
            t = far;
        }
    }
}

/// Between which distances a line is inside a shape. None of the shapes that matter here has a hollow, so it is one
/// stretch; rings and bent blades are taken as the slabs they fit in.
pub(super) fn crossed(shape: &Shape, from: V3, way: V3, more: f32) -> Option<(f32, f32)> {
    let egg = |half: V3| {
        let scale = half.map(|h| 1.0 / (h + more));
        through(each(from, scale), each(way, scale), 1.0)
    };
    const UP: V3 = [0.0, 0.0, 1.0];
    match *shape {
        Shape::Ball(r) => egg([r; 3]),
        Shape::Egg(half) => egg(half),
        Shape::Drum { r, half, .. } => frustum(from, way, UP, (-half, r + more), (half, r + more)),
        Shape::Cone { base, tip, height } => {
            frustum(from, way, UP, (0.0, base + more), (height, tip + more))
        }
        Shape::Limb { to, from_r, to_r } => limb(from, way, to, [from_r + more, to_r + more]),
        Shape::Bough { .. } => {
            let bend = Bend::of(shape)?;
            along(rods(&bend), from, way, more)
        }
        Shape::Crystal { .. } => Faces::of(shape)?.crossed(from, way, more),
        Shape::Box(..) | Shape::Ring { .. } | Shape::Blade { .. } | Shape::Web { .. } => {
            let (lo, hi) = around(shape);
            let mut out = (f32::MIN, f32::MAX);
            for i in 0..3 {
                out = shared(out, slab(from[i], way[i], lo[i] - more, hi[i] + more)?)?;
            }
            Some(out)
        }
    }
}

/// The stretches a bent limb is taken for.
fn rods(bend: &Bend) -> impl Iterator<Item = Rod> {
    let mut last = 0.0;
    bend.stretches(0.01).skip(1).map(move |t| {
        let start = bend.at(last);
        let ends = [last, t].map(|t| bend.radius(t));
        last = t;
        (start, sub(bend.at(t), start), ends)
    })
}

/// Between which distances a line is inside any of them.
fn along(rods: impl Iterator<Item = Rod>, from: V3, way: V3, more: f32) -> Option<(f32, f32)> {
    let each = rods
        .filter_map(|(start, to, ends)| limb(sub(from, start), way, to, ends.map(|r| r + more)));
    each.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The same for a straight limb, with its radius at each end.
fn limb(from: V3, way: V3, to: V3, [start, end]: [f32; 2]) -> Option<(f32, f32)> {
    let long = len(to);
    let ends = [through(from, way, start), through(sub(from, to), way, end)];
    // The side is tangent to the two spheres. Joining their equators
    // pinches a tapered limb and drops pixels near its narrower end.
    let middle = (long > (start - end).abs().max(1e-6)).then(|| {
        let sin = (start - end) / long;
        let cos = (1. - sin * sin).sqrt();
        frustum(
            from,
            way,
            mul(to, 1. / long),
            (start * sin, start * cos),
            (long + end * sin, end * cos),
        )
    });
    let all = ends.into_iter().chain(middle).flatten();
    all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The same for the simple shapes of [`crate::cast`], in their own space.
pub fn simple(kind: i16, from: V3, way: V3, (p, q, long): (f32, f32, f32)) -> Option<(f32, f32)> {
    use crate::cast::{BOX, EGG, LIMB};
    const UP: V3 = [0.0, 0.0, 1.0];
    match kind {
        EGG => through(from, way, 1.0),
        BOX => {
            let all = (0..3).map(|i| slab(from[i], way[i], -1.0, 1.0));
            all.reduce(|a, b| shared(a?, b?))?
        }
        LIMB => {
            let ends = [
                through(add(from, mul(UP, long)), way, p),
                through(sub(from, mul(UP, long)), way, q),
            ];
            let middle = (long > 1e-3).then(|| frustum(from, way, UP, (-long, p), (long, q)));
            let all = ends.into_iter().chain(middle).flatten();
            all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        }
        _ => frustum(from, way, UP, (-1.0, p), (1.0, q)),
    }
}

fn shared(a: (f32, f32), b: (f32, f32)) -> Option<(f32, f32)> {
    let (near, far) = (a.0.max(b.0), a.1.min(b.1));
    (near <= far).then_some((near, far))
}

fn slab(from: f32, way: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    if way.abs() < 1e-7 {
        return (from >= lo && from <= hi).then_some((f32::MIN, f32::MAX));
    }
    let (a, b) = ((lo - from) / way, (hi - from) / way);
    Some((a.min(b), a.max(b)))
}

/// A round body along an axis that goes evenly from one width to another. Each end is how far along, and its radius.
fn frustum(from: V3, way: V3, axis: V3, a: (f32, f32), b: (f32, f32)) -> Option<(f32, f32)> {
    let (at, goes) = (dot(from, axis), dot(way, axis));
    let within = slab(at, goes, a.0, b.0)?;
    let widens = (b.1 - a.1) / (b.0 - a.0).max(1e-6);
    // Off the axis, and the radius there, both along the line.
    let (off, aside) = (add(from, mul(axis, -at)), add(way, mul(axis, -goes)));
    let (r, grows) = (a.1 + widens * (at - a.0), widens * goes);
    let k = dot(aside, aside) - grows * grows;
    let half = dot(off, aside) - r * grows;
    let c = dot(off, off) - r * r;
    if k.abs() < 1e-9 {
        // As steep as the cone itself, or right along the axis.
        let edge = -c / (2.0 * half);
        return match half {
            h if h > 1e-9 => shared(within, (f32::MIN, edge)),
            h if h < -1e-9 => shared(within, (edge, f32::MAX)),
            _ => (c <= 0.0).then_some(within),
        };
    }
    let under = half * half - k * c;
    if under < 0.0 {
        return (k < 0.0).then_some(within);
    }
    let root = under.sqrt();
    let (p, q) = ((-half - root) / k, (-half + root) / k);
    if k > 0.0 {
        return shared(within, (p, q));
    }
    // Steeper than the cone: inside before the one and after the other, one of which is its mirror image past the tip.
    shared(within, (f32::MIN, q)).or_else(|| shared(within, (p, f32::MAX)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::distance;

    /// Wherever a line is said to go in or out, it is at the surface, and halfway it is inside.
    #[test]
    fn lines_go_in_and_out_at_the_surface() {
        let shapes = [
            Shape::Ball(0.4),
            Shape::Egg([0.5, 0.3, 0.2]),
            Shape::Cone {
                base: 0.4,
                tip: 0.05,
                height: 0.9,
            },
            Shape::Cone {
                base: 0.1,
                tip: 0.5,
                height: 0.3,
            },
            Shape::Drum {
                r: 0.3,
                half: 0.4,
                round: 0.0,
            },
            Shape::Box([0.3, 0.2, 0.4], 0.0),
            Shape::Crystal {
                sides: 6.0,
                foot: 0.3,
                wide: 0.4,
                at: 0.6,
                height: 0.8,
                tip: [0.1, -0.05],
                cut: 0.1,
                uneven: 0.7,
            },
            Shape::Limb {
                to: [0.3, -0.2, 0.6],
                from_r: 0.2,
                to_r: 0.08,
            },
            Shape::Bough {
                to: [0.3, -0.2, 0.6],
                bow: [0.02, 0.03, 0.0],
                sway: [0.0, 0.01, 0.01],
                from_r: 0.2,
                to_r: 0.16,
            },
        ];
        let mut met = 0;
        for shape in &shapes {
            for i in 0..400 {
                let v = |k: i32| ((i * k) % 101) as f32 / 101.0 - 0.5;
                let from = [v(37), v(53), v(71)];
                let way = crate::vec::unit([v(29), v(43) + 0.01, v(61)]);
                let Some((near, far)) = crossed(shape, from, way, 0.0) else {
                    continue;
                };
                met += 1;
                let at = |t: f32| distance(shape, add(from, mul(way, t)));
                // A limb is a little fuller than the cone between the middles of its ends.
                for t in [near, far] {
                    assert!(at(t).abs() < 0.02, "{shape:?} {from:?} {way:?}: {}", at(t));
                }
                assert!(at((near + far) * 0.5) < 0.01, "{shape:?} {from:?} {way:?}");
            }
        }
        assert!(met > 1000, "only {met} lines meet anything");
    }
}
