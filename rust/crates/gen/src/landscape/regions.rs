use super::{adjacent, level, Landscape, DRY, LAKE, OCEAN, RIVER};
use content::BIOMES;
use pcore::rng::{child_seed, Rng};
use pcore::types::BiomeId;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

#[derive(Clone, Copy)]
struct Site {
    z: f64,
    relief: f64,
    coast: f64,
    freshwater: f64,
    north: f64,
}

fn water_distance(map: &Landscape, source: impl Fn(u8) -> bool) -> Vec<u8> {
    let mut distance = vec![24; map.bed.len()];
    let mut queue = VecDeque::new();
    for (i, &kind) in map.water.iter().enumerate() {
        if source(kind) {
            distance[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        for j in adjacent(i, map.width, distance.len()) {
            if distance[j] > distance[i] + 1 {
                distance[j] = distance[i] + 1;
                queue.push_back(j);
            }
        }
    }
    distance
}

fn terrain_sites(map: &Landscape) -> Vec<Site> {
    let salt = water_distance(map, |k| k == OCEAN);
    let fresh = water_distance(map, |k| k == LAKE || k == RIVER);
    (0..map.bed.len())
        .map(|i| {
            let (x, y) = (i % map.width, i / map.width);
            let mut heights = [0i16; 9];
            let mut samples = heights.iter_mut();
            for dy in [-4isize, 0, 4] {
                for dx in [-4isize, 0, 4] {
                    let xx = x.saturating_add_signed(dx).min(map.width - 1);
                    let yy = y.saturating_add_signed(dy).min(map.height - 1);
                    let z = map.surface[yy * map.width + xx];
                    *samples.next().unwrap() = z;
                }
            }
            heights.sort_unstable();
            Site {
                z: f64::from(map.bed[i]) / 256.0,
                relief: f64::from(heights[7] - heights[1]) / 256.0,
                coast: f64::from(salt[i]),
                freshwater: f64::from(fresh[i]),
                north: 1.0 - y as f64 / (map.height - 1) as f64,
            }
        })
        .collect()
}

impl Site {
    fn difference(self, other: Self) -> f64 {
        (self.z - other.z).abs() * 1.7
            + (self.relief - other.relief).abs().min(3.0)
            + (self.coast.min(12.0) - other.coast.min(12.0)).abs() * 0.11
            + (self.freshwater.min(10.0) - other.freshwater.min(10.0)).abs() * 0.09
    }
    fn score(self, biome: &content::biomes::Biome) -> f64 {
        let Site {
            z,
            relief,
            coast,
            freshwater,
            north,
        } = self;
        let tier = z.ceil() as i8;
        let gap = biome
            .elev
            .iter()
            .map(|&v| tier.abs_diff(v as i8))
            .min()
            .unwrap();
        let rough = relief.min(3.0);
        let wet = (1.0 - freshwater / 13.0).max(0.0);
        let sea = (1.0 - coast / 10.0).max(0.0);
        let fit = match biome.id {
            BiomeId::Lake => {
                0.55 * rough
                    + 2.1 * (rough - 0.42).max(0.0)
                    + 2.1 * (freshwater / 16.0).min(1.0).powi(2)
                    + 1.6 * (z - 0.92).max(0.0)
                    + 0.28 * sea
            }
            BiomeId::Beach => 0.32 * coast + 1.25 * rough + 0.9 * wet,
            BiomeId::Plains => 1.05 + 0.85 * rough + 0.6 * wet,
            BiomeId::Forest => 0.76 + (rough - 0.65).abs() * 0.70 + 0.68 * (1.0 - wet) + 0.5 * sea,
            BiomeId::Desert => 0.62 + 1.45 * wet + 0.8 * sea + 1.15 * north + 0.45 * rough,
            BiomeId::Badlands => 0.6 + 1.3 * (1.1 - rough).max(0.0) + 0.9 * wet + 0.65 * north,
            BiomeId::Snow => 0.60 + 1.65 * (1.0 - north) + 0.48 * (4.4 - z).max(0.0),
            BiomeId::Mountain => 0.68 + 0.65 * (1.25 - rough).max(0.0) + 0.5 * (3.3 - z).max(0.0),
            _ => unreachable!("only selectable overworld biomes have habitat scores"),
        };
        fit + 1.3 * f64::from(gap).powi(2)
    }
}

/// Relative frequency of land-region biomes among suitable footprints.
#[derive(Clone, Copy)]
pub struct BiomeFrequency {
    pub beach: f64,
    pub marsh: f64,
}
impl Default for BiomeFrequency {
    fn default() -> Self {
        Self {
            beach: 2.0,
            marsh: 0.5,
        }
    }
}

/// Compute site conditions once for both the growth fronts and biome selection.
pub fn place_regions(map: &Landscape, seed: u32, extra: usize) -> (Vec<u32>, Vec<Option<BiomeId>>) {
    place_regions_with_frequency(map, seed, extra, BiomeFrequency::default())
}

pub fn place_regions_with_frequency(
    map: &Landscape,
    seed: u32,
    extra: usize,
    frequency: BiomeFrequency,
) -> (Vec<u32>, Vec<Option<BiomeId>>) {
    let sites = terrain_sites(map);
    let ids = grow_regions(map, seed, extra, &sites);
    let biomes = choose_biomes(map, &ids, seed, &sites, frequency);
    (ids, biomes)
}

/// Every wet body and disconnected landmass gets its own ID. Extra dry
/// regions compete on travel cost over the frozen relief.
pub fn assign_regions(map: &Landscape, seed: u32, extra_land_regions: usize) -> Vec<u32> {
    grow_regions(map, seed, extra_land_regions, &terrain_sites(map))
}

fn grow_regions(map: &Landscape, seed: u32, extra_land_regions: usize, sites: &[Site]) -> Vec<u32> {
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
    // Find contiguous habitat patches before filling the spare seed budget.
    // A broad wet floodplain or beach can then claim a region even when it
    // lies close to a seed on a completely different kind of hillside.
    let mut habitat = vec![usize::MAX; n];
    for &i in &land {
        habitat[i] = (0..BIOMES.len())
            .min_by_key(|&b| (sites[i].score(&BIOMES[b]) * 100.0) as u32)
            .unwrap();
    }
    let mut visited = vec![false; n];
    let mut patches = Vec::new();
    for &i in &land {
        if visited[i] {
            continue;
        }
        let mut todo = vec![i];
        visited[i] = true;
        let mut size = 0;
        let mut root = i;
        let mut seeded = false;
        while let Some(t) = todo.pop() {
            size += 1;
            seeded |= chosen[t];
            if rng.int(size) == 0 {
                root = t;
            }
            for j in adjacent(t, map.width, n) {
                if !visited[j] && habitat[j] == habitat[i] {
                    visited[j] = true;
                    todo.push(j);
                }
            }
        }
        if !seeded && size >= 32 {
            patches.push((size, root));
        }
    }
    patches.sort_unstable_by_key(|&(size, _)| Reverse(size));
    let mut sampled = vec![false; BIOMES.len()];
    let mut habitat_seeds = 0;
    for (_, p) in patches {
        if habitat_seeds >= additional.div_ceil(2) {
            break;
        }
        if sampled[habitat[p]] {
            continue;
        }
        id += 1;
        starts.push((p, id));
        chosen[p] = true;
        sampled[habitat[p]] = true;
        habitat_seeds += 1;
    }
    for _ in habitat_seeds..additional {
        let candidate = (0..48)
            .map(|_| land[rng.int(land.len())])
            .filter(|&p| !chosen[p])
            .max_by_key(|&p| {
                starts
                    .iter()
                    .map(|&(s, _)| {
                        let dx = (s % map.width).abs_diff(p % map.width);
                        let dy = (s / map.width).abs_diff(p / map.width);
                        // Give different landforms room for their own seed.
                        let difference = sites[p].difference(sites[s]).min(5.0);
                        ((dx * dx + dy * dy) as f64 * (1.0 + 0.65 * difference)) as usize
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
    let mut origins = vec![0; id as usize + 1];
    for (p, id) in starts {
        origins[id as usize] = p;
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
            let origin = origins[ids[i] as usize];
            let habitat_cost = (sites[j].score(&BIOMES[habitat[origin]])
                - sites[j].score(&BIOMES[habitat[j]]))
            .max(0.0);
            let step = 10
                + grade / 3
                + 22 * u32::from(level(map.bed[i]).abs_diff(level(map.bed[j])))
                + (9.0 * sites[j].difference(sites[origin]) + 27.0 * habitat_cost) as u32;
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
    choose_biomes(
        map,
        ids,
        seed,
        &terrain_sites(map),
        BiomeFrequency::default(),
    )
}

fn choose_biomes(
    map: &Landscape,
    ids: &[u32],
    seed: u32,
    sites: &[Site],
    frequency: BiomeFrequency,
) -> Vec<Option<BiomeId>> {
    let count = ids.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut scores = vec![vec![0u64; BIOMES.len()]; count];
    let mut sizes = vec![0u64; count];
    for (i, &id) in ids.iter().enumerate() {
        if map.water[i] != DRY {
            continue;
        }
        let r = id as usize;
        sizes[r] += 1;
        for (score, biome) in scores[r].iter_mut().zip(BIOMES.iter()) {
            *score += (sites[i].score(biome) * 100.0).round() as u64;
        }
    }
    // Below 1× a region admits that biome with the specified probability.
    // Above 1× it admits progressively closer runners-up on suitable terrain.
    let mut frequency_rng = Rng::new(child_seed(seed, "biome frequency"));
    let mut rng = Rng::new(seed);
    scores
        .iter()
        .zip(sizes)
        .map(|(scores, n)| {
            if n == 0 {
                return None;
            }
            let best = (0..scores.len())
                .min_by_key(|&j| {
                    let score = (scores[j] / n) as i64 + rng.int(20) as i64;
                    let (weight, bonus) = match BIOMES[j].id {
                        BiomeId::Beach => (frequency.beach, 18.0),
                        BiomeId::Lake => (frequency.marsh, 40.0),
                        _ => return score,
                    };
                    if frequency_rng.next() >= weight {
                        return i64::MAX;
                    }
                    score - (bonus * weight.clamp(1.0, 4.0).log2()).round() as i64
                })
                .unwrap();
            Some(BIOMES[best].id)
        })
        .collect()
}
