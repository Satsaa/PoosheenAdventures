//! Port of `demo/src/terrain-playground/land-regions.js`.
use super::watershed::{spread, Watershed};
use super::{js_round, neighbours, set, to_u8};
use indexmap::IndexMap;
use pcore::rng::value_noise;

/// Start from physical floors. A river, an ocean or a change of storey ends a floor.
fn collect_floors(map: &Watershed, land: &[usize], label: &mut [i32], shore: Option<&[u8]>) -> Vec<Vec<usize>> {
    let (w, bed, flat, water) = (map.w, &map.bed, &map.flat, &map.water);
    let n = label.len();
    let mut floors = Vec::new();
    for &start in land {
        if flat[start] == 0 || label[start] >= 0 {
            continue;
        }
        let mut floor = vec![start];
        let id = floors.len() as i32;
        label[start] = id;
        let mut k = 0;
        while k < floor.len() {
            for j in neighbours(floor[k], w, n) {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if label[j] < 0 && water[j] == 0 && flat[j] != 0 && bed[j] == bed[start] && shore.is_none_or(|s| s[j] == s[start]) {
                    label[j] = id;
                    floor.push(j);
                }
            }
            k += 1;
        }
        floors.push(floor);
    }
    floors
}

/// A broad low shore can support its own habitat. Only separate connected
/// strands of useful size, with enough inland floor left behind.
fn shore_bands(map: &Watershed, floors: &[Vec<usize>], coast: &[u16], shelves: &[u8], area: f64) -> Vec<u8> {
    let n = coast.len();
    let mut band = vec![0u8; n];
    let least = 24f64.max(0.04 * area);
    for floor in floors {
        if (floor.len() as f64) < 2.0 * least {
            continue;
        }
        let coastal: Vec<usize> = floor.iter().copied().filter(|&i| coast[i] <= 4 && shelves[i] == 0).collect();
        if (coastal.len() as f64) < least || ((floor.len() - coastal.len()) as f64) < least || !coastal.iter().any(|&i| coast[i] == 1) {
            continue;
        }
        for &i in &coastal {
            band[i] = 2;
        }
        for &i in &coastal {
            if band[i] != 2 {
                continue;
            }
            let mut cells = vec![i];
            band[i] = 1;
            let mut k = 0;
            while k < cells.len() {
                for j in neighbours(cells[k], map.w, n) {
                    if j >= 0 && band[j as usize] == 2 {
                        band[j as usize] = 1;
                        cells.push(j as usize);
                    }
                }
                k += 1;
            }
            if (cells.len() as f64) < least || !cells.iter().any(|&j| coast[j] == 1) {
                for j in cells {
                    band[j] = 0;
                }
            }
        }
    }
    band
}

/// The shelf routes and their landings, and the connected passages they make.
struct Passages {
    marked: Vec<u8>,
    part: Vec<i32>,
    cells: Vec<Vec<usize>>,
}

fn shelf_passages(map: &Watershed) -> Passages {
    let (w, shelves) = (map.w, &map.shelves);
    let n = map.water.len();
    let mut marked = shelves.mask.clone();
    for route in &shelves.routes {
        for end in [route.path[0], route.path[route.path.len() - 1]] {
            for y in -2isize..=2 {
                for x in -2isize..=2 {
                    set(&mut marked, end as isize + y * w as isize + x, 1);
                }
            }
        }
    }
    let mut part = vec![-1i32; n];
    let mut cells: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        if marked[i] == 0 || part[i] >= 0 {
            continue;
        }
        let mut passage = vec![i];
        let id = cells.len() as i32;
        part[i] = id;
        let mut k = 0;
        while k < passage.len() {
            for j in neighbours(passage[k], w, n) {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if marked[j] != 0 && part[j] < 0 && map.bed[j] == map.bed[i] {
                    passage.push(j);
                    part[j] = id;
                }
            }
            k += 1;
        }
        cells.push(passage);
    }
    Passages { marked, part, cells }
}

/// The incremental geodesic Voronoi of `splitFloors`: its marks are kept from one seed to the next.
struct Voronoi<'a> {
    w: usize,
    label: &'a [i32],
    cost: &'a [u8],
    passages: &'a Passages,
    distance: Vec<i32>,
    owner: Vec<i32>,
    passage_cost: Vec<i32>,
}

impl Voronoi<'_> {
    /// Incremental geodesic Voronoi on one floor. A new seed only traverses
    /// cells it can reach sooner. A traversable shelf and its two landings
    /// have one owner, even when the narrow passage links two broad plains.
    fn grow_from(&mut self, seed: usize, id: i32, f: i32) {
        let n = self.label.len();
        let mut buckets: Vec<Vec<usize>> = vec![vec![seed]];
        let visit = |distance: &mut [i32], owner: &mut [i32], buckets: &mut Vec<Vec<usize>>, i: usize, d: i32| {
            if d >= distance[i] {
                return;
            }
            distance[i] = d;
            owner[i] = id;
            let d = d as usize;
            if buckets.len() <= d {
                buckets.resize_with(d + 1, Vec::new);
            }
            buckets[d].push(i);
        };
        self.distance[seed] = 0;
        self.owner[seed] = id;
        let mut d = 0usize;
        while d < buckets.len() {
            // a passage joins the bucket being read
            let mut k = 0;
            while k < buckets[d].len() {
                let i = buckets[d][k];
                k += 1;
                if self.distance[i] != d as i32 {
                    continue;
                }
                let part = self.passages.part[i];
                if part >= 0 && (d as i32) < self.passage_cost[part as usize] {
                    self.passage_cost[part as usize] = d as i32;
                    for &j in &self.passages.cells[part as usize] {
                        visit(&mut self.distance, &mut self.owner, &mut buckets, j, d as i32);
                    }
                }
                for j in neighbours(i, self.w, n) {
                    if j >= 0 && self.label[j as usize] == f {
                        let j = j as usize;
                        visit(&mut self.distance, &mut self.owner, &mut buckets, j, d as i32 + i32::from(self.cost[j]));
                    }
                }
            }
            d += 1;
        }
    }
}

fn split_floors(w: usize, floors: &[Vec<usize>], label: &mut [i32], target: usize, area: f64, hash: u32, passages: &Passages) -> usize {
    let n = label.len();
    let mut clearance = vec![0u16; n];
    let mut cost = vec![0u8; n];
    let mut pieces: Vec<usize> =
        floors.iter().map(|f| if (f.len() as f64) < 1.5 * area { 1 } else { js_round(f.len() as f64 / area) as usize }).collect();
    // Leave enough sizeable pieces to absorb adjoining slivers in the merge.
    let mut viable: usize = pieces.iter().enumerate().map(|(f, &k)| if floors[f].len() as f64 >= 0.15 * area { k } else { 0 }).sum();
    while viable < target {
        let mut best: Option<usize> = None;
        for f in 0..floors.len() {
            if pieces[f] >= floors[f].len() {
                continue;
            }
            if best.is_none_or(|b| floors[f].len() as f64 / pieces[f] as f64 > floors[b].len() as f64 / pieces[b] as f64) {
                best = Some(f);
            }
        }
        let Some(best) = best else { break };
        pieces[best] += 1;
        viable += 1;
    }

    let mut distance = vec![0x7fffffffi32; n];
    let mut owner = vec![0i32; n];
    let mut passage_cost = vec![0x7fffffffi32; passages.cells.len()];
    let mut next = floors.len();
    for (f, floor) in floors.iter().enumerate() {
        if pieces[f] == 1 {
            continue;
        }
        let fi = f as i32;
        let mut rim: Vec<usize> =
            floor.iter().copied().filter(|&i| neighbours(i, w, n).iter().any(|&j| j < 0 || label[j as usize] != fi)).collect();
        for &i in &rim {
            clearance[i] = 1;
        }
        let mut k = 0;
        while k < rim.len() {
            for j in neighbours(rim[k], w, n) {
                if j >= 0 && label[j as usize] == fi && clearance[j as usize] == 0 {
                    clearance[j as usize] = clearance[rim[k]].wrapping_add(1); // (a Uint16Array wraps)
                    rim.push(j as usize);
                }
            }
            k += 1;
        }
        for &i in floor {
            // (a cell with no clearance would cost `2 + Infinity`, stored as 0)
            cost[i] = to_u8(
                2.0 + (12.0 / f64::from(clearance[i])).ceil()
                    + (3.0 * value_noise(hash ^ 153, (i % w) as f64 / 6.0, (i / w) as f64 / 6.0)).floor(),
            );
        }
        let mut seed = floor[1..].iter().fold(floor[0], |best, &i| if clearance[i] > clearance[best] { i } else { best });
        let mut voronoi = Voronoi {
            w,
            label,
            cost: &cost,
            passages,
            distance: std::mem::take(&mut distance),
            owner: std::mem::take(&mut owner),
            passage_cost: std::mem::take(&mut passage_cost),
        };
        voronoi.grow_from(seed, fi, fi);
        for _ in 1..pieces[f] {
            let mut score = 0f64;
            let mut found = None;
            for &i in floor {
                let separation = f64::from(voronoi.distance[i]) * f64::from(clearance[i]).sqrt();
                if separation > score {
                    found = Some(i);
                    score = separation;
                }
            }
            let Some(found) = found else { break };
            seed = found;
            voronoi.grow_from(seed, next as i32, fi);
            next += 1;
        }
        (distance, owner, passage_cost) = (voronoi.distance, voronoi.owner, voronoi.passage_cost);
        for &i in floor {
            label[i] = owner[i];
        }
    }
    next
}

fn attach_cliffs(map: &Watershed, land: &[usize], label: &mut [i32], mut next: usize) -> usize {
    let (w, bed, flat, water) = (map.w, &map.bed, &map.flat, &map.water);
    let n = label.len();
    // Propagate from the lip down the face more cheaply than from its foot up.
    let floor: Vec<usize> = land.iter().copied().filter(|&i| label[i] >= 0).collect();
    let root = spread(w, n, &floor, |i, j, _| if water[j] != 0 || flat[j] != 0 { 0 } else if bed[j] <= bed[i] { 1 } else { 4 }).root;
    for &i in land {
        if label[i] < 0 && root[i] >= 0 {
            label[i] = label[root[i] as usize];
        }
    }
    // A dry outcrop surrounded by water can consist entirely of wall tiles.
    for &i in land {
        if label[i] >= 0 {
            continue;
        }
        let mut cells = vec![i];
        label[i] = next as i32;
        let mut k = 0;
        while k < cells.len() {
            for j in neighbours(cells[k], w, n) {
                if j >= 0 && label[j as usize] < 0 && water[j as usize] == 0 {
                    label[j as usize] = next as i32;
                    cells.push(j as usize);
                }
            }
            k += 1;
        }
        next += 1;
    }
    next
}

struct Group {
    parent: usize,
    size: usize,
    height: f64,
    saline: f64,
    /// the neighbouring groups and the length of the boundary with each, in the TS `Map`'s order
    links: IndexMap<usize, usize>,
}

fn merge_neighbours(map: &Watershed, land: &[usize], label: &mut [i32], count: usize, target: usize, area: f64, coast: &[u16]) {
    let (w, bed, water) = (map.w, &map.bed, &map.water);
    let n = label.len();
    let mut groups: Vec<Group> =
        (0..count).map(|id| Group { parent: id, size: 0, height: 0.0, saline: 0.0, links: IndexMap::new() }).collect();
    for &i in land {
        let a = label[i] as usize;
        let group = &mut groups[a];
        group.size += 1;
        group.height += f64::from(bed[i]);
        group.saline += libm::exp(-f64::from(coast[i]) / 7.0);
        for j in [if i % w < w - 1 { i as isize + 1 } else { -1 }, (i + w) as isize] {
            if j < 0 || j as usize >= n || water[j as usize] != 0 || a as i32 == label[j as usize] {
                continue;
            }
            let b = label[j as usize] as usize;
            *groups[a].links.entry(b).or_insert(0) += 1;
            *groups[b].links.entry(a).or_insert(0) += 1;
        }
    }
    for g in &mut groups {
        g.height /= g.size as f64;
        g.saline /= g.size as f64;
    }
    let mut live = count;
    while live > target {
        let (mut best, mut left, mut right) = (f64::INFINITY, None, 0);
        for (a, g) in groups.iter().enumerate() {
            if g.parent != a {
                continue;
            }
            for (&b, &length) in &g.links {
                if b < a {
                    continue;
                }
                let h = &groups[b];
                let (small, total) = (g.size.min(h.size) as f64, (g.size + h.size) as f64);
                // A broad shared boundary at similar elevation is easy to erase.
                let contact = 0.05f64.max(1f64.min(length as f64 / (2.0 * small.sqrt())));
                let size_penalty = (if total > 2.2 * area { 4.0 } else { 1.0 }) * (if small < 0.15 * area { 0.02 } else { 1.0 });
                let score = (total / area) * size_penalty * (1.0 + 1.5 * (g.height - h.height).abs() + 3.0 * (g.saline - h.saline).abs()) / contact;
                if score < best {
                    best = score;
                    left = Some(a);
                    right = b;
                }
            }
        }
        let Some(left) = left else { break };
        let size = groups[left].size + groups[right].size;
        let (keep, other) = (&groups[left], &groups[right]);
        let height = (keep.height * keep.size as f64 + other.height * other.size as f64) / size as f64;
        let saline = (keep.saline * keep.size as f64 + other.saline * other.size as f64) / size as f64;
        let keep = &mut groups[left];
        keep.height = height;
        keep.saline = saline;
        keep.size = size;
        groups[right].parent = left;
        groups[left].links.shift_remove(&right);
        let others: Vec<(usize, usize)> = groups[right].links.iter().map(|(&j, &length)| (j, length)).collect();
        for (j, length) in others {
            if j == left {
                continue;
            }
            let shared = groups[left].links.get(&j).copied().unwrap_or(0) + length;
            groups[left].links.insert(j, shared);
            groups[j].links.shift_remove(&right);
            groups[j].links.insert(left, shared);
        }
        groups[right].links.clear();
        live -= 1;
    }
    for &i in land {
        let mut a = label[i] as usize;
        while groups[a].parent != a {
            a = groups[a].parent;
        }
        label[i] = a as i32;
    }
}

/// `landRegionLabels(map, land, target, hash, coast)`: the land region of every land tile (-1 elsewhere).
pub fn land_region_labels(map: &Watershed, land: &[usize], target: usize, hash: u32, coast: &[u16]) -> Vec<i32> {
    let mut label = vec![-1i32; map.water.len()];
    if land.is_empty() {
        return label;
    }
    let area = land.len() as f64 / target as f64;
    let passages = shelf_passages(map);
    let mut floors = collect_floors(map, land, &mut label, None);
    let shore = shore_bands(map, &floors, coast, &passages.marked, area);
    if shore.contains(&1) {
        label.fill(-1);
        floors = collect_floors(map, land, &mut label, Some(&shore));
    }
    let pieces = split_floors(map.w, &floors, &mut label, target, area, hash, &passages);
    let count = attach_cliffs(map, land, &mut label, pieces);
    merge_neighbours(map, land, &mut label, count, target, area, coast);
    label
}
