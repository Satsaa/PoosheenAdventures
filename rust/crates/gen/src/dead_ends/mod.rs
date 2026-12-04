//! Dead ends as a player sees them on a painted map: a branch of walkable ground that leads off
//! the rest and ends with nothing in it. The logic graph's slots ([`crate::slots`]) are whole
//! zones; these are the passages, cave arms, ledges and alcoves inside one.
//!
//! The census works on the finished tiles of one map:
//!  * walkable ground is open, zoned and no gap (a stream one wades through is walkable); a gate
//!    tile counts as walkable.
//!  * what makes the walk worth it, or leads on, is never taken away: every object that leads
//!    somewhere or holds something ([`leads_on`], [`rewards`]: gates, doors, stairs, ledges, the
//!    start, chests, sources, NPCs, the boss) and whatever the caller adds (a zone's anchor).
//!  * a place is ground inside a [`PLACE`] x [`PLACE`] block of walkable tiles, unless the place
//!    is small ([`POCKET`] tiles or fewer) and holds nothing: an empty alcove can be a dead end.
//!  * the rest is peeled from its ends: a tile with at most one walkable neighbour left, or with
//!    two that turn a corner around a walkable tile (the end of a passage two wide), goes. What
//!    is left joins everything kept; what went hangs off it.
//!  * what went is measured from the ground that stays (steps, `dist`). A dead end is a branch
//!    whose cross-section somewhere narrows to [`NECK`] tiles or fewer and runs on from there for
//!    at least [`MIN_LEN`] steps to its tip. The corner of a field narrows too, but only at its very
//!    point, so it is no dead end; a passage, a ledge strip or an alcove behind a gap is.
//!
//! One kind is counted apart: on a baked map, a strip that ends at the foot or crest of another
//! region's natural cliff ([`DeadEnd::cliff`]). The cliff is the barrier there, and nothing may be
//! grown along it (`terrain_routes::open_cliff_rims` opens such rims), so it stays as it is.

use content::{tile, TileIs};
use pcore::types::{Dimension, ObjKind};

use crate::cul_de_sacs::{leads_on, rewards, tile as obj_tile};

mod close;
#[cfg(test)]
mod tests;

pub use close::close;

/// A block this many tiles square of walkable ground is a place, not a passage.
pub const PLACE: usize = 4;
/// A place with nothing in it of at most this many tiles is an alcove: it can end a dead end.
pub const POCKET: usize = 30;
/// A dead end is entered through a cross-section at most this many tiles wide...
pub const NECK: usize = 2;
/// ...and runs at least this many steps on from it.
pub const MIN_LEN: u32 = 3;

/// The shape of a dead end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Shape {
    /// never wider than its neck: a corridor, a strip of ledge, a spur of path
    Passage,
    /// it widens beyond its neck: an alcove, a small room
    Pocket,
}

/// One dead end of a map.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadEnd {
    /// a tile of its neck, the narrowest cross-section on the way in
    pub mouth: usize,
    /// the tile farthest in
    pub tip: usize,
    /// steps from the neck to the tip, both counted
    pub len: u32,
    /// every tile from the neck on, in tile order
    pub tiles: Vec<usize>,
    pub shape: Shape,
    /// its tip stands at another height than the ground it leaves (a ledge, a terrace)
    pub raised: bool,
    /// it ends at the foot or crest of another region's natural cliff on a baked map: ground the
    /// cliff rule keeps open ([`cliff_foot`]), so it is counted apart and never closed
    pub cliff: bool,
}

/// Walkable ground of a finished map, as the census sees it.
pub fn walkable(dim: &Dimension, i: usize) -> bool {
    dim.solid[i] == 0 && dim.zone.get(i).is_some_and(|&z| z >= 0) && tile(dim.ground[i]).is != TileIs::Gap
}

/// The dead ends of a finished map, in order of their tips. `keep` adds gate tiles the map does
/// not list (the barriers while the map is being made); the map's own gates are known anyway.
pub fn census(dim: &Dimension, keep: &dyn Fn(usize) -> bool) -> Vec<DeadEnd> {
    let n = dim.w * dim.h;
    let mut open: Vec<bool> = (0..n).map(|i| walkable(dim, i)).collect();
    let mut kept = vec![false; n];
    let things = dim.objects.iter().filter(|o| leads_on(o) || rewards(o)).map(|o| obj_tile(dim, o));
    for i in things.filter(|&i| i < n) {
        open[i] = true;
        kept[i] = true;
    }
    // a gate is walked (or swum, or flown) through: it and the ground on either side of it stay
    let gate: Vec<usize> = dim.gate_tiles.iter().flatten().copied().chain((0..n).filter(|&i| keep(i))).chain(gate_bands(dim)).filter(|&i| i < n).collect();
    for &i in &gate {
        open[i] = true;
        kept[i] = true;
    }
    let w = dim.w;
    for &i in &gate {
        let x = i % w;
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
            kept[j] |= open[j];
        }
    }
    // where a move starts or lands (a launch flower's landings, where a hookshot aims at one) is
    // the motif's ground, a way in or out as a door is
    let gates: std::collections::HashSet<usize> = gate.into_iter().collect();
    for hop in crate::routes::hops(dim, |i| gates.contains(&i)) {
        for i in [hop.from, hop.to] {
            kept[i] |= open[i];
        }
    }
    let foot = cliff_foot(dim);
    find(dim.w, dim.h, &open, &kept).into_iter().map(|mut e| {
        let ground = dim.elev[e.mouth];
        e.raised = dim.elev[e.tip] != ground;
        e.cliff = foot[e.tip];
        e
    }).collect()
}

/// The dead ends of a `w` x `h` map whose walkable tiles are `open`, never peeling `kept` ones.
pub fn find(w: usize, h: usize, open: &[bool], kept: &[bool]) -> Vec<DeadEnd> {
    let n = w * h;
    let nb = |i: usize| {
        let (x, y) = (i % w, i / w);
        [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten()
    };
    let place = places(w, h, open, kept);
    let mut live = open.to_vec();
    // (a tile goes when it is an end: one way on, or two turning a corner round a walkable tile)
    let end = |i: usize, live: &[bool]| -> bool {
        if !live[i] || kept[i] || place[i] {
            return false;
        }
        let mut ns = nb(i).filter(|&j| live[j]);
        match (ns.next(), ns.next(), ns.next()) {
            (None, _, _) | (Some(_), None, _) => true,
            (Some(a), Some(b), None) => {
                let (ax, bx) = (a % w, b % w);
                let (ay, by) = (a / w, b / w);
                ax != bx && ay != by && live[if ax == i % w { ay * w + bx } else { by * w + ax }]
            }
            _ => false,
        }
    };
    let mut queue: Vec<usize> = (0..n).filter(|&i| end(i, &live)).collect();
    let mut gone = vec![false; n];
    let mut k = 0;
    while k < queue.len() {
        let i = queue[k];
        k += 1;
        if !end(i, &live) {
            continue;
        }
        live[i] = false;
        gone[i] = true;
        queue.extend(nb(i).filter(|&j| end(j, &live)));
    }
    // steps from the ground that stays
    let mut dist = vec![0u32; n];
    let mut bfs: Vec<usize> = (0..n).filter(|&i| gone[i] && nb(i).any(|j| live[j])).collect();
    for &i in &bfs {
        dist[i] = 1;
    }
    let mut k = 0;
    while k < bfs.len() {
        let i = bfs[k];
        k += 1;
        for j in nb(i).collect::<Vec<_>>() {
            if gone[j] && dist[j] == 0 {
                dist[j] = dist[i] + 1;
                bfs.push(j);
            }
        }
    }
    // (a lone scrap that went whole, touching nothing that stays, starts one step in)
    for i in 0..n {
        if gone[i] && dist[i] == 0 {
            dist[i] = 1;
        }
    }
    // each branch: what went beyond the first step, joined, with the tiles one step in beside it
    let mut seen = vec![false; n];
    let mut mark = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n {
        if !gone[s] || seen[s] || dist[s] < 2 && nb(s).any(|j| live[j]) {
            continue;
        }
        let mut deep = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < deep.len() {
            let i = deep[k];
            k += 1;
            for j in nb(i).collect::<Vec<_>>() {
                if gone[j] && !seen[j] && (dist[j] >= 2 || !nb(j).any(|t| live[t])) {
                    seen[j] = true;
                    deep.push(j);
                }
            }
        }
        let mut tiles = deep.clone();
        for &i in &deep {
            tiles.extend(nb(i).filter(|&j| gone[j] && dist[j] == 1 && !seen[j]));
        }
        tiles.sort_unstable();
        tiles.dedup();
        if let Some(e) = branch(&tiles, &dist, &nb, &mut mark) {
            out.push(e);
        }
    }
    out.sort_by_key(|e| e.tip);
    out
}

/// A branch's tiles as a dead end, if it narrows to a neck and runs on far enough from it.
/// (`mark`: all false, scratch space, left all false)
fn branch<I: Iterator<Item = usize>>(tiles: &[usize], dist: &[u32], nb: &dyn Fn(usize) -> I, mark: &mut [bool]) -> Option<DeadEnd> {
    let tip = *tiles.iter().max_by_key(|&&i| (dist[i], std::cmp::Reverse(i)))?;
    let far = dist[tip];
    let mut layers = vec![0usize; far as usize + 1];
    for &i in tiles {
        layers[dist[i] as usize] += 1;
    }
    let neck = (1..=far).find(|&d| layers[d as usize] <= NECK)?;
    let len = far - neck + 1;
    if len < MIN_LEN {
        return None;
    }
    // from the neck on, what joins the tip
    let mut beyond = vec![tip];
    mark[tip] = true;
    let mut k = 0;
    while k < beyond.len() {
        let i = beyond[k];
        k += 1;
        for j in nb(i) {
            if dist[j] >= neck && !mark[j] && tiles.binary_search(&j).is_ok() {
                mark[j] = true;
                beyond.push(j);
            }
        }
    }
    for &i in &beyond {
        mark[i] = false;
    }
    beyond.sort_unstable();
    let mouth = *beyond.iter().find(|&&i| dist[i] == neck)?;
    let shape = if (neck..=far).any(|d| beyond.iter().filter(|&&i| dist[i] == d).count() > NECK) { Shape::Pocket } else { Shape::Passage };
    Some(DeadEnd { mouth, tip, len, tiles: beyond, shape, raised: false, cliff: false })
}

/// The ground of a baked map at the foot or crest of another region's natural cliff, which is
/// barrier enough there: nothing is grown over it (it would stand as a second barrier beside the
/// cliff, as the rims `terrain_routes::open_cliff_rims` opens).
pub fn cliff_foot(dim: &Dimension) -> Vec<bool> {
    let (w, h) = (dim.w, dim.h);
    let Some(layer) = dim.terrain_tiles.as_deref().and_then(|b| pterrain::art::Layer::decode(b).ok()) else { return vec![false; w * h] };
    let wall: Vec<bool> = (0..w * h).map(|i| layer.recipe(layer.tile_id(i)).tile.sectors.iter().any(|s| s.wall)).collect();
    let cliff = |j: usize| wall[j] && dim.solid[j] != 0 && !tile(dim.ground[j]).liquid;
    (0..w * h).map(|i| crate::terrain_routes::faces_only_cliff(w, h, i, |j| dim.region[j] != dim.region[i], cliff)).collect()
}

/// The tiles of every gate object's band: a gate stands on one tile of it, and the band is the
/// ground of its kind around it that belongs to the same zone without being walkable (the water
/// of an underground river, wall to wall).
fn gate_bands(dim: &Dimension) -> Vec<usize> {
    let (w, n) = (dim.w, dim.w * dim.h);
    let mut band = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for o in dim.objects.iter().filter(|o| o.kind == ObjKind::Gate) {
        let s = obj_tile(dim, o);
        if s >= n || !seen.insert(s) {
            continue;
        }
        let like = |j: usize| dim.ground[j] == dim.ground[s] && dim.zone[j] == dim.zone[s] && dim.zone[j] >= 0 && !walkable(dim, j);
        let mut todo = vec![s];
        band.push(s);
        while let Some(i) = todo.pop() {
            let x = i % w;
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
                if like(j) && seen.insert(j) {
                    band.push(j);
                    todo.push(j);
                }
            }
        }
    }
    band
}

/// The places of a map: tiles inside a [`PLACE`]-square block of walkable ground, but for small
/// places with nothing kept in them.
fn places(w: usize, h: usize, open: &[bool], kept: &[bool]) -> Vec<bool> {
    let n = w * h;
    let mut place = vec![false; n];
    if w < PLACE || h < PLACE {
        return place;
    }
    for y in 0..=h - PLACE {
        for x in 0..=w - PLACE {
            if (0..PLACE).all(|dy| (0..PLACE).all(|dx| open[(y + dy) * w + x + dx])) {
                for dy in 0..PLACE {
                    for dx in 0..PLACE {
                        place[(y + dy) * w + x + dx] = true;
                    }
                }
            }
        }
    }
    let mut seen = vec![false; n];
    for s in 0..n {
        if !place[s] || seen[s] {
            continue;
        }
        let mut comp = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let x = i % w;
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
                if place[j] && !seen[j] {
                    seen[j] = true;
                    comp.push(j);
                }
            }
        }
        if comp.len() <= POCKET && !comp.iter().any(|&i| kept[i]) {
            for i in comp {
                place[i] = false;
            }
        }
    }
    place
}

/// The part of a world a map belongs to, for counting dead ends: the stacked worlds by kind, and
/// interiors as floors of rooms (dungeons, keeps, houses) or as caves (caves, tunnels, grottos).
pub fn area(dim: &Dimension) -> &'static str {
    match dim.kind {
        pcore::types::DimKind::Overworld => "overworld",
        pcore::types::DimKind::Underworld => "underworld",
        pcore::types::DimKind::Sky => "sky",
        pcore::types::DimKind::Interior if dim.is_room_floor() => "rooms",
        pcore::types::DimKind::Interior => "caves",
    }
}

/// Every dead end of a finished world: the index of its map, and the dead end.
pub fn of_world(dims: &[Dimension]) -> Vec<(usize, DeadEnd)> {
    dims.iter().enumerate().flat_map(|(k, d)| census(d, &|_| false).into_iter().map(move |e| (k, e))).collect()
}
