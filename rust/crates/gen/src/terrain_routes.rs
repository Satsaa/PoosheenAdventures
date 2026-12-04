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

/// Widen a chosen crossing with complete parallel lanes between the same two
/// flood-filled landings. A translated lane can follow a diagonal contour one
/// cell along its run. A gate, structure or wet bank cuts the opening short.
fn widen_crossing(
    st: &ST,
    face: &[bool],
    terminal: &[bool],
    label: &[usize],
    chain: &[usize],
    ramp: &mut [bool],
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
    let mut extended = 1;
    let mut shoulders = [Some((0isize, 0usize)); 2];
    while extended < width && shoulders.iter().any(Option::is_some) {
        for (k, side) in [-1isize, 1].into_iter().enumerate() {
            if extended >= width {
                break;
            }
            let Some((shift, previous)) = shoulders[k].take() else {
                continue;
            };
            let across = side * (previous + 1) as isize;
            let fit = [shift, shift - 1, shift + 1]
                .into_iter()
                .filter_map(|along| {
                    let (dx, dy) = if across_x {
                        (across, along)
                    } else {
                        (along, across)
                    };
                    let translated: Option<Vec<_>> = chain
                        .iter()
                        .map(|&i| {
                            let x = (i % w).checked_add_signed(dx)?;
                            let y = (i / w).checked_add_signed(dy)?;
                            (x < w && y < st.h).then_some(y * w + x)
                        })
                        .collect();
                    let lane = translated?;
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
                    if !(1..last).all(|n| {
                        safe(lane[n]) && face[lane[n]] && st.dim.elev[lane[n]] == st.dim.elev[chain[n]]
                    }) {
                        return None;
                    }
                    // A shelf can turn beside a neighbouring cliff at one end. Its lane
                    // can still reach the same landing by stepping across the corridor.
                    // Keep its end solid and only extend the accessible width of this face.
                    let mut both = true;
                    for (n, inner) in [(0, 1), (last, last - 1)] {
                        let end = lane[n];
                        if safe(end) && !face[end] && label[end] == label[chain[n]] {
                            continue;
                        }
                        if !safe(end)
                            || !face[end]
                            || !neighbors(lane[inner], w, face.len()).any(|j| ramp[j])
                            || !both
                        {
                            return None;
                        }
                        both = false;
                    }
                    Some((both, along, lane))
                })
                .max_by_key(|(both, along, _)| (*both, std::cmp::Reverse(along.abs_diff(shift))));
            let Some((both, along, lane)) = fit else { continue };
            for &j in &lane[1..lane.len() - 1] {
                ramp[j] = true;
            }
            extended += 1;
            if both {
                shoulders[k] = Some((along, previous + 1));
            }
        }
    }
}

pub(crate) fn shape_routes(st: &mut ST) {
    let dim = &mut st.dim;
    let (w, h) = (dim.w, dim.h);
    let n = w * h;

    let mut face = vec![false; n];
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
    let mut prev = vec![usize::MAX; n];
    let mut dist = vec![0usize; n];
    let mut crossings = Vec::new();
    let mut cursor = 0;
    while cursor < queue.len() {
        let i = queue[cursor];
        cursor += 1;
        for j in neighbors(i, w, n) {
            if !passable(j) || st.owner[j] != st.owner[i] {
                continue;
            }
            if label[j] == usize::MAX {
                label[j] = label[i];
                prev[j] = i;
                dist[j] = dist[i] + 1;
                queue.push(j);
            } else if label[j] != label[i] && i < j {
                crossings.push((dist[i] + dist[j], i, j));
            }
        }
    }
    crossings.sort_unstable();
    let mut stairs = vec![false; n];
    let mut chains = Vec::new();
    for (_, i, j) in crossings {
        let a = root(&mut groups, label[i]);
        let b = root(&mut groups, label[j]);
        if a == b {
            continue;
        }
        groups[b] = a;
        let mut chain = Vec::new();
        for (k, mut t) in [i, j].into_iter().enumerate() {
            if k == 1 { chain.reverse(); }
            loop {
                chain.push(t);
                if !face[t] { break; }
                stairs[t] = true;
                if prev[t] == usize::MAX { break; }
                t = prev[t];
            }
        }
        if st.wall.is_some() { chains.push(chain); }
    }
    for chain in &chains {
        widen_crossing(st, &face, &terminal, &label, chain, &mut stairs);
    }
    let dim = &mut st.dim;
    for i in 0..n {
        if !face[i] || dim.solid[i] != 0 || tile(dim.ground[i]).liquid || st.bridge[i] != 0 {
            continue;
        }
        if stairs[i] || terminal[i] {
            dim.ground[i] = T::STAIRS;
            dim.deco[i] = D::NONE;
        } else {
            dim.solid[i] = 1;
            st.border[i] = 1;
        }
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
        let open: Vec<_> = (0..n).map(|i| dim.ground[i] == T::STAIRS && dim.solid[i] == 0).collect();
        l.apply_stairs(&open);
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

/// Whether tile `i` of a `w` x `h` map stands beside another region (`other`) and every tile of it
/// around `i` is solid cliff face (`cliff`): that cliff alone parts the two. (Never at the map edge.)
pub(crate) fn faces_only_cliff(w: usize, h: usize, i: usize, other: impl Fn(usize) -> bool, cliff: impl Fn(usize) -> bool) -> bool {
    let (x, y) = ((i % w) as i64, (i / w) as i64);
    let mut any = false;
    for dy in -1..=1i64 {
        for dx in -1..=1i64 {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                return false;
            }
            let j = (ny * w as i64 + nx) as usize;
            if !other(j) {
                continue;
            }
            if !cliff(j) {
                return false;
            }
            any = true;
        }
    }
    any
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
        faces_only_cliff(w, h, i, |j| st.owner[j] != r, |j| wall[j] && st.dim.solid[j] != 0 && !tile(st.dim.ground[j]).liquid && st.river[j] == 0)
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
