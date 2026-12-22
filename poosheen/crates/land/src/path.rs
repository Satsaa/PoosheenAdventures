//! Lines along tile sides and diagonals: the cheapest one inside a corridor, where turning costs
//! something and never exceeds 45° at a corner. Rivers and borders are drawn with it.

use core_::{Dir8, Point};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Some corners near a line, numbered. Every row keeps only the stretch it needs, so long slanting
/// lines cost no more than straight ones.
pub struct Corridor {
    y: i32,
    /// First corner of each row, how many there are and where their numbers begin.
    rows: Vec<(i32, i32, usize)>,
    number: Vec<u32>,
    pub points: Vec<Point>,
}

const NONE: u32 = u32::MAX;

impl Corridor {
    /// Every corner at most `radius` from `line` that `keep` allows.
    pub fn around(line: &[Point], radius: i32, keep: impl Fn(Point) -> bool) -> Self {
        let y = line.iter().map(|p| p.y).min().unwrap_or(0) - radius;
        let end = line.iter().map(|p| p.y).max().unwrap_or(0) + radius;
        let mut spans = vec![(i32::MAX, i32::MIN); (end - y + 1) as usize];
        for p in line {
            for row in &mut spans[(p.y - radius - y) as usize..=(p.y + radius - y) as usize] {
                *row = (row.0.min(p.x - radius), row.1.max(p.x + radius));
            }
        }
        let mut n = 0;
        let rows: Vec<(i32, i32, usize)> = spans
            .iter()
            .map(|(a, b)| {
                let long = (b.saturating_sub(*a)).max(-1) + 1;
                n += long as usize;
                (*a, long, n - long as usize)
            })
            .collect();
        let mut c = Self {
            y,
            rows,
            number: vec![NONE; n],
            points: Vec::new(),
        };
        const SEEN: u32 = NONE - 1;
        let mut last: Option<Point> = None;
        for p in line {
            // Of a square one step on from the last only the front is new.
            let step = last.map(|l| (p.x - l.x, p.y - l.y));
            let near = step.is_some_and(|(x, y)| x.abs() <= 1 && y.abs() <= 1);
            last = Some(*p);
            for dy in -radius..=radius {
                let (sx, sy) = step.unwrap_or_default();
                let front = !near || sy != 0 && dy == sy * radius;
                let (from, to) = match (front, sx) {
                    (true, _) => (-radius, radius),
                    (false, 0) => continue,
                    (false, x) => (x * radius, x * radius),
                };
                for dx in from..=to {
                    let q = Point::new(p.x + dx, p.y + dy);
                    let (x0, _, at) = c.rows[(q.y - c.y) as usize];
                    let k = at + (q.x - x0) as usize;
                    if c.number[k] == NONE {
                        c.number[k] = SEEN;
                        if keep(q) {
                            c.number[k] = c.points.len() as u32;
                            c.points.push(q);
                        }
                    }
                }
            }
        }
        for n in c.number.iter_mut().filter(|n| **n == SEEN) {
            *n = NONE;
        }
        c
    }

    /// Whether one can get from one corner to another at all, without minding turns.
    pub fn joins(&self, a: Point, b: Point) -> bool {
        let (Some(a), Some(b)) = (self.number(a), self.number(b)) else {
            return false;
        };
        let mut seen = vec![false; self.points.len()];
        seen[a as usize] = true;
        let mut open = vec![a];
        while let Some(k) = open.pop() {
            if k == b {
                return true;
            }
            for d in Dir8::ALL {
                if let Some(n) = self.number(self.points[k as usize].step(d))
                    && !std::mem::replace(&mut seen[n as usize], true)
                {
                    open.push(n);
                }
            }
        }
        false
    }

    fn number(&self, p: Point) -> Option<u32> {
        let (x0, long, at) = *self.rows.get(usize::try_from(p.y - self.y).ok()?)?;
        let x = p.x.checked_sub(x0)?;
        if x < 0 || x >= long {
            return None;
        }
        Some(self.number[at + x as usize]).filter(|n| *n != NONE)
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
