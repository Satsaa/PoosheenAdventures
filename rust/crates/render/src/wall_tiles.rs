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
    cell: Option<[usize; 2]>,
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
    stair_frame: Option<Frame>,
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
    fn native_grid(&self, ground: u8) -> bool {
        self.atlas[usize::from(ground)].len() >= bake::wall_tiles::WALL_FRAME_COUNT && bake::wall_tiles::uses_grid_tiles(ground)
    }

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
        let grid = self.native_grid(owner);
        let center = poly
            .iter()
            .fold([0., 0.], |s, p| [s[0] + p[0], s[1] + p[1]])
            .map(|v| v / poly.len() as f64);
        // Where one face extends past the other storey's miter, it is a
        // cardinal arm. Repeating square corners there would add false cross-grain.
        let levels = levels_in(s.low.d_l);
        let same_storey = |p: Plane| ((p.at(center) - s.low.lq) * levels / s.low.d_l).floor();
        let arm = grid && shape >= 2 && levels > 1. && same_storey(axes[0].unwrap()) != same_storey(axes[1].unwrap());
        let (shape, orient) = if arm { (0, dir) } else { (shape, orient) };
        let grid_corner = grid && shape >= 2;
        let frames = self.atlas[usize::from(owner)];
        if stamp.is_none() && frames.len() < 4 {
            return;
        }
        let (low, rise) = (s.low.lq, s.low.d_l);
        let norm = |a: f64| ((a - low) / rise).clamp(0., 1.);
        let rot = quarter(stamp.map_or(orient, |v| v.chart.dir));
        let tall_south = stamp.map_or(
            shape == 0 && dir == 1 && s.low.ry * self.fit[1] > P * levels_in(rise) && frames.len() > 4,
            |v| v.chart.depth == 32.,
        );
        // At an outside turn each plane can come from a different low tile. A side-only
        // low carries a north run even when the adjoining front faces south.
        let corner_run = |axis: usize| {
            let plane = axes[axis].unwrap();
            rise / (plane.x.abs() + plane.y.abs())
        };
        let tall_corner = grid_corner && matches!(orient, 6 | 7) && corner_run(1) > P * levels + EPS;
        let base_variant = shape + if tall_south { 4 } else { 0 };
        let joined = stamp.map_or(levels_in(rise) > 1. && frames.len() > 6 + base_variant, |v| v.chart.levels > 1);
        let ends = stamp.map_or(0, |v| v.chart.ends);
        let variant = if tall_corner {
            24 + shape - 2 + 2 * usize::from(rot % 2)
        } else {
            stamp.map_or(base_variant + if joined { 6 } else { 0 }, |v| v.chart.frame)
        };
        if let Some(stamp) = stamp {
            let expected_height = (P + stamp.chart.depth) * if joined { 2. } else { 1. };
            assert!(
                frames.get(variant).is_some_and(|f| f.w == 32. && f.h == expected_height),
                "Cut terrain requires wall:{owner} frame {variant} to be 32×{expected_height}"
            );
        }
        let cell = stamp.and_then(|stamp| stamp.cell);
        let cell_origin = |frame: &Frame| {
            let [x, y] = cell.unwrap_or([0, 0]);
            [(frame.x + x as f64 * P * frame.s) as u32, (frame.y + y as f64 * P * frame.s) as u32]
        };
        let [fx, fy] = cell_origin(&frames[variant]);
        let neighbor = |offset| {
            let g = owner_at(dir, offset)?;
            (g != owner).then(|| self.atlas[g as usize].get(variant)).flatten()
        };
        let stair = self.stair_frame.filter(|_| owner == content::T::STAIRS);
        let left = if stair.is_none() { neighbor(-1) } else { None };
        let right = if stair.is_none() { neighbor(1) } else { None };
        let coords = |f: Option<&Frame>| f.map_or([0, 0], cell_origin);
        // Stair treads stop at their tile. Its unused left-neighbour address
        // selects the baked biome texture, retaining the wall mesh and normals.
        let [lx, ly] = stair.map_or_else(|| coords(left), |f| [f.x as u32, f.y as u32]);
        let [rx, ry] = coords(right);
        let blend = (lx >> 10)
            | ((ly >> 10) << 3)
            | ((rx >> 10) << 6)
            | ((ry >> 10) << 9)
            | ((left.is_some() as u32) << 12)
            | ((right.is_some() as u32) << 13)
            | (u32::from(stair.is_some()) << 6);
        // A rise is the difference of two i16 layout lifts. Store the unsigned difference,
        // keeping the absolute crest in the instance so negative and tall maps work too.
        let meta = rise.round() as u32 | ((dir as u32) << 16) | ((rot as u32) << 20) | ((shape as u32) << 22);
        // A map cell already clips these planar corners to one 16×16 grid square.
        // Measure the UV against its physical toe in pixels, including short banks.
        let corner_uv = |p: Point| {
            let at = |axis: usize, run: f64, depth| 1. - (axes[axis].unwrap().at(p) - low) / rise * run / depth;
            let u = at(0, corner_run(0), P);
            let v = at(1, corner_run(1), if tall_corner { 2. * P } else { P });
            if rot % 2 == 0 {
                [u, v]
            } else {
                [v, u]
            }
        };
        let corner_origin = if grid_corner { corner_uv(center).map(f64::floor) } else { [0.; 2] };
        let uv = |p: Point, f: f64| -> Point {
            match shape {
                0 => [
                    match dir {
                        1 => p[0] / P,
                        2 => 1. - p[0] / P,
                        3 => p[1] / P,
                        _ => 1. - p[1] / P,
                    },
                    if grid {
                        let run = if dir <= 2 { s.low.ry * self.fit[1] } else { s.low.rx * self.fit[0] };
                        let panel = if tall_south { 32. } else { 16. };
                        1. - f * (run / (levels_in(rise) * panel)).min(1.)
                    } else {
                        1. - f
                    },
                ],
                1 => {
                    let chart = stamp.unwrap();
                    [chart.u.at(p) / 32., chart.v.at(p) / (16. + chart.chart.depth)]
                }
                _ if grid_corner => {
                    let pos = corner_uv(p);
                    [pos[0] - corner_origin[0], pos[1] - corner_origin[1]]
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
                if cell.is_some() { -1. - pos[0] } else { pos[0] },
                pos[1],
                f64::from(fx) + f64::from((lx & 1023) * 8192),
                f64::from(fy) + f64::from((ly & 1023) * 8192),
                if (grid && shape != 1) || stamp.is_some_and(|s| s.body) {
                    -1. - pos[2]
                } else {
                    pos[2]
                },
                if joined { -1.0 - heights } else { heights },
                self.top / P + f64::from(detail) / 4096.,
                f64::from(self.fog[0]) + f64::from((rx & 1023) * 4096 + extra_x),
                f64::from(self.fog[1]) + f64::from((ry & 1023) * 4096 + extra_y),
                f64::from(auto::WALLFACE + blend * 2 + (u32::from(ends) << 15)),
                uv[0],
                uv[1],
                uv[2],
                if tall_south || tall_corner { -f64::from(meta) } else { f64::from(meta) },
            );
        }
    }
    /// Place the authored grid cells at their native map size. A half-storey can
    /// start halfway across a map tile, so split it at each crossed atlas cell edge.
    fn stamp(&mut self, poly: &[Point], source: &Source, dir: u8, plane: Plane, stamp: Stamp) {
        if poly.len() < 3 {
            return;
        }
        if !self.native_grid(stamp.chart.material) {
            self.polygon(poly, source, dir, plane, 1, [None, None], dir, Some(stamp));
            return;
        }
        let rows = 1 + (stamp.chart.depth / P) as usize;
        let cells = |axis: Plane, n: usize| {
            let (lo, hi) = poly
                .iter()
                .map(|&p| axis.at(p) / P)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            ((lo + EPS).floor().max(0.) as usize)..((hi - EPS).ceil().max(0.) as usize).min(n)
        };
        for cy in cells(stamp.v, rows) {
            for cx in cells(stamp.u, 2) {
                let left = stamp.u.affine(1., -(cx as f64) * P);
                let top = stamp.v.affine(1., -(cy as f64) * P);
                let mut piece = poly.to_vec();
                for edge in [left, left.affine(-1., P), top, top.affine(-1., P)] {
                    if piece.iter().any(|&p| edge.at(p) < -EPS) {
                        piece = clip(&piece, edge);
                    }
                }
                let cell = Some([cx, cy + usize::from(stamp.body) * rows]);
                self.polygon(&piece, source, dir, plane, 1, [None, None], dir, Some(Stamp { cell, ..stamp }));
            }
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
                let (u, v) = if self.native_grid(cut.material) {
                    // Cropping at the physical crown leaves narrow banks at native scale too.
                    (
                        cut.x.affine(1., P + toe_level * cut.rx / levels),
                        cut.y.affine(1., cut.depth + toe_level * cut.ry / levels),
                    )
                } else {
                    (
                        toe_x.plus(fraction.affine(-P * levels, P * (1. + toe_level))),
                        toe_y.plus(fraction.affine(-cut.depth * levels, cut.depth * (1. + toe_level))),
                    )
                };
                let (inside, outside) = match wing {
                    1 => partition(band, &[toe_x.reverse(), u]),
                    2 => partition(band, &[toe_y.reverse(), v]),
                    _ => (band, Vec::new()),
                };
                rest.extend(outside);
                self.stamp(
                    &inside,
                    s,
                    dir,
                    plane,
                    Stamp {
                        chart: cut,
                        u,
                        v,
                        body,
                        cell: None,
                    },
                );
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
    stair_frame: Option<Frame>,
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
    let mut out = Draw { stair_frame, inst, atlas, ground, field, y, x, py, top, fit, fog: [x, y] };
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
                                contacts.edge(x, y, dir, a, b, level, upper, bake::wall_tiles::has_cliff_strata(s.cut.unwrap().material));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain_art::{ArtMask, Drawn};
    use pcore::types::{DimKind, Dimension};
    use shape::shape::{cuts_of, frozen_field, thin_at, wall_cut_at};

    #[test]
    fn masonry_turns_sample_one_design_pixel_per_map_pixel_on_every_storey() {
        use shape::shape::{game_walls, KIND};
        let n = 20;
        let ground = vec![content::T::WALL; n * n];
        let kinds = vec![KIND::GROUND; n * n];
        // A square tower and the same footprint sunk into a courtyard exercise
        // convex and concave turns on both south facings and different rises.
        for (inset, rise) in [(false, 6), (true, 6), (false, 13), (true, 19)] {
            let lift = (0..n * n)
                .map(|i| {
                    let inside = (4..16).contains(&(i % n)) && (4..16).contains(&(i / n));
                    if inside != inset {
                        rise
                    } else {
                        0
                    }
                })
                .collect::<Vec<i16>>();
            let field = Field::of_arrays(n as i32, n as i32, &lift, &kinds, game_walls(DimKind::Overworld, 0.));
            let frames: Vec<_> = (0..bake::wall_tiles::WALL_FRAME_COUNT)
                .map(|i| Frame { x: i as f64, y: 0., w: 16., h: 16., ox: 0., oy: 0., s: 1., ty: 0. })
                .collect();
            let atlas = vec![frames.as_slice(); 256];
            let mut inst = InstBuf::new();
            let mut contacts = crate::wall_contacts::WallContacts::new(n as i32, n as i32, None, None, None);
            for i in 0..n * n {
                if lift[i] > 0 {
                    let (x, y) = ((i % n) as i32, (i / n) as i32);
                    draw(&mut inst, &atlas, &ground, &field, x, y, f64::from(y) * P, [1.; 2], &mut contacts, None);
                }
            }
            let unpack = |v: f32| {
                let n = v as u32;
                [f64::from(n & 4095) / 4095., f64::from(n >> 12) / 4095.]
            };
            let mut facing = [[false; 2]; 2];
            for tri in inst.f[..inst.n * crate::compose::FLOATS].chunks_exact(crate::compose::FLOATS) {
                let meta = tri[15].abs() as u32;
                if meta >> 22 < 2 {
                    continue;
                }
                let rot = (meta >> 20) & 3;
                let dir = (meta >> 16) & 15;
                if rot >= 2 {
                    continue;
                }
                assert!(tri[15] < 0. && tri[6] < 0., "native south corner with two rows");
                assert_eq!(tri[4] as u32 & 8191, 24 + (meta >> 22) - 2 + 2 * rot);
                facing[rot as usize][usize::from(dir == 1)] = true;
                let pos = [unpack(tri[2]), unpack(tri[3]), unpack(-1. - tri[6])];
                let uv = [unpack(tri[12]), unpack(tri[13]), unpack(tri[14])];
                for j in [1, 2] {
                    let d = [pos[j][0] - pos[0][0], pos[j][1] - pos[0][1]];
                    let expected = if rot == 0 { [d[0], d[1] / 2.] } else { [d[1] / 2., -d[0]] };
                    for k in 0..2 {
                        assert!((uv[j][k] - uv[0][k] - expected[k]).abs() < 0.001, "rise {rise}, inset {inset}, dir {dir}");
                    }
                }
            }
            assert_eq!(facing, [[true; 2]; 2], "rise {rise}, inset {inset}");
        }
    }

    /// The overworld of the default world: native terrain, its cliffs baked into its tiles.
    fn native_overworld() -> Dimension {
        let world = gen::index::generate_world("poosheen", None).unwrap();
        world.dims.into_iter().find(|d| d.kind == DimKind::Overworld).unwrap()
    }

    /// The wall facings (normals, uphill) of each tile's native cliff sectors, with their crest level.
    fn native_faces(d: &Dimension) -> Vec<Vec<(i32, i32, i32)>> {
        let layer = pterrain::art::Layer::decode(d.terrain_tiles.as_ref().expect("the overworld has native terrain")).unwrap();
        assert_eq!((layer.w(), layer.h()), (d.w, d.h));
        (0..d.w * d.h)
            .map(|i| {
                let mut f: Vec<_> = layer.recipe(layer.tile_id(i)).tile.sectors.iter().filter(|s| s.wall).map(|s| (s.nx, s.ny, s.level)).collect();
                f.dedup();
                f
            })
            .collect()
    }

    /// The native landform's southern cliffs turn their corners at 45 degrees: at a plateau's south-west
    /// corner its west side (facing east, uphill) runs into a diagonal (facing north-east) and that into
    /// the south face (facing north), and mirrored at the south-east corner. Every diagonal run of a
    /// southern cliff links both its terminal tiles to the straight faces on either side of it, at its
    /// own level, so no face ends in the open. The art draws them: the composer adds no wall face there.
    #[test]
    fn generated_southern_cliffs_link_both_terminal_tiles_to_the_native_diagonal() {
        let d = native_overworld();
        assert!(d.cut.is_none(), "native terrain cuts its own corners");
        let (w, h) = (d.w, d.h);
        let faces = native_faces(&d);
        let has = |i: usize, f: (i32, i32), level: i32| faces[i].iter().any(|&(nx, ny, l)| (nx, ny) == f && l == level);
        let around = |i: usize| {
            let (x, y) = (i % w, i / w);
            [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten()
        };
        let mask = ArtMask::of(&d);
        let mut diagonal = vec![false; w * h];
        let mut linked = [0usize; 2];
        let mut runs = 0;
        for sx in [1, -1] {
            let facing = usize::from(sx < 0);
            let mut seen = vec![false; w * h];
            for s in 0..w * h {
                let Some(&(_, _, level)) = faces[s].iter().find(|&&(nx, ny, _)| (nx, ny) == (sx, -1)) else { continue };
                if seen[s] {
                    continue;
                }
                // one diagonal run: the tiles of this facing and level that touch
                let (mut run, mut k) = (vec![s], 0);
                seen[s] = true;
                while k < run.len() {
                    for j in around(run[k]) {
                        if !seen[j] && has(j, (sx, -1), level) {
                            seen[j] = true;
                            run.push(j);
                        }
                    }
                    k += 1;
                }
                runs += 1;
                for &i in &run {
                    // (a staircase cut through the face is built: the composer draws it, faces and all)
                    diagonal[i] = !content::is_stairs(d.ground[i]);
                }
                // its two terminal tiles: the first and the last along the cliff line, across its facing
                let along = |i: usize| (i % w) as i64 + i64::from(sx) * (i / w) as i64;
                let ends = [run.iter().map(|&i| along(i)).min().unwrap(), run.iter().map(|&i| along(i)).max().unwrap()];
                for end in ends {
                    // (another face of the same cliff in the terminal tile itself or beside it, or the map's edge)
                    let joined = run.iter().filter(|&&i| along(i) == end).any(|&i| {
                        let (x, y) = (i % w, i / w);
                        x == 0 || y == 0 || x + 1 == w || y + 1 == h
                            || std::iter::once(i).chain(around(i)).any(|j| faces[j].iter().any(|&(nx, ny, l)| l == level && (nx, ny) != (sx, -1)))
                    });
                    assert!(joined, "the southern diagonal facing ({sx}, -1) at level {level} from {},{} ({} tiles) ends in the open", s % w, s / w, run.len());
                }
                let side = run.iter().any(|&i| around(i).any(|j| has(j, (sx, 0), level)));
                let south = run.iter().any(|&i| around(i).any(|j| has(j, (0, -1), level)));
                if side && south {
                    linked[facing] += 1;
                }
                for &i in run.iter().filter(|&&i| diagonal[i]) {
                    assert_ne!(mask.at(i), Drawn::All, "the art draws the native diagonal at {},{}", i % w, i / w);
                }
            }
        }
        assert!(linked.iter().all(|&n| n > 0), "expected both mirrored side-to-south joins on native cliffs: {linked:?} of {runs} runs");
        // the composer leaves the art's cliffs to it: no wall face instance on a native diagonal (stairs aside)
        let ve = crate::terrain::compute_ve(&d);
        let lay = crate::compose::layout(&d, &ve.ve, ve.void_elev);
        let sheet = bake::bake_atlas(1.0);
        let st = crate::compose::build_static(&d, &lay, &sheet, 1.0, None, None);
        let f = &st.inst.f;
        for k in 0..st.inst.n {
            let v = |q: usize| f64::from(f[k * crate::compose::FLOATS + q]);
            let flags = v(11) - f64::from(auto::WALLFACE);
            let (x, y) = ((v(0) / P + 0.5).floor(), ((v(1) - lay.top) / P + 0.5).floor());
            if (0.0..f64::from(4 << 15)).contains(&flags) && x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64 {
                assert!(!diagonal[y as usize * w + x as usize], "a composed wall face over the native diagonal at {x},{y}");
            }
        }
    }

    /// The composer's own southern cut, on the same generated topology composed without its baked art
    /// (as a map without baked tiles is drawn): a two-tile-deep south face that turns 45 degrees links
    /// both its terminal tiles to the diagonal, a side join at one end and a south join at the other,
    /// for both mirrored corners.
    #[test]
    fn composed_southern_cliffs_link_both_terminal_tiles_to_the_diagonal() {
        let mut d = native_overworld();
        d.terrain_tiles = None;
        let solid = d.solid.clone();
        d.solid.fill(1);
        let mut cut = canon::U8a::new(d.w * d.h);
        for i in 0..d.w * d.h {
            cut[i] = u8::from(wall_cut_at(&d, i) && !thin_at(&d, i, 1.0));
        }
        d.solid = solid;
        d.cut = Some(cut);
        let field = frozen_field(&d);
        let cut = |x: i32, y: i32, sx: i32, level: f64| {
            lows_of(&field, x, y)
                .into_iter()
                .filter(|q| q.ox == 0. && q.oy == 0. && q.cy == Some(P) && q.cx == Some(if sx > 0 { P } else { 0. }) && q.lq == level)
                .find_map(|q| cut_chart(&field, &d.ground, x, y, q, [1., 1.]))
        };
        let mut verified = [false; 2];
        for i in 0..d.ground.len() {
            if verified == [true; 2] {
                return;
            }
            if d.cut.as_ref().unwrap()[i] == 0 {
                continue;
            }
            let (x, y) = ((i % d.w) as i32, (i / d.w) as i32);
            for (sx, sy, low, _) in cuts_of(&field, x, y) {
                let facing = usize::from(sx > 0);
                if sy != 1 || verified[facing] {
                    continue;
                }
                let Some(start) = cut(x, y, sx, low) else {
                    continue;
                };
                if start.ends != 1 || start.levels != 1 || start.ry != 2. * P {
                    continue;
                }
                // Follow this same face from its horizontal join, through a
                // full diagonal panel, to its vertical join one row deeper.
                let mut through = false;
                for n in 1..=field.w.min(y) {
                    let xx = x + n * sx;
                    if xx < 0 || xx >= field.w {
                        break;
                    }
                    let Some(c) = cut(xx, y - n, sx, low) else {
                        break;
                    };
                    if c.levels != 1 || c.ry != 2. * P {
                        break;
                    }
                    assert_eq!((c.rx, c.depth), (P, 2. * P));
                    assert_eq!(c.dir, if sx == 1 { 6 } else { 7 });
                    if c.ends == 0 {
                        assert_eq!(c.frame, 5);
                        through = true;
                    } else {
                        if through && c.ends == 2 {
                            assert_eq!((start.frame, c.frame), (13, 17));
                            verified[facing] = true;
                        }
                        break;
                    }
                }
            }
        }
        assert_eq!(verified, [true; 2], "expected both mirrored side-to-south joins");
    }
}
