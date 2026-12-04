//! Port of the terrain playground's geography: `shelves.js` (walkable cliff shelves),
//! `watershed.js` (oceans, ponds, rivers and waterfalls), `regions.js` (one region per water body
//! and biome-fitted land regions) and `land-regions.js` (how the land is cut into regions).
//!
//! The seed is the playground's `hashStr(String(seed))`, already hashed.
pub mod land_regions;
mod lakes;
pub mod regions;
pub mod shelves;
pub mod watershed;

use crate::{Options, Scene, Sector};
use pcore::types::BiomeId;
pub use shelves::{ShelfRoute, Shelves};
pub use watershed::{water, WATER_NAMES};

/// The finished geography of a playground map, one entry per tile (`y * w + x`) unless noted.
#[derive(Clone, Debug)]
pub struct Geography {
    /// the surface height at each tile's centre
    pub bed: Vec<f32>,
    /// all four sectors are floor at the centre's level
    pub flat: Vec<bool>,
    /// what water covers the tile (`water::*`, 0 for dry land)
    pub water: Vec<u8>,
    /// the tile the current leads to from a river or waterfall tile, or -1
    pub flow: Vec<i32>,
    /// Eight-way centreline tangents inherited by widened surface water.
    pub surface_current: Vec<u8>,
    /// 1 where an enclosed basin's whole floor holds a pond
    pub basin_floor: Vec<u8>,
    /// the region of every tile, an index into `biomes` and `names`
    pub region: Vec<usize>,
    /// per region: its biome, or `None` for a water body
    pub biomes: Vec<Option<BiomeId>>,
    /// per region: its name
    pub names: Vec<String>,
    /// the walkable cliff shelves the water keeps clear of
    pub shelves: Shelves,
    /// the springs whose rivers still run
    pub sources: Vec<usize>,
}

/// `makeWatershed(scene, tiles, seed, opt)` then `assignRegions(map, seed, opt)`.
pub fn generate(seed: u32, scene: &Scene, sectors: &[[Sector; 4]], opt: &Options) -> Geography {
    let map = watershed::make_watershed_with(scene, sectors, seed, opt.river_weight, opt.sea_weight, opt.coast.as_ref(), opt.waters);
    let regions = regions::assign_regions(&map, seed, opt.regions, opt.beach_weight, opt.marsh_weight, opt.waters);
    Geography {
        flat: map.flat.iter().map(|&f| f != 0).collect(),
        region: regions.id,
        biomes: regions.list.iter().map(|r| r.biome).collect(),
        names: regions.list.into_iter().map(|r| r.name).collect(),
        bed: map.bed,
        water: map.water,
        flow: map.flow,
        surface_current: map.surface_current,
        basin_floor: map.basin_floor,
        shelves: map.shelves,
        sources: map.sources,
    }
}

/// `[up, right, down, left]` of tile `i`, -1 off the map (`neighbours` of `watershed.js`).
pub fn neighbours(i: usize, w: usize, n: usize) -> [isize; 4] {
    let i = i as isize;
    let (w, n) = (w as isize, n as isize);
    [if i >= w { i - w } else { -1 }, if i % w + 1 < w { i + 1 } else { -1 }, if i + w < n { i + w } else { -1 }, if i % w != 0 { i - 1 } else { -1 }]
}

/// `Math.round` as V8 computes it (the nearest integer, halves up, no error from adding 0.5).
fn js_round(x: f64) -> f64 {
    let c = x.ceil();
    if c - 0.5 > x {
        c - 1.0
    } else {
        c
    }
}

/// `Math.hypot(a, b)` as V8 computes it: the values scaled by the largest, summed with Kahan's
/// compensation. This is not `libm::hypot`, which can differ in the last bit.
fn js_hypot(a: f64, b: f64) -> f64 {
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let values = [a.abs(), b.abs()];
    let max = values[0].max(values[1]);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for v in values {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// What a `Uint8Array` stores for the number `x` (ToUint8: not finite is 0, else modulo 256).
fn to_u8(x: f64) -> u8 {
    if !x.is_finite() {
        return 0;
    }
    x.trunc().rem_euclid(256.0) as u8
}

/// `a[i]` where `i` may be off the array (a typed array read gives `undefined` there).
fn get<T: Copy>(a: &[T], i: isize) -> Option<T> {
    usize::try_from(i).ok().and_then(|i| a.get(i).copied())
}

/// `a[i] = v` where `i` may be off the array (a typed array ignores the write there).
fn set<T>(a: &mut [T], i: isize, v: T) {
    if let Some(slot) = usize::try_from(i).ok().and_then(|i| a.get_mut(i)) {
        *slot = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_round_matches_v8() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(js_round(7.4), 7.0);
    }

    #[test]
    fn js_hypot_matches_v8() {
        // V8: Math.hypot(1,1) === 1.4142135623730951, Math.hypot(3,4) === 5
        assert_eq!(js_hypot(1.0, 1.0), std::f64::consts::SQRT_2);
        assert_eq!(js_hypot(3.0, -4.0), 5.0);
        assert_eq!(js_hypot(0.0, 0.0), 0.0);
    }

    #[test]
    fn to_u8_wraps_like_a_typed_array() {
        assert_eq!(to_u8(f64::INFINITY), 0);
        assert_eq!(to_u8(300.0), 44);
        assert_eq!(to_u8(16.0), 16);
    }

    #[test]
    fn neighbours_stop_at_the_edges() {
        assert_eq!(neighbours(0, 3, 6), [-1, 1, 3, -1]);
        assert_eq!(neighbours(5, 3, 6), [2, -1, -1, 4]);
    }
}
