//! Port of `demo/src/terrain-playground/watershed.js`.
use super::shelves::{shelf_routes, Shelves};
use super::{js_hypot, js_round, neighbours, set};
use crate::{Scene, Sector};
use pcore::rng::{hash_str_from, value_noise, Rng};
use std::cmp::Ordering;

/// `WATER`: what covers a tile.
pub mod water {
    pub const DRY: u8 = 0;
    pub const OCEAN: u8 = 1;
    pub const POND: u8 = 2;
    pub const HOLE: u8 = 3;
    pub const RIVER: u8 = 4;
    pub const FALLS: u8 = 5;
    pub const ROCKS: u8 = 6;
    pub const RAPIDS: u8 = 7;
}
/// `waterNames`, by `water::*`
pub const WATER_NAMES: [&str; 8] = ["Land", "Ocean", "Pond", "River hole", "River", "Waterfall", "Rocky shallows", "Dangerous rapids"];

/// `spread`'s shortest-path forest.
pub struct Spread {
    pub next: Vec<i32>,
    pub root: Vec<i32>,
    pub distance: Vec<i32>,
}

/// All edge costs are small positive integers. Buckets give a stable,
/// multi-source shortest-path forest, also used to grow connected regions.
/// `cost(i, j, k)` is the step from `i` to its neighbour `j` on side `k`; 0 or less is no step.
pub fn spread(w: usize, n: usize, seeds: &[usize], mut cost: impl FnMut(usize, usize, usize) -> i32) -> Spread {
    let mut next = vec![-1i32; n];
    let mut root = vec![-1i32; n];
    let mut distance = vec![0x7fffffffi32; n];
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new()];
    for &i in seeds {
        distance[i] = 0;
        root[i] = i as i32;
        buckets[0].push(i);
    }
    let mut d = 0;
    while d < buckets.len() {
        // every step is positive, so nothing joins the bucket being read
        let bucket = std::mem::take(&mut buckets[d]);
        for i in bucket {
            if distance[i] != d as i32 {
                continue;
            }
            let adj = neighbours(i, w, n);
            for (k, &j) in adj.iter().enumerate() {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                let step = cost(i, j, k);
                if step <= 0 || d as i32 + step >= distance[j] {
                    continue;
                }
                next[j] = i as i32;
                root[j] = root[i];
                distance[j] = d as i32 + step;
                let at = (d as i32 + step) as usize;
                if buckets.len() <= at {
                    buckets.resize_with(at + 1, Vec::new);
                }
                buckets[at].push(j);
            }
        }
        d += 1;
    }
    Spread { next, root, distance }
}

const EDGE_POINTS: [[f64; 2]; 4] = [[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]];
fn at(s: &Sector, x: f64, y: f64) -> f64 {
    if s.wall {
        f64::from(s.level - 1) + (f64::from(s.offset) + f64::from(s.nx) * x + f64::from(s.ny) * y) / f64::from(s.depth)
    } else {
        f64::from(s.level)
    }
}

/// `makeWatershed`'s map.
#[derive(Clone, Debug)]
pub struct Watershed {
    pub w: usize,
    pub h: usize,
    pub bed: Vec<f32>,
    pub flat: Vec<u8>,
    pub water: Vec<u8>,
    pub flow: Vec<i32>,
    pub surface_current: Vec<u8>,
    pub basin_floor: Vec<u8>,
    pub sources: Vec<usize>,
    pub shelves: Shelves,
}

/// The stable comparator of a TS `sort((a, b) => x(a) - x(b))`: a NaN difference is a tie.
fn by_difference(d: f64) -> Ordering {
    if d < 0.0 {
        Ordering::Less
    } else if d > 0.0 {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// `makeWatershed(scene, tiles, seed, {riverWeight, seaWeight})`, `seed` already hashed.
pub fn make_watershed(scene: &Scene, tiles: &[[Sector; 4]], seed: u32, river_weight: f64, sea_weight: f64) -> Watershed {
    make_watershed_with(scene, tiles, seed, river_weight, sea_weight, None, false)
}

/// [`make_watershed`] with a world shape set by hand: the ocean comes in from
/// its sea sides only, and leaves its islands dry. With `waters` the world's own water rules apply
/// (see [`crate::Options::waters`]).
pub fn make_watershed_with(scene: &Scene, tiles: &[[Sector; 4]], seed: u32, river_weight: f64, sea_weight: f64, shape: Option<&crate::coast::Coast>, waters: bool) -> Watershed {
    let (w, h) = (scene.w, scene.h);
    let n = w * h;
    let hash = seed;
    let mut rng = Rng::new(hash_str_from("drainage", hash));
    let mut bed = vec![0f32; n];
    let mut flat = vec![0u8; n];
    let mut edges = vec![0f32; n * 4];
    let shelves = shelf_routes(scene, tiles);
    let mut protected_floor = shelves.mask.clone();
    for route in &shelves.routes {
        for end in [route.path[0], route.path[route.path.len() - 1]] {
            for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    set(&mut protected_floor, end as isize + w as isize * dy + dx, 1);
                }
            }
        }
    }
    let protected_floor = protected_floor;
    let mut cost = vec![0u8; n];
    let mut coast = vec![0f32; n];
    let mut boundary = Vec::new();
    for i in 0..n {
        let (x, y, s) = (i % w, i / w, &tiles[i]);
        bed[i] = at(&s[0], 0.5, 0.5) as f32;
        flat[i] = u8::from(s.iter().all(|p| !p.wall && f64::from(p.level) == f64::from(bed[i])));
        for k in 0..4 {
            edges[i * 4 + k] = at(&s[k], EDGE_POINTS[k][0], EDGE_POINTS[k][1]) as f32;
        }
        let (xf, yf) = (x as f64, y as f64);
        let v = yf / (1.max(h as i64 - 1)) as f64;
        let side = (x.min(w - 1 - x)) as f64 / w as f64;
        coast[i] = ((1.0 - v).min(0.29 + side).min(0.72 + v) + 0.42 * value_noise(hash ^ 137, xf / 27.0, yf / 27.0)) as f32;
        cost[i] = (4.0 + (31.0 * value_noise(hash ^ 149, xf / 12.0, yf / 12.0) + 11.0 * value_noise(hash ^ 337, xf / 4.0, yf / 4.0)).floor()) as u8;
        if flat[i] != 0 && protected_floor[i] == 0 && (x == 0 || y == 0 || x == w - 1 || y == h - 1) {
            boundary.push(i);
        }
    }
    if let Some(shape) = shape.filter(|_| sea_weight > 0.0) {
        let relief = shape.shore_heights(hash, w, h, |i| flat[i] != 0 && protected_floor[i] == 0 && bed[i] == 0.0);
        for i in 0..n {
            bed[i] += relief[i];
            for (k, j) in neighbours(i, w, n).into_iter().enumerate() {
                if j >= 0 { edges[4 * i + k] += 0.5 * (relief[i] + relief[j as usize]); }
            }
        }
    }
    let (bed, flat, edges, cost, coast) = (bed, flat, edges, cost, coast);
    // Descend both halves of a tile crossing, including a waterfall's face.
    let allowed = |i: usize, j: usize, k: usize| {
        protected_floor[i] == 0
            && protected_floor[j] == 0
            && bed[i] >= edges[4 * i + k]
            && edges[4 * i + k] >= bed[j]
            && (flat[i] != 0 && flat[j] != 0 || bed[i] > bed[j])
    };
    let mut water = vec![0u8; n];
    let mut terminals: Vec<usize> = Vec::new();
    let sum = |i: usize| f64::from(bed[i]) + f64::from(coast[i]);
    let low = boundary.iter().fold(-1isize, |p, &i| if p < 0 || sum(i) < sum(p as usize) { i as isize } else { p });
    if let Some(shape) = shape {
        if sea_weight > 0.0 {
            terminals = shape.flood(hash, w, h, &bed, &mut water, water::OCEAN);
        }
    } else if low >= 0 && sea_weight > 0.0 {
        let low = low as usize;
        let limit = f64::from(coast[low]) + 0.25 * sea_weight;
        let mut queue: Vec<usize> = boundary.iter().copied().filter(|&i| bed[i] == bed[low] && f64::from(coast[i]) <= limit).collect();
        for &i in &queue {
            water[i] = water::OCEAN;
        }
        let mut a = 0;
        while a < queue.len() {
            let i = queue[a];
            a += 1;
            terminals.push(i);
            for j in neighbours(i, w, n) {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if water[j] == 0 && protected_floor[j] == 0 && flat[j] != 0 && bed[j] == bed[low] && f64::from(coast[j]) <= limit {
                    water[j] = water::OCEAN;
                    queue.push(j);
                }
            }
        }
    }
    // Route the seeded springs to their initial pools and subsurface outlets.
    // Once their inflows are known, pond water occupies the enclosed floor.
    let mut basins: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut seen = vec![0u8; n];
    for i in 0..n {
        if flat[i] == 0 || protected_floor[i] != 0 || seen[i] != 0 {
            continue;
        }
        let mut plateau = vec![i];
        seen[i] = 1;
        let (mut drains, mut enclosed) = (false, true);
        let mut a = 0;
        while a < plateau.len() {
            let j = plateau[a];
            a += 1;
            if water[j] != 0 {
                drains = true;
            }
            for (k, to) in neighbours(j, w, n).into_iter().enumerate() {
                if to < 0 {
                    enclosed = false;
                    continue;
                }
                let to = to as usize;
                if protected_floor[to] != 0 && bed[to] <= bed[i] {
                    enclosed = false;
                }
                if !allowed(j, to, k) {
                    continue;
                }
                if flat[to] == 0 || bed[to] < bed[i] {
                    drains = true;
                    continue;
                }
                if seen[to] == 0 {
                    seen[to] = 1;
                    plateau.push(to);
                }
            }
        }
        if drains {
            continue;
        }
        let sink = plateau[rng.int(plateau.len())];
        let pond = plateau.len() >= 25 && rng.chance(0.8);
        water[sink] = if pond { water::POND } else { water::HOLE };
        terminals.push(sink);
        let size = plateau.len();
        if enclosed {
            basins.push((sink, plateau));
        }
        if !pond {
            continue;
        }
        let radius = 2.0 + rng.next() * libm::pow(size as f64, 0.27);
        let mut queue = vec![sink];
        let mut a = 0;
        while a < queue.len() {
            for j in neighbours(queue[a], w, n) {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if water[j] != 0 || protected_floor[j] != 0 || flat[j] == 0 || bed[j] != bed[sink] {
                    continue;
                }
                let (x, y) = ((j % w) as f64, (j / w) as f64);
                let r = radius * (0.68 + 0.65 * value_noise(hash ^ 17, x / 5.0, y / 5.0));
                if js_hypot(x - (sink % w) as f64, y - (sink / w) as f64) > r {
                    continue;
                }
                water[j] = water::POND;
                terminals.push(j);
                queue.push(j);
            }
            a += 1;
        }
    }
    let drainage = spread(w, n, &terminals, |i, j, k| if allowed(j, i, (k + 2) % 4) { i32::from(cost[j]) } else { 0 });
    let oceans: Vec<usize> = terminals.iter().copied().filter(|&i| water[i] == water::OCEAN).collect();
    let marine = spread(w, n, &oceans, |i, j, k| if water[j] == 0 && allowed(j, i, (k + 2) % 4) { i32::from(cost[j]) } else { 0 });
    let mut flow = vec![-1i32; n];
    let mut load = vec![0f32; n];
    let mut sources: Vec<usize> = Vec::new();
    let mut candidates: Vec<(usize, f64)> = Vec::new();
    let mut coastal: Vec<(usize, f64)> = Vec::new();
    for i in 0..n {
        if !(flat[i] != 0 && water[i] == 0 && drainage.root[i] >= 0) {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let margin = x.min(w - 1 - x).min(y).min(h - 1 - y);
        if margin < 3 {
            continue;
        }
        let spring = (0.52 + 0.8 * value_noise(hash ^ 449, x as f64 / 8.0, y as f64 / 8.0) + 0.22 * rng.next())
            * (0.8 + 0.22 * f64::from(bed[i]))
            * 1f64.min(0.48 + margin as f64 / 22.0);
        if drainage.distance[i] > 140 {
            candidates.push((i, spring * f64::from(drainage.distance[i]).sqrt()));
        }
        if marine.root[i] >= 0 && marine.distance[i] > 140 {
            coastal.push((i, spring * f64::from(marine.distance[i]).sqrt()));
        }
    }
    let count = js_round(n as f64 * river_weight / 3100.0);
    let spacing = 5f64.max((n as f64 / 1f64.max(count)).sqrt() * 0.49);
    let mut add_springs = |pool: &mut Vec<(usize, f64)>, forest: &Spread, limit: f64, water: &mut Vec<u8>, flow: &mut Vec<i32>| {
        pool.sort_by(|a, b| by_difference(b.1 - a.1));
        for &(i, _) in pool.iter() {
            if sources.len() as f64 >= limit {
                break;
            }
            if flow[i] >= 0
                || sources.iter().any(|&j| js_hypot((i % w) as f64 - (j % w) as f64, (i / w) as f64 - (j / w) as f64) < spacing)
            {
                continue;
            }
            let mut branch = Vec::new();
            let mut j = i;
            while water[j] == 0 {
                branch.push(j);
                j = forest.next[j] as usize;
            }
            // (the playground draws a course from 7 tiles on)
            if branch.len() < if waters { content::waters::COURSE_MIN_LENGTH } else { 7 } {
                continue;
            }
            sources.push(i);
            for &j in &branch {
                flow[j] = forest.next[j];
                water[j] = if flat[j] != 0 { water::RIVER } else { water::FALLS };
            }
            let mut steps = 0f64;
            let mut j = i;
            while flow[j] >= 0 {
                load[j] = (f64::from(load[j]) + (1.0 + 0.035 * steps)) as f32;
                steps += 1.0;
                j = flow[j] as usize;
            }
        }
    };
    add_springs(&mut coastal, &marine, (count * 0.4).ceil(), &mut water, &mut flow);
    add_springs(&mut candidates, &drainage, count, &mut water, &mut flow);
    let mut outlets = vec![false; n];
    for &j in &flow {
        if j >= 0 && water[j as usize] == water::HOLE {
            outlets[j as usize] = true;
        }
    }
    for &i in &terminals {
        if water[i] == water::HOLE && !outlets[i] {
            water[i] = water::DRY;
        }
    }
    let mut basin_floor = vec![0u8; n];
    for (sink, plateau) in &basins {
        if water[*sink] != water::POND && !(outlets[*sink] && plateau.len() >= 16) {
            continue;
        }
        for &i in plateau {
            water[i] = water::POND;
            flow[i] = -1;
            basin_floor[i] = 1;
        }
    }
    // Lakes at the courses' ends, standing water too small to be a lake, islands in lakes.
    if waters {
        let mut wt = super::lakes::Water { w, hash, bed: &bed, flat: &flat, protected: &protected_floor, water: &mut water, flow: &mut flow, basin_floor: &mut basin_floor };
        super::lakes::course_lakes(&mut wt, &mut rng, &mut sources);
        super::lakes::dry_pools(&mut wt);
        super::lakes::lake_islands(&mut wt, &mut rng);
    }
    // Grow real channel cells from the trunk. Every added bank cell points to
    // an already connected wet tile at its own elevation. Discharge at a
    // confluence can keep growing without a prescribed maximum river width.
    let channel_radius = |load: &[f32], i: usize| {
        (0.87 * f64::from(load[i]).sqrt() + value_noise(hash ^ 51, (i % w) as f64 / 9.0, (i / w) as f64 / 9.0) * 0.7).floor() as i64
    };
    // Take the centreline tangent before widening: bank links point sideways for drainage.
    // Includes one downstream step through a bend so nearby streaks turn together.
    let mut surface_current = vec![0u8; n];
    let mut queue: Vec<(usize, i64)> = Vec::new();
    for i in 0..n {
        if water[i] != water::RIVER {
            continue;
        }
        if let Ok(j) = usize::try_from(flow[i]) {
            let k = usize::try_from(flow[j]).unwrap_or(j);
            let dx = ((k % w) as i64 - (i % w) as i64).signum();
            let dy = ((k / w) as i64 - (i / w) as i64).signum();
            surface_current[i] = [[8, 1, 5], [4, 0, 2], [7, 3, 6]][(dy + 1) as usize][(dx + 1) as usize];
        }
        let radius = channel_radius(&load, i);
        queue.push((i, radius));
        let patch = value_noise(hash ^ 0x718, (i % w) as f64 / 9.0, (i / w) as f64 / 9.0);
        if patch > 0.81 {
            water[i] = water::ROCKS;
        } else if patch < 0.17 && f64::from(load[i]) > 1.2 {
            water[i] = water::RAPIDS;
        }
    }
    let mut a = 0;
    while a < queue.len() {
        let (i, left) = queue[a];
        a += 1;
        if left == 0 {
            continue;
        }
        for j in neighbours(i, w, n) {
            if j < 0 {
                continue;
            }
            let j = j as usize;
            if water[j] != 0 || protected_floor[j] != 0 || flat[j] == 0 || bed[i] != bed[j] {
                continue;
            }
            flow[j] = i as i32;
            water[j] = water[i];
            surface_current[j] = surface_current[i];
            queue.push((j, left - 1));
        }
    }
    // Project the same discharge width over the cliff. Work uphill from wet
    // receiving tiles to find outlets, then open lanes from the wetted lip.
    // This keeps the sheet continuous across stacked faces and lets a narrow
    // opening or a bend in the actual rock constrain it.
    let mut face = indexmap::IndexSet::new();
    for i in 0..n {
        if water[i] != water::FALLS {
            continue;
        }
        let (r, x, y) = (channel_radius(&load, i), (i % w) as i64, (i / w) as i64);
        for v in 0.max(y - r)..=(h as i64 - 1).min(y + r) {
            for u in 0.max(x - r)..=(w as i64 - 1).min(x + r) {
                let j = (v * w as i64 + u) as usize;
                if flat[j] == 0 {
                    face.insert(j);
                }
            }
        }
    }
    let mut exit = vec![-1i32; n];
    // A wall crossing strictly loses height, so every possible receiver has
    // already been considered when we reach the upstream cell.
    let mut ascending: Vec<usize> = face.into_iter().collect();
    ascending.sort_by(|&a, &b| by_difference(f64::from(bed[a]) - f64::from(bed[b])));
    for &i in &ascending {
        if water[i] == water::FALLS {
            exit[i] = flow[i];
            continue;
        }
        for (k, j) in neighbours(i, w, n).into_iter().enumerate() {
            if j < 0 {
                continue;
            }
            let j = j as usize;
            if !allowed(i, j, k) || !(flat[j] != 0 && water[j] != 0 || exit[j] >= 0) {
                continue;
            }
            if exit[i] < 0 || bed[j] < bed[exit[i] as usize] {
                exit[i] = j as i32;
            }
        }
    }
    for &i in &ascending {
        if exit[i] < 0 || water[i] == water::FALLS {
            continue;
        }
        for (k, lip) in neighbours(i, w, n).into_iter().enumerate() {
            if lip < 0 {
                continue;
            }
            let lip = lip as usize;
            if flat[lip] == 0 || water[lip] < water::RIVER || !allowed(lip, i, (k + 2) % 4) {
                continue;
            }
            // Preserve the main channel and give each bank tile one outlet.
            // (`bed[flow[lip]]` of a tile with no outlet is `undefined`, and the comparison false.)
            let lower = flow[lip] >= 0 && bed[flow[lip] as usize] < bed[lip];
            if load[lip] != 0.0 || lower {
                continue;
            }
            flow[lip] = i as i32;
            let mut j = i;
            while water[j] == 0 {
                water[j] = water::FALLS;
                flow[j] = exit[j];
                j = exit[j] as usize;
            }
        }
    }
    // Within the fall's width the whole face is fall, a diagonal or zigzag stretch of it included:
    // no bare rock stands between two lanes, or beside a lane under open water. A tile joins the fall
    // only falling the way a lane beside it falls, straight down its own face to the water below:
    // where its face runs another way (the bank of a fall that shifts sideways) it stays rock.
    let mut changed = waters;
    while changed {
        changed = false;
        // the dry face beside the falls, wherever the fall has spread to
        let beside_falls: Vec<usize> = (0..n)
            .filter(|&i| water[i] == water::DRY && flat[i] == 0 && neighbours(i, w, n).into_iter().any(|j| usize::try_from(j).is_ok_and(|j| water[j] == water::FALLS)))
            .collect();
        for i in beside_falls {
            if water[i] != water::DRY {
                continue;
            }
            let adj = neighbours(i, w, n).map(|j| usize::try_from(j).ok());
            let beside = adj.iter().flatten().filter(|&&j| water[j] == water::FALLS).count();
            let under_water = adj.iter().flatten().any(|&j| flat[j] != 0 && water[j] != water::DRY && water[j] != water::OCEAN && bed[j] > bed[i]);
            let joins = beside >= 2 || beside == 1 && under_water;
            // the ways the lanes beside it fall (a step of the index)
            let ways: Vec<isize> = adj.iter().flatten().filter(|&&j| water[j] == water::FALLS && flow[j] >= 0).map(|&j| flow[j] as isize - j as isize).collect();
            // straight down its face that way, onto the water at its foot or onto the fall below
            // it that falls the same way (a taller gap fills from its foot up)
            let lands = |t: usize, way: isize| {
                water[t] == water::FALLS && flow[t] as isize - t as isize == way || flat[t] != 0 && water[t] != water::DRY && water[t] != water::FALLS
            };
            let Some(next) = neighbours(i, w, n).into_iter().enumerate().find_map(|(k, t)| {
                let t = usize::try_from(t).ok()?;
                let way = t as isize - i as isize;
                // between a lane and water on its other side, across the way it falls (the foot
                // of a gap between two lanes, where the lower lane has already spread into a pool)
                let across = |side: usize| adj[side].is_some_and(|j| water[j] != water::DRY && water[j] != water::OCEAN);
                let flanked = across((k + 1) % 4) && across((k + 3) % 4);
                (allowed(i, t, k) && bed[t] < bed[i] && ways.contains(&way) && lands(t, way) && (joins || flanked)).then_some(t)
            }) else {
                continue;
            };
            water[i] = water::FALLS;
            flow[i] = next as i32;
            changed = true;
        }
    }
    let sources = sources.into_iter().filter(|&i| flow[i] >= 0).collect();
    Watershed { w, h, bed, flat, water, flow, surface_current, basin_floor, sources, shelves }
}
