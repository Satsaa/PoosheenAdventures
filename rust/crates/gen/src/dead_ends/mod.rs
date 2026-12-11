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
//!  * a place is ground inside a `place` x `place` (the measures are `content::DEAD_ENDS`) block of walkable tiles, unless the place
//!    is small (`pocket` tiles or fewer) and holds nothing: an empty alcove can be a dead end.
//!  * the rest is peeled from its ends: a tile with at most one walkable neighbour left, or with
//!    two that turn a corner around a walkable tile (the end of a passage two wide), goes. What
//!    is left joins everything kept; what went hangs off it.
//!  * what went is measured from the ground that stays (steps, `dist`). A dead end is a branch
//!    whose cross-section somewhere narrows to `neck` tiles or fewer and runs on from there for
//!    at least `min_len` steps to its tip. The corner of a field narrows too, but only at its very
//!    point, so it is no dead end; a passage, a ledge strip or an alcove behind a gap is.

use content::{tile, TileIs};
use pcore::types::{Dimension, ObjKind};

use crate::cul_de_sacs::{leads_on, rewards, tile as obj_tile};

pub(crate) mod rooms;
pub(crate) mod stack;
#[cfg(test)]
mod tests;


use content::DEAD_ENDS as RULE;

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
}

/// Walkable ground of a finished map, as the census sees it.
pub fn walkable(dim: &Dimension, i: usize) -> bool {
    dim.solid[i] == 0 && dim.zone.get(i).is_some_and(|&z| z >= 0) && tile(dim.ground[i]).is != TileIs::Gap
}

/// The dead ends of a finished map, in order of their tips. `keep` adds gate tiles the map does
/// not list (the barriers while the map is being made); the map's own gates are known anyway.
pub fn census(dim: &Dimension, keep: &dyn Fn(usize) -> bool) -> Vec<DeadEnd> {
    census_of(dim, &|i| walkable(dim, i), keep)
}

/// [`census`] of a map still being made, whose walkable ground is `walk` (its zones are not
/// drawn yet).
pub fn census_of(dim: &Dimension, walk: &dyn Fn(usize) -> bool, keep: &dyn Fn(usize) -> bool) -> Vec<DeadEnd> {
    let n = dim.w * dim.h;
    let w = dim.w;
    let mut open: Vec<bool> = (0..n).map(walk).collect();
    // furniture: a prop standing on the floor, not part of a mass (no 2x2 of closed tiles holds it)
    // (what lies off the map is closed)
    let shut = |x: i64, y: i64| x < 0 || y < 0 || x >= w as i64 || y >= dim.h as i64 || !walk(y as usize * w + x as usize);
    let furn: Vec<usize> = (0..n).filter(|&i| {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        dim.solid[i] != 0 && dim.deco[i] != 0 && !matches!(tile(dim.ground[i]).is, TileIs::Gap | TileIs::Liquid)
            && ![(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|&(ax, ay)| (0..2).all(|dy| (0..2).all(|dx| shut(x - ax + dx, y - ay + dy))))
    }).collect();
    for i in furn { open[i] = true; }
    let mut kept = vec![false; n];
    let things = dim.objects.iter().filter(|o| leads_on(o) || rewards(o)).map(|o| obj_tile(dim, o));
    for i in things.filter(|&i| i < n) {
        open[i] = true;
        kept[i] = true;
    }
    for o in dim.objects.iter().filter(|o| rewards(o)) {
        let i = obj_tile(dim, o);
        if i >= n { continue; }
        let mut ring = vec![i];
        for _ in 0..RULE.halo {
            let mut next = Vec::new();
            for &c in &ring {
                let x = c % w;
                for j in [(x > 0).then(|| c - 1), (x + 1 < w).then_some(c + 1), c.checked_sub(w), (c + w < n).then_some(c + w)].into_iter().flatten() {
                    if open[j] && !kept[j] { kept[j] = true; next.push(j); }
                }
            }
            ring = next;
        }
    }
    // a gate is walked (or swum, or flown) through: it and the ground on either side of it stay
    let gate: Vec<usize> = dim.gate_tiles.iter().flatten().copied().chain((0..n).filter(|&i| keep(i))).chain(gate_bands(dim)).filter(|&i| i < n).collect();
    for &i in &gate {
        open[i] = true;
        kept[i] = true;
    }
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
    find(dim.w, dim.h, &open, &kept).into_iter().map(|mut e| {
        let ground = dim.elev[e.mouth];
        e.raised = dim.elev[e.tip] != ground;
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
    let neck = (1..=far).find(|&d| layers[d as usize] <= RULE.neck)?;
    let len = far - neck + 1;
    if len < RULE.min_len {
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
    let widest = (neck..=far).map(|d| beyond.iter().filter(|&&i| dist[i] == d).count()).max().unwrap_or(1);
    let shape = if widest > RULE.neck { Shape::Pocket } else { Shape::Passage };
    // (a run two wide and three long is the corner of a field against a slanting wall: a passage
    // runs a step further for each tile it is wider)
    if shape == Shape::Passage && len < RULE.min_len + widest as u32 - 1 {
        return None;
    }
    Some(DeadEnd { mouth, tip, len, tiles: beyond, shape, raised: false })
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

/// The places of a map: tiles inside a `place`-square block of walkable ground, but for small
/// places with nothing kept in them.
fn places(w: usize, h: usize, open: &[bool], kept: &[bool]) -> Vec<bool> {
    let n = w * h;
    const PLACE: usize = RULE.place;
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
        if comp.len() <= RULE.pocket && !comp.iter().any(|&i| kept[i]) {
            for i in comp {
                place[i] = false;
            }
        }
    }
    place
}

/// Where each creature standing on `tiles` goes to leave them: the nearest ground it can walk to
/// (over open tiles that `pass`) that is `free` and that no other takes. Pairs of (index of the
/// object, tile to stand on); `None` when one has nowhere to go.
pub(crate) fn ways_out(dim: &Dimension, tiles: &[usize], pass: &dyn Fn(usize) -> bool, free: &dyn Fn(usize) -> bool) -> Option<Vec<(usize, usize)>> {
    let (w, n) = (dim.w, dim.w * dim.h);
    let mut moves: Vec<(usize, usize)> = vec![];
    for (k, o) in dim.objects.iter().enumerate() {
        let from = o.y as usize * w + o.x as usize;
        if o.kind != ObjKind::Enemy || !tiles.contains(&from) {
            continue;
        }
        let mut seen = vec![false; n];
        let mut todo = vec![from];
        seen[from] = true;
        let mut at = 0;
        let mut to = None;
        while at < todo.len() && to.is_none() {
            let i = todo[at];
            at += 1;
            let x = i % w;
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
                if seen[j] || dim.solid[j] != 0 || !pass(j) {
                    continue;
                }
                seen[j] = true;
                todo.push(j);
                if to.is_none() && !tiles.contains(&j) && free(j) && !moves.iter().any(|m| m.1 == j) {
                    to = Some(j);
                }
            }
        }
        moves.push((k, to?));
    }
    Some(moves)
}

/// How near each tile is to a door set in a wall, in tiles either way, as far as that door's wall
/// is read (`Dimension::in_straight_wall`): 0 at the door, `DOOR_REACH + 1` out of its reach.
/// Closing ground within reach could turn the wall the door stands in.
pub(crate) fn by_doors(dim: &Dimension) -> Vec<i64> {
    let (w, h) = (dim.w as i64, dim.h as i64);
    let mut near = vec![DOOR_REACH + 1; dim.w * dim.h];
    for o in dim.objects.iter().filter(|o| crate::tile_util::door_dir(dim, o).is_some()) {
        let (ox, oy) = (o.x as i64, o.y as i64);
        for y in (oy - DOOR_REACH).max(0)..=(oy + DOOR_REACH).min(h - 1) {
            for x in (ox - DOOR_REACH).max(0)..=(ox + DOOR_REACH).min(w - 1) {
                let at = &mut near[(y * w + x) as usize];
                *at = (*at).min((x - ox).abs().max((y - oy).abs()));
            }
        }
    }
    near
}

/// How far from a door its wall is read, in tiles either way (`Dimension::in_straight_wall`).
pub(crate) const DOOR_REACH: i64 = 2;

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

/// The kind a dead end is counted as: the part of the world it is in, its shape, and whether it
/// lies above the ground it opens from (a ledge).
pub fn kind(dim: &Dimension, e: &DeadEnd) -> String {
    format!("{}/{:?}{}", area(dim), e.shape, if e.raised { "/raised" } else { "" })
}

/// Every dead end of a finished world: the index of its map, and the dead end.
pub fn of_world(dims: &[Dimension]) -> Vec<(usize, DeadEnd)> {
    dims.iter().enumerate().flat_map(|(k, d)| census(d, &|_| false).into_iter().map(move |e| (k, e))).collect()
}
