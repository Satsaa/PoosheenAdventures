//! Light in rooms: beside the doors, so that one sees where to go, around what matters, and here and there where it
//! would be darkest. Between lamps it stays dark.

use crate::furnish::{fits, spots, stand, veils};
use crate::laws::whole_wall;
use crate::make::{Chamber, Work};
use content::{Built, Ref, Spot, Thing};
use core_::{Dir8, Point, Rng};
use graph::grammar::NodeId;

/// Tiles of floor for one more lamp.
const ROOM: f64 = 42.0;
/// From this share of a lamp's reach on it is dark enough for another.
const FADES: f32 = 0.9;
/// Most lamps set only because it is dark somewhere.
const MORE: usize = 6;
/// How often a door has a lamp on both of its sides, rather than on one.
const BOTH: f64 = 0.55;

/// Gives a room its light. In one with a puzzle everything on the floor is part of that, so there lamps hang on walls.
pub fn light(w: &mut Work, n: NodeId, much: f32, riddle: bool, rng: &mut Rng) {
    if w.place.build == Built::Halls {
        doors(w, n, &mut rng.fork("doors"));
    }
    if riddle {
        sconces(w, n, rng);
    } else {
        stands(w, n, much, rng);
        if let Some(most) = w.theme.darkest {
            brighten(w, n, most, &mut rng.fork("darkest"));
        }
    }
}

/// Sets lamps by the walls until no tile of a room is farther from one than it may be.
fn brighten(w: &mut Work, n: NodeId, most: f32, rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    let sorts = [Spot::Corners, Spot::North, Spot::Sides];
    let mut places: Vec<Point> = sorts
        .into_iter()
        .flat_map(|s| spots(w, n, s))
        .filter_map(|g| g.first().copied())
        .collect();
    for _ in 0..MORE {
        let Some(lamp) = w.choose(&w.theme.lamps, rng) else {
            return;
        };
        let reach = most * w.content.things[lamp].light.map_or(0.0, |l| l.reach);
        let mut dark: Vec<(f32, Point)> = w.rooms[&n]
            .tiles
            .iter()
            .map(|p| (gloom(w, k, *p), *p))
            .filter(|d| d.0 > most)
            .collect();
        dark.sort_by(|a, b| b.0.total_cmp(&a.0));
        let seed = rng.next_u64();
        // The darkest first. The midst of a large room is out of reach of every wall, and stays as it is.
        let set = dark.iter().any(|(_, at)| {
            let far = |p: &Point| (p.x - at.x).abs().max((p.y - at.y).abs());
            places.sort_by_key(|p| (far(p), p.y, p.x));
            let near = places.iter().take_while(|p| far(p) as f32 <= reach);
            // Never beside another.
            let near = near.filter(|p| gloom(w, k, **p) > 0.8 * most);
            let near: Vec<Point> = near.copied().collect();
            // Rather a lamp before a table than none, but never one before a window.
            let seen = near
                .iter()
                .find(|p| !veils(w, n, lamp, **p, false) && stand(w, n, lamp, **p, seed));
            let found = seen.or_else(|| {
                near.iter()
                    .find(|p| !veils(w, n, lamp, **p, true) && stand(w, n, lamp, **p, seed))
            });
            match found {
                Some(p) => places.retain(|q| q != p),
                // What has no place there has none later either.
                None => places.retain(|q| !near.contains(q)),
            }
            found.is_some()
        });
        if !set {
            return;
        }
    }
}

/// Tiles from a place to the nearest light, as a share of how far that reaches: 0 at the lamp, 1 where it ends.
fn gloom(w: &Work, k: usize, p: Point) -> f32 {
    let lights = w.planes[k].area.things.iter().filter_map(|t| {
        let l = w.content.things[Ref::new(t.thing)].light?;
        let d = (t.at.x - p.x).abs().max((t.at.y - p.y).abs());
        Some(d as f32 / l.reach)
    });
    lights.fold(9.0, f32::min)
}

/// Sets lamps down: around what matters first, then always where it is darkest.
fn stands(w: &mut Work, n: NodeId, much: f32, rng: &mut Rng) {
    let c = &w.rooms[&n];
    let (k, area) = (c.plane, c.tiles.len() as f64);
    let mut left = (f64::from(much) * (0.9 + area / ROOM) + rng.unit()) as i32;
    let (Some(lamp), Some(other)) = (w.choose(&w.theme.lamps, rng), w.choose(&w.theme.lamps, rng))
    else {
        return;
    };
    let seed = rng.next_u64();
    let mut set = |w: &mut Work, g: &[Point], t: Ref<Thing>| {
        for p in g {
            left -= i32::from(!veils(w, n, t, *p, false) && stand(w, n, t, *p, seed));
        }
        left > 0
    };
    let mut more = true;
    for g in spots(w, n, Spot::Around) {
        if more && g.iter().all(|p| gloom(w, k, *p) > FADES) {
            more = set(w, &g, lamp);
        }
    }
    // By walls and in corners, where nobody runs into them. A large hall needs some in its midst.
    let mut places: Vec<(Vec<Point>, f32)> = Vec::new();
    let sorts = [Spot::Corners, Spot::North, Spot::Sides, Spot::Rows(6, 5)];
    for (i, spot) in sorts.into_iter().enumerate() {
        if i == 3 && area < 90.0 {
            break;
        }
        for g in spots(w, n, spot) {
            places.push((g, rng.unit() as f32 * 0.6));
        }
    }
    while more && !places.is_empty() {
        let dark = |g: &(Vec<Point>, f32)| {
            let least = g.0.iter().map(|p| gloom(w, k, *p)).fold(9.0, f32::min);
            (least, least.min(2.5) + g.1)
        };
        let all: Vec<(f32, f32)> = places.iter().map(dark).collect();
        let best = (0..all.len()).max_by(|a, b| all[*a].1.total_cmp(&all[*b].1));
        let Some(i) = best else { break };
        let (g, _) = places.swap_remove(i);
        if all[i].0 > FADES {
            let t = if places.len().is_multiple_of(3) {
                other
            } else {
                lamp
            };
            more = set(w, &g, t);
        }
    }
}

/// One of the lamps that hang on walls. Where the wall looks away from the viewer it has to have a look for that.
pub fn sconce(w: &Work, face: Dir8, rng: &mut Rng) -> Option<Ref<Thing>> {
    for _ in 0..4 {
        let t = w.tagged("wall-lamp", rng)?;
        if face == Dir8::S || w.content.things[t].aside.is_some() {
            return Some(t);
        }
    }
    None
}

/// Whether a lamp can hang on a tile of wall, and which way it would look.
fn free_wall(w: &Work, k: usize, p: Point) -> Option<Dir8> {
    let plane = &w.planes[k];
    whole_wall(&plane.area, p).filter(|_| !plane.is_kept(p))
}

/// The tiles of a wall beside the door that lies `out` from a tile of the room.
fn beside(w: &Work, c: &Chamber, front: Point, out: Dir8) -> [Point; 2] {
    let door = front.step(out);
    let holes = || w.holes.iter().filter(|h| h.plane == c.plane);
    let hole = |p: Point| holes().any(|h| h.rows.iter().flatten().any(|q| *q == p));
    [out.turn(2), out.turn(-2)].map(|d| {
        let mut p = door.step(d);
        while hole(p) {
            p = p.step(d);
        }
        p
    })
}

/// Hangs a lamp or two beside every door of a room but those one is not to know of.
fn doors(w: &mut Work, n: NodeId, rng: &mut Rng) {
    let c = w.rooms[&n].clone();
    let k = c.plane;
    for (front, out) in &c.fronts {
        let door = front.step(*out);
        let secret = w.holes.iter().any(|h| {
            h.plane == k
                && h.rows.iter().flatten().any(|q| *q == door)
                && w.plan.edge(h.edge).is_some_and(|e| e.data.secret)
        });
        let Some(face) = whole_wall(&w.planes[k].area, door) else {
            continue;
        };
        if secret || gloom(w, k, *front) < 0.5 {
            continue;
        }
        let Some(lamp) = sconce(w, face, rng) else {
            continue;
        };
        let mut sides = beside(w, &c, *front, *out).to_vec();
        if rng.chance(0.5) {
            sides.reverse();
        }
        // Rather where nothing stands before it.
        sides.sort_by_key(|p| veils(w, n, lamp, *p, true));
        let both = rng.chance(BOTH);
        let seed = rng.next_u64();
        let mut hung = false;
        for p in sides {
            if free_wall(w, k, p) == Some(face) && (both || !hung) {
                w.planes[k].put(w.content, lamp, p, face, seed, None);
                hung = true;
            }
        }
    }
}

/// Lamps in the north wall, as many tiles from a column of the room on both sides.
pub fn sconces_by(w: &mut Work, n: NodeId, middle: i32, off: i32, rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    let Some(lamp) = sconce(w, Dir8::S, rng) else {
        return;
    };
    let seed = rng.next_u64();
    for x in [middle - off, middle + off] {
        // The topmost wall there that is free.
        let free = |p: &&Point| {
            let q = p.step(Dir8::N);
            p.x == x && fits(w, n, lamp, q) && free_wall(w, k, q) == Some(Dir8::S)
        };
        let c = &w.rooms[&n];
        let at = c.tiles.iter().filter(free).min_by_key(|p| p.y).copied();
        if let Some(p) = at {
            stand(w, n, lamp, p.step(Dir8::N), seed);
        }
    }
}

/// Lamps in the north wall, on both sides of its middle.
fn sconces(w: &mut Work, n: NodeId, rng: &mut Rng) {
    if w.place.build == Built::Cavern {
        return;
    }
    let c = &w.rooms[&n];
    let (wide, middle) = (c.size.0, c.axis().div_euclid(2));
    sconces_by(w, n, middle, wide / 2 - wide / 4, rng);
}

/// What glows by itself where nobody lit a lamp.
pub fn glow(w: &mut Work, n: NodeId, rng: &mut Rng) {
    if w.theme.glow.is_empty() {
        return;
    }
    for g in spots(w, n, Spot::Corners) {
        if rng.chance(0.35)
            && let Some(t) = w.choose(&w.theme.glow, rng)
        {
            stand(w, n, t, g[0], rng.next_u64());
        }
    }
}
