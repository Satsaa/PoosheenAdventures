//! What a way of some width covers when it is drawn along a line of tile corners.
//!
//! The pen is an octagon that measures whole tiles across sides and the nearest whole step across
//! diagonals, as for rivers. All lists are made once: a route asks for them a million times.

use core_::{Dir8, Point, Tri};
use std::sync::OnceLock;

/// Widest way there is.
pub const WIDEST: usize = 5;
/// Rows looked at before a way.
pub const ROWS: usize = 22;

/// A tile, counted from the corner of the line, and triangles of it.
pub type Bit = (i32, i32, u8);

/// Steps across a diagonal way of a width: a step is half a tile diagonal, 0.7 tiles.
pub const fn across(wide: i32) -> i32 {
    if wide <= 1 {
        2
    } else {
        (wide * 1414 + 500) / 1000
    }
}

/// How far the pen reaches one of the eight ways: in tiles, or for diagonals in steps.
pub const fn reach(wide: i32, d: Dir8) -> i32 {
    let k = across(wide);
    let more = (k + wide % 2 + 1) / 2;
    match d {
        Dir8::N | Dir8::W => wide / 2,
        Dir8::E | Dir8::S => (wide + 1) / 2,
        Dir8::SE => more,
        Dir8::NW => k - more,
        Dir8::NE => k - k / 2,
        Dir8::SW => k / 2,
    }
}

pub const fn dot(x: i32, y: i32, d: Dir8) -> i32 {
    let (dx, dy) = d.delta();
    x * dx + y * dy
}

/// Middle of a triangle in sixths of a tile.
pub const fn middle(x: i32, y: i32, t: Tri) -> (i32, i32) {
    let (mx, my) = match t {
        Tri::N => (3, 1),
        Tri::E => (5, 3),
        Tri::S => (3, 5),
        Tri::W => (1, 3),
    };
    (6 * x + mx, 6 * y + my)
}

fn gather(far: i32, inside: impl Fn(i32, i32) -> bool) -> Vec<Bit> {
    let mut out = Vec::new();
    for y in -far..=far {
        for x in -far..=far {
            let mut mask = 0;
            for t in Tri::ALL {
                let (mx, my) = middle(x, y, t);
                mask |= u8::from(inside(mx, my)) << t as u8;
            }
            if mask != 0 {
                out.push((x, y, mask));
            }
        }
    }
    out
}

struct Lists {
    /// Covered at a corner.
    dot: Vec<Bit>,
    /// Covered on the way from a corner to the next, by direction.
    step: Vec<Vec<Bit>>,
    /// The rows before the pen, by direction, and the same with one more at both sides.
    rows: Vec<Vec<Vec<Bit>>>,
    brim: Vec<Vec<Vec<Bit>>>,
    /// The last row within the pen, over the whole width: the pen itself has its corners cut.
    heel: Vec<Vec<Bit>>,
}

fn lists(wide: i32) -> &'static Lists {
    static ALL: OnceLock<Vec<Lists>> = OnceLock::new();
    let all = ALL.get_or_init(|| (1..=WIDEST as i32).map(make).collect());
    &all[(wide - 1).clamp(0, WIDEST as i32 - 1) as usize]
}

fn make(wide: i32) -> Lists {
    // The hull of the pen at both ends has the same eight sides, as it is moved along one of them.
    let hull = |by: (i32, i32)| {
        gather(WIDEST as i32 + 2, |mx, my| {
            Dir8::ALL.iter().all(|k| {
                let far = reach(wide, *k) + dot(by.0, by.1, *k).max(0);
                dot(mx, my, *k) < 6 * far
            })
        })
    };
    let row = |d: Dir8, more: i32, u: i32| {
        let (right, left) = (d.turn(2), d.turn(-2));
        let from = reach(wide, d) + u;
        gather(ROWS as i32 + 6, |mx, my| {
            let along = dot(mx, my, d);
            (6 * from..6 * (from + 1)).contains(&along)
                && dot(mx, my, right) < 6 * (reach(wide, right) + more)
                && dot(mx, my, left) < 6 * (reach(wide, left) + more)
        })
    };
    let rows = |d: Dir8, more: i32| (0..ROWS as i32).map(|u| row(d, more, u)).collect();
    Lists {
        dot: hull((0, 0)),
        step: Dir8::ALL.iter().map(|d| hull(d.delta())).collect(),
        rows: Dir8::ALL.iter().map(|d| rows(*d, 0)).collect(),
        brim: Dir8::ALL.iter().map(|d| rows(*d, 1)).collect(),
        heel: Dir8::ALL.iter().map(|d| row(*d, 0, -1)).collect(),
    }
}

pub fn spot(wide: i32) -> &'static [Bit] {
    &lists(wide).dot
}

pub fn step(wide: i32, d: Dir8) -> &'static [Bit] {
    &lists(wide).step[d as usize]
}

pub fn row(wide: i32, d: Dir8, u: usize) -> &'static [Bit] {
    &lists(wide).rows[d as usize][u]
}

pub fn heel(wide: i32, d: Dir8) -> &'static [Bit] {
    &lists(wide).heel[d as usize]
}

pub fn brim(wide: i32, d: Dir8, u: usize) -> &'static [Bit] {
    &lists(wide).brim[d as usize][u]
}

/// The way from one corner to one in a straight line from it.
pub fn toward(a: Point, b: Point) -> Dir8 {
    let d = ((b.x - a.x).signum(), (b.y - a.y).signum());
    Dir8::ALL
        .into_iter()
        .find(|e| e.delta() == d)
        .unwrap_or(Dir8::S)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(bits: &[Bit]) -> u32 {
        bits.iter().map(|b| b.2.count_ones()).sum()
    }

    #[test]
    fn a_straight_way_is_whole_tiles_wide() {
        for wide in 1..=WIDEST as i32 {
            for d in Dir8::ALL {
                for u in 0..4 {
                    // A tile has four triangles, a step across a diagonal row has two.
                    let want = if d.diagonal() {
                        2 * across(wide)
                    } else {
                        4 * wide
                    };
                    assert_eq!(size(row(wide, d, u)), want as u32, "{wide} {d:?} {u}");
                }
            }
        }
    }

    #[test]
    fn a_step_covers_both_its_ends() {
        for wide in 1..=WIDEST as i32 {
            for d in Dir8::ALL {
                let (dx, dy) = d.delta();
                let has = |x: i32, y: i32, m: u8| {
                    step(wide, d)
                        .iter()
                        .any(|b| (b.0, b.1) == (x, y) && b.2 & m == m)
                };
                for (x, y, m) in spot(wide) {
                    assert!(has(*x, *y, *m) && has(x + dx, y + dy, *m));
                }
            }
        }
    }
}
