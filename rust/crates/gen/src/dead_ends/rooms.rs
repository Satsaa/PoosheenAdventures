//! The dead ends of an interior: a stub of floor that leads nowhere is walled up, as part of the
//! wall it runs into.

use content::{tile, TileIs};
use indexmap::IndexMap;
use pcore::types::{Dimension, ObjKind};

use super::{census, DeadEnd};
use crate::cul_de_sacs::tile as obj_tile;

/// The doors of the map that stand in a straight run of their wall (`Dimension::in_straight_wall`).
fn straight(dim: &Dimension) -> Vec<bool> {
    dim.objects.iter().map(|o| crate::tile_util::door_dir(dim, o).is_some_and(|dir| dim.in_straight_wall(o.x as usize, o.y as usize, dir))).collect()
}

/// Whether dead end `e` can be walled up: level floor with nothing standing on it but creatures.
fn plain(dim: &Dimension, e: &DeadEnd) -> bool {
    let level = dim.elev[e.mouth];
    let held = |i: usize| dim.objects.iter().any(|o| o.kind != ObjKind::Enemy && obj_tile(dim, o) == i);
    e.tiles.iter().all(|&i| dim.elev[i] == level && !held(i) && !content::joins_levels(dim.ground[i]) && !tile(dim.ground[i]).liquid)
}

/// Make floor `tiles` part of the highest wall beside them, from that wall inward. Returns how
/// many were raised.
fn raise_all(dim: &mut Dimension, mut left: Vec<usize>) -> usize {
    let (w, h) = (dim.w as i64, dim.h as i64);
    let mut raised = 0;
    while !left.is_empty() {
        let wall = |dim: &Dimension, i: usize| {
            let (x, y) = (i as i64 % w, i as i64 / w);
            crate::stack_base::N8
                .iter()
                .map(|(dx, dy)| (x + dx, y + dy))
                .filter(|&(nx, ny)| nx >= 0 && ny >= 0 && nx < w && ny < h)
                .map(|(nx, ny)| (ny * w + nx) as usize)
                .filter(|&j| dim.solid[j] != 0 && dim.deco[j] == 0 && !left.contains(&j) && !matches!(tile(dim.ground[j]).is, TileIs::Liquid | TileIs::Gap))
                .max_by_key(|&j| (dim.elev[j], std::cmp::Reverse(j)))
        };
        let next: Vec<(usize, usize)> = left.iter().filter_map(|&i| wall(dim, i).map(|m| (i, m))).collect();
        if next.is_empty() {
            break;
        }
        for (i, m) in next {
            crate::settle::raise(dim, i, m);
            left.retain(|&j| j != i);
            raised += 1;
        }
    }
    raised
}

/// Wall up the dead ends of an interior whose walls are settled after: each becomes part of the
/// highest wall beside it, from that wall inward, so the room simply ends sooner. `barriers`: the
/// gates, which lead on. `anchors`: the tiles that name the zone they are in; one in a stub moves
/// out of it, to the floor the stub opens from. Where closing all of a stub would turn the wall a
/// door stands in, the floor beside the door stays. Returns how many tiles closed.
pub(crate) fn wall_up<G, L>(dim: &mut Dimension, barriers: &IndexMap<usize, G>, anchors: &mut IndexMap<usize, L>) -> usize {
    let (w, h) = (dim.w as i64, dim.h as i64);
    let mut closed = 0;
    let by_doors = super::by_doors(dim);
    for e in census(dim, &|i| barriers.contains_key(&i)) {
        if !plain(dim, &e) {
            continue;
        }
        // (the floor the stub opens from: beside its mouth, on its level, outside it)
        let out = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| (e.mouth as i64 % w + dx, e.mouth as i64 / w + dy)).filter(|&(x, y)| x >= 0 && y >= 0 && x < w && y < h).map(|(x, y)| (y * w + x) as usize).find(|&j| {
            super::walkable(dim, j) && dim.elev[j] == dim.elev[e.mouth] && !e.tiles.contains(&j) && !barriers.contains_key(&j) && !content::joins_levels(dim.ground[j])
        });
        let named: Vec<usize> = e.tiles.iter().copied().filter(|i| anchors.contains_key(i)).collect();
        if !named.is_empty() && out.is_none() {
            continue;
        }
        // (its creatures step out to open floor that nothing stands on)
        let pass = |j: usize| !barriers.contains_key(&j) && dim.elev[j] == dim.elev[e.mouth] && !content::joins_levels(dim.ground[j]);
        let free = |j: usize| super::walkable(dim, j) && !dim.objects.iter().any(|o| obj_tile(dim, o) == j);
        let Some(moves) = super::ways_out(dim, &e.tiles, &pass, &free) else { continue };
        // (all of it; or, where that would turn the wall a door stands in, all of it but the floor
        // beside the door, as little of that as will do)
        let (before, doors) = (dim.clone(), straight(dim));
        let done = (0..=super::DOOR_REACH).find_map(|reach| {
            let n = raise_all(dim, e.tiles.iter().copied().filter(|&i| reach == 0 || by_doors[i] > reach).collect());
            if n > 0 && !straight(dim).iter().zip(&doors).any(|(now, then)| then & !now) {
                return Some(n);
            }
            *dim = before.clone();
            None
        });
        let Some(n) = done else { continue };
        closed += n;
        for (k, to) in moves {
            if dim.solid[obj_tile(dim, &dim.objects[k])] != 0 {
                (dim.objects[k].x, dim.objects[k].y) = ((to % dim.w) as f64, (to / dim.w) as f64);
            }
        }
        for i in named {
            if let (Some(loc), Some(to)) = (anchors.shift_remove(&i), out) {
                anchors.entry(to).or_insert(loc);
            }
        }
    }
    closed
}
