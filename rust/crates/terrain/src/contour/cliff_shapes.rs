//! Port of `demo/src/terrain-playground/cliff-shapes.js`.
use pcore::rng::Rng;

use super::js::{max, max_of, min, min_of, sign};
use super::shelves::{contains, shelf_routes};
use super::{Layer, Work, P};

/// Intersect the inward-shifted lines on either side of each corner. Adjacent
/// normals differ by 45 degrees, so the determinant is ±1 and every new crest
/// lands exactly on a tile corner. A south-facing storey consumes two rows.
pub(crate) fn shift_inward(
    points: &[P],
    storeys: f64,
    setback: f64,
    dx: f64,
    dy: f64,
    edge_offsets: Option<&[f64]>,
) -> Vec<P> {
    let n = points.len();
    let normals: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let [x, y] = points[i];
            let [ex, ey] = points[(i + 1) % n];
            let nx = -sign(ey - y);
            let ny = sign(ex - x);
            let offset = edge_offsets.and_then(|o| o.get(i).copied()).unwrap_or(0.0);
            [nx, ny, storeys * (if ny < 0.0 { 2.0 } else { 1.0 }) + offset + setback * max(0.0, nx * dx + ny * dy)]
        })
        .collect();
    (0..n)
        .map(|i| {
            let [x, y] = points[i];
            let [a, b, p] = normals[(i + n - 1) % n];
            let [c, d, q] = normals[i];
            let det = a * d - b * c;
            [x + (p * d - b * q) / det, y + (a * q - p * c) / det]
        })
        .collect()
}

/// `shiftInward(points, storeys)`.
pub(crate) fn shift(points: &[P], storeys: f64) -> Vec<P> {
    shift_inward(points, storeys, 0.0, 0.0, 0.0, None)
}

/// All wall edges are cardinal or diagonal. Those four axes suffice to test
/// whether a segment crosses the padded footprint of a proposed landform.
pub(crate) fn crosses_box(path: &[P], x: f64, y: f64, w: f64, h: f64, skip: Option<usize>) -> bool {
    let n = path.len();
    (0..n).any(|i| {
        if skip == Some(i) {
            return false;
        }
        let [ax, ay] = path[i];
        let [bx, by] = path[(i + 1) % n];
        if max(ax, bx) < x || min(ax, bx) > x + w || max(ay, by) < y || min(ay, by) > y + h {
            return false;
        }
        if ax == bx || ay == by {
            return true;
        }
        let slope = sign((by - ay) * (bx - ax));
        let intercept = ay - slope * ax;
        let a = intercept + slope * x;
        let b = intercept + slope * (x + w);
        max(a, b) >= y && min(a, b) <= y + h
    })
}

/// The settings of `terraceContours`.
pub(crate) struct Terrace {
    pub width: f64,
    pub height: f64,
    pub corner: f64,
    pub gap: f64,
    pub landing: f64,
    pub storeys: i32,
    pub x: f64,
    pub y: f64,
    pub rotate: bool,
    pub mirror: bool,
    pub floor: i32,
    pub basin: bool,
}

/// The intermediate floor wraps a corner between two wider chambers. Beyond
/// both chambers the walls meet, so there is no return path around the back.
pub(crate) fn terrace_contours(t: &Terrace) -> Vec<Layer> {
    let (w, h, k, gap, landing) = (t.width, t.height, t.corner, t.gap, t.landing);
    let base = [[2.0, 0.0], [w - 3.0, 0.0], [w, 3.0], [w, h - 2.0], [w - 2.0, h], [k, h], [0.0, h - k], [0.0, 2.0]];
    let diagonal = gap + 2.0; // at least two full, side-connected tiles on the diagonal
    let west_end = h - k - 2.0;
    let west_start = west_end - 3.0;
    let left = gap + 5.0;
    let inner = [
        [left + 2.0, 0.0],
        [w - 3.0, 0.0],
        [w, 3.0],
        [w, h - 2.0],
        [w - 2.0, h],
        [w - 4.0, h],
        [w - 4.0 - landing, h - landing],
        [w - 7.0 - landing, h - landing],
        [w - 7.0 - 2.0 * landing + gap, h - gap],
        [k + diagonal - gap, h - gap],
        [gap, h - k + gap - diagonal],
        [gap, west_start],
        [left, west_start - 5.0],
        [left, 2.0],
    ];
    let place = |points: &[P]| -> Vec<P> {
        let mut path: Vec<P> = points
            .iter()
            .map(|&[u, v]| {
                let u = if t.mirror { w - u } else { u };
                if t.rotate {
                    [t.x + h - v, t.y + u]
                } else {
                    [t.x + u, t.y + v]
                }
            })
            .collect();
        if t.mirror != t.basin {
            path.reverse();
        }
        path
    };
    let basin = t.basin;
    let mut contours = Vec::new();
    let mut edge = place(&base);
    for i in (1..=t.storeys).rev() {
        let outer = shift(&edge, if basin { 1.0 } else { -1.0 });
        let level = if basin { t.floor - i + 1 } else { t.floor + i };
        let (toe, crest) = if basin { (edge, outer.clone()) } else { (outer.clone(), edge) };
        contours.push(Layer::new(level, basin, toe, crest));
        edge = outer;
    }
    let last = place(&inner);
    let inside = shift(&last, if basin { -1.0 } else { 1.0 });
    let level = if basin { t.floor - t.storeys } else { t.floor + t.storeys + 1 };
    let (toe, crest) = if basin { (inside, last) } else { (last, inside) };
    contours.push(Layer::new(level, basin, toe, crest));
    contours
}

fn retains_edges(original: &[P], moved: &[P]) -> bool {
    let n = original.len();
    (0..n).all(|i| {
        let j = (i + 1) % n;
        let [x, y] = original[i];
        let [a, b] = original[j];
        let (Some(&[u, v]), Some(&[p, q])) = (moved.get(i), moved.get(j)) else {
            return false; // `undefined` coordinates compare as NaN
        };
        (a - x) * (p - u) + (b - y) * (q - v) > 0.0
    })
}

pub(crate) fn valid_wall(layer: &Layer) -> bool {
    [&layer.toe, &layer.crest].iter().all(|path| {
        let n = path.len();
        (0..n).all(|i| {
            let [x, y] = path[i];
            let [a, b] = path[(i + n - 1) % n];
            let [p, q] = path[(i + 1) % n];
            let (dx, dy) = (p - x, q - y);
            x.fract() == 0.0
                && y.fract() == 0.0
                && (dx == 0.0 || dy == 0.0 || dx.abs() == dy.abs())
                && (x - a) * dx + (y - b) * dy > 0.0
                && (x - a) * dy != (y - b) * dx
        })
    }) && retains_edges(&layer.toe, &layer.crest)
}

/// Work along exposed cardinal runs. Bracket every modification with untouched
/// rock so that adjacent turns, stacked faces and existing passages keep their joins.
pub(crate) fn shape_cliff_runs(scene: &mut Work, rng: &mut Rng) {
    let (w, h) = (scene.w as f64, scene.h as f64);
    for li in 0..scene.contours.len() {
        let id = scene.contours[li].id;
        let original = scene.contours[li].toe.clone();
        let n = original.len();
        let mut insertions: Vec<Option<Vec<P>>> = vec![None; n];
        let mut any = false;
        for i in 0..n {
            let [x, y] = original[i];
            let [a, b] = original[(i + 1) % n];
            if x != a && y != b {
                continue;
            }
            let (tx, ty) = (sign(a - x), sign(b - y));
            let (nx, ny) = (-ty, tx);
            let along_x = tx != 0.0;
            let (start, end, limit) = if along_x { (x, a, w) } else { (y, b, h) };
            let sign_ = if along_x { tx } else { ty };
            let across = if along_x { y } else { x };
            if across < 1.0 || across > (if along_x { h } else { w }) - 1.0 {
                continue;
            }
            let lo = max(0.0, min(start, end));
            let hi = min(limit, max(start, end));
            let length = hi - lo;
            let mut points = Vec::new();
            let mut t = f64::from(rng.range(3, 6));
            while t < length - 9.0 {
                let depth = f64::from(rng.range(2, 3));
                let run = f64::from(rng.range(3, 6));
                let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
                let span = depth * 2.0 + run;
                if t + span > length - 3.0 {
                    break;
                }
                let station = if sign_ > 0.0 { lo + t } else { hi - t };
                let (px, py) = if along_x { (station, y) } else { (x, station) };
                let step = |along: f64, across: f64| [px + tx * along + nx * across, py + ty * along + ny * across];
                let jog = [step(0.0, 0.0), step(depth, depth * side), step(depth + run, depth * side), step(span, 0.0)];
                let bx = min_of(jog.iter().map(|p| p[0])) - 2.0;
                let by = min_of(jog.iter().map(|p| p[1])) - 2.0;
                let bw = max_of(jog.iter().map(|p| p[0])) - bx + 2.0;
                let bh = max_of(jog.iter().map(|p| p[1])) - by + 2.0;
                let blocked = scene.contours.iter().any(|c| {
                    let skip = if c.id == id { Some(i) } else { None };
                    crosses_box(&c.crest, bx, by, bw, bh, skip) || crosses_box(&c.toe, bx, by, bw, bh, skip)
                });
                if !blocked {
                    points.extend(jog);
                }
                t += span + f64::from(rng.range(4, 10));
            }
            if !points.is_empty() {
                insertions[i] = Some(points);
                any = true;
            }
        }
        if !any {
            continue;
        }
        let mut toe = Vec::new();
        for (i, p) in original.iter().enumerate() {
            toe.push(*p);
            if let Some(extra) = &insertions[i] {
                toe.extend(extra.iter().copied());
            }
        }
        let crest = shift(&toe, 1.0);
        if retains_edges(&toe, &crest) {
eprintln!("COV jog_try");
            let layer = &mut scene.contours[li];
            layer.toe = toe;
            layer.crest = crest;
        }
    }
}

/// A recess `openTerraces` proposed: the layer's toe before it, the offset of each edge, and the
/// recessed edges grouped into terraces.
pub(crate) struct Recess {
    pub layer: usize,
    pub toe: Vec<P>,
    pub offsets: Vec<f64>,
    pub groups: Vec<Vec<usize>>,
}

/// Recess only the upper wall of a stack, along a particular run and its
/// adjoining bend. Supporting-line offsets are integers in tile coordinates;
/// the larger diagonal offset compensates for its longer normal.
pub(crate) fn open_terraces(scene: &mut Work, rng: &mut Rng, frequency: f64) -> Vec<Recess> {
    let (w, h) = (scene.w as f64, scene.h as f64);
    let mut proposals = Vec::new();
    for li in 0..scene.contours.len() {
        let layer = &scene.contours[li];
        if layer.level < 2 {
            continue;
        }
        let (id, level) = (layer.id, layer.level);
        let toe = layer.toe.clone();
        let crest = layer.crest.clone();
        let n = toe.len();
        let mut offsets = vec![0.0; n];
        for i in 0..n {
            if offsets[i] != 0.0 {
                continue;
            }
            let [x, y] = toe[i];
            let [a, b] = toe[(i + 1) % n];
            let (tx, ty) = (sign(a - x), sign(b - y));
            let len = max((a - x).abs(), (b - y).abs());
            if len < 5.0 || max(x, a) < 1.0 || min(x, a) >= w - 1.0 || max(y, b) < 1.0 || min(y, b) >= h - 1.0 {
                continue;
            }
            let shared = scene.contours.iter().any(|c| {
                c.level == level - 1 && {
                    let m = c.crest.len();
                    (0..m).any(|j| {
                        let [u, v] = c.crest[j];
                        let [p, q] = c.crest[(j + 1) % m];
                        if sign(p - u) != tx || sign(q - v) != ty || (u - x) * ty != (v - y) * tx {
                            return false;
                        }
                        let along = tx != 0.0;
                        let (aa, bb) = if along { (x, a) } else { (y, b) };
                        let (cc, dd) = if along { (u, p) } else { (v, q) };
                        min(max(aa, bb), max(cc, dd)) - max(min(aa, bb), min(cc, dd)) >= 4.0
                    })
                }
            });
            if !shared || !rng.chance(min(0.98, 0.26 + 0.32 * frequency)) {
                continue;
            }
            let mut next = offsets.clone();
            let gap = f64::from(rng.range(2, 4));
            let runs = rng.range(2, 4) as usize;
            for k in 0..runs {
                let j = (i + k) % n;
                let [px, py] = toe[j];
                let [qx, qy] = toe[(j + 1) % n];
                if next[j] != 0.0 {
                    break;
                }
                next[j] = if px != qx && py != qy { max(4.0, (gap * std::f64::consts::SQRT_2).ceil()) } else { gap };
            }
            let moved = shift_inward(&toe, 0.0, 0.0, 0.0, 0.0, Some(&next));
            let rim = shift_inward(&toe, 1.0, 0.0, 0.0, 0.0, Some(&next));
            if !retains_edges(&toe, &moved) || !retains_edges(&toe, &rim) {
                continue;
            }
            // Guard the newly occupied part of the upper floor. Lower storeys stay
            // in place as their crest is exposed. Nearby upper walls limit the cut.
            let mut clear = true;
            let mut j = 0;
            while j < n && clear {
                let k = (j + 1) % n;
                if next[j] == 0.0 || next[j] == offsets[j] {
                    j += 1;
                    continue;
                }
                let corners = [toe[j], toe[k], rim[j], rim[k], crest[j], crest[k]];
                let bx = min_of(corners.iter().map(|p| p[0])) - 1.0;
                let by = min_of(corners.iter().map(|p| p[1])) - 1.0;
                let bw = max_of(corners.iter().map(|p| p[0])) - bx + 1.0;
                let bh = max_of(corners.iter().map(|p| p[1])) - by + 1.0;
                clear = !scene.contours.iter().any(|c| {
                    c.level >= level
                        && [&c.toe, &c.crest].iter().any(|path| {
                            if c.id == id {
                                (0..n).any(|e| {
                                    let around = ((j + n - e) % n).min((e + n - j) % n);
                                    around > 2 && crosses_box(&[path[e], path[(e + 1) % n]], bx, by, bw, bh, None)
                                })
                            } else {
                                crosses_box(path, bx, by, bw, bh, None)
                            }
                        })
                });
                j += 1;
            }
            if clear {
                offsets.copy_from_slice(&next);
            }
        }
        if offsets.iter().any(|&o| o != 0.0) {
            let layer = &mut scene.contours[li];
            layer.toe = shift_inward(&toe, 0.0, 0.0, 0.0, 0.0, Some(&offsets));
            layer.crest = shift_inward(&toe, 1.0, 0.0, 0.0, 0.0, Some(&offsets));
            // Adjacent recessed edges form one terrace around a bend. Their two
            // ends depend on the local angle, so validate the whole interval.
            let first = offsets.iter().position(|&o| o == 0.0).unwrap_or(0);
            let mut groups: Vec<Vec<usize>> = Vec::new();
            let mut open = false;
            for k in 0..n {
                let j = (first + k) % n;
                if offsets[j] == 0.0 {
                    open = false;
                    continue;
                }
                if !open {
                    groups.push(Vec::new());
                    open = true;
                }
                groups.last_mut().expect("a group is open").push(j);
            }
eprintln!("COV recess");
            proposals.push(Recess { layer: id, toe, offsets, groups });
        }
    }
    proposals
}

/// A proposed recess is kept only if the new intermediate floor actually
/// serves a route. Recheck after closing a recess: restoring rock can change
/// the approaches to another ledge. Each pass removes at least one proposal.
pub(crate) fn verify_terraces(scene: &mut Work, recesses: &mut [Recess], wraps: &mut Vec<Vec<usize>>) -> Option<Vec<u8>> {
    if recesses.is_empty() && wraps.is_empty() {
        return None;
    }
    let (w, h) = (scene.w, scene.h);
    loop {
        let routes = shelf_routes(scene);
        let used = |level: i32, polys: &[Vec<P>]| {
            routes.iter().any(|r| {
                r.level == level
                    && r.path.iter().any(|&i| {
                        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
                        polys.iter().any(|p| contains(p, x, y))
                    })
            })
        };
        let mut changed = false;
        for entry in recesses.iter_mut() {
            let li = scene.index_of(entry.layer);
            let n = entry.toe.len();
            let layer = &scene.contours[li];
            let keep: Vec<bool> = entry
                .groups
                .iter()
                .map(|group| {
                    let polys: Vec<Vec<P>> = group
                        .iter()
                        .map(|&i| {
                            let j = (i + 1) % n;
                            vec![entry.toe[i], entry.toe[j], layer.toe[j], layer.toe[i]]
                        })
                        .collect();
                    used(layer.level - 1, &polys)
                })
                .collect();
            if keep.iter().all(|&k| k) {
eprintln!("COV recess_check");
                continue;
            }
            for (group, &kept) in entry.groups.iter().zip(&keep) {
                if !kept {
                    for &i in group {
                        entry.offsets[i] = 0.0;
eprintln!("COV recess_drop");
                    }
                }
            }
            let toe = shift_inward(&entry.toe, 0.0, 0.0, 0.0, 0.0, Some(&entry.offsets));
            let crest = shift_inward(&entry.toe, 1.0, 0.0, 0.0, 0.0, Some(&entry.offsets));
            let groups = std::mem::take(&mut entry.groups);
            entry.groups = groups.into_iter().zip(&keep).filter(|(_, &k)| k).map(|(g, _)| g).collect();
            let layer = &mut scene.contours[li];
            layer.toe = toe;
            layer.crest = crest;
            // Two intervals may share a very short straight between them. Closing
            // just one can reverse that edge. Restore the original face in that case.
            if !retains_edges(&entry.toe, &layer.toe) || !valid_wall(layer) {
                entry.offsets.fill(0.0);
                layer.toe = entry.toe.clone();
                layer.crest = shift(&entry.toe, 1.0);
                entry.groups = Vec::new();
eprintln!("COV recess_restore");
            }
            changed = true;
        }
        for i in (0..wraps.len()).rev() {
            let wrap = &wraps[i];
            let upper = &scene.contours[scene.index_of(*wrap.last().expect("a wrap has walls"))];
            let first = &scene.contours[scene.index_of(wrap[0])];
            let level = if upper.hole { upper.level } else { upper.level - 1 };
            let edge = if first.hole { first.toe.clone() } else { first.crest.clone() };
            if used(level, &[edge]) {
                continue;
            }
            for &id in wrap {
                let at = scene.index_of(id);
                scene.contours.remove(at);
            }
            wraps.remove(i);
eprintln!("COV wrap_removed");
            changed = true;
        }
        if !changed {
            // Later outcrops may border a route. Reserve its walking tiles and the
            // complete 5×5 landing at each end before choosing their footprints.
            let mut reserved = vec![0u8; w * h];
            let mut set = |i: i64| {
                if let Some(r) = usize::try_from(i).ok().and_then(|i| reserved.get_mut(i)) {
                    *r = 1;
                }
            };
            for route in &routes {
                for &i in &route.path {
                    set(i as i64);
                }
                for i in [route.path[0], route.path[route.path.len() - 1]] {
                    for y in -2..=2i64 {
                        for x in -2..=2i64 {
                            set(i as i64 + y * w as i64 + x);
                        }
                    }
                }
            }
            return Some(reserved);
        }
    }
}
