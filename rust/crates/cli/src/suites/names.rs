//! Names and biome variety: every name a world writes on the page (map labels, the tree's regions
//! and places, interiors) has no numeral; the proper names of a world (its regions in every
//! dimension, its waters, dungeons, castle keep and side caves) are all different; and how varied
//! names and biomes are across worlds. Fails on a numeral or a repeated name.
//!
//! `NAMES_FULL=1` runs the page's own (full size) defaults instead of the small test ones.

use super::{fixed_num, generate, json_obj, per_seed, Log};
use content::BIOMES;
use indexmap::{IndexMap, IndexSet};
use pcore::types::{BiomeId, DimKind, HKind, HNode, World};
use std::ops::Range;

struct Seed {
    attempts: f64,
    /// every name that reaches the page
    shown: Vec<String>,
    /// the proper names (must differ within a world)
    proper: Vec<String>,
    /// the biome of every overworld land region
    land: Vec<BiomeId>,
    /// overworld land regions that touch one of the same biome
    same_adj: usize,
    thrown: Option<String>,
}

fn walk<'a>(n: &'a HNode, out: &mut Vec<&'a HNode>) {
    out.push(n);
    for c in &n.children {
        walk(c, out);
    }
}

/// The overworld's land regions as the geography drew them (the castle and the town are built over
/// one each afterwards; water zones are rivers, lakes and seas).
fn land_biome(b: BiomeId) -> bool {
    BIOMES.iter().any(|x| x.id == b)
}

fn settings() -> serde_json::Value {
    if std::env::var("NAMES_FULL").is_ok_and(|v| v == "1") {
        serde_json::json!({
            "worldW": 15, "worldH": 14, "tileWidth": 176, "tileHeight": 132, "regions": 18, "underworldSize": 53,
            "underworldRegions": 10, "skySize": 88, "dungeons": 10, "sealMedallions": 10, "dungeonRooms": 26,
            "smallKeys": 5, "dungeonLoops": 0.5, "maxAttempts": 47
        })
    } else {
        serde_json::json!({ "maxAttempts": 12 })
    }
}

/// Proper names, and every name shown, of one world.
pub fn names_of(w: &World) -> (Vec<String>, Vec<String>) {
    let mut nodes = Vec::new();
    walk(&w.tree, &mut nodes);
    let mut shown: Vec<String> = Vec::new();
    let mut proper: Vec<String> = Vec::new();
    for n in &nodes {
        match n.kind {
            HKind::Region => {
                shown.push(n.name.clone());
                proper.push(n.name.clone());
            }
            HKind::Place => {
                shown.push(n.name.clone());
                // side caves, dungeons and the keep carry names of their own; houses, the shop,
                // alcoves, nooks, tunnels and the like are said for what they are
                if matches!(n.meta.place_kind.as_deref(), Some("dungeon" | "cave")) {
                    proper.push(n.name.clone());
                }
            }
            _ => {}
        }
    }
    // (the floors and rooms of interiors are named by the dungeon builder: "B1", "Chamber" ...)
    for d in w.dims.iter().filter(|d| d.parent.is_none()) {
        shown.extend(d.regions.iter().map(|r| r.name.clone()));
    }
    (shown, proper)
}

fn one(i: usize) -> Seed {
    let w = match generate(&format!("nm{i}"), &settings()) {
        Ok(w) => w,
        Err(e) => return Seed { attempts: 0.0, shown: vec![], proper: vec![], land: vec![], same_adj: 0, thrown: Some(e) },
    };
    let (shown, proper) = names_of(&w);
    let over = w.dims.iter().find(|d| d.kind == DimKind::Overworld).expect("an overworld");
    let biome_of: Vec<Option<BiomeId>> = over.regions.iter().map(|r| BiomeId::from_name(&r.biome).filter(|&b| land_biome(b) && !r.id.contains(".rv"))).collect();
    let land: Vec<BiomeId> = biome_of.iter().flatten().copied().collect();
    let mut touching: IndexSet<usize> = IndexSet::new();
    for i in 0..over.region.len() {
        let a = over.region[i];
        if a < 0 {
            continue;
        }
        let x = i % over.w;
        for j in [i + 1, i + over.w] {
            if j >= over.region.len() || (j == i + 1 && x + 1 == over.w) {
                continue;
            }
            let b = over.region[j];
            if b >= 0 && a != b {
                if let (Some(ba), Some(bb)) = (biome_of[a as usize], biome_of[b as usize]) {
                    if ba == bb {
                        touching.insert(a as usize);
                        touching.insert(b as usize);
                    }
                }
            }
        }
    }
    Seed { attempts: f64::from(w.stats.attempts), shown, proper, land, same_adj: touching.len(), thrown: None }
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len() as f64;
    let (mut attempts, mut thrown, mut numbered, mut repeated, mut same_adj, mut lands) = (0.0, 0, 0, 0, 0, 0);
    let mut over_quarter = 0;
    let mut missing = 0.0;
    let mut max_share = 0.0;
    let mut distinct: IndexMap<String, usize> = IndexMap::new();
    let mut total = 0;
    let mut share: IndexMap<BiomeId, f64> = BIOMES.iter().map(|b| (b.id, 0.0)).collect();
    for (i, s) in seeds.clone().zip(per_seed(seeds, one)) {
        if let Some(e) = s.thrown {
            thrown += 1;
            log.line(format!("nm{i} THROW {e}"));
            continue;
        }
        attempts += s.attempts;
        for name in s.shown.iter().filter(|x| x.chars().any(|c| c.is_ascii_digit())) {
            numbered += 1;
            if numbered <= 12 {
                log.line(format!("nm{i}: a numeral in {name:?}"));
            }
        }
        let mut seen: IndexSet<&str> = IndexSet::new();
        for name in &s.proper {
            if !seen.insert(name) {
                repeated += 1;
                if repeated <= 12 {
                    log.line(format!("nm{i}: {name:?} names two places"));
                }
            }
            *distinct.entry(name.clone()).or_default() += 1;
            total += 1;
        }
        same_adj += s.same_adj;
        lands += s.land.len();
        let mut count: IndexMap<BiomeId, usize> = IndexMap::new();
        for &b in &s.land {
            *count.entry(b).or_default() += 1;
            if let Some(v) = share.get_mut(&b) {
                *v += 1.0;
            }
        }
        let k = s.land.len().max(1) as f64;
        max_share += count.values().map(|&c| c as f64 / k).fold(0.0, f64::max);
        if count.values().any(|&c| c as f64 / k > 0.3) {
            over_quarter += 1;
        }
        missing += BIOMES.iter().filter(|b| !count.contains_key(&b.id)).count() as f64;
    }
    let lf = lands.max(1) as f64;
    let shares: Vec<String> = share.iter().map(|(b, v)| format!("{}:{}", b.name(), fixed_num(100.0 * v / lf, 1))).collect();
    log.line(format!("biome shares % of {lands} drawn overworld land regions: {}", shares.join(" ")));
    let mut common: Vec<(&String, &usize)> = distinct.iter().filter(|(_, &c)| c > 1).collect();
    common.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let top: Vec<String> = common.iter().take(12).map(|(k, v)| format!("{v}x {k}")).collect();
    log.line(format!("most repeated across worlds: {}", top.join(", ")));
    let ok = numbered == 0 && repeated == 0 && thrown == 0;
    if !ok {
        log.fail();
    }
    log.line(format!(
        "SUMMARY {}",
        json_obj(&[
            ("N", n.to_string()),
            ("thrown", thrown.to_string()),
            ("avgAttempts", fixed_num(attempts / n, 2)),
            ("numbered", numbered.to_string()),
            ("repeatedInWorld", repeated.to_string()),
            ("properNames", total.to_string()),
            ("distinctAcrossWorlds", distinct.len().to_string()),
            ("avgLargestBiomeShare", fixed_num(max_share / n, 3)),
            ("worldsWithABiomeOver30pc", over_quarter.to_string()),
            ("missingBiomesPerWorld", fixed_num(missing / n, 2)),
            ("sameBiomeNeighbourShare", fixed_num(same_adj as f64 / lf, 3)),
        ])
    ));
    log.line(if ok { "ok" } else { "FAILED" });
}
