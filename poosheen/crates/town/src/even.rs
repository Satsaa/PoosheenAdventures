//! Evens out what roads leave where they are laid on each other: notches in a slanted edge, and scraps of one ground
//! that show between others.

use crate::pen::Bit;
use core_::{Dir8, Point, Tri};
use std::collections::{BTreeMap, BTreeSet};

type Paint = (Point, u8, u16);

/// Tiles along a slanted edge up to which a gap is a notch, and not where the road is narrower.
const NOTCH: usize = 3;
/// Triangles, less than which are a scrap: one tile.
const SCRAP: usize = 4;

/// What lies there in the end, by triangle.
struct Top<'a> {
    of: BTreeMap<Point, [Option<u16>; 4]>,
    roads: &'a BTreeSet<u16>,
}

impl Top<'_> {
    fn lay(&mut self, paint: &[Paint]) {
        for (p, mask, m) in paint {
            let of = self.of.entry(*p).or_default();
            for t in Tri::ALL.into_iter().filter(|t| mask >> *t as u8 & 1 == 1) {
                of[t as usize] = Some(*m);
            }
        }
    }

    fn at(&self, p: Point, t: Tri) -> Option<u16> {
        self.of.get(&p)?[t as usize]
    }

    fn road(&self, p: Point, t: Tri) -> Option<u16> {
        self.at(p, t).filter(|m| self.roads.contains(m))
    }

    /// The triangles of a tile that are road.
    fn mask(&self, p: Point) -> u8 {
        let on = Tri::ALL.iter().filter(|t| self.road(p, **t).is_some());
        on.fold(0, |mask, t| mask | 1 << *t as u8)
    }
}

/// What to lay on top of all paint. `roads` are the grounds of roads, `level` tells how high open ground is, and
/// nothing new is laid where something has `stood` before.
pub fn even(
    paint: &[Paint],
    roads: &BTreeSet<u16>,
    level: impl Fn(Point, Tri) -> Option<i8>,
    stood: &BTreeSet<Point>,
) -> Vec<Paint> {
    let mut top = Top {
        of: BTreeMap::new(),
        roads,
    };
    top.lay(paint);
    let mut out = scraps(&top, &level);
    top.lay(&out);
    out.extend(notches(&top, &level, stood));
    out
}

/// Where a road reaches the end of stairs or a bridge with only a part of its width, it does so with all of it.
/// `ends` are the grounds right before them.
pub fn feet(
    paint: &[Paint],
    roads: &BTreeSet<u16>,
    level: impl Fn(Point, Tri) -> Option<i8>,
    ends: impl IntoIterator<Item = Vec<Bit>>,
) -> Vec<Paint> {
    let mut top = Top {
        of: BTreeMap::new(),
        roads,
    };
    top.lay(paint);
    let mut out = Vec::new();
    for end in ends {
        let mut most: BTreeMap<u16, usize> = BTreeMap::new();
        let mut open = Vec::new();
        for (x, y, mask) in end {
            let p = Point::new(x, y);
            for t in Tri::ALL.into_iter().filter(|t| mask >> *t as u8 & 1 == 1) {
                match top.road(p, t) {
                    Some(m) => *most.entry(m).or_default() += 1,
                    None if level(p, t).is_some() => open.push((p, 1 << t as u8)),
                    None => {}
                }
            }
        }
        if let Some((m, _)) = most.into_iter().max_by_key(|m| m.1) {
            out.extend(open.into_iter().map(|(p, mask)| (p, mask, m)));
        }
    }
    out
}

/// Makes scraps of one road's ground the same as what most of their edge touches.
fn scraps(top: &Top, level: &impl Fn(Point, Tri) -> Option<i8>) -> Vec<Paint> {
    let road = |(p, t): (Point, Tri)| top.road(p, t).filter(|_| level(p, t).is_some());
    let mut seen: BTreeSet<(Point, u8)> = BTreeSet::new();
    let mut out = Vec::new();
    for first in top.of.keys().flat_map(|p| Tri::ALL.map(|t| (*p, t))) {
        let Some(own) = road(first) else {
            continue;
        };
        if !seen.insert((first.0, first.1 as u8)) {
            continue;
        }
        let mut all = vec![first];
        let mut beside: BTreeMap<u16, usize> = BTreeMap::new();
        let mut n = 0;
        while n < all.len() {
            let (p, t) = all[n];
            n += 1;
            for q in t.neighbours(p) {
                match road(q) {
                    Some(m) if m == own => {
                        if seen.insert((q.0, q.1 as u8)) {
                            all.push(q);
                        }
                    }
                    Some(m) => *beside.entry(m).or_default() += 1,
                    None => {}
                }
            }
        }
        let most = beside.into_iter().max_by_key(|b| b.1);
        if all.len() < SCRAP
            && let Some((m, _)) = most
        {
            out.extend(all.into_iter().map(|(p, t)| (p, 1 << t as u8, m)));
        }
    }
    out
}

/// Fills short gaps between two parts of one slanted edge.
fn notches(
    top: &Top,
    level: &impl Fn(Point, Tri) -> Option<i8>,
    stood: &BTreeSet<Point>,
) -> Vec<Paint> {
    let mut out = Vec::new();
    for p in top.of.keys().copied() {
        // The road lies on this side of the edge, which cuts its tiles in half.
        for side in Dir8::ALL.into_iter().filter(|d| d.diagonal()) {
            let on = Tri::toward(side);
            let half = 1 << on[0] as u8 | 1 << on[1] as u8;
            let (Some(m), Some(high)) = (top.road(p, on[0]), level(p, on[0])) else {
                continue;
            };
            if top.mask(p) != half {
                continue;
            }
            let along = side.turn(2);
            let mut gap = Vec::new();
            let mut q = p.step(along);
            while gap.len() < NOTCH && top.mask(q) & half != half && top.mask(q) & !half == 0 {
                gap.push(q);
                q = q.step(along);
            }
            if gap.is_empty() || top.mask(q) != half {
                continue;
            }
            // The row of tiles right behind the edge, which would be whole.
            let row = || [p].into_iter().chain(gap.iter().copied());
            let behind: Vec<Point> = row().map(|q| q.step(side.turn(1))).collect();
            if behind.iter().any(|q| top.mask(*q) & half != half) {
                continue;
            }
            let fill: Vec<(Point, u8)> = (gap.iter().map(|q| (*q, half)))
                .chain(behind.iter().map(|q| (*q, 15)))
                .map(|(q, want)| (q, want & !top.mask(q)))
                .filter(|(_, mask)| *mask != 0)
                .collect();
            let open = |(q, mask): &(Point, u8)| {
                let mut new = Tri::ALL.iter().filter(|t| mask >> **t as u8 & 1 == 1);
                !stood.contains(q)
                    && new.all(|t| top.at(*q, *t).is_none() && level(*q, *t) == Some(high))
            };
            if fill.iter().all(open) {
                out.extend(fill.into_iter().map(|(q, mask)| (q, mask, m)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pen;

    const COBBLE: u16 = 3;
    const PLANKS: u16 = 5;

    /// A road from the upper left to the lower right.
    fn slanted() -> Vec<Paint> {
        let tiles = (0..12).flat_map(|y| (0..12).map(move |x| (x, y)));
        tiles
            .map(|(x, y)| {
                let on = Tri::ALL.into_iter().filter(|t| {
                    let (a, b) = pen::middle(x, y, *t);
                    (-18..0).contains(&(a - b))
                });
                let mask = on.fold(0, |mask, t| mask | 1 << t as u8);
                (Point::new(x, y), mask, COBBLE)
            })
            .filter(|p| p.1 != 0)
            .collect()
    }

    fn all(paint: &[Paint]) -> BTreeSet<(Point, u8, u16)> {
        let roads = BTreeSet::from([COBBLE, PLANKS]);
        let mut top = Top {
            of: BTreeMap::new(),
            roads: &roads,
        };
        top.lay(paint);
        let each = |p: &Point| Tri::ALL.map(|t| (*p, t as u8, top.at(*p, t)));
        let of = top.of.keys().flat_map(each);
        of.filter_map(|(p, t, m)| Some((p, t, m?))).collect()
    }

    fn mended(paint: &[Paint], wet: Option<Point>, stood: &[Point]) -> Vec<Paint> {
        let roads = BTreeSet::from([COBBLE, PLANKS]);
        let level = |p: Point, _: Tri| (Some(p) != wet).then_some(0);
        let more = even(paint, &roads, level, &stood.iter().copied().collect());
        paint.iter().copied().chain(more).collect()
    }

    /// The same with a notch of one tile at `at`, as deep as an edge can step back.
    fn notched(at: Point) -> Vec<Paint> {
        let behind = [at.step(Dir8::W), at.step(Dir8::S)];
        let mut paint = slanted();
        paint.retain(|p| p.0 != at);
        for p in paint.iter_mut().filter(|p| behind.contains(&p.0)) {
            p.1 &= 1 << Tri::S as u8 | 1 << Tri::W as u8;
        }
        paint
    }

    #[test]
    fn a_road_comes_to_stairs_over_their_whole_width() {
        let roads = BTreeSet::from([COBBLE, PLANKS]);
        let end = || (4..7).map(|x| (x, 3, 15)).collect::<Vec<Bit>>();
        let at = |x: i32| Point::new(x, 3);
        // The road's pen has its corners cut.
        let paint = [(at(4), 6, PLANKS), (at(5), 15, PLANKS), (at(6), 12, PLANKS)];
        let level = |p: Point, _: Tri| (p.x < 7).then_some(0);
        let all_of = |paint: &[Paint]| {
            let more = feet(paint, &roads, level, [end()]);
            let own = all(&paint.iter().copied().chain(more).collect::<Vec<_>>());
            own.iter().filter(|t| t.2 == PLANKS).count()
        };
        assert_eq!(all_of(&paint), 12);
        // No road, nothing to do.
        assert_eq!(all_of(&[]), 0);
    }

    #[test]
    fn a_slanted_edge_has_no_notches() {
        let (whole, at) = (slanted(), Point::new(5, 5));
        let paint = notched(at);
        assert_ne!(all(&paint), all(&whole));
        assert_eq!(all(&mended(&paint, None, &[])), all(&whole));
        // But for where there is water, or something stands.
        assert_eq!(all(&mended(&paint, Some(at), &[])), all(&paint));
        assert_eq!(all(&mended(&paint, None, &[at])), all(&paint));
    }

    #[test]
    fn whole_edges_and_square_corners_stay() {
        assert_eq!(mended(&slanted(), None, &[]), slanted());
        let bend: Vec<Paint> = (0..8)
            .flat_map(|y| (0..8).map(move |x| Point::new(x, y)))
            .filter(|p| p.x < 2 || p.y < 2)
            .map(|p| (p, 15, COBBLE))
            .collect();
        assert_eq!(mended(&bend, None, &[]), bend);
    }

    #[test]
    fn no_scrap_of_another_ground_shows() {
        let mut paint = slanted();
        paint.push((Point::new(4, 5), 1 << Tri::S as u8, PLANKS));
        assert_eq!(all(&mended(&paint, None, &[])), all(&slanted()));
        // A whole tile is there on purpose.
        paint.push((Point::new(4, 5), 15, PLANKS));
        assert_eq!(mended(&paint, None, &[]), paint);
    }
}
