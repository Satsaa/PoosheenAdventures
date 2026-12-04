//! Port of `demo/src/gen/settle.ts`, part 2: `settleShape`.

use std::collections::HashSet;

use canon::U8a;
use content::{is_building, is_stairs, is_void, tile, D, T};
use pcore::types::{DimKind, Dimension};
use shape::shape::{bare_edge, corner_at, corner_direction, wall_cut_at, crowded, cuts_of, diag_depth, field_of, is_wall_g, level_at, lift_at, short_face, step_mask, thin_at, thin_pairs, wall_style, Corners};

use crate::settle::{raise, sea_level, spare, Terrain};

/// `wallStyle(dim.kind, ground).corners === 'cut'`
fn cuts(dim: &Dimension, g: u8) -> bool {
    wall_style(dim.kind, g).corners == Corners::Cut
}

fn cut_at(dim: &Dimension, i: usize) -> bool {
    dim.cut.as_ref().is_some_and(|c| c[i] != 0)
}

fn set_cut(dim: &mut Dimension, i: usize, v: u8) {
    dim.cut.as_mut().unwrap()[i] = v;
}

/// The shape of raised ground, before anything is checked:
///  - raised ground is never one tile wide: where it is, the lower ground on one side of it is
///    raised to match, if that changes nothing about where one can walk;
///  - caves get inner corners at 45 degrees (a floor corner becomes cave wall, cut diagonally);
///  - every outward corner of raised ground is cut at 45 degrees, so a raised place ends up
///    eight-sided and a staircase of tiles becomes one diagonal wall. Built walls indoors
///    follow diagonal runs in the floor plan and keep isolated corners square.
///
/// `keep` names tiles that must stay as they are (gates, anchors of the logic, anything with an object).
pub fn settle_shape(dim: &mut Dimension, keep_tile: &dyn Fn(usize) -> bool, gate: &dyn Fn(usize) -> bool, since: Option<&Terrain>) {
    let (w, h) = (dim.w, dim.h);
    let n = w * h;
    let mut held: HashSet<usize> = dim.objects.iter().map(|o| (o.y * dim.w as f64 + o.x) as usize).collect(); // (only asked)
    // A portal's threshold is walkable, but the masonry immediately behind it
    // supports the door frame. Preserve that backing and the interior landing.
    let mut beside_doors: HashSet<usize> = HashSet::new(); // (only asked)
    for o in &dim.objects {
        let Some(dir) = crate::tile_util::door_dir(dim, o) else { continue };
        let at = o.y as usize * w + o.x as usize;
        use pcore::types::Dir;
        let outward = match dir { Dir::W => -1, Dir::E => 1, Dir::N => -(w as isize), Dir::S => w as isize };
        if dim.wall_door(o).is_some() {
            held.extend([at.checked_add_signed(outward), at.checked_add_signed(-outward)].into_iter().flatten());
        }
        // (a door stands in a straight run of its wall, `Dimension::in_straight_wall`: the floor
        // on either side of the wall beside it is never filled as an inner corner, and where the
        // wall table cuts that wall's corners, the wall beside it is kept as it is too)
        let across = if matches!(dir, Dir::W | Dir::E) { w as isize } else { 1 };
        for side in [-across, across] {
            if at.checked_add_signed(side).is_some_and(|j| j < n && cuts(dim, dim.ground[j])) {
                held.extend([0, outward, -outward].into_iter().filter_map(|k| at.checked_add_signed(side + k)).filter(|&j| j < n));
            }
            beside_doors.extend([side - outward, side + outward].into_iter().filter_map(|k| at.checked_add_signed(k)).filter(|&j| j < n));
        }
    }
    let keep = |dim: &Dimension, i: usize| held.contains(&i) || keep_tile(i) || is_building(dim.deco[i]) || is_stairs(dim.ground[i]);
    let liquid = |dim: &Dimension, j: usize| tile(dim.ground[j]).liquid;
    // open sea (not a river or a lake, which the logic knows tile by tile) may give a tile to a wall
    let fixed_water = |dim: &Dimension, j: usize| liquid(dim, j) && !(dim.kind == DimKind::Overworld && dim.region[j] < 0 && dim.zone[j] < 0);
    let spare = |dim: &Dimension, c: usize| spare(dim, c, gate);
    sea_level(dim, false);
    // `since`: the terrain as the walls were last settled. Only what lies near a change since then
    // (water levels just set included) is looked at again; the rest still holds.
    let only: Option<Vec<u8>> = since.map(|since| {
        const R: usize = 7;
        let mut only = vec![0u8; n];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if since.elev[i] == dim.elev[i] && since.solid[i] == dim.solid[i] && since.ground[i] == dim.ground[i] {
                    continue;
                }
                for yy in y.saturating_sub(R)..=(h - 1).min(y + R) {
                    only[yy * w + x.saturating_sub(R)..yy * w + (w - 1).min(x + R) + 1].fill(1);
                }
            }
        }
        only
    });
    let mut lowered: HashSet<usize> = HashSet::new(); // what came down is not raised again, so this always settles
    // tiles within a wall's reach of a step in height, along their row or column: the only ones a wall rule can concern
    let near_steps = |dim: &Dimension, r: i32| -> Vec<u8> {
        // (`only`: the part of the map that changed since the walls were last settled; the rest still holds)
        let mut out = step_mask(dim, r);
        if let Some(only) = &only {
            for i in 0..n {
                if only[i] == 0 {
                    out[i] = 0;
                }
            }
        }
        out
    };
    let widen = |dim: &mut Dimension, lowered: &mut HashSet<usize>| {
        let cand = near_steps(dim, 5); // (once per call: what a pass changes lies well inside the margin around the steps there were)
        for _pass in 0..8 {
            let mut changed = false;
            for i in 0..n {
                if cand[i] == 0 {
                    continue;
                }
                for (pa, pb, missing) in thin_pairs(dim, i, 0.0) {
                    let pair = [pa, pb];
                    // one tile short: it grows by one; shorter than that it is no place at all and comes down
                    let c = if missing > 1.0 && !keep(dim, i) { None } else { pair.into_iter().find(|&j| !keep(dim, j) && !lowered.contains(&j) && !liquid(dim, j) && (dim.solid[j] != 0 || spare(dim, j))) };
                    if let Some(c) = c {
                        // widen it, unless the new tile would itself stand alone
                        let was = (dim.ground[c], dim.elev[c], dim.solid[c], dim.deco[c], dim.zone[c], dim.lip.as_ref().map_or(0, |l| l[c]));
                        raise(dim, c, i);
                        if keep(dim, i) || !thin_at(dim, i, 0.0) {
                            changed = true;
                            continue;
                        }
                        dim.ground[c] = was.0;
                        dim.elev[c] = was.1;
                        dim.solid[c] = was.2;
                        dim.deco[c] = was.3;
                        dim.zone[c] = was.4;
                        if let Some(lip) = dim.lip.as_mut() {
                            lip[c] = was.5;
                        }
                    }
                    // no room to widen it: it comes down to the ground beside it and stays closed (a boulder
                    // stands on it), so nothing about where one can walk changes
                    if !thin_at(dim, i, 0.0) || keep(dim, i) {
                        continue;
                    }
                    lowered.insert(i);
                    let mut dry: Vec<usize> = pair.into_iter().filter(|&j| !liquid(dim, j)).collect();
                    dry.sort_by(|&a, &b| lift_at(dim, b).total_cmp(&lift_at(dim, a)));
                    let Some(&d) = dry.first() else {
                        // a sliver with water or lava on both sides: it comes down to the water's level, a bank on each side
                        let q = if lift_at(dim, pair[0]) >= lift_at(dim, pair[1]) { pair[0] } else { pair[1] };
                        dim.elev[i] = dim.elev[q];
                        if is_wall_g(dim.ground[i]) {
                            dim.ground[i] = if dim.kind == DimKind::Overworld { T::STONE } else { T::CAVE };
                        }
                        if let Some(lip) = dim.lip.as_mut() {
                            lip[i] = 0;
                        }
                        changed = true;
                        continue;
                    };
                    if is_wall_g(dim.ground[d]) || dim.solid[d] != 0 {
                        // the ground beside it is closed too (a lower wall, a lower ledge): it joins that, as it is
                        if !is_wall_g(dim.ground[d]) {
                            dim.ground[i] = dim.ground[d];
                        }
                        dim.elev[i] = dim.elev[d];
                        if let Some(lip) = dim.lip.as_mut() {
                            lip[i] = lip[d];
                        }
                        changed = true;
                        continue;
                    }
                    dim.ground[i] = dim.ground[d];
                    dim.elev[i] = dim.elev[d];
                    if let Some(lip) = dim.lip.as_mut() {
                        lip[i] = 0;
                    }
                    if dim.kind != DimKind::Sky {
                        dim.deco[i] = D::ROCK;
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    };
    // every face gets the depth of closed ground it needs behind its edge (two tiles for a face
    // that looks south and for every face indoors, one otherwise): the walkable tile behind it is
    // closed, or failing that the wall moves a tile outward
    const DIRS4: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];
    let deepen = |dim: &mut Dimension, lowered: &HashSet<usize>| -> bool {
        let mut any = false;
        let cand = near_steps(dim, 1); // (a face that is cut short, or an edge without a wall, has lower ground right beside it)
        // (a walkable tile in a face's way: lower ground lies within a face's reach of it, along the diagonals too)
        let far = near_steps(dim, field_of(dim).max_reach().max(1));
        for _pass in 0..3 {
            let mut changed = false;
            for i in 0..n {
                if far[i] != 0 && dim.solid[i] == 0 && !is_void(dim.ground[i]) && !tile(dim.ground[i]).bridge && bare_edge(dim, i) < 0 && crowded(&field_of(dim), i) >= 0 {
                    // this tile closes and takes the face. (Not the lower ground coming up instead: it is
                    // a face's reach away, and raising it there leaves a sliver that only comes down again.)
                    if !keep(dim, i) && spare(dim, i) {
                        dim.solid[i] = 1;
                        dim.zone[i] = -1;
                        dim.deco[i] = D::NONE;
                        changed = true;
                        continue;
                    }
                }
                if cand[i] == 0 || is_void(dim.ground[i]) {
                    continue;
                }
                if dim.solid[i] == 0 {
                    // walkable ground right at a drop: the wall needs closed ground. This tile closes, or the
                    // lower tile in front of it comes up as wall; stairs, ledges and gates keep their step.
                    let f = bare_edge(dim, i);
                    if f < 0 || tile(dim.ground[i]).bridge {
                        continue; // (a bridge or a jetty has no wall)
                    }
                    let f = f as usize;
                    // the way onto a bridge (its gate included: only the ground changes): the deck begins at the
                    // edge, so it carries on over the drop
                    let ii = i as i64;
                    if !is_void(dim.ground[f]) && [ii - 1, ii + 1, ii - w as i64, ii + w as i64].iter().any(|&j| j >= 0 && j < n as i64 && tile(dim.ground[j as usize]).bridge) {
                        dim.ground[i] = T::PLANK;
                        changed = true;
                        continue;
                    }
                    // closed lower ground beside it comes up to its level: nothing about where one can walk changes
                    if dim.solid[f] != 0 && !keep(dim, f) && !liquid(dim, f) && !lowered.contains(&f) && !is_void(dim.ground[f]) {
                        raise(dim, f, i);
                        changed = true;
                        continue;
                    }
                    if keep(dim, i) || keep(dim, f) {
                        continue;
                    }
                    if spare(dim, i) {
                        dim.solid[i] = 1;
                        dim.zone[i] = -1;
                        dim.deco[i] = D::NONE;
                        changed = true;
                    } else if !fixed_water(dim, f) && !lowered.contains(&f) && (dim.solid[f] != 0 || spare(dim, f)) {
                        raise(dim, f, i);
                        changed = true;
                    }
                    continue;
                }
                for (dx, dy) in DIRS4 {
                    let b = short_face(dim, i, dx, dy);
                    if b < 0 {
                        continue;
                    }
                    let b = b as usize;
                    if !keep(dim, b) && spare(dim, b) {
                        raise(dim, b, i);
                        changed = true;
                        continue;
                    }
                    let f = (i as i64 + i64::from(dx) + i64::from(dy) * w as i64) as usize;
                    if !(keep(dim, f) || fixed_water(dim, f) || lowered.contains(&f) || !(dim.solid[f] != 0 || spare(dim, f))) {
                        raise(dim, f, i);
                        changed = true;
                        continue;
                    }
                }
            }
            if !changed {
                break;
            }
            any = true;
        }
        any
    };
    // a building stands on level ground: closed ground within a wall's reach of it that lies lower
    // comes up to its level (before the walls are settled, so they form further out)
    let around3 = |i: usize| {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        (-3..=3i64).flat_map(move |dy| (-3..=3i64).map(move |dx| (x + dx, y + dy))).filter(|&(xx, yy)| xx >= 0 && yy >= 0 && xx < w as i64 && yy < h as i64).map(|(xx, yy)| (yy * w as i64 + xx) as usize)
    };
    for i in 0..n {
        if !is_building(dim.deco[i]) || level_at(dim, i) {
            continue;
        }
        let l = lift_at(dim, i);
        for j in around3(i) {
            if dim.solid[j] == 0 || liquid(dim, j) || keep(dim, j) || is_void(dim.ground[j]) || lift_at(dim, j) >= l {
                continue;
            }
            dim.elev[j] = dim.elev[i];
            if is_wall_g(dim.ground[j]) != is_wall_g(dim.ground[i]) {
                dim.ground[j] = dim.ground[i];
            }
        }
    }
    for _round in 0..10 {
        widen(dim, &mut lowered);
        if !deepen(dim, &lowered) {
            break;
        }
    }
    // where a building still has a wall face running under it (a river was cut close behind it),
    // the ground between takes the thin-bevel pattern: its far faces are a lip, not a wall
    for i in 0..n {
        if !is_building(dim.deco[i]) || level_at(dim, i) {
            continue;
        }
        if dim.lip.is_none() {
            dim.lip = Some(U8a::new(n));
        }
        let l = lift_at(dim, i);
        for j in around3(i) {
            if dim.solid[j] != 0 && lift_at(dim, j) == l {
                dim.lip.as_mut().unwrap()[j] = 1;
            }
        }
    }
    // (the sides of a gap one tile wide stay square: a gateway or a doorway through a wall has upright
    // jambs; settling again keeps the cuts there are by the same rule)
    // (a building is placed whole and stands on level ground: no diagonal wall comes within its reach)
    let near_house = |dim: &Dimension, i: usize| around3(i).any(|j| is_building(dim.deco[j]));
    // (a cut corner's diagonal face needs room behind it, measured along the diagonal: its own depth,
    // the depth of the face at the far side, and a tile of top between. Rows and columns are measured
    // by thinAt; a band that runs at 45 degrees can be wide enough across them and still too thin here.)
    let was = dim.cut.take();
    dim.cut = Some(U8a::new(n));
    if let Some(was) = was {
        for i in 0..n {
            if was[i] != 0 {
                set_cut(dim, i, 0);
                if wall_cut_at(dim, i) && !keep(dim, i) && !jamb(dim, i) && !(dim.solid[i] != 0 && (thin_at(dim, i, 1.0) || !diag_room(dim, i))) {
                    set_cut(dim, i, 1);
                }
            }
        }
    }
    if dim.kind == DimKind::Interior || dim.kind == DimKind::Underworld {
        fill_corners(dim, &|dim: &Dimension, i: usize| keep(dim, i) || beside_doors.contains(&i), &spare);
    }
    let edge1 = step_mask(dim, 1); // (a corner has lower ground right beside it)
    for i in 0..n {
        // (which walls are cut is the wall table's business: core/shape.ts)
        // closed ground and walkable shores alike: any tile can be cut (what may be is cornerAt's business)
        if edge1[i] == 0 || !wall_cut_at(dim, i) || keep(dim, i) || jamb(dim, i) || thin_at(dim, i, 1.0) || near_house(dim, i) || !diag_room(dim, i) {
            continue;
        }
        set_cut(dim, i, 1);
    }
    // A diagonal wall is as deep as the straight walls it joins, so the edge of the top above it is
    // diagonal too: every tile the wall crosses is closed. Where a walkable tile is in the way and
    // cannot be closed, the corner is left square: a wall is never diagonal below and square above.
    let mut square: HashSet<usize> = HashSet::new();
    for _round in 0..4 {
        let mut changed = false;
        for i in 0..n {
            if !cut_at(dim, i) {
                continue;
            }
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let l = lift_at(dim, i);
            let mut ok = true;
            let mut close: Vec<usize> = Vec::new();
            for (sx, sy, lc, _) in cuts_of(&field_of(dim), x, y) {
                let rd = diag_depth(dim, f64::from(sy), l - lc);
                let reach = (rd / 16.0).ceil() as i32;
                let mut a = 0;
                while a <= reach && ok {
                    for b in 0..=reach - a {
                        if (a == 0 && b == 0) || (16 * (a + b) - 16) as f64 >= rd - 0.01 {
                            continue;
                        }
                        let (xx, yy) = (i64::from(x - sx * a), i64::from(y - sy * b));
                        if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                            continue;
                        }
                        let t = (yy * w as i64 + xx) as usize;
                        if dim.solid[t] != 0 || is_void(dim.ground[t]) || lift_at(dim, t) < l {
                            continue;
                        }
                        if keep(dim, t) || !spare(dim, t) {
                            ok = false;
                            break;
                        }
                        close.push(t);
                    }
                    a += 1;
                }
            }
            if !ok {
                set_cut(dim, i, 0);
                square.insert(i);
                changed = true;
                continue;
            }
            // (one at a time, asking again each time: two tiles that can each be spared may not both be)
            for t in close {
                if dim.solid[t] != 0 {
                    continue;
                }
                if !spare(dim, t) {
                    set_cut(dim, i, 0);
                    square.insert(i);
                    break;
                }
                dim.solid[t] = 1;
                dim.zone[t] = -1;
                dim.deco[t] = D::NONE;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        let edge2 = step_mask(dim, 1);
        // closing tiles can make new corners
        for i in 0..n {
            if cut_at(dim, i) || edge2[i] == 0 || !wall_cut_at(dim, i) || square.contains(&i) || keep(dim, i) || jamb(dim, i) || thin_at(dim, i, 1.0) || near_house(dim, i) || !diag_room(dim, i) {
                continue;
            }
            set_cut(dim, i, 1);
        }
    }
    for i in 0..n {
        if cut_at(dim, i) && (!wall_cut_at(dim, i) || (dim.solid[i] != 0 && (jamb(dim, i) || !diag_room(dim, i)))) {
            set_cut(dim, i, 0);
        }
    }

}

/// Inner corners of rooms and caves: a floor tile in the corner of a room (wall on two sides that
/// meet, floor on the other two) becomes wall, cut diagonally.
fn fill_corners(dim: &mut Dimension, keep: &dyn Fn(&Dimension, usize) -> bool, spare: &dyn Fn(&Dimension, usize) -> bool) {
    let (w, h) = (dim.w, dim.h);
    let mut fills: Vec<(usize, usize)> = Vec::new();
    // a floor tile in the corner of a room: wall on two sides that meet, floor on the other two
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if dim.solid[i] != 0 || dim.deco[i] != 0 || dim.zone[i] < 0 || keep(dim, i) {
                continue;
            }
            for (sx, sy) in [(1i64, -1i64), (1, 1), (-1, 1), (-1, -1)] {
                let at = |dx: i64, dy: i64| (i as i64 + dx + dy * w as i64) as usize;
                let (a, b, c, oa, ob, oc) = (at(sx, 0), at(0, sy), at(sx, sy), at(-sx, 0), at(0, -sy), at(-sx, -sy));
                if !is_wall_g(dim.ground[a]) || dim.ground[a] != dim.ground[b] || dim.ground[a] != dim.ground[c] || !cuts(dim, dim.ground[a]) {
                    continue;
                }
                // These two wall tiles may already trace a diagonal. Filling its lower
                // half would move the entire wall one tile further into the room on each settle.
                let toward_floor = Some((-sx as i32, -sy as i32));
                if [a, b].iter().any(|&j| corner_direction(dim, j) == toward_floor) {
                    continue;
                }
                if dim.solid[oa] != 0 || dim.solid[ob] != 0 || dim.solid[oc] != 0 || dim.elev[oa] != dim.elev[i] || dim.elev[ob] != dim.elev[i] || dim.elev[oc] != dim.elev[i] {
                    continue;
                }
                fills.push((i, a));
                break;
            }
        }
    }
    // found on the map as it was, so one filled corner cannot make the tile beside it a corner too
    let mut filled: HashSet<usize> = HashSet::new();
    for (i, a) in fills {
        if [i - 1, i + 1, i - w, i + w].iter().any(|j| filled.contains(j)) || !spare(dim, i) {
            continue;
        }
        let was = Floor::of(dim, i);
        raise(dim, i, a);
        if corner_at(dim, i) && !thin_at(dim, i, 0.0) {
            set_cut(dim, i, 1);
            filled.insert(i);
        } else {
            was.restore(dim, i);
        }
    }
}

/// What `raise` changes on a floor tile, to put it back when the fill is not kept.
struct Floor {
    ground: u8,
    elev: i8,
    solid: u8,
    deco: u8,
    zone: i32,
    lip: Option<u8>,
}

impl Floor {
    fn of(dim: &Dimension, i: usize) -> Self {
        Floor { ground: dim.ground[i], elev: dim.elev[i], solid: dim.solid[i], deco: dim.deco[i], zone: dim.zone[i], lip: dim.lip.as_ref().map(|l| l[i]) }
    }
    fn restore(self, dim: &mut Dimension, i: usize) {
        dim.ground[i] = self.ground;
        dim.elev[i] = self.elev;
        dim.solid[i] = self.solid;
        dim.deco[i] = self.deco;
        dim.zone[i] = self.zone;
        if let (Some(lip), Some(v)) = (dim.lip.as_mut(), self.lip) {
            lip[i] = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::new_dim;
    use pcore::types::DimKind;

    #[test]
    fn settling_a_long_diagonal_preserves_the_floor_plan_and_faces_along_the_run() {
        use shape::shape::{field_of, lows_of, over_info};

        const SIDE: usize = 23;
        for (kind, wall, floor) in [(DimKind::Interior, T::WALL, T::FLOOR), (DimKind::Underworld, T::CAVEWALL, T::CAVE), (DimKind::Overworld, T::STONE, T::GRASS)] {
            for (sx, sy, dir) in [(1, -1, 5), (1, 1, 6), (-1, 1, 7), (-1, -1, 8)] {
                let mut dim = new_dim("diagonal", "Diagonal", kind, SIDE, SIDE, SIDE, SIDE, None);
                let local = |v, sign| if sign > 0 { v } else { SIDE - 1 - v };
                for y in 0..SIDE {
                    for x in 0..SIDE {
                        let i = y * SIDE + x;
                        let high = local(x, sx) + local(y, sy) < SIDE;
                        dim.ground[i] = if high { wall } else { floor };
                        dim.elev[i] = i8::from(high);
                        dim.solid[i] = u8::from(high);
                        dim.zone[i] = if high { -1 } else { 0 };
                    }
                }
                let original = dim.clone();
                for _ in 0..2 {
                    settle_shape(&mut dim, &|_| false, &|_| false, None);
                    let f = field_of(&dim);
                    for u in 4..SIDE - 4 {
                        let x = local(u, sx);
                        let y = local(SIDE - 1 - u, sy);
                        let i = y * SIDE + x;
                        assert!(cut_at(&dim, i), "{kind:?} ({sx},{sy}) at ({x},{y})");
                        let adjacent = i.checked_add_signed(sx as isize).unwrap();
                        assert_eq!(dim.solid[adjacent], original.solid[adjacent], "a settled wall moved onto its floor");
                        let lows = lows_of(&f, x as i32, y as i32);
                        let sample = over_info(lift_at(&dim, i), &lows, 8.0 - 4.0 * f64::from(sx), 8.0 - 4.0 * f64::from(sy), 1.0, 1.0);
                        assert_eq!(sample.dir, dir, "a cardinal face interrupts the diagonal");
                    }
                }
            }
        }
    }

    #[test]
    fn a_diagonal_keeps_a_crest_between_its_toe_and_a_closed_rear_corner() {
        let w = 17;
        let mut dim = new_dim("terrace", "Terrace", DimKind::Underworld, w, w, w, w, None);
        dim.ground.fill(T::CAVE);
        dim.solid.fill(1);
        for y in 0..w {
            for x in 0..w {
                dim.elev[y * w + x] = if x + y <= 16 { 2 } else { 1 };
            }
        }
        let corner = 8 * w + 8;
        dim.cut = Some(canon::U8a::new(w * w));
        dim.cut.as_mut().unwrap()[corner] = 1;
        assert!(has_dry_crest(&dim, &field_of(&dim), corner));
        for (ground, level) in [(T::WATER, 2), (T::CAVE, 3)] {
            let mut closed = dim.clone();
            for index in [6 * w + 6, 6 * w + 7, 7 * w + 6] {
                closed.ground[index] = ground;
                closed.elev[index] = level;
            }
            assert!(!has_dry_crest(&closed, &field_of(&closed), corner));
            closed.ground[7 * w + 6] = T::CAVE;
            closed.elev[7 * w + 6] = 2;
            assert!(has_dry_crest(&closed, &field_of(&closed), corner));
        }
    }

    #[test]
    fn opposing_cave_faces_leave_a_whole_crest_tile() {
        use shape::shape::{field_of, top_share};

        let side = 19;
        let mut dim = new_dim("ridge", "Ridge", DimKind::Underworld, side, side, side, side, None);
        dim.ground.fill(T::CAVEWALL);
        dim.solid.fill(1);
        for y in 0..side {
            for x in 0..side {
                dim.elev[y * side + x] = if (16..=20).contains(&(x + y)) { 2 } else { 1 };
            }
        }
        settle_shape(&mut dim, &|_| false, &|_| false, None);
        assert_eq!(top_share(&field_of(&dim), 9, 9), 16.0);
    }

    #[test]
    fn a_tall_diagonal_reserves_its_whole_face_and_keeps_stairs_walkable() {
        let w = 31;
        let mut d = new_dim("cliff", "Cliff", DimKind::Overworld, w, w, w, w, None);
        for y in 0..w {
            for x in 0..w {
                let i = y * w + x;
                let high = x + y < w;
                d.ground[i] = T::GRASS;
                d.elev[i] = if high { 2 } else { 0 };
                d.solid[i] = u8::from(high);
                d.zone[i] = if high { -1 } else { 0 };
            }
        }
        let edge = 15 * w + 15;
        let stairs = edge - 5;
        d.ground[stairs] = T::STAIRS;
        d.solid[stairs] = 0;
        settle_shape(&mut d, &|_| false, &|_| false, None);
        assert_eq!((d.ground[stairs], d.elev[stairs], d.solid[stairs]), (T::STAIRS, 2, 0));
        assert!(!cut_at(&d, edge), "the diagonal runs five tiles back across a staircase");
        assert!(cut_at(&d, edge + 8 * w - 8), "the clear stretch of cliff still has a diagonal face");
    }

    #[test]
    fn standalone_masonry_corners_remain_square() {
        let mut d = new_dim("square", "Square", DimKind::Interior, 17, 17, 17, 17, None);
        for y in 0..d.h {
            for x in 0..d.w {
                let i = y * d.w + x;
                let wall = x <= 8 && y <= 8;
                d.ground[i] = if wall { T::WALL } else { T::FLOOR };
                d.elev[i] = i8::from(wall);
                d.solid[i] = u8::from(wall);
                d.zone[i] = if wall { -1 } else { 0 };
            }
        }
        let i = 8 * d.w + 8;
        assert!(corner_at(&d, i));
        settle_shape(&mut d, &|_| false, &|_| false, None);
        assert!(!cut_at(&d, i));
    }

    /// A corner fill that is taken back leaves the floor tile as it was, its lip included.
    #[test]
    fn undone_fill_restores_the_lip() {
        let mut dim = new_dim("t", "t", DimKind::Underworld, 4, 4, 4, 4, None);
        dim.lip = Some(canon::U8a(vec![0; 16]));
        let (i, a) = (5, 6);
        dim.ground[a] = T::CAVEWALL;
        dim.elev[a] = 2;
        dim.solid[a] = 1;
        dim.lip.as_mut().unwrap()[a] = 1;
        dim.ground[i] = T::CAVE;
        dim.zone[i] = 3;
        let before = dim.clone();
        let was = Floor::of(&dim, i);
        raise(&mut dim, i, a);
        assert_eq!(dim.lip.as_ref().unwrap()[i], 1);
        was.restore(&mut dim, i);
        assert!(dim == before, "the floor tile is not as it was");
    }
}

pub(crate) fn jamb(dim: &Dimension, i: usize) -> bool {
    let (w, n) = (dim.w, dim.w * dim.h);
    let l = lift_at(dim, i);
    for d in [1i64, -1, w as i64, -(w as i64)] {
        let t = i as i64 + d;
        let u = t + d;
        if t < 0 || t >= n as i64 || u < 0 || u >= n as i64 {
            continue;
        }
        let (t, u) = (t as usize, u as usize);
        if !is_void(dim.ground[t]) && lift_at(dim, t) < l && !is_void(dim.ground[u]) && lift_at(dim, u) >= l {
            return true;
        }
    }
    false
}

/// The crest of a cut is displaced by the actual width of its two faces. A
/// partial tile there needs a contiguous dry top on at least one adjacent tile.
pub(crate) fn has_dry_crest(dim: &Dimension, f: &shape::shape::Field, i: usize) -> bool {
    use shape::shape::{face_depth, surface, top_share};
    let Some((sx, sy)) = corner_direction(dim, i) else { return true };
    let (x, y, w, h) = ((i % dim.w) as i32, (i / dim.w) as i32, dim.w as i32, dim.h as i32);
    let at = |x, y| (y * w + x) as usize;
    let level = f.lift(i);
    let rise = level - f.lift(at(x + sx, y)).max(f.lift(at(x, y + sy)));
    let cx = x - sx * face_depth(dim, sx, 0, rise) as i32;
    let cy = y - sy * face_depth(dim, 0, sy, rise) as i32;
    let dry = |x, y| (0..w).contains(&x) && (0..h).contains(&y) && (f.kind(at(x, y)) & 3) == 0 && f.lift(at(x, y)) == level;
    if !dry(cx, cy) || dim.solid[at(cx, cy)] == 0 {
        return true;
    }
    let area = top_share(f, cx, cy);
    if area == 0. || area == 16. {
        return true;
    }
    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        let (nx, ny) = (cx + dx, cy + dy);
        if !dry(nx, ny) {
            continue;
        }
        // Match top_share's quarter-tile samples on the two sides of this seam.
        for t in [2., 6., 10., 14.] {
            let px = if dx == 0 { t } else { 8. + 6. * f64::from(dx) };
            let py = if dy == 0 { t } else { 8. + 6. * f64::from(dy) };
            if surface(f, cx, cy, px, py) >= level - 0.3
                && surface(f, nx, ny, px - 12. * f64::from(dx), py - 12. * f64::from(dy)) >= level - 0.3
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn diag_room(dim: &Dimension, i: usize) -> bool {
    let (w, h) = (dim.w, dim.h);
    let (x, y) = ((i % w) as i32, (i / w) as i32);
    let l = lift_at(dim, i);
    let Some((sx, sy)) = corner_direction(dim, i) else { return true };
    let low_x = (y as usize) * w + (x + sx) as usize;
    let low_y = (y + sy) as usize * w + x as usize;
    let front = diag_depth(dim, f64::from(sy), l - lift_at(dim, low_x).max(lift_at(dim, low_y)));
    let search = ((front + diag_depth(dim, f64::from(-sy), l)) / 32.0 + 1.0).ceil() as i32;
    for k in 1..search {
        let (xx, yy) = (x - sx * k, y - sy * k);
        if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
            break;
        }
        let t = yy as usize * w + xx as usize;
        if is_void(dim.ground[t]) {
            break;
        }
        let back = lift_at(dim, t);
        // The opposite cut starts inside its own tile. Reserve a whole
        // tile of crest (32 diagonal pixels) between the two faces.
        if back == l && dim.solid[t] != 0 && corner_direction(dim, t) == Some((-sx, -sy)) && wall_cut_at(dim, t) {
            let far_x = yy as usize * w + (xx - sx) as usize;
            let far_y = (yy - sy) as usize * w + xx as usize;
            let low = lift_at(dim, far_x).max(lift_at(dim, far_y));
            if f64::from(32 * k) < front + diag_depth(dim, f64::from(-sy), l - low) + 32.0 {
                return false;
            }
        }
        if back < l {
            return f64::from(k) >= (front + diag_depth(dim, f64::from(-sy), l - back)) / 32.0 + 1.0;
        }
    }
    true
}
