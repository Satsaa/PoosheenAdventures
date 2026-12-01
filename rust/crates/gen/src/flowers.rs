//! A launch is aimed at a tile. The same range and clearance test serves play and world validation.
use crate::tiles::Layers;
use content::{tile, D, T};
use indexmap::IndexMap;
use pcore::rng::Rng;
use pcore::types::{Dimension, LogicGraph, ObjKind, PlaceStyle, Req};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::stack_base::ST;
use crate::tile_util::map_obj;

pub const FLOWER_RANGE: i32 = 4;
pub const HOOKSHOT_RANGE: i32 = 5;

pub fn landings(dim: &Dimension, from: usize, range: i32, blocked: impl Fn(usize) -> bool) -> Vec<usize> {
    let (x, y) = ((from % dim.w) as i32, (from / dim.w) as i32);
    let at = |x: i32, y: i32| y as usize * dim.w + x as usize;
    let region = dim.region[from];
    let clear = |i: usize| {
        dim.region[i] == region
            && !blocked(i)
            && (dim.solid[i] == 0 && dim.elev[i].abs_diff(dim.elev[from]) <= 1
                || (tile(dim.ground[i]).liquid || dim.ground[i] == T::CHASM) && dim.elev[i] <= dim.elev[from])
    };
    let mut out = Vec::new();
    if region < 0 || dim.solid[from] != 0 || dim.ground[from] == T::CHASM || tile(dim.ground[from]).liquid || !clear(from) {
        return out;
    }
    for ny in (y - range).max(0)..=(y + range).min(dim.h as i32 - 1) {
        for nx in (x - range).max(0)..=(x + range).min(dim.w as i32 - 1) {
            let (dx, dy) = (nx - x, ny - y);
            let d2 = dx * dx + dy * dy;
            let end = at(nx, ny);
            if d2 == 0
                || d2 > range * range
                || dim.solid[end] != 0
                || dim.ground[end] == T::CHASM
                || tile(dim.ground[end]).liquid
                || !clear(end)
            {
                continue;
            }
            // Supercover from centre to centre. At an exact corner both side cells must be clear.
            let (ax, ay) = (dx.abs(), dy.abs());
            let (mut ix, mut iy) = (0, 0);
            let mut ok = true;
            while ix < ax || iy < ay {
                let (cx, cy) = (x + ix * dx.signum(), y + iy * dy.signum());
                let (tx, ty) = ((2 * ix + 1) * ay, (2 * iy + 1) * ax);
                if tx == ty && (!clear(at(cx + dx.signum(), cy)) || !clear(at(cx, cy + dy.signum()))) {
                    ok = false;
                    break;
                }
                if tx <= ty {
                    ix += 1;
                }
                if tx >= ty {
                    iy += 1;
                }
                if !clear(at(x + ix * dx.signum(), y + iy * dy.signum())) {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push(end);
            }
        }
    }
    out
}

pub(crate) fn add_flower(dim: &mut Dimension, i: usize) {
    let mut o = map_obj(
        format!("flower.{}.{i}", dim.id),
        ObjKind::Entrance,
        i % dim.w,
        i / dim.w,
        "Launch flower",
    );
    o.style = Some(PlaceStyle::LaunchFlower.name().into());
    dim.objects.push(o);
}

/// Nonnegative labels are connected pieces of dry ground. The banks keep their original
/// material and reserved approaches. Islands are grown independently with a gap between them.
pub(crate) struct Chasm {
    pub cells: Vec<i8>,
    pub banks: i8,
    pub flowers: Vec<usize>,
}

fn around(w: usize, h: usize, i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < w).then_some(i + 1),
        (y > 0).then(|| i - w),
        (y + 1 < h).then_some(i + w),
    ]
    .into_iter()
    .flatten()
}

// Keep a full tile of open air around each island, even at diagonally touching corners.
fn surrounding(w: usize, h: usize, i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    (y.saturating_sub(1)..=(y + 1).min(h - 1)).flat_map(move |yy| (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |xx| yy * w + xx))
}

fn distance(w: usize, a: usize, b: usize) -> usize {
    (a % w).abs_diff(b % w).pow(2) + (a / w).abs_diff(b / w).pow(2)
}

fn launch_sites(w: usize, cells: &[i8], free: &[bool], groups: usize, circuit: bool, rng: &mut Rng) -> Option<Vec<usize>> {
    let mut sites = vec![Vec::new(); groups];
    let mut edges = Vec::new();
    for (i, &a) in cells.iter().enumerate() {
        if a < 0 || !free[i] {
            continue;
        }
        let mut reaches = 0u32;
        for (j, &b) in cells.iter().enumerate() {
            if b < 0 || a == b {
                continue;
            }
            let d = distance(w, i, j);
            if d <= (FLOWER_RANGE * FLOWER_RANGE) as usize {
                reaches |= 1 << b;
                if a < b && free[j] {
                    edges.push((d, i, j));
                }
            }
        }
        if reaches != 0 {
            sites[a as usize].push((i, reaches));
        }
    }
    if sites.iter().any(Vec::is_empty) {
        return None;
    }
    // A single flower on each landform can sometimes make a directed circuit. Keep it
    // only if all islands are reachable from every landing, including the way back.
    if circuit {
        let all = (1u32 << groups) - 1;
        for _ in 0..48 {
            let sites: Vec<_> = sites.iter().map(|options| *rng.pick(options)).collect();
            let asymmetric = sites.iter().enumerate().any(|(a, &(_, to))| {
                sites
                    .iter()
                    .enumerate()
                    .any(|(b, &(_, back))| to & (1 << b) != 0 && back & (1 << a) == 0)
            });
            if asymmetric
                && (0..groups).all(|start| {
                    let mut seen = 1u32 << start;
                    for _ in 0..groups {
                        for (g, &(_, next)) in sites.iter().enumerate() {
                            if seen & (1 << g) != 0 {
                                seen |= next;
                            }
                        }
                    }
                    seen == all
                })
            {
                return Some(sites.into_iter().map(|v| v.0).collect());
            }
        }
    }
    // Choose short crossings that span the archipelago. Reuse an existing flower whenever
    // its free-aim radius already reaches the next landform.
    let mut components: Vec<_> = (0..groups).collect();
    let mut flowers = Vec::new();
    edges.sort_unstable();
    for (_, i, j) in edges {
        let (a, b) = (cells[i] as usize, cells[j] as usize);
        let (from, to) = (components[a], components[b]);
        if from == to {
            continue;
        }
        for (start, group, target) in [(i, a, b), (j, b, a)] {
            if !sites[group]
                .iter()
                .any(|(s, reach)| flowers.contains(s) && reach & (1 << target) != 0)
            {
                flowers.push(start);
            }
        }
        for id in &mut components {
            if *id == to {
                *id = from;
            }
        }
    }
    components.iter().all(|&id| id == components[0]).then_some(flowers)
}

/// Draw the entire cavern shore as one irregular contour. Sixteen radial vertices can form
/// lobes and inward rock spurs on any side, independent of the outer search rectangle.
fn cavern_shore(w: usize, h: usize, free: &[bool], rng: &mut Rng) -> Vec<i8> {
    const BEARINGS: [(i64, i64); 16] = [
        (128, 0),
        (118, 49),
        (91, 91),
        (49, 118),
        (0, 128),
        (-49, 118),
        (-91, 91),
        (-118, 49),
        (-128, 0),
        (-118, -49),
        (-91, -91),
        (-49, -118),
        (0, -128),
        (49, -118),
        (91, -91),
        (118, -49),
    ];
    let first = rng.int(16);
    let second = (first + rng.range(5, 10) as usize) % 16;
    let polygon: Vec<_> = BEARINGS
        .iter()
        .enumerate()
        .map(|(i, &(dx, dy))| {
            let r = i64::from(if i == first || i == second {
                rng.range(58, 72)
            } else {
                rng.range(88, 106)
            });
            (
                w as i64 * 128 + dx * (w as i64 - 1) * r / 100,
                h as i64 * 128 + dy * (h as i64 - 1) * r / 100,
            )
        })
        .collect();
    let mut cells = vec![0; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let (px, py) = ((x as i64) * 256 + 128, (y as i64) * 256 + 128);
            let mut inside = false;
            for k in 0..polygon.len() {
                let (ax, ay) = polygon[k];
                let (bx, by) = polygon[(k + 1) % polygon.len()];
                if (ay > py) != (by > py) {
                    let cross = (bx - ax) * (py - ay) - (px - ax) * (by - ay);
                    if (by > ay && cross > 0) || (by < ay && cross < 0) {
                        inside = !inside;
                    }
                }
            }
            if inside {
                cells[y * w + x] = -1;
            }
        }
    }
    // Preserve each occupied approach by growing a spur to the nearest established bank.
    for i in 0..cells.len() {
        if free[i] || cells[i] >= 0 {
            continue;
        }
        let (step, len) = [-1, 1, -(w as isize), w as isize]
            .into_iter()
            .map(|step| {
                let mut len = 1;
                while cells[(i as isize + len * step) as usize] < 0 {
                    len += 1;
                }
                (step, len)
            })
            .min_by_key(|&(_, len)| len)
            .unwrap();
        for k in 0..len {
            cells[(i as isize + k * step) as usize] = 0;
        }
    }
    cells
}

// A broad cavern should taper before it reaches every side of its bounding box.
fn tapered_cavern(w: usize, h: usize, cells: &[i8]) -> bool {
    let mut rows = vec![0usize; h];
    let mut cols = vec![0usize; w];
    for (i, &land) in cells.iter().enumerate() {
        if land != 0 {
            rows[i / w] += 1;
            cols[i % w] += 1;
        }
    }
    let rows = &rows[rows.iter().position(|&n| n > 0).unwrap()..=rows.iter().rposition(|&n| n > 0).unwrap()];
    let cols = &cols[cols.iter().position(|&n| n > 0).unwrap()..=cols.iter().rposition(|&n| n > 0).unwrap()];
    let area = rows.len() * cols.len();
    area < 80
        || rows.iter().sum::<usize>() * 100 <= area * 84
            && rows[0].max(rows[rows.len() - 1]) <= cols.len().div_ceil(2)
            && cols[0].max(cols[cols.len() - 1]) <= rows.len().div_ceil(2)
}

pub(crate) fn chasm_layout(w: usize, h: usize, enclosed: bool, free: &[bool], rng: &mut Rng) -> Option<Chasm> {
    if w < 8 || h < 6 {
        return None;
    }
    let banks = if enclosed { 1 } else { 2 };
    let circuit = rng.chance(0.20);
    for _ in 0..8 {
        let mut cells = if enclosed { cavern_shore(w, h, free, rng) } else { vec![-1; w * h] };
        if !enclosed {
            let (mut left, mut right) = (1i32, 1i32);
            for y in 0..h {
                left = (left + rng.range(-1, 1)).clamp(1, (w / 4).min(4) as i32);
                right = (right + rng.range(-1, 1)).clamp(1, (w / 4).min(4) as i32);
                let mut l = left as usize;
                let mut r = w - right as usize;
                // Keep each occupied tile joined to its nearest wall. Never carve a path or doorway away.
                for x in 0..w {
                    if !free[y * w + x] {
                        if x < w / 2 {
                            l = l.max(x + 1);
                        } else {
                            r = r.min(x);
                        }
                    }
                }
                for x in 0..w {
                    if x < l {
                        cells[y * w + x] = 0;
                    } else if x >= r {
                        cells[y * w + x] = banks - 1;
                    }
                }
            }
            if (0..w * h).any(|i| cells[i] == 0 && around(w, h, i).any(|j| cells[j] == 1)) {
                continue;
            }
        }
        let desired = if w * h >= 140 {
            4
        } else if w * h >= 90 {
            3
        } else {
            2
        };
        let mut seeds = Vec::new();
        for n in 0..desired {
            let candidates: Vec<usize> = (0..cells.len())
                .filter(|&i| {
                    i / w > 0
                        && i / w + 1 < h
                        && cells[i] < 0
                        && surrounding(w, h, i).all(|j| cells[j] < 0)
                        && seeds.iter().all(|&s| distance(w, s, i) >= 9)
                })
                .collect();
            let Some(&seed) = rng.pick_opt(&candidates) else { break };
            cells[seed] = banks + n;
            seeds.push(seed);
        }
        if seeds.len() < 2 {
            continue;
        }
        let mut sizes = Vec::new();
        let mut irregular = 0;
        for (n, &seed) in seeds.iter().enumerate() {
            let id = banks + n as i8;
            let target = if n == 0 { rng.range(2, 4) } else { rng.range(5, 11) };
            let mut island = vec![seed];
            while island.len() < target as usize {
                let mut frontier = Vec::new();
                for &i in &island {
                    for j in around(w, h, i) {
                        if j / w == 0 || j / w + 1 == h || cells[j] >= 0 || frontier.contains(&j) {
                            continue;
                        }
                        if surrounding(w, h, j).all(|k| cells[k] < 0 || cells[k] == id) {
                            frontier.push(j);
                        }
                    }
                }
                let Some(&next) = rng.pick_opt(&frontier) else { break };
                cells[next] = id;
                island.push(next);
            }
            let (x0, x1, y0, y1) = island.iter().fold((w, 0, h, 0), |(x0, x1, y0, y1), &i| {
                (x0.min(i % w), x1.max(i % w), y0.min(i / w), y1.max(i / w))
            });
            if x1 > x0 && y1 > y0 {
                // Chip a full rectangular block into a ledge with a cut-away corner.
                if (x1 - x0 + 1) * (y1 - y0 + 1) == island.len() {
                    let corner = [y0 * w + x0, y0 * w + x1, y1 * w + x0, y1 * w + x1][rng.int(4)];
                    cells[corner] = -1;
                    island.retain(|&i| i != corner);
                }
                irregular += 1;
            }
            sizes.push(island.len());
        }
        if irregular == 0
            || sizes.iter().all(|&s| s == sizes[0])
            || enclosed && (sizes.iter().filter(|&&s| s >= 2).count() < 2 || w * h >= 120 && irregular < 2)
        {
            continue;
        }
        // Keep only one continuous abyss. Isolated pinholes beside a protected spur are floor.
        if enclosed {
            let Some(start) = cells
                .iter()
                .enumerate()
                .find_map(|(i, &land)| (land >= banks).then(|| around(w, h, i).find(|&j| cells[j] < 0)).flatten())
            else {
                continue;
            };
            let mut gap = vec![false; cells.len()];
            let mut todo = vec![start];
            gap[start] = true;
            while let Some(i) = todo.pop() {
                for j in around(w, h, i) {
                    if !gap[j] && cells[j] < 0 {
                        gap[j] = true;
                        todo.push(j);
                    }
                }
            }
            if cells
                .iter()
                .enumerate()
                .any(|(i, &land)| land >= banks && surrounding(w, h, i).any(|j| cells[j] < 0 && !gap[j]))
            {
                continue;
            }
            for (i, land) in cells.iter_mut().enumerate() {
                if *land < 0 && !gap[i] {
                    *land = 0;
                }
            }
            if !tapered_cavern(w, h, &cells) {
                continue;
            }
        }
        if let Some(flowers) = launch_sites(w, &cells, free, banks as usize + seeds.len(), circuit, rng) {
            return Some(Chasm { cells, banks, flowers });
        }
    }
    None
}

pub(crate) fn paint_chasm(d: &mut Dimension, tiles: &[usize], plan: &Chasm) {
    for (&i, &land) in tiles.iter().zip(&plan.cells) {
        if land < 0 {
            d.ground[i] = T::CHASM;
            d.solid[i] = 1;
            d.deco[i] = D::NONE;
        } else if land >= plan.banks {
            d.ground[i] = T::FLOATSTONE;
            d.deco[i] = D::NONE;
        }
    }
    for &site in &plan.flowers {
        let i = tiles[site];
        d.deco[i] = D::NONE;
        add_flower(d, i);
    }
}

pub(crate) fn seed_underworld(st: &mut ST) {
    let d = &mut st.dim;
    let used: HashSet<_> = d.objects.iter().map(|o| o.y as usize * d.w + o.x as usize).collect();
    for candidates in &st.interior {
        'sizes: for (w, h) in [
            (18usize, 13usize),
            (13, 18),
            (16, 11),
            (11, 16),
            (13, 10),
            (10, 13),
            (12, 8),
            (8, 12),
            (10, 8),
            (8, 10),
            (8, 7),
        ] {
            // Fit a chamfered chamber to the natural cave. Its floor ring stays intact;
            // solid rock and other regions may occupy the unused corners of the bounding box.
            let cut = w.min(h) / 3;
            let inside = |x: usize, y: usize| x.min(w - 1 - x) + y.min(h - 1 - y) >= cut;
            let footprint: Vec<_> = (0..w * h).filter(|&k| inside(k % w, k / w)).collect();
            for &c in candidates {
                let (cx, cy) = (c % d.w, c / d.w);
                if cx < w / 2 || cy < h / 2 {
                    continue;
                }
                let (x, y) = (cx - w / 2, cy - h / 2);
                if x + w > d.w || y + h > d.h {
                    continue;
                }
                let at = |k: usize| (y + k / w) * d.w + x + k % w;
                if !footprint.iter().all(|&k| {
                    let i = at(k);
                    d.solid[i] == 0 && d.region[i] == d.region[c] && d.elev[i] == d.elev[c] && !st.barriers.contains_key(&i)
                }) {
                    continue;
                }
                let tiles: Vec<_> = (0..w * h).map(at).collect();
                let free: Vec<_> = tiles
                    .iter()
                    .enumerate()
                    .map(|(k, &i)| {
                        let (u, v) = (k % w, k / w);
                        inside(u, v)
                            && u.min(w - 1 - u) + v.min(h - 1 - v) > cut
                            && d.ground[i] == T::CAVE
                            && st.reserved[i] == 0
                            && !used.contains(&i)
                            && !st.anchors.contains_key(&i)
                    })
                    .collect();
                if free.iter().filter(|&&v| v).count() < w * h / 3 {
                    continue;
                }
                if let Some(plan) = chasm_layout(w, h, true, &free, &mut st.rng) {
                    paint_chasm(d, &tiles, &plan);
                    break 'sizes;
                }
            }
        }
    }
}

const NO_AREA: usize = usize::MAX;

/// Condense reversible walking into single vertices. Gates stay closed during this pass.
fn walking_areas(d: &Dimension, barriers: &IndexMap<usize, String>, count: &mut usize) -> Vec<usize> {
    let mut areas = vec![NO_AREA; d.ground.len()];
    let floor = |i| d.solid[i] == 0 && !barriers.contains_key(&i) && d.zone[i] >= 0;
    for start in 0..areas.len() {
        if areas[start] != NO_AREA || !floor(start) {
            continue;
        }
        let area = *count;
        *count += 1;
        areas[start] = area;
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            for j in around(d.w, d.h, i) {
                if areas[j] == NO_AREA && d.zone[j] == d.zone[start] && floor(j) {
                    areas[j] = area;
                    todo.push(j);
                }
            }
        }
    }
    areas
}

fn reachable(start: usize, edges: &[HashSet<usize>]) -> HashSet<usize> {
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(i) = todo.pop() {
        for &j in &edges[i] {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

/// A logic location promises access to its checks, exits and resources, including after any
/// legal landing. Its walking areas may connect by different routes in each direction.
/// An exit into another map counts when the player can get back around without another item.
pub(crate) fn check_routes(layers: &Layers, graph: &LogicGraph, problems: &mut Vec<String>) {
    if !(0..layers.len()).any(|k| layers.get(k).0.objects.iter().any(|o| o.is_launch_flower())) {
        return;
    }
    let mut count = 0;
    let areas: Vec<_> = (0..layers.len())
        .map(|k| {
            let (d, barriers, _) = layers.get(k);
            walking_areas(d, barriers, &mut count)
        })
        .collect();
    let mut forward = vec![HashSet::new(); count];
    let mut backward = vec![HashSet::new(); count];
    let mut join = |a: usize, b: usize| {
        if a != b && a != NO_AREA && b != NO_AREA {
            forward[a].insert(b);
            backward[b].insert(a);
        }
    };
    let empty_caps = pcore::req::Caps {
        any_time: Some(graph.time_flows),
        ..Default::default()
    };
    let empty_items = pcore::record::Record::new();
    let free = |req: &Req| pcore::req::eval_req(req, &empty_caps, &empty_items);
    let free_edges: HashMap<_, _> = graph
        .edges
        .iter()
        .filter(|e| free(&e.req) && e.lock.is_none())
        .map(|e| (e.id.as_str(), e))
        .collect();
    let dims: HashMap<_, _> = (0..layers.len()).map(|k| (layers.get(k).0.id.as_str(), k)).collect();
    let mut flower_zones = Vec::new();
    for (k, area) in areas.iter().enumerate() {
        let (d, barriers, anchors) = layers.get(k);
        let mut zones = BTreeMap::<i32, HashSet<usize>>::new();
        for f in &d.objects {
            let i = f.y as usize * d.w + f.x as usize;
            if f.is_launch_flower() {
                let targets = landings(d, i, FLOWER_RANGE, |j| {
                    barriers.contains_key(&j) || d.solid[j] == 0 && d.zone[j] != d.zone[i]
                });
                if area[i] == NO_AREA || targets.is_empty() {
                    problems.push(format!("{} has no accessible flower landing in {}", f.id, d.name));
                    continue;
                }
                zones.entry(d.zone[i]).or_default();
                for j in targets {
                    join(area[i], area[j]);
                }
            } else if let (Some(to), Some(edge)) = (&f.to, f.edge_id.as_deref().and_then(|id| free_edges.get(id))) {
                if f.req.as_ref().is_some_and(|req| !free(req)) {
                    continue;
                }
                let Some(&dest) = dims.get(to.dim.as_str()) else { continue };
                let target = layers.get(dest).0;
                let j = to.y as usize * target.w + to.x as usize;
                if area[i] == NO_AREA || areas[dest].get(j).copied().unwrap_or(NO_AREA) == NO_AREA {
                    continue;
                }
                let here = &d.zone_loc[d.zone[i] as usize];
                let there = &target.zone_loc[target.zone[j] as usize];
                if (here == &edge.a && there == &edge.b) || (edge.one_way != Some(true) && here == &edge.b && there == &edge.a) {
                    join(area[i], areas[dest][j]);
                }
            }
        }
        // Treat each contiguous gate footprint separately. Two disconnected tiles carrying
        // the same edge id cannot teleport the player between different walking areas.
        let mut visited = HashSet::new();
        for (&start, id) in barriers {
            let Some(edge) = free_edges.get(id.as_str()) else { continue };
            if !visited.insert(start) {
                continue;
            }
            let mut a = HashSet::new();
            let mut b = HashSet::new();
            let mut todo = vec![start];
            while let Some(i) = todo.pop() {
                for j in around(d.w, d.h, i) {
                    if barriers.get(&j) == Some(id) && visited.insert(j) {
                        todo.push(j);
                    }
                    if area[j] == NO_AREA {
                        continue;
                    }
                    let loc = &d.zone_loc[d.zone[j] as usize];
                    if loc == &edge.a {
                        a.insert(area[j]);
                    }
                    if loc == &edge.b {
                        b.insert(area[j]);
                    }
                }
            }
            for &from in &a {
                for &to in &b {
                    join(from, to);
                    if edge.one_way != Some(true) {
                        join(to, from);
                    }
                }
            }
        }
        if !zones.is_empty() {
            for (i, &part) in area.iter().enumerate().filter(|(_, part)| **part != NO_AREA) {
                if let Some(parts) = zones.get_mut(&d.zone[i]) {
                    parts.insert(part);
                }
            }
            for (z, parts) in zones {
                let loc = &d.zone_loc[z as usize];
                let anchor = anchors.iter().find(|(_, id)| *id == loc).map(|(&i, _)| area[i]);
                flower_zones.push((loc, anchor, parts));
            }
        }
    }
    for (loc, anchor, parts) in flower_zones {
        let Some(start) = anchor.filter(|&i| i != NO_AREA) else {
            problems.push(format!("Flower zone {loc} has no accessible anchor"));
            continue;
        };
        if parts.len() > 1 && (!parts.is_subset(&reachable(start, &forward)) || !parts.is_subset(&reachable(start, &backward))) {
            problems.push(format!("Flower landings in {loc} leave an unreachable or trapped walking area"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::new_dim;
    use crate::tiles::Layer;
    use pcore::types::{DimKind, DimPos, Edge, GateKind};

    fn room(id: &str, width: usize) -> Layer {
        let mut d = new_dim(id, id, DimKind::Interior, width, 1, width, 1, None);
        d.region.fill(0);
        d.zone.fill(0);
        d.zone_loc.push(id.into());
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        Layer {
            dim: d,
            barriers: IndexMap::new(),
            anchors: IndexMap::from([(0, id.into())]),
        }
    }

    fn door(layer: &mut Layer, x: usize, edge: &str, dest: &str, to_x: usize) {
        let mut o = map_obj(edge, ObjKind::Entrance, x, 0, "Passage");
        o.to = Some(DimPos {
            dim: dest.into(),
            x: to_x as f64,
            y: 0.0,
        });
        o.edge_id = Some(edge.into());
        layer.dim.objects.push(o);
    }

    #[test]
    fn free_aim_respects_corners_water_and_the_full_gate_footprint() {
        let mut d = new_dim("aim", "aim", DimKind::Interior, 7, 5, 7, 5, None);
        d.region.fill(0);
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        let at = |x: usize, y: usize| 7 * y + x;
        let start = at(1, 1);
        let water = at(2, 1);
        d.ground[water] = T::WATER;
        d.solid[water] = 1;
        let open = landings(&d, start, FLOWER_RANGE, |_| false);
        assert!(open.contains(&at(5, 1)) && open.contains(&at(3, 3)));
        assert!(!open.contains(&water) && !open.contains(&at(6, 1)));
        // The marked center is on the other row of a two-tile flooded gate.
        let footprint = [at(2, 0), water];
        let gate = landings(&d, start, FLOWER_RANGE, |i| footprint.contains(&i));
        assert!(!gate.contains(&at(5, 1)) && !gate.contains(&at(2, 2)));
        assert!(gate.contains(&at(1, 3)));
        d.ground[water] = T::CHASM;
        assert!(!tile(T::CHASM).liquid);
        for range in [FLOWER_RANGE, HOOKSHOT_RANGE] {
            let targets = landings(&d, start, range, |_| false);
            assert!(targets.contains(&at(5, 1)) && !targets.contains(&water));
            assert!(landings(&d, water, range, |_| false).is_empty());
        }
    }

    #[test]
    fn one_way_landing_can_escape_through_another_map() {
        let mut cave = room("cave", 4);
        cave.dim.solid[1] = 1;
        cave.dim.ground[1] = T::WATER;
        add_flower(&mut cave.dim, 0);
        let mut hall = room("hall", 2);
        // The isolated landing at x=2 has no flower. Its one-way door reaches
        // a hall whose other end leads back to the original cave shore.
        door(&mut cave, 3, "out", "hall", 0);
        door(&mut hall, 1, "back", "cave", 0);
        let layers = Layers {
            sts: vec![],
            ins: vec![cave, hall],
        };
        let edge = |id: &str, a: &str, b: &str| Edge {
            id: id.into(),
            a: a.into(),
            b: b.into(),
            req: Req::None,
            gate: GateKind::Open,
            one_way: Some(true),
            lock: None,
        };
        let mut graph = LogicGraph {
            time_flows: true,
            start: "cave".into(),
            goal: "gem".into(),
            locs: vec![],
            checks: vec![],
            sources: vec![],
            edges: vec![edge("out", "cave", "hall"), edge("back", "hall", "cave")],
        };
        let check = |g: &LogicGraph| {
            let mut problems = Vec::new();
            check_routes(&layers, g, &mut problems);
            problems
        };
        assert!(check(&graph).is_empty());
        graph.edges[1].req = Req::Has {
            item: "hookshot".into(),
            n: None,
        };
        assert!(!check(&graph).is_empty(), "escape cannot depend on finding a future item");
        graph.edges[1] = edge("back", "cave", "hall");
        assert!(!check(&graph).is_empty(), "the one-way exit cannot be used backwards");
        graph.edges.clear();
        assert!(!check(&graph).is_empty(), "an isolated landing with no escape must fail");
    }
}
