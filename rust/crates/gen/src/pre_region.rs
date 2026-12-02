//! Seeded terrain before biome, gate, stair or object placement.
use crate::tile_util::new_dim;
use content::T;
use pcore::rng::{child_seed, value_noise, Rng};
use pcore::types::{DimKind, Dimension};
use shape::shape::{face_depth, frozen_field, lift_of, lows_of, Low};

pub fn geography(x: f64, y: f64) -> (f64, f64) {
    (1.0 - y, (2.0 * x - 1.0).abs().max((2.0 * y - 1.0).abs()))
}

pub struct Landscape {
    pub dim: Dimension,
    /// Flat sites to which a subsequent region or feature can attach.
    pub sites: Vec<usize>,
    /// Connected strips of walkable ground along cliff crests.
    pub rim: Vec<bool>,
}

fn blank(kind: DimKind, w: usize, h: usize) -> Dimension {
    let mut dim = new_dim("height-field", "Height field", kind, w, h, w, h, None);
    dim.ground.fill(if kind == DimKind::Underworld { T::CAVE } else { T::GRASS });
    // Inspect the full slope before assigning walkability, regions or structures.
    dim.solid.fill(1);
    dim.cut = Some(canon::U8a::new(w * h));
    dim
}

struct Terrace {
    level: i8,
    bevel: usize,
    rx: usize,
    ry: usize,
}

impl Terrace {
    fn new(dim: &Dimension, base: i8, level: i8, bevel: usize) -> Self {
        let drop = lift_of(level.into()) - lift_of(base.into());
        let run = |dx, dy| face_depth(dim, dx, dy, drop) as usize;
        // Room for opposing faces, the cut corner, and a flat interior in both axes.
        let rx = run(1, 0) + bevel + 2;
        let ry = run(0, 1).max(run(0, -1)) + bevel + 2;
        Self { level, bevel, rx, ry }
    }

    fn place(&self, dim: &mut Dimension, cx: usize, cy: usize) {
        for y in cy.saturating_sub(self.ry)..=(cy + self.ry).min(dim.h - 1) {
            for x in cx.saturating_sub(self.rx)..=(cx + self.rx).min(dim.w - 1) {
                let from_corner = self.rx - x.abs_diff(cx) + self.ry - y.abs_diff(cy);
                if from_corner >= self.bevel {
                    let i = y * dim.w + x;
                    dim.elev[i] = self.level;
                    dim.cut.as_mut().unwrap()[i] = u8::from(from_corner == self.bevel);
                }
            }
        }
    }
}

// Keep the summit elevation. On selected tall landforms, spend one level of
// the drop on a lower terrace. Set its outer contour beyond the summit toe by
// the run of its own face plus two whole walking tiles, even on the deep south face.
fn add_upland(patches: &mut Vec<(usize, usize, Terrace)>, x: usize, y: usize, mut outer: Terrace, dim: &Dimension, shelf: bool) {
    if shelf && outer.level >= 4 {
        let summit = Terrace::new(dim, 3, outer.level, 2);
        let rise = lift_of(3.) - lift_of(2.);
        outer.rx = outer.rx.max(summit.rx + face_depth(dim, 1, 0, rise) as usize + 3);
        outer.ry = outer.ry.max(summit.ry + face_depth(dim, 0, 1, rise) as usize + 3);
        outer.level = 3;
        patches.push((x, y, outer));
        patches.push((x, y, summit));
    } else {
        patches.push((x, y, outer));
    }
}

struct Uplands {
    terraces: Vec<(usize, usize, Terrace)>,
    sites: Vec<usize>,
    height: usize,
}

// Plan the complete footprint of each ridge first. Each band expands to fit its
// largest cliff and landing, including headlands carrying a second summit.
fn plan_uplands(seed: u32, dim: &Dimension, w: usize) -> Uplands {
    let mut shelves = Rng::new(child_seed(seed, "upland-shelves"));
    let noise = child_seed(seed, "uplands");
    let mut shape = Rng::new(child_seed(seed, "terraces"));
    let mut plan = Uplands {
        terraces: Vec::new(),
        sites: Vec::new(),
        height: 0,
    };
    for band in 0..4 {
        let mut patches = Vec::new();
        let mut stations = Vec::new();
        for (boundary, outer, inner) in [(0, 4, 43), (w - 1, 211, 173)] {
            let outer = (outer + shape.range(-4, 4)) as usize;
            let inner = (inner + shape.range(-4, 4)) as usize;
            let offset = shape.range(0, 6) as usize;
            let y = band * 46 + 19 + offset;
            let level_at = |x: usize| {
                let (n, e) = geography(x as f64 / (w - 1) as f64, y as f64 / 183.0);
                let relief = value_noise(noise, x as f64 * 0.034, y as f64 * 0.029);
                2 + (3.8 * (relief + 0.38 * n + 0.30 * e - 0.30)).round().max(0.0) as i8
            };
            let (edge_level, inland_level) = (level_at(outer), level_at(inner));
            let joined = edge_level >= inland_level && inland_level > 2 && shape.chance(0.85);
            if joined {
                // Both stations lie on one broad headland. A higher outer summit
                // sits wholly inside it, with room for both drops and a landing.
                let mut headland = Terrace::new(dim, 2, inland_level, shape.range(3, 5) as usize);
                headland.rx += boundary.abs_diff(inner);
                let summit = Terrace::new(dim, inland_level, edge_level, 3);
                if edge_level > inland_level {
                    headland.ry += summit.ry;
                }
                patches.push((boundary, offset, headland));
                if edge_level > inland_level {
                    patches.push((outer, offset, summit));
                }
            } else {
                for (x, level) in [(outer, edge_level), (inner, inland_level)] {
                    if level > 2 {
                        let mut t = Terrace::new(dim, 2, level, shape.range(2, 5) as usize);
                        t.rx += shape.range(0, 4) as usize;
                        add_upland(&mut patches, x, offset, t, dim, shelves.chance(0.75));
                    }
                }
            }
            stations.extend([(outer, offset), (inner, offset)]);
        }
        let margin = patches.iter().map(|(_, _, t)| t.ry).max().unwrap_or(0) + 2;
        let center = plan.height + margin;
        for (x, offset, t) in patches {
            plan.terraces.push((x, center + offset, t));
        }
        stations.sort_by_key(|&(x, _)| x);
        plan.sites.extend(stations.into_iter().map(|(x, offset)| (center + offset) * w + x));
        plan.height += 2 * margin + 7;
    }
    plan
}

/// Generate bare terrain for an overworld or underworld and record its traversable cliff rims.
/// No regions, links between elevations, or features have been placed yet.
pub fn generate(seed: u32, kind: DimKind) -> Landscape {
    let w = 216;
    let plan = plan_uplands(seed, &blank(kind, 1, 1), w);
    let h = plan.height;
    let mut dim = blank(kind, w, h);
    dim.elev.fill(1);
    let mut water = Rng::new(child_seed(seed, "channel"));
    let mut left: i32 = 101;
    let mut right: i32 = 111;
    let mut targets = (left, right);
    let mut remaining = 0;
    let mut shelves = Rng::new(child_seed(seed, "bank-shelves"));
    // A broad bank leaves a level-one route between the channel and the highlands.
    // On a sheer bank the two drops coincide. The wall keeps its full depth.
    let mut width = || if shelves.chance(0.78) { shelves.range(14, 18) } else { 1 };
    let (west_terrace, east_terrace) = (width(), width());
    let bank_height = if west_terrace == 1 || east_terrace == 1 { 2. } else { 1. };
    let pause = face_depth(&dim, 0, 1, lift_of(bank_height)) as i32 + face_depth(&dim, 0, -1, lift_of(bank_height)) as i32 + 2;
    let mut bank_sites = Vec::new();
    for y in 0..h {
        if remaining == 0 {
            let center = water.range(98, 118);
            let half = water.range(3, if y + 32 >= h { 16 } else { 11 });
            targets = (center - half, center + half);
            // Leave a flat span between a bend and the next possible reversal.
            remaining = (targets.0 - left).abs().max((targets.1 - right).abs()) + pause + water.range(2, 10);
        }
        remaining -= 1;
        left += (targets.0 - left).signum();
        right += (targets.1 - right).signum();
        let west = (left - west_terrace) as usize;
        let east = (right + east_terrace) as usize;
        if (0..4).any(|band| y == (2 * band + 1) * h / 8) {
            bank_sites.push(y * w + if west_terrace == 1 { west - 10 } else { (west + left as usize) / 2 });
            bank_sites.push(
                y * w
                    + if east_terrace == 1 {
                        east + 10
                    } else {
                        (east + right as usize) / 2
                    },
            );
        }
        dim.elev[y * w..=y * w + west].fill(2);
        dim.elev[y * w + east..(y + 1) * w].fill(2);
        dim.cut.as_mut().unwrap()[y * w + west] = 1;
        dim.cut.as_mut().unwrap()[y * w + east] = 1;
        dim.elev[y * w + left as usize..=y * w + right as usize].fill(0);
        dim.cut.as_mut().unwrap()[y * w + left as usize - 1] = 1;
        dim.cut.as_mut().unwrap()[y * w + right as usize + 1] = 1;
    }

    for (x, y, t) in plan.terraces {
        t.place(&mut dim, x, y);
    }
    let mut sites = plan.sites;
    sites.extend(bank_sites);
    let rim = open_terrain(&mut dim);
    Landscape { dim, sites, rim }
}

fn whole_top(lows: &[Low]) -> bool {
    // A separating axis for each lower source proves every point of the closed
    // 16×16 tile is at crest height, including the corners between sample points.
    let gap_to_tile = |v: f64| (-v).max(v - 16.0).max(0.0);
    lows.iter().all(|q| {
        let gx = (q.ox - 16.0).max(-q.ox - 16.0);
        let gy = (q.oy - 16.0).max(-q.oy - 16.0);
        gx >= q.rx
            || gy >= q.ry
            || q.cx
                .zip(q.cy)
                .is_some_and(|(x, y)| gap_to_tile(x) + gap_to_tile(y) >= 16.0 + q.rx + q.ry)
    })
}

// Classify against the unmodified cliff surface first. The live surface treats
// walkable cells as flat, so opening cells before this pass would hide bad slopes.
fn open_terrain(dim: &mut Dimension) -> Vec<bool> {
    let (w, h) = (dim.w, dim.h);
    let field = frozen_field(dim);
    for (i, solid) in dim.solid.iter_mut().enumerate() {
        if dim.elev[i] > 0 && whole_top(&lows_of(&field, (i % w) as i32, (i / w) as i32)) {
            *solid = 0;
        }
    }
    let mut edge = vec![false; w * h];
    for i in 0..edge.len() {
        if dim.solid[i] != 0 {
            continue;
        }
        let mut adjacent = neighbors(i, w, h);
        let at_cliff = adjacent.clone().any(|j| dim.solid[j] != 0 && dim.elev[j] <= dim.elev[i]);
        edge[i] = at_cliff && adjacent.any(|j| dim.solid[j] == 0 && dim.elev[j] == dim.elev[i]);
    }
    // A second row joins the inside of 45-degree bends by cardinal steps.
    (0..edge.len())
        .map(|i| dim.solid[i] == 0 && (edge[i] || neighbors(i, w, h).any(|j| edge[j] && dim.elev[j] == dim.elev[i])))
        .collect()
}

fn neighbors(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> + Clone {
    [
        (i % w > 0).then(|| i - 1),
        (i % w + 1 < w).then(|| i + 1),
        (i >= w).then(|| i - w),
        (i / w + 1 < h).then(|| i + w),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests;
