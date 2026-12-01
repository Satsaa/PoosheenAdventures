//! Cut the fixed wall tiles into triangles on the terrain's planar faces. Geometry is worked
//! out once per map chunk. The draw samples baked atlas pixels and interpolates vertex height.
use crate::compose::{auto, InstBuf, P};
use bake::Frame;
use shape::shape::{levels_in, lows_of, Field, Low};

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
    cut: Option<CutChart>,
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
    Some(Source { low, planes, cut: None })
}

#[derive(Clone, Copy)]
struct CutChart {
    material: u8,
    frame: usize,
    dir: u8,
    ends: u8,
    x: Plane,
    y: Plane,
    rx: f64,
    ry: f64,
    depth: f64,
    levels: i32,
}
#[derive(Clone, Copy)]
struct Stamp {
    chart: CutChart,
    u: Plane,
    v: Plane,
    body: bool,
}

impl Plane {
    fn affine(self, scale: f64, offset: f64) -> Self {
        Self { x: self.x * scale, y: self.y * scale, c: self.c * scale + offset }
    }
    fn plus(self, other: Self) -> Self {
        self.minus(other.reverse())
    }
}
fn cut_chart(field: &Field, ground: &[u8], x: i32, y: i32, q: Low, fit: Point) -> Option<CutChart> {
    let (cx, cy) = (q.cx?, q.cy?);
    let sx = if cx > q.ox { 1 } else { -1 };
    let sy = if cy > q.oy { 1 } else { -1 };
    let (ax, ay) = (x + (q.ox / P) as i32, y + (q.oy / P) as i32);
    let continues = |side| crate::wall_material::cut_continues(field, ax, ay, sx, sy, q.lq, side);
    let (rx, ry, levels) = (q.rx * fit[0], q.ry * fit[1], levels_in(q.d_l));
    let dir = corner_direction(sx > 0, sy > 0);
    let ends = u8::from(!continues(-1)) | (u8::from(!continues(1)) << 1);
    let tall = sy > 0 && ry > P * levels;
    let joined = levels > 1.;
    let frame = if ends > 0 {
        12 + usize::from(ends - 1) * 4 + usize::from(tall) + 2 * usize::from(joined)
    } else {
        1 + 4 * usize::from(tall) + 6 * usize::from(joined)
    };
    // One crest owns the diagonal and both straight sectors of this cut.
    let material = crate::wall_material::material(field, ground, x, y, q, dir, 0).expect("Cut wall has no source tile");
    Some(CutChart {
        material,
        frame,
        dir,
        ends,
        x: Plane { x: f64::from(sx), y: 0., c: if sx > 0 { -q.ox } else { q.ox + P } },
        y: Plane { x: 0., y: f64::from(sy), c: if sy > 0 { -q.oy } else { q.oy + P } },
        rx,
        ry,
        levels: levels as i32,
        depth: if tall { 32. } else { 16. },
    })
}
/// Split a convex polygon by an atlas footprint. The regular wall receives the outside pieces.
fn partition(mut poly: Polygon, limits: &[Plane]) -> (Polygon, Vec<Polygon>) {
    let mut outside = Vec::new();
    for &limit in limits {
        if poly.iter().all(|&pt| limit.at(pt) >= -EPS) {
            continue;
        }
        if poly.iter().all(|&pt| limit.at(pt) <= EPS) {
            outside.push(poly);
            return (vec![], outside);
        }
        outside.push(clip(&poly, limit.reverse()));
        poly = clip(&poly, limit);
    }
    (poly, outside)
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
    atlas: &'a [&'a [Frame]],
    ground: &'a [u8],
    field: &'a Field<'a>,
    y: i32,
    x: i32,
    py: f64,
    top: f64,
    fit: Point,
    fog: [i32; 2],
}
impl Draw<'_> {
    fn polygon(
        &mut self,
        poly: &[Point],
        s: &Source,
        dir: u8,
        plane: Plane,
        shape: usize,
        axes: [Option<Plane>; 2],
        orient: u8,
        stamp: Option<Stamp>,
    ) {
        if poly.len() < 3 {
            return;
        }
        let owner_at =
            |facing, offset| crate::wall_material::material(self.field, self.ground, self.x, self.y, s.low, facing, offset);
        // The entire stamp, including its cardinal wedge, falls from the cut's crest.
        let Some(owner) = stamp.map(|v| v.chart.material).or_else(|| owner_at(orient, 0)) else {
            return;
        };
        let frames = self.atlas[usize::from(owner)];
        if stamp.is_none() && frames.len() < 4 {
            return;
        }
        let (low, rise) = (s.low.lq, s.low.d_l);
        let norm = |a: f64| ((a - low) / rise).clamp(0., 1.);
        let rot = quarter(stamp.map_or(orient, |v| v.chart.dir));
        let tall_south = stamp
            .map_or(shape == 0 && dir == 1 && s.low.ry * self.fit[1] > P * levels_in(rise) && frames.len() > 4, |v| {
                v.chart.depth == 32.
            });
        let base_variant = shape + if tall_south { 4 } else { 0 };
        let joined = stamp.map_or(levels_in(rise) > 1. && frames.len() > 6 + base_variant, |v| v.chart.levels > 1);
        let ends = stamp.map_or(0, |v| v.chart.ends);
        let variant = stamp.map_or(base_variant + if joined { 6 } else { 0 }, |v| v.chart.frame);
        if let Some(stamp) = stamp {
            let expected_height = (P + stamp.chart.depth) * if joined { 2. } else { 1. };
            assert!(
                frames.get(variant).is_some_and(|f| f.w == 32. && f.h == expected_height),
                "Cut terrain requires wall:{owner} frame {variant} to be 32×{expected_height}"
            );
        }
        let frame = frames[variant];
        let neighbor = |offset| {
            let g = owner_at(dir, offset)?;
            (g != owner).then(|| self.atlas[g as usize].get(variant)).flatten()
        };
        let left = neighbor(-1);
        let right = neighbor(1);
        let coords = |f: Option<&Frame>| f.map_or([0, 0], |f| [f.x as u32, f.y as u32]);
        let [lx, ly] = coords(left);
        let [rx, ry] = coords(right);
        let blend = (lx >> 10)
            | ((ly >> 10) << 3)
            | ((rx >> 10) << 6)
            | ((ry >> 10) << 9)
            | ((left.is_some() as u32) << 12)
            | ((right.is_some() as u32) << 13);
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
                    let chart = stamp.unwrap();
                    [chart.u.at(p) / 32., chart.v.at(p) / (16. + chart.chart.depth)]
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
            let h = h.map(|v| (v * if stamp.is_some() { 4095. } else { 255. }).round() as u32);
            let high = if stamp.is_some() { h.map(|v| v >> 4) } else { h };
            let heights = f64::from(high[0] | (high[1] << 8) | (high[2] << 16));
            // The low nibbles of heights 0/1 fit below the crest's 1/16-tile unit.
            // Height 2 uses two free high bits in each packed visibility coordinate.
            let (detail, extra_x, extra_y) = if stamp.is_some() {
                ((h[0] & 15) | ((h[1] & 15) << 4), (h[2] & 3) << 22, ((h[2] >> 2) & 3) << 22)
            } else {
                (0, 0, 0)
            };
            self.inst.push(
                self.x as f64 * P,
                self.py,
                pos[0],
                pos[1],
                frame.x + f64::from((lx & 1023) * 8192),
                frame.y + f64::from((ly & 1023) * 8192),
                if stamp.is_some_and(|s| s.body) { -1. - pos[2] } else { pos[2] },
                if joined { -1.0 - heights } else { heights },
                self.top / P + f64::from(detail) / 4096.,
                f64::from(self.fog[0]) + f64::from((rx & 1023) * 4096 + extra_x),
                f64::from(self.fog[1]) + f64::from((ry & 1023) * 4096 + extra_y),
                f64::from(auto::WALLFACE + blend * 2 + (u32::from(ends) << 15)),
                uv[0],
                uv[1],
                uv[2],
                if tall_south { -f64::from(meta) } else { f64::from(meta) },
            );
        }
    }
    /// Use one fixed screen-space stamp per storey. The fitted and bank runs map onto the
    /// standard footprint; ordinary room and outdoor runs use one atlas pixel per map pixel.
    fn stamp_parts(&mut self, parts: Vec<Polygon>, s: &Source, dir: u8, plane: Plane, cut: CutChart, wing: u8) -> Vec<Polygon> {
        let fraction = plane.affine(1. / s.low.d_l, -s.low.lq / s.low.d_l);
        // The point's location at the physical toe after following the slope to its base.
        let (toe_x, toe_y) = (cut.x.plus(fraction.affine(cut.rx, 0.)), cut.y.plus(fraction.affine(cut.ry, 0.)));
        let (count, levels) = (cut.levels, f64::from(cut.levels));
        let joined = count > 1;
        let mut rest = Vec::new();
        for original in parts {
            let (min, max) = original
                .iter()
                .map(|&pt| fraction.at(pt) * levels)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lower, upper), z| (lower.min(z), upper.max(z)));
            let offset = if joined { 0.5 } else { 0. };
            let first = ((min + offset).floor() as i32).max(0);
            let last = ((max + offset).floor() as i32).min(if joined { count } else { count - 1 });
            for index in first..=last {
                let storey = f64::from(index);
                let lower = (storey - offset).max(0.);
                let upper = if joined { (storey + 0.5).min(levels) } else { storey + 1. };
                let toe_level = if joined { lower.min(levels - 1.) } else { lower };
                let body = joined && index > 0 && index < count;
                let band = clip(&clip(&original, fraction.affine(levels, -lower)), fraction.affine(-levels, upper));
                if band.len() < 3 {
                    continue;
                }
                // Shift to the toe of this storey. For native runs the height terms
                // cancel, leaving only a reflection and integer translation.
                let u = toe_x.plus(fraction.affine(-P * levels, P * (1. + toe_level)));
                let v = toe_y.plus(fraction.affine(-cut.depth * levels, cut.depth * (1. + toe_level)));
                let (inside, outside) = match wing {
                    1 => partition(band, &[toe_x.reverse(), u]),
                    2 => partition(band, &[toe_y.reverse(), v]),
                    _ => (band, Vec::new()),
                };
                rest.extend(outside);
                self.polygon(&inside, s, dir, plane, 1, [None, None], dir, Some(Stamp { chart: cut, u, v, body }));
            }
        }
        rest
    }
}

pub fn draw(
    inst: &mut InstBuf,
    atlas: &[&[Frame]],
    ground: &[u8],
    field: &Field,
    x: i32,
    y: i32,
    py: f64,
    fit: Point,
    contacts: &mut crate::wall_contacts::WallContacts,
) {
    let top = field.lift((y * field.w + x) as usize);
    let mut src: Vec<_> = lows_of(field, x, y).into_iter().filter_map(|l| source(l, fit, top)).collect();
    // Prefer a straight front over a same-height extension of an adjacent corner. At an
    // explicitly cut wall the diagonal owns ties at its endpoints.
    src.sort_by(|a, b| {
        let rank = |s: &Source| (s.low.cx.is_none() as u8, (s.low.ox.abs() + s.low.oy.abs()) as i32);
        rank(a).cmp(&rank(b))
    });
    for s in &mut src {
        s.cut = cut_chart(field, ground, x, y, s.low, fit);
    }
    let cuts: Vec<_> = src.iter().filter(|s| s.cut.is_some()).collect();
    let mut out = Draw { inst, atlas, ground, field, y, x, py, top, fit, fog: [x, y] };
    for (i, s) in src.iter().enumerate() {
        // A face clears with the lower ground in front of this plane. A cut low is the
        // lower half of an elevated tile, so use the adjoining ground at the cut's level.
        out.fog = s.low.owner(field, x, y);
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
                    let area: f64 = part.iter().zip(part.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
                    if area.abs() < 0.0001 {
                        continue;
                    }
                    contacts.diagonal.insert((y * field.w + x) as usize);
                    for (&a, &b) in part.iter().zip(part.iter().cycle().skip(1)) {
                        for (level, upper) in [(s.low.lq, false), (top, true)] {
                            if (p.at(a) - level).abs() < EPS && (p.at(b) - level).abs() < EPS {
                                contacts.edge(x, y, dir, a, b, level, upper);
                            }
                        }
                    }
                    out.stamp_parts(vec![part], s, dir, p, s.cut.unwrap(), 0);
                }
                continue;
            }
            // The straight sector of an endpoint can belong to a different low in the
            // height model. Clip only matching cardinal toe/crown planes to the join tile.
            for joint in &cuts {
                let c = joint.cut.unwrap();
                if c.ends == 0 || joint.low.lq != s.low.lq || joint.low.d_l != s.low.d_l {
                    continue;
                }
                let horizontal_face = if matches!(c.dir, 6 | 7) { 1 } else { 2 };
                let vertical_face = if matches!(c.dir, 5 | 6) { 4 } else { 3 };
                let wing = if dir == horizontal_face {
                    1
                } else if dir == vertical_face {
                    2
                } else {
                    0
                };
                if wing & c.ends == 0 {
                    continue;
                }
                let (axis, run) = if wing == 1 { (c.y, c.ry) } else { (c.x, c.rx) };
                if run < 0.25 || !p.equal(axis.affine(-s.low.d_l / run, s.low.lq + P * s.low.d_l / run)) {
                    continue;
                }
                parts = out.stamp_parts(parts, s, dir, p, c, wing);
            }
            // The remainder of a cut arm continues as a straight wall beyond the fixed
            // stamp. A perpendicular low beyond the turn cannot start a second square corner.
            if !parts.is_empty() && crate::wall_material::on_cut_arm(field, x, y, s.low, dir) {
                for part in &parts {
                    out.polygon(part, s, dir, p, 0, [None, None], dir, None);
                }
                continue;
            }
            let h_plane = s.planes.iter().find(|(d, _)| *d == 3 || *d == 4);
            let v_plane = s.planes.iter().find(|(d, _)| *d == 1 || *d == 2);
            if let (Some(&(hd, hp)), Some(&(vd, vp))) = (h_plane, v_plane) {
                if s.low.cx.is_none() {
                    let orient = corner_direction(hd == 4, vd == 1);
                    for part in parts {
                        out.polygon(&part, s, dir, p, 2, [Some(hp), Some(vp)], orient, None);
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
                    out.polygon(&clip(&part, edge), s, dir, p, 3, [Some(hp), Some(vp)], orient, None);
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
                out.polygon(&part, s, dir, p, 0, [None, None], dir, None);
            }
        }
    }
}
