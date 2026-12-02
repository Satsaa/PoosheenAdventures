//! Tile-scale topography and surface drainage. Region assignment is a separate
//! read-only operation. Heights use 256 units per terrain level, with sea at zero.
mod drainage;
mod regions;
mod shelves;
pub use shelves::walkable_shelves;

use pcore::rng::{child_seed, value_noise, Rng};

pub use regions::{assign_regions, region_biomes};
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

/// Smoothly bend a continental shelf and a set of mountain belts in world
/// coordinates. Wavelengths stay in tile units even on large maps.
fn relief(seed: u32, w: usize, h: usize) -> Vec<i16> {
    let mut rng = Rng::new(child_seed(seed, "relief"));
    let angle = rng.next() * std::f64::consts::TAU;
    let (sin, cos) = angle.sin_cos();
    let seeds =
        ["coast", "upland", "ridge", "fold", "east", "north", "basin"].map(|s| child_seed(seed, s));
    let scale = (w.min(h) as f64 * 0.24).clamp(18.0, 41.0);
    let dx = rng.next() * 0.24 - 0.12;
    let dy = rng.next() * 0.24 - 0.12;
    let stretch = 0.88 + rng.next() * 0.24;
    let fault_offset = rng.next() * 6.0;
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
            let radius = ((nx - dx).powi(2) * stretch + (ny - dy).powi(2) / stretch).sqrt();
            let continental = 3.35 - 4.20 * radius.powf(1.55) - 1.05 * ny
                + 2.1 * noise(0, p * 0.70, q * 0.70)
                + 0.78 * noise(3, p * 1.6, q * 1.6)
                + 0.28 * noise(5, p * 3.1 + 4.7, q * 2.7);
            let massif = (0.56 + 0.50 * noise(1, p * 0.68, q * 0.68) - 0.19 * ny + 0.13 * nx.abs())
                .clamp(0.0, 1.0);
            let spine = (1.0 - noise(2, p * 0.68, q * 1.14).abs()).powi(3);
            let basin = (noise(6, p * 1.07, q * 1.07) - 0.16).max(0.0);
            // Uplift one side of a winding fault. Changes in throw along
            // its length leave both low passes and exposed multi-level scarps.
            let fault = q - 0.68 * (p * 1.2 + fault_offset).sin() + 0.40 * noise(3, p, q);
            let throw = (1.3 + 2.2 * noise(1, p + 2.6, q - 0.9)).max(0.0);
            let uplift = ((fault + 0.03) / 0.06).clamp(0.0, 1.0) * throw;
            let z = continental + 4.5 * massif * spine + uplift - 1.25 - 2.4 * basin;
            bed.push((z * 256.0).round() as i16);
        }
    }
    bed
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

pub fn generate(seed: u32, width: usize, height: usize) -> Landscape {
    assert!(width >= 12 && height >= 12);
    let mut bed = relief(seed, width, height);
    // Incise tributary valleys *before* fixing the tile heights. Catchment
    // provides the channel position and strength, including at confluences.
    let first = drainage::route(&bed, width, height);
    let mut incision = vec![0i16; bed.len()];
    for (i, &area) in first.area.iter().enumerate() {
        if bed[i] > 0 && first.spill[i] == bed[i] {
            incision[i] = ((f64::from(area) / 12.0).ln_1p() * 49.0).min(225.0) as i16;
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
    supported_crests(&mut bed, width, height);
    let mut map = drainage::finish(bed, width, height);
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
        map = drainage::finish(map.bed, width, height);
    }
}

#[cfg(test)]
mod tests;
