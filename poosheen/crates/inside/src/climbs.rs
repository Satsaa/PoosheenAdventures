//! What one climbs within the rooms of a house: a ladder in a hut, a flight of stairs or a spiral in better ones. It
//! stands at the same tile on both floors, by the north wall where it can, away from the doors.

use crate::make::{NOBODY, Work, from_doors};
use content::storeys::{Climb, Leads};
use core_::{Dir8, Link, Point, Rng};
use graph::grammar::{EdgeId, NodeId};

/// How far a stair keeps from the doors of its room, in steps.
pub const CLEAR: i32 = 3;

/// The tiles of the floor it takes.
fn takes(kind: Climb, p: Point) -> Vec<Point> {
    match kind {
        Climb::Flight => vec![p, p.step(Dir8::E)],
        _ => vec![p],
    }
}

/// Whether it can stand on a tile of a room, and whether that is by the north wall. Everything before a door stays free,
/// and so does the way there.
fn stands(w: &mut Work, n: NodeId, kind: Climb, p: Point) -> Option<bool> {
    let c = &w.rooms[&n];
    let plane = &mut w.planes[c.plane];
    let own = takes(kind, p);
    let free = |q: Point| c.has(q) && plane.walk(q) && !plane.is_kept(q);
    let before = p.step(Dir8::S);
    let clear = own.iter().all(|q| {
        free(*q) && plane.loose(*q) && from_doors(c, *q) >= CLEAR && free(q.step(Dir8::S))
    });
    if !clear || !free(before.step(Dir8::S)) {
        return None;
    }
    let area = &plane.area;
    let wall = own.iter().map(|q| q.step(Dir8::N)).all(|q| {
        crate::laws::whole_wall(area, q) == Some(Dir8::S)
            && plane.owner(q) == NOBODY
            && !plane.is_kept(q)
    });
    let gone = |q: Point| own.contains(&q);
    plane.flood(before, n.0, |q| !gone(q));
    let all = c.fronts.iter().all(|f| plane.reached(f.0));
    all.then_some(wall)
}

/// Whether this place has any.
pub fn has(w: &Work) -> bool {
    !w.brief.climbs.is_empty() || !w.place.climbs.is_empty()
}

/// Sets one between two rooms that lie over each other. `false` where the place has none, or no tile will do.
pub fn set(w: &mut Work, e: EdgeId, a: NodeId, b: NodeId, up: bool, rng: &mut Rng) -> bool {
    let own = if w.brief.climbs.is_empty() {
        &w.place.climbs
    } else {
        &w.brief.climbs
    };
    let factor = |n: NodeId, kind: Climb| {
        let of = &w.content.rooms[w.rooms[&n].purpose].climbs;
        of.iter().find(|c| c.0 == kind).map_or(1.0, |c| c.1)
    };
    let mut kinds: Vec<(Climb, f64)> = own
        .iter()
        .map(|(k, much)| (*k, f64::from(much * factor(a, *k) * factor(b, *k))))
        .collect();
    if kinds.is_empty() {
        return false;
    }
    let mut order = Vec::new();
    while let Some(i) = rng.weighted(kinds.iter().map(|k| k.1)) {
        order.push(kinds.swap_remove(i).0);
    }
    // Where nothing better fits, a ladder always does.
    let last = [(Climb::Ladder, false)];
    let tries = order.into_iter().map(|k| (k, true)).chain(last);
    let both: Vec<Point> = {
        let other = &w.rooms[&b];
        let all = w.rooms[&a].tiles.iter().copied();
        all.filter(|p| other.has(*p)).collect()
    };
    for (kind, strict) in tries {
        let mut good = Vec::new();
        for p in &both {
            let (Some(x), Some(y)) = (stands(w, a, kind, *p), stands(w, b, kind, *p)) else {
                continue;
            };
            if strict && !(x && y) {
                continue;
            }
            let side = |n: NodeId| f64::from((2 * p.x - w.rooms[&n].axis()).abs().min(8));
            let north = |n: NodeId| f64::from(p.y - w.rooms[&n].at.y);
            let walls = f64::from(u8::from(x) + u8::from(y));
            let score = 0.25 * (side(a) + side(b)) - 0.8 * (north(a) + north(b)) + 6.0 * walls;
            good.push((*p, libm::exp(score)));
        }
        let Some(i) = rng.weighted(good.iter().map(|g| g.1)) else {
            continue;
        };
        let p = good[i].0;
        let ends = [(a, up), (b, !up)].map(|(n, up)| {
            let k = w.rooms[&n].plane;
            let leads = if up { Leads::Up } else { Leads::Down };
            // Until a kind has a thing of its own to show, a plain ladder or hatch does.
            let plain = if up { "ladder-up" } else { "hatch" };
            let tags = kind.tag(leads).into_iter().chain([plain]);
            let mut things = tags.filter_map(|t| w.tagged(t, rng));
            let thing = things.next();
            let seed = rng.next_u64();
            if let Some(t) = thing {
                w.planes[k].put(w.content, t, p, Dir8::S, seed, None);
            }
            for q in takes(kind, p) {
                w.planes[k].keep(q);
                w.planes[k].keep(q.step(Dir8::N));
                w.planes[k].keep(q.step(Dir8::S));
                // What stands in the room leaves a way around it, though one steps on it.
                w.planes[k].block(q);
            }
            w.planes[k].keep(p.step(Dir8::S).step(Dir8::S));
            if let Some(c) = w.rooms.get_mut(&n) {
                let i = if n == a { c.fronts.len() } else { 0 };
                c.fronts.insert(i, (p.step(Dir8::S), Dir8::N));
            }
            (k as u32, p)
        });
        let link = Link {
            from: ends[0],
            to: ends[1],
            back: true,
        };
        w.links.push((e, link));
        return true;
    }
    false
}
