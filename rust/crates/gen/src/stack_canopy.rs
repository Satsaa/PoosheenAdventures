//! Biome-driven canopy: solid stands with open, connected glades and trails.
//! Nothing here knows a biome or tree id. Art and spacing come from `BiomeDef.canopy`.
use content::Canopy;
use pcore::rng::{child_seed, value_noise};
use pcore::types::Dimension;

use crate::flowers::around;
use crate::stack_base::ST;

/// Expand a protected point into an irregular clearing, never smaller than its stated radius.
fn clearing(keep: &mut [bool], w: usize, h: usize, i: usize, radius: f64, seed: u32) {
    let (x, y) = (i % w, i / w);
    let bound = (radius + 1.0).ceil() as usize;
    for yy in y.saturating_sub(bound)..=(y + bound).min(h - 1) {
        for xx in x.saturating_sub(bound)..=(x + bound).min(w - 1) {
            let edge = radius + value_noise(seed, xx as f64 / 3.0, yy as f64 / 3.0);
            if (xx.abs_diff(x).pow(2) + yy.abs_diff(y).pow(2)) as f64 <= edge * edge {
                keep[yy * w + xx] = true;
            }
        }
    }
}

/// Reusable flood scratch: a tree may replace free space only if its open cardinal neighbours
/// can still reach one another. This is the walking adjacency used by `routes::walking_areas`
/// and zone construction. Unlike the scattered-prop eight-neighbour rule, it permits adjoining
/// trees, including merging stands, but never seals a neck or strands a tile inside a stand.
struct Connectivity {
    seen: Vec<u32>,
    serial: u32,
    todo: Vec<usize>,
}

impl Connectivity {
    fn new(n: usize) -> Self {
        Self {
            seen: vec![0; n],
            serial: 0,
            todo: Vec::new(),
        }
    }

    /// Called with the candidate already solid; barriers are never part of a detour.
    fn joined(&mut self, dim: &Dimension, i: usize, blocked: impl Fn(usize) -> bool) -> bool {
        let open = |j| dim.solid[j] == 0 && !blocked(j);
        let neighbours: Vec<_> = around(dim.w, dim.h, i).filter(|&j| open(j)).collect();
        if neighbours.len() < 2 {
            return true;
        }
        self.serial += 1;
        self.todo.clear();
        self.todo.push(neighbours[0]);
        self.seen[neighbours[0]] = self.serial;
        let mut left = neighbours.len() - 1;
        let mut head = 0;
        while head < self.todo.len() {
            let from = self.todo[head];
            head += 1;
            for j in around(dim.w, dim.h, from) {
                if self.seen[j] == self.serial || !open(j) {
                    continue;
                }
                self.seen[j] = self.serial;
                if neighbours.contains(&j) {
                    left -= 1;
                    if left == 0 {
                        return true;
                    }
                }
                self.todo.push(j);
            }
        }
        false
    }
}

pub(crate) fn fill(st: &mut ST, region: usize, ground: u8, canopy: &Canopy) {
    let coverage = (canopy.coverage * st.scenery).min(1.0);
    if coverage <= 0.0 || canopy.props.is_empty() {
        return;
    }
    // Draw once, then use spatial noise: thinning coverage changes a stand's boundary, not the
    // spacing between trunks. The same seeds and settings always give the same stand and art.
    let seed = st.rng.int(u32::MAX as usize) as u32;
    let edge_seed = child_seed(seed, "clearings");
    let (w, h) = (st.w, st.h);
    let mut keep = vec![false; w * h];
    for i in 0..keep.len() {
        if st.reserved[i] != 0 || st.barriers.contains_key(&i) || content::is_stairs(st.dim.ground[i]) {
            clearing(&mut keep, w, h, i, canopy.trail_radius, edge_seed);
        }
    }
    for &i in st.anchors.keys() {
        clearing(&mut keep, w, h, i, canopy.clearing_radius, edge_seed);
    }
    for o in &st.dim.objects {
        let i = o.y as usize * w + o.x as usize;
        clearing(&mut keep, w, h, i, canopy.clearing_radius, edge_seed);
    }
    // Preserve every currently possible registry move, including its line through free space.
    // A bounding rectangle contains the supercover used by Reach for both rays and discs.
    for hop in crate::routes::hops(&st.dim, |j| st.barriers.contains_key(&j)) {
        let (ax, ay) = (hop.from % w, hop.from / w);
        let (bx, by) = (hop.to % w, hop.to / w);
        for y in ay.min(by)..=ay.max(by) {
            for x in ax.min(bx)..=ax.max(bx) {
                keep[y * w + x] = true;
            }
        }
    }
    let mut candidates = Vec::new();
    let mut eligible = vec![false; w * h];
    let tile_ctx = shape::tileset::tile_ctx(&st.dim);
    for &i in &st.interior[region] {
        if keep[i] || st.dim.solid[i] != 0 || st.dim.deco[i] != 0 || st.dim.ground[i] != ground || st.border[i] != 0 {
            continue;
        }
        // Keep existing contacts with other regions; water entrances can be attached later.
        // Internal paths already have the data-driven margin above, so do not pad them twice.
        if around(w, h, i).any(|j| st.owner[j] != region as i16) {
            continue;
        }
        // Use the prop registry's own fit rules. A tree that settling would remove or turn
        // into a rock is not a canopy tile, and must not leave an invisible solid footprint.
        if !canopy
            .props
            .iter()
            .all(|&id| content::prop(id).is_some_and(|p| p.on.contains(&st.dim.kind) && p.needs.iter().all(|&n| (shape::tileset::need(n).holds)(&tile_ctx, i))))
        {
            continue;
        }
        eligible[i] = true;
        let noise = value_noise(seed, (i % w) as f64 / canopy.scale, (i / w) as f64 / canopy.scale);
        if noise > 1.0 - coverage {
            candidates.push((i, noise));
        }
    }
    drop(tile_ctx);
    // Grow from the heart of each mass. Sorting by tile breaks equal-noise ties explicitly.
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut connectivity = Connectivity::new(keep.len());
    let mut planted = vec![false; w * h];
    for (i, _) in candidates {
        st.dim.solid[i] = 1;
        if connectivity.joined(&st.dim, i, |j| st.barriers.contains_key(&j)) {
            st.dim.deco[i] = *st.rng.pick(canopy.props);
            planted[i] = true;
        } else {
            st.dim.solid[i] = 0;
        }
    }
    finish_stands(st, canopy, &mut eligible, &mut planted);
}

/// The same census that assigns rewards to terrain cul-de-sacs also governs scenery. New empty
/// spurs are absorbed into the stand when every tile fits; otherwise remove just the new trees
/// beside them to make a glade. Existing terrain, paths, movement lines and features stay intact.
fn finish_stands(st: &mut ST, canopy: &Canopy, eligible: &mut [bool], planted: &mut [bool]) {
    use crate::cul_de_sacs::{find, has_reward, leads_on, tile, NOTABLE};
    let n = st.w * st.h;
    let mut leads = vec![false; n];
    for o in &st.dim.objects {
        let i = tile(&st.dim, o);
        leads[i] |= leads_on(o);
    }
    let mut connectivity = Connectivity::new(n);
    loop {
        let mut changed = false;
        let spurs = find(st.w, n, &|i| st.dim.solid[i] == 0, &|i| leads[i]);
        for c in spurs {
            if c.len < NOTABLE || has_reward(&st.dim, &c) {
                continue;
            }
            if !c.tiles.iter().any(|&i| around(st.w, st.h, i).any(|j| planted[j])) {
                continue; // scenery did not make this terrain passage
            }
            let mut closed = Vec::new();
            let mut can_close = c.tiles.iter().all(|&i| eligible[i]);
            if can_close {
                // Earlier widening can make a census entry into a through route. Prune from
                // the tips and verify each removal against the current map, including gates.
                for &i in c.tiles.iter().rev() {
                    st.dim.solid[i] = 1;
                    closed.push(i);
                    if !connectivity.joined(&st.dim, i, |j| st.barriers.contains_key(&j)) {
                        can_close = false;
                        break;
                    }
                }
                if !can_close {
                    for i in closed {
                        st.dim.solid[i] = 0;
                    }
                }
            }
            if can_close {
                for i in c.tiles {
                    st.dim.solid[i] = 1;
                    st.dim.deco[i] = *st.rng.pick(canopy.props);
                    planted[i] = true;
                    changed = true;
                }
            } else {
                for i in c.tiles {
                    for j in around(st.w, st.h, i) {
                        // A census branch may pass through a closed gate. Reopen only trees
                        // attached to walkable floor, never an isolated pocket beside a gate.
                        if planted[j] && around(st.w, st.h, j).any(|k| st.dim.solid[k] == 0 && !st.barriers.contains_key(&k)) {
                            st.dim.solid[j] = 0;
                            st.dim.deco[j] = 0;
                            planted[j] = false;
                            // This widening is permanent: a later census cannot fill it again.
                            // Each tile can only go free -> tree -> permanently free, so cleanup
                            // terminates even when widening reveals another branch.
                            eligible[j] = false;
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
#[path = "stack_canopy_tests.rs"]
mod tests;
