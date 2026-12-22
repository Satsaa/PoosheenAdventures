//! Lines along tile sides and diagonals: the cheapest one inside a corridor, where turning costs
//! something and never exceeds 45° at a corner. Rivers and borders are drawn with it.

use core_::{Dir8, Point};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Some corners near a line, numbered.
pub struct Corridor {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    number: Vec<u32>,
    pub points: Vec<Point>,
}

const NONE: u32 = u32::MAX;

impl Corridor {
    /// Every corner at most `radius` from `line` that `keep` allows.
    pub fn around(line: &[Point], radius: i32, keep: impl Fn(Point) -> bool) -> Self {
        let min = |f: fn(&Point) -> i32| line.iter().map(f).min().unwrap_or(0) - radius;
        let max = |f: fn(&Point) -> i32| line.iter().map(f).max().unwrap_or(0) + radius;
        let (x, y) = (min(|p| p.x), min(|p| p.y));
        let (w, h) = (max(|p| p.x) - x + 1, max(|p| p.y) - y + 1);
        let mut c = Self {
            x,
            y,
            w,
            h,
            number: vec![NONE; (w * h) as usize],
            points: Vec::new(),
        };
        for p in line {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let q = Point::new(p.x + dx, p.y + dy);
                    let k = ((q.y - y) * w + q.x - x) as usize;
                    if c.number[k] == NONE && keep(q) {
                        c.number[k] = c.points.len() as u32;
                        c.points.push(q);
                    }
                }
            }
        }
        c
    }

    fn number(&self, p: Point) -> Option<u32> {
        let (x, y) = (p.x - self.x, p.y - self.y);
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        Some(self.number[(y * self.w + x) as usize]).filter(|n| *n != NONE)
    }
}

pub struct Rules {
    /// Added for every 45° turned.
    pub turn: u32,
    /// Steps to go straight after a turn, at least 1.
    pub run: i32,
    /// Turns allowed at one corner, in eighths. 1 everywhere but in a last resort.
    pub most: i32,
}

/// The cheapest line from one of `starts` (with a heading, if it matters) to where `goal` says so.
/// `step` is the cost of the side or diagonal from a corner in a direction, if it may be used.
pub fn route(
    c: &Corridor,
    starts: &[(Point, Option<Dir8>)],
    rules: &Rules,
    step: impl Fn(Point, Dir8) -> Option<u32>,
    goal: impl Fn(Point, Dir8) -> bool,
) -> Option<Vec<Point>> {
    let mut cost = vec![u32::MAX; c.points.len() * 8];
    let mut from = vec![NONE; c.points.len() * 8];
    let mut open = BinaryHeap::new();
    for (p, d) in starts {
        let Some(n) = c.number(*p) else { continue };
        for e in Dir8::ALL {
            if d.is_none_or(|d| d == e) {
                let s = n * 8 + e as u32;
                cost[s as usize] = 0;
                open.push(Reverse((0u32, s)));
            }
        }
    }
    while let Some(Reverse((paid, s))) = open.pop() {
        if cost[s as usize] != paid {
            continue;
        }
        let (p, d) = (c.points[s as usize / 8], Dir8::ALL[s as usize % 8]);
        if from[s as usize] != NONE && goal(p, d) {
            let mut line = vec![p];
            let mut s = s;
            while from[s as usize] != NONE {
                let back = Dir8::ALL[s as usize % 8].opposite();
                s = from[s as usize];
                let to = c.points[s as usize / 8];
                let mut q = line[line.len() - 1];
                while q != to {
                    q = q.step(back);
                    line.push(q);
                }
            }
            line.reverse();
            return Some(line);
        }
        for t in -rules.most..=rules.most {
            let e = d.turn(t);
            let steps = if t == 0 { 1 } else { rules.run };
            let (mut q, mut sum) = (p, paid + rules.turn * t.unsigned_abs());
            let mut ok = true;
            for _ in 0..steps {
                match step(q, e) {
                    Some(v) if c.number(q.step(e)).is_some() => {
                        sum += v;
                        q = q.step(e);
                    }
                    _ => {
                        ok = false;
                        break;
                    }
                }
                if goal(q, e) {
                    break;
                }
            }
            if !ok {
                continue;
            }
            let next = c.number(q).unwrap_or(NONE) * 8 + e as u32;
            if sum < cost[next as usize] {
                cost[next as usize] = sum;
                from[next as usize] = s;
                open.push(Reverse((sum, next)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_few_and_gentle_turns() {
        let (a, b) = (Point::new(0, 0), Point::new(30, 12));
        let line: Vec<_> = (0..=30).map(|x| Point::new(x, x * 12 / 30)).collect();
        let c = Corridor::around(&line, 13, |_| true);
        let rules = Rules {
            turn: 40,
            run: 3,
            most: 1,
        };
        let cost = |_, d: Dir8| Some(if d.diagonal() { 14 } else { 10 });
        let l = route(&c, &[(a, None)], &rules, cost, |p, _| p == b).unwrap();
        assert_eq!((l[0], l[l.len() - 1], l.len()), (a, b, 31));
        let turns = l
            .windows(3)
            .filter(|w| (w[1].x - w[0].x, w[1].y - w[0].y) != (w[2].x - w[1].x, w[2].y - w[1].y))
            .count();
        assert_eq!(turns, 1);
    }
}
