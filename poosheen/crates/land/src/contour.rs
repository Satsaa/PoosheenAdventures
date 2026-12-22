//! Outlines as chains of corners: following them, drawing them again with fewer turns, filling them.

use crate::{bits::Bits, par};
use core_::{Dir8, Point};

/// Every closed outline of a shape, corner by corner, the shape on the right.
pub fn loops(shape: &Bits) -> Vec<Vec<Point>> {
    let all = shape.outline();
    let mut left = all.clone();
    let mut out = Vec::new();
    for e in 0..8 {
        for start in left[e].points() {
            if !left[e].at(start) {
                continue;
            }
            let (mut p, mut d, mut path) = (start, e, Vec::new());
            while left[d].at(p) {
                left[d].unset(p.x, p.y);
                path.push(p);
                p = p.step(Dir8::ALL[d]);
                // Turn as far to the left as the outline allows: that keeps to the same side when
                // two outlines meet in a corner.
                let next = (1..8).map(|k| (d + 4 + 8 - k) % 8).find(|n| all[*n].at(p));
                // Coming from d + 4 going counter-clockwise the shape comes first, then its end.
                match next {
                    Some(n) => d = n,
                    None => break,
                }
            }
            out.push(path);
        }
    }
    out
}

/// The two ways from `a` to `b` with one straight and one diagonal stretch, as their middle corners.
pub fn elbows(a: Point, b: Point) -> [Point; 2] {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let n = dx.abs().min(dy.abs());
    let (sx, sy) = (dx.signum() * n, dy.signum() * n);
    [
        Point::new(a.x + sx, a.y + sy),
        Point::new(b.x - sx, b.y - sy),
    ]
}

fn off(p: Point, a: Point, b: Point) -> f32 {
    let (px, py) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 {
        ((px * dx + py * dy) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (px - t * dx, py - t * dy);
    ex * ex + ey * ey
}

/// The best elbow between two corners of a path that stays within `tolerance` of it.
fn chord(path: &[Point], tolerance: f32) -> Option<Point> {
    let (a, b) = (path[0], path[path.len() - 1]);
    let worst = |m: Point| {
        let mut worst = 0f32;
        for p in path {
            worst = worst.max(off(*p, a, m).min(off(*p, m, b)));
            if worst > tolerance * tolerance {
                return f32::MAX;
            }
        }
        worst
    };
    let [m, n] = elbows(a, b);
    let (e, f) = (worst(m), worst(n));
    if e.min(f) == f32::MAX {
        None
    } else {
        Some(if e <= f { m } else { n })
    }
}

/// A closed outline with long straight and diagonal stretches, at most `tolerance` tiles off.
pub fn simplify(ring: &[Point], tolerance: f32) -> Vec<Point> {
    let n = ring.len();
    if tolerance <= 0.0 || n < 12 {
        return ring.to_vec();
    }
    // Begin at an end of the shape: a corner that is one in any drawing of it.
    let first = (0..n)
        .min_by_key(|i| (ring[*i].y + ring[*i].x, ring[*i].y))
        .unwrap_or(0);
    let path: Vec<Point> = (0..=n).map(|i| ring[(first + i) % n]).collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < n {
        out.push(path[at]);
        // Not beyond a third of the ring, so that a ring stays one. Reach out doubling, then narrow down.
        let limit = (n / 3).max(4).min(n - at);
        let (mut good, mut via) = (1, path[at]);
        let mut bad = limit + 1;
        while bad - good > 1 {
            let try_ = if bad > limit {
                (2 * good).min(limit)
            } else {
                (good + bad) / 2
            };
            match chord(&path[at..=at + try_], tolerance) {
                Some(m) => (good, via) = (try_, m),
                None => bad = try_,
            }
            if good == limit {
                break;
            }
        }
        let good = at + good;
        if via != path[at] && via != path[good] {
            out.push(via);
        }
        at = good;
    }
    out
}

/// The corners inside or on closed chains whose links are straight or diagonal.
pub fn fill(w: usize, h: usize, chains: &[Vec<Point>]) -> Bits {
    let mut on = Bits::new(w, h);
    // Middle lines of the tile rows, and where the chains cross them, left to right.
    let mut crossings: Vec<(i32, i32)> = Vec::new();
    for c in chains {
        for (i, a) in c.iter().enumerate() {
            let b = c[(i + 1) % c.len()];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let n = dx.abs().max(dy.abs());
            for k in 0..n {
                let (sx, sy) = (dx.signum(), dy.signum());
                let p = Point::new(a.x + sx * k, a.y + sy * k);
                on.set(p.x, p.y);
                if sy != 0 {
                    crossings.push((p.y.min(p.y + sy), 2 * p.x + sx));
                }
            }
        }
    }
    crossings.sort_unstable();
    let mut k = 0;
    while k < crossings.len() {
        let y = crossings[k].0;
        let mut inside = false;
        while k < crossings.len() && crossings[k].0 == y {
            let (from, to) = (crossings[k].1, crossings.get(k + 1).filter(|n| n.0 == y));
            inside = !inside;
            if let (true, Some(to)) = (inside, to) {
                // The corners of the stretch above and below its middle line.
                for x in (from + 1).div_euclid(2)..=to.1.div_euclid(2) {
                    on.set(x, y);
                    on.set(x, y + 1);
                }
            }
            k += 1;
        }
    }
    on
}

/// Tiles inside a closed chain, negative when the shape is around it.
pub fn inside(ring: &[Point]) -> i32 {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<i32>()
        / 2
}

/// Fills holes of fewer than `most` tiles that lie in `room` completely.
pub fn mend(shape: &mut Bits, room: &Bits, most: i32) {
    for ring in loops(shape) {
        if !(-most..0).contains(&inside(&ring)) {
            continue;
        }
        let mut hole = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (i, p) in ring.iter().enumerate() {
            // The hole is on the left.
            let next = ring[(i + 1) % ring.len()];
            if let Some(d) = Dir8::ALL.into_iter().find(|d| p.step(*d) == next) {
                for q in [p.step(d.turn(7)), p.step(d.turn(6))] {
                    if !shape.at(q) && seen.insert(q) {
                        hole.push(q);
                    }
                }
            }
        }
        let mut i = 0;
        while i < hole.len() && hole.len() <= 2 * most as usize {
            for d in Dir8::CARDINAL {
                let q = hole[i].step(d);
                if !shape.at(q) && seen.insert(q) {
                    hole.push(q);
                }
            }
            i += 1;
        }
        if i == hole.len() && hole.iter().all(|p| room.at(*p)) {
            for p in hole {
                shape.set(p.x, p.y);
            }
        }
    }
}

/// The shape redrawn with fewer turns, at most `tolerance` tiles off. Holes of fewer than `least` tiles
/// are filled.
pub fn redraw(shape: &Bits, tolerance: f32, least: i32) -> Bits {
    let mut rings = loops(shape);
    rings.retain(|r| {
        let n = inside(r);
        n > 0 || -n >= least
    });
    let rings = par::map(rings.len(), |i| simplify(&rings[i], tolerance));
    fill(shape.w, shape.h, &rings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bits::Oct;

    #[test]
    fn filling_an_outline_gives_the_shape_back() {
        let s = Bits::from_fn(90, 80, |x, y| {
            let (dx, dy) = (x as i32 - 40, y as i32 - 40);
            let d = dx * dx + 2 * dy * dy;
            (90..1000).contains(&d)
        })
        .open(Oct { h: 1, v: 1, d: 1 });
        let l = loops(&s);
        assert_eq!(l.len(), 2);
        let back = fill(90, 80, &l);
        assert!(back == s, "{} {}", back.count(), s.count());
        let plain = redraw(&s, 1.5, 0);
        assert!(plain.sharp().count() < 20);
        let mut diff = plain.clone();
        diff.minus(&s);
        assert!(diff.count() * 5 < s.count());
    }
}
