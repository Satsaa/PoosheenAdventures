//! Per-pose pixel coverage, computed before regular visibility and lighting.
//! Every mask is local to one solid's bounds. A concave assembly never
//! becomes a single convex silhouette.
use super::{Frame, Hull, Sight, follow, spans, start};
use crate::Raster;
use crate::pose::Camera;
use crate::solid::{Placed, Solid};
use crate::vec::{add, cross, dot, each, mul, unit};
use content::model::{Shape, V3};

type Point = [f64; 2];
const HALF: f64 = 0.5000001;
const EPS: f64 = 1e-5;

pub(crate) struct Mask {
    frame: Frame,
    selected: Vec<bool>,
    offsets: Vec<[f32; 2]>,
}

impl Mask {
    pub fn keep(&self, x: i32, y: i32) -> bool {
        self.frame.index(x, y).is_some_and(|k| self.selected[k])
    }

    pub fn offset(&self, x: i32, y: i32) -> [f32; 2] {
        self.frame
            .index(x, y)
            .and_then(|k| self.offsets.get(k))
            .copied()
            .unwrap_or_default()
    }
}

fn turn(a: Point, b: Point, p: Point) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let mut out: Vec<Point> = Vec::new();
    for _ in 0..2 {
        let start = out.len();
        for &p in &points {
            while out.len() >= start + 2 {
                let a = out[out.len() - 2];
                if turn(a, out[out.len() - 1], p) > EPS * (p[0] - a[0]).hypot(p[1] - a[1]) {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        points.reverse();
    }
    out
}

// The rays of a faceted solid use these very same half spaces. Intersect
// triples, discarding corners outside any of the other planes. This also
// handles coincident top and bottom planes, cuts and uneven crystals.
fn corners(planes: &[(V3, f32)], mut put: impl FnMut(V3)) {
    for (i, &(a, x)) in planes.iter().enumerate() {
        for (j, &(b, y)) in planes[..i].iter().enumerate() {
            let ab = cross(a, b);
            for &(c, z) in &planes[..j] {
                let d = dot(ab, c);
                if d.abs() < 1e-7 {
                    continue;
                }
                let p = mul(
                    add(add(mul(cross(b, c), x), mul(cross(c, a), y)), mul(ab, z)),
                    1. / d,
                );
                if planes.iter().all(|&(axis, at)| dot(axis, p) <= at + 1e-6) {
                    put(p)
                }
            }
        }
    }
}

fn project(p: &Placed, camera: Camera, frame: Frame) -> Vec<Point> {
    let mut points = Vec::new();
    let mut put = |pt| {
        let [x, y] = camera.flat(p.world(pt)).map(|d| f64::from(d * camera.px));
        points.push([x - f64::from(frame.x0), y - f64::from(frame.y0)]);
    };
    // Trace an ellipse by its supporting directions. A cylinder is the
    // convex hull of two discs, a tapered capsule of two spheres.
    let mut ellipse = |centre: V3, radii: V3| {
        let [u, v, w] = std::array::from_fn(|i| {
            let mut axis = [0.; 3];
            axis[i] = radii[i];
            camera.flat(p.way_to_world(axis))
        });
        let radius = [u, v, w]
            .iter()
            .map(|q| q[0].hypot(q[1]))
            .fold(0., f32::max)
            * camera.px;
        let steps = ((radius.sqrt() * 24.).ceil() as usize)
            .clamp(32, 256)
            .next_multiple_of(4);
        for k in 0..steps {
            let (s, c) = libm::sincosf(std::f32::consts::TAU * k as f32 / steps as f32);
            let dir = [u, v, w].map(|[x, y]| x * c + y * s);
            put(add(centre, each(radii, unit(dir))));
        }
    };
    match p.shape {
        Shape::Box(h, 0.) => {
            for i in 0..8 {
                put(std::array::from_fn(|a| {
                    if i & (1 << a) != 0 { h[a] } else { -h[a] }
                }));
            }
        }
        Shape::Crystal { .. } => {
            if let Some(f) = &p.faces {
                corners(f.all(), put)
            }
        }
        Shape::Ball(r) => ellipse([0.; 3], [r; 3]),
        Shape::Egg(h) => ellipse([0.; 3], h),
        Shape::Limb { to, from_r, to_r } => {
            ellipse([0.; 3], [from_r; 3]);
            ellipse(to, [to_r; 3]);
        }
        Shape::Cone { base, tip, height } => {
            ellipse([0.; 3], [base, base, 0.]);
            ellipse([0., 0., height], [tip, tip, 0.]);
        }
        Shape::Drum { r, half, .. } => {
            ellipse([0., 0., -half], [r, r, 0.]);
            if half > 0. {
                ellipse([0., 0., half], [r, r, 0.]);
            }
        }
        _ => {}
    }
    hull(points)
}

// Clip once per scanline and then per cell, reusing scratch buffers.
fn clip(poly: &[Point], out: &mut Vec<Point>, axis: usize, at: f64, sign: f64) {
    out.clear();
    let Some(mut a) = poly.last().copied() else {
        return;
    };
    for &b in poly {
        let (u, v) = ((a[axis] - at) * sign, (b[axis] - at) * sign);
        if (u >= 0.) != (v >= 0.) {
            let t = u / (u - v);
            out.push(std::array::from_fn(|i| a[i] + t * (b[i] - a[i])));
        }
        if v >= 0. {
            out.push(b)
        }
        a = b;
    }
}

fn integrate(poly: &[Point], frame: Frame, offsets: &mut [[f32; 2]]) -> Vec<f64> {
    let mut f = vec![0.; frame.wide() * frame.high()];
    let (mut row, mut tmp, mut cell) = (vec![], vec![], vec![]);
    for j in 0..frame.high() {
        let y = j as f64;
        clip(poly, &mut tmp, 1, y, 1.);
        clip(&tmp, &mut row, 1, y + 1., -1.);
        if row.len() < 3 {
            continue;
        }
        let left = row
            .iter()
            .map(|p| p[0])
            .fold(f64::INFINITY, f64::min)
            .floor() as usize;
        let right = row
            .iter()
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as usize;
        for i in left..right.min(frame.wide()) {
            let x = i as f64;
            clip(&row, &mut tmp, 0, x, 1.);
            clip(&tmp, &mut cell, 0, x + 1., -1.);
            if cell.len() < 3 {
                continue;
            }
            let a = cell[0];
            let (mut weight, mut cx, mut cy) = (0., 0., 0.);
            for pair in cell[1..].windows(2) {
                let (b, c) = (pair[0], pair[1]);
                let w = turn(a, b, c);
                weight += w;
                cx += w * (a[0] + b[0] + c[0]);
                cy += w * (a[1] + b[1] + c[1]);
            }
            let k = j * frame.wide() + i;
            f[k] = weight.abs() * 0.5;
            if f[k] > 1e-10 && f[k] <= 0.5001 && !offsets.is_empty() {
                offsets[k] = [
                    (cx / (3. * weight) - x - 0.5) as f32,
                    (cy / (3. * weight) - y - 0.5) as f32,
                ];
            }
        }
    }
    f
}

// A soft union, carved surface or textured relief can have several runs
// in a cell. Measure the actual surface with a stratified grid of rays.
// Keep the original centre for shading unless it lands in a hole.
fn irregular(solid: &Solid, camera: Camera, frame: Frame, offsets: &mut [[f32; 2]]) -> Vec<f64> {
    let way = camera.away();
    let bounds: Vec<_> = solid
        .pieces
        .iter()
        .map(|m| Hull::new(m, solid.softest, way, camera, false))
        .collect();
    // A long bent limb or a group of leaves occupies only a fraction of
    // its bounding box. Cull members per cell before taking extra rays.
    let mut candidates = vec![0u64; frame.wide() * frame.high()];
    for (i, (m, hull)) in solid.pieces.iter().zip(&bounds).enumerate() {
        let r = hull.seen(m, camera, frame);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                candidates[frame.index(x, y).unwrap()] |= 1 << i;
            }
        }
    }
    let mut f = vec![0.; frame.wide() * frame.high()];
    for (k, v) in f.iter_mut().enumerate() {
        if candidates[k] == 0 {
            continue;
        }
        let x = frame.x0 + (k % frame.wide()) as i32;
        let y = frame.y0 + (k / frame.wide()) as i32;
        let centre = start(x, y, camera);
        let hit = |dx: f32, dy: f32| {
            let ray = add(centre, [dx / camera.px, 0., dy * camera.rise() / camera.px]);
            let mut left = candidates[k];
            let mut sight = Sight::NOTHING;
            while left != 0 {
                let i = left.trailing_zeros() as usize;
                left &= left - 1;
                let local = solid.pieces[i].placed.inside(ray);
                if let Some((near, far)) = bounds[i].crossed(local) {
                    sight.meets(i, near, far);
                }
            }
            sight.among != 0 && follow(solid, &sight, ray, way, camera.px).is_finite()
        };
        // Refine only mixed cells. A hole at the centre still forces a
        // full sample even if all four quadrants agree.
        let centre_hit = hit(0., 0.);
        if [-0.25, 0.25].into_iter().all(|dx| {
            [-0.25, 0.25]
                .into_iter()
                .all(|dy| hit(dx, dy) == centre_hit)
        }) {
            *v = if centre_hit { 1. } else { 0. };
            continue;
        }
        let mut best = 1.;
        for dx in [-0.375, -0.125, 0.125, 0.375] {
            for dy in [-0.375, -0.125, 0.125, 0.375] {
                if hit(dx, dy) {
                    *v += 1. / 16.;
                    let d = dx * dx + dy * dy;
                    if d < best {
                        best = d;
                        offsets[k] = [dx, dy];
                    }
                }
            }
        }
        if *v <= HALF || centre_hit {
            offsets[k] = [0.; 2]
        }
    }
    f
}

struct Face {
    poly: Vec<Point>,
    fraction: Vec<f64>,
}

// A shared edge has positive length and opposite winding. Point contacts
// and intersecting projections retain independent depth tests.
fn adjacent(a: &[Point], b: &[Point]) -> bool {
    a.iter().enumerate().any(|(i, &p)| {
        let q = a[(i + 1) % a.len()];
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len = dx.hypot(dy);
        let along = |v: Point| ((v[0] - p[0]) * dx + (v[1] - p[1]) * dy) / len;
        len > EPS
            && b.iter().enumerate().any(|(j, &u)| {
                let v = b[(j + 1) % b.len()];
                turn(p, q, u).abs() <= EPS * len
                    && turn(p, q, v).abs() <= EPS * len
                    && len.min(along(u)) - 0f64.max(along(v)) > EPS
            })
    })
}

fn seams(faces: &[(usize, Face)], masks: &mut [Mask], balance: bool) {
    // At a junction, a pixel can contain three or more faces. Resolve
    // all neighbours in that pixel together, once per connected group.
    let mut contacts = std::collections::BTreeMap::new();
    for (i, (s, a)) in faces.iter().enumerate() {
        let f = masks[*s].frame;
        for (j, (t, b)) in faces[..i].iter().enumerate() {
            let g = masks[*t].frame;
            let (left, right) = (f.x0.max(g.x0), f.x1.min(g.x1));
            let (top, bottom) = (f.y0.max(g.y0), f.y1.min(g.y1));
            if left >= right || top >= bottom || !adjacent(&a.poly, &b.poly) {
                continue;
            }
            for y in top..bottom {
                for x in left..right {
                    let amount = a.fraction[f.index(x, y).unwrap()];
                    let other = b.fraction[g.index(x, y).unwrap()];
                    if (1e-6..1.).contains(&amount) && (1e-6..1.).contains(&other) {
                        contacts.entry((x, y)).or_insert_with(Vec::new).push((i, j));
                    }
                }
            }
        }
    }
    for ((x, y), mut links) in contacts {
        while let Some((i, j)) = links.pop() {
            let mut group = vec![i, j];
            let mut at = 0;
            while at < group.len() {
                let node = group[at];
                links.retain(|&(u, v)| {
                    if u != node && v != node {
                        return true;
                    }
                    let other = if u == node { v } else { u };
                    if !group.contains(&other) {
                        group.push(other)
                    }
                    false
                });
                at += 1;
            }
            let point = [f64::from(x) + 0.50002, f64::from(y) + 0.50001];
            let mut total = 0.;
            let mut largest = 0.;
            let mut owner = None;
            for i in group {
                let (s, face) = &faces[i];
                let mask = &mut masks[*s];
                let k = mask.frame.index(x, y).unwrap();
                let f = face.fraction[k];
                total += f;
                mask.selected[k] = !balance && f > HALF;
                if f > largest + 1e-7
                    || (f - largest).abs() <= 1e-7
                        && face.poly.iter().enumerate().all(|(j, &p)| {
                            turn(p, face.poly[(j + 1) % face.poly.len()], point) >= 0.
                        })
                {
                    largest = f;
                    owner = Some((*s, k));
                }
            }
            if balance
                && total > HALF
                && let Some((s, k)) = owner
            {
                masks[s].selected[k] = true;
            }
        }
    }
}

pub(crate) fn masks(solids: &[Solid], camera: Camera, options: Raster) -> Vec<Mask> {
    let mut faces = Vec::new();
    let mut masks = Vec::with_capacity(solids.len());
    for (s, solid) in solids.iter().enumerate() {
        let frame = Frame::of(solid.reach(camera).unwrap_or([0.; 4]), camera.px);
        let (w, h) = (frame.wide(), frame.high());
        let mut poly = match solid.pieces.as_slice() {
            [m] if Hull::exact(m) => project(&m.placed, camera, frame),
            _ => Vec::new(),
        };
        let mut offsets = if options.balance || poly.is_empty() {
            vec![[0.; 2]; w * h]
        } else {
            vec![]
        };
        let fraction = if poly.is_empty() {
            irregular(solid, camera, frame, &mut offsets)
        } else {
            integrate(&poly, frame, &mut offsets)
        };
        let selected = spans::select(&poly, w, h, &fraction, options);
        masks.push(Mask {
            frame,
            selected,
            offsets,
        });
        if (options.trim || options.balance)
            && poly.len() >= 3
            && matches!(
                solid.pieces[0].placed.shape,
                Shape::Crystal { .. } | Shape::Box(..)
            )
        {
            for [x, y] in &mut poly {
                *x += f64::from(frame.x0);
                *y += f64::from(frame.y0);
            }
            faces.push((s, Face { poly, fraction }));
        }
    }
    seams(&faces, &mut masks, options.balance);
    masks
}
