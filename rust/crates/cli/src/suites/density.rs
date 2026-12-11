//! How much a world holds per screen of map: the measure behind the rule that a setting is a
//! density or a likelihood, never a count. A user who changes only the map's size gets a world as
//! full per screen as the standard one. `cli density` prints the table over a range of sizes with
//! the shipped defaults; the `scale` suite fails when the largest size drifts from the standard.

use super::{fixed_num, hash_ids, install_clock, pad_end, pad_start, slice16, Why};
use content::waters::LAKE_MIN_AREA;
use gen::landscape::native::water;
use pcore::types::{DimKind, Dimension, World};
use std::ops::Range;

/// (width, height) in tiles: compact, standard, double and the size the rule was asked for
pub const SIZES: [(u32, u32); 4] = [(104, 80), (176, 132), (352, 264), (579, 382)];
/// the standard map, the one the densities are 1 on
pub const STANDARD: (u32, u32) = (176, 132);

pub const KEYS: [&str; N] = ["regions", "dungeons", "towns", "castles", "rivers", "lakes", "islands", "under", "sky", "places", "checks", "outcrops"];
pub const N: usize = 12;
/// the measures that are a share of the overworld already, not a count to put per screen
const SHARES: [&str; 2] = ["under", "sky"];

/// What one world holds, in the order of [`KEYS`]: counts, but `under` and `sky`, which are the
/// layer's walkable tiles as a share of the overworld's land.
pub struct Counts {
    pub screens: f64,
    pub of: [f64; N],
    pub ms: f64,
    pub attempts: f64,
    pub ok: bool,
}

/// How many pieces (4-connected) of at least `least` tiles the tiles `inside` form.
fn pieces(w: usize, n: usize, least: usize, inside: impl Fn(usize) -> bool) -> usize {
    let mut seen = vec![false; n];
    let mut count = 0;
    for i in 0..n {
        if seen[i] || !inside(i) {
            continue;
        }
        seen[i] = true;
        let (mut stack, mut size) = (vec![i], 0);
        while let Some(c) = stack.pop() {
            size += 1;
            let x = c % w;
            let near = [(x > 0).then(|| c - 1), (x + 1 < w).then(|| c + 1), c.checked_sub(w), (c + w < n).then_some(c + w)];
            for j in near.into_iter().flatten() {
                if inside(j) && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        count += usize::from(size >= least);
    }
    count
}

fn walkable(d: &Dimension) -> f64 {
    d.region.iter().filter(|&&r| r >= 0).count() as f64
}

pub fn measure(w: &World) -> Counts {
    let d = &w.dims[0];
    let n = d.ground.len();
    let layer = d.terrain_tiles.as_ref().map(|bytes| pterrain::art::Layer::decode(bytes).expect("native terrain"));
    let material = |i: usize| layer.as_ref().map_or(0, |l| l.material(i));
    let land = walkable(d).max(1.0);
    let layer_share = |kind: DimKind| w.dims.iter().filter(|x| x.kind == kind).map(walkable).sum::<f64>() / land;
    let biome = |name: &str| d.regions.iter().filter(|r| r.biome == name).count() as f64;
    // a place is a map of its own entered from another: a cave, a house, a dungeon (its entrance floor)
    let places = w.dims.iter().filter(|x| x.kind == DimKind::Interior && x.group.as_ref().is_none_or(|g| *g == x.id)).count();
    // (every dungeon holds one medallion, and nothing else does)
    let dungeons = w.graph.checks.iter().filter(|c| c.item == pcore::items::ItemId::Medallion.name()).count();
    let of = [
        d.regions.len() as f64,
        dungeons as f64,
        biome("town"),
        biome("castle"),
        pieces(d.w, n, 1, |i| matches!(material(i), water::RIVER | water::FALLS)) as f64,
        pieces(d.w, n, LAKE_MIN_AREA, |i| (1..water::RIVER).contains(&material(i))) as f64,
        w.tree.children[0].children.iter().filter(|c| c.meta.island == Some(true)).count() as f64,
        layer_share(DimKind::Underworld),
        layer_share(DimKind::Sky),
        places as f64,
        w.graph.checks.len() as f64,
        w.graph.locs.iter().filter(|l| l.id.contains(".outcrop")).count() as f64,
    ];
    Counts { screens: (d.w * d.h) as f64 / (d.sw * d.sh) as f64, of, ms: w.stats.ms, attempts: f64::from(w.stats.attempts), ok: w.ok }
}

/// The mean of each measure over the worlds of one size, per screen where it is a count.
pub struct Size {
    pub w: u32,
    pub h: u32,
    pub worlds: usize,
    pub failed: Vec<String>,
    /// why attempts were thrown away, ids and numbers aside
    pub why: Why,
    pub count: [f64; N],
    pub per_screen: [f64; N],
    pub ms: f64,
    pub attempts: f64,
}

impl Size {
    pub fn per_screen(&self, key: &str) -> f64 {
        self.per_screen[KEYS.iter().position(|k| *k == key).expect("a density measure")]
    }
}

/// Worlds of `w × h` tiles on `seeds`, every other setting as `settings` has it (the shipped
/// defaults where it says nothing).
pub fn size(w: u32, h: u32, seeds: Range<usize>, settings: &serde_json::Value) -> Size {
    let mut s = settings.clone();
    s["tileWidth"] = w.into();
    s["tileHeight"] = h.into();
    let lo = seeds.start;
    let init = || {
        pcore::settings::use_shipped_defaults();
        install_clock();
    };
    let all = pcore::par::map_init(seeds.len(), init, |(), k| {
        let mut why = Vec::new();
        let world = gen::index::generate_world_telling(&format!("density{}", lo + k), Some(&s), &mut |e| why.push(slice16(&hash_ids(e), 90)));
        (world.map(|w| measure(&w)), why)
    });
    let mut out = Size { w, h, worlds: 0, failed: Vec::new(), why: Why::default(), count: [0.0; N], per_screen: [0.0; N], ms: 0.0, attempts: 0.0 };
    for (k, (c, why)) in all.into_iter().enumerate() {
        why.into_iter().for_each(|e| out.why.add(e));
        match c {
            Ok(c) if c.ok => {
                out.worlds += 1;
                out.ms += c.ms;
                out.attempts += c.attempts;
                for i in 0..N {
                    out.count[i] += c.of[i];
                    out.per_screen[i] += if SHARES.contains(&KEYS[i]) { c.of[i] } else { c.of[i] / c.screens };
                }
            }
            Ok(_) => out.failed.push(format!("density{}: invalid", lo + k)),
            Err(e) => out.failed.push(format!("density{}: {e}", lo + k)),
        }
    }
    let n = out.worlds.max(1) as f64;
    for i in 0..N {
        out.count[i] /= n;
        out.per_screen[i] /= n;
    }
    out.ms /= n;
    out.attempts /= n;
    out
}

/// `cli density [--seeds a..b] [--sizes WxH,WxH]`: the table, counts and then per screen.
pub fn main(args: &[String]) -> i32 {
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let seeds = arg("--seeds").map_or(0..5, |r| {
        let (a, b) = r.split_once("..").expect("--seeds a..b");
        a.parse::<usize>().expect("--seeds a..b")..b.parse::<usize>().expect("--seeds a..b")
    });
    let sizes: Vec<(u32, u32)> = arg("--sizes").map_or(SIZES.to_vec(), |s| {
        s.split(',').map(|p| p.split_once('x').map(|(w, h)| (w.parse().expect("WxH"), h.parse().expect("WxH"))).expect("WxH")).collect()
    });
    let settings = arg("--settings").map_or_else(|| serde_json::json!({}), |s| serde_json::from_str(s).expect("--settings as JSON"));
    let all: Vec<Size> = sizes.iter().map(|&(w, h)| size(w, h, seeds.clone(), &settings)).collect();
    let head = |what: &str| println!("{}{}", pad_end(what, 26), KEYS.iter().map(|k| pad_start(k, 9)).collect::<String>());
    let row = |s: &Size, v: &[f64; N], d: usize| format!("{}{}", pad_end(&format!("{}x{}", s.w, s.h), 26), v.iter().map(|x| pad_start(&fixed_num(*x, d), 9)).collect::<String>());
    head("count per world");
    for s in &all {
        println!("{}", row(s, &s.count, 2));
    }
    head("per screen (shares as is)");
    for s in &all {
        println!("{}", row(s, &s.per_screen, 3));
    }
    println!("{}{}{}{}", pad_end("generation", 26), pad_start("worlds", 9), pad_start("ms", 9), pad_start("attempts", 9));
    for s in &all {
        println!("{}{}{}{}", pad_end(&format!("{}x{}", s.w, s.h), 26), pad_start(&format!("{}/{}", s.worlds, seeds.len()), 9), pad_start(&format!("{:.0}", s.ms), 9), pad_start(&format!("{:.1}", s.attempts), 9));
        for f in &s.failed {
            println!("  {f}");
        }
        if !s.why.0.is_empty() {
            println!("  attempts thrown away:\n    {}", s.why.top(12).replace('\n', "\n    "));
        }
    }
    i32::from(all.iter().any(|s| !s.failed.is_empty()))
}
