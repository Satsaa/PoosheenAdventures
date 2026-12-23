//! Caves: chambers of several overlapping hollows, and what is needed for a wall one tile deep to fit
//! everywhere around them.

use crate::make::Work;
use crate::walls::{Shape, octagon};
use content::Hollow;
use core_::{Point, Rng};
use graph::grammar::NodeId;

/// How a room of this place is cut out of the rock: as the room wants it, else as what it is made of wears down,
/// else as such places are.
pub fn style(w: &Work, n: NodeId) -> Hollow {
    let room = &w.content.rooms[w.cast.part[&n].purpose];
    // A fight needs all the floor it asked for.
    if w.lords.contains_key(&n) {
        return Hollow {
            roomy: (0.94, 1.0),
            chambers: (0.0, 0.3),
            // Wider ones, with a floor that fills its box, would eat into the rock behind the doors.
            ways: (3, 3),
            winds: 0.0,
        };
    }
    room.hollow
        .or(w.theme.hollow)
        .or(w.place.hollow)
        .unwrap_or_default()
}

/// A hollow of a cave within a box, wide enough to go anywhere in it. `anchors` are tiles that must be part
/// of it.
pub fn hollow(
    shape: &mut Shape,
    (x, y, w, h): (i32, i32, i32, i32),
    anchors: &[Point],
    style: &Hollow,
    rng: &mut Rng,
) {
    let mut share = |(a, b): (f32, f32)| rng.range(f64::from(a), f64::from(b).max(f64::from(a)));
    // One large hollow and some that lean on it.
    let (wide, deep, many) = (
        share(style.roomy),
        share(style.roomy),
        share(style.chambers),
    );
    let part = |of: i32, share: f64| ((f64::from(of) * share) as i32).max(4).min(of);
    let (mw, mh) = (part(w, wide), part(h, deep));
    let ox = rng.below((w - mw + 1) as usize) as i32;
    let oy = rng.below((h - mh + 1) as usize) as i32;
    let cut = |w: i32, h: i32| (w.min(h) / 3).max(1);
    shape.octagon(x + ox, y + oy, mw, mh, cut(mw, mh));
    let middle = Point::new(x + ox + mw / 2, y + oy + mh / 2);
    let many = many * f64::from(w * h) / 60.0 + rng.unit();
    for _ in 0..many as usize {
        let (sw, sh) = (
            4 + rng.below((w / 2).max(1) as usize) as i32,
            4 + rng.below((h / 2).max(1) as usize) as i32,
        );
        let (sw, sh) = (sw.min(w), sh.min(h));
        let sx = x + rng.below((w - sw + 1) as usize) as i32;
        let sy = y + rng.below((h - sh + 1) as usize) as i32;
        shape.octagon(sx, sy, sw, sh, cut(sw, sh));
        let from = Point::new(sx + sw / 2, sy + sh / 2);
        wind(shape, from, middle, (x, y, w, h), style, rng);
    }
    for a in anchors {
        wind(shape, *a, middle, (x, y, w, h), style, rng);
    }
}

/// A passage that strays from the straight way as far as the style says, and stays within the box.
fn wind(
    shape: &mut Shape,
    from: Point,
    to: Point,
    room: (i32, i32, i32, i32),
    style: &Hollow,
    rng: &mut Rng,
) {
    let (x, y, w, h) = room;
    let wide =
        i32::from(style.ways.0) + rng.below(usize::from(style.ways.1 - style.ways.0) + 1) as i32;
    let far = (to.x - from.x).abs().max((to.y - from.y).abs());
    let bends = (far / 6).min(3);
    let most = f64::from(style.winds) * f64::from(w.min(h));
    let mut at = from;
    for i in 1..=bends {
        let along = |a: i32, b: i32| a + (b - a) * i / (bends + 1);
        let mut off = || rng.range(-most, most) as i32;
        let inside = |v: i32, least: i32, long: i32| {
            v.clamp(
                least + wide / 2,
                (least + long - 1 - wide / 2).max(least + wide / 2),
            )
        };
        let next = Point::new(
            inside(along(from.x, to.x) + off(), x, w),
            inside(along(from.y, to.y) + off(), y, h),
        );
        trail(shape, at, next, wide, room);
        at = next;
    }
    trail(shape, at, to, wide, room);
}

/// A passage between two tiles, straight along sides and diagonals, `wide` tiles across. It keeps within a box: beyond
/// that lies the rock that parts rooms, which doors are set in.
pub fn trail(
    shape: &mut Shape,
    from: Point,
    to: Point,
    wide: i32,
    (x, y, w, h): (i32, i32, i32, i32),
) {
    let mut at = from;
    let wide = wide.min(w).min(h);
    let inside = |v: i32, least: i32, long: i32| (v - wide / 2).clamp(least, least + long - wide);
    loop {
        shape.octagon(inside(at.x, x, w), inside(at.y, y, h), wide, wide, 1);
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
