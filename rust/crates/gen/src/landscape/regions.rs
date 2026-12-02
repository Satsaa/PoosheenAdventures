use super::{adjacent, level, Landscape, DRY, LAKE};
use pcore::rng::Rng;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// Every wet body and disconnected landmass gets its own ID. Extra dry
/// regions compete on travel cost over the frozen relief.
pub fn assign_regions(map: &Landscape, seed: u32, extra_land_regions: usize) -> Vec<u32> {
    let n = map.bed.len();
    let mut ids = vec![0; n];
    let mut land = Vec::new();
    let mut starts = Vec::new();
    let mut rng = Rng::new(seed);
    let mut id = 0;
    for i in 0..n {
        if ids[i] != 0 {
            continue;
        }
        id += 1;
        ids[i] = id;
        let mut todo = VecDeque::from([i]);
        let mut root = i;
        let mut count = 0;
        while let Some(t) = todo.pop_front() {
            if map.water[i] == DRY {
                land.push(t);
                count += 1;
                if rng.int(count) == 0 {
                    root = t;
                }
            }
            for j in adjacent(t, map.width, n) {
                if ids[j] == 0
                    && map.water[i] == map.water[j]
                    && (map.water[i] != LAKE || map.surface[i] == map.surface[j])
                {
                    ids[j] = id;
                    todo.push_back(j);
                }
            }
        }
        if count > 0 {
            starts.push((root, id));
        }
    }
    let additional = extra_land_regions.min(land.len().saturating_sub(starts.len()));
    let mut chosen = vec![false; n];
    for &(i, _) in &starts {
        chosen[i] = true;
    }
    for _ in 0..additional {
        let candidate = (0..48)
            .map(|_| land[rng.int(land.len())])
            .filter(|&p| !chosen[p])
            .max_by_key(|&p| {
                starts
                    .iter()
                    .map(|&(s, _)| {
                        let dx = (s % map.width).abs_diff(p % map.width);
                        let dy = (s / map.width).abs_diff(p / map.width);
                        dx * dx + dy * dy
                    })
                    .min()
                    .unwrap_or(0)
            });
        if let Some(p) = candidate {
            id += 1;
            starts.push((p, id));
            chosen[p] = true;
        }
    }
    let mut costs = vec![u32::MAX; n];
    let mut queue = BinaryHeap::new();
    for (p, id) in starts {
        ids[p] = id;
        costs[p] = 0;
        queue.push(Reverse((0, p)));
    }
    while let Some(Reverse((cost, i))) = queue.pop() {
        if cost != costs[i] {
            continue;
        }
        for j in adjacent(i, map.width, n).filter(|&j| map.water[j] == DRY) {
            let grade = u32::from(map.bed[i].abs_diff(map.bed[j]));
            let step =
                12 + grade / 5 + 12 * u32::from(level(map.bed[i]).abs_diff(level(map.bed[j])));
            if cost + step < costs[j] {
                costs[j] = cost + step;
                ids[j] = ids[i];
                queue.push(Reverse((costs[j], j)));
            }
        }
    }
    ids
}

/// Choose a biome using the distribution of existing elevations across its
/// entire footprint. Water regions are already classified by drainage.
pub fn region_biomes(
    map: &Landscape,
    ids: &[u32],
    seed: u32,
) -> Vec<Option<pcore::types::BiomeId>> {
    use content::BIOMES;
    let count = ids.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut scores = vec![vec![0u64; BIOMES.len()]; count];
    let mut sizes = vec![0u64; count];
    for (i, &id) in ids.iter().enumerate() {
        if map.water[i] != DRY {
            continue;
        }
        let r = id as usize;
        sizes[r] += 1;
        let h = level(map.bed[i]);
        for (score, biome) in scores[r].iter_mut().zip(BIOMES.iter()) {
            let mismatch = biome
                .elev
                .iter()
                .map(|&preferred| h.abs_diff(preferred as i8))
                .min()
                .unwrap();
            *score += u64::from(mismatch).pow(2);
        }
    }
    let mut rng = Rng::new(seed);
    scores
        .iter()
        .zip(sizes)
        .map(|(scores, n)| {
            if n == 0 {
                return None;
            }
            let best = (0..scores.len())
                .min_by_key(|&j| scores[j] * 100 / n + rng.int(35) as u64)
                .unwrap();
            Some(BIOMES[best].id)
        })
        .collect()
}
