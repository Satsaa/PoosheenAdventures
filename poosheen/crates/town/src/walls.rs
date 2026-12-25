//! Town walls: the cheapest closed line around what is built. Cliffs and open water are walls that stand
//! there already, so the line follows them where that serves. Streets lead out through gates, and streams
//! through bars.

use crate::House;
use crate::work::{ALIEN, BUILT, DOOR, PATH, PLOT, SQUARE, STREET, THING, VEIL, WALLED, WAY, Work};
use content::hidden;
use content::settle::Walls;
use content::{Ref, Shell, Stands, Thing};
use core_::{Building, Form, Placed, Rng};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Tiles between what is built and the wall, at least.
const ROOM: i32 = 2;
/// How far beyond that it may go around something.
const FAR: i32 = 14;
/// Longest stretch of water with bars, in tiles.
const BARS: usize = 6;
/// Tiles from one tower to the next, along a straight wall.
const TOWERS: usize = 15;
const TURN: f32 = 2.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lies {
    /// Nothing may run here.
    Shut,
    Ground,
    Street,
    Cliff,
    Water,
}

impl Lies {
    const fn price(self) -> Option<f32> {
        match self {
            Self::Shut => None,
            Self::Ground => Some(1.0),
            Self::Street => Some(3.0),
            Self::Cliff => Some(0.5),
            Self::Water => Some(0.7),
        }
    }
}

/// North, east, south, west.
const WAYS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl Work<'_> {
    pub fn fortify(&mut self) {
        let mut r = self.rng.fork("walls");
        let Some(walls) = self.kind.walls.filter(|w| r.chance(f64::from(w.likely))) else {
            return;
        };
        let high = |s: Ref<Shell>, wide: u8, floors: u8| {
            i32::from(hidden(&self.content.shells[s], wide, wide, floors))
        };
        let (wall_high, tower_high) = (high(walls.wall, 1, 1), high(walls.tower, 2, 2));
        // Around everything if that can be, or what lies far out stays outside, as suburbs do.
        let found = [1.9, 1.5, 1.2, 0.9].into_iter().find_map(|far| {
            let core = self.core_of(far * self.core)?;
            let lies = self.lies(&core, wall_high);
            Some((self.ring(&core, &lies)?, lies))
        });
        let Some((line, lies)) = found else {
            return;
        };
        let ground = line
            .iter()
            .filter(|(x, y)| lies[(y * self.g.w + x) as usize] == Lies::Ground)
            .count();
        // Where nature does it all there is nothing to build.
        if ground < 10 {
            return;
        }
        let before = self.reach();
        let seed = r.next_u64() as u32;
        self.towers(&line, &lies, walls.tower, tower_high, seed);
        // What is left between towers, as straight pieces.
        let mut left = vec![false; lies.len()];
        for (x, y) in &line {
            let i = (y * self.g.w + x) as usize;
            left[i] = lies[i] == Lies::Ground && self.marks[i] & (BUILT | WALLED) == 0;
        }
        for i in 0..left.len() {
            if left[i] {
                self.marks[i] |= BUILT;
            }
        }
        self.posterns(&before, &mut left);
        for p in self.pieces(&left) {
            self.stand_up(walls.wall, p, 1, seed);
        }
        self.bars(&line, &lies, walls, &mut r);
        self.sum();
        self.walk();
    }

    /// What the wall must go around: all that is built, with some room, and all between.
    fn core_of(&self, far: f32) -> Option<Vec<bool>> {
        let (w, h) = (self.g.w, self.g.h);
        let mut on = vec![false; (w * h) as usize];
        let mut any = false;
        for y in 0..h {
            for x in 0..w {
                let of = self.has(x, y, BUILT | PLOT | SQUARE | VEIL);
                if !of || self.out(x, y) >= far {
                    continue;
                }
                any = true;
                for b in -ROOM..=ROOM {
                    for a in -ROOM..=ROOM {
                        if let Some(i) = self.tile(x + a, y + b) {
                            on[i] = true;
                        }
                    }
                }
            }
        }
        if !any {
            return None;
        }
        let (x, y) = self.local(self.site.at);
        on[self.tile(x, y)?] = true;
        // No bays: from any tile of it to the next in its row or column all is inside.
        loop {
            let mut more = false;
            for (rows, long, step) in [(h, w, 1), (w, h, w)] {
                for k in 0..rows {
                    let at = |a: i32| (if step == 1 { k * w + a } else { a * w + k }) as usize;
                    let Some(from) = (0..long).find(|a| on[at(*a)]) else {
                        continue;
                    };
                    let to = (from..long).rfind(|a| on[at(*a)]).unwrap_or(from);
                    for a in from..to {
                        more |= !std::mem::replace(&mut on[at(a)], true);
                    }
                }
            }
            if !more {
                return Some(on);
            }
        }
    }

    fn lies(&self, core: &[bool], high: i32) -> Vec<Lies> {
        let (w, h) = (self.g.w, self.g.h);
        (0..w * h)
            .map(|k| {
                let (x, y, i) = (k % w, k / w, k as usize);
                let m = self.marks[i];
                if core[i] || m & ALIEN != 0 {
                    return Lies::Shut;
                }
                let Some(t) = self.g.area.tile(self.world(x, y)) else {
                    return Lies::Shut;
                };
                let of = |f: fn(Form) -> bool| t.cells.iter().any(|c| f(c.form));
                if of(|f| matches!(f, Form::Wall { .. } | Form::Fall { .. } | Form::Void)) {
                    Lies::Cliff
                } else if of(|f| matches!(f, Form::Liquid { .. })) {
                    Lies::Water
                } else if self.g.free[i] != 15 {
                    Lies::Shut
                } else if m & STREET != 0 && m & (PATH | SQUARE | DOOR | THING) == 0 {
                    Lies::Street
                } else if self.has(x, y - 1, STREET) && m & (WAY | BUILT | PLOT | DOOR | THING) == 0
                {
                    // A wall right here would stand before the street: the gate is that much wider.
                    Lies::Street
                } else if m & (WAY | BUILT | PLOT | DOOR | VEIL | THING) == 0
                    && self.unseen(x, y, 1, high)
                {
                    Lies::Ground
                } else {
                    Lies::Shut
                }
            })
            .collect()
    }

    /// The cheapest closed line of tiles around the core.
    fn ring(&self, core: &[bool], lies: &[Lies]) -> Option<Vec<(i32, i32)>> {
        let (w, h) = (self.g.w, self.g.h);
        let of = |i: usize| (i as i32 % w, i as i32 / w);
        let on = || (0..core.len()).filter(|i| core[*i]).map(of);
        let (x0, x1) = (on().map(|p| p.0).min()?, on().map(|p| p.0).max()?);
        let (y0, y1) = (on().map(|p| p.1).min()?, on().map(|p| p.1).max()?);
        let around = 2.0 * (x1 - x0 + y1 - y0 + 8) as f32;
        let (x0, y0) = ((x0 - FAR).max(0), (y0 - FAR).max(0));
        let (x1, y1) = ((x1 + FAR + 1).min(w), (y1 + FAR + 1).min(h));
        // A line goes around if it crosses a ray from the middle once, or an odd number of times.
        let (cx, cy) = self.local(self.site.at);
        let edge = (cx..w).rfind(|x| core[(cy * w + x) as usize])? + 1;
        let (bw, bh) = (x1 - x0, y1 - y0);
        let state = |x: i32, y: i32, d: usize, odd: usize| {
            (((y - y0) * bw + x - x0) * 8) as usize + 2 * d + odd
        };
        let mut best: Option<(f32, Vec<(i32, i32)>)> = None;
        let mut cost = vec![f32::MAX; (bw * bh * 8) as usize];
        let mut from = vec![u32::MAX; cost.len()];
        for x in (edge..x1.min(edge + 12)).step_by(3) {
            if matches!(lies[(cy * w + x) as usize], Lies::Shut) {
                continue;
            }
            // Never longer than it is worth.
            let most = best.as_ref().map_or(1.6 * around, |b| b.0);
            cost.fill(f32::MAX);
            let mut heap = BinaryHeap::new();
            let (start, goal) = (state(x, cy, 0, 0), state(x, cy, 0, 1));
            cost[start] = 0.0;
            heap.push(Reverse((0u32, start as u32)));
            while let Some(Reverse((c, s))) = heap.pop() {
                let s = s as usize;
                let so_far = cost[s];
                if (so_far * 64.0) as u32 != c {
                    continue;
                }
                if s == goal || so_far >= most {
                    break;
                }
                let (k, d, odd) = ((s / 8) as i32, s % 8 / 2, s % 2);
                let (px, py) = (x0 + k % bw, y0 + k / bw);
                let here = lies[(py * w + px) as usize];
                for turn in [0, 1, 3] {
                    let to = (d + turn) % 4;
                    let (nx, ny) = (px + WAYS[to].0, py + WAYS[to].1);
                    if nx < x0 || ny < y0 || nx >= x1 || ny >= y1 {
                        continue;
                    }
                    let Some(price) = lies[(ny * w + nx) as usize].price() else {
                        continue;
                    };
                    let bend = match here {
                        _ if turn == 0 => 0.0,
                        Lies::Cliff => 0.0,
                        Lies::Water => 0.4,
                        // Gates are straight.
                        Lies::Street => 4.0 * TURN,
                        _ => TURN,
                    };
                    let crosses = nx > cx && py.min(ny) == cy - 1 && py != ny;
                    let n = state(nx, ny, to, odd ^ usize::from(crosses));
                    let c = so_far + price + bend;
                    if c < cost[n] {
                        cost[n] = c;
                        from[n] = s as u32;
                        heap.push(Reverse(((c * 64.0) as u32, n as u32)));
                    }
                }
            }
            if cost[goal] < most {
                let mut line = Vec::new();
                let mut s = goal;
                while s != start {
                    let k = (s / 8) as i32;
                    line.push((x0 + k % bw, y0 + k / bw));
                    s = from[s] as usize;
                }
                best = Some((cost[goal], line));
            }
        }
        best.map(|b| b.1)
    }

    /// Towers at corners, at both sides of gates, and now and then along the way.
    fn towers(
        &mut self,
        line: &[(i32, i32)],
        lies: &[Lies],
        shell: Ref<Shell>,
        high: i32,
        seed: u32,
    ) {
        let n = line.len();
        let mut since = TOWERS / 2;
        for k in 0..n {
            let at = |k: usize| line[k % n];
            let is = |k: usize| lies[(at(k).1 * self.g.w + at(k).0) as usize];
            since += 1;
            if is(k) != Lies::Ground {
                continue;
            }
            let (a, (x, y), b) = (at(k + n - 1), at(k), at(k + 1));
            let straight = (x - a.0, y - a.1) == (b.0 - x, b.1 - y);
            let gate = is(k + n - 1) == Lies::Street || is(k + 1) == Lies::Street;
            if !gate && since < if straight { TOWERS } else { 5 } {
                continue;
            }
            // Two by two, out from the wall where there is room for that.
            let spots = [(x, y), (x - 1, y), (x, y - 1), (x - 1, y - 1)];
            let free = spots.into_iter().find(|(a, b)| {
                let all = [(0, 0), (1, 0), (0, 1), (1, 1)];
                all.iter().all(|(dx, dy)| {
                    self.tile(a + dx, b + dy).is_some_and(|i| {
                        self.g.free[i] == 15
                            && self.marks[i] & (WAY | BUILT | PLOT | DOOR | VEIL | THING | WALLED)
                                == 0
                    })
                }) && self.unseen(*a, *b, 2, high)
                    && self.spares(&self.building(shell, [*a, *b, a + 2, b + 2], 2, seed))
            });
            if let Some((a, b)) = free {
                self.stand_up(shell, [a, b, a + 2, b + 2], 2, seed);
                since = 0;
            }
        }
    }

    /// Straight pieces that cover some tiles: the long ones along rows first.
    fn pieces(&self, left: &[bool]) -> Vec<[i32; 4]> {
        // Pictures of buildings are made whole, so a long wall is several.
        const LONG: i32 = 24;
        let (w, h) = (self.g.w, self.g.h);
        let mut left = left.to_vec();
        let mut out = Vec::new();
        for (least, dx, dy) in [(3, 1, 0), (1, 0, 1)] {
            for y in 0..h {
                for x in 0..w {
                    let at = |k: i32| {
                        self.tile(x + k * dx, y + k * dy)
                            .filter(|i| left[*i] && k < LONG)
                    };
                    let on: Vec<usize> = (0..).map_while(at).collect();
                    let n = on.len() as i32;
                    if n >= least {
                        out.push([x, y, x + (n - 1) * dx + 1, y + (n - 1) * dy + 1]);
                        on.into_iter().for_each(|i| left[i] = false);
                    }
                }
            }
        }
        out
    }

    fn stand_up(&mut self, shell: Ref<Shell>, [x, y, x1, y1]: [i32; 4], floors: u8, seed: u32) {
        let building = self.building(shell, [x, y, x1, y1], floors, seed);
        self.mark([x, y, x1, y1], BUILT | WALLED);
        self.houses.push(House {
            building,
            purpose: None,
            fronts: Vec::new(),
        });
    }

    fn building(
        &self,
        shell: Ref<Shell>,
        [x, y, x1, y1]: [i32; 4],
        floors: u8,
        seed: u32,
    ) -> Building {
        let (bw, bh) = (x1 - x, y1 - y);
        let ruin = self.site.ruin;
        Building {
            shell: shell.index,
            at: self.world(x, y),
            w: bw as u8,
            h: bh as u8,
            cells: vec![15; (bw * bh) as usize],
            floors,
            doors: Vec::new(),
            level: self.tile(x, y).map_or(0, |i| self.g.level[i]),
            family: self.family,
            // All of one make, but a ruin falls as it likes.
            seed: if ruin > 0 {
                seed ^ (x * 977 + y) as u32
            } else {
                seed
            },
            ruin,
        }
    }

    /// Whether what grows in the gardens, which are there before the walls, may stand as near to a building as it
    /// does. Fences may stand anywhere.
    fn spares(&self, b: &Building) -> bool {
        let most = self.content.bounds(b);
        let fence = |t: &Placed| {
            self.lots.iter().any(|l| {
                let border = &self.content.plots[l.plot].border;
                border.iter().any(|b| b.0.index == t.thing)
                    && (0..i32::from(l.w)).contains(&(t.at.x - l.at.x))
                    && (0..i32::from(l.h)).contains(&(t.at.y - l.at.y))
            })
        };
        self.things.iter().all(|t| {
            let kind: Ref<Thing> = Ref::new(t.thing);
            let thing = &self.content.things[kind];
            let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
            let (rise, foot) = (self.content.rise(kind), t.at.y + h - 1);
            let hidden = most.iter().any(|(p, high)| {
                p.y == foot && (t.at.x..t.at.x + w).contains(&p.x) && rise > *high
            });
            !hidden || thing.stands == Stands::Wall || fence(t)
        })
    }

    /// Bars where the wall goes on at the other side of a stream.
    fn bars(&mut self, line: &[(i32, i32)], lies: &[Lies], walls: Walls, r: &mut Rng) {
        let n = line.len();
        let at = |k: usize| (line[k % n].1 * self.g.w + line[k % n].0) as usize;
        let mut on: Vec<usize> = Vec::new();
        for k in 0..n {
            if lies[at(k)] == Lies::Water || lies[at(k + 1)] != Lies::Water {
                continue;
            }
            let run = (1..n)
                .take_while(|j| lies[at(k + j)] == Lies::Water)
                .count();
            let built = |k: usize| self.marks[at(k)] & (BUILT | WALLED) != 0;
            if run <= BARS && built(k) && built(k + run + 1) {
                on.extend((1..=run).map(|j| at(k + j)));
            }
        }
        for i in on {
            // Bars rust away before stones fall.
            let gone = r.chance(f64::from(self.site.ruin) / 60.0);
            if gone || self.marks[i] & (WAY | THING) != 0 {
                continue;
            }
            self.marks[i] |= THING;
            let p = self.g.point(i);
            let level = self.g.area.tile(p).map_or(0, |t| t.cells[0].level);
            self.things
                .push(crate::dress::placed(walls.water, p, level, r.next_u64()));
        }
    }

    /// Tiles one gets to from the streets or from beyond the window.
    fn reach(&self) -> Vec<bool> {
        self.flood(|i, x, y| {
            let rim = x == 0 || y == 0 || x == self.g.w - 1 || y == self.g.h - 1;
            let alien = WAYS.iter().any(|(dx, dy)| self.has(x + dx, y + dy, ALIEN));
            rim || alien || self.marks[i] & STREET != 0
        })
    }

    fn flood(&self, from: impl Fn(usize, i32, i32) -> bool) -> Vec<bool> {
        let w = self.g.w;
        let open = |i: usize| self.g.free[i] == 15 && self.marks[i] & BUILT == 0;
        let mut seen: Vec<bool> = (0..self.marks.len())
            .map(|i| open(i) && from(i, i as i32 % w, i as i32 / w))
            .collect();
        let mut stack: Vec<usize> = (0..seen.len()).filter(|i| seen[*i]).collect();
        while let Some(i) = stack.pop() {
            let (x, y) = (i as i32 % w, i as i32 / w);
            for (dx, dy) in WAYS {
                if let Some(j) = self.tile(x + dx, y + dy)
                    && open(j)
                    && self.g.level[j] == self.g.level[i]
                    && !std::mem::replace(&mut seen[j], true)
                {
                    stack.push(j);
                }
            }
        }
        seen
    }

    /// Ground that the wall would shut in between itself and a cliff gets a little gate.
    fn posterns(&mut self, before: &[bool], left: &mut [bool]) {
        for _ in 0..12 {
            let now = self.reach();
            let w = self.g.w;
            let lost = |i: usize| before[i] && !now[i] && self.marks[i] & BUILT == 0;
            let door = (0..left.len()).filter(|i| left[*i]).find(|i| {
                let (x, y) = (*i as i32 % w, *i as i32 / w);
                let side = |k: usize| self.tile(x + WAYS[k].0, y + WAYS[k].1);
                (0..4)
                    .any(|k| side(k).is_some_and(lost) && side((k + 2) % 4).is_some_and(|j| now[j]))
            });
            let Some(i) = door else {
                return;
            };
            left[i] = false;
            self.marks[i] &= !BUILT;
        }
    }

    /// Whether something as high as this hides no door and no way that runs along behind it.
    fn unseen(&self, x: i32, y: i32, wide: i32, high: i32) -> bool {
        let over = |rows: i32, all: bool, mark: u16| {
            (y - rows..y).any(|y| {
                let mut on = (x..x + wide).map(|x| self.has(x, y, mark));
                if all { on.all(|b| b) } else { on.any(|b| b) }
            })
        };
        // The topmost row is hidden by half at most, which does not matter for something as broad as a street.
        !over(high, false, DOOR | PATH) && !over(high - 1, true, STREET | SQUARE)
    }
}
