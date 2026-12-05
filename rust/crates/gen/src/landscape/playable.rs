//! Tile ownership for the playable world. Screens summarize physical regions
//! for placing buildings and vertical connections. They never paint the coast.
use super::{adjacent, castle::{castle_masonry, SMALLEST}, generate_configured, level, native::Native, DRY, OCEAN};
use crate::spatial::{self, Adj, Fill, Filler, Partition, FILL, SH, SW};
use canon::{I16a, I8a};
use pcore::settings::GenSettings;
use pcore::types::{BiomeId, Sea};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug)]
pub struct PlayableTerrain {
    /// the overworld in tiles, exactly: the last screen of a row or column can be partial
    pub w: usize,
    pub h: usize,
    /// tiles that hold part of a cliff face (the native terrain's walls)
    pub wall: Vec<bool>,
    /// the native terrain's baked landscape recipe per tile
    pub terrain_tiles: Vec<u8>,
    pub owner: Vec<i16>,
    pub biome: Vec<BiomeId>,
    pub elev: Vec<i8>,
    pub cave_elev: Vec<i8>,
    pub cave_levels: Vec<i8>,
    pub water: Vec<u8>,
    pub downstream: Vec<u8>,
    pub fall_face: Vec<bool>,
    pub cascades: Vec<super::cascades::Cascade>,
    pub bodies: Vec<i16>,
    pub fill: Fill,
    pub part: Partition,
    pub region_types: Vec<BiomeId>,
    pub levels: Vec<i8>,
    pub yards: Vec<Option<(usize, usize, usize)>>,
    /// per region, the walkable ground the tile pass leaves it to place things on (see `room_in`)
    pub room: Vec<usize>,
    pub tunnels: HashSet<(usize, usize)>,
    pub sea: Sea,
    pub island_routes: Vec<(usize, usize, usize)>,
    /// the islands in lakes, each its dry tiles: land a region owns that only lake water reaches
    pub islets: Vec<Vec<usize>>,
}
/// At small map sizes a valid coastline can leave only slivers of land.
/// Choose a seed variation with room for doors before assigning any regions.
pub fn playable_bed(seed: u32, w: usize, h: usize, settings: &GenSettings) -> super::Landscape {
    let manual = (!settings.coast_from_seed).then(|| {
        let mut rng = pcore::rng::Rng::new(pcore::rng::child_seed(seed, "shape"));
        Sea {
            n: rng.next() >= settings.landlocked,
            e: rng.next() >= settings.landlocked,
            s: rng.next() >= settings.landlocked,
            w: rng.next() >= settings.landlocked,
        }
    });

    let candidate = |seed| generate_configured(seed, w, h, Some(settings), manual.as_ref());
    let room = |map: &super::Landscape| {
        (0..w * h)
            .filter(|&i| {
                let (x, y) = (i % w, i / w);
                x >= 2
                    && y >= 2
                    && x + 2 < w
                    && y + 2 < h
                    && map.water[i] == DRY
                    && [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1]
                        .into_iter()
                        .all(|j| map.water[j] == DRY && level(map.surface[j]) == level(map.surface[i]))
            })
            .take(220)
            .count()
    };
    let mut best = candidate(seed);
    let mut capacity = room(&best);
    for pass in 1..=16 {
        if capacity >= 220 {
            break;
        }
        let next = candidate(pcore::rng::child_seed(seed, &format!("playable-coast-{pass}")));
        let available = room(&next);
        if available > capacity {
            best = next;
            capacity = available;
        }
    }
    best
}

/// The cave floor follows the rock bed under lakes and streams. A narrow
/// water surface can fit between banks where a solid rock ridge cannot.
///
/// The cave floor one storey under the given rock levels, lowered wherever a
/// level piece would be too thin to stand as a place of its own.
pub fn cave_floor_under(beds: &[i8], w: usize, h: usize) -> Vec<i8> {
    let mut dim = crate::tile_util::new_dim("relief", "Relief", pcore::types::DimKind::Underworld, w, h, w, h, None);
    dim.ground.fill(content::T::CAVE);
    dim.solid.fill(1);
    for (z, &bed) in dim.elev.iter_mut().zip(beds) {
        *z = (bed - 1).max(0);
    }
    loop {
        let mut changed = false;
        for i in 0..dim.elev.len() {
            for (a, b, _) in shape::shape::thin_pairs(&dim, i, 0.0) {
                let sill = dim.elev[a].max(dim.elev[b]);
                if sill < dim.elev[i] {
                    dim.elev[i] = sill;
                    changed = true;
                }
            }
        }
        if !changed {
            return dim.elev.0;
        }
    }
}

impl PlayableTerrain {
    /// The playable overworld on the native terrain of `seed` (the hash of the
    /// seed string). Regions, levels and water are the geography's own: the
    /// game only decides which regions are large enough to hold places, and
    /// joins the rest by stairs, gates and crossings.
    pub fn new(seed: u32, s: &GenSettings) -> Self {
        Self::new_reporting(seed, s, &crate::progress::Progress::default())
    }

    /// [`new`](Self::new), saying which stage it is at
    pub fn new_reporting(seed: u32, s: &GenSettings, progress: &crate::progress::Progress) -> Self {
        let native = Native::generate_reporting(seed, s, progress);
        progress.stage(crate::progress::StageId::Regions);
        let (w, h) = (native.w, native.h);
        let (gw, gh) = (w.div_ceil(SW), h.div_ceil(SH));
        let ids: Vec<u32> = native.geo.region.iter().map(|&r| r as u32).collect();
        let types = native.region_biomes().to_vec();
        let water = native.game_water();
        let downstream = native.downstream();
        let fall_face = native.geo.water.iter().map(|&water| water == pterrain::geography::water::FALLS).collect();
        let cascades = super::cascades::trace(w, &native.geo);
        let biome: Vec<_> = ids.iter().map(|&id| types[id as usize].unwrap_or(BiomeId::Lake)).collect();
        let elev = native.elev();
        let wall = native.wall();
        let cave_elev = cave_floor_under(&native.bed_levels(), w, h);
        // (the last column and row of screens can be cut short by the map edge)
        let mut area = vec![0i32; gw * gh];
        for i in 0..w * h {
            area[(i / w / SH) * gw + (i % w / SW)] += 1;
        }
        let mut cave_levels = vec![0i32; gw * gh];
        let mut votes = vec![BTreeMap::<u32, usize>::new(); gw * gh];
        let mut wet_votes = votes.clone();
        let mut sizes = vec![0; types.len()];
        let mut levels = vec![0i32; gw * gh];
        for (i, &id) in ids.iter().enumerate() {
            let sc = (i / w / SH) * gw + (i % w / SW);
            levels[sc] += i32::from(elev[i]);
            cave_levels[sc] += i32::from(cave_elev[i]);
            if water[i] == DRY {
                *votes[sc].entry(id).or_default() += 1;
                sizes[id as usize] += 1;
            } else if water[i] == OCEAN {
                *wet_votes[sc].entry(id).or_default() += 1;
            }
        }
        let screen_means = |sums: Vec<i32>| {
            sums.into_iter().zip(&area).map(|(v, &n)| ((v + n / 2) / n.max(1)) as i8).collect()
        };
        let levels = screen_means(levels);
        let cave_levels = screen_means(cave_levels);
        let strongest = |v: &BTreeMap<u32, usize>| v.iter().max_by_key(|(_, n)| *n).map(|(&id, &n)| (id, n));
        let winner: Vec<_> = votes.iter().map(strongest).collect();
        // Keep enough interior for doors, buildings and progression items.
        let mut roots = Vec::new();
        for (sc, &(id, n)) in winner.iter().enumerate().filter_map(|(sc, v)| v.as_ref().map(|v| (sc, v))) {
            if n as i32 >= area[sc] / 2 && sizes[id as usize] >= 150 && !roots.contains(&id) {
                roots.push(id);
            }
        }
        if roots.is_empty() {
            roots.push(sizes.iter().enumerate().max_by_key(|(_, n)| *n).unwrap().0 as u32);
        }
        roots.sort_unstable_by_key(|&id| std::cmp::Reverse(sizes[id as usize]));
        // Fold each small region whole into the playable neighbour it shares the longest border
        // with, so every boundary stays one the geography drew. It keeps its local biome material.
        let fold = |roots: &[u32]| {
            let by_id: HashMap<_, _> = roots.iter().enumerate().map(|(i, &r)| (r, i as i16)).collect();
            let mut assign: HashMap<u32, i16> = by_id.clone();
            loop {
                let mut contact = BTreeMap::<(u32, i16), usize>::new();
                for i in (0..w * h).filter(|&i| water[i] == DRY && !assign.contains_key(&ids[i])) {
                    for j in adjacent(i, w, w * h) {
                        if let Some(&r) = assign.get(&ids[j]).filter(|_| water[j] == DRY) {
                            *contact.entry((ids[i], r)).or_default() += 1;
                        }
                    }
                }
                if contact.is_empty() {
                    break;
                }
                let mut pick = BTreeMap::<u32, (usize, i16)>::new();
                for (&(id, r), &n) in &contact {
                    let best = pick.entry(id).or_insert((n, r));
                    if n > best.0 {
                        *best = (n, r);
                    }
                }
                assign.extend(pick.into_iter().map(|(id, (_, r))| (id, r)));
            }
            let owner: Vec<i16> = (0..w * h)
                .map(|i| match assign.get(&ids[i]) {
                    Some(&r) if by_id.contains_key(&ids[i]) || water[i] == DRY => r,
                    _ => -1,
                })
                .collect();
            (by_id, owner)
        };
        // A region can be large and still hold nothing: a thin shore round its ponds, a strip between
        // cliffs. One that has land neighbours folds into them like a small region, the thinnest
        // first, unless the world would then have fewer regions than asked for and it has the tile
        // pass's own minimum (it is then joined by tunnels, below); one alone on its land stays, and
        // holds nothing (see `regions`).
        let (by_id, owner) = loop {
            let (by_id, owner) = fold(&roots);
            let thin = (0..roots.len())
                .map(|r| (room_in(w, &owner, &water, &wall, r as i16, &|_| false), r))
                .filter(|&(room, r)| {
                    room < PLACE_ROOM
                        && (roots.len() > pcore::settings::region_target(s) || room < HOLD_ROOM)
                        && (0..w * h).any(|i| owner[i] == r as i16 && adjacent(i, w, w * h).any(|j| owner[j] >= 0 && owner[j] != r as i16 && water[j] == DRY))
                })
                .min();
            match thin {
                Some((_, r)) if roots.len() > 1 => {
                    roots.remove(r);
                }
                _ => break (by_id, owner),
            }
        };
        let region_types = roots.iter().map(|&r| types[r as usize].unwrap_or(BiomeId::Plains)).collect();
        let islets = islets(w, &owner, &water);
        let on_islet: HashSet<usize> = islets.iter().flatten().copied().collect();
        let mut queue = VecDeque::new();
        // A castle needs a level yard off the region's rim (its approach must stay open ground all
        // round, the gate's above all) and enough rock to support its walls.
        let mut square = vec![0usize; w * h];
        let mut best = vec![(0usize, 0usize); roots.len()];
        for (i, &r) in owner.iter().enumerate() {
            if r < 0 || on_islet.contains(&i) || !inland(w, &owner, &water, &wall, r, i) {
                continue;
            }
            let mut size = 1;
            if i >= w
                && i % w > 0
                && [i - 1, i - w, i - w - 1].iter().all(|&j| owner[j] == r && elev[j] == elev[i])
            {
                size += square[i - 1].min(square[i - w]).min(square[i - w - 1]);
            }
            square[i] = size;
            if size > best[r as usize].0 {
                best[r as usize] = (size, i);
            }
        }
        let bodies: Vec<Vec<usize>> = (0..roots.len()).map(|r| body_of(w, &owner, &water, &wall, r as i16, &|_| false)).collect();
        let room: Vec<usize> = bodies.iter().map(Vec::len).collect();
        let yards = best
            .into_iter()
            .enumerate()
            .map(|(r, (size, i))| {
                // Leave an approach outside the walls and room for a courtyard.
                if size < SMALLEST + 2 {
                    return None;
                }
                let side = (size - 2).min(36);
                let yard = (i % w + 1 - (size + side) / 2, i / w + 1 - (size + side) / 2, side);
                // The walls must leave the castle a place to hold its own things: a yard that cuts a
                // small region into pockets makes no castle there.
                let walls = castle_masonry(w, yard);
                (room_in(w, &owner, &water, &wall, r as i16, &|i| walls.contains(&i)) >= CASTLE_ROOM).then_some(yard)
            })
            .collect();
        let mut cell = I16a(vec![-1; gw * gh]);
        for (sc, v) in votes.iter().enumerate() {
            if let Some((&id, _)) = v.iter().filter(|(id, _)| by_id.contains_key(id)).max_by_key(|(_, n)| *n) {
                cell[sc] = by_id[&id];
            }
        }
        let mut part = spatial::finish(gw, gh, cell, roots.len());
        // Real tile contacts determine which edges can receive outdoor gates.
        let mut contacts = BTreeMap::<(usize, usize), usize>::new();
        for (i, &a) in owner.iter().enumerate() {
            if a < 0 {
                continue;
            }
            for j in adjacent(i, w, w * h) {
                let b = owner[j];
                if b > a {
                    *contacts.entry((a as usize, b as usize)).or_default() += 1;
                }
            }
        }
        part.adj = contacts.iter().map(|(&(a, b), &len)| Adj { a, b, len }).collect();
        // A gate is cut straight through the rims from one region's room into the other's: only the
        // stretch of border the rooms reach across can hold one.
        let gateable = gate_contacts(w, &owner, &bodies);
        // (a thin region kept for the requested count has no room along its border for every kind
        // of gate, nor has a border its rooms do not reach: it is joined by a cave under the border,
        // with a mouth on either side)
        let mut tunnels: HashSet<_> = contacts
            .keys()
            .filter(|&&(a, b)| gateable.get(&(a, b)).copied().unwrap_or(0) < GATE_CONTACT || room[a] < PLACE_ROOM || room[b] < PLACE_ROOM)
            .copied()
            .collect();
        // Connect separated landmasses through the nearest pair of shores.
        // The mouths are independent placements carrying the original lock.
        let mut fronts = owner.clone();
        let mut dist = vec![0u32; w * h];
        queue.extend((0..w * h).filter(|&i| owner[i] >= 0 && adjacent(i, w, w * h).any(|j| owner[j] < 0)));
        let mut gaps = BTreeMap::new();
        while let Some(i) = queue.pop_front() {
            for j in adjacent(i, w, w * h) {
                if fronts[j] < 0 {
                    fronts[j] = fronts[i];
                    dist[j] = dist[i] + 1;
                    queue.push_back(j);
                } else if fronts[j] != fronts[i] {
                    let pair = (fronts[i].min(fronts[j]) as usize, fronts[i].max(fronts[j]) as usize);
                    let d = dist[i] + dist[j];
                    gaps.entry(pair).and_modify(|v: &mut u32| *v = (*v).min(d)).or_insert(d);
                }
            }
        }
        let mut groups: Vec<_> = (0..roots.len()).collect();
        let mut join = |a: usize, b: usize| {
            let old = groups[b];
            let new = groups[a];
            if old == new {
                return false;
            }
            for g in &mut groups {
                if *g == old {
                    *g = new;
                }
            }
            true
        };
        for &(a, b) in contacts.keys() {
            join(a, b);
        }
        let mut gaps: Vec<_> = gaps.into_iter().collect();
        gaps.sort_by_key(|x| x.1);
        for ((a, b), _) in gaps {
            if join(a, b) {
                part.adj.push(Adj { a, b, len: 1 });
                tunnels.insert((a, b));
            }
        }
        let mut fill =
            Fill { kind: I8a(vec![FILL::LAND; gw * gh]), of: I16a(vec![-1; gw * gh]), list: vec![], names: None };
        let mut seas = HashMap::new();
        let mut bodies = vec![-1; w * h];
        for (i, &id) in ids.iter().enumerate() {
            if water[i] != OCEAN {
                continue;
            }
            let n = seas.len();
            let f = *seas.entry(id).or_insert(n);
            if f == fill.list.len() {
                fill.list.push(Filler { kind: FILL::OCEAN, screens: vec![] });
            }
            bodies[i] = f as i16;
        }
        for (sc, v) in wet_votes.iter().enumerate() {
            for id in v.keys() {
                fill.list[seas[id]].screens.push(sc);
            }
            if let Some((id, _)) = strongest(v) {
                fill.kind[sc] = FILL::OCEAN;
                fill.of[sc] = seas[&id] as i16;
            }
        }
        let sea = Sea {
            n: (0..w).any(|i| bodies[i] >= 0),
            s: (w * (h - 1)..w * h).any(|i| bodies[i] >= 0),
            w: (0..h).any(|y| bodies[y * w] >= 0),
            e: (0..h).any(|y| bodies[y * w + w - 1] >= 0),
        };
        let island_routes = island_routes(w, &bodies, &owner, &part, s);
        Self {
            w,
            h,
            wall,
            terrain_tiles: native.into_art(),
            island_routes,
            cave_elev,
            cave_levels,
            yards,
            room,
            owner,
            biome,
            elev,
            water,
            downstream,
            fall_face,
            cascades,
            bodies,
            fill,
            part,
            region_types,
            levels,
            tunnels,
            sea,
            islets,
        }
    }
}

/// The islands in lakes: each piece of dry owned land whose every wet neighbour is lake water, in
/// tile order. Its region is the land's across the lake (the geography's `join_lake_islands`).
fn islets(w: usize, owner: &[i16], water: &[u8]) -> Vec<Vec<usize>> {
    let n = owner.len();
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n {
        if seen[s] || water[s] != DRY || owner[s] < 0 {
            continue;
        }
        let (mut cells, mut shut) = (vec![s], true);
        seen[s] = true;
        let mut k = 0;
        while k < cells.len() {
            let i = cells[k];
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x + 1 == w || y + 1 == n / w {
                shut = false;
            }
            for j in adjacent(i, w, n) {
                if water[j] == DRY {
                    if !seen[j] {
                        seen[j] = true;
                        cells.push(j);
                    }
                } else if water[j] != super::LAKE {
                    shut = false;
                }
            }
            k += 1;
        }
        if shut && cells.iter().all(|&i| owner[i] == owner[s]) {
            out.push(cells);
        }
    }
    out
}

/// The least ground a castle keeps inside and around its walls, so that its yard, gate and payloads
/// all find a place.
pub const CASTLE_ROOM: usize = 80;
/// The tile pass's own minimum for an overworld region (see `stack_base`).
pub const HOLD_ROOM: usize = 60;
/// The least ground a region needs before anything is placed in it: the tile pass's own minimum
/// for an overworld region, with room for a gate on each side.
pub const PLACE_ROOM: usize = 90;

/// Whether tile `i` is dry level ground of region `r` off its rim (the tile pass closes every tile
/// beside another region, the sea or the map edge; standing water inside the land bounds the region
/// without a rim).
fn inland(w: usize, owner: &[i16], water: &[u8], wall: &[bool], r: i16, i: usize) -> bool {
    if owner[i] != r || water[i] != DRY || wall[i] {
        return false;
    }
    let (x, y, h) = (i % w, i / w, owner.len() / w);
    if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
        return false;
    }
    [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1]
        .into_iter()
        .all(|j| owner[j] == r || matches!(water[j], super::LAKE | super::RIVER))
}

/// The least border, in tile contacts the regions' rooms reach across, that holds a gate.
pub const GATE_CONTACT: usize = 18;
/// How far a gate's cut runs through one region's rim: half the longest cut `carve_openings` makes.
const GATE_REACH: u32 = 5;

/// Per pair of regions (lower index first), the tile contacts along their border where each side's
/// room lies within a gate's reach: where a straight cut from room to room fits.
fn gate_contacts(w: usize, owner: &[i16], bodies: &[Vec<usize>]) -> BTreeMap<(usize, usize), usize> {
    let n = owner.len();
    let mut reach = vec![u32::MAX; n];
    let mut queue: std::collections::VecDeque<usize> = bodies.iter().flatten().copied().collect();
    for &i in &queue {
        reach[i] = 0;
    }
    while let Some(i) = queue.pop_front() {
        if reach[i] >= GATE_REACH {
            continue;
        }
        for j in adjacent(i, w, n) {
            if owner[j] == owner[i] && reach[j] == u32::MAX {
                reach[j] = reach[i] + 1;
                queue.push_back(j);
            }
        }
    }
    let mut out = BTreeMap::new();
    for (i, &a) in owner.iter().enumerate() {
        if a < 0 || reach[i] == u32::MAX {
            continue;
        }
        for j in adjacent(i, w, n) {
            let b = owner[j];
            if b > a && reach[j] != u32::MAX {
                *out.entry((a as usize, b as usize)).or_default() += 1;
            }
        }
    }
    out
}

/// The largest piece of region `r` that is dry, not a cliff, clear of `blocked`, and not on its
/// rim (the tile pass closes every tile beside another region, the sea or the map edge; standing
/// water inside the land bounds the region without a rim): what can hold doors, people and items.
pub fn room_in(w: usize, owner: &[i16], water: &[u8], wall: &[bool], r: i16, blocked: &dyn Fn(usize) -> bool) -> usize {
    body_of(w, owner, water, wall, r, blocked).len()
}

/// The tiles of region `r`'s room (see `room_in`): the one piece of it the tile pass keeps.
pub fn body_of(w: usize, owner: &[i16], water: &[u8], wall: &[bool], r: i16, blocked: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let n = owner.len();
    let open = |i: usize| inland(w, owner, water, wall, r, i) && !blocked(i);
    let mut seen = vec![false; n];
    let mut best = Vec::new();
    for start in 0..n {
        if seen[start] || !open(start) {
            continue;
        }
        seen[start] = true;
        let mut piece = vec![start];
        let mut a = 0;
        while a < piece.len() {
            for j in adjacent(piece[a], w, n) {
                if !seen[j] && open(j) {
                    seen[j] = true;
                    piece.push(j);
                }
            }
            a += 1;
        }
        if piece.len() > best.len() {
            best = piece;
        }
    }
    best
}

/// A ferry can replace a tunnel when the destination is a genuine offshore
/// landmass and both it and the mainland have room for a pier on the same sea.
fn island_routes(
    w: usize,
    sea: &[i16],
    owner: &[i16],
    part: &Partition,
    s: &GenSettings,
) -> Vec<(usize, usize, usize)> {
    if s.islands == 0 {
        return vec![];
    }
    let h = sea.len() / w;
    let mut visited = vec![false; sea.len()];
    let mut sites = vec![BTreeMap::<i16, usize>::new(); part.regions.len()];
    let mut mainland = vec![false; part.regions.len()];
    let mut islands = Vec::new();
    for start in 0..sea.len() {
        if sea[start] >= 0 || visited[start] {
            continue;
        }
        visited[start] = true;
        let mut shore = false;
        let mut regions = std::collections::BTreeSet::new();
        let mut land = VecDeque::from([start]);
        let mut area = 0usize;
        while let Some(i) = land.pop_front() {
            area += 1;
            let (x, y) = (i % w, i / w);
            shore |= x == 0 || x + 1 == w || y == 0 || y + 1 == h;
            let r = owner[i];
            if r >= 0 {
                regions.insert(r as usize);
            }
            for j in adjacent(i, w, sea.len()) {
                if sea[j] < 0 {
                    if !visited[j] {
                        visited[j] = true;
                        land.push_back(j);
                    }
                } else if r >= 0 && x >= 5 && x + 5 < w && y >= 5 && y + 5 < h {
                    let step = j as isize - i as isize;
                    let tile = |d: isize| (i as isize + step * d) as usize;
                    if [1, 2, 3].iter().all(|&d| sea[tile(d)] == sea[j])
                        && [1, 2, 3].iter().all(|&d| owner[tile(-d)] == r)
                    {
                        *sites[r as usize].entry(sea[j]).or_default() += 1;
                    }
                }
            }
        }
        if shore || regions.len() > 1 {
            for r in regions {
                mainland[r] = true;
            }
        } else if let Some(&r) = regions.first() {
            islands.push((area.abs_diff(s.island_size as usize * SW * SH), r, area));
        }
    }
    // Sea on every side of a small world can leave the mainland a single
    // region; with no other mainland, the largest landmass is it.
    if !mainland.contains(&true) {
        if let Some(k) = (0..islands.len()).max_by_key(|&k| (islands[k].2, std::cmp::Reverse(k))) {
            mainland[islands.remove(k).1] = true;
        }
    }
    let mut islands: Vec<_> = islands.into_iter().map(|(gap, r, _)| (gap, r)).collect();
    islands.sort_unstable();
    let mut routes = Vec::new();
    for (_, island) in islands {
        let edges: Vec<_> = part.adj.iter().filter(|e| e.a == island || e.b == island).collect();
        if edges.len() != 1 {
            continue;
        }
        let edge = edges[0];
        let other = if edge.a == island { edge.b } else { edge.a };
        if !mainland[other] {
            continue;
        }
        if let Some((&body, _)) = sites[island]
            .iter()
            .filter(|(body, _)| sites[other].contains_key(body))
            .max_by_key(|(_, sites)| **sites)
        {
            routes.push((island, other, body as usize));
            if routes.len() == s.islands as usize {
                break;
            }
        }
    }
    routes
}

/// Trace level reaches of the real water surface before deriving downstream
/// edges and accessible banks from the finished tile map.
pub(crate) fn water_reaches(t: &PlayableTerrain, st: &mut crate::stack_base::ST) {
    use crate::stack_base::Seg;
    let n = t.water.len();
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] || t.fall_face[start] || !matches!(t.water[start], super::RIVER | super::LAKE) {
            continue;
        }
        let mut tiles = vec![start];
        seen[start] = true;
        let mut cursor = 0;
        while cursor < tiles.len() {
            let i = tiles[cursor];
            cursor += 1;
            for j in adjacent(i, st.w, n) {
                if !seen[j] && !t.fall_face[j] && matches!(t.water[j], super::RIVER | super::LAKE) && t.elev[j] == t.elev[start] {
                    seen[j] = true;
                    tiles.push(j);
                }
            }
        }
        let k = st.segs.len();
        st.segs.push(Seg { river: k, seg: 0.0, level: f64::from(t.elev[start]), lava: false });
        for i in tiles {
            st.river[i] = (k + 1) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcore::settings::normalize_settings;

    #[test]
    fn every_region_and_castle_keeps_room_to_hold_its_places() {
        pcore::settings::use_small_defaults();
        let cases = [
            canon::serde_json::json!({"coastFromSeed": false, "landlocked": 0}),
            canon::serde_json::json!({"coastFromSeed": false, "landlocked": 0, "oceanSize": 8, "islands": 8, "islandSize": 5, "outcrops": 12}),
        ];
        for settings in &cases {
            let settings = normalize_settings(Some(settings));
            for k in 0..24 {
                let t = PlayableTerrain::new(pcore::rng::hash_str(&format!("feat{k}")), &settings);
                let n = t.w * t.h;
                for (r, &room) in t.room.iter().enumerate() {
                    assert_eq!(room, room_in(t.w, &t.owner, &t.water, &t.wall, r as i16, &|_| false));
                    // (a thin region alone on its land stays, and holds nothing)
                    let neighbours = (0..n).any(|i| {
                        t.owner[i] == r as i16 && adjacent(i, t.w, n).any(|j| t.owner[j] >= 0 && t.owner[j] != r as i16 && t.water[j] == DRY)
                    });
                    assert!(room >= PLACE_ROOM || !neighbours || t.room.len() == 1 || room >= HOLD_ROOM && t.room.len() <= pcore::settings::region_target(&settings), "feat{k} region {r}: room {room}");
                    if let Some(yard) = t.yards[r] {
                        let walls = castle_masonry(t.w, yard);
                        assert!(room_in(t.w, &t.owner, &t.water, &t.wall, r as i16, &|i| walls.contains(&i)) >= CASTLE_ROOM, "feat{k} region {r}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_overworld_is_exactly_the_settings_size_with_partial_last_screens() {
        let settings = normalize_settings(Some(&canon::serde_json::json!({"tileWidth": 104, "tileHeight": 80})));
        let t = PlayableTerrain::new(7, &settings);
        assert_eq!((t.w, t.h), (104, 80));
        assert_eq!((t.part.gw, t.part.gh), (9, 8));
        assert_eq!(t.owner.len(), 104 * 80);
        assert_eq!(t.levels.len(), 9 * 8);
    }

    #[test]
    fn small_ocean_maps_have_a_reachable_start_and_room_for_required_places() {
        let settings = canon::serde_json::json!({
            "worldW": 3, "worldH": 3, "coastFromSeed": false,
            "landlocked": 0.0, "landCoverage": 0.3
        });
        for seed in ["tidal-4", "tidal-9"] {
            let world = crate::index::generate_world(seed, Some(&settings)).unwrap();
            assert!(world.ok && world.solution.ok, "{seed}");
        }
    }

    #[test]
    fn a_submerged_ridge_and_a_headland_pier_have_supported_faces_in_play() {
        let settings = canon::serde_json::json!({"worldW": 8, "worldH": 6});
        for seed in ["compact-14", "compact-36"] {
            let world = crate::index::generate_world(seed, Some(&settings)).unwrap();
            assert!(world.ok && world.solution.ok, "{seed}");
            for dim in &world.dims {
                let issues = shape::tileset::check_tiles(dim);
                assert!(issues.is_empty(), "{seed}: {issues:?}");
            }
        }
    }

    #[test]
    fn gentle_relief_keeps_real_height_differences_in_the_game() {
        let mut settings = normalize_settings(None);
        settings.cliffs = false;
        let terrain = crate::logic::prepare_terrain(7, &settings);
        let levels: HashSet<_> =
            (0..terrain.elev.len()).filter(|&i| terrain.owner[i] >= 0).map(|i| terrain.elev[i]).collect();
        assert!(levels.len() >= 3);
    }

    #[test]
    fn a_real_offshore_island_can_use_piers_on_the_same_sea() {
        let (w, h) = (48, 36);
        let mut sea = vec![0; w * h];
        let mut owner = vec![-1; w * h];
        for i in 0..w * h {
            let (x, y) = (i % w, i / w);
            if x < 16 {
                sea[i] = -1;
                owner[i] = 0;
            }
            if (26..36).contains(&x) && (9..23).contains(&y) {
                sea[i] = -1;
                owner[i] = 1;
            }
        }
        let mut part = spatial::finish(2, 1, I16a(vec![0, 1]), 2);
        part.adj = vec![Adj { a: 0, b: 1, len: 1 }];
        let mut settings = normalize_settings(None);
        assert_eq!(island_routes(w, &sea, &owner, &part, &settings), vec![(1, 0, 0)]);
        settings.islands = 0;
        assert!(island_routes(w, &sea, &owner, &part, &settings).is_empty());
    }
}
