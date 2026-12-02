use super::{adjacent, Landscape, DRY, LAKE, OCEAN, RIVER};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

pub(super) struct Drainage {
    pub spill: Vec<i16>,
    pub next: Vec<Option<usize>>,
    pub area: Vec<u32>,
}

// Priority flood finds the lowest outlet over the rim of every depression.
// On flats the earlier flood parent breaks ties toward that outlet.
pub(super) fn route(bed: &[i16], w: usize, h: usize) -> Drainage {
    let n = bed.len();
    let mut spill = vec![i16::MAX; n];
    let mut next = vec![None; n];
    let mut queue = BinaryHeap::new();
    for i in 0..n {
        if i < w || i >= n - w || i % w == 0 || i % w == w - 1 {
            spill[i] = bed[i].max(0);
            queue.push(Reverse((spill[i], i)));
        }
    }
    let mut order = Vec::with_capacity(n);
    while let Some(Reverse((height, i))) = queue.pop() {
        order.push(i);
        for j in adjacent(i, w, n) {
            if spill[j] == i16::MAX {
                spill[j] = height.max(bed[j]);
                next[j] = Some(i);
                queue.push(Reverse((spill[j], j)));
            }
        }
    }
    debug_assert_eq!(order.len(), w * h);
    let mut area = vec![1u32; n];
    for i in order.into_iter().rev() {
        if next[i].is_some() {
            // On an open slope, partition runoff between its downhill
            // directions. Always choosing the steepest cardinal neighbor
            // sends parallel streams down entire columns of a hillside.
            let choices = adjacent(i, w, n).filter(|&j| spill[j] < spill[i]);
            let weight = |j: usize| u64::from(spill[i].abs_diff(spill[j])).pow(2);
            let sum: u64 = choices.clone().map(weight).sum();
            if sum > 0 {
                let mut h = (i as u32).wrapping_mul(0x9e3779b9) ^ (bed[i] as u32).rotate_left(16);
                h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
                h ^= h >> 13;
                let mut pick = u64::from(h) * sum / (1u64 << 32);
                for j in choices {
                    if pick < weight(j) {
                        next[i] = Some(j);
                        break;
                    }
                    pick -= weight(j);
                }
            }
            area[next[i].unwrap()] += area[i];
        }
    }
    Drainage { spill, next, area }
}

#[cfg(test)]
pub(super) fn finish(bed: Vec<i16>, w: usize, h: usize) -> Landscape {
    with_streams(bed, w, h, 2, 1)
}
pub(super) fn with_streams(bed: Vec<i16>, w: usize, h: usize, rivers: u32, width_scale: u32) -> Landscape {
    let n = bed.len();
    let Drainage { spill, next, area } = route(&bed, w, h);
    let mut water = vec![DRY; n];
    // Only the sea reaches a boundary at datum zero. An inland sink retains
    // the surface elevation of its spillway even if its bed is below the sea.
    let mut coast = VecDeque::new();
    for i in 0..n {
        if spill[i] == 0 && bed[i] <= 0 && (i < w || i >= n - w || i % w == 0 || i % w == w - 1) {
            water[i] = OCEAN;
            coast.push_back(i);
        }
    }
    while let Some(i) = coast.pop_front() {
        for j in adjacent(i, w, n) {
            if water[j] == DRY && bed[j] <= 0 {
                water[j] = OCEAN;
                coast.push_back(j);
            }
        }
    }
    for i in 0..n {
        if water[i] == DRY && spill[i] > bed[i] {
            water[i] = LAKE;
        }
    }
    // Accumulated runoff identifies tributaries. Width grows with upstream
    // area. The banks bound inundation at the channel's own surface height.
    let threshold = if rivers == 0 { u32::MAX } else { ((n as u32 / 310).clamp(42, 300) * 2 / rivers).max(10) };
    let mut surface = spill.clone();
    for i in 0..n {
        if area[i] >= threshold && water[i] == DRY {
            water[i] = RIVER;
        }
    }
    // Channel depth increases with discharge. An upstream lake or
    // tributary limits the stage at the next tile, including on a flat sill.
    let mut ceiling = vec![i16::MAX; n];
    let mut wet: Vec<_> = (0..n).filter(|&i| water[i] != DRY).collect();
    wet.sort_unstable_by_key(|&i| area[i]);
    for i in wet {
        if water[i] == RIVER {
            let depth = (8.0 * (f64::from(area[i]) / f64::from(threshold)).sqrt()).min(50.0) as i16;
            surface[i] = bed[i].saturating_add(depth).min(ceiling[i]);
        }
        if let Some(j) = next[i] {
            ceiling[j] = ceiling[j].min(surface[i]);
        }
    }
    for i in 0..n {
        if area[i] < threshold || bed[i] != spill[i] || water[i] != RIVER {
            continue;
        }
        let width = ((f64::from(area[i]) / f64::from(threshold)).sqrt() * 0.55 * f64::from(width_scale)) as usize;
        let d = next[i].unwrap_or(i);
        let horizontal = d / w != i / w;
        for sign in [-1, 1] {
            let mut j = i;
            for _ in 0..width {
                let step = if horizontal { sign } else { sign * w as isize };
                let Some(k) = j.checked_add_signed(step) else {
                    break;
                };
                if k >= n
                    || (horizontal && k / w != i / w)
                    || water[k] != DRY
                    || bed[k] >= surface[i]
                    || surface[k] > surface[i]
                    || bed[i] - bed[k] > 64
                {
                    break;
                }
                water[k] = RIVER;
                surface[k] = surface[i];
                j = k;
            }
        }
    }
    Landscape {
        width: w,
        height: h,
        bed,
        water,
        surface,
        downstream: next,
        catchment: area,
    }
}
