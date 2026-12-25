//! The cheapest way for a road over a stretch of ground.

use crate::ground::{Ground, Leap, Over, side_by_side};
use crate::pen;
use core_::{Dir8, Point};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// What a way costs. A step along a tile side over open ground is 1.
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    pub wide: i32,
    /// For each eighth of a turn.
    pub turn: f32,
    /// For each tier of stairs.
    pub tier: f32,
    /// For a bridge, for each tile of it, and for each that lies over dry ground: one that crosses a stream aslant
    /// is far too large for it.
    pub bridge: (f32, f32, f32),
    /// Longest bridge, in tiles.
    pub longest: i32,
    /// Share of the price of a leap where there is one already.
    pub known: f32,
    /// Give up beyond this.
    pub most: f32,
}

/// A line over tile corners, a step or a leap from each to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub at: Vec<Point>,
    /// By the corner they start from, in order.
    pub leaps: Vec<(u32, Leap)>,
}

impl Line {
    pub fn leap(&self, i: usize) -> Option<&Leap> {
        self.leaps
            .binary_search_by_key(&(i as u32), |l| l.0)
            .ok()
            .map(|k| &self.leaps[k].1)
    }

    /// What of it lies between two of its corners.
    pub fn part(&self, from: usize, to: usize) -> Self {
        let within = |l: &&(u32, Leap)| (from..to).contains(&(l.0 as usize));
        let leaps = self.leaps.iter().filter(within);
        Self {
            at: self.at[from..=to].to_vec(),
            leaps: leaps.map(|l| (l.0 - from as u32, l.1)).collect(),
        }
    }

    /// Whether it runs straight on over the ground from one corner to another.
    pub fn straight(&self, from: usize, to: usize) -> bool {
        let way = |i: usize| pen::toward(self.at[i], self.at[i + 1]);
        (from..to).all(|i| self.leap(i).is_none() && way(i) == way(from))
    }

    /// Whether it goes over something and right beside that back again, only to get around what stands in its way.
    pub fn returns(&self) -> bool {
        let leaps = || self.leaps.iter().map(|l| &l.1);
        let new = |a: &Leap, b: &Leap| a.known.is_none() || b.known.is_none();
        (leaps().enumerate())
            .any(|(i, a)| leaps().skip(i + 1).any(|b| new(a, b) && side_by_side(a, b)))
    }

    /// Every tile a way along it touches, also between the ends of a leap, some more than once.
    pub fn covers(&self, wide: &[i32]) -> Vec<Point> {
        let mut out = Vec::new();
        let mut put = |p: Point, bits: &[pen::Bit]| {
            out.extend(bits.iter().map(|(x, y, _)| Point::new(p.x + x, p.y + y)));
        };
        if let (Some(p), Some(w)) = (self.at.first(), wide.first()) {
            put(*p, pen::spot(*w));
        }
        for (p, w) in self.at.windows(2).zip(wide.windows(2)) {
            let d = pen::toward(p[0], p[1]);
            let mut at = p[0];
            while at != p[1] {
                put(at, pen::step(w[0].max(w[1]), d));
                at = at.step(d);
            }
        }
        out
    }
}

/// Memory of a search, kept to be used again.
#[derive(Default)]
pub struct Search {
    cost: Vec<f32>,
    from: Vec<u32>,
    way: Vec<u8>,
    level: Vec<i8>,
    seen: Vec<u32>,
    now: u32,
    heap: BinaryHeap<Reverse<(u32, u32)>>,
    /// How many corners the last search went through.
    pub went: usize,
}

const NONE: u8 = 8;

impl Search {
    /// The cheapest line between corners of the ground, with a price for each step onto a corner. `near` is
    /// the least such price there can be, for steering.
    pub fn find(
        &mut self,
        g: &Ground,
        p: &Prices,
        from: Point,
        to: Point,
        near: f32,
        price: impl Fn(usize) -> f32,
    ) -> Option<Line> {
        let n = (g.w * g.h) as usize;
        if self.cost.len() != n {
            *self = Self {
                cost: vec![0.0; n],
                from: vec![0; n],
                way: vec![NONE; n],
                level: vec![0; n],
                seen: vec![0; n],
                ..Self::default()
            };
        }
        self.now += 1;
        self.heap.clear();
        self.went = 0;
        let (start, goal) = (g.index(from)?, g.index(to)?);
        let left = |q: Point| {
            let (x, y) = ((q.x - to.x).abs() as f32, (q.y - to.y).abs() as f32);
            near * (x.max(y) + 0.414 * x.min(y))
        };
        let key = |c: f32| (c * 64.0) as u32;
        self.level[start] = g.fits(from, p.wide)?;
        g.fits(to, p.wide)?;
        self.cost[start] = 0.0;
        self.way[start] = NONE;
        self.from[start] = start as u32;
        self.seen[start] = 2 * self.now;
        self.heap.push(Reverse((key(left(from)), start as u32)));
        // Two marks for each search: touched, and done.
        while let Some(Reverse((_, i))) = self.heap.pop() {
            let i = i as usize;
            if self.seen[i] == 2 * self.now + 1 {
                continue;
            }
            self.seen[i] = 2 * self.now + 1;
            self.went += 1;
            if i == goal {
                return Some(self.trace(g, p, start, goal));
            }
            let (at, level, cost) = (g.point(i), self.level[i], self.cost[i]);
            if cost > p.most {
                return None;
            }
            for d in Dir8::ALL {
                let turned = if self.way[i] == NONE {
                    0
                } else {
                    d.apart(Dir8::ALL[self.way[i] as usize])
                };
                if turned > 2 {
                    continue;
                }
                let turn = p.turn * f32::from(turned * turned);
                let next = at.step(d);
                let (q, l, c) = if g.step(at, d, p.wide, level) {
                    let Some(j) = g.index(next) else { continue };
                    let long = if d.diagonal() { 1.414 } else { 1.0 };
                    (j, level, long * price(j))
                } else if (turned <= 1 || self.may_turn(g, p, i, d))
                    && let Some(leap) = g.leap(at, d, p.wide, level, p.longest)
                    && let Some(j) = g.index(leap.to)
                {
                    let c = match leap.over {
                        Over::Wall => {
                            p.tier * f32::from((leap.levels.1 - leap.levels.0).unsigned_abs())
                        }
                        Over::Water => {
                            p.bridge.0
                                + p.bridge.1 * leap.strip.length()
                                + p.bridge.2 * g.dry(&leap.strip)
                        }
                    };
                    let c = if leap.known.is_some() {
                        // Best through its middle.
                        c * p.known + 1.5 * leap.aside as f32
                    } else {
                        c
                    };
                    (j, leap.levels.1, c)
                } else {
                    continue;
                };
                let total = cost + c + turn;
                if self.seen[q] == 2 * self.now + 1
                    || self.seen[q] == 2 * self.now && self.cost[q] <= total
                {
                    continue;
                }
                self.seen[q] = 2 * self.now;
                self.cost[q] = total;
                self.from[q] = i as u32;
                self.way[q] = d as u8;
                self.level[q] = l;
                self.heap
                    .push(Reverse((key(total + left(g.point(q))), q as u32)));
            }
        }
        None
    }

    /// Whether a way that comes along the foot or the brink of something may turn there and go straight over it, at a
    /// right angle: only from the ground, and where it has room before the stairs or the bridge to come round. Each
    /// corner is reached in one way only, so without this none could go up a cliff that it runs along.
    fn may_turn(&self, g: &Ground, p: &Prices, i: usize, d: Dir8) -> bool {
        let at = g.point(i);
        let came = Dir8::ALL[self.way[i] as usize];
        g.point(self.from[i] as usize).step(came) == at
            && g.step(at, d.opposite(), p.wide, self.level[i])
    }

    /// Corners the last search has been to.
    pub fn been(&self, i: usize) -> bool {
        self.seen[i] == 2 * self.now + 1
    }

    fn trace(&self, g: &Ground, p: &Prices, start: usize, goal: usize) -> Line {
        let mut back = vec![goal];
        let mut i = goal;
        while i != start {
            i = self.from[i] as usize;
            back.push(i);
        }
        back.reverse();
        let mut line = Line::default();
        for (n, i) in back.iter().enumerate() {
            let at = g.point(*i);
            line.at.push(at);
            if let Some(j) = back.get(n + 1) {
                let d = Dir8::ALL[self.way[*j] as usize];
                if at.step(d) != g.point(*j) || !g.step(at, d, p.wide, self.level[*i]) {
                    line.leaps.extend(
                        g.over(at, d, p.wide, self.level[*i], p.longest)
                            .map(|l| (n as u32, l)),
                    );
                }
            }
        }
        line
    }
}
