//! Port of `demo/src/gen/stackFeatures.ts`, part 2: cave mouths in rims and cliffs, alcoves cut
//! into a rim, and piers out over the sea.

use content::{is_building, is_void, tile, D, T};
use pcore::types::{DimKind, Dir, GateKind, ObjKind};
use shape::shape::{field_of, level_at, lift_at};

use crate::blueprint::{Ctx, Feature};
use crate::stack_base::{get, map_obj, place, truthy, Dock, ST};
use crate::stack_features::{far_from, sea_level, Pt, SEA_LEVEL};

/// A cave mouth in the rim: open ground with this region's own solid rim straight to the north.
/// Nothing is carved, so nothing can be cut off; the door simply stands in the rock face.
pub(crate) fn rim_mouth(st: &mut ST, r: usize) -> Option<(i64, i64, Dir)> {
    let w = st.w as i64;
    let r16 = r as i16;
    let overworld = st.dim.kind == DimKind::Overworld;
    // only in the north rim: a mouth is seen face-on there, in a wall that faces south
    let (d, side, dir) = (-w, 1i64, Dir::N);
    for gi in 0..st.interior[r].len() {
        let g = st.interior[r][gi] as i64;
        let c = g + d;
        let barrier = |i: i64| i >= 0 && st.barriers.contains_key(&(i as usize));
        if truthy(&st.reserved, g) || truthy(&st.dim.solid, g) || barrier(g) {
            continue;
        }
        if get(&st.owner, c) != Some(r16) || !truthy(&st.border, c) || !truthy(&st.dim.solid, c) || truthy(&st.river, c) || truthy(&st.reserved, c) {
            continue;
        }
        if [g - side, g + side, g - d].iter().any(|&i| barrier(i) || truthy(&st.reserved, i)) {
            continue;
        }
        // (in a straight run of the rim: wall on either side of the mouth, open ground in front of
        // that, `Dimension::in_straight_wall`)
        if [c - side, c + side].iter().any(|&i| !truthy(&st.dim.solid, i)) || [g - side, g + side].iter().any(|&i| truthy(&st.dim.solid, i)) {
            continue;
        }
        for i in [c, c - side, c + side] {
            if get(&st.owner, i) != Some(r16) || !truthy(&st.border, i) || !truthy(&st.dim.solid, i) || truthy(&st.river, i) {
                continue;
            }
            let i = i as usize;
            st.reserved[i] = 1;
            if st.dim.deco[i] != 0 && overworld {
                st.dim.deco[i] = D::ROCK; // a rock face among the trees
            }
        }
        for i in [g, g - side, g + side, g - d] {
            st.reserved[i as usize] = 1;
        }
        return Some((g % w, g / w, dir));
    }
    None
}

/// A cave mouth in a cliff that faces south. Region r's open ground at g has its own rim right behind
/// it (g - w, at its own level), and behind that the face of higher ground: the rim tile becomes the
/// mouth, a notch in the rim with the cave in the cliff at its back. Where no rim stands before a
/// cliff, the mouth is open ground at the foot of a face of higher ground that rises straight behind
/// it (a hill or a step of the land inside the region, or a higher region's cliff). The cliff must be
/// terrain (not a built wall), straight for a tile either side (a corner is cut at 45 degrees) and
/// deep enough for its whole face with ground above. Of those, the one furthest from what is
/// already placed.
/// Whether the solid ground joined to tile `from` is a landform a mouth may open in
/// (`content::MOUTH_LANDFORM` tiles, or ground that runs to the map's edge).
pub(crate) fn landform(dim: &pcore::types::Dimension, from: usize) -> bool {
    let (w, h, cap) = (dim.w as i64, dim.h as i64, content::MOUTH_LANDFORM);
    let mut seen = vec![from];
    let mut k = 0;
    while k < seen.len() && seen.len() < cap {
        let (x, y) = (seen[k] as i64 % w, seen[k] as i64 / w);
        k += 1;
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
            return true;
        }
        for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let j = ((y + dy) * w + x + dx) as usize;
            if dim.solid[j] != 0 && !seen.contains(&j) {
                seen.push(j);
            }
        }
    }
    seen.len() >= cap
}

pub(crate) fn cliff_mouth(st: &mut ST, r: usize, pts: &[Pt]) -> Option<Pt> {
    let (w, h) = (st.w as i64, st.h as i64);
    let mut best: Option<Pt> = None;
    {
        let dim = &st.dim;
        let barrier = |i: i64| st.barriers.contains_key(&(i as usize));
        let open = |i: i64| !truthy(&dim.solid, i) && !barrier(i) && !truthy(&st.reserved, i) && !truthy(&st.river, i);
        let rim = |i: i64, l: i8| get(&st.owner, i) == Some(r as i16) && truthy(&st.border, i) && truthy(&dim.solid, i) && get(&dim.elev, i) == Some(l) && !truthy(&st.river, i) && !truthy(&st.reserved, i) && !is_building(dim.deco[i as usize]);
        let cliff = |i: i64, l: i8| {
            let (e, g) = (dim.elev[i as usize], dim.ground[i as usize]);
            e > l && truthy(&dim.solid, i) && !truthy(&st.river, i) && !barrier(i) && !tile(g).built && tile(g).water.is_none() && !is_void(g) && dim.elev[(i - w) as usize] >= e && dim.elev[(i - 2 * w) as usize] >= e
        };
        let mut best_d = -1.0;
        for &g in &st.interior[r] {
            let g = g as i64;
            let (x, y) = (g % w, g / w);
            if y < 5 || y >= h - 2 || x < 2 || x >= w - 2 {
                continue;
            }
            let (m, l) = (g - w, dim.elev[g as usize]);
            if !open(g) || !open(g + w) || !rim(m, l) || !rim(m - 1, l) || !rim(m + 1, l) {
                continue;
            }
            // (the rim runs straight past the mouth: open ground in front of it either side too,
            // `Dimension::in_straight_wall`)
            if truthy(&dim.solid, g - 1) || truthy(&dim.solid, g + 1) {
                continue;
            }
            // (it is reached across level ground in front of it, never up a native cliff face)
            if st.wall.as_ref().is_some_and(|face| face[g as usize] || face[(g + w) as usize]) {
                continue;
            }
            if !cliff(m - w, l) || !cliff(m - w - 1, l) || !cliff(m - w + 1, l) {
                continue;
            }
            if !landform(dim, m as usize) {
                continue;
            }
            let d = far_from(pts, x, y - 1);
            if d > best_d {
                best_d = d;
                best = Some((x, y - 1));
            }
        }
        // no rim before a cliff: the foot of a face, with the open ground before it to come by
        if best.is_none() {
            for &g in &st.interior[r] {
                let g = g as i64;
                let (x, y) = (g % w, g / w);
                if y < 5 || y >= h - 2 || x < 2 || x >= w - 2 {
                    continue;
                }
                let l = dim.elev[g as usize];
                if !open(g) || !open(g + w) || !open(g - 1) || !open(g + 1) {
                    continue;
                }
                if st.wall.as_ref().is_some_and(|face| face[g as usize] || face[(g + w) as usize]) {
                    continue;
                }
                if !cliff(g - w, l) || !cliff(g - w - 1, l) || !cliff(g - w + 1, l) {
                    continue;
                }
                if !landform(dim, (g - w) as usize) {
                    continue;
                }
                let d = far_from(pts, x, y);
                if d > best_d {
                    best_d = d;
                    best = Some((x, y));
                }
            }
            let b = best?;
            let m = (b.1 * w + b.0) as usize;
            let wu = st.w;
            for i in [m, m - 1, m + 1, m + wu] {
                st.reserved[i] = 1;
            }
            return Some(b);
        }
    }
    let b = best?;
    let m = (b.1 * w + b.0) as usize;
    st.dim.solid[m] = 0;
    st.dim.deco[m] = D::NONE;
    let wu = st.w;
    for i in [m, m - 1, m + 1, m + wu, m - wu, m - wu - 1, m - wu + 1] {
        st.reserved[i] = 1;
    }
    Some(b)
}

/// An alcove in the region's own walls: the chest stands at the tip of a dead end the ground
/// already has, or takes a rim tile whose other three sides stay solid (a notch cut in the
/// region's rock, cliff or hedge), and the gate stands on the open ground in front of it, shutting
/// it. A dead end goes first, then the notch furthest from what is already placed. `false`: none fits.
pub(crate) fn rim_alcove(st: &mut ST, r: usize, f: &Feature, pts: &mut Vec<Pt>) -> bool {
    let Feature::Pocket { edge_id, gate, req, label, loc, obj } = f else { unreachable!() };
    let (w, h) = (st.w as i64, st.h as i64);
    // how many tiles a face runs down a step of dL px
    let pat = field_of(&st.dim).pat;
    let run = |d_l: f64| (pat.deepest(d_l) / 16.0).ceil() as i64;
    let mut best: Option<(i64, i64, i64)> = None;
    let mut best_d = -1.0;
    for gi in 0..st.interior[r].len() {
        let g = st.interior[r][gi] as i64;
        if st.reserved[g as usize] != 0 || st.dim.solid[g as usize] != 0 {
            continue;
        }
        for (dx, dy) in [(0i64, -1i64), (1, 0), (-1, 0), (0, 1)] {
            let d = dy * w + dx;
            let side = if dx != 0 { w } else { 1 };
            let c = g + d;
            let wall = |st: &ST, i: i64| get(&st.dim.solid, i) == Some(1) && !truthy(&st.river, i);
            let open = |st: &ST, i: i64| !truthy(&st.dim.solid, i) && !(i >= 0 && st.barriers.contains_key(&(i as usize)));
            // the chest tile: the open tip of a dead end of this region's ground, or this region's rim;
            // walled on its three other sides either way
            let tip = get(&st.owner, c) == Some(r as i16) && open(st, c) && !truthy(&st.reserved, c) && st.dim.elev[c as usize] == st.dim.elev[g as usize];
            if !tip && (get(&st.owner, c) != Some(r as i16) || !truthy(&st.border, c) || !wall(st, c) || truthy(&st.reserved, c)) {
                continue;
            }
            if !wall(st, c + d) || !wall(st, c + side) || !wall(st, c - side) {
                continue;
            }
            let (cu, gu) = (c as usize, g as usize);
            let dist = far_from(pts, c % w, c / w) + if tip { 1e6 } else { 0.0 };
            // the gate is a door in the alcove's mouth, which stands in a straight run of the wall
            // (`Dimension::in_straight_wall`), the alcove cut as it would be
            let dir = [Dir::N, Dir::E, Dir::W, Dir::S][[(0, -1), (1, 0), (-1, 0), (0, 1)].iter().position(|&v| v == (dx, dy)).unwrap()];
            let straight = |st: &mut ST| !content::is_door(*gate) || {
                let was = std::mem::replace(&mut st.dim.solid[cu], 0);
                let ok = st.dim.in_straight_wall(gu % st.w, gu / st.w, dir);
                st.dim.solid[cu] = was;
                ok
            };
            // (water at a gate lies on the level of the ground it is reached from: its bank)
            let banked = *gate != GateKind::Water || get(&st.dim.elev, g - d) == Some(st.dim.elev[gu]);
            if tip {
                // (a dead end the ground already has: nothing is cut, so only its mouth is asked)
                if level_at(&st.dim, cu) && open(st, g - d) && banked && [side, -side].iter().all(|&s| wall(st, g + s)) && straight(st) && dist > best_d {
                    best_d = dist;
                    best = Some((g, dx, dy));
                }
                continue;
            }
            // the chest stands on level ground: try the alcove's floor, and leave it if a face would run under the chest
            if st.terrain.as_ref().is_some_and(|bed| bed[cu] != st.dim.elev[gu]) {continue;}
            if st.terrain.as_ref().is_some_and(|field| field[cu] != field[gu]) { continue; }
            let was = (st.dim.solid[cu], st.dim.ground[cu], st.dim.elev[cu]);
            st.dim.solid[cu] = 0;
            st.dim.ground[cu] = st.dim.ground[gu];
            st.dim.elev[cu] = st.dim.elev[gu];
            let level = level_at(&st.dim, cu);
            (st.dim.solid[cu], st.dim.ground[cu], st.dim.elev[cu]) = was;
            if !level {
                continue;
            }
            // the wall around it keeps a top: the face from the alcove's floor into the wall, a tile of top,
            // and the face of any lower ground beyond, each as deep as its step, fit between the two
            let top = lift_at(&st.dim, cu);
            let ra = run(top - lift_at(&st.dim, gu));
            let far = ra + 1 + i64::from(pat.reach(top));
            let (cx, cy) = (c % w, c / w);
            let crowded = (-far..=far).any(|oy| {
                (-far..=far).any(|ox| {
                    let (qx, qy) = (cx + ox, cy + oy);
                    if ox * dx + oy * dy < 0 || qx < 0 || qy < 0 || qx >= w || qy >= h {
                        return false;
                    }
                    let q = (qy * w + qx) as usize;
                    let lq = lift_at(&st.dim, q);
                    lq < top && !is_void(st.dim.ground[q]) && ox.abs().max(oy.abs()) < ra + 2 + run(top - lq)
                })
            });
            if crowded {
                continue;
            }
            // Each open side still reaches the approach around the gate. A solid
            // side needs no bypass, so a natural terrace corner also fits.
            if !open(st, g - d) || !banked || [side, -side].iter().any(|&s| {
                st.barriers.contains_key(&((g + s) as usize)) || (open(st, g + s) && !open(st, g - d + s))
            }) || !straight(st) {
                continue;
            }
            if dist > best_d {
                best_d = dist;
                best = Some((g, dx, dy));
            }
        }
    }
    let Some((g, dx, dy)) = best else { return false };
    let d = dy * w + dx;
    let c = g + d;
    let (cu, gu) = (c as usize, g as usize);
    pts.push((c % w, c / w));
    if st.dim.solid[cu] != 0 {
        st.dim.solid[cu] = 0;
        st.dim.deco[cu] = 0;
        st.dim.ground[cu] = st.dim.ground[gu];
        st.dim.elev[cu] = st.dim.elev[gu];
    }
    st.reserved[cu] = 1;
    st.reserved[gu] = 1;
    st.barriers.insert(gu, edge_id.clone());
    st.anchors.insert(cu, loc.clone());
    if *gate == GateKind::Water {
        st.dim.ground[gu] = T::WATER;
    }
    let dir = if dy < 0 {
        Dir::N
    } else if dy > 0 {
        Dir::S
    } else if dx > 0 {
        Dir::E
    } else {
        Dir::W
    };
    let mut o = map_obj(format!("g.{edge_id}"), ObjKind::Gate, (g % w) as usize, (g / w) as usize, label.clone());
    o.gate = Some(*gate);
    o.req = Some(req.clone());
    o.edge_id = Some(edge_id.clone());
    o.dir = Some(dir);
    st.dim.objects.push(o);
    st.dim.objects.push(place(obj, (c % w) as usize, (c / w) as usize));
    st.mouths[r].push((g - d) as usize);
    true
}

/// A pier: a plank walk from open ground through the coastal rim and two tiles out over the sea.
pub(crate) fn build_dock(ctx: &Ctx, st: &mut ST, r: usize, filler: usize, ferry: bool, edge_id: Option<String>) -> bool {
    let (w, h) = (st.w as i64, st.h as i64);
    let region_elev = ctx.stacks[st.si].regions[r].elev;
    if st.terrain.is_none() && region_elev > SEA_LEVEL + 1.0 {
        return false; // a jetty stands on the water's level or one above it, never on a cliff
    }
    let filler16 = filler as i16;
    let dirs = [(0i64, -1i64, Dir::N), (1, 0, Dir::E), (0, 1, Dir::S), (-1, 0, Dir::W)];
    for gi in 0..st.interior[r].len() {
        let g = st.interior[r][gi];
        if st.reserved[g] != 0 || st.dim.solid[g] != 0 {
            continue;
        }
        let (gx, gy) = ((g % st.w) as i64, (g / st.w) as i64);
        let max_rim = 4 + if st.terrain.is_some() {2 * st.dim.elev[g].max(0) as usize} else {0};
        for (dx, dy, dir) in dirs {
            let mut rim: Vec<usize> = Vec::new();
            let mut pier: Vec<usize> = Vec::new();
            let (mut x, mut y) = (gx + dx, gy + dy);
            let mut ok = true;
            while ok && rim.len() <= max_rim {
                if x < 1 || y < 1 || x >= w - 1 || y >= h - 1 {
                    ok = false;
                    break;
                }
                let i = (y * w + x) as usize;
                if st.fill_at[i] == filler16 {
                    break; // reached the sea
                }
                let headland = st.terrain.is_some() && st.owner[i] < 0 && st.dim.ground[i] == T::STONE;
                if (!headland && (st.owner[i] != r as i16 || st.border[i] == 0)) || st.river[i] != 0 || st.dim.solid[i] == 0 || st.reserved[i] != 0 {
                    ok = false;
                    break;
                }
                rim.push(i);
                x += dx;
                y += dy;
            }
            if !ok || rim.is_empty() || rim.len() > max_rim {
                continue;
            }
            // three tiles of this sea straight ahead: two for the pier, one of open water beyond it
            let mut k = 0;
            while k < 3 && ok {
                let (px, py) = (x + dx * k, y + dy * k);
                if px < 1 || py < 1 || px >= w - 1 || py >= h - 1 {
                    ok = false;
                } else {
                    let i = (py * w + px) as usize;
                    if st.fill_at[i] != filler16 || st.dim.solid[i] == 0 || st.dim.ground[i] != T::DEEP || st.reserved[i] != 0 {
                        ok = false;
                    } else if k < 2 {
                        pier.push(i);
                    }
                }
                k += 1;
            }
            if !ok {
                continue;
            }
            // On a headland the approach can run along the back of a cliff.
            // Keep the full face beside the pier, including its second south row.
            if let Some(t) = &ctx.landscape {
                let supported = rim.iter().all(|&tile| {
                    let step = (dy + dx * w) as isize;
                    [-step, step].into_iter().all(|side| {
                        let shift = |n: isize| tile.checked_add_signed(side * n).filter(|&j| j < t.elev.len() && (j % st.w).abs_diff(tile % st.w) <= 2);
                        (1..=2).all(|n| shift(n).is_some_and(|j| t.elev[j] >= t.elev[tile]))
                    })
                });
                if !supported { continue; }
            }
            st.reserved[((y + 2 * dy) * w + x + 2 * dx) as usize] = 1;
            // The deck lies on the water, so a boat comes alongside. A rim tile is planks only where
            // it is flush with both the deck and the ground the walk starts from; anywhere else it
            // is stairs (a sea can lie a storey above the shore's own ground).
            let (water, ground) = (sea_level(st, filler16), st.dim.elev[g]);
            for &i in rim.iter().chain(pier.iter()) {
                st.dim.solid[i] = 0;
                st.dim.deco[i] = 0;
                let coast_steps = rim.contains(&i) && st.terrain.as_ref().is_some_and(|bed| bed[i] > water || bed[i] != ground);
                st.dim.ground[i] = if coast_steps { T::STAIRS } else { T::PLANK };
                st.dim.elev[i] = if rim.contains(&i) { st.terrain.as_ref().map_or(region_elev as i8, |bed| bed[i]) } else { water };
                st.reserved[i] = 1;
            }
            for yy in gy - 1..=gy + 1 {
                for xx in gx - 1..=gx + 1 {
                    st.reserved[(yy * w + xx) as usize] = 1;
                }
            }
            st.docks.push(Dock { region: r, filler, end: pier[1], first: pier[0], dir, ferry, edge_id });
            st.mouths[r].push(g);
            return true;
        }
    }
    false
}
