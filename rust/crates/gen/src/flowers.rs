//! Launch flowers over chasms: the layout of a chasm with its islands and the flowers that cross it.
//! Where a launch can land is `crate::reach`; the route check is `crate::routes`.
use content::{D, T};
use pcore::rng::Rng;
use pcore::types::{Dimension, ObjKind, PlaceStyle};
use std::collections::HashSet;

use crate::stack_base::ST;
use crate::tile_util::map_obj;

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

pub(crate) fn around(w: usize, h: usize, i: usize) -> impl Iterator<Item = usize> {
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
    // Sites are planned with the launch's own reach, as a disc over open air.
    let range = content::MoveId::LaunchFlower.def().shape.range();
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
            if d <= (range * range) as usize {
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

/// The plan counts everything around the abyss as one bank, but its box may hold rock, a cliff or
/// another region, and the floor beyond it may lead nowhere. The open floor of the region the
/// chamber stands in (`at`, the chamber's middle) must hold together without the abyss and the
/// islands: a bank the abyss cuts off would be a pocket a flower lands in and nothing leads out of.
fn banks_hold_together(d: &Dimension, tiles: &[usize], plan: &Chasm, at: usize) -> bool {
    let n = d.w * d.h;
    let mut carved = vec![false; n];
    for (&i, &land) in tiles.iter().zip(&plan.cells) {
        carved[i] = land < 0 || land >= plan.banks;
    }
    let flood = |from: usize, open: &dyn Fn(usize) -> bool| {
        let mut seen = vec![false; n];
        seen[from] = true;
        let mut todo = vec![from];
        while let Some(i) = todo.pop() {
            for j in around(d.w, d.h, i) {
                if !seen[j] && open(j) {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        seen
    };
    let floor = |i: usize| d.solid[i] == 0 && d.region[i] == d.region[at];
    let before = flood(at, &floor);
    let Some(start) = (0..n).find(|&i| before[i] && !carved[i]) else { return false };
    let after = flood(start, &|i| floor(i) && !carved[i]);
    (0..n).all(|i| !before[i] || carved[i] || after[i])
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
                    if !banks_hold_together(d, &tiles, &plan, c) {
                        continue;
                    }
                    paint_chasm(d, &tiles, &plan);
                    break 'sizes;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::new_dim;
    use pcore::types::DimKind;

    #[test]
    fn an_abyss_may_not_cut_the_floor_of_its_region_apart() {
        // open floor 10 by 6; the plan covers all of it
        let (w, h) = (10, 6);
        let mut d = new_dim("u", "u", DimKind::Underworld, w, h, w, h, None);
        d.solid.fill(0);
        d.region.fill(0);
        let tiles: Vec<usize> = (0..w * h).collect();
        let plan = |gap: &dyn Fn(usize) -> bool| Chasm { cells: (0..w * h).map(|i| if gap(i) { -1 } else { 0 }).collect(), banks: 1, flowers: vec![] };
        // an abyss across the whole height leaves two banks apart
        assert!(!banks_hold_together(&d, &tiles, &plan(&|i| i % w == 5), 0));
        // one that stops short of the top row leaves one bank
        assert!(banks_hold_together(&d, &tiles, &plan(&|i| i % w == 5 && i / w > 0), 0));
        // a floor pocket inside the abyss is cut off
        assert!(!banks_hold_together(&d, &tiles, &plan(&|i| (3..=7).contains(&(i % w)) && (1..=4).contains(&(i / w)) && i != 2 * w + 5), 0));
    }
}
