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

/// `assignRegions(map, seed, {regions, beachWeight, marshWeight})`, `seed` already hashed. With the
/// world's own water rules (`waters`, see `Options::waters`) an island in a lake belongs to the land
/// around the lake: it joins the region of the nearest shore across the water, and so takes that
/// region's biome (the playground keeps every island a region of its own).
pub fn assign_regions(map: &Watershed, seed: u32, regions: usize, beach_weight: f64, marsh_weight: f64, waters: bool) -> Regions {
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
    let in_lakes = if waters { lake_islands(map) } else { Vec::new() };
    let mut island = vec![false; n];
    for &i in in_lakes.iter().flatten() {
        island[i] = true;
    }
    let mainland: Vec<usize> = land.iter().copied().filter(|&i| !island[i]).collect();
    let target = mainland.len().min((islands - in_lakes.len()).max(regions));
    let mut root = land_region_labels(map, &mainland, target, hash, &coast);
    let mut fresh = root.iter().copied().max().unwrap_or(-1);
    for cells in &in_lakes {
        let label = across(map, cells, &island).map_or_else(|| { fresh += 1; fresh }, |j| root[j]);
        for &i in cells {
            root[i] = label;
        }
    }
    let mut groups: IndexMap<i32, Vec<usize>> = IndexMap::new();
    for &i in &land {
        groups.entry(root[i]).or_default().push(i);
    }
    // Each region's weight for every biome, and its draw (an exponential race: the least roll wins).
    let mut weights: Vec<Vec<f64>> = Vec::with_capacity(groups.len());
    let mut rolls: Vec<Vec<f64>> = Vec::with_capacity(groups.len());
    for cells in groups.values() {
        let (mut z, mut grade, mut saline, mut humid, mut north) = (0f64, 0f64, 0f64, 0f64, 0f64);
        for &i in cells {
            z += f64::from(bed[i]);
            grade += f64::from(rough[i]);
            saline += libm::exp(-f64::from(coast[i]) / 7.0);
            humid += libm::exp(-f64::from(stream[i]) / 8.0);
            north += 1.0 - (i / w) as f64 / (1.max(h as i64 - 1)) as f64;
        }
        let count = cells.len() as f64;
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
        let weight: Vec<f64> = BIOMES
            .iter()
            .map(|b| {
                let gap = b.elev.iter().map(|e| (e - 1f64.max(z)).abs()).fold(f64::INFINITY, f64::min);
                fit(b.id) * libm::exp(-0.65 * gap * gap)
            })
            .collect();
        // The same random draw per biome keeps an increase in its frequency
        // monotone when comparing settings on the same geography.
        rolls.push(weight.iter().map(|&weight| -libm::log(1e-12f64.max(rng.next())) / weight).collect());
        weights.push(weight);
    }
    let mut touches: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
    for &i in &land {
        let a = groups.get_index_of(&root[i]).expect("a land tile's group");
        for j in neighbours(i, w, n) {
            if j >= 0 && water[j as usize] == 0 {
                let b = groups.get_index_of(&root[j as usize]).expect("a land tile's group");
                if a != b && !touches[a].contains(&b) {
                    touches[a].push(b);
                }
            }
        }
    }
    let chosen = balance(&weights, &rolls, &touches);
    for (g, cells) in groups.values().enumerate() {
        let b = &BIOMES[chosen[g]];
        let names = b.names.all();
        let r = list.len() as i32;
        list.push(Region { biome: Some(b.id), name: names[rng.int(names.len())].1.clone(), size: cells.len(), water: 0 });
        for &i in cells {
            id[i] = r;
        }
    }
    Regions { id: id.into_iter().map(|r| usize::try_from(r).expect("every tile has a region")).collect(), list }
}

/// The islands in lakes: each piece of land that standing water encloses on every side (no river,
/// no sea, no map edge), in tile order.
fn lake_islands(map: &Watershed) -> Vec<Vec<usize>> {
    let (w, n, water) = (map.w, map.w * map.h, &map.water);
    let mut seen = vec![false; n];
    let mut islands = Vec::new();
    for s in 0..n {
        if seen[s] || water[s] != water::DRY {
            continue;
        }
        let (mut cells, mut shut) = (vec![s], true);
        seen[s] = true;
        let mut k = 0;
        while k < cells.len() {
            for j in neighbours(cells[k], w, n) {
                if j < 0 {
                    shut = false;
                } else if water[j as usize] == water::DRY {
                    if !seen[j as usize] {
                        seen[j as usize] = true;
                        cells.push(j as usize);
                    }
                } else if water[j as usize] != water::POND {
                    shut = false;
                }
            }
            k += 1;
        }
        if shut {
            islands.push(cells);
        }
    }
    islands
}

/// The nearest land across the water from an island that is not itself an island in a lake: out
/// from its tiles, ring by ring.
fn across(map: &Watershed, cells: &[usize], island: &[bool]) -> Option<usize> {
    let (w, n, water) = (map.w, map.w * map.h, &map.water);
    let mut walk = IndexMap::<usize, ()>::new();
    for &i in cells {
        walk.insert(i, ());
    }
    let mut k = 0;
    while k < walk.len() {
        let (&i, _) = walk.get_index(k).expect("a tile in the walk");
        for j in neighbours(i, w, n) {
            if j < 0 || walk.contains_key(&(j as usize)) {
                continue;
            }
            let j = j as usize;
            if water[j] == water::DRY && !island[j] {
                return Some(j);
            }
            if water[j] != water::DRY {
                walk.insert(j, ());
            }
        }
        k += 1;
    }
    None
}

/// No biome takes more than a fifth of a world's land regions (two in a small world), so that after
/// the regions it cannot give up (high and steep, where nothing else fits) it holds about a quarter.
fn share_cap(regions: usize) -> usize {
    2.max(regions.div_ceil(5))
}

/// A biome may take a region its draw gave another only where it fits at least this well there (as
/// a share of the drawn biome's weight): a high steep region stays mountain, whatever the counts say.
const PLAUSIBLE: f64 = 0.12;

/// Each region's biome, as an index into `BIOMES`: its own draw (the least roll), then evened out
/// across the world. While a biome holds more than [`share_cap`] regions, the region of it that
/// another biome nearly won goes to that one (the move whose roll is the least worse, among biomes
/// that fit there and still have room). Then a biome the terrain supports somewhere but the draw
/// left out takes the region it fits best, from a biome that has others. A region beside one of
/// its own biome counts for a little less when choosing which to give up, so a larger area of one
/// biome holds together while a scattered patchwork evens out first.
pub(crate) fn balance(weights: &[Vec<f64>], rolls: &[Vec<f64>], touches: &[Vec<usize>]) -> Vec<usize> {
    let n = weights.len();
    let kinds = BIOMES.len();
    let least = |g: usize| (0..kinds).min_by(|&a, &b| rolls[g][a].total_cmp(&rolls[g][b])).expect("a biome to draw");
    let mut chosen: Vec<usize> = (0..n).map(least).collect();
    let cap = share_cap(n);
    let count = |chosen: &[usize], b: usize| chosen.iter().filter(|&&c| c == b).count();
    // the cost of moving region g from its biome to b: how much worse b's roll is (1 = as good)
    let fits = |g: usize, from: usize, b: usize| b != from && weights[g][b] > 0.0 && weights[g][b] >= PLAUSIBLE * weights[g][from];
    let cost = |chosen: &[usize], g: usize, b: usize| {
        let from = chosen[g];
        let together = touches[g].iter().filter(|&&o| chosen[o] == from).count();
        rolls[g][b] / rolls[g][from] * (1.0 + 0.5 * together as f64)
    };
    for _ in 0..n * kinds {
        let Some(over) = (0..kinds).filter(|&b| count(&chosen, b) > cap).max_by_key(|&b| count(&chosen, b)) else { break };
        let mut best: Option<(f64, usize, usize)> = None;
        for g in (0..n).filter(|&g| chosen[g] == over) {
            for b in (0..kinds).filter(|&b| fits(g, over, b) && count(&chosen, b) < cap) {
                let c = cost(&chosen, g, b);
                if best.is_none_or(|(bc, _, _)| c < bc) {
                    best = Some((c, g, b));
                }
            }
        }
        match best {
            Some((_, g, b)) => chosen[g] = b,
            None => break,
        }
    }
    for b in 0..kinds {
        if count(&chosen, b) > 0 {
            continue;
        }
        // (only where it fits as well as a quarter of the best there: supported, not forced)
        let best = (0..n)
            .filter(|&g| {
                let top = weights[g].iter().copied().fold(0.0, f64::max);
                count(&chosen, chosen[g]) >= 2 && fits(g, chosen[g], b) && weights[g][b] >= 0.25 * top
            })
            .min_by(|&x, &y| cost(&chosen, x, b).total_cmp(&cost(&chosen, y, b)));
        if let Some(g) = best {
            chosen[g] = b;
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_biome_takes_much_more_than_a_quarter() {
        // ten regions that all fit mountain best, and the others less but plausibly
        let kinds = BIOMES.len();
        let mountain = BIOMES.iter().position(|b| b.id == BiomeId::Mountain).unwrap();
        let weights: Vec<Vec<f64>> = (0..10).map(|_| (0..kinds).map(|b| if b == mountain { 3.0 } else { 1.0 }).collect()).collect();
        let rolls: Vec<Vec<f64>> = (0..10).map(|g| (0..kinds).map(|b| if b == mountain { 0.1 } else { 1.0 + (g * kinds + b) as f64 / 100.0 } ).collect()).collect();
        let touches = vec![Vec::new(); 10];
        let chosen = balance(&weights, &rolls, &touches);
        for b in 0..kinds {
            assert!(chosen.iter().filter(|&&c| c == b).count() <= share_cap(10), "{chosen:?}");
        }
        // a region where nothing else fits keeps its biome
        let lone: Vec<Vec<f64>> = (0..10).map(|_| (0..kinds).map(|b| if b == mountain { 3.0 } else { 0.01 }).collect()).collect();
        assert!(balance(&lone, &rolls, &touches).iter().all(|&c| c == mountain));
    }
}
