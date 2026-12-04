//! The puzzle motifs: a room whose floor a move must cross. The far side stays part of the room's
//! own logic location; what keeps that truthful is the move the motif crosses by (`Site::crossing`).
//! It is free (launch flowers both ways), or it needs an item the logic is sure the player carries
//! in that room (`routes::Sure`): no player gets into the room without it, so the room is one place
//! to everyone in it, and the route check counts the move there. The far side always has a flower,
//! so the way back is free and the zone flood keeps it in the room.
//!
//! Neither motif fills a tile a way in keeps clear, leaves floor of less than two tiles across on
//! either side of its gap, or leaves the room's other objects without floor to stand on.

use content::Motif;
use pcore::rng::Rng;

use crate::flowers::add_flower;
use crate::interior_tiles::{Build, Rect};
use crate::motifs::{flood, Painted, Site};

/// The move a motif crosses by here is free (else it needs an item the player is sure to carry).
fn free_crossing(site: &Site, m: &Motif) -> Option<bool> {
    site.crossing(m).map(|mv| mv.def().needs.is_none())
}

fn inside(r: Rect, x: i64, y: i64) -> bool {
    x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1
}

/// The room's other objects still find floor once the `gap` is filled: two free tiles each where
/// they are dropped (the room inside its outer ring of tiles).
fn room_left(site: &Site, b: &Build, gap: impl Fn(i64, i64) -> bool, others: usize) -> bool {
    let r = site.rect;
    let free = (r.y0 + 1..r.y1).flat_map(|y| (r.x0 + 1..r.x1).map(move |x| (x, y))).filter(|&(x, y)| !gap(x, y) && b.free(b.at(x, y))).count();
    free >= 2 * others
}

/// An island in a basin, with the flower on its shore and the bank tile across from it: where the
/// player hooks it from, or the bank's own flower when the crossing is free.
pub(crate) struct Isle {
    basin: Rect,
    island: Rect,
    flower: usize,
    bank: usize,
}

/// Every way to lay the island chest in this room: the roomiest basin that leaves the ways in clear
/// (a bank of one tile, or two on some sides), with a gap of two tiles round the island where there
/// is room for it, else one; and every flower on its shore that looks straight across at the bank.
/// (Across the gap is two to three tiles: within a launch and a hookshot both.)
pub(crate) fn isles(site: &Site, b: &Build, m: &Motif) -> Vec<Isle> {
    let Some(free_move) = free_crossing(site, m) else { return Vec::new() };
    let (r, w) = (site.rect, b.dim.w);
    let mut insets: Vec<[i64; 4]> = (0..16).map(|k| [1 + (k & 1), 1 + (k >> 1 & 1), 1 + (k >> 2 & 1), 1 + (k >> 3 & 1)]).collect();
    insets.sort_by_key(|s| s.iter().sum::<i64>());
    for ring in [2, 1] {
        for &[left, top, right, bottom] in &insets {
            let basin = Rect { x0: r.x0 + left, y0: r.y0 + top, x1: r.x1 - right, y1: r.y1 - bottom };
            let island = Rect { x0: basin.x0 + ring, y0: basin.y0 + ring, x1: basin.x1 - ring, y1: basin.y1 - ring };
            if island.x1 < island.x0 || island.y1 < island.y0 || (island.x1 - island.x0 + 1) * (island.y1 - island.y0 + 1) < 2 {
                continue;
            }
            if !basin.tiles(w).all(|i| b.free(i)) || !room_left(site, b, |x, y| inside(basin, x, y), site.objs.saturating_sub(1)) {
                continue;
            }
            let mut out = Vec::new();
            for f in island.tiles(w) {
                let (fx, fy) = ((f % w) as i64, (f / w) as i64);
                for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
                    // (from the island's shore, straight out over the gap to the first tile of bank)
                    let (sx, sy) = (fx + dx * (ring + 1), fy + dy * (ring + 1));
                    if inside(island, fx + dx, fy + dy) {
                        continue;
                    }
                    let s = b.at(sx, sy);
                    if b.dim.solid[s] == 0 && (!free_move || b.free(s)) {
                        out.push(Isle { basin, island, flower: f, bank: s });
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    Vec::new()
}

/// The room's treasure on an island in a pool, a pit or lava. A flower on the island takes the
/// player back to the bank; the way out to it is a hookshot onto that flower from across the gap,
/// where the player is sure to carry one, else a flower on the bank.
pub(crate) fn island_chest(site: &Site, b: &mut Build, rng: &mut Rng, m: &Motif) -> Option<Painted> {
    let free_move = free_crossing(site, m)?;
    let fill = m.fill(site.molten, |n| rng.int(n))?;
    let options = isles(site, b, m);
    if options.is_empty() {
        return None;
    }
    let isle = &options[rng.int(options.len())];
    let w = b.dim.w;
    for i in isle.basin.tiles(w) {
        let ground = b.dim.ground[i];
        flood(b, i, fill);
        if inside(isle.island, (i % w) as i64, (i / w) as i64) {
            b.dim.solid[i] = 0;
            b.dim.ground[i] = fill.island.unwrap_or(ground);
        }
    }
    add_flower(&mut b.dim, isle.flower);
    if free_move {
        add_flower(&mut b.dim, isle.bank);
    }
    b.taken.insert(isle.bank as i64);
    // the treasure: as far from the flower as the island goes
    let d2 = |i: usize| (i % w).abs_diff(isle.flower % w).pow(2) + (i / w).abs_diff(isle.flower / w).pow(2);
    let chest = isle.island.tiles(w).filter(|&i| i != isle.flower).max_by_key(|&i| (d2(i), std::cmp::Reverse(i)))?;
    Some(Painted { payload: Some(chest) })
}

/// A band across the room, wall to wall, and the flowers that may cross it: on its low side or its
/// high side, each with the tile straight across it lands on (or the player hooks it from).
pub(crate) struct Band {
    tiles: Vec<usize>,
    low: Vec<(usize, usize)>,
    high: Vec<(usize, usize)>,
}

/// Every band of gap two or three tiles wide that splits the room (`vertical`: into a west and an
/// east side) into sides at least two tiles across, each with a way in, over floor no way in keeps
/// clear; with the flowers that cross it (one on either side when the crossing is free).
pub(crate) fn bands(site: &Site, b: &Build, m: &Motif, vertical: bool) -> Vec<Band> {
    let Some(free_move) = free_crossing(site, m) else { return Vec::new() };
    let r = site.rect;
    let (u0, u1, v0, v1) = if vertical { (r.x0, r.x1, r.y0, r.y1) } else { (r.y0, r.y1, r.x0, r.x1) };
    let at = |u: i64, v: i64| if vertical { b.at(u, v) } else { b.at(v, u) };
    // (the floor a way in keeps clear: nothing else is kept clear before the motif)
    let ways: Vec<i64> = (u0..=u1).filter(|&u| (v0..=v1).any(|v| b.dim.solid[at(u, v)] == 0 && !b.free(at(u, v)))).collect();
    let mut out = Vec::new();
    for bw in 2..=3 {
        for a in u0 + 2..=u1 - bw - 1 {
            let (lo, hi) = (a - 1, a + bw);
            if !(a..hi).all(|u| (v0..=v1).all(|v| b.free(at(u, v)))) || !ways.iter().any(|&u| u < a) || !ways.iter().any(|&u| u >= hi) {
                continue;
            }
            let others = site.objs;
            if !room_left(site, b, |x, y| (a..hi).contains(if vertical { &x } else { &y }), others) {
                continue;
            }
            let crossing = |from: i64, to: i64| (v0..=v1).filter(|&v| b.free(at(from, v)) && b.dim.solid[at(to, v)] == 0).map(|v| (at(from, v), at(to, v))).collect::<Vec<_>>();
            let (low, high) = (crossing(lo, hi), crossing(hi, lo));
            let usable = if free_move { !low.is_empty() && !high.is_empty() } else { !low.is_empty() || !high.is_empty() };
            if usable {
                out.push(Band { tiles: (a..hi).flat_map(|u| (v0..=v1).map(move |v| (u, v))).map(|(u, v)| at(u, v)).collect(), low, high });
            }
        }
    }
    out
}

/// A chasm, a stream or lava across the room from wall to wall, with ways in on both sides. A flower
/// on each side crosses it where that is free; else one flower on one side, which takes the player
/// across, and the hookshot (sure to be carried here) brings them back onto it.
pub(crate) fn split_room(site: &Site, b: &mut Build, rng: &mut Rng, m: &Motif) -> Option<Painted> {
    let free_move = free_crossing(site, m)?;
    let fill = m.fill(site.molten, |n| rng.int(n))?;
    let first = rng.chance(0.5);
    let mut options = bands(site, b, m, first);
    if options.is_empty() {
        options = bands(site, b, m, !first);
    }
    if options.is_empty() {
        return None;
    }
    let band = &options[rng.int(options.len())];
    for &i in &band.tiles {
        flood(b, i, fill);
    }
    let cross = |b: &mut Build, (flower, across): (usize, usize)| {
        add_flower(&mut b.dim, flower);
        b.taken.insert(flower as i64);
        b.taken.insert(across as i64);
    };
    if free_move {
        cross(b, band.low[rng.int(band.low.len())]);
        cross(b, band.high[rng.int(band.high.len())]);
    } else {
        let all: Vec<_> = band.low.iter().chain(&band.high).copied().collect();
        cross(b, all[rng.int(all.len())]);
    }
    Some(Painted::default())
}
