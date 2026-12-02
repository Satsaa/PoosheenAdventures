//! Port of `demo/src/gen/spatial.ts` (split by size: the land shape, fillers and islands are in
//! `land.rs`, rivers in `rivers.rs`; everything keeps its TS name and is re-exported here).
//! Coarse space: a world is a grid of "screens"; a region is a connected set of screens.
//! Space is partitioned FIRST, and the lock graph is then only allowed to use edges between
//! regions that really touch. That is what makes the abstract graph embeddable without tricks.
//!
//! Screen indices, grid sizes and region indices are small non-negative integers in the TS; they
//! are `usize` (`i16`/`i8` where the TS stores them in a typed array) here, which computes the
//! same values (`(s / gw) | 0` is `s / gw`).

use indexmap::{IndexMap, IndexSet};
use canon::{Canon, I16a};

use pcore::rng::Rng;

mod land;
mod rivers;
pub use land::*;
pub use rivers::*;

pub const SW: usize = 12; // screen width in tiles
pub const SH: usize = 10; // screen height in tiles

/// `{ a, b, len }`: two touching regions and the number of screen borders they share.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Adj {
    pub a: usize,
    pub b: usize,
    pub len: usize,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Partition {
    pub gw: usize,
    pub gh: usize,
    /** region index per screen, -1 = empty */
    pub cell: I16a,
    /** screens of each region */
    pub regions: Vec<Vec<usize>>,
    /** pairs of touching regions, with the number of shared screen borders */
    pub adj: Vec<Adj>,
}

pub(crate) const N4: [(i64, i64); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

pub fn neighbours(gw: usize, gh: usize, s: usize) -> Vec<usize> {
    let (x, y) = ((s % gw) as i64, (s / gw) as i64);
    let mut out = Vec::new();
    for (dx, dy) in N4 {
        let (nx, ny) = (x + dx, y + dy);
        if nx >= 0 && ny >= 0 && nx < gw as i64 && ny < gh as i64 {
            out.push((ny * gw as i64 + nx) as usize);
        }
    }
    out
}

pub(crate) fn finish(gw: usize, gh: usize, cell: I16a, n: usize) -> Partition {
    let mut regions: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut adj_len: IndexMap<(i16, i16), usize> = IndexMap::new();
    for s in 0..cell.len() {
        let r = cell[s];
        if r < 0 {
            continue;
        }
        regions[r as usize].push(s);
        for t in neighbours(gw, gh, s) {
            let q = cell[t];
            if q > r {
                let k = adj_len.get(&(r, q)).copied().unwrap_or(0);
                adj_len.insert((r, q), k + 1);
            }
        }
    }
    let adj = adj_len.iter().map(|(&(a, b), &len)| Adj { a: a as usize, b: b as usize, len }).collect();
    Partition { gw, gh, cell, regions, adj }
}

/// Options of [`grow_regions`].
#[derive(Default)]
pub struct GrowOpts<'a> {
    pub budget: Option<usize>,
    pub seeds: Option<Vec<usize>>,
    pub allowed: Option<&'a dyn Fn(usize) -> bool>,
    pub levels: Option<&'a [i8]>,
}

/// Grow `n` regions from seed screens until `budget` screens are used (or everything is).
/// `allowed` restricts growth, `seeds` pins the first screens of the first regions.
pub fn grow_regions(rng: &mut Rng, gw: usize, gh: usize, n: usize, opts: GrowOpts) -> Partition {
    let total = gw * gh;
    let mut cell = I16a(vec![-1; total]);
    let yes = |_: usize| true;
    let allowed: &dyn Fn(usize) -> bool = opts.allowed.unwrap_or(&yes);
    let budget = opts.budget.unwrap_or(total).min(total);
    let mut seeds: Vec<usize> = opts.seeds.clone().unwrap_or_default();
    seeds.truncate(n);
    let dist = |a: usize, b: usize| ((a % gw) as i64 - (b % gw) as i64).abs() + ((a / gw) as i64 - (b / gw) as i64).abs();
    // remaining seeds: best of a few random candidates, far from existing ones
    // (drawn from the screens that are allowed: on a map that is mostly sea, blind picks would miss the land)
    let mut pool: Vec<usize> = Vec::new();
    for s in 0..total {
        if allowed(s) {
            pool.push(s);
        }
    }
    if opts.budget.is_some() && opts.levels.is_some() && !seeds.is_empty() {
        // A cave grows from its entrance. Keep secondary region seeds within
        // the growth budget so the chambers can meet across the local relief.
        let radius = (budget / n.max(1)).max(1) as i64;
        pool.retain(|&sc| dist(sc, seeds[0]) <= radius);
    }
    while seeds.len() < n && !pool.is_empty() {
        let mut best: i64 = -1;
        let mut best_d: i64 = -1;
        for _ in 0..12 {
            let s = pool[rng.int(pool.len())];
            if seeds.contains(&s) {
                continue;
            }
            let min_d = || seeds.iter().map(|&t| dist(s, t)).min().unwrap();
            let near = if opts.budget.is_some() && !seeds.is_empty() { -min_d() } else { 0 };
            let d = if opts.budget.is_some() {
                near
            } else if !seeds.is_empty() {
                min_d()
            } else {
                99
            };
            if d > best_d || best < 0 {
                best = s as i64;
                best_d = d;
            }
        }
        if best < 0 {
            break;
        }
        seeds.push(best as usize);
    }
    for (i, &s) in seeds.iter().enumerate() {
        cell[s] = i as i16;
    }
    let mut size: Vec<i64> = seeds.iter().map(|_| 1).collect();
    let mut used_count = seeds.len();
    while used_count < budget {
        // the smallest region that can still grow takes one more screen
        let mut order_idx = rng.shuffle(&(0..seeds.len()).collect::<Vec<usize>>());
        order_idx.sort_by_key(|&i| size[i]);
        let mut grew = false;
        for r in order_idx {
            let mut frontier: Vec<usize> = Vec::new();
            for s in 0..total {
                if cell[s] != r as i16 {
                    continue;
                }
                for t in neighbours(gw, gh, s) {
                    if cell[t] < 0 && allowed(t) {
                        frontier.push(t);
                    }
                }
            }
            if frontier.is_empty() {
                continue;
            }
            if let Some(levels) = opts.levels {
                let anchor = levels[seeds[r]];
                let gap = frontier.iter().map(|&t| anchor.abs_diff(levels[t])).min().unwrap();
                frontier.retain(|&t| anchor.abs_diff(levels[t]) == gap);
            }
            let t = *rng.pick(&frontier);
            cell[t] = r as i16;
            size[r] += 1;
            used_count += 1;
            grew = true;
            break;
        }
        if !grew {
            break;
        }
    }
    let n = seeds.len();
    finish(gw, gh, cell, n)
}

/// Random connected set of `count` cells on a small grid, starting at `start` (dungeon rooms).
pub fn grow_blob(rng: &mut Rng, gw: usize, gh: usize, start: usize, count: usize) -> Vec<usize> {
    let mut set = vec![start];
    while set.len() < count {
        let mut frontier: IndexSet<usize> = IndexSet::new();
        for &s in &set {
            for t in neighbours(gw, gh, s) {
                if !set.contains(&t) {
                    frontier.insert(t);
                }
            }
        }
        if frontier.is_empty() {
            break;
        }
        let f: Vec<usize> = frontier.iter().copied().collect();
        set.push(*rng.pick(&f));
    }
    set
}

/// The same partition with more regions added (islands), each a list of screens.
pub fn add_regions(part: &Partition, extra: &[Vec<usize>]) -> Partition {
    let mut cell = part.cell.clone();
    let mut n = part.regions.len();
    for screens in extra {
        for &s in screens {
            cell[s] = n as i16;
        }
        n += 1;
    }
    finish(part.gw, part.gh, cell, n)
}
