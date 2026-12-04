//! The overworld's geography from the standard map size to the largest: a larger map is more of the
//! same landscape. Its land is cut into proportionally more regions with the standard map's mix of
//! biomes, none of them sprawling over the map.

use super::{fixed_num, json_obj, per_seed, Log};
use gen::landscape::native::Native;
use pcore::settings::{map_scale, normalize_settings, region_target};
use std::ops::Range;

/// (name, width, height) in tiles: the standard map, then larger ones
const SIZES: [(&str, u32, u32); 3] = [("standard", 176, 132), ("double", 352, 264), ("largest", 768, 480)];

struct Seed {
    regions: usize,
    target: usize,
    /// the largest land region's share of the land
    largest: f64,
    /// the most widespread biome's share of the land
    biome: f64,
    biomes: usize,
}

fn one(seed: usize, w: u32, h: u32) -> Seed {
    let s = normalize_settings(Some(&serde_json::json!({ "tileWidth": w, "tileHeight": h, "regions": 18 })));
    let native = Native::generate(pcore::rng::hash_str(&format!("land{seed}")), &s);
    let g = &native.geo;
    let mut size = vec![0usize; g.biomes.len()];
    for (i, &r) in g.region.iter().enumerate() {
        if g.water[i] == 0 {
            size[r] += 1;
        }
    }
    let land: usize = size.iter().sum();
    let mut by_biome = indexmap::IndexMap::<_, usize>::new();
    for (r, &n) in size.iter().enumerate().filter(|&(_, &n)| n > 0) {
        *by_biome.entry(g.biomes[r].expect("a land region has a biome")).or_default() += n;
    }
    let share = |n: usize| n as f64 / land.max(1) as f64;
    Seed {
        regions: size.iter().filter(|&&n| n > 0).count(),
        target: region_target(&s),
        largest: share(size.iter().copied().max().unwrap_or(0)),
        biome: share(by_biome.values().copied().max().unwrap_or(0)),
        biomes: by_biome.len(),
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let mut standard = 0.0;
    for (name, w, h) in SIZES {
        let all = per_seed(seeds.clone(), |i| one(i, w, h));
        let mut bad = Vec::new();
        for (i, s) in seeds.clone().zip(&all) {
            // the region count follows the map's size (an island is a region of its own, so there
            // can be more); no region sprawls beyond five times its fair share; no biome holds
            // much more than the standard map lets one hold
            if (s.regions as f64) < 0.8 * s.target as f64 {
                bad.push(format!("land{i}: {} regions for {}", s.regions, s.target));
            }
            if s.largest > 5.0 / s.target as f64 {
                bad.push(format!("land{i}: one region holds {:.1}% of the land", 100.0 * s.largest));
            }
            if s.biome > 0.45 || s.biomes < 5 {
                bad.push(format!("land{i}: {} biomes, the widest on {:.0}% of the land", s.biomes, 100.0 * s.biome));
            }
        }
        let mean = |f: &dyn Fn(&Seed) -> f64| all.iter().map(f).sum::<f64>() / n;
        let regions = mean(&|s| s.regions as f64);
        if name == "standard" {
            standard = regions;
        } else if regions < 0.8 * standard * map_scale(w as usize, h as usize).min(mean(&|s| s.target as f64) / 18.0) {
            bad.push(format!("{regions} regions on average do not scale from {standard}"));
        }
        for b in bad.iter().take(4) {
            log.line(format!("  {name}: {b}"));
        }
        log.line(format!(
            "LANDSCAPE {}",
            json_obj(&[
                ("size", format!("\"{name} {w}x{h}\"")),
                ("N", n.to_string()),
                ("bad", bad.len().to_string()),
                ("regions", fixed_num(regions, 1)),
                ("largestRegion", fixed_num(mean(&|s| s.largest), 3)),
                ("widestBiome", fixed_num(mean(&|s| s.biome), 3)),
                ("biomes", fixed_num(mean(&|s| s.biomes as f64), 1)),
            ])
        ));
        if !bad.is_empty() {
            log.fail();
        }
    }
}
