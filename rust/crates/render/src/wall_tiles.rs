//! Cut the fixed wall tiles into triangles on the terrain's planar faces. Geometry is worked
//! out once per map chunk. The draw samples authored atlas pixels and interpolates vertex height.
use crate::compose::{auto, InstBuf, P};
use bake::Frame;
use shape::shape::{lows_of, Field, Low};

type Point = [f64; 2];
type Polygon = Vec<Point>;
const EPS: f64 = 1e-7;
const SQUARE: [Point; 4] = [[0., 0.], [16., 0.], [16., 16.], [0., 16.]];

#[derive(Clone, Copy)]
struct Plane {
    x: f64,
    y: f64,
    c: f64,
}
impl Plane {
    fn at(self, p: Point) -> f64 {
        self.x * p[0] + self.y * p[1] + self.c
    }
    fn minus(self, b: Self) -> Self {
        Self {
            x: self.x - b.x,
            y: self.y - b.y,
            c: self.c - b.c,
        }
    }
    fn reverse(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            c: -self.c,
        }
    }
    fn constant(c: f64) -> Self {
        Self { x: 0., y: 0., c }
    }
    fn equal(self, b: Self) -> bool {
        let d = self.minus(b);
        d.x.abs() + d.y.abs() + d.c.abs() < EPS
    }
}
fn clip(poly: &[Point], plane: Plane) -> Polygon {
    let mut out = Vec::new();
    if poly.is_empty() {
        return out;
    }
    let mut a = poly[poly.len() - 1];
    let mut va = plane.at(a);
    for &b in poly {
        let vb = plane.at(b);
        if (va < -EPS) != (vb < -EPS) {
            let t = va / (va - vb);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
        if vb >= -EPS {
            out.push(b);
        }
        a = b;
        va = vb;
    }
    out
}
#[derive(Clone)]
struct Source {
    low: Low,
    planes: Vec<(u8, Plane)>,
}
fn source(low: Low, fit: Point, top: f64) -> Option<Source> {
    let (rx, ry) = (low.rx * fit[0], low.ry * fit[1]);
    let mut planes = vec![(0, Plane::constant(low.lq))];
    for (axis, offset, run) in [(0, low.ox, rx), (1, low.oy, ry)] {
        if offset == 0. {
            continue;
        }
        if run < 0.25 {
            return None;
        }
        let sign = offset.signum();
        let k = -sign * low.d_l / run;
        let edge = if sign > 0. { offset } else { offset + P };
        let dir = if axis == 0 {
            if sign > 0. {
                4
            } else {
                3
            }
        } else if sign > 0. {
            1
        } else {
            2
        };
        planes.push((
            dir,
            Plane {
                x: if axis == 0 { k } else { 0. },
                y: if axis == 1 { k } else { 0. },
                c: low.lq - k * edge,
            },
        ));
    }
    if let (Some(cx), Some(cy)) = (low.cx, low.cy) {
        let sx = if cx <= 0. { 1. } else { -1. };
        let sy = if cy <= 0. { 1. } else { -1. };
        let k = low.d_l / (rx + ry).max(0.25);
        let dir = match (cx > low.ox, cy > low.oy) {
            (true, false) => 5,
            (true, true) => 6,
            (false, true) => 7,
            (false, false) => 8,
        };
        planes.push((
            dir,
            Plane {
                x: k * sx,
                y: k * sy,
                c: low.lq - k * (sx * cx + sy * cy + P),
            },
        ));
    }
    // A plane wholly at or above the top excludes this entire lower tile.
    if planes.iter().any(|(_, p)| SQUARE.iter().all(|&pt| p.at(pt) >= top - EPS)) {
        return None;
    }
    Some(Source { low, planes })
}

fn subtract_lower(mut poly: Polygon, s: &Source, p: Plane, owns_tie: bool) -> Vec<Polygon> {
    // Outside max(planes) < p lies in the union of their outer half-planes. Emit disjoint
    // polygons by removing each accepted half before considering the next.
    if s.planes.iter().any(|(_, v)| v.equal(p)) && owns_tie {
        return vec![poly];
    }
    let mut out = vec![];
    for (_, v) in &s.planes {
        let d = v.minus(p);
        if v.equal(p) {
            continue;
        }
        if poly.iter().all(|&pt| d.at(pt) >= -EPS) {
            out.push(poly);
            return out;
        }
        if poly.iter().all(|&pt| d.at(pt) <= EPS) {
            continue;
        }
        out.push(clip(&poly, d));
        poly = clip(&poly, d.reverse());
        if poly.len() < 3 {
            break;
        }
    }
    out
}

fn quarter(dir: u8) -> u8 {
    match dir {
        1 | 6 => 0,
        3 | 7 => 1,
        2 | 8 => 2,
        _ => 3,
    }
}
fn corner_direction(east: bool, south: bool) -> u8 {
    match (east, south) {
        (true, false) => 5,
        (true, true) => 6,
        (false, true) => 7,
        (false, false) => 8,
    }
}
fn pack_pair(p: Point) -> f64 {
    let q = |x: f64| (x.clamp(0., 1.) * 4095.).round() as u32;
    f64::from(q(p[0]) | (q(p[1]) << 12))
}
struct Draw<'a> {
    inst: &'a mut InstBuf,
    frames: &'a [Frame],
    x: i32,
    py: f64,
    top: f64,
    fit: Point,
    fog: [i32; 2],
}
impl Draw<'_> {
    fn polygon(&mut self, poly: &[Point], s: &Source, dir: u8, plane: Plane, shape: usize, axes: [Option<Plane>; 2], orient: u8) {
        if poly.len() < 3 {
            return;
        }
        let (low, rise) = (s.low.lq, s.low.d_l);
        let norm = |a: f64| ((a - low) / rise).clamp(0., 1.);
        let rot = quarter(orient);
        let frame = self.frames[shape];
        // A rise is the difference of two i16 layout lifts. Store the unsigned difference,
        // keeping the absolute crest in the instance so negative and tall maps work too.
        let meta = rise.round() as u32 | ((dir as u32) << 16) | ((rot as u32) << 20) | ((shape as u32) << 22);
        let uv = |p: Point, f: f64| -> Point {
            match shape {
                0 => [
                    match dir {
                        1 => p[0] / P,
                        2 => 1. - p[0] / P,
                        3 => p[1] / P,
                        _ => 1. - p[1] / P,
                    },
                    1. - f,
                ],
                1 => {
                    // Along the diagonal, the endpoints of its face travel sideways by rx as
                    // the face climbs. Project that interval onto the authored triangle.
                    let east = orient == 5 || orient == 6;
                    let shift = if east { 1. } else { -1. } * s.low.rx * self.fit[0] * f;
                    let t = ((p[0] - s.low.ox + shift) / P).clamp(0., 1.);
                    let t = if orient == 6 || orient == 7 { t } else { 1. - t };
                    [t, 0.0]
                }
                _ => {
                    let u = 1. - norm(axes[0].unwrap().at(p));
                    let v = 1. - norm(axes[1].unwrap().at(p));
                    if rot % 2 == 0 {
                        [u, v]
                    } else {
                        [v, u]
                    }
                }
            }
        };
        for j in 1..poly.len() - 1 {
            let tri = [poly[0], poly[j], poly[j + 1]];
            let a = tri[0];
            let b = tri[1];
            let c = tri[2];
            if ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() < 0.0001 {
                continue;
            }
            let pos = tri.map(|p| pack_pair([p[0] / P, p[1] / P]));
            let h = tri.map(|p| norm(plane.at(p)));
            let uv = [pack_pair(uv(a, h[0])), pack_pair(uv(b, h[1])), pack_pair(uv(c, h[2]))];
            let h = h.map(|v| (v * 255.).round() as u32);
            self.inst.push(
                self.x as f64 * P,
                self.py,
                pos[0],
                pos[1],
                frame.x,
                frame.y,
                pos[2],
                f64::from(h[0] | (h[1] << 8) | (h[2] << 16)),
                self.top / P,
                self.fog[0] as f64,
                self.fog[1] as f64,
                auto::WALLFACE as f64,
                uv[0],
                uv[1],
                uv[2],
                meta as f64,
            );
        }
    }
}

pub fn draw(inst: &mut InstBuf, frames: &[Frame], field: &Field, x: i32, y: i32, py: f64, fit: Point) {
    if frames.len() < 4 {
        return;
    }
    let top = field.lift((y * field.w + x) as usize);
    let mut src: Vec<_> = lows_of(field, x, y).into_iter().filter_map(|l| source(l, fit, top)).collect();
    // Prefer a straight front over a same-height extension of an adjacent corner. At an
    // explicitly cut wall the diagonal owns ties at its endpoints.
    src.sort_by(|a, b| {
        let rank = |s: &Source| (s.low.cx.is_none() as u8, (s.low.ox.abs() + s.low.oy.abs()) as i32);
        rank(a).cmp(&rank(b))
    });
    let mut out = Draw {
        inst,
        frames,
        x,
        py,
        top,
        fit,
        fog: [x, y],
    };
    for (i, s) in src.iter().enumerate() {
        // A face clears with the lower ground in front of this plane. A cut low is the
        // lower half of an elevated tile, so use the adjoining ground at the cut's level.
        let lx = x + (s.low.ox / P) as i32;
        let ly = y + (s.low.oy / P) as i32;
        out.fog = match (s.low.cx, s.low.cy) {
            (Some(cx), Some(cy)) => {
                let xx = lx + if cx > s.low.ox { 1 } else { -1 };
                let yy = ly + if cy > s.low.oy { 1 } else { -1 };
                if field.lift((ly * field.w + xx) as usize) == s.low.lq {
                    [xx, ly]
                } else {
                    [lx, yy]
                }
            }
            _ => [lx, ly],
        };
        for &(dir, p) in &s.planes {
            if dir == 0 {
                continue;
            }
            let mut poly = clip(&SQUARE, Plane::constant(top).minus(p));
            for &(d, other) in &s.planes {
                if d != dir {
                    poly = clip(&poly, p.minus(other));
                }
            }
            if poly.len() < 3 {
                continue;
            }
            let mut parts = vec![poly];
            for (j, other) in src.iter().enumerate() {
                if j == i {
                    continue;
                }
                parts = parts.into_iter().flat_map(|part| subtract_lower(part, other, p, i < j)).collect();
                if parts.is_empty() {
                    break;
                }
            }
            if dir >= 5 {
                for part in parts {
                    out.polygon(&part, s, dir, p, 1, [None, None], dir);
                }
                continue;
            }
            let h_plane = s.planes.iter().find(|(d, _)| *d == 3 || *d == 4);
            let v_plane = s.planes.iter().find(|(d, _)| *d == 1 || *d == 2);
            if let (Some(&(hd, hp)), Some(&(vd, vp))) = (h_plane, v_plane) {
                if s.low.cx.is_none() {
                    let orient = corner_direction(hd == 4, vd == 1);
                    for part in parts {
                        out.polygon(&part, s, dir, p, 2, [Some(hp), Some(vp)], orient);
                    }
                    continue;
                }
            }
            // Two exposed perpendicular fronts form the outside corner over their common
            // footprint. Beyond that intersection each arm continues with the straight tile.
            for other in &src {
                if other.low.cx.is_some() || other.low.lq != s.low.lq || other.planes.len() != 2 {
                    continue;
                }
                let (d, q) = other.planes[1];
                if (d >= 3) == (dir >= 3) {
                    continue;
                }
                let (hd, hp, vd, vp) = if dir >= 3 { (dir, p, d, q) } else { (d, q, dir, p) };
                let orient = corner_direction(hd == 4, vd == 1);
                let mut remain = vec![];
                for part in parts {
                    let edge = Plane::constant(top).minus(q);
                    out.polygon(&clip(&part, edge), s, dir, p, 3, [Some(hp), Some(vp)], orient);
                    let rest = clip(&part, edge.reverse());
                    if rest.len() >= 3 {
                        remain.push(rest);
                    }
                }
                parts = remain;
                if parts.is_empty() {
                    break;
                }
            }
            for part in parts {
                out.polygon(&part, s, dir, p, 0, [None, None], dir);
            }
        }
    }
}
