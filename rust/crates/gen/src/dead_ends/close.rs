//! Closing the dead ends of a map, as the census finds them.

use content::{tile, BiomeId, TileIs, D};
use indexmap::IndexMap;
use pcore::types::{DimKind, Dimension, LocId, ObjKind};

use super::{census, walkable, DeadEnd};
use crate::cul_de_sacs::tile as obj_tile;

/// Ground a closed dead end leaves cut off beside it, of at most this many tiles, closes with it.
const SCRAP: usize = 4;

/// Close the dead ends of a map, so none is left as walkable ground: every tile of one becomes
/// part of what stands around it. Built or raised ground (a wall, a rock face, a cliff) is raised
/// over it, as the walls are; beside a chasm it falls into the chasm; on a map whose look is baked
/// from its landscape (where the ground itself cannot change) the region's own solid scenery grows
/// over it, as [`crate::stack_scenery`] fills ground nobody walks. What stands on a closed tile goes
/// with it (an enemy). A zone's anchor in a dead end moves out to the nearest ground of its zone
/// that stays; a dead end that is all of its zone stays open (the logic's slots see to it).
/// `keep`: tiles never closed (the gates); `settles`: the walls are settled after (else what came
/// out of shape is closed under rubble instead). Returns how many tiles were closed.
pub fn close(dim: &mut Dimension, keep: &dyn Fn(usize) -> bool, anchors: &mut IndexMap<usize, LocId>, settles: bool) -> usize {
    let n = dim.w * dim.h;
    let mut closed = 0;
    let foot = super::cliff_foot(dim);
    // (closing one can leave the ground it hung from as a shorter one: a few rounds settle it)
    for _ in 0..4 {
        let mut found = census(dim, keep);
        for e in &mut found {
            e.tiles.retain(|&i| !foot[i]);
        }
        found.retain(|e| e.tiles.contains(&e.tip));
        if found.is_empty() {
            break;
        }
        let mut shut = vec![false; n];
        for e in &found {
            for &i in &e.tiles {
                shut[i] = true;
            }
        }
        let mut any = false;
        for e in &found {
            let held: Vec<usize> = e.tiles.iter().copied().filter(|i| anchors.contains_key(i)).collect();
            let moves: Option<Vec<(usize, usize)>> = held.iter().map(|&a| nearest_kept(dim, a, &shut).map(|to| (a, to))).collect();
            let Some(moves) = moves else {
                for &i in &e.tiles {
                    shut[i] = false;
                }
                continue;
            };
            for (from, to) in moves {
                *anchors = anchors.drain(..).map(|(k, v)| (if k == from { to } else { k }, v)).collect();
            }
            any = true;
        }
        if !any {
            break;
        }
        let w = dim.w;
        // a scrap of ground the dead end leaves on its own beside it (a corner it turned) goes too
        let held: std::collections::HashSet<usize> = dim.objects.iter().map(|o| obj_tile(dim, o)).chain(anchors.keys().copied()).collect();
        for e in &mut found {
            if !shut[e.tip] {
                continue;
            }
            let mut more = Vec::new();
            for s in e.tiles.iter().flat_map(|&i| around8(w, dim.h, i).take(4)).collect::<Vec<_>>() {
                if shut[s] || !walkable(dim, s) {
                    continue;
                }
                let mut comp = vec![s];
                let mut k = 0;
                while k < comp.len() && comp.len() <= SCRAP {
                    let i = comp[k];
                    k += 1;
                    for j in around8(w, dim.h, i).take(4) {
                        if !shut[j] && walkable(dim, j) && !comp.contains(&j) {
                            comp.push(j);
                        }
                    }
                }
                if comp.len() <= SCRAP && !comp.iter().any(|&i| held.contains(&i) || keep(i)) {
                    for i in comp {
                        shut[i] = true;
                        more.push(i);
                    }
                }
            }
            e.tiles.extend(more);
        }
        dim.objects.retain(|o| o.kind != ObjKind::Enemy || !shut[(o.y as usize * w + o.x as usize).min(n - 1)]);
        let filled: Vec<&DeadEnd> = found.iter().filter(|e| shut[e.tip]).collect();
        let was: Vec<Vec<Was>> = filled.iter().map(|e| e.tiles.iter().map(|&i| Was::of(dim, i)).collect()).collect();
        let flown = flights(dim, keep);
        let whole = pieces(dim, keep);
        for e in &filled {
            fill(dim, &e.tiles, &shut);
            closed += e.tiles.len();
        }
        // where no wall pass follows, raised ground that came out of shape (too thin to be a place
        // of its own) goes back, and the dead end is closed under rubble instead
        if !settles {
            let mut bad = vec![false; n];
            for t in shape::tileset::check_tiles(dim) {
                let (x, y) = (t.x as i64, t.y as i64);
                for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < dim.h {
                        bad[ny as usize * w + nx as usize] = true;
                    }
                }
            }
            for (e, was) in filled.iter().zip(&was) {
                if e.tiles.iter().any(|&i| bad[i]) {
                    for (&i, t) in e.tiles.iter().zip(was) {
                        t.put(dim, i);
                    }
                    for &i in &e.tiles {
                        overgrow(dim, i, &[]);
                    }
                }
            }
        }
        // a flight that crossed a closed tile (a launch over a chasm's rim) must still fly: what
        // stands in its way goes back, and falls into the chasm beside it if there is one
        let now = flights(dim, keep);
        let mut across = vec![false; n];
        for &(a, b) in flown.iter().filter(|&&(a, b)| !shut[a] && !shut[b] && !now.contains(&(a, b))) {
            let (ax, ay, bx, by) = (a % w, a / w, b % w, b / w);
            for y in ay.min(by).saturating_sub(1)..=(ay.max(by) + 1).min(dim.h - 1) {
                for x in ax.min(bx).saturating_sub(1)..=(ax.max(bx) + 1).min(w - 1) {
                    across[y * w + x] = true;
                }
            }
        }
        for (e, was) in filled.iter().zip(&was) {
            if e.tiles.iter().any(|&i| across[i]) {
                for (&i, t) in e.tiles.iter().zip(was) {
                    t.put(dim, i);
                }
                closed -= e.tiles.len();
                if fall(dim, &e.tiles, &shut) {
                    closed += e.tiles.len();
                }
            }
        }
        for e in &filled {
            strand(dim, &e.tiles, keep);
        }
        // a zone is walked as one piece or as the pieces moves join: closing must not split one
        let now = pieces(dim, keep);
        let split: Vec<i32> = now.iter().filter(|(z, &k)| k > whole.get(z).copied().unwrap_or(0)).map(|(&z, _)| z).collect();
        if !split.is_empty() {
            for (e, was) in filled.iter().zip(&was) {
                if e.tiles.iter().zip(was).any(|(&i, t)| split.contains(&t.zone) || around8(w, dim.h, i).any(|j| split.contains(&dim.zone[j]))) {
                    for (&i, t) in e.tiles.iter().zip(was) {
                        t.put(dim, i);
                    }
                    closed -= e.tiles.len();
                }
            }
        }
    }
    closed
}

/// Water or a chasm one could step into from a closed dead end and from nowhere else now (no
/// walkable ground, gate or object touches it): it is no longer part of anyone's zone, as open sea
/// is not.
fn strand(dim: &mut Dimension, tiles: &[usize], keep: &dyn Fn(usize) -> bool) {
    let (w, h) = (dim.w, dim.h);
    // (a gate or anything standing in it keeps it someone's)
    let held: std::collections::HashSet<usize> = dim.gate_tiles.iter().flatten().copied().chain(dim.objects.iter().map(|o| obj_tile(dim, o))).collect();
    let walkable = |dim: &Dimension, j: usize| walkable(dim, j) || keep(j) || held.contains(&j);
    let floor = |dim: &Dimension, j: usize| dim.solid[j] == 0 && dim.zone[j] >= 0;
    for &i in tiles {
        for s in around8(w, h, i).take(4) {
            if !floor(dim, s) || walkable(dim, s) {
                continue;
            }
            let z = dim.zone[s];
            let mut comp = vec![s];
            let mut seen = std::collections::HashSet::from([s]);
            let mut k = 0;
            let mut reached = false;
            while k < comp.len() && !reached {
                let c = comp[k];
                k += 1;
                for j in around8(w, h, c).take(4) {
                    if dim.zone[j] == z && floor(dim, j) && seen.insert(j) {
                        reached |= walkable(dim, j);
                        comp.push(j);
                    }
                }
            }
            if !reached {
                for c in comp {
                    dim.zone[c] = -1;
                }
            }
        }
    }
}

/// How many walking pieces each zone has: ground one walks across without leaving the zone or
/// passing a gate (`keep`), as the route check sees it.
fn pieces(dim: &Dimension, keep: &dyn Fn(usize) -> bool) -> std::collections::BTreeMap<i32, usize> {
    let (w, h) = (dim.w, dim.h);
    let floor = |i: usize| dim.solid[i] == 0 && dim.zone[i] >= 0 && !keep(i);
    let mut seen = vec![false; w * h];
    let mut out = std::collections::BTreeMap::new();
    for s in 0..w * h {
        if seen[s] || !floor(s) {
            continue;
        }
        *out.entry(dim.zone[s]).or_insert(0) += 1;
        seen[s] = true;
        let mut todo = vec![s];
        while let Some(i) = todo.pop() {
            for j in around8(w, h, i).take(4) {
                if !seen[j] && floor(j) && dim.zone[j] == dim.zone[s] {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
    }
    out
}

/// Every flight of a map (a move from one tile to another), as (from, to).
fn flights(dim: &Dimension, keep: &dyn Fn(usize) -> bool) -> std::collections::HashSet<(usize, usize)> {
    let gates: std::collections::HashSet<usize> = dim.gate_tiles.iter().flatten().copied().collect();
    crate::routes::hops(dim, |i| gates.contains(&i) || keep(i)).into_iter().map(|h| (h.from, h.to)).collect()
}

/// Let a dead end's `tiles` fall into the chasm beside them, if there is one.
fn fall(dim: &mut Dimension, tiles: &[usize], shut: &[bool]) -> bool {
    let w = dim.w;
    let n = w * dim.h;
    let Some(g) = tiles.iter().flat_map(|&i| around8(w, dim.h, i)).find(|&j| j < n && !shut[j] && tile(dim.ground[j]).is == TileIs::Gap) else { return false };
    for &i in tiles {
        dim.ground[i] = dim.ground[g];
        dim.elev[i] = dim.elev[g];
        dim.solid[i] = dim.solid[g];
        dim.zone[i] = dim.zone[g];
        dim.deco[i] = D::NONE;
    }
    true
}

/// The eight tiles around tile `i` of a `w` x `h` map, the four sides first.
fn around8(w: usize, h: usize, i: usize) -> impl Iterator<Item = usize> {
    let (w, h) = (w as i64, h as i64);
    let (x, y) = ((i as i64) % w, (i as i64) / w);
    [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().filter_map(move |(dx, dy)| {
        let (nx, ny) = (x + dx, y + dy);
        (nx >= 0 && ny >= 0 && nx < w && ny < h).then(|| (ny * w + nx) as usize)
    })
}

/// What a tile was, to put back.
struct Was {
    ground: u8,
    elev: i8,
    solid: u8,
    deco: u8,
    zone: i32,
    lip: Option<u8>,
}

impl Was {
    fn of(dim: &Dimension, i: usize) -> Was {
        Was { ground: dim.ground[i], elev: dim.elev[i], solid: dim.solid[i], deco: dim.deco[i], zone: dim.zone[i], lip: dim.lip.as_ref().map(|l| l[i]) }
    }
    fn put(&self, dim: &mut Dimension, i: usize) {
        (dim.ground[i], dim.elev[i], dim.solid[i], dim.deco[i], dim.zone[i]) = (self.ground, self.elev, self.solid, self.deco, self.zone);
        if let (Some(lip), Some(v)) = (dim.lip.as_mut(), self.lip) {
            lip[i] = v;
        }
    }
}

/// The nearest walkable tile of tile `a`'s zone that is not `shut`, walking through the zone.
fn nearest_kept(dim: &Dimension, a: usize, shut: &[bool]) -> Option<usize> {
    let (w, n) = (dim.w, dim.w * dim.h);
    let z = dim.zone[a];
    let mut seen = vec![false; n];
    let mut queue = vec![a];
    seen[a] = true;
    let mut k = 0;
    while k < queue.len() {
        let i = queue[k];
        k += 1;
        if !shut[i] {
            return Some(i);
        }
        let x = i % w;
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten() {
            if !seen[j] && dim.zone[j] == z && walkable(dim, j) {
                seen[j] = true;
                queue.push(j);
            }
        }
    }
    None
}

/// Fill one dead end's `tiles` with one thing that stands around it, so it closes as one piece:
/// the highest raised ground beside it (not water, not a chasm), else the chasm beside it, else
/// solid scenery. On a baked map it is always scenery. (`shut`: tiles about to close, which are
/// no source.)
fn fill(dim: &mut Dimension, tiles: &[usize], shut: &[bool]) {
    let (w, h) = (dim.w, dim.h);
    let by: Vec<usize> = tiles.iter().flat_map(|&i| around8(w, h, i)).filter(|&j| !shut[j] && !walkable(dim, j)).collect();
    // (the underworld's heights are the landscape's own, as the overworld's are: closed ground
    // there keeps its height, so it is raised only into a mass that stands at that height)
    let native = dim.kind == DimKind::Underworld;
    let level = |j: usize| !native || tiles.iter().all(|&i| dim.elev[i] == dim.elev[j]);
    let mass = by.iter().copied().filter(|&j| dim.solid[j] != 0 && !matches!(tile(dim.ground[j]).is, TileIs::Liquid | TileIs::Gap) && level(j)).max_by_key(|&j| (dim.elev[j], std::cmp::Reverse(j)));
    if dim.terrain_tiles.is_none() {
        if let Some(m) = mass {
            for &i in tiles {
                crate::settle::raise(dim, i, m);
            }
            return;
        }
        if fall(dim, tiles, shut) {
            return;
        }
    }
    for &i in tiles {
        let near: Vec<usize> = around8(w, h, i).collect();
        overgrow(dim, i, &near);
    }
}

/// Close tile `i` under solid scenery: a neighbour's (in `by`) if it is the region's own, else
/// the region's, else a rock.
fn overgrow(dim: &mut Dimension, i: usize, by: &[usize]) {
    let style = usize::try_from(dim.region[i]).ok().and_then(|r| dim.regions.get(r)).and_then(|r| BiomeId::from_name(&r.biome)).and_then(content::style);
    let own = |d: u8| d != D::NONE && style.is_some_and(|s| s.solid.contains(&d) || s.rim.contains(&d));
    let deco = by.iter().map(|&j| dim.deco[j]).find(|&d| own(d)).or_else(|| style.and_then(|s| (!s.solid.is_empty()).then(|| s.solid[i % s.solid.len()]))).unwrap_or(D::ROCK);
    dim.solid[i] = 1;
    dim.deco[i] = deco;
    dim.zone[i] = -1;
}
