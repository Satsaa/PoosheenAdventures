//! Port of `demo/src/gen/settle.ts`.
//! The generator's tidy-up, driven by the tile table (core/tileset.ts): wherever a prop's need is
//! not met it becomes what the table names, or goes. It asks exactly the questions the checker
//! asks, so what is settled here cannot be reported there, and nothing here knows about trees or
//! cliffs. (That raised ground always keeps a top is not settled here: the terrain model itself
//! fits faces to the room they have, see core/shape.ts.)
//! (Split by size: `settleShape` is in `settle_shape.rs`.)

use canon::{I8a, U8a};
use content::{is_building, is_void, prop, tile, WaterKind, D};
use pcore::types::{DimKind, Dimension};
use shape::tileset::{need, tile_ctx};

pub use crate::settle_shape::settle_shape;

/// Would closing walkable tile c leave everything around it as connected as before? True when the
/// walkable tiles beside it can still reach each other without it, staying within three tiles of
/// it, so no path anywhere can have depended on c. (Steps of height are not walked without
/// stairs, and tiles with stairs are never offered here, so only equal heights count as joined.)
/// (`gate_at`: the gate tiles `settleShape` was given; the TS keeps them in a module variable.)
pub(crate) fn spare(dim: &Dimension, c: usize, gate_at: &dyn Fn(usize) -> bool) -> bool {
    let (w, h) = (dim.w, dim.h);
    let (x, y) = (c % w, c / w);
    const R: usize = 3;
    if x < 1 || y < 1 || x >= w - 1 || y >= h - 1 {
        return false; // the map's edge: leave it alone
    }
    // (a gate's tile joins nothing: the ground on its two sides is two places)
    let sides: Vec<usize> = [c - w, c + 1, c + w, c - 1].into_iter().filter(|&j| dim.solid[j] == 0 && !gate_at(j)).collect();
    // (nor is the ground right at a gate ever given up: it is the way to it)
    if gate_at(c) || gate_at(c - w) || gate_at(c + 1) || gate_at(c + w) || gate_at(c - 1) {
        return false;
    }
    if sides.len() <= 1 {
        return true;
    }
    // (the tiles within R of c, as a 7 x 7 window: only asked, never iterated)
    let slot = |m: usize| (m / w + R - y) * (2 * R + 1) + (m % w + R - x);
    let mut seen = [false; (2 * R + 1) * (2 * R + 1)];
    seen[slot(sides[0])] = true;
    let mut todo = vec![sides[0]];
    while let Some(k) = todo.pop() {
        let (kx, ky) = ((k % w) as i64, (k / w) as i64);
        for (dx, dy) in [(0i64, -1i64), (1, 0), (0, 1), (-1, 0)] {
            let (xx, yy) = (kx + dx, ky + dy);
            if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 || (xx - x as i64).abs() > R as i64 || (yy - y as i64).abs() > R as i64 {
                continue;
            }
            let m = (yy * w as i64 + xx) as usize;
            if m == c || seen[slot(m)] || dim.solid[m] != 0 || gate_at(m) || dim.elev[m] != dim.elev[k] {
                continue;
            }
            seen[slot(m)] = true;
            todo.push(m);
        }
    }
    sides.iter().all(|&k| seen[slot(k)])
}

/// the four neighbours of i in the TS order `[x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1, i - w, i + w]`, those on the map
fn around(i: usize, w: usize, n: usize) -> impl Iterator<Item = usize> {
    let x = i % w;
    let ii = i as i64;
    let (wi, ni) = (w as i64, n as i64);
    [if x > 0 { ii - 1 } else { -1 }, if x < w - 1 { ii + 1 } else { -1 }, ii - wi, ii + wi].into_iter().filter(move |&j| j >= 0 && j < ni).map(|j| j as usize)
}

/// the level of the ground at j as a shore: its own where it is open (or outside any region), else its region's
fn shore_level(dim: &Dimension, j: usize, local_shores: bool) -> f64 {
    let r = dim.region[j];
    if local_shores || dim.solid[j] == 0 || r < 0 {
        f64::from(dim.elev[j])
    } else {
        crate::tile_util::region_info(dim, r as usize).map_or(f64::from(dim.elev[j]), |x| x.elev)
    }
}

/// Water never stands over the land beside it. Where flowing water runs beside ground lower than
/// itself (open or closed, a rim being ground too) the ground has dropped under the river, and so
/// does the river: it falls to that ground's level there (a waterfall, across its flow). A wall
/// (`tile().wall`: masonry, a cave wall) beside water is its bank, and stands at least at the level
/// of the water it holds.
pub(crate) fn banks(dim: &mut Dimension, flow: Option<&[u8]>) {
    let (w, n) = (dim.w, dim.w * dim.h);
    let wet = |dim: &Dimension, i: usize| tile(dim.ground[i]).liquid;
    let beside = |i: usize| {
        let x = i % w;
        [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), Some(i + w).filter(|&j| j < n)].into_iter().flatten()
    };
    for i in 0..n {
        if !wet(dim, i) || flow.and_then(|f| f.get(i)).copied().unwrap_or(0) == 0 {
            continue;
        }
        let low = beside(i).filter(|&j| !wet(dim, j) && !tile(dim.ground[j]).wall && !tile(dim.ground[j]).open).map(|j| dim.elev[j]).min();
        if let Some(low) = low.filter(|&low| low < dim.elev[i]) {
            dim.elev[i] = low;
        }
    }
    for i in 0..n {
        if !wet(dim, i) {
            continue;
        }
        for j in beside(i) {
            if tile(dim.ground[j]).wall && dim.elev[j] < dim.elev[i] {
                dim.elev[j] = dim.elev[i];
            }
        }
    }
}

fn deep(g: u8) -> bool {
    tile(g).water == Some(WaterKind::Deep)
}

/// Every body of still water is one level: that of the lowest shore it touches (land, or a river
/// that runs into it). That goes for the open sea and for every lake with deep water in it. Low
/// shores then meet the water with a bank, not a wall, and there is never a step, and so never a
/// wall, between two tiles of water. Higher ground that reaches the water ends in a cliff, as it
/// should. Rivers keep their own levels: they are the logic's, and they fall where they step.
pub(crate) fn sea_level(dim: &mut Dimension, local_shores: bool) {
    let (w, h) = (dim.w, dim.h);
    let n = w * h;
    let land_kind = dim.kind == DimKind::Overworld || dim.kind == DimKind::Underworld;
    // a river or a pool lies on the level of its lower bank, never in a trench below both: each
    // water tile comes up to the lowest land beside it (tiles in mid-stream follow the ones at the
    // banks). Where the land steps down, so does the water, and it falls there.
    if land_kind {
        let wet = |dim: &Dimension, i: usize| tile(dim.ground[i]).liquid;
        let mut want = vec![-1i16; n];
        for i in 0..n {
            if !wet(dim, i) {
                continue;
            }
            let mut low = 99.0;
            for j in around(i, w, n) {
                if wet(dim, j) || is_void(dim.ground[j]) {
                    continue;
                }
                let e = shore_level(dim, j, local_shores);
                if e < low {
                    low = e;
                }
            }
            if low != 99.0 {
                want[i] = low as i16;
            }
        }
        // a river is one level from bank to bank: across its flow, every tile lies on the level of the
        // lower bank (the higher bank meets it with a cliff). Only along the flow does it step, and
        // there it falls over its whole width.
        if let Some(flow) = &dim.flow {
            let low = want.clone();
            for i in 0..n {
                let f = flow[i];
                if f == 0 || !wet(dim, i) {
                    continue;
                }
                let across = if f == 1 || f == 3 { 1 } else { w as i64 };
                let y = i / w;
                let mut m = if low[i] >= 0 { low[i] } else { 99 };
                for s in [-1i64, 1] {
                    for k in 1..=8 {
                        let j = i as i64 + s * across * k;
                        if j < 0 || j >= n as i64 || (across == 1 && j as usize / w != y) || !wet(dim, j as usize) {
                            break;
                        }
                        let j = j as usize;
                        if low[j] >= 0 && low[j] < m {
                            m = low[j];
                        }
                    }
                }
                if m != 99 {
                    want[i] = m;
                }
            }
        }
        let mut front: Vec<usize> = (0..n).filter(|&i| want[i] >= 0).collect();
        while !front.is_empty() {
            let mut next = Vec::new();
            for &i in &front {
                for j in around(i, w, n) {
                    if !wet(dim, j) || want[j] >= 0 {
                        continue;
                    }
                    want[j] = want[i];
                    next.push(j);
                }
            }
            front = next;
        }
        for i in 0..n {
            if want[i] >= 0 && want[i] != i16::from(dim.elev[i]) && !deep(dim.ground[i]) {
                dim.elev[i] = f64::from(want[i]) as i8;
            }
        }
    }
    if dim.kind == DimKind::Overworld {
        still_water(dim, local_shores);
    }
    // and at a bend, or where a river runs along other water: it stands above the water beside it
    // only where it flows into it (once the sea and the lakes have their levels)
    if land_kind {
        if let Some(flow) = dim.flow.clone() {
            let wet = |dim: &Dimension, i: usize| tile(dim.ground[i]).liquid;
            for _pass in 0..8 {
                let mut changed = false;
                for i in 0..n {
                    let f = flow[i];
                    if f == 0 || !wet(dim, i) || deep(dim.ground[i]) {
                        continue;
                    }
                    let ii = i as i64;
                    let down = match f {
                        1 => ii - w as i64,
                        2 => ii + 1,
                        3 => ii + w as i64,
                        _ => ii - 1,
                    };
                    for j in around(i, w, n) {
                        if j as i64 == down || !wet(dim, j) || dim.elev[j] >= dim.elev[i] {
                            continue;
                        }
                        dim.elev[i] = dim.elev[j];
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
    }
}

/// The open sea and every lake with deep water in it: one level each, that of its lowest shore.
fn still_water(dim: &mut Dimension, local_shores: bool) {
    let (w, h) = (dim.w, dim.h);
    let n = w * h;
    let water = |dim: &Dimension, i: usize| tile(dim.ground[i]).water.is_some();
    let still = |dim: &Dimension, i: usize| water(dim, i) && !dim.flow.as_ref().is_some_and(|f| f[i] != 0) && (deep(dim.ground[i]) || dim.region[i] < 0 || dim.zone[i] < 0);
    let mut seen = vec![0u8; n];
    for s in 0..n {
        if seen[s] != 0 || !still(dim, s) {
            continue;
        }
        let mut body = vec![s];
        seen[s] = 1;
        let (mut level, mut wet, mut is_deep) = (99.0_f64, 99.0, false);
        let mut k = 0;
        while k < body.len() {
            let i = body[k];
            if deep(dim.ground[i]) || dim.region[i] < 0 {
                is_deep = true;
                if local_shores { level = level.min(f64::from(dim.elev[i])); }
            }
            for j in around(i, w, n) {
                if seen[j] != 0 {
                    continue;
                }
                if still(dim, j) {
                    seen[j] = 1;
                    body.push(j);
                    continue;
                }
                if is_void(dim.ground[j]) || tile(dim.ground[j]).molten {
                    continue;
                }
                // other water it touches (a lake's shallows, a river mouth) sets the level before any land does
                if water(dim, j) {
                    if f64::from(dim.elev[j]) < wet {
                        wet = f64::from(dim.elev[j]);
                    }
                    continue;
                }
                let e = shore_level(dim, j, local_shores);
                if e < level {
                    level = e;
                }
            }
            k += 1;
        }
        if wet < level {
            level = wet;
        }
        if is_deep && level != 99.0 {
            for &i in &body {
                dim.elev[i] = level as i8;
            }
        }
    }
}

/// a map's terrain at some moment: what the wall rules read
#[derive(Clone, Debug)]
pub struct Terrain {
    pub elev: I8a,
    pub solid: U8a,
    pub ground: U8a,
}

/// Make tile c part of the raised ground of tile i.
pub(crate) fn raise(dim: &mut Dimension, c: usize, i: usize) {
    dim.ground[c] = dim.ground[i];
    dim.elev[c] = dim.elev[i];
    dim.solid[c] = 1;
    dim.deco[c] = D::NONE;
    dim.zone[c] = -1;
    if let Some(lip) = dim.lip.as_mut() {
        lip[c] = lip[i];
    }
}

pub fn settle_tiles(dim: &mut Dimension, keep_tile: &dyn Fn(usize) -> bool, gate: &dyn Fn(usize) -> bool, since: Option<&Terrain>) {
    settle_shape(dim, keep_tile, gate, since);
    settle_props(dim);
}

pub(crate) fn settle_props(dim: &mut Dimension) {
    // (what a need asks never looks at props, so the new props are worked out first and set after)
    let mut deco = dim.deco.clone();
    {
        let c = tile_ctx(dim);
        let n = dim.w * dim.h;
        for i in 0..n {
            // a replacement has needs of its own, so look again (a few times is plenty: chains are short)
            let mut pass = 0;
            while pass < 3 && deco[i] != 0 {
                pass += 1;
                let Some(spec) = prop(deco[i]) else { break };
                if is_building(deco[i]) {
                    break; // buildings are placed whole, never tidied away
                }
                let Some(&unmet) = spec.needs.iter().find(|&&nd| !(need(nd).holds)(&c, i)) else { break };
                deco[i] = spec.instead.and_then(|x| x.get(unmet)).unwrap_or(D::NONE);
            }
        }
    }
    dim.deco = deco;
}
