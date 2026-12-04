//! Reserve cliff footprints on the actual terrain. Join disconnected walkable tops
//! through their nearest faces, using only cells the progression graph already allows.
use crate::stack_base::ST;
use content::{tile, D, T};
use shape::shape::wall_cut_at;

pub(crate) fn neighbors(i: usize, w: usize, n: usize) -> impl Iterator<Item = usize> {
    [
        (!i.is_multiple_of(w)).then(|| i - 1),
        (i % w + 1 < w).then(|| i + 1),
        i.checked_sub(w),
        (i + w < n).then_some(i + w),
    ]
    .into_iter()
    .flatten()
}

fn fits_cut(dim: &pcore::types::Dimension, i: usize) -> bool {
    wall_cut_at(dim, i)
        && !crate::settle_shape::jamb(dim, i)
        && !shape::shape::thin_at(dim, i, 1.0)
        && crate::settle_shape::diag_room(dim, i)
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while i != parent[i] {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

// A waterfall spans the channel. If its water would overtop a bank, keep the
// stream low and route it around the protruding rock where the channel has room.
fn fit_stream(
    dim: &mut pcore::types::Dimension,
    river: &mut [i16],
    flow: &mut [u8],
    start: usize,
    level: i8,
    changed: &mut Vec<usize>,
) -> bool {
    let dir = flow[start];
    let across = if dir % 2 == 1 { 1 } else { dim.w as isize };
    let mut section = vec![start];
    if dir != 0 {
        for delta in [-across, across] {
            let mut i = start;
            while let Some(j) = i.checked_add_signed(delta) {
                if j >= flow.len()
                    || (across == 1 && j / dim.w != start / dim.w)
                    || flow[j] == 0
                    || flow[j] % 2 != dir % 2
                    || !tile(dim.ground[j]).liquid
                {
                    break;
                }
                section.push(j);
                i = j;
            }
        }
    }
    let lower_shore = section
        .iter()
        .any(|&i| neighbors(i, dim.w, flow.len()).any(|j| !tile(dim.ground[j]).liquid && dim.elev[j] < level));
    if lower_shore {
        let adjoining: Vec<_> = neighbors(start, dim.w, flow.len()).filter(|&j| river[j] == river[start]).collect();
        let Some(&first) = adjoining.first() else { return false };
        let mut around = vec![first];
        let mut k = 0;
        while k < around.len() {
            for j in neighbors(around[k], dim.w, flow.len()) {
                if j != start
                    && (j % dim.w).abs_diff(start % dim.w) <= 1
                    && (j / dim.w).abs_diff(start / dim.w) <= 1
                    && river[j] == river[start]
                    && !around.contains(&j)
                {
                    around.push(j);
                }
            }
            k += 1;
        }
        if section.len() < 2 || adjoining.iter().any(|j| !around.contains(j)) {
            return false;
        }
        dim.ground[start] = if dim.kind == pcore::types::DimKind::Underworld {
            T::CAVE
        } else {
            T::STONE
        };
        dim.elev[start] = level;
        river[start] = 0;
        flow[start] = 0;
        if let Some(f) = &mut dim.flow {
            f[start] = 0;
        }
    } else {
        for j in section {
            if dim.elev[j] < level {
                dim.elev[j] = level;
                changed.push(j);
            }
        }
    }
    true
}

/// Water was levelled on the wall crests before the wall at `i` ended at its
/// footing. Where that footing is now the water's lower bank, the water the crest
/// held up comes down to the footing, so a stream never stands above the rock
/// beside it. Only water whose own bed lies that low moves; the rest stands at
/// the lip of a fall. The lowered tiles go to `changed`, so the banks they expose
/// are settled in turn.
fn lower_held_water(dim: &mut pcore::types::Dimension, bed: &[i8], i: usize, changed: &mut Vec<usize>) {
    let n = dim.w * dim.h;
    let low = dim.elev[i];
    let mut todo: Vec<usize> = neighbors(i, dim.w, n)
        .filter(|&j| tile(dim.ground[j]).liquid && dim.elev[j] > low && bed[j] <= low)
        .collect();
    while let Some(j) = todo.pop() {
        let level = dim.elev[j];
        if level <= low {
            continue;
        }
        dim.elev[j] = low;
        changed.push(j);
        todo.extend(neighbors(j, dim.w, n).filter(|&k| tile(dim.ground[k]).liquid && dim.elev[k] == level && bed[k] <= low));
    }
}

/// Fit the coastline and the masonry footprint around the fixed landforms.
pub(crate) fn fit_coast(st: &mut ST) {
    use shape::shape::{frozen_field, is_wall_g, step_mask, thin_pairs};
    let Some(bed) = &st.terrain else { return };
    let dim = &mut st.dim;
    let n = dim.w * dim.h;
    let mut walk = dim.solid.clone();
    dim.solid.fill(1);
    let reach = frozen_field(dim).max_reach().max(1);
    let mut candidates: Vec<_> = step_mask(dim, reach)
        .into_iter()
        .enumerate()
        .filter_map(|(i, f)| (f != 0 && dim.solid[i] != 0 && !tile(dim.ground[i]).liquid).then_some(i))
        .collect();
    let mut foundation = vec![false; n];
    while !candidates.is_empty() {
        let mut next = Vec::new();
        for &i in &candidates {
            for (a, b, _) in thin_pairs(dim, i, 0.) {
                let mut changed = false;
                for j in [a, b] {
                    if dim.ground[j] == T::DEEP && walk[j] != 0 && st.reserved[j] == 0 && bed[j] > dim.elev[j] {
                        dim.elev[j] = bed[j];
                        dim.ground[j] = T::STONE;
                        st.fill_at[j] = -1;
                    } else if st.river[j] != 0 && tile(dim.ground[j]).liquid && bed[j] > dim.elev[j] {
                        // A stream crossing a crest must stay on the crest until its fall.
                        if st.reserved[j] != 0
                            || st.barriers.contains_key(&j)
                            || !fit_stream(dim, &mut st.river, &mut st.flow, j, bed[j], &mut next)
                        {
                            continue;
                        }
                    } else if is_wall_g(dim.ground[i])
                        && st.owner[i] == st.owner[j]
                        && bed[i] == bed[j]
                        && !tile(dim.ground[j]).liquid
                        && walk[j] != 0
                        && st.reserved[j] == 0
                        && !foundation[j]
                        && !is_wall_g(dim.ground[j])
                        && st.owner[i] >= 0
                    {
                        dim.elev[j] = dim.elev[i];
                        dim.ground[j] = dim.ground[i];
                        walk[j] = 1;
                        st.border[j] = 1;
                        dim.deco[j] = 0;
                    } else {
                        continue;
                    }
                    next.push(j);
                    next.push(i);
                    changed = true;
                    break;
                }
                if !changed && is_wall_g(dim.ground[i]) {
                    // The natural escarpment already closes this side. End the added
                    // masonry at its footing instead of cutting into the escarpment.
                    dim.elev[i] = bed[i];
                    dim.ground[i] = if dim.kind == pcore::types::DimKind::Underworld {
                        T::CAVE
                    } else {
                        T::STONE
                    };
                    foundation[i] = true;
                    next.push(i);
                    lower_held_water(dim, bed, i, &mut next);
                } else if !changed && (st.reserved[i] == 0 || (walk[i] != 0 && !st.barriers.contains_key(&i))) && !tile(dim.ground[i]).liquid {
                    // Natural ground too narrow for its faces that nothing beside it can widen
                    // (a stream that can neither rise to its bed nor close, ground at its own
                    // level) comes down to the higher of the two lower sides, instead of being
                    // left as a sliver of closed rock with no top. So does closed ground a way
                    // was carved beside (a gate keeps its tile).
                    let low = dim.elev[a].max(dim.elev[b]);
                    if low < dim.elev[i] {
                        dim.elev[i] = low;
                        next.push(i);
                    }
                }
            }
        }
        if next.is_empty() {
            break;
        }
        // A new shoreline or wall foot can expose a cross-section at either end.
        let mut affected = vec![0u8; n];
        for i in next {
            let (x, y) = (i % dim.w, i / dim.w);
            for t in x.saturating_sub(reach as usize)..=(x + reach as usize).min(dim.w - 1) {
                affected[y * dim.w + t] = 1;
            }
            for t in y.saturating_sub(reach as usize)..=(y + reach as usize).min(dim.h - 1) {
                affected[t * dim.w + x] = 1;
            }
        }
        candidates = affected
            .into_iter()
            .enumerate()
            .filter_map(|(i, f)| (f != 0 && dim.solid[i] != 0 && !tile(dim.ground[i]).liquid).then_some(i))
            .collect();
    }
    dim.solid = walk;
}

/// The one way a native cliff tile climbs, when it is a straight face: every wall sector of
/// the tile faces the same cardinal direction (no corner, no diagonal run). A staircase is
/// only cut through such tiles, so it is a straight flight square to its wall.
pub(crate) fn straight_facing(layer: &pterrain::art::Layer, i: usize) -> Option<(i32, i32)> {
    let mut facing = None;
    for s in layer.recipe(layer.tile_id(i)).tile.sectors.iter().filter(|s| s.wall) {
        let f = s.facing();
        if (f.0 != 0) == (f.1 != 0) || facing.is_some_and(|g| g != f) {
            return None;
        }
        facing = Some(f);
    }
    facing
}

/// Widen a chosen crossing with complete parallel lanes between the same two flood-filled
/// landings, each the crossing moved straight across its run: the flight stays a rectangle
/// square to its wall. A lane stops at a gate, structure, wet bank, a turn of the face or
/// another flight.
fn widen_crossing(
    st: &ST,
    face: &[bool],
    facing: &[Option<(i32, i32)>],
    terminal: &[bool],
    label: &[usize],
    chain: &[usize],
    ramp: &mut [Option<(i32, i32)>],
) {
    if chain.len() < 3 || chain.iter().any(|&i| terminal[i]) {
        return;
    }
    let w = st.w;
    let (a, b) = (chain[0], chain[chain.len() - 1]);
    if face[a] || face[b] || st.dim.elev[a] == st.dim.elev[b] {
        return;
    }
    let across_x = (a / w).abs_diff(b / w) > (a % w).abs_diff(b % w);
    // Site-dependent width of 2..6 tiles, limited by available land.
    let site = (a as u32) ^ (b as u32).rotate_left(5);
    let width = 2 + ((site.wrapping_mul(2654435761) >> 12) % 5) as usize;
    let up = ramp[chain[1]];
    let shifted = |across: isize| -> Option<Vec<usize>> {
        let (dx, dy) = if across_x { (across, 0) } else { (0, across) };
        chain
            .iter()
            .map(|&i| {
                let x = (i % w).checked_add_signed(dx)?;
                let y = (i / w).checked_add_signed(dy)?;
                (x < w && y < st.h).then_some(y * w + x)
            })
            .collect()
    };
    let lane_at = |ramp: &[Option<(i32, i32)>], across: isize, side: isize| -> Option<Vec<usize>> {
        let lane = shifted(across)?;
        // (nor does it touch another flight beyond it: flights never merge into one that is not a rectangle)
        let beyond = shifted(across + side);
        let safe = |j: usize| {
            st.owner[j] == st.owner[a]
                && st.dim.solid[j] == 0
                && !terminal[j]
                && st.reserved[j] == 0
                && st.bridge[j] == 0
                && st.river[j] == 0
                && !tile(st.dim.ground[j]).built
                && !tile(st.dim.ground[j]).liquid
        };
        let last = lane.len() - 1;
        let steps = (1..last).all(|n| {
            let j = lane[n];
            safe(j)
                && face[j]
                && ramp[j].is_none()
                && beyond.as_ref().is_none_or(|b| ramp[b[n]].is_none())
                && (facing[j] == facing[chain[n]] || facing[chain[n]].is_none())
                && st.dim.elev[j] == st.dim.elev[chain[n]]
        });
        let ends = [0, last].into_iter().all(|n| safe(lane[n]) && !face[lane[n]] && label[lane[n]] == label[chain[n]]);
        (steps && ends).then_some(lane)
    };
    let mut extended = 1;
    let mut reach = [0isize; 2];
    let mut open = [true; 2];
    while extended < width && open.iter().any(|&o| o) {
        for (k, side) in [-1isize, 1].into_iter().enumerate() {
            if extended >= width || !open[k] {
                continue;
            }
            let Some(lane) = lane_at(ramp, reach[k] + side, side) else {
                open[k] = false;
                continue;
            };
            for &j in &lane[1..lane.len() - 1] {
                ramp[j] = up;
            }
            reach[k] += side;
            extended += 1;
        }
    }
}

/// A new flight beside one already laid keeps every flight a rectangle: nothing laid beside it,
/// or a whole flight of the same span climbing the same way (the two are then one wider flight).
/// `run` goes from one landing to the other, a tile at a time along `(dx, dy)`.
fn beside_fits(stairs: &[Option<(i32, i32)>], w: usize, h: usize, run: &[usize], (dx, dy): (isize, isize), up: (i32, i32)) -> bool {
    let at = |i: usize, ox: isize, oy: isize| {
        let (x, y) = ((i % w) as isize + ox, (i / w) as isize + oy);
        if x >= 0 && y >= 0 && x < w as isize && y < h as isize {
            stairs[y as usize * w + x as usize]
        } else {
            None
        }
    };
    let (first, last) = (run[0], run[run.len() - 1]);
    [(dy, -dx), (-dy, dx)].into_iter().all(|(sx, sy)| {
        let beside: Vec<_> = run.iter().map(|&i| at(i, sx, sy)).collect();
        beside.iter().all(Option::is_none)
            || (beside.iter().all(|&b| b == Some(up)) && at(first, sx - dx, sy - dy).is_none() && at(last, sx + dx, sy + dy).is_none())
    })
}

/// The tiles of the flight `i` is a step of: the 4-connected tiles climbing its way.
fn same_flight(flights: &[Option<(i32, i32)>], w: usize, i: usize) -> Vec<usize> {
    let n = flights.len();
    let mut cells = vec![i];
    let mut k = 0;
    while k < cells.len() {
        let t = cells[k];
        k += 1;
        for j in neighbors(t, w, n) {
            if flights[j] == flights[i] && !cells.contains(&j) {
                cells.push(j);
            }
        }
    }
    cells
}

/// Whether the flight `i` is a step of is a rectangle.
fn flight_is_rect(flights: &[Option<(i32, i32)>], w: usize, i: usize) -> bool {
    let cells = same_flight(flights, w, i);
    let (x0, x1) = (cells.iter().map(|c| c % w).min().unwrap(), cells.iter().map(|c| c % w).max().unwrap());
    let (y0, y1) = (cells.iter().map(|c| c / w).min().unwrap(), cells.iter().map(|c| c / w).max().unwrap());
    cells.len() == (x1 - x0 + 1) * (y1 - y0 + 1)
}

pub(crate) fn shape_routes(st: &mut ST) {
    let dim = &mut st.dim;
    let (w, h) = (dim.w, dim.h);
    let n = w * h;

    let mut face = vec![false; n];
    // (native terrain: the way each straight face climbs; a corner or diagonal face has none)
    let mut facing = vec![None; n];
    // (and the axes its straight wall sectors climb along: bit 0 east-west, bit 1 north-south)
    let mut axes = vec![0u8; n];
    // (and the way up its wall sectors point to together: a sector's normal points uphill)
    let mut slope = vec![(0i32, 0i32); n];
    if let (Some(wall), Some(bytes)) = (&st.wall, dim.terrain_tiles.as_deref()) {
        let layer = pterrain::art::Layer::decode(bytes).expect("generated native terrain");
        for i in 0..n {
            if wall[i] {
                facing[i] = straight_facing(&layer, i);
                for s in layer.recipe(layer.tile_id(i)).tile.sectors.iter().filter(|s| s.wall) {
                    let (fx, fy) = s.facing();
                    slope[i].0 += fx;
                    slope[i].1 += fy;
                    axes[i] |= match s.facing() {
                        (_, 0) => 1,
                        (0, _) => 2,
                        _ => 0,
                    };
                }
            }
        }
    }
    if let Some(wall) = &st.wall {
        // Native terrain: its own wall tiles are the faces, diagonal runs included.
        for i in 0..n {
            face[i] = wall[i] && dim.solid[i] == 0 && !tile(dim.ground[i]).liquid;
        }
    } else {
        let passable = dim.solid.clone();
        dim.solid.fill(1);
        let mut cut = canon::U8a::new(n);
        for i in 0..n {
            if fits_cut(dim, i) {
                cut[i] = 1;
            }
        }
        dim.cut = Some(cut);
        let field = shape::shape::frozen_field(dim);
        let near = shape::shape::step_mask(dim, field.max_reach().max(1));
        for i in 0..n {
            if passable[i] == 0 && near[i] != 0 && !tile(dim.ground[i]).liquid {
                let lows = shape::shape::lows_of(&field, (i % w) as i32, (i / w) as i32);
                face[i] = !crate::pre_region::whole_top(&lows);
            }
        }
        dim.solid = passable;
    }

    // Treat gate mouths as terminals, so a staircase can meet a gate but never
    // open a way around it. Water and bridge surfaces have their own traversal.
    let mut terminal = vec![false; n];
    for &gate in st.barriers.keys() {
        terminal[gate] = true;
        for t in neighbors(gate, w, n) {
            terminal[t] = true
        }
    }
    for mouths in &st.mouths {
        for &i in mouths {
            terminal[i] = true
        }
    }
    let mut label = vec![usize::MAX; n];
    let mut queue = Vec::new();
    let mut groups = Vec::new();
    let passable = |i: usize| dim.solid[i] == 0 && !st.barriers.contains_key(&i);
    let landing = |i: usize| !face[i] || terminal[i] || tile(dim.ground[i]).liquid || st.bridge[i] != 0;
    for start in 0..n {
        if label[start] != usize::MAX || !passable(start) || !landing(start) {
            continue;
        }
        let id = groups.len();
        groups.push(id);
        label[start] = id;
        let mut cursor = queue.len();
        queue.push(start);
        while cursor < queue.len() {
            let i = queue[cursor];
            cursor += 1;
            for j in neighbors(i, w, n) {
                if label[j] == usize::MAX && passable(j) && landing(j) && st.owner[j] == st.owner[i] && dim.elev[i] == dim.elev[j] {
                    label[j] = id;
                    queue.push(j);
                }
            }
        }
    }
    // Every crossing is a straight run square to its wall: from a landing, straight across
    // face tiles that all climb along the run (native: straight faces turned that way), to a
    // landing of another group. Shortest first, as long as it joins two groups not yet joined.
    let mut crossings = Vec::new();
    for a in 0..n {
        if label[a] == usize::MAX {
            continue;
        }
        let (ax, ay) = ((a % w) as isize, (a / w) as isize);
        for (dx, dy) in [(1isize, 0isize), (0, 1), (-1, 0), (0, -1)] {
            let mut run = Vec::new();
            let mut along = false;
            let mut k = 1;
            let end = loop {
                let (x, y) = (ax + dx * k, ay + dy * k);
                if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                    break None;
                }
                let t = y as usize * w + x as usize;
                if !passable(t) || st.owner[t] != st.owner[a] {
                    break None;
                }
                if label[t] != usize::MAX {
                    break Some(t);
                }
                // (along a straight face only where nothing else joins the two: a flight climbs
                // its wall, it is not laid along it, unless a turning way is all there is)
                along |= axes[t] & if dx != 0 { 2 } else { 1 } != 0;
                run.push(t);
                k += 1;
            };
            let Some(b) = end else { continue };
            if label[b] != label[a] && a < b {
                // (a run up a straight face turned its way first; through a corner or a diagonal
                // face only where no such run joins the two)
                let square = run.iter().all(|&t| facing[t].is_some_and(|(fx, fy)| (fx as isize).abs() == dx.abs() && (fy as isize).abs() == dy.abs()));
                crossings.push((along, !square, run.len(), a, b, (dx, dy), run));
            }
        }
    }
    crossings.sort_unstable();
    // (per face tile cut into steps: the way its flight climbs)
    let mut stairs: Vec<Option<(i32, i32)>> = vec![None; n];
    // (per step: a landing where a way turns from one flight into the next)
    let mut landings = vec![false; n];
    let mut chains = Vec::new();
    for (_, _, _, i, j, (dx, dy), run) in crossings {
        let a = root(&mut groups, label[i]);
        let b = root(&mut groups, label[j]);
        if a == b {
            continue;
        }
        // (up the way its faces climb; across faces that do not say, towards the higher end)
        let along: i32 = std::iter::once(i).chain(run.iter().copied()).chain(std::iter::once(j)).map(|t| slope[t].0 * dx as i32 + slope[t].1 * dy as i32).sum();
        let rise = dim.elev[j] - dim.elev[i];
        let up = if along > 0 || (along == 0 && rise >= 0) { (dx as i32, dy as i32) } else { (-dx as i32, -dy as i32) };
        if !run.is_empty() && !beside_fits(&stairs, w, h, &run, (dx, dy), up) {
            continue;
        }
        groups[b] = a;
        for &t in &run {
            stairs[t] = Some(up);
        }
        // (a gate's or mouth's own face tiles at either end are the flight's first or last step)
        for t in [i, j] {
            if face[t] && terminal[t] && stairs[t].is_none() {
                stairs[t] = Some(up);
            }
        }
        if st.wall.is_some() {
            let mut chain = vec![i];
            chain.extend(run);
            chain.push(j);
            chains.push(chain);
        }
    }
    // Two landings of one region that no straight run joins are still joined, along the
    // shortest way across the faces between them (each step climbing the way its own face
    // slopes), so no ground the region owns is cut off by the faces closing around it.
    // (the way with the fewest turns first: each turn is a corner where two flights meet, so a
    // turn costs as much as a few more steps straight on)
    const TURN: usize = 4;
    let mut reach = label.clone();
    let mut prev = vec![usize::MAX; n];
    let mut dist = vec![usize::MAX; n];
    let mut heading = vec![usize::MAX; n];
    let mut heap = std::collections::BinaryHeap::new();
    for i in (0..n).filter(|&i| label[i] != usize::MAX) {
        dist[i] = 0;
        heap.push(std::cmp::Reverse((0usize, i)));
    }
    let way = |i: usize, j: usize| if j == i + 1 { 1 } else if j + 1 == i { 3 } else if j > i { 2 } else { 0 };
    let mut done = vec![false; n];
    let mut bends = Vec::new();
    while let Some(std::cmp::Reverse((d, i))) = heap.pop() {
        if done[i] {
            continue;
        }
        done[i] = true;
        for j in neighbors(i, w, n) {
            if !passable(j) || st.owner[j] != st.owner[i] {
                continue;
            }
            let dir = way(i, j);
            let cost = d + 1 + if heading[i] != usize::MAX && heading[i] != dir { TURN } else { 0 };
            if done[j] {
                if reach[j] != reach[i] {
                    // (on into j's way back: straight on where j was entered heading this way)
                    let meet = if heading[j] != usize::MAX && (heading[j] + 2) % 4 != dir { TURN } else { 0 };
                    bends.push((cost + dist[j] + meet, i.min(j), i.max(j)));
                }
                continue;
            }
            if cost < dist[j] {
                dist[j] = cost;
                reach[j] = reach[i];
                prev[j] = i;
                heading[j] = dir;
                heap.push(std::cmp::Reverse((cost, j)));
            }
        }
    }
    bends.sort_unstable();
    bends.dedup();
    for (_, i, j) in bends {
        let a = root(&mut groups, reach[i]);
        let b = root(&mut groups, reach[j]);
        if a == b {
            continue;
        }
        let mut chain = Vec::new();
        for (k, mut t) in [i, j].into_iter().enumerate() {
            if k == 1 {
                chain.reverse();
            }
            loop {
                chain.push(t);
                if !face[t] || prev[t] == usize::MAX {
                    break;
                }
                t = prev[t];
            }
        }
        // (the way is laid as straight flights, one per straight leg of it: each climbs along
        // its leg, up the way its faces slope, else towards the way's higher end)
        let (lo, hi) = (chain[0], chain[chain.len() - 1]);
        let step = |a: usize, b: usize| ((b % w) as i32 - (a % w) as i32, (b / w) as i32 - (a / w) as i32);
        let leg_of = |k: usize| if k > 0 { step(chain[k - 1], chain[k]) } else { step(chain[0], chain[1]) };
        let mut legs = Vec::new();
        let mut corners = Vec::new();
        let mut k = 0;
        while k < chain.len() {
            let d = leg_of(k);
            let mut end = k + 1;
            while end < chain.len() && leg_of(end) == d {
                end += 1;
            }
            // (where the way turns on, its corner is a landing between the two flights)
            let turns = end < chain.len() && face[chain[end - 1]] && stairs[chain[end - 1]].is_none();
            let flight_end = if turns { end - 1 } else { end };
            let leg: Vec<usize> = chain[k..flight_end].iter().copied().filter(|&t| face[t] && stairs[t].is_none()).collect();
            let along: i32 = leg.iter().chain(&chain[flight_end..end]).map(|&t| slope[t].0 * d.0 + slope[t].1 * d.1).sum();
            let up = if along > 0 || (along == 0 && dim.elev[hi] >= dim.elev[lo]) { d } else { (-d.0, -d.1) };
            if !leg.is_empty() {
                legs.push((leg, d, up));
            }
            if turns {
                corners.push((chain[end - 1], up));
            }
            k = end;
        }
        // (and like any flight keeps every flight a rectangle: where a leg would not, the next
        // way between the two is tried)
        let mut laid = stairs.clone();
        let mut fits = true;
        for (leg, d, up) in &legs {
            fits &= beside_fits(&laid, w, h, leg, (d.0 as isize, d.1 as isize), *up);
            for &t in leg {
                laid[t] = Some(*up);
            }
        }
        if !fits {
            continue;
        }
        for (t, up) in corners {
            laid[t] = Some(up);
            landings[t] = true;
        }
        groups[b] = a;
        stairs = laid;
    }
    for chain in &chains {
        widen_crossing(st, &face, &facing, &terminal, &label, chain, &mut stairs);
    }
    let dim = &mut st.dim;
    for i in 0..n {
        if !face[i] || dim.solid[i] != 0 || tile(dim.ground[i]).liquid || st.bridge[i] != 0 {
            continue;
        }
        if stairs[i].is_some() || terminal[i] {
            dim.ground[i] = T::STAIRS;
            dim.deco[i] = D::NONE;
        } else {
            dim.solid[i] = 1;
            st.border[i] = 1;
        }
    }
    // (the native art learns the way each flight climbs; `finish` keeps it)
    if let (Some(_), Some(bytes)) = (&st.wall, dim.terrain_tiles.as_deref()) {
        let mut layer = pterrain::art::Layer::decode(bytes).expect("generated native terrain");
        layer.set_flights(&stairs, &landings);
        dim.terrain_tiles = Some(canon::U8a(layer.encode()));
    }
    if st.wall.is_none() {
        let mut cut = canon::U8a::new(n);
        for i in 0..n {
            if dim.solid[i] != 0 && fits_cut(dim, i) {
                cut[i] = 1
            }
        }
        dim.cut = Some(cut);
    }
}

// Features such as piers create their approaches after zone placement.
pub(crate) fn finish(dim: &mut pcore::types::Dimension) {
    use pcore::types::ObjKind;
    let (w, h) = (dim.w, dim.h);
    let n = w * h;
    let mut layer = dim.terrain_tiles.as_deref().map(|bytes| pterrain::art::Layer::decode(bytes).expect("generated native terrain"));
    let mut joins = vec![false; n];
    for obj in &dim.objects {
        if matches!(obj.kind, ObjKind::Stairs | ObjKind::Ledge | ObjKind::Gate) {
            joins[obj.y as usize * w + obj.x as usize] = true;
        }
    }
    // Still water lies level off the native terrain: a pool or a swim through a cut steps
    // nowhere, so no flight stands in it (the bank above it is the step down into it).
    if layer.is_none() {
        let still = |i: usize| dim.solid[i] == 0 && tile(dim.ground[i]).water.is_some() && dim.flow.as_ref().is_none_or(|f| f[i] == 0) && !joins[i];
        let mut seen = vec![false; n];
        for start in 0..n {
            if seen[start] || !still(start) {
                continue;
            }
            seen[start] = true;
            let mut body = vec![start];
            let mut k = 0;
            while k < body.len() {
                let t = body[k];
                k += 1;
                for j in neighbors(t, w, n) {
                    if !seen[j] && still(j) {
                        seen[j] = true;
                        body.push(j);
                    }
                }
            }
            let low = body.iter().map(|&t| dim.elev[t]).min().unwrap();
            for &t in &body {
                dim.elev[t] = low;
            }
        }
    }
    for i in 0..n {
        if dim.solid[i] != 0 || joins[i] || content::joins_levels(dim.ground[i]) {
            continue;
        }
        if neighbors(i, w, n).any(|j| dim.solid[j] == 0 && dim.elev[j] < dim.elev[i] && !joins[j] && !content::joins_levels(dim.ground[j])) {
            if tile(dim.ground[i]).bridge || tile(dim.ground[i]).liquid {
                dim.objects.push(crate::tile_util::map_obj(
                    format!("stair.{i}"),
                    ObjKind::Stairs,
                    i % w,
                    i / w,
                    "Stairs",
                ));
            } else {
                dim.ground[i] = T::STAIRS;
                dim.deco[i] = D::NONE;
            }
            joins[i] = true;
        }
    }
    if let Some(l) = &mut layer {
        // Zone ownership can close an isolated pocket after the routes are laid.
        // Leave the original rock face there, in both collision and the baked art.
        for i in 0..n {
            if dim.ground[i] == T::STAIRS && dim.solid[i] != 0 && l.recipe(l.tile_id(i)).tile.sectors.iter().any(|s| s.wall) {
                dim.ground[i] = T::STONE;
            }
        }
        // Each flight cut through a face keeps the way it was laid to climb. Steps on a face
        // that no flight was laid through (a gate's or a mouth's own tile) climb the way their
        // faces do, taken whole per connected patch.
        let open: Vec<_> = (0..n).map(|i| dim.ground[i] == T::STAIRS && dim.solid[i] == 0).collect();
        let laid: Vec<_> = (0..n).map(|i| l.recipe(l.tile_id(i)).stairs.filter(|_| open[i])).collect();
        let loose: Vec<_> = (0..n).map(|i| open[i] && laid[i].is_none()).collect();
        let fitted = l.fit_flights(&loose);
        let mut flights: Vec<_> = (0..n).map(|i| laid[i].or(fitted[i])).collect();
        // (such a patch never makes a laid flight it climbs beside or into anything but a
        // rectangle: it is then a step of its own, climbing to the flight across its axis)
        for i in 0..n {
            let Some(up) = fitted[i].filter(|_| loose[i]) else { continue };
            if flight_is_rect(&flights, w, i) {
                continue;
            }
            let patch = same_flight(&flights, w, i);
            if !patch.iter().any(|&t| laid[t].is_some()) {
                continue;
            }
            // (across the way up: a tile beside the loose step, on the laid flight)
            let along = if up.0 == 0 { w } else { 1 };
            let into = patch.iter().filter(|&&t| loose[t]).find_map(|&t| neighbors(t, w, n).find(|&j| laid[j] == Some(up) && t.abs_diff(j) != along).map(|j| (t, j)));
            let Some((t, j)) = into else { continue };
            let side = if j == t + 1 { (1, 0) } else if j + 1 == t { (-1, 0) } else if j > t { (0, 1) } else { (0, -1) };
            for &k in patch.iter().filter(|&&k| loose[k]) {
                flights[k] = Some(side);
            }
        }
        let landings: Vec<bool> = (0..n).map(|i| laid[i].is_some() && l.is_landing(i)).collect();
        l.set_flights(&flights, &landings);
        dim.terrain_tiles = Some(canon::U8a(l.encode()));
    }
    if let Some(mut cuts) = dim.cut.take() {
        for (i, c) in cuts.iter_mut().enumerate() {
            if *c != 0 && !fits_cut(dim, i) {
                *c = 0
            }
        }
        dim.cut = Some(cuts);
        let field = shape::shape::frozen_field(dim);
        let cuts = dim.cut.as_ref().unwrap();
        let remove: Vec<_> = (0..n)
            .filter(|&i| cuts[i] != 0 && !crate::settle_shape::has_dry_crest(dim, &field, i))
            .collect();
        let cuts = dim.cut.as_mut().unwrap();
        for i in remove {
            cuts[i] = 0;
        }
    }
}

/// A rim tile that only separates its region from another region's natural cliff (the next tiles of
/// that region all around it are solid cliff face) is a second barrier beside one that already
/// stops walkers: open it as plain ground of its region. Only where the open ground of its own region
/// at its own level reaches it, so no pocket opens. Gates, the cuts and their sides, built walls,
/// water and every rim facing ground or anything but a solid cliff stay as they are.
pub(crate) fn open_cliff_rims(st: &mut ST) -> usize {
    let Some(wall) = st.wall.as_ref() else { return 0 };
    let (w, h) = (st.dim.w, st.dim.h);
    let n = w * h;
    let near_gate = |i: usize| {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        st.barriers.keys().any(|&g| ((g % w) as i64 - x).abs() <= 2 && ((g / w) as i64 - y).abs() <= 2)
    };
    let redundant = |st: &ST, i: usize| -> bool {
        let r = st.owner[i];
        if r < 0
            || st.border[i] != 1
            || st.dim.solid[i] == 0
            || wall[i]
            || st.river[i] != 0
            || st.bridge[i] != 0
            || st.reserved[i] != 0
            || tile(st.dim.ground[i]).liquid
            || tile(st.dim.ground[i]).built
            || near_gate(i)
        {
            return false;
        }
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let mut cliff = false;
        for dy in -1..=1i64 {
            for dx in -1..=1i64 {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    return false;
                }
                let j = (ny * w as i64 + nx) as usize;
                if st.owner[j] == r {
                    continue;
                }
                if !wall[j] || st.dim.solid[j] == 0 || tile(st.dim.ground[j]).liquid || st.river[j] != 0 {
                    return false;
                }
                cliff = true;
            }
        }
        cliff
    };
    let mut opened = 0;
    let mut todo: Vec<usize> = (0..n).filter(|&i| redundant(st, i)).collect();
    // open from the region's open ground outward, as far as rims keep qualifying
    loop {
        let before = opened;
        todo.retain(|&i| {
            let reached = neighbors(i, w, n).any(|j| {
                st.owner[j] == st.owner[i] && st.dim.solid[j] == 0 && st.dim.elev[j] == st.dim.elev[i] && !st.barriers.contains_key(&j) && !tile(st.dim.ground[j]).liquid
            });
            if !reached {
                return true;
            }
            st.border[i] = 0;
            st.dim.solid[i] = 0;
            st.dim.deco[i] = D::NONE;
            opened += 1;
            false
        });
        if opened == before {
            break;
        }
    }
    opened
}

#[cfg(test)]
mod tests {
    use pcore::rng::child_seed;
    use pcore::settings::normalize_settings;
    use pcore::types::DimKind;
    use shape::shape::{step_mask, thin_at};

    /// Fitting the coast and the routes leaves no underworld ground too narrow for its faces:
    /// natural ground that nothing beside it can widen comes down to its lower side, so no
    /// sliver of closed cave without a top is left beside a stream that can neither rise to its
    /// bed nor close. Over every placement of the default worlds' first attempts.
    #[test]
    fn fitting_leaves_no_underworld_sliver() {
        pcore::settings::use_small_defaults();
        let s = normalize_settings(None);
        let mut thin = Vec::new();
        let mut seen = 0;
        for i in 0..100 {
            let seed_str = format!("sliver{i}");
            let Ok((seed, bp)) = crate::index::attempt_blueprint(&seed_str, &s, 0) else { continue };
            for placement in 0..3u32 {
                let mut bp = bp.clone();
                let layout = if placement == 0 { seed } else { child_seed(seed, &format!("placement{placement}")) };
                for si in 0..bp.ctx.stacks.len() {
                    let st_s = bp.ctx.settings.clone();
                    let part = &bp.ctx.stacks[si].part;
                    let mut st = crate::stack_base::init_stack(&bp.ctx, si, part.gw, part.gh, layout, bp.terrain_seed, st_s.border_wobble, st_s.scenery, st_s.river_width, st_s.lava);
                    if st.dim.kind != DimKind::Underworld || st.terrain.is_none() {
                        continue;
                    }
                    crate::stack_base::carve_openings(&mut bp.ctx, &mut st, &mut |_, _| {});
                    crate::settle::sea_level(&mut st.dim, true);
                    super::fit_coast(&mut st);
                    super::shape_routes(&mut st);
                    seen += 1;
                    let dim = &st.dim;
                    let near = step_mask(dim, 1);
                    for t in 0..dim.w * dim.h {
                        let g = content::tile(dim.ground[t]);
                        if near[t] == 1 && !g.liquid && g.is != content::TileIs::None && thin_at(dim, t, 0.0) {
                            thin.push(format!("{seed_str} placement {placement} at {},{}: {}", t % dim.w, t / dim.w, g.name));
                        }
                    }
                }
            }
        }
        assert!(seen > 0, "no underworld was fitted");
        assert!(thin.is_empty(), "underworld slivers after fitting the coast:\n{}", thin.join("\n"));
    }
}
