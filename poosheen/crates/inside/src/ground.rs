//! What the ground of a room does: pools, chasms with causeways, islands, raised floors, streams. A feature
//! is laid only where every door and what matters stay joined, over bridges if need be.

use crate::gates::run;
use crate::make::Work;
use crate::trials::slivers;
use crate::walls::octagon;
use content::{Built, Feature};
use core_::{Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;

/// The first tile, where it goes, and how long it is.
type Bridge = (Point, Dir8, i32);

/// Gives a room its ground. Before anything is put into it.
pub fn shape(w: &mut Work, n: NodeId) {
    let mut rng = w.rng.fork("ground").nth(u64::from(n.0));
    let c = &w.rooms[&n];
    let purpose = &w.content.rooms[c.purpose];
    if c.accent {
        for p in c.tiles.clone() {
            paint(w, n, p);
        }
    }
    if w.rooms[&n].worked || w.plain.contains(&n) {
        return;
    }
    let mut left: Vec<(Feature, f64)> = purpose
        .lay
        .iter()
        .map(|(f, x)| {
            let idea: f32 = w
                .idea
                .grounds
                .iter()
                .filter(|g| g.0 == *f)
                .map(|g| g.1)
                .product();
            (*f, f64::from(x * idea))
        })
        .collect();
    // The first drawn that fits.
    while let Some(i) = rng.weighted(left.iter().map(|x| x.1)) {
        let (f, _) = left.swap_remove(i);
        if f == Feature::Plain || lay(w, n, f, &mut rng) {
            break;
        }
    }
}

/// Gives a floor tile the accent.
pub fn paint(w: &mut Work, n: NodeId, p: Point) {
    let (k, accent) = (w.rooms[&n].plane, w.accent);
    if w.planes[k].owner(p) == n.0
        && let Some(t) = w.planes[k].area.tile_mut(p)
    {
        for c in &mut t.cells {
            if c.form == Form::Floor {
                c.material = accent;
            }
        }
    }
}

fn lay(w: &mut Work, n: NodeId, f: Feature, rng: &mut Rng) -> bool {
    let c = &w.rooms[&n];
    let (x, y, (cw, ch)) = (c.at.x, c.at.y, c.size);
    let cave = w.place.build == Built::Cavern;
    let block = |x: i32, y: i32, w: i32, h: i32, cut: i32| -> Vec<(Point, u8)> {
        octagon(w, h, cut)
            .into_iter()
            .map(|(dx, dy, b)| (Point::new(x + dx, y + dy), b))
            .collect()
    };
    let round = |w: i32, h: i32| {
        if cave {
            (w.min(h) / 3).max(1)
        } else {
            i32::from(w.min(h) > 3)
        }
    };
    let doors: Vec<Point> = c.fronts.iter().map(|f| f.0).collect();
    let mut gap: Vec<(Point, u8)> = match f {
        Feature::Plain => return true,
        Feature::Pool => {
            let (pw, ph) = ((cw - 4).min(cw / 2 + 1), (ch - 4).min(ch / 2 + 1));
            if pw < 2 || ph < 2 {
                return false;
            }
            // Of the same parity as the room, so that it is in the middle.
            let (pw, ph) = (pw - (cw - pw) % 2, ph - (ch - ph) % 2);
            if pw < 2 || ph < 2 {
                return false;
            }
            block(x + (cw - pw) / 2, y + (ch - ph) / 2, pw, ph, round(pw, ph))
        }
        Feature::Pools => {
            let (pw, ph) = ((cw - 7) / 2, ch - 4);
            if pw < 2 || ph < 2 {
                return false;
            }
            let mut g = block(x + 2, y + 2, pw, ph, round(pw, ph));
            g.extend(block(x + cw - 2 - pw, y + 2, pw, ph, round(pw, ph)));
            g
        }
        Feature::Canals => {
            let wide = if cw > 11 { 2 } else { 1 };
            if cw < 7 {
                return false;
            }
            let side = |p: &Point| p.x - x < wide || x + cw - 1 - p.x < wide;
            c.tiles
                .iter()
                .filter(|p| side(p))
                .map(|p| (*p, 15))
                .collect()
        }
        Feature::Causeway => {
            if cw < 8 || ch < 6 {
                return false;
            }
            let middle = Point::new(x + cw / 2, y + ch / 2);
            let mut path: Vec<Point> = Vec::new();
            for d in doors.iter().chain([&c.focus]) {
                walkway(
                    *d,
                    middle,
                    c.fronts.iter().find(|f| f.0 == *d).map(|f| f.1),
                    &mut path,
                );
            }
            // Two wide where the room is, and a landing in the middle.
            let near = |p: &Point| {
                path.iter()
                    .any(|q| (0..=1).contains(&(p.x - q.x)) && (0..=1).contains(&(p.y - q.y)))
                    || (p.x - middle.x).abs() <= 1 && (p.y - middle.y).abs() <= 1
                    || (p.x - c.focus.x).abs() <= 1 && (p.y - c.focus.y).abs() <= 1
            };
            c.tiles
                .iter()
                .filter(|p| !near(p))
                .map(|p| (*p, 15))
                .collect()
        }
        Feature::Island => {
            let ring = if cw.min(ch) > 9 { 2 } else { 1 };
            let far = |p: &Point| (p.x - c.focus.x).abs().max((p.y - c.focus.y).abs());
            c.tiles
                .iter()
                .filter(|p| (2..2 + ring).contains(&far(p)))
                .map(|p| (*p, 15))
                .collect()
        }
        Feature::Dais => return dais(w, n, rng),
        Feature::Stream => {
            // From wall to wall: dug straight, or as it found its way.
            let wide = 2 + rng.below(2) as i32;
            let down = cw >= ch;
            let (long, deep) = if down { (cw, ch) } else { (ch, cw) };
            if long < wide + 5 {
                return false;
            }
            let mut at = 2 + rng.below((long - wide - 4) as usize + 1) as i32;
            let mut g: Vec<(Point, u8)> = Vec::new();
            let mut put = |k: i32, t: i32, bits: u8| {
                // Bits are north, east, south, west: mirrored on the diagonal for one that flows east.
                let (p, bits) = if down {
                    (Point::new(x + k, y + t), bits)
                } else {
                    (
                        Point::new(x + t, y + k),
                        (bits & 1) << 3 | (bits & 8) >> 3 | (bits & 2) << 1 | (bits & 4) >> 1,
                    )
                };
                if c.has(p) {
                    g.push((p, bits));
                }
            };
            let mut since = 0;
            for t in 0..deep {
                let turn = cave && since >= 2 && t + 2 < deep && rng.chance(0.4);
                let by = if turn { rng.below(2) as i32 * 2 - 1 } else { 0 };
                let by = if (1..=long - wide - 1).contains(&(at + by)) {
                    by
                } else {
                    0
                };
                since = if by == 0 { since + 1 } else { 0 };
                // Its bank runs along the diagonal of the tile it leaves and the one it takes.
                match by {
                    1 => {
                        put(at, t, 1 | 2);
                        put(at + wide, t, 4 | 8);
                    }
                    -1 => {
                        put(at + wide - 1, t, 1 | 8);
                        put(at - 1, t, 2 | 4);
                    }
                    _ => put(at, t, 15),
                }
                for k in 1..wide - i32::from(by == -1) {
                    put(at + k, t, 15);
                }
                if by == -1 {
                    put(at, t, 15);
                }
                at += by;
            }
            g
        }
        Feature::Broken => {
            let mut g = Vec::new();
            for _ in 0..rng.poisson(c.tiles.len() as f64 / 45.0).max(1) {
                let (pw, ph) = (2 + rng.below(4) as i32, 2 + rng.below(3) as i32);
                if let Some(p) = rng.pick(&c.tiles) {
                    g.extend(block(
                        p.x - pw / 2,
                        p.y - ph / 2,
                        pw,
                        ph,
                        round(pw, ph).min(1),
                    ));
                }
            }
            g
        }
    };
    // Never at a door, at what matters, or on what has a use already.
    let c = &w.rooms[&n];
    let near = |p: &Point| {
        doors
            .iter()
            .any(|d| (d.x - p.x).abs().max((d.y - p.y).abs()) < 2)
            || (c.focus.x - p.x).abs().max((c.focus.y - p.y).abs()) < 2 && f != Feature::Causeway
            || c.focus == *p
    };
    let plane = &w.planes[c.plane];
    let strict = matches!(f, Feature::Pool | Feature::Pools | Feature::Broken);
    if strict && f != Feature::Broken && gap.iter().any(|(p, _)| near(p) || plane.is_kept(*p)) {
        return false;
    }
    gap.retain(|(p, _)| {
        c.has(*p) && !near(p) && !plane.is_kept(*p) && !plane.solid[plane.area.index(*p)]
    });
    if gap.len() < 3 {
        return false;
    }
    let chasm = f != Feature::Stream && rng.chance(f64::from(w.theme.chasms));
    let done = pour(
        w,
        n,
        &gap,
        if chasm { Cell::default() } else { w.pool() },
        rng,
    );
    if done && f == Feature::Stream && cave {
        falls(w, n);
    }
    done
}

/// Where a stream begins at a wall one sees from the front, it comes down that wall.
fn falls(w: &mut Work, n: NodeId) {
    let liquid = w.pool();
    let c = &w.rooms[&n];
    let area = &w.planes[c.plane].area;
    let deep = i32::from(area.wall_depth(Dir8::S));
    let cell = |p: Point| area.tile(p).and_then(Tile::whole);
    let wall = |p: Point| {
        (1..=deep).all(|d| {
            let q = Point::new(p.x, p.y - d);
            cell(q).is_some_and(|c| matches!(c.form, Form::Wall { face: Dir8::S, .. }))
                && !w.planes[c.plane].is_kept(q)
        })
    };
    let wet = |p: Point| cell(p).is_some_and(|c| c == liquid);
    // Between two pieces of the same wall, so that it never runs down an edge.
    let springs = |p: &Point| wet(*p) && wall(*p);
    let from: Vec<Point> = c.tiles.iter().copied().filter(springs).collect();
    let framed = |p: &Point| {
        let end = |d: Dir8| {
            let mut q = *p;
            while from.contains(&q) {
                q = q.step(d);
            }
            wall(q)
        };
        end(Dir8::W) && end(Dir8::E)
    };
    let from: Vec<Point> = from.iter().copied().filter(framed).collect();
    let k = c.plane;
    // Out of the rock at half its height, so that the edge above runs on.
    for p in from {
        let q = p.step(Dir8::N);
        if let Some(t) = w.planes[k].area.tile_mut(q) {
            *t = Tile::all(Cell {
                form: Form::Fall {
                    flow: Dir8::S,
                    row: 0,
                },
                ..liquid
            });
        }
        w.planes[k].keep(q);
    }
}

/// From a door straight in, then straight to the middle.
fn walkway(from: Point, to: Point, out: Option<Dir8>, path: &mut Vec<Point>) {
    let upright = matches!(out, Some(Dir8::N | Dir8::S) | None);
    let mut p = from;
    path.push(p);
    let turn = if upright {
        Point::new(from.x, to.y)
    } else {
        Point::new(to.x, from.y)
    };
    for goal in [turn, to] {
        while p != goal {
            p.x += (goal.x - p.x).signum();
            p.y += (goal.y - p.y).signum();
            path.push(p);
        }
    }
}

/// Everything in a room that must stay joined.
fn needs(w: &Work, n: NodeId) -> Vec<Point> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    // What stands before a door may shut it: then one comes to it from below.
    let doors = c.fronts.iter().map(|f| {
        if plane.walk(f.0) {
            f.0
        } else {
            f.0.step(Dir8::S)
        }
    });
    let mut all: Vec<Point> = doors.filter(|p| plane.walk(*p)).collect();
    // What stands there may be solid, so one must get beside it.
    if plane.walk(c.focus) {
        all.push(c.focus);
    } else {
        let beside = Dir8::CARDINAL.into_iter().map(|d| c.focus.step(d));
        all.extend(beside.into_iter().find(|p| c.has(*p) && plane.walk(*p)));
    }
    all
}

/// Makes a gap, with bridges over it where it cuts the room. Takes everything back when that fails.
fn pour(w: &mut Work, n: NodeId, gap: &[(Point, u8)], cell: Cell, rng: &mut Rng) -> bool {
    let k = w.rooms[&n].plane;
    let must = needs(w, n);
    let Some(first) = must.first().copied() else {
        return false;
    };
    let before = (
        w.planes[k].area.clone(),
        w.planes[k].solid.clone(),
        w.planes[k].kept.clone(),
    );
    for (p, b) in gap {
        w.planes[k].pour(*p, *b, cell);
    }
    let undo = |w: &mut Work| {
        (w.planes[k].area, w.planes[k].solid, w.planes[k].kept) = before.clone();
        false
    };
    // Pieces nobody needs go under too.
    let mut bridges: Vec<Bridge> = Vec::new();
    loop {
        let decks: Vec<(Point, Dir8)> = bridges.iter().flat_map(|b| deck(*b)).collect();
        let main = over(w, n, k, first, &decks);
        let Some(lone) = must.iter().find(|p| !main.contains(p)).copied() else {
            break;
        };
        let there = over(w, n, k, lone, &decks);
        // The shortest straight way between them.
        let mut best: Option<((i32, i32), Bridge)> = None;
        // Bridges begin and end on floor, never on each other.
        let floor = |p: &Point| decks.iter().all(|x| x.0 != *p);
        for p in main.iter().filter(|p| floor(p)) {
            for d in Dir8::CARDINAL {
                let mut q = p.step(d);
                let mut long = 0;
                while is_gap(w, n, k, q) && decks.iter().all(|x| x.0 != q) && long < 7 {
                    q = q.step(d);
                    long += 1;
                }
                if long == 0 || !floor(&q) || !there.contains(&q) {
                    continue;
                }
                let axis = w.rooms[&n].axis();
                let off = (2 * p.x - axis).abs() + (p.y - first.y).abs() / 2;
                let key = (long * 4 + off, p.x);
                if best.is_none_or(|b| key < b.0) {
                    best = Some((key, (p.step(d), d, long)));
                }
            }
        }
        let Some((_, b)) = best else { return undo(w) };
        bridges.push(b);
        if bridges.len() > 4 {
            return undo(w);
        }
    }
    // What the player might sail or swim over does not matter here: nothing is locked by it.
    let decks: Vec<(Point, Dir8)> = bridges.iter().flat_map(|b| deck(*b)).collect();
    let main = over(w, n, k, first, &decks);
    let lost: Vec<Point> = w.rooms[&n]
        .tiles
        .iter()
        .filter(|p| w.planes[k].walk(**p) && !main.contains(p))
        .copied()
        .collect();
    if lost.len() * 5 > w.rooms[&n].tiles.len() || main.len() < 8 {
        return undo(w);
    }
    for p in lost {
        w.planes[k].pour(p, 15, cell);
    }
    slivers(w, n);
    for (p, d, long) in bridges {
        let (at, span) = run(p, d, long);
        let facing = if matches!(d, Dir8::E | Dir8::W) {
            Dir8::E
        } else {
            Dir8::S
        };
        w.planes[k].span(
            w.content,
            w.theme.bridge,
            at,
            facing,
            span,
            rng.next_u64(),
            None,
        );
        for end in [p.step(d.opposite()), (0..long).fold(p, |q, _| q.step(d))] {
            w.planes[k].keep(end);
        }
    }
    true
}

/// The tiles of a bridge, with the way it goes.
fn deck((p, d, long): Bridge) -> Vec<(Point, Dir8)> {
    let mut out = vec![(p, d)];
    for _ in 1..long {
        out.push((out[out.len() - 1].0.step(d), d));
    }
    out
}

fn is_gap(w: &Work, n: NodeId, k: usize, p: Point) -> bool {
    let plane = &w.planes[k];
    plane.owner(p) == n.0
        && plane
            .area
            .tile(p)
            .and_then(Tile::whole)
            .is_some_and(|c| matches!(c.form, Form::Void | Form::Liquid { .. }))
}

/// All one can walk to, over decks too, which are stepped on and off at their ends only.
fn over(w: &mut Work, n: NodeId, k: usize, from: Point, decks: &[(Point, Dir8)]) -> Vec<Point> {
    let mut out = w.planes[k].flood(from, n.0, |_| true);
    let mut left: Vec<(Point, Dir8)> = decks.to_vec();
    loop {
        let on = |p: Point| out.contains(&p);
        // A deck tile next to what was reached, along its way.
        let next = left
            .iter()
            .position(|(p, d)| on(p.step(*d)) || on(p.step(d.opposite())));
        let Some(i) = next else { return out };
        let (p, d) = left.swap_remove(i);
        out.push(p);
        for q in [p.step(d), p.step(d.opposite())] {
            if !out.contains(&q) && w.planes[k].owner(q) == n.0 && w.planes[k].walk(q) {
                let more = w.planes[k].flood(q, n.0, |_| true);
                out.extend(more);
            }
        }
    }
}

/// A raised floor under what matters, with stairs up from the south.
fn dais(w: &mut Work, n: NodeId, rng: &mut Rng) -> bool {
    let c = &w.rooms[&n];
    if w.place.build == Built::Cavern || c.size.0 < 9 || c.size.1 < 8 {
        return false;
    }
    let (k, axis) = (c.plane, c.axis());
    let plane = &w.planes[k];
    // Its middle on the middle line, as far north as leaves a way around it.
    let top = if c.size.0 % 2 == 1 { 3 } else { 4 } + 2 * rng.below(2) as i32;
    let (dw, dh) = (top + 2, 4);
    let x = (axis + 1 - dw) / 2;
    let fits = |y: i32| {
        (-1..=dh).all(|j| {
            (-1..=dw).all(|i| {
                let p = Point::new(x + i, y + j);
                let rim = i < 0 || j < 0 || i == dw || j == dh;
                c.has(p) && plane.walk(p) && (rim || !plane.is_kept(p))
            })
        })
    };
    let Some(y) = (c.at.y + 1..c.at.y + c.size.1 / 2 + 1).find(|y| fits(*y)) else {
        return false;
    };
    let must: Vec<Point> = c.fronts.iter().map(|f| f.0).collect();
    let taken = !w.planes[k].walk(c.focus);
    // Something already stands at the focus and would be left below.
    if taken {
        return false;
    }
    let before = (
        w.planes[k].area.clone(),
        w.planes[k].solid.clone(),
        w.planes[k].kept.clone(),
    );
    let (floor, wall) = (w.accent, w.wall);
    for j in 0..dh {
        for i in 0..dw {
            let p = Point::new(x + i, y + j);
            let (l, r, u, d) = (i == 0, i == dw - 1, j == 0, j == dh - 1);
            let side = |face| Cell {
                form: Form::Wall { face, row: 0 },
                level: 0,
                material: wall,
            };
            // Corners are cut along the diagonal, where two walls meet.
            let mut cells = [Cell {
                form: Form::Floor,
                level: 1,
                material: floor,
            }; 4];
            if l {
                cells = [side(Dir8::W); 4];
            }
            if r {
                cells = [side(Dir8::E); 4];
            }
            if u {
                cells = [side(Dir8::N); 4];
            }
            if d {
                cells = [side(Dir8::S); 4];
            }
            let (nn, e, s, ww) = (side(Dir8::N), side(Dir8::E), side(Dir8::S), side(Dir8::W));
            if u && l {
                cells = [nn, nn, ww, ww];
            }
            if u && r {
                cells = [nn, e, e, nn];
            }
            if d && l {
                cells = [ww, s, s, ww];
            }
            if d && r {
                cells = [e, e, s, s];
            }
            if let Some(t) = w.planes[k].area.tile_mut(p) {
                t.cells = cells;
            }
            w.planes[k].keep(p);
        }
    }
    let step = Point::new(x + (dw - 1) / 2, y + dh - 1);
    let wide = if dw % 2 == 0 { 2 } else { 1 };
    w.planes[k].span(
        w.content,
        w.theme.stairs,
        step,
        Dir8::S,
        (wide, 1),
        rng.next_u64(),
        None,
    );
    // The stairs are the way up, so what stands on them would shut it.
    let whole = {
        let from = must.first().copied().unwrap_or(step.step(Dir8::S));
        w.planes[k].flood(from, n.0, |_| true);
        must.iter().all(|p| w.planes[k].reached(*p)) && w.planes[k].reached(step.step(Dir8::S))
    };
    if !whole {
        (w.planes[k].area, w.planes[k].solid, w.planes[k].kept) = before;
        return false;
    }
    for i in 0..wide as i32 {
        w.planes[k].keep(Point::new(step.x + i, step.y + 1));
        w.planes[k].keep(Point::new(step.x + i, step.y - 1));
    }
    if let Some(c) = w.rooms.get_mut(&n) {
        c.focus = Point::new(step.x, y + 1);
    }
    true
}
