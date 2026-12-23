//! Caves: chambers of several overlapping hollows, and what is needed for a wall one tile deep to fit
//! everywhere around them.

use crate::walls::{Shape, octagon};
use core_::{Point, Rng};

/// A hollow of a cave within a box, wide enough to go anywhere in it. `anchors` are tiles that must be part
/// of it.
pub fn hollow(
    shape: &mut Shape,
    (x, y, w, h): (i32, i32, i32, i32),
    anchors: &[Point],
    rng: &mut Rng,
) {
    // One large hollow and some that lean on it.
    let (mw, mh) = ((w * 3 / 5).max(4).min(w), (h * 3 / 5).max(4).min(h));
    let ox = rng.below((w - mw + 1) as usize) as i32;
    let oy = rng.below((h - mh + 1) as usize) as i32;
    let cut = |w: i32, h: i32| (w.min(h) / 3).max(1);
    shape.octagon(x + ox, y + oy, mw, mh, cut(mw, mh));
    let middle = Point::new(x + ox + mw / 2, y + oy + mh / 2);
    for _ in 0..1 + (w * h / 60) as usize + rng.below(2) {
        let (sw, sh) = (
            4 + rng.below((w / 2).max(1) as usize) as i32,
            4 + rng.below((h / 2).max(1) as usize) as i32,
        );
        let (sw, sh) = (sw.min(w), sh.min(h));
        let sx = x + rng.below((w - sw + 1) as usize) as i32;
        let sy = y + rng.below((h - sh + 1) as usize) as i32;
        shape.octagon(sx, sy, sw, sh, cut(sw, sh));
        trail(shape, Point::new(sx + sw / 2, sy + sh / 2), middle, 3);
    }
    for a in anchors {
        trail(shape, *a, middle, 3);
    }
}

/// A passage between two tiles, straight along sides and diagonals, `wide` tiles across.
pub fn trail(shape: &mut Shape, from: Point, to: Point, wide: i32) {
    let mut at = from;
    let r = wide / 2;
    loop {
        shape.octagon(at.x - r, at.y - r, wide, wide, 1);
        if at == to {
            return;
        }
        at.x += (to.x - at.x).signum();
        at.y += (to.y - at.y).signum();
    }
}

/// Widens a floor until walls one tile deep fit around it: rock is nowhere thinner than two walls with a tile
/// between them, its corners are rounded enough for the crest to follow, and floor is nowhere narrower than three
/// tiles. Only ever adds floor, so it comes to an end.
pub fn round_off(shape: &mut Shape) {
    let rock = octagon(3, 3, 1);
    let hole = octagon(3, 3, 1);
    loop {
        // Rock is what three by three blocks of it cover.
        let mut solid = Shape::new(shape.w, shape.h);
        for y in -2..shape.h {
            for x in -2..shape.w {
                if rock
                    .iter()
                    .all(|(dx, dy, b)| shape.get(Point::new(x + dx, y + dy)) & b == 0)
                {
                    for (dx, dy, b) in &rock {
                        solid.add(Point::new(x + dx, y + dy), *b);
                    }
                }
            }
        }
        let mut next = Shape::new(shape.w, shape.h);
        for y in 0..shape.h {
            for x in 0..shape.w {
                let p = Point::new(x, y);
                next.set(p, !solid.get(p) & 15);
            }
        }
        // Floor is what three by three pieces of it cover. What they do not is widened.
        let mut roomy = Shape::new(shape.w, shape.h);
        for y in 0..shape.h - 2 {
            for x in 0..shape.w - 2 {
                if hole
                    .iter()
                    .all(|(dx, dy, b)| next.get(Point::new(x + dx, y + dy)) & b == *b)
                {
                    for (dx, dy, b) in &hole {
                        roomy.add(Point::new(x + dx, y + dy), *b);
                    }
                }
            }
        }
        let tight: Vec<Point> = next
            .tiles()
            .filter(|(p, b)| roomy.get(*p) != *b)
            .map(|(p, _)| p)
            .collect();
        for p in &tight {
            next.octagon(p.x - 1, p.y - 1, 3, 3, 1);
        }
        let done = tight.is_empty() && next == *shape;
        *shape = next;
        if done {
            return;
        }
    }
}
