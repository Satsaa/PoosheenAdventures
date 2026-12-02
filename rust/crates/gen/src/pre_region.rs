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
    /// Walkable cells on intermediate shelves, including their wider landings.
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
    corners: [usize; 4],
    rx: usize,
    ry: usize,
    /// Recede individual sides within the planned footprint (west, east, north, south).
    inset: [usize; 4],
    shelf: bool,
}

impl Terrace {
    fn new(dim: &Dimension, base: i8, level: i8, bevel: usize) -> Self {
        let drop = lift_of(level.into()) - lift_of(base.into());
        let run = |dx, dy| face_depth(dim, dx, dy, drop) as usize;
        // Room for opposing faces, the cut corner, and a flat interior in both axes.
        let rx = run(1, 0) + bevel + 2;
        let ry = run(0, 1).max(run(0, -1)) + bevel + 2;
        Self {
            level,
            corners: [bevel; 4],
            rx,
            ry,
            inset: [0; 4],
            shelf: false,
        }
    }

    fn place(&self, dim: &mut Dimension, cx: usize, cy: usize, shelves: &mut [bool]) {
        let [w, e, n, s] = self.inset;
        let left = cx as isize - (self.rx - w) as isize;
        let right = cx + self.rx - e;
        let top = cy as isize - (self.ry - n) as isize;
        let bottom = cy + self.ry - s;
        for y in top.max(0) as usize..=bottom.min(dim.h - 1) {
            for x in left.max(0) as usize..=right.min(dim.w - 1) {
                let (lx, rx) = ((x as isize - left) as usize, right - x);
                let (ty, by) = ((y as isize - top) as usize, bottom - y);
                let distances = [lx + ty, rx + ty, rx + by, lx + by];
                if distances.iter().zip(self.corners).all(|(&d, cut)| d >= cut) {
                    let i = y * dim.w + x;
                    dim.elev[i] = self.level;
                    shelves[i] = self.shelf;
                    dim.cut.as_mut().unwrap()[i] = u8::from(distances.iter().zip(self.corners).any(|(&d, cut)| d == cut && cut > 0));
                }
            }
        }
    }
}

// Keep the summit elevation. On selected tall landforms, spend one level of
// the drop on a lower terrace. Set its outer contour beyond the summit toe by
// the run of its own face plus walking space, before tapering individual flanks.
fn add_upland(
    patches: &mut Vec<(usize, usize, Terrace)>,
    x: usize,
    y: usize,
    mut outer: Terrace,
    dim: &Dimension,
    shelf: bool,
    rng: &mut Rng,
) {
    if shelf && outer.level >= 4 {
        let summit = Terrace::new(dim, 3, outer.level, 2);
        let rise = lift_of(3.) - lift_of(2.);
        outer.rx = outer.rx.max(summit.rx + face_depth(dim, 1, 0, rise) as usize + 3);
        outer.ry = outer.ry.max(summit.ry + face_depth(dim, 0, 1, rise) as usize + 3);
        // Keep space on the sheltered sides, while the summit can reach the
        // main cliff on one flank. Some shelves continue around the summit.
        outer.ry += rng.range(1, 5) as usize;
        let margins = [
            outer.rx - summit.rx,
            outer.rx - summit.rx,
            outer.ry - summit.ry,
            outer.ry - summit.ry,
        ];
        let flank = rng.range(0, 3) as usize;
        for (i, &margin) in margins.iter().enumerate() {
            outer.inset[i] = if i == flank && rng.chance(0.7) {
                margin
            } else {
                let (dx, dy) = [(-1, 0), (1, 0), (0, -1), (0, 1)][i];
                let support = face_depth(dim, dx, dy, rise) as usize + 3;
                rng.range(0, margin.saturating_sub(support) as i32) as usize
            };
        }
        outer.level = 3;
        outer.shelf = true;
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
                    headland.shelf = true;
                    let run = face_depth(dim, 0, 1, lift_of(inland_level.into()) - lift_of(2.)) as usize;
                    let inset = shelves.range(0, (headland.ry - summit.ry).saturating_sub(run + 1) as i32) as usize;
                    headland.inset[shelves.range(2, 3) as usize] = inset;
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
                        add_upland(&mut patches, x, offset, t, dim, shelves.chance(0.75), &mut shelves);
                    }
                }
            }
            stations.extend([(outer, offset), (inner, offset)]);
        }
        let margin = patches.iter().map(|(_, _, t)| t.ry).max().unwrap_or(0) + 2;
        let center = plan.height + margin;
        for (x, offset, mut t) in patches {
            if t.shelf {
                // Bevel each shoulder independently. Long headlands have room for a
                // sweeping outer turn even when the summit above has square corners.
                let drop = lift_of(t.level.into()) - lift_of(2.);
                let x_room =
                    t.rx.saturating_sub(t.inset[0].max(t.inset[1]) + face_depth(dim, 1, 0, drop) as usize + 2);
                let y_room =
                    t.ry.saturating_sub(t.inset[2].max(t.inset[3]) + face_depth(dim, 0, 1, drop) as usize + 2);
                let room = x_room.min(y_room).max(1);
                for corner in &mut t.corners {
                    *corner = shelves.range(1, room as i32) as usize;
                }
            }
            plan.terraces.push((x, center + offset, t));
        }
        stations.sort_by_key(|&(x, _)| x);
        plan.sites.extend(stations.into_iter().map(|(x, offset)| (center + offset) * w + x));
        plan.height += 2 * margin + 7;
    }
    plan
}

struct BareTerrain {
    dim: Dimension,
    shelf_ground: Vec<bool>,
    sites: Vec<usize>,
    bank_sites: Vec<(usize, isize)>,
    terraces: Vec<(usize, usize, Terrace)>,
}

fn bare_terrain(seed: u32, kind: DimKind) -> BareTerrain {
    let w = 216;
    let plan = plan_uplands(seed, &blank(kind, 1, 1), w);
    let h = plan.height;
    let mut dim = blank(kind, w, h);
    dim.elev.fill(1);
    let mut water = Rng::new(child_seed(seed, "channel"));
    let mut bed_left: i32 = 101;
    let mut bed_right: i32 = 111;
    let mut shelves = Rng::new(child_seed(seed, "bank-shelves"));
    let interrupted = [shelves.chance(0.48), shelves.chance(0.48)];
    let mut setback = |side: usize| {
        if interrupted[side] && shelves.chance(0.32) {
            1
        } else {
            shelves.range(8, 24)
        }
    };
    let (mut cliff_left, mut cliff_right) = (bed_left - setback(0), bed_right + setback(1));
    let mut targets = [bed_left, bed_right, cliff_left, cliff_right];
    let mut remaining = 0;
    let rise = lift_of(2.);
    let pause = face_depth(&dim, 0, 1, rise) as i32 + face_depth(&dim, 0, -1, rise) as i32 + 2;
    let mut bank_sites = Vec::new();
    let mut shelf_ground = vec![false; w * h];
    for y in 0..h {
        if remaining == 0 {
            let center = water.range(98, 118);
            let half = water.range(3, if y + 32 >= h { 16 } else { 11 });
            let (l, r) = (center - half, center + half);
            // The water and the back cliff have separate destinations. Both move
            // in whole cardinal/diagonal steps; a shared endpoint makes a bluff.
            targets = [l, r, (l - setback(0)).max(62), (r + setback(1)).min(153)];
            remaining = [bed_left, bed_right, cliff_left, cliff_right]
                .into_iter()
                .zip(targets)
                .map(|(a, b)| (b - a).abs())
                .max()
                .unwrap()
                + pause
                + water.range(2, 10);
        }
        remaining -= 1;
        bed_left += (targets[0] - bed_left).signum();
        bed_right += (targets[1] - bed_right).signum();
        cliff_left += (targets[2] - cliff_left).signum();
        cliff_right += (targets[3] - cliff_right).signum();
        let (cliff_left, cliff_right) = (cliff_left as usize, cliff_right as usize);
        shelf_ground[y * w + cliff_left + 1..y * w + bed_left as usize].fill(true);
        shelf_ground[y * w + bed_right as usize + 1..y * w + cliff_right].fill(true);
        if (0..4).any(|band| y == (2 * band + 1) * h / 8) {
            bank_sites.push((y * w + (cliff_left + bed_left as usize) / 2, -1isize));
            bank_sites.push((y * w + (cliff_right + bed_right as usize) / 2, 1isize));
        }
        dim.elev[y * w..=y * w + cliff_left].fill(2);
        dim.elev[y * w + cliff_right..(y + 1) * w].fill(2);
        dim.cut.as_mut().unwrap()[y * w + cliff_left] = 1;
        dim.cut.as_mut().unwrap()[y * w + cliff_right] = 1;
        dim.elev[y * w + bed_left as usize..=y * w + bed_right as usize].fill(0);
        dim.cut.as_mut().unwrap()[y * w + bed_left as usize - 1] = 1;
        dim.cut.as_mut().unwrap()[y * w + bed_right as usize + 1] = 1;
    }

    BareTerrain {
        dim,
        shelf_ground,
        sites: plan.sites,
        bank_sites,
        terraces: plan.terraces,
    }
}

/// Rasterize the terrace footprints directly in playable tile coordinates. A
/// bevel consumes one tile in x per tile in y at every map aspect ratio.
fn projected(seed: u32, width: usize, height: usize) -> Vec<i8> {
    let BareTerrain { dim, terraces, .. } = bare_terrain(seed, DimKind::Overworld);
    let vw = width.max(dim.w);
    let vh = height.max(dim.h);
    let mut rng = Rng::new(child_seed(seed, "terrain-window"));
    let ox = rng.range(0, (vw - width) as i32) as isize;
    let oy = rng.range(0, (vh - height) as i32) as isize;
    // Trace the four bank boundaries in world tiles. Each row moves a boundary
    // by at most one column, even when the map and design have different aspects.
    let mut grid = vec![0; width * height];
    let mut banks = [0isize; 4];
    for y in 0..height {
        let sy = (y + oy as usize) * dim.h / vh;
        let row = &dim.elev[sy * dim.w..(sy + 1) * dim.w];
        let first = |level| row.iter().position(|&z| z == level).unwrap();
        let last = |level| row.iter().rposition(|&z| z == level).unwrap() + 1;
        let target = [
            row.iter().take_while(|&&z| z == 2).count(),
            first(0),
            last(0),
            dim.w - row.iter().rev().take_while(|&&z| z == 2).count(),
        ]
        .map(|x| (x * vw).div_ceil(dim.w) as isize - ox);
        for (edge, goal) in banks.iter_mut().zip(target) {
            *edge = if y == 0 { goal } else { *edge + (goal - *edge).signum() };
        }
        let [a, b, c, d] = banks.map(|x| x.clamp(0, width as isize) as usize);
        let row = &mut grid[y * width..(y + 1) * width];
        row[..a].fill(2);
        row[a..b].fill(1);
        row[c..d].fill(1);
        row[d..].fill(2);
    }
    for (cx, cy, t) in terraces {
        let [w, e, n, s] = t.inset;
        let scale_x = |x: isize| (x as f64 * vw as f64 / dim.w as f64).round() as isize - ox;
        let scale_y = |y: isize| (y as f64 * vh as f64 / dim.h as f64).round() as isize - oy;
        let left = scale_x(cx as isize - (t.rx - w) as isize);
        let right = scale_x((cx + t.rx - e + 1) as isize) - 1;
        let top = scale_y(cy as isize - (t.ry - n) as isize);
        let bottom = scale_y((cy + t.ry - s + 1) as isize) - 1;
        let scale = (vw as f64 / dim.w as f64).min(vh as f64 / dim.h as f64);
        let [nw, ne, se, sw] = t.corners.map(|c| (c as f64 * scale).round() as isize);
        for y in top.max(0)..=bottom.min(height as isize - 1) {
            let a = left + (nw - (y - top)).max(sw - (bottom - y)).max(0);
            let b = right - (ne - (y - top)).max(se - (bottom - y)).max(0);
            let (a, b) = (a.max(0), b.min(width as isize - 1));
            if a <= b {
                grid[y as usize * width + a as usize..=y as usize * width + b as usize].fill(t.level);
            }
        }
    }
    grid
}

pub(crate) fn tile_levels(seed: u32, w: usize, h: usize, ctx: &crate::blueprint::Ctx, under: bool) -> Vec<i8> {
    use crate::spatial::{SH, SW};
    if let Some(t) = ctx.landscape.as_ref() {
        return if under { t.cave_elev.clone() } else { t.elev.clone() };
    }
    let s = &ctx.settings;
    let sea = &ctx.shape.sea;
    let left = usize::from(sea.w) * s.ocean_size as usize * SW;
    let top = usize::from(sea.n) * s.ocean_size as usize * SH;
    let (width, height) = (s.world_w as usize * SW, s.world_h as usize * SH);
    placed_levels(seed, w, h, left, top, width, height, under)
}

fn placed_levels(seed: u32, w: usize, h: usize, left: usize, top: usize, width: usize, height: usize, under: bool) -> Vec<i8> {
    let grid = projected(seed, width, height);
    let shift = usize::from(under);
    (0..w * h)
        .map(|i| {
            let x = (i % w + shift).saturating_sub(left).min(width - 1);
            let y = (i / w + shift).saturating_sub(top).min(height - 1);
            grid[y * width + x] + i8::from(!under)
        })
        .collect()
}

pub(crate) fn screen_levels(seed: u32, gw: usize, gh: usize, rect: &crate::spatial::Rect, under: bool) -> Vec<i8> {
    use crate::spatial::{SH, SW};
    let (width, height) = ((rect.x1 + 1 - rect.x0) * SW, (rect.y1 + 1 - rect.y0) * SH);
    let stride = gw * SW;
    let grid = placed_levels(seed, stride, gh * SH, rect.x0 * SW, rect.y0 * SH, width, height, under);
    (0..gw * gh)
        .map(|sc| {
            let start = (sc / gw * SH) * stride + sc % gw * SW;
            let mut sum = 0;
            for dy in 0..SH {
                let i = start + dy * stride;
                sum += grid[i..i + SW].iter().map(|&v| v as usize).sum::<usize>();
            }
            ((sum + SW * SH / 2) / (SW * SH)) as i8
        })
        .collect()
}

/// Generate bare terrain and classify its traversable cliff rims for inspection.
pub fn generate(seed: u32, kind: DimKind) -> Landscape {
    let BareTerrain {
        mut dim,
        mut shelf_ground,
        mut sites,
        bank_sites,
        terraces,
    } = bare_terrain(seed, kind);
    for (x, y, t) in terraces {
        t.place(&mut dim, x, y, &mut shelf_ground);
    }
    let w = dim.w;
    let rim = open_terrain(&mut dim, &shelf_ground);
    for (i, step) in bank_sites {
        // A taper can put the nominal station inside a wall. Stay on this
        // bank and use the first whole tile inland on the same row.
        let mut j = i;
        while dim.solid[j] != 0 {
            j = j
                .checked_add_signed(step)
                .filter(|k| k / w == i / w)
                .expect("bank has inland floor");
        }
        sites.push(j);
    }
    Landscape { dim, sites, rim }
}

pub(crate) fn whole_top(lows: &[Low]) -> bool {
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
fn open_terrain(dim: &mut Dimension, shelves: &[bool]) -> Vec<bool> {
    let (w, h) = (dim.w, dim.h);
    let field = frozen_field(dim);
    for (i, solid) in dim.solid.iter_mut().enumerate() {
        if dim.elev[i] > 0 && whole_top(&lows_of(&field, (i % w) as i32, (i / w) as i32)) {
            *solid = 0;
        }
    }
    // Expose the actual usable shelf footprint for later region placement.
    (0..shelves.len())
        .map(|i| {
            shelves[i] && dim.solid[i] == 0 && neighbors(i, w, h).any(|j| shelves[j] && dim.solid[j] == 0 && dim.elev[i] == dim.elev[j])
        })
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
