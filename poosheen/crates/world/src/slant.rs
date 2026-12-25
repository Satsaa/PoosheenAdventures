//! Bridges that run diagonally, from slanted bank to slanted bank. Lengths along and across such a bridge count halves
//! of a tile's diagonal, 0.7 tiles, and there is one triangle of a tile to each.

use crate::field::{Field, NONE};
use content::{Content, Ref};
use core_::{Dir8, Form, Placed, Point, Tri};
use pact::Use;

/// Room for one: from bank to bank, with ground of whole tiles behind these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slant {
    /// The tile whose north-west corner is where its left side begins.
    pub at: Point,
    pub dir: Dir8,
    pub long: u16,
    pub wide: u16,
    /// Whole tiles before and behind it.
    pub a: Point,
    pub b: Point,
}

impl Slant {
    /// The tiles it leads onto on both sides.
    pub fn banks(&self) -> Vec<Point> {
        let mut out: Vec<Point> = (0..=BANK)
            .flat_map(|k| (-1..=i32::from(self.wide)).map(move |s| (k, s)))
            .flat_map(|(k, s)| {
                let ends = [-1 - k, i32::from(self.long) + k];
                ends.into_iter()
                    .flat_map(move |n| step(self.at, self.dir, n, s))
                    .map(|c| c.0)
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// What lies so many steps along a bridge and so many to its right: a square on its corner, half of it on either side
/// of a line between two tiles.
pub fn step(at: Point, dir: Dir8, along: i32, side: i32) -> [(Point, Tri); 2] {
    let ((dx, dy), (rx, ry)) = (dir.delta(), dir.turn(2).delta());
    // Its middle, in quarters of a tile.
    let x = 4 * at.x + dx * (2 * along + 1) + rx * (2 * side + 1);
    let y = 4 * at.y + dy * (2 * along + 1) + ry * (2 * side + 1);
    let p = Point::new(x.div_euclid(4), y.div_euclid(4));
    if x % 4 == 0 {
        [(p.step(Dir8::W), Tri::E), (p, Tri::W)]
    } else {
        [(p.step(Dir8::N), Tri::S), (p, Tri::N)]
    }
}

/// The tiles a bridge so long and wide lies on, with `banks` also those before and behind it.
pub fn tiles(at: Point, dir: Dir8, (long, wide): (u16, u16), banks: bool) -> Vec<Point> {
    let more = if banks { BANK } else { 0 };
    let mut out: Vec<Point> = (-more..i32::from(long) + more)
        .flat_map(|n| (0..i32::from(wide)).flat_map(move |s| step(at, dir, n, s)))
        .map(|c| c.0)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The whole tiles one comes from and goes to, for a bridge as it stands.
pub fn ends(t: &Placed) -> [Point; 2] {
    let side = i32::from(t.span.1 / 2);
    [
        step(t.at, t.facing, -3, side)[0].0,
        step(t.at, t.facing, i32::from(t.span.0) + 2, side)[0].0,
    ]
}

/// Every tile a thing lies on. A bridge or stairs that lean cover no rectangle: their span counts along and across them.
pub fn covers(t: &Placed, content: &Content) -> Vec<Point> {
    let spans = if usize::from(t.thing) < content.things.len() {
        content.things[Ref::new(t.thing)].span.is_some()
    } else {
        content.grown_of(t.thing).is_none()
    };
    if spans && t.facing.diagonal() {
        let tiles = town::Strip::of(t).tiles();
        return tiles.iter().map(|(x, y, _)| Point::new(*x, *y)).collect();
    }
    let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
    (0..h)
        .flat_map(|y| (0..w).map(move |x| Point::new(t.at.x + x, t.at.y + y)))
        .collect()
}

/// Steps of bank there are on each side before whole tiles have to come.
const BANK: i32 = 4;

/// All room for bridges over water so wide, this many steps long at most.
pub fn slants(f: &Field, wide: u16, most: i32) -> Vec<Slant> {
    let mut out = Vec::new();
    for dir in [Dir8::SE, Dir8::SW] {
        for i in 0..f.area.tiles.len() as i32 {
            let at = Point::new(i % f.area.w, i / f.area.w);
            out.extend(slant(f, at, dir, wide, most));
        }
    }
    out
}

pub fn slant(f: &Field, at: Point, dir: Dir8, wide: u16, most: i32) -> Option<Slant> {
    let cells = |along: i32, side: i32| {
        step(at, dir, along, side).map(|(p, t)| f.area.tile(p).map(|c| c.cells[t as usize]))
    };
    let sides = 0..i32::from(wide);
    let first = cells(0, 0)[0]?;
    if !matches!(first.form, Form::Liquid { .. }) {
        return None;
    }
    let water = |n: i32| {
        sides.clone().all(|s| {
            let wet =
                |c: core_::Cell| matches!(c.form, Form::Liquid { .. }) && c.level == first.level;
            cells(n, s).iter().all(|c| c.is_some_and(wet))
        })
    };
    let ground = |n: i32| {
        // A step more to either side: banks go straight on.
        (-1..=i32::from(wide))
            .flat_map(|s| cells(n, s))
            .all(|c| c.is_some_and(|c| c.form == Form::Floor && c.level == first.level))
    };
    if !ground(-1) {
        return None;
    }
    let long = (0..=most).take_while(|n| water(*n)).count() as i32;
    if long == 0 || long > most || !ground(long) {
        return None;
    }
    // What comes behind the bank has to be free to walk.
    let land = |from: i32, on: i32| -> Option<Point> {
        let mut end = None;
        for k in 0..BANK {
            for (p, _) in sides.clone().flat_map(|s| step(at, dir, from + on * k, s)) {
                let whole = f.area.tile(p).and_then(crate::field::whole).is_some();
                if !ground(from + on * k)
                    || whole && (f.zone_at(p) == NONE || f.use_at(p) == Use::Taken)
                {
                    return None;
                }
                if whole {
                    end = end.or(Some(p));
                }
            }
        }
        end
    };
    Some(Slant {
        at,
        dir,
        long: long as u16,
        wide,
        a: land(-1, -1)?,
        b: land(long, 1)?,
    })
}
