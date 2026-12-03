//! Port of `demo/src/terrain-playground/regions.js` (the region list; the page's colours and
//! labels stay with the page).
use super::land_regions::land_region_labels;
use super::neighbours;
use super::watershed::{water, Watershed, WATER_NAMES};
use content::biomes::BIOMES;
use indexmap::IndexMap;
use pcore::rng::{hash_str_from, value_noise, Rng};
use pcore::types::BiomeId;

/// One entry of `assignRegions`' list.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// `None` for a water body
    pub biome: Option<BiomeId>,
    pub name: String,
    pub size: usize,
    /// the water class (`water::*`, rivers and their kinds as `RIVER`), 0 for land
    pub water: u8,
}

/// `assignRegions`' result: the region of every tile and the regions.
#[derive(Clone, Debug, PartialEq)]
pub struct Regions {
    pub id: Vec<usize>,
    pub list: Vec<Region>,
}

fn distances(w: usize, n: usize, sources: &[usize]) -> Vec<u16> {
    let mut dist = vec![255u16; n];
    let mut queue = sources.to_vec();
    for &i in &queue {
        dist[i] = 0;
    }
    let mut p = 0;
    while p < queue.len() {
        let q = queue[p];
        for j in neighbours(q, w, n) {
            if j >= 0 && dist[j as usize] > dist[q] + 1 {
                dist[j as usize] = dist[q] + 1;
                queue.push(j as usize);
            }
        }
        p += 1;
    }
    dist
}

/// `assignRegions(map, seed, {regions, beachWeight, marshWeight})`, `seed` already hashed.
pub fn assign_regions(map: &Watershed, seed: u32, regions: usize, beach_weight: f64, marsh_weight: f64) -> Regions {
    let (w, h, water, bed) = (map.w, map.h, &map.water, &map.bed);
    let n = w * h;
    let hash = seed;
    let mut rng = Rng::new(hash_str_from("regions", hash));
    let (mut salt, mut fresh, mut land) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        if water[i] == 0 {
            land.push(i);
        } else if water[i] == water::OCEAN {
            salt.push(i);
        } else {
            fresh.push(i);
        }
    }
    let coast = distances(w, n, &salt);
    let stream = distances(w, n, &fresh);
    let mut rough = vec![0f32; n];
    for &i in &land {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let (mut hi, mut lo) = (f64::from(bed[i]), f64::from(bed[i]));
        for dy in [-4isize, 0, 4] {
            for dx in [-4isize, 0, 4] {
                let row = (h as isize - 1).min(0.max(y + dy)) as usize;
                let column = (w as isize - 1).min(0.max(x + dx)) as usize;
                let z = f64::from(bed[row * w + column]);
                hi = z.max(hi);
                lo = z.min(lo);
            }
        }
        rough[i] = (hi - lo) as f32;
    }
    // An island always gets a region. Each distinct standing-water body and
    // connected river network also has a footprint of its own.
    let mut id = vec![-1i32; n];
    let mut list: Vec<Region> = Vec::new();
    let mut seen = vec![0u8; n];
    let mut islands = 0usize;
    let water_class = |i: usize| if water[i] >= water::RIVER { water::RIVER } else { water[i] };
    for i in 0..n {
        if seen[i] != 0 {
            continue;
        }
        let kind = water_class(i);
        let mut cells = vec![i];
        seen[i] = 1;
        let mut k = 0;
        while k < cells.len() {
            for j in neighbours(cells[k], w, n) {
                if j >= 0 && seen[j as usize] == 0 && water_class(j as usize) == kind {
                    seen[j as usize] = 1;
                    cells.push(j as usize);
                }
            }
            k += 1;
        }
        if kind == 0 {
            islands += 1;
            continue;
        }
        let r = list.len() as i32;
        list.push(Region { biome: None, name: WATER_NAMES[usize::from(kind)].to_string(), size: cells.len(), water: kind });
        for j in cells {
            id[j] = r;
        }
    }
    let target = land.len().min(islands.max(regions));
    let root = land_region_labels(map, &land, target, hash, &coast);
    let mut groups: IndexMap<i32, Vec<usize>> = IndexMap::new();
    for &i in &land {
        groups.entry(root[i]).or_default().push(i);
    }
    for cells in groups.values() {
        let (mut z, mut grade, mut saline, mut humid, mut north) = (0f64, 0f64, 0f64, 0f64, 0f64);
        for &i in cells {
            z += f64::from(bed[i]);
            grade += f64::from(rough[i]);
            saline += libm::exp(-f64::from(coast[i]) / 7.0);
            humid += libm::exp(-f64::from(stream[i]) / 8.0);
            north += 1.0 - (i / w) as f64 / (1.max(h as i64 - 1)) as f64;
        }
        let size = cells.len();
        let count = size as f64;
        z /= count;
        grade /= count;
        saline /= count;
        humid /= count;
        north /= count;
        let climate = value_noise(hash ^ 238, (cells[0] % w) as f64 / 30.0, (cells[0] / w) as f64 / 30.0);
        let fit = |biome: BiomeId| match biome {
            BiomeId::Plains => 1.75 / (1.0 + 0.85 * grade),
            BiomeId::Forest => 0.65 + 1.6 * humid + climate,
            BiomeId::Desert => (0.55 + 1.65 * (1.0 - climate)) * (1.0 - humid) * (1.0 - 0.55 * north) / (1.0 + grade * 0.4),
            BiomeId::Snow => 0.08 + 0.36 * z * north * north,
            BiomeId::Mountain => 0.13 + 0.29 * z + 0.54 * grade,
            BiomeId::Badlands => 0.12 + 0.76 * grade * (1.0 - humid) * (1.3 - climate),
            BiomeId::Beach => {
                if saline > 0.065 {
                    beach_weight * 6.0 * saline / (1.0 + 0.8 * grade)
                } else {
                    0.0
                }
            }
            BiomeId::Lake => {
                if humid > 0.12 {
                    marsh_weight * 7.0 * humid / (1.0 + 2.0 * grade + 0f64.max(z - 1.0))
                } else {
                    0.0
                }
            }
            // `fit[b.id]` is undefined: the TS's draw would fail on the NaN that follows
            other => panic!("no fit for the biome {other:?}"),
        };
        let weights: Vec<f64> = BIOMES
            .iter()
            .map(|b| {
                let gap = b.elev.iter().map(|e| (e - 1f64.max(z)).abs()).fold(f64::INFINITY, f64::min);
                fit(b.id) * libm::exp(-0.65 * gap * gap)
            })
            .collect();
        // The same random draw per biome keeps an increase in its frequency
        // monotone when comparing settings on the same geography.
        let rolls: Vec<f64> = weights.iter().map(|&weight| -libm::log(1e-12f64.max(rng.next())) / weight).collect();
        let least = rolls.iter().copied().fold(f64::INFINITY, f64::min);
        let b = &BIOMES[rolls.iter().position(|&r| r == least).expect("a biome draw is a number")];
        let r = list.len() as i32;
        list.push(Region { biome: Some(b.id), name: b.name[rng.int(b.name.len())].to_string(), size, water: 0 });
        for &i in cells {
            id[i] = r;
        }
    }
    Regions { id: id.into_iter().map(|r| usize::try_from(r).expect("every tile has a region")).collect(), list }
}
