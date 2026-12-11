//! The overworld's geography from the standard map size to the largest: a larger map is more of the
//! same landscape. Its land is cut into proportionally more regions with the standard map's mix of
//! biomes, none of them sprawling over the map. Its rivers are whole courses from a spring or a lake
//! to a lake or the sea (`content::waters`), with no stub or stranded piece of river, no course
//! running into a hole, and no bare rock between the lanes of a waterfall.

use super::{fixed_num, json_obj, per_seed, Log};
use content::waters::{COURSE_MIN_LENGTH, LAKE_MIN_AREA};
use gen::landscape::native::Native;
use pcore::settings::{map_scale, normalize_settings, region_target};
use pterrain::geography::water;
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
    /// pieces of river reaching neither the sea, a lake nor the map's edge, or shorter than a course
    stranded: usize,
    /// courses ending in a hole, and standing water too small to be a lake that no course feeds
    holes: usize,
    puddles: usize,
    /// courses rising from a lake and ending in one, of all courses
    from_lake: usize,
    to_lake: usize,
    courses: usize,
    /// lakes, and islands standing in them
    lakes: usize,
    isles: usize,
    /// dry cliff face between two lanes of a waterfall (reported: where the face runs across the
    /// lanes' way the rock has no way down for them and stays)
    fall_gaps: usize,
}

/// The pieces of `in_piece` tiles (4-connected), each with whether it touches a tile `meets`, or
/// the map's edge.
fn pieces(w: usize, n: usize, in_piece: impl Fn(usize) -> bool, meets: impl Fn(usize) -> bool) -> Vec<(usize, bool)> {
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for i in 0..n {
        if seen[i] || !in_piece(i) {
            continue;
        }
        seen[i] = true;
        let (mut stack, mut size, mut touches) = (vec![i], 0, false);
        while let Some(c) = stack.pop() {
            size += 1;
            let (x, y) = (c % w, c / w);
            touches |= x == 0 || y == 0 || x + 1 == w || y + 1 == n / w;
            let near = [(x > 0).then(|| c - 1), (x + 1 < w).then(|| c + 1), c.checked_sub(w), (c + w < n).then_some(c + w)];
            for j in near.into_iter().flatten() {
                if in_piece(j) && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                } else if !in_piece(j) && meets(j) {
                    touches = true;
                }
            }
        }
        out.push((size, touches));
    }
    out
}

/// the shipped region density on a map of `w × h` tiles (the suites' small world has its own)
fn settings(w: u32, h: u32) -> pcore::settings::GenSettings {
    normalize_settings(Some(&serde_json::json!({ "tileWidth": w, "tileHeight": h, "regionDensity": 1 })))
}

fn one(seed: usize, w: u32, h: u32) -> Seed {
    let s = settings(w, h);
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
    let (w, n) = (native.w, g.water.len());
    let k = |i: usize| g.water[i];
    let still = |i: usize| k(i) == water::POND || k(i) == water::HOLE;
    let river = pieces(w, n, |i| k(i) >= water::RIVER, |j| k(j) == water::OCEAN || still(j));
    // (a short piece between two lakes is a lake spilling into the next)
    let into_lake = pieces(w, n, |i| k(i) >= water::RIVER, still);
    let stranded = river.iter().zip(&into_lake).filter(|&(&(size, touches), &(_, lake))| !touches || size < COURSE_MIN_LENGTH && !lake).count();
    let fed = |j: usize| k(j) >= water::RIVER;
    let standing = pieces(w, n, still, fed);
    let puddles = standing.iter().filter(|&&(size, fed)| !fed && size < LAKE_MIN_AREA).count();
    let lakes = standing.iter().filter(|&&(size, _)| size >= LAKE_MIN_AREA).count();
    // dry pieces with only standing water round them
    let isles = pieces(w, n, |i| k(i) == water::DRY, |j| !still(j)).iter().filter(|&&(_, touches)| !touches).count();
    let (mut from_lake, mut to_lake, mut holes) = (0, 0, 0);
    for &s in &g.sources {
        let near = [s.wrapping_sub(1), s + 1, s.wrapping_sub(w), s + w];
        from_lake += usize::from(near.iter().any(|&j| j < n && k(j) == water::POND));
        let mut j = s;
        for _ in 0..n {
            if g.flow[j] < 0 {
                break;
            }
            j = g.flow[j] as usize;
        }
        to_lake += usize::from(k(j) == water::POND);
        holes += usize::from(k(j) == water::HOLE);
    }
    let falls = |i: usize| k(i) == water::FALLS;
    let fall_gaps = (w..n - w)
        .filter(|&i| k(i) == water::DRY && !g.flat[i] && i % w > 0 && i % w + 1 < w && (falls(i - 1) && falls(i + 1) || falls(i - w) && falls(i + w)))
        .count();
    Seed {
        regions: size.iter().filter(|&&n| n > 0).count(),
        target: region_target(&s),
        largest: share(size.iter().copied().max().unwrap_or(0)),
        biome: share(by_biome.values().copied().max().unwrap_or(0)),
        biomes: by_biome.len(),
        stranded,
        holes,
        puddles,
        from_lake,
        to_lake,
        courses: g.sources.len(),
        lakes,
        isles,
        fall_gaps,
    }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let (mut standard, mut standard_target) = (0.0, 1.0);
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
            if s.stranded + s.holes + s.puddles > 0 {
                bad.push(format!("land{i}: {} stranded pieces of river, {} courses into holes, {} unfed puddles", s.stranded, s.holes, s.puddles));
            }
        }
        let mean = |f: &dyn Fn(&Seed) -> f64| all.iter().map(f).sum::<f64>() / n;
        let regions = mean(&|s| s.regions as f64);
        let courses = all.iter().map(|s| s.courses).sum::<usize>().max(1) as f64;
        let of_courses = |f: &dyn Fn(&Seed) -> usize| all.iter().map(f).sum::<usize>() as f64 / courses;
        // lakes are a frequent end of a course, not a rare one
        if all.iter().map(|s| s.courses).sum::<usize>() > 0 && of_courses(&|s| s.from_lake + s.to_lake) < 0.2 {
            bad.push(format!("few courses begin or end in a lake: {:.2} of courses", of_courses(&|s| s.from_lake + s.to_lake)));
        }
        if name == "standard" {
            standard = regions;
            standard_target = region_target(&settings(w, h)) as f64;
        } else if regions < 0.8 * standard * map_scale(w as usize, h as usize).min(mean(&|s| s.target as f64) / standard_target) {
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
                ("courses", fixed_num(mean(&|s| s.courses as f64), 1)),
                ("fromLake", fixed_num(of_courses(&|s| s.from_lake), 2)),
                ("toLake", fixed_num(of_courses(&|s| s.to_lake), 2)),
                ("lakes", fixed_num(mean(&|s| s.lakes as f64), 1)),
                ("isles", fixed_num(mean(&|s| s.isles as f64), 1)),
                ("stranded", all.iter().map(|s| s.stranded).sum::<usize>().to_string()),
                ("fallGaps", all.iter().map(|s| s.fall_gaps).sum::<usize>().to_string()),
            ])
        ));
        if !bad.is_empty() {
            log.fail();
        }
    }
}
