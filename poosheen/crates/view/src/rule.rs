//! Lines to check the world by, over the finished picture and in any light: the sides of the tiles, and where walls
//! begin and end.

use crate::frame::{Dot, DotShape};
use core_::{Area, Point};
use std::collections::{HashMap, HashSet};
use tiles::outline::{Edge, Line, outlines};

/// Above all that stands.
const OVER: i32 = 8000;
/// Tiles along the side of what is worked out at once.
const PART: i32 = 8;

fn line(at: Point, long: u8, down: bool, color: [u8; 3], cover: f32) -> Dot {
    let half = i32::from(long / 2);
    // Its spot is its middle.
    let (at, shape) = if down {
        (Point::new(at.x, at.y + half), DotShape::Post(long))
    } else {
        (Point::new(at.x + half, at.y), DotShape::Row(long))
    };
    Dot {
        at,
        z: OVER,
        up: 0,
        color,
        cover,
        glow: 0.0,
        emits: 0.0,
        shape,
    }
}

/// The first pixels of each tile of an area, to the north and to the west, within a box of pixels.
pub fn grid(area: &Area, px: i32, from: Point, to: Point, out: &mut Vec<Dot>) {
    let (from, to) = (
        Point::new(from.x.max(0), from.y.max(0)),
        Point::new(to.x.min(area.w * px), to.y.min(area.h * px)),
    );
    let mut lines = |down: bool, side: (i32, i32), along: (i32, i32)| {
        let first = side.0.div_euclid(px) + i32::from(side.0.rem_euclid(px) > 0);
        for k in (first * px..side.1).step_by(px as usize) {
            for a in (along.0..along.1).step_by(255) {
                let long = (along.1 - a).min(255) as u8;
                let at = if down {
                    Point::new(k, a)
                } else {
                    Point::new(a, k)
                };
                out.push(line(at, long, down, [255; 3], 0.34));
            }
        }
    };
    lines(true, (from.x, to.x), (from.y, to.y));
    lines(false, (from.y, to.y), (from.x, to.x));
}

/// A line round some tiles, within all of them.
pub fn round(tiles: &HashSet<Point>, px: i32, color: [u8; 3], out: &mut Vec<Dot>) {
    let free = |x: i32, y: i32| !tiles.contains(&Point::new(x, y));
    let long = px as u8;
    for t in tiles {
        let at = |x: i32, y: i32| Point::new(t.x * px + x, t.y * px + y);
        for (open, spot, down) in [
            (free(t.x, t.y - 1), at(0, 0), false),
            (free(t.x, t.y + 1), at(0, px - 1), false),
            (free(t.x - 1, t.y), at(0, 0), true),
            (free(t.x + 1, t.y), at(px - 1, 0), true),
        ] {
            if open {
                out.push(line(spot, long, down, color, 1.0));
            }
        }
    }
}

/// The outlines of walls that have been looked at so far.
#[derive(Default)]
pub struct Walls {
    /// Which ground they are of.
    land: u64,
    parts: HashMap<Point, Vec<Line>>,
}

impl Walls {
    pub fn show(
        &mut self,
        (area, land): (&Area, u64),
        px: i32,
        (from, to): (Point, Point),
        out: &mut Vec<Dot>,
    ) {
        if self.land != land {
            self.parts.clear();
            self.land = land;
        }
        let part = |v: i32| v.div_euclid(PART * px);
        for y in part(from.y)..=part(to.y) {
            for x in part(from.x)..=part(to.x) {
                let all = self.parts.entry(Point::new(x, y)).or_insert_with(|| {
                    let a = Point::new(x * PART, y * PART);
                    outlines(area, px, a, Point::new(a.x + PART, a.y + PART))
                });
                out.extend(all.iter().map(|l| {
                    let (color, cover) = match l.edge {
                        Edge::Rim => ([255, 214, 70], 1.0),
                        Edge::Foot => ([70, 220, 255], 1.0),
                        Edge::Turn => ([255, 110, 200], 0.7),
                        Edge::House => ([120, 255, 120], 1.0),
                    };
                    line(l.at, l.long, l.down, color, cover)
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::AreaKind;

    #[test]
    fn a_grid_has_a_line_at_each_tile() {
        let area = Area::new("", AreaKind::Surface, 40, 40);
        for px in [16, 32] {
            let mut out = Vec::new();
            let (from, to) = (Point::new(-9, 5), Point::new(300, 500));
            grid(&area, px, from, to, &mut out);
            let mut seen = std::collections::BTreeSet::new();
            for d in &out {
                match d.shape {
                    DotShape::Row(n) => {
                        assert_eq!(d.at.y % px, 0);
                        let x = d.at.x - i32::from(n / 2);
                        seen.extend((x..x + i32::from(n)).map(|x| (x, d.at.y)));
                    }
                    DotShape::Post(n) => {
                        assert_eq!(d.at.x % px, 0);
                        let y = d.at.y - i32::from(n / 2);
                        seen.extend((y..y + i32::from(n)).map(|y| (d.at.x, y)));
                    }
                    _ => panic!("{:?}", d.shape),
                }
            }
            let all = (5..500).flat_map(|y| (0..300).map(move |x| (x, y)));
            let on: std::collections::BTreeSet<_> =
                all.filter(|(x, y)| x % px == 0 || y % px == 0).collect();
            assert!(seen == on, "{px}");
        }
    }
}
