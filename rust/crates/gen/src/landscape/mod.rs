//! Tile-scale topography and surface drainage. Region assignment is a separate
//! read-only operation. Heights use 256 units per terrain level, with sea at zero.
pub mod castle;
pub(crate) mod cascades;
mod drainage;
pub mod native;
pub(crate) mod playable;
mod regions;
mod shelves;
mod terraces;
pub use playable::{cave_floor_under, playable_bed};

/// The overworld region pairs (lower index first) that the landscape of the world generated from
/// `seed` joins by a tunnel whatever the settings ask for: regions that barely touch, separate
/// landmasses, and a thin region kept for the requested count.
pub fn needed_tunnels(seed: &str, s: &pcore::settings::GenSettings) -> std::collections::HashSet<(usize, usize)> {
    playable::PlayableTerrain::new(pcore::rng::hash_str(seed), s).tunnels
}
pub use shelves::walkable_shelves;

use pcore::rng::{child_seed, value_noise, Rng};

pub use regions::{
    assign_regions, place_regions, place_regions_with_frequency, region_biomes, BiomeFrequency,
};
pub const DRY: u8 = 0;
pub const OCEAN: u8 = 1;
pub const LAKE: u8 = 2;
pub const RIVER: u8 = 3;

pub struct Landscape {
    pub width: usize,
    pub height: usize,
    pub bed: Vec<i16>,
    pub water: Vec<u8>,
    pub surface: Vec<i16>,
    pub downstream: Vec<Option<usize>>,
    pub catchment: Vec<u32>,
}

pub(super) fn adjacent(i: usize, w: usize, n: usize) -> impl Iterator<Item = usize> + Clone {
    [
        (i % w > 0).then(|| i - 1),
        (i % w + 1 < w).then(|| i + 1),
        i.checked_sub(w),
        (i + w < n).then_some(i + w),
    ]
    .into_iter()
    .flatten()
}

pub fn level(bed: i16) -> i8 {
    // All exposed land above the shoreline is at least level one.
    (-(-i32::from(bed)).div_euclid(256)) as i8
}

fn smooth(value: f64) -> f64 {
    let v = value.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// Smoothly bend a continental shelf and a set of mountain belts in world
/// coordinates. Wavelengths stay in tile units even on large maps.
fn relief(seed: u32, w: usize, h: usize) -> Vec<i16> {
    let mut rng = Rng::new(child_seed(seed, "relief"));
    let angle = rng.next() * std::f64::consts::TAU;
    let (sin, cos) = angle.sin_cos();
    let seeds =
        ["coast", "upland", "ridge", "fold", "east", "north", "basin"].map(|s| child_seed(seed, s));
    let scale = (w.min(h) as f64 * 0.24).clamp(18.0, 41.0);
    // Most continental shelves face south. A smaller set of seeds turn
    // sideways or face north, carrying the inland rise along with them.
    let heading = if rng.chance(0.13) {
        std::f64::consts::PI
    } else {
        0.0
    } + (rng.next() - 0.5) * 1.75;
    let (shore_x, shore_y) = heading.sin_cos();
    let offset = (rng.next() - 0.5) * 0.46;
    let sea_position = 1.07 + (rng.next() - 0.5) * 1.1;
    let mountain_x = (rng.next() - 0.5) * 1.25;
    let mountain_inland = 0.22 + rng.next() * 0.55;
    let floodplain_phase = rng.next() * 4.0;
    let mut bed = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f64 + 0.5) / w as f64 * 2.0 - 1.0;
            let ny = (y as f64 + 0.5) / h as f64 * 2.0 - 1.0;
            let noise = |k, x, y| 2.0 * value_noise(seeds[k], x, y) - 1.0;
            let u = (x as f64 * cos - y as f64 * sin) / scale;
            let v = (x as f64 * sin + y as f64 * cos) / scale;
            let p = u + 0.60 * noise(4, u * 0.77, v * 0.77);
            let q = v + 0.60 * noise(5, u * 0.77, v * 0.77);
            let inland = nx * shore_x - ny * shore_y;
            let across = nx * shore_y + ny * shore_x;
            let continental = sea_position + 2.55 * inland
                - 1.55 * (across - offset).abs().powf(2.4)
                + 1.28 * noise(0, p * 0.70, q * 0.70)
                + 0.55 * noise(3, p * 1.6, q * 1.6);
            // Rounded summits and broad shoulders. A scarp can expose one
            // flank of a massif, and dies out with that particular mountain.
            let mx = (across - mountain_x + 0.12 * noise(5, p, q)) / 0.64;
            let my = (inland - mountain_inland + 0.12 * noise(4, p, q)) / 0.55;
            let shoulder = (-1.5 * (mx * mx + my * my)).exp();
            let flank = mx + 0.23 * my + 0.16 * noise(3, p, q);
            let scarp = shoulder * 2.85 * smooth((flank + 0.014) / 0.028);
            let hills = smooth((noise(2, p * 0.85, q * 0.85) + 0.68) / 1.50);
            let roughness = smooth((continental + 0.7) / 3.0);
            let uplands = roughness
                * (1.9 * hills + 2.2 * shoulder + scarp + 0.29 * noise(5, p * 2.5, q * 2.5));
            let basin = (noise(6, p * 1.1, q * 1.1) - 0.25).max(0.0);
            let mut z = continental + uplands - 1.6 * basin;
            // In scattered lowlands, sediment fills shallow depressions
            // and gentle banks approach the same floodplain elevation.
            let alluvium = smooth((noise(1, p * 0.75 + floodplain_phase, q * 0.75) + 0.38) / 0.83)
                * smooth((z + 0.18) / 0.65)
                * smooth((2.3 - z) / 1.0);
            z += (0.62 + 0.12 * z - z) * alluvium;
            bed.push((z * 256.0).round() as i16);
        }
    }
    bed
}

// Soften two-sided knife edges in high rock. A one-sided scarp retains its
// full drop because the opposite sample is still on the upper shoulder.
fn round_high_crests(bed: &mut Vec<i16>, w: usize, h: usize) {
    let mut out = bed.clone();
    for _ in 0..3 {
        for (i, &z) in bed.iter().enumerate() {
            let (x, y) = (i % w, i / w);
            let weight = smooth((f64::from(z) / 256.0 - 2.6) / 1.2);
            let mut trim = 0;
            if weight > 0.0 {
                for (dx, dy) in [(5isize, 0isize), (0, 5), (4, 4), (4, -4)] {
                    let sample = |sign: isize| {
                        let xx = x.saturating_add_signed(sign * dx).min(w - 1);
                        let yy = y.saturating_add_signed(sign * dy).min(h - 1);
                        bed[yy * w + xx]
                    };
                    let flank = sample(1).max(sample(-1));
                    trim = trim.max(z - flank - 90);
                }
            }
            out[i] = z - (weight * 0.55 * f64::from(trim)).round() as i16;
        }
        std::mem::swap(bed, &mut out);
    }
}

// Open each superlevel set by erosion followed by dilation. Applied to the
// continuous bed these min/max filters check support for all tiers in one pass.
// A narrow summit must have space for its projected faces and a whole top.
fn supported_crests(bed: &mut [i16], w: usize, h: usize) {
    let mut tiers = bed.to_vec();
    let mut out = tiers.clone();
    // Combining four short line filters gives the support footprint
    // diagonal corners and clearance for the longer south-facing wall.
    let lines = [(1isize, 0isize, 1isize), (0, 1, 2), (1, 1, 1), (1, -1, 1)];
    for erode in [true, false] {
        for (dx, dy, radius) in lines {
            for y in 0..h {
                for x in 0..w {
                    let values = (-radius..=radius).map(|d| {
                        let xx = (x as isize + d * dx).clamp(0, w as isize - 1) as usize;
                        let yy = (y as isize + d * dy).clamp(0, h as isize - 1) as usize;
                        tiers[yy * w + xx]
                    });
                    out[y * w + x] = if erode { values.min() } else { values.max() }.unwrap();
                }
            }
            std::mem::swap(&mut tiers, &mut out);
        }
    }
    for (z, top) in bed.iter_mut().zip(tiers) {
        if level(top) < level(*z) && *z > 0 {
            *z = top;
        }
    }
}

// Bend incised valleys with their surrounding uplands. Applying the same
// displacement to the entire bed preserves the banks at channel bends.
fn bend_valleys(bed: &[i16], seed: u32, w: usize, h: usize) -> Vec<i16> {
    let seeds = ["valley-x", "valley-y"].map(|s| child_seed(seed, s));
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (x, y) = (x as f64, y as f64);
            let u = (0.8 * x + 0.6 * y) / 22.0;
            let v = (0.8 * y - 0.6 * x) / 22.0;
            let offset = |seed| {
                10.0 * (value_noise(seed, u, v) - 0.5)
                    + 4.0 * (value_noise(seed, u * 2.1 + 3.0, v * 2.1) - 0.5)
            };
            // Fade only the normal displacement at the map edge so sampling
            // never extrudes a strip of boundary tiles into the interior.
            let nx = (x + offset(seeds[0]) * (x.min((w - 1) as f64 - x) / 7.0).min(1.0))
                .clamp(0.0, (w - 1) as f64);
            let ny = (y + offset(seeds[1]) * (y.min((h - 1) as f64 - y) / 7.0).min(1.0))
                .clamp(0.0, (h - 1) as f64);
            let sample = |row| {
                let left = row * w + nx as usize;
                f64::from(bed[left]) * (1.0 - nx.fract())
                    + f64::from(bed[row * w + (nx.ceil() as usize)]) * nx.fract()
            };
            out.push(
                (sample(ny as usize) * (1.0 - ny.fract()) + sample(ny.ceil() as usize) * ny.fract())
                    .round() as i16,
            );
        }
    }
    out
}

// A map crop can cut one sea into several bays that cannot reach each
// other on screen. Prefer coastlines connected inside the visible map.
// Inland depressions are lakes and do not enter the score.
fn detached_sea_area(bed: &[i16], w: usize, h: usize) -> (usize, usize) {
    let mut seen = vec![false; bed.len()];
    let mut largest = 0;
    let mut total = 0;
    let mut stack = Vec::new();
    for i in 0..bed.len() {
        if i >= w && i < (h - 1) * w && i % w != 0 && i % w != w - 1 {
            continue;
        }
        if bed[i] > 0 || seen[i] {
            continue;
        }
        seen[i] = true;
        stack.push(i);
        let mut size = 0;
        while let Some(t) = stack.pop() {
            size += 1;
            for j in adjacent(t, w, bed.len()) {
                if bed[j] <= 0 && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        total += size;
        largest = largest.max(size);
    }
    (total - largest, total)
}

pub fn generate(seed: u32, width: usize, height: usize) -> Landscape {
    generate_configured(seed, width, height, None, None)
}

/// Coastal and discharge controls affect the bed or its drainage before any biome is chosen.
pub(crate) fn generate_configured(
    seed: u32,
    width: usize,
    height: usize,
    settings: Option<&pcore::settings::GenSettings>,
    sea: Option<&pcore::types::Sea>,
) -> Landscape {
    assert!(width >= 12 && height >= 12);
    let mut bed = relief(seed, width, height);
    let mut coast_rng = Rng::new(child_seed(seed, "visible coast"));
    if coast_rng.chance(0.91) {
        let coast_score = |bed: &[i16]| {
            let (detached, sea) = detached_sea_area(bed, width, height);
            if sea == 0 {
                1.0
            } else {
                detached as f64 / sea as f64
            }
        };
        let mut score = coast_score(&bed);
        for _ in 0..4 {
            if score == 0.0 {
                break;
            }
            let candidate = relief(coast_rng.int(u32::MAX as usize) as u32, width, height);
            let next = coast_score(&candidate);
            if next < score {
                score = next;
                bed = candidate;
            }
        }
    }
    if let Some(s) = settings {
        let shelf_width = (width.min(height) as f64 / 8.0).min(8.0);
        for (i, z) in bed.iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            let distances = [y, width - 1 - x, height - 1 - y, x];
            let coast = distances.iter().copied().min().unwrap() as f64;
            let adjustment = (s.land_coverage - 0.8) * 4.0 + (4.0 - s.ocean_size as f64) * 0.12 * (-coast / 20.0).exp();
            let mut height = f64::from(*z) / 256.0 + adjustment;
            if !s.cliffs && height > 0.0 { height *= 0.60; }
            if let Some(sides) = sea {
                // A manual sea edge descends below datum; a land edge rises
                // above it. Use distance from the edge to taper the shelf.
                for (d, wet) in distances.into_iter().zip([sides.n, sides.e, sides.s, sides.w]) {
                    let rise = d as f64 / shelf_width;
                    height = if wet { height.min(-0.7 + rise) } else { height.max(0.7 - rise) };
                }
            }
            *z = (height * 256.0).round() as i16;
        }
    }
    // Incise tributary valleys *before* fixing the tile heights. Catchment
    // provides the channel position and strength, including at confluences.
    let first = drainage::route(&bed, width, height);
    let mut incision = vec![0i16; bed.len()];
    for (i, &area) in first.area.iter().enumerate() {
        if bed[i] > 0 && first.spill[i] == bed[i] {
            incision[i] = ((f64::from(area) / 36.0).ln_1p() * 39.0).min(158.0) as i16;
        }
    }
    // A channel cuts a valley with banks on either side. Spread incision
    // laterally at a fixed gradient so hills keep their uncut backs.
    for _ in 0..7 {
        let prev = incision.clone();
        for (i, cut) in incision.iter_mut().enumerate() {
            for j in adjacent(i, width, bed.len()) {
                *cut = (*cut).max(prev[j] - 20);
            }
        }
    }
    for (z, cut) in bed.iter_mut().zip(incision) {
        *z -= cut;
    }
    let mut bed = bend_valleys(&bed, seed, width, height);
    round_high_crests(&mut bed, width, height);
    terraces::shape(&mut bed, seed, width, height);
    supported_crests(&mut bed, width, height);
    let drain = |bed| drainage::with_streams(bed, width, height, settings.map_or(2, |s| (2.0 * s.river_weight).round() as u32), settings.map_or(1, |s| s.river_width));
    let mut map = drain(bed);
    // Inspect the tile geometry on the actual water surface. Tall cliffs
    // need a deeper face, so a fixed minimum summit width alone is insufficient.
    // Only trim a pinched crest. Recompute its outlets if the sill moved.
    loop {
        let dim = shelves::tile_geometry(&map);
        let mut changed = false;
        for i in 0..map.bed.len() {
            if map.water[i] != DRY {
                continue;
            }
            for (a, b, _) in shape::shape::thin_pairs(&dim, i, 0.0) {
                let allowed = i16::from(dim.elev[a].max(dim.elev[b])) * 256;
                if map.bed[i] > allowed {
                    map.bed[i] = allowed;
                    changed = true;
                }
            }
        }
        if !changed {
            return map;
        }
        map = drain(map.bed);
    }
}

#[cfg(test)]
mod tests;
