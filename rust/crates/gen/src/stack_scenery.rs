//! Port of `demo/src/gen/stackFeatures.ts`, part 3: footpaths, scenery, lava pools and outcrops,
//! laid once everything that matters is placed.

use pcore::types::BiomeId;
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

use content::{biome, tile, D, T};
use pcore::types::DimKind;

use crate::blueprint::Ctx;
use crate::landscape::castle::Part;
use crate::spatial::FILL;
use crate::stack_base::{get, style_of, truthy, Holds, Outcrop, ST};
use crate::stack_features::{sea_level, SEA_LEVEL};

/// Mark the overhead gate and corner towers after gameplay placement. The open passage keeps its
/// ground, connections and collision. A tile already occupied by a gameplay object stays clear.
pub(crate) fn dress_castle_gates(st: &mut ST) {
    for &(region, castle) in &st.castles {
        let (left, right) = castle.gate();
        let (_, _, _, court_end) = castle.court();
        let gateway = (court_end..castle.side).rev().find(|&y| {
            [left - 1, right].into_iter().all(|x| castle.part(x, y) != Part::Open)
                && (left - 1..=right).all(|x| {
                    let i = castle.at(st.w, x, y);
                    st.owner[i] == region as i16
                        && (if x < left || x == right { st.dim.ground[i] == T::WALL } else { st.dim.solid[i] == 0 })
                        && st.dim.deco[i] == D::NONE
                        && st.river[i] == 0
                        && !st.barriers.contains_key(&i)
                        && !st.dim.objects.iter().any(|o| o.x as usize == i % st.w && o.y as usize == i / st.w)
                })
        });
        if let Some(y) = gateway {
            for x in left - 1..=right {
                st.dim.deco[castle.at(st.w, x, y)] = D::GATEHOUSE;
            }
        }
        for ((x, y), walk) in castle.drums() {
            let i = castle.at(st.w, x, y);
            if let Some(drum) = content::tower_drum(walk).filter(|_| st.dim.ground[i] == T::WALL && st.dim.deco[i] == D::NONE) {
                st.dim.deco[i] = drum;
            }
        }
    }
}

/// Footpaths from each region's centre to its openings and doors (overworld only).
pub(crate) fn paths(ctx: &Ctx, st: &mut ST) {
    let bp = &ctx.stacks[st.si];
    if bp.kind != DimKind::Overworld {
        return;
    }
    let w = st.w as i64;
    for r in &bp.regions {
        let Some(start) = st.anchors.iter().find(|(_, loc)| **loc == r.id).map(|(&i, _)| i) else { continue };
        let ri = r.idx as i16;
        let base = style_of(r.biome).ground;
        let castle = st.castle_of(r.idx);
        if let Some(c) = castle {
            // A castle's court is paved from wall to wall, and so is its gateway out to the front
            // of the site. The gatehouse's piers stand on the jambs.
            let (cx0, cy0, cx1, cy1) = c.court();
            let (g0, g1) = c.gate();
            let pave = |st: &mut ST, x: usize, y: usize| {
                let i = c.at(st.w, x, y);
                if st.owner[i] == ri && st.dim.solid[i] == 0 && st.border[i] == 0 && st.dim.ground[i] == base && st.river[i] == 0 {
                    st.dim.ground[i] = T::PAVING;
                }
            };
            for y in cy0..cy1 {
                for x in cx0..cx1 {
                    pave(st, x, y);
                }
            }
            for y in cy1..c.side {
                for x in g0..g1 {
                    pave(st, x, y);
                }
            }
        } else if matches!(r.biome, BiomeId::Town | BiomeId::Castle) {
            // the square (or a small castle yard's paved middle)
            let (sx, sy) = (start as i64 % w, start as i64 / w);
            for y in sy - 2..=sy + 2 {
                for x in sx - 2..=sx + 2 {
                    let i = y * w + x;
                    if get(&st.owner, i) == Some(ri) && !truthy(&st.dim.solid, i) && !truthy(&st.border, i) && get(&st.dim.ground, i) == Some(base) {
                        st.dim.ground[i as usize] = T::PATH;
                    }
                }
            }
        }
        // Paths run straight or at 45 degrees: the distance from the centre is measured with diagonal
        // steps (10 straight, 14 diagonal), and each way is traced back down it keeping its heading as
        // long as it can. A diagonal step is laid as a step of a staircase (one tile across, one along),
        // so the path stays walkable tile to tile; the ground's 45 degree edges draw it as a straight line.
        let open = |st: &ST, j: i64| !truthy(&st.dim.solid, j) && get(&st.owner, j) == Some(ri) && !(j >= 0 && st.barriers.contains_key(&(j as usize)));
        const DIRS: [(i64, i64); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)];
        let step = |st: &ST, i: i64, k: usize| -> i64 {
            let (dx, dy) = DIRS[k];
            let j = i + dy * w + dx;
            if !open(st, j) {
                return -1;
            }
            // a diagonal step only where both tiles beside it are open: it is laid through one of them
            if k < 4 || (open(st, i + dx) && open(st, i + dy * w)) {
                j
            } else {
                -1
            }
        };
        let mut dist: HashMap<i64, usize> = HashMap::new(); // (looked up only)
        dist.insert(start as i64, 0);
        let mut buckets: Vec<Vec<i64>> = vec![vec![start as i64]];
        let mut c = 0;
        while c < buckets.len() {
            let here = std::mem::take(&mut buckets[c]);
            for &i in &here {
                if dist.get(&i) != Some(&c) {
                    continue;
                }
                for k in 0..8 {
                    let j = step(st, i, k);
                    if j < 0 {
                        continue;
                    }
                    let nd = c + if k < 4 { 10 } else { 14 };
                    if dist.get(&j).is_some_and(|&d| nd >= d) {
                        continue;
                    }
                    dist.insert(j, nd);
                    if buckets.len() <= nd {
                        buckets.resize(nd + 1, Vec::new());
                    }
                    buckets[nd].push(j);
                }
            }
            buckets[c] = here;
            c += 1;
        }
        let lay = |st: &mut ST, i: i64| {
            let i = i as usize;
            if st.dim.ground[i] == base {
                st.dim.ground[i] = T::PATH;
            }
            st.reserved[i] = 1;
        };
        for mi in 0..st.mouths[r.idx].len() {
            let m = st.mouths[r.idx][mi] as i64;
            if !dist.contains_key(&m) {
                continue;
            }
            let mut i = m;
            let mut head: i64 = -1;
            lay(st, i);
            while i != start as i64 {
                // downhill along a shortest way; of the equal ones, the same heading, then onto a path already laid
                let (mut best, mut bk, mut b_score) = (-1i64, -1i64, f64::INFINITY);
                for k in 0..8 {
                    let j = step(st, i, k);
                    if j < 0 {
                        continue;
                    }
                    let Some(&dj) = dist.get(&j) else { continue };
                    if Some(&(dj + if k < 4 { 10 } else { 14 })) != dist.get(&i) {
                        continue;
                    }
                    let score = (if k as i64 == head { 0.0 } else { 2.0 }) + if st.dim.ground[j as usize] == T::PATH { 0.0 } else { 1.0 };
                    if score < b_score {
                        b_score = score;
                        best = j;
                        bk = k as i64;
                    }
                }
                if best < 0 {
                    break;
                }
                if bk >= 4 {
                    // the staircase step: through the tile across the heading's first axis (the same side every time)
                    let (dx, _) = DIRS[bk as usize];
                    lay(st, i + dx);
                }
                head = bk;
                i = best;
                lay(st, i);
            }
        }
    }
}

/// Scattered scenery keeps eight open neighbours. Biomes with a canopy instead grow connected
/// stands around protected clearings, with a connectivity check for each tree.
pub(crate) fn scenery(ctx: &Ctx, st: &mut ST) {
    let w = st.w;
    for r in &ctx.stacks[st.si].regions {
        let style = style_of(r.biome);
        if let Some(canopy) = &style.canopy {
            crate::stack_canopy::fill(st, r.idx, style.ground, canopy);
        }
        // (a castle's way in, through its gate to the court before the keep's door, is kept clear)
        let way_in = st.castle_of(r.idx).map(|c| {
            let (g0, g1) = c.gate();
            (c.x0 + g0..c.x0 + g1, c.y0 + c.court().3 - 2..c.y0 + c.side)
        });
        for k in 0..st.interior[r.idx].len() {
            let i = st.interior[r.idx][k];
            if st.reserved[i] != 0 || st.dim.solid[i] != 0 {
                continue;
            }
            let roll = st.rng.next();
            if way_in.as_ref().is_some_and(|(xs, ys)| xs.contains(&(i % w)) && ys.contains(&(i / w))) {
                continue;
            }
            let density = if style.canopy.is_some() { 0.0 } else { style.density * st.scenery };
            if roll < density {
                let mut open = true;
                for j in [i - 1, i + 1, i - w, i + w, i - w - 1, i - w + 1, i + w - 1, i + w + 1] {
                    if st.dim.solid[j] != 0 || st.barriers.contains_key(&j) {
                        open = false;
                    }
                }
                if !open || content::is_stairs(st.dim.ground[i]) {
                    continue;
                }
                st.dim.solid[i] = 1;
                if !(ctx.landscape.is_some() && st.dim.kind == pcore::types::DimKind::Overworld)
                    && style.pond.is_some_and(|p| !(tile(p).molten && st.lava <= 0.0))
                    && st.rng.chance(0.6)
                {
                    st.dim.ground[i] = style.pond.unwrap();
                } else if !style.solid.is_empty() {
                    st.dim.deco[i] = *st.rng.pick(style.solid);
                }
            } else if roll < density + 0.07 * st.scenery.min(1.5) && !style.soft.is_empty() && st.dim.ground[i] == style.ground {
                st.dim.deco[i] = *st.rng.pick(style.soft);
            }
        }
    }
}

/// Lava pools in the underworld, grown tile by tile like the outcrops at sea. A pool never has a
/// hole and always keeps a full ring of open floor around it, so whoever could walk through that
/// spot can walk round it: lava changes the way, never whether there is one. Each biome's share is
/// of its region's floor; a cave split into small regions pools their shares rather than rounding
/// each one away below the smallest pool.
pub(crate) fn stamp_lava(ctx: &Ctx, st: &mut ST) {
    let bp = &ctx.stacks[st.si];
    if bp.kind != DimKind::Underworld || st.lava <= 0.0 {
        return;
    }
    let w = st.w as i64;
    let mut mine = vec![0u8; st.dim.ground.len()];
    let ring: [i64; 8] = [-w - 1, -w, -w + 1, 1, w + 1, w, w - 1, -1]; // the eight neighbours, in a circle
    // what a region's share was too small to pool on its own: the next region with lava takes it
    let mut carry = 0.0;
    for r in &bp.regions {
        let tiles = st.interior[r.idx].clone();
        let share = biome(r.biome).and_then(|b| b.lava_share).unwrap_or(0.0);
        if share <= 0.0 {
            continue;
        }
        let mut budget = carry + tiles.len() as f64 * share * st.lava;
        let ri = r.idx as i16;
        let open = |st: &ST, i: i64| get(&st.owner, i) == Some(ri) && !truthy(&st.border, i) && !truthy(&st.dim.solid, i) && !(i >= 0 && st.barriers.contains_key(&(i as usize)));
        let mut tries = 0;
        while budget >= 2.5 && tries < 60 {
            tries += 1;
            let c = tiles.get(st.rng.int(tiles.len())).map(|&c| c as i64);
            let fits = |st: &ST, mine: &[u8], i: i64| open(st, i) && !truthy(&st.reserved, i) && ring.iter().all(|&d| truthy(mine, i + d) || open(st, i + d));
            let Some(c) = c.filter(|&c| fits(st, &mine, c)) else { continue };
            let mut blob = vec![c];
            mine[c as usize] = 1;
            let size = budget.min(f64::from(st.rng.range(4, 26)));
            let mut grow = 0.0;
            while grow < size * 8.0 && (blob.len() as f64) < size {
                grow += 1.0;
                let from = blob[st.rng.int(blob.len())];
                let t = from + *st.rng.pick(&[-1, 1, -w, w]);
                if truthy(&mine, t) || !fits(st, &mine, t) {
                    continue;
                }
                // no holes: the pool must touch the new tile along one unbroken stretch of its ring
                let mut runs = 0;
                for k in 0..8 {
                    if truthy(&mine, t + ring[k]) && !truthy(&mine, t + ring[(k + 7) % 8]) {
                        runs += 1;
                    }
                }
                if runs != 1 {
                    continue;
                }
                mine[t as usize] = 1;
                blob.push(t);
            }
            if blob.len() < 3 {
                for &i in &blob {
                    mine[i as usize] = 0;
                }
                continue;
            }
            for &i in &blob {
                let iu = i as usize;
                st.dim.ground[iu] = T::LAVA;
                st.dim.solid[iu] = 1;
                st.dim.deco[iu] = D::NONE;
                st.reserved[iu] = 1;
                mine[iu] = 0;
                for d in ring {
                    st.reserved[(i + d) as usize] = 1; // the shore stays clear
                }
            }
            budget -= blob.len() as f64;
        }
        // only a remainder too small for a pool moves on; a region with no room keeps its loss
        carry = if budget < 2.5 { budget.max(0.0) } else { 0.0 };
    }
}

/// Outcrops: what sticks out of the open sea. Every one is grown tile by tile, so no two have the
/// same outline: reefs of bare rock, sandbars, and cays big enough for a palm and
/// maybe a chest. Only a sea somebody can sail gets ground to stand on; the rest get rocks.
/// `count` is per 50 screens of water.
pub(crate) fn stamp_outcrops(ctx: &Ctx, st: &mut ST, count: u32) {
    let bp = &ctx.stacks[st.si];
    let Some(fill) = &bp.fill else { return };
    if bp.kind != DimKind::Overworld || count == 0 {
        return;
    }
    let (w, h) = (st.w as i64, st.h as i64);
    let mut tiles_of: IndexMap<i16, Vec<usize>> = IndexMap::new();
    for (fi, f) in fill.list.iter().enumerate() {
        if f.kind == FILL::OCEAN {
            tiles_of.insert(fi as i16, vec![]);
        }
    }
    for i in 0..st.fill_at.len() {
        if let Some(t) = tiles_of.get_mut(&st.fill_at[i]) {
            t.push(i);
        }
    }
    let sailable: HashSet<usize> = st.docks.iter().map(|d| d.filler).collect();
    let mut mine = vec![0u8; (w * h) as usize]; // tiles of the outcrop being grown
    for (&f, tiles) in tiles_of.iter() {
        let want = ((f64::from(count) * tiles.len() as f64) / (50.0 * 120.0) + 0.5).floor();
        // ground to stand on is flush with this sea's own water
        let water = sea_level(st, f);
        let (mut k, mut tries) = (0.0, 0.0);
        // Keep landings common in clusters. A solitary outcrop or pair may still be a reef.
        let sail = sailable.contains(&(f as usize));
        let mut reefs = 0.0;
        let most_reefs = if want < 3.0 { want } else { (want / 3.0).floor() };
        while k < want && tries < want * 30.0 {
            tries += 1.0;
            let c = tiles[st.rng.int(tiles.len())] as i64;
            let roll = st.rng.next();
            #[derive(PartialEq)]
            enum Kind {
                Reef,
                Bar,
                Cay,
            }
            let kind = if !sail || (roll < 0.45 && reefs < most_reefs) {
                Kind::Reef
            } else if roll < 0.75 {
                Kind::Bar
            } else {
                Kind::Cay
            };
            let size = match kind {
                Kind::Reef => f64::from(st.rng.range(3, 12)),
                Kind::Bar => f64::from(st.rng.range(6, 22)),
                Kind::Cay => f64::from(st.rng.range(12, 40)),
            };
            // open water of this sea for two tiles around every tile, so an outcrop never touches a coast, a pier or another outcrop
            let clear = |st: &ST, mine: &[u8], i: i64| {
                let (x, y) = (i % w, i / w);
                if x < 3 || y < 3 || x >= w - 3 || y >= h - 3 {
                    return false;
                }
                if kind != Kind::Reef && st.terrain.as_ref().is_some_and(|bed| bed[i as usize] != water) {
                    return false;
                }
                for yy in y - 2..=y + 2 {
                    for xx in x - 2..=x + 2 {
                        let j = (yy * w + xx) as usize;
                        if mine[j] == 0 && (st.fill_at[j] != f || st.dim.solid[j] == 0 || st.reserved[j] != 0) {
                            return false;
                        }
                    }
                }
                true
            };
            if !clear(st, &mine, c) {
                continue;
            }
            let mut blob = vec![c];
            mine[c as usize] = 1;
            // long thin bars, rounder cays: a new tile likes to touch more of what is already there
            let round = if kind == Kind::Bar { 1.0 } else { 2.5 };
            let mut grow = 0.0;
            while grow < size * 6.0 && (blob.len() as f64) < size {
                grow += 1.0;
                let from = blob[st.rng.int(blob.len())];
                let t = from + *st.rng.pick(&[-1, 1, -w, w]);
                if truthy(&mine, t) || !clear(st, &mine, t) {
                    continue;
                }
                let touching = [t - 1, t + 1, t - w, t + w].iter().filter(|&&j| truthy(&mine, j)).count();
                if st.rng.next() < libm::pow(touching as f64 / 2.0, round) {
                    mine[t as usize] = 1;
                    blob.push(t);
                }
            }
            let min = match kind {
                Kind::Reef => 2,
                Kind::Bar => 4,
                Kind::Cay => 7,
            };
            if blob.len() < min {
                for &i in &blob {
                    mine[i as usize] = 0;
                }
                continue;
            }
            for &i in &blob {
                for yy in -2..=2 {
                    for xx in -2..=2 {
                        st.reserved[(i + yy * w + xx) as usize] = 1;
                    }
                }
            }
            if kind == Kind::Reef {
                // rocks standing in the water, with gaps between them
                for &i in &blob {
                    if st.rng.chance(0.7) {
                        st.dim.deco[i as usize] = D::ROCK;
                    }
                    mine[i as usize] = 0;
                }
                k += 1.0;
                reefs += 1.0;
                continue;
            }
            for &i in &blob {
                let iu = i as usize;
                st.dim.ground[iu] = T::SAND;
                st.dim.solid[iu] = 0;
                st.dim.elev[iu] = st.terrain.as_ref().map_or(SEA_LEVEL as i8, |bed| bed[iu]);
            }
            // where to stand (and where a chest would be): the tile deepest inside
            let inside = |i: i64| [i - 1, i + 1, i - w, i + w, i - w - 1, i - w + 1, i + w - 1, i + w + 1].iter().filter(|&&j| truthy(&mine, j)).count();
            let heart = blob.iter().copied().reduce(|a, b| if inside(b) > inside(a) { b } else { a }).unwrap();
            // a palm or a rock on tips of the outline only: taking a tip away can never cut the rest in two
            let tips: Vec<i64> = blob.iter().copied().filter(|&i| i != heart && [i - 1, i + 1, i - w, i + w].iter().filter(|&&j| truthy(&mine, j)).count() == 1).collect();
            let shuffled = st.rng.shuffle(&tips);
            for &i in shuffled.iter().take(if kind == Kind::Cay { 2 } else { 1 }) {
                if !st.rng.chance(0.7) {
                    continue;
                }
                st.dim.solid[i as usize] = 1;
                st.dim.deco[i as usize] = if kind == Kind::Cay && st.rng.chance(0.7) { D::PALM } else { D::ROCK };
            }
            for &i in &blob {
                mine[i as usize] = 0;
            }
            let loc = format!("{}.outcrop{}", st.dim.id, st.outcrops.len());
            st.anchors.insert(heart as usize, loc.clone());
            let holds = if kind == Kind::Cay {
                if st.rng.chance(0.6) {
                    Holds::Chest
                } else {
                    Holds::Pots
                }
            } else {
                // (a sandbar is a dead end out at sea: it always has something on it)
                Holds::Pots
            };
            st.outcrops.push(Outcrop { filler: f as usize, tile: heart as usize, loc, holds });
            k += 1.0;
        }
    }
}
