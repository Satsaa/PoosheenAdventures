//! Town walls: the cheapest closed line around what is built. It goes straight up and down cliffs and through water,
//! where that runs through below arches with bars, and is closed but for the gates of streets. How high it stands on
//! the way is told by [`crate::rise`].

use crate::House;
use crate::rise::{PARTS, Rise, Under, rises};
use crate::work::{
    ALIEN, BUILT, DOCK, DOOR, GOAL, KEPT, PATH, PLOT, SPAN, SQUARE, STREET, THING, VEIL, WALLED,
    WAY, Work,
};
use content::hidden;
use content::{Ref, Shell, Stands, Thing};
use core_::{Building, Form, Placed, Stand};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Tiles between what is built and the wall, at least.
const ROOM: i32 = 2;
/// How far beyond that it may go around something.
const FAR: i32 = 14;
/// How far the foot of a wall comes up over a small rise, or goes down into a dip, in sixteenths of a tile.
const LIFT: i8 = PARTS as i8 / 2;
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
    /// The world keeps it free, or a wall there would hide what has to be seen: there would be a hole in it.
    Kept,
}

impl Lies {
    const fn price(self) -> Option<f32> {
        match self {
            Self::Shut => None,
            Self::Ground => Some(1.0),
            Self::Street => Some(3.0),
            // Straight over and on, rather than along it.
            Self::Cliff => Some(2.5),
            Self::Water => Some(1.6),
            Self::Kept => Some(12.0),
        }
    }
}

type Line = Vec<(i32, i32)>;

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
            let lies = self.lies(&core, walls.wall, wall_high);
            Some((self.ring(&core, &lies)?, lies))
        });
        let Some((line, lies)) = found else {
            return;
        };
        let line = self.climb(line, &lies, usize::from(walls.rise));
        let of = |(x, y): &(i32, i32)| (y * self.g.w + x) as usize;
        let ground = line.iter().filter(|p| lies[of(p)] == Lies::Ground).count();
        // Where hardly any land is there is nothing to build on.
        if ground < 10 {
            return;
        }
        let rises = self.rises(&line, usize::from(walls.rise));
        let stands = self.stands(&line, &rises, &lies);
        let first = self.houses.len();
        let before = self.reach();
        let seed = r.next_u64() as u32;
        self.towers(
            &line,
            &lies,
            &rises,
            &stands,
            (walls.tower, tower_high),
            seed,
        );
        // What is left between towers, as straight pieces.
        let mut left = vec![false; lies.len()];
        for (x, y) in &line {
            let i = (y * self.g.w + x) as usize;
            left[i] = lies[i] != Lies::Street && self.marks[i] & (BUILT | WALLED) == 0;
        }
        for i in 0..left.len() {
            if left[i] {
                self.marks[i] |= BUILT;
            }
        }
        self.posterns(&before, &lies, &mut left);
        for p in self.pieces(&left) {
            self.stand_up(walls.wall, p, 1, &stands, seed);
        }
        let mut all: Vec<Building> = (self.houses[first..].iter())
            .map(|h| h.building.clone())
            .collect();
        core_::join(&mut all);
        for (h, b) in self.houses[first..].iter_mut().zip(all) {
            h.building = b;
        }
        self.sum();
        self.walk();
    }

    /// What a tile of the line lies on.
    fn under(&self, x: i32, y: i32) -> Under {
        let cells = self.g.area.tile(self.world(x, y)).map(|t| t.cells);
        let cells = cells.unwrap_or_default();
        let cliff = |f| matches!(f, Form::Wall { .. } | Form::Fall { .. });
        if cells.iter().any(|c| cliff(c.form)) {
            Under::Cliff
        } else {
            Under::Tier(cells[0].level)
        }
    }

    fn rises(&self, line: &[(i32, i32)], long: usize) -> Vec<Rise> {
        let under: Vec<Under> = line.iter().map(|(x, y)| self.under(*x, *y)).collect();
        let mut out = rises(&under, long, LIFT);
        // A stair goes all the way up a cliff.
        let n = out.len();
        for k in (0..n).filter(|k| out[*k].steps).collect::<Vec<_>>() {
            for way in [1, n - 1] {
                let mut j = (k + way) % n;
                while under[j] == Under::Cliff && !out[j].steps {
                    out[j].steps = true;
                    j = (j + way) % n;
                }
            }
        }
        out
    }

    /// Where a row of the wall leads up a cliff at its side, the part up there goes on a tile further up the picture,
    /// as all does that is a tier higher.
    fn climb(&self, mut line: Line, lies: &[Lies], long: usize) -> Line {
        let mut k = 0;
        while k < line.len() {
            let rises = self.rises(&line, long);
            let n = line.len();
            if rises[k].steps && !rises[(k + n - 1) % n].steps {
                // The stretches before and after the stair.
                let end = (0..n).map(|j| (k + j) % n).find(|j| !rises[*j].steps);
                let end = end.unwrap_or(k);
                let before = (k + n - 1) % n;
                let ((_, a), (_, b)) = (line[before], line[end]);
                let (t, u) = (rises[before].tier, rises[end].tier);
                if a == b && t != u && end != k {
                    let (high, back) = if t > u { (before, true) } else { (end, false) };
                    let (low, forth) = if t > u { (end, false) } else { (before, true) };
                    // Rather the other way than onto ground the world keeps free, where holes would be cut.
                    let ways = [(high, back, -1), (low, forth, 1)];
                    let moved = [false, true].into_iter().find_map(|holes| {
                        ways.into_iter().find_map(|(from, back, by)| {
                            self.moved(&line, &rises, lies, (from, back, by), holes)
                        })
                    });
                    if let Some(l) = moved {
                        line = l;
                    }
                }
            }
            k += 1;
        }
        line
    }

    /// The line with a stretch of a row moved up or down by a tile: all of one tier from `from` on, back or forth.
    /// `holes` is whether it may come to lie on ground that is kept free.
    fn moved(
        &self,
        line: &Line,
        rises: &[Rise],
        lies: &[Lies],
        (from, back, by): (usize, bool, i32),
        holes: bool,
    ) -> Option<Line> {
        let n = line.len();
        let next = |k: usize| if back { (k + n - 1) % n } else { (k + 1) % n };
        let row = line[from].1;
        let mut on = vec![false; n];
        let mut k = from;
        while line[k].1 == row && !rises[k].steps && !on[k] {
            on[k] = true;
            k = next(k);
        }
        let of = |x: i32, y: i32| self.tile(x, y).map(|i| lies[i]);
        let mut out: Line = Vec::new();
        for k in 0..n {
            let (x, y) = line[k];
            let to = if on[k] { (x, y + by) } else { (x, y) };
            if on[k] {
                let (was, now) = (of(x, y)?, of(to.0, to.1)?);
                if now == Lies::Shut || (was == Lies::Street) != (now == Lies::Street) {
                    return None;
                }
            }
            if out.last() == Some(&to) {
                continue;
            }
            // Around the corner by the tile that is no part of the stretch.
            if let Some((a, b)) = out.last().copied()
                && (a - to.0).abs() + (b - to.1).abs() > 1
            {
                let p = Self::between((a, b), to, on[k])?;
                out.push(p);
            }
            out.push(to);
        }
        if out.last() == out.first() {
            out.pop();
        }
        let (a, b) = (*out.last()?, out[0]);
        if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 1 {
            out.push(Self::between(a, b, on[0])?);
        }
        let solid = |p: &(i32, i32)| {
            line.contains(p)
                || of(p.0, p.1).is_some_and(|l| match l {
                    Lies::Shut | Lies::Street => false,
                    Lies::Kept => holes,
                    _ => true,
                })
                || of(p.0, p.1 - by) == Some(Lies::Street) && of(p.0, p.1) == Some(Lies::Street)
        };
        let mut once = out.clone();
        once.sort_unstable();
        once.dedup();
        (once.len() == out.len() && out.iter().all(solid)).then_some(out)
    }

    /// The tile between two that touch at a corner, or that have one between them. `last` is whether the second is the
    /// one that was moved.
    fn between(a: (i32, i32), b: (i32, i32), last: bool) -> Option<(i32, i32)> {
        match ((a.0 - b.0).abs(), (a.1 - b.1).abs()) {
            (1, 1) if last => Some((a.0, b.1)),
            (1, 1) => Some((b.0, a.1)),
            (0, 2) => Some((a.0, i32::midpoint(a.1, b.1))),
            _ => None,
        }
    }

    /// How each tile of the line stands, by tile of the window.
    fn stands(&self, line: &[(i32, i32)], rises: &[Rise], lies: &[Lies]) -> Vec<Stand> {
        let n = line.len();
        let mut out = vec![Stand::default(); lies.len()];
        for (k, (x, y)) in line.iter().enumerate() {
            let i = (y * self.g.w + x) as usize;
            let up = match self.under(*x, *y) {
                Under::Tier(t) => t,
                Under::Cliff => rises[k].tier,
            };
            let steps = if rises[k].steps {
                let end = |way: usize| {
                    let mut j = k;
                    while rises[j].steps && (j + way) % n != k {
                        j = (j + way) % n;
                    }
                    (line[j].1, rises[j].tier)
                };
                let (a, b) = (end(1), end(n - 1));
                let (north, south) = if a.0 < b.0 { (a, b) } else { (b, a) };
                if a.0 == b.0 {
                    0
                } else {
                    (north.1 - south.1).signum()
                }
            } else {
                0
            };
            let tile = self.g.area.tile(self.world(*x, *y));
            let wet = tile
                .is_some_and(|t| (t.cells.iter()).all(|c| matches!(c.form, Form::Liquid { .. })));
            out[i] = Stand {
                up,
                foot: rises[k].foot,
                joins: 0,
                steps,
                arch: wet,
            };
        }
        out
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

    fn lies(&self, core: &[bool], wall: Ref<Shell>, high: i32) -> Vec<Lies> {
        let (w, h) = (self.g.w, self.g.h);
        let flat = vec![Stand::default(); core.len()];
        let kept = |x: i32, y: i32| {
            let one = || self.building(wall, [x, y, x + 1, y + 1], 1, &flat, 0);
            self.has(x, y, KEPT) || !self.shows(&one())
        };
        let of = |k: i32| self.lie(core, high, k);
        let free = |l: Lies| !matches!(l, Lies::Shut | Lies::Street);
        (0..w * h)
            .map(|k| match of(k) {
                l if free(l) && kept(k % w, k / w) => Lies::Kept,
                l => l,
            })
            .collect()
    }

    /// What a tile is for a wall, but for what the world wants of it.
    fn lie(&self, core: &[bool], high: i32, k: i32) -> Lies {
        let w = self.g.w;
        let (x, y, i) = (k % w, k / w, k as usize);
        let m = self.marks[i];
        if core[i] || m & ALIEN != 0 {
            return Lies::Shut;
        }
        let Some(t) = self.g.area.tile(self.world(x, y)) else {
            return Lies::Shut;
        };
        let of = |f: fn(Form) -> bool| t.cells.iter().any(|c| f(c.form));
        let bare = || {
            let taken = WAY | BUILT | PLOT | DOOR | VEIL | THING | DOCK | GOAL | SPAN;
            m & taken == 0 && self.unseen(x, y, 1, high)
        };
        if of(|f| matches!(f, Form::Fall { .. } | Form::Void)) {
            Lies::Shut
        } else if of(|f| matches!(f, Form::Wall { .. })) {
            if bare() { Lies::Cliff } else { Lies::Shut }
        } else if of(|f| matches!(f, Form::Liquid { .. })) {
            if bare() { Lies::Water } else { Lies::Shut }
        } else if self.g.free[i] != 15 {
            Lies::Shut
        } else if m & STREET != 0 && m & (PATH | SQUARE | DOOR | THING) == 0 {
            Lies::Street
        } else if self.has(x, y - 1, STREET) && m & (WAY | BUILT | PLOT | DOOR | THING) == 0 {
            // A wall right here would stand before the street: the gate is that much wider.
            Lies::Street
        } else if m & (WAY | BUILT | PLOT | DOOR | VEIL | THING) == 0 && self.unseen(x, y, 1, high)
        {
            Lies::Ground
        } else {
            Lies::Shut
        }
    }

    /// The cheapest closed line of tiles around the core.
    fn ring(&self, core: &[bool], lies: &[Lies]) -> Option<Line> {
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
        let mut best: Option<(f32, Line)> = None;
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
                        // Gates are straight, and stairs too where they can be.
                        Lies::Street => continue,
                        Lies::Cliff => 4.0 * TURN,
                        Lies::Water => 2.0 * TURN,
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

    /// Towers at corners, at both sides of gates, where the wall goes up at the side of a cliff, and now and then along
    /// the way.
    fn towers(
        &mut self,
        line: &[(i32, i32)],
        lies: &[Lies],
        rises: &[Rise],
        stands: &[Stand],
        (shell, high): (Ref<Shell>, i32),
        seed: u32,
    ) {
        let n = line.len();
        let mut since = TOWERS / 2;
        for k in 0..n {
            let at = |k: usize| line[k % n];
            let is = |k: usize| lies[(at(k).1 * self.g.w + at(k).0) as usize];
            since += 1;
            let (a, (x, y), b) = (at(k + n - 1), at(k), at(k + 1));
            // From one row up or down to the next.
            let c = at(k + 2);
            let jog = rises[k].steps && a.1 == y && b.0 == x && c.1 == b.1;
            if is(k) != Lies::Ground && !jog {
                continue;
            }
            let straight = (x - a.0, y - a.1) == (b.0 - x, b.1 - y);
            let gate = is(k + n - 1) == Lies::Street || is(k + 1) == Lies::Street;
            if !gate && !jog && since < if straight { TOWERS } else { 5 } {
                continue;
            }
            // Two by two, out from the wall where there is room for that.
            let mut spots = vec![(x, y), (x - 1, y), (x, y - 1), (x - 1, y - 1)];
            if jog {
                // Over both rows.
                spots.retain(|s| s.1 == y.min(b.1));
            }
            let free = spots.into_iter().find(|(a, b)| {
                let all = [(0, 0), (1, 0), (0, 1), (1, 1)];
                all.iter().all(|(dx, dy)| {
                    self.tile(a + dx, b + dy).is_some_and(|i| {
                        (self.g.free[i] == 15 || lies[i] == Lies::Cliff)
                            && self.marks[i]
                                & (WAY | BUILT | PLOT | DOOR | VEIL | THING | WALLED | KEPT)
                                == 0
                    })
                }) && self.unseen(*a, *b, 2, high)
                    && {
                        let b = self.building(shell, [*a, *b, a + 2, b + 2], 2, stands, seed);
                        self.spares(&b) && self.shows(&b)
                    }
            });
            if let Some((a, b)) = free {
                self.stand_up(shell, [a, b, a + 2, b + 2], 2, stands, seed);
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

    fn stand_up(
        &mut self,
        shell: Ref<Shell>,
        [x, y, x1, y1]: [i32; 4],
        floors: u8,
        stands: &[Stand],
        seed: u32,
    ) {
        let building = self.building(shell, [x, y, x1, y1], floors, stands, seed);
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
        stands: &[Stand],
        seed: u32,
    ) -> Building {
        let (bw, bh) = (x1 - x, y1 - y);
        // How its tiles stand: those of the line as told, others of a tower on their own ground, if that is level.
        let tiles = (y..y1).flat_map(|y| (x..x1).map(move |x| (x, y)));
        let told: Vec<Option<Stand>> = tiles
            .map(|(x, y)| {
                let i = self.tile(x, y)?;
                let own = Stand {
                    up: self.g.level[i],
                    ..Stand::default()
                };
                let line = stands[i] != Stand::default();
                (line || self.g.free[i] != 0).then_some(if line { stands[i] } else { own })
            })
            .collect();
        let level = told.iter().flatten().map(|s| s.up).min().unwrap_or(0);
        let other = Stand {
            up: level,
            ..Stand::default()
        };
        let mut stands: Vec<Stand> = told.iter().map(|s| s.unwrap_or(other)).collect();
        for s in &mut stands {
            s.up -= level;
        }
        let ruin = self.site.ruin;
        Building {
            shell: shell.index,
            at: self.world(x, y),
            w: bw as u8,
            h: bh as u8,
            cells: vec![15; (bw * bh) as usize],
            floors,
            doors: Vec::new(),
            level,
            family: self.family,
            // All of one make, but a ruin falls as it likes.
            seed: if ruin > 0 {
                seed ^ (x * 977 + y) as u32
            } else {
                seed
            },
            ruin,
            stands,
        }
    }

    /// Whether a wall or a tower hides nothing that has to be seen, nor a window or a door of a house.
    fn shows(&self, b: &Building) -> bool {
        let mut houses = self.houses.iter().filter(|h| h.purpose.is_some());
        !houses.any(|h| self.content.hides(b, &h.building))
            && self.g.held.clear.is_none_or(|clear| clear(b))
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
    fn posterns(&mut self, before: &[bool], lies: &[Lies], left: &mut [bool]) {
        for _ in 0..12 {
            let now = self.reach();
            let w = self.g.w;
            let lost = |i: usize| before[i] && !now[i] && self.marks[i] & BUILT == 0;
            let doors = (0..left.len())
                .filter(|i| left[*i] && matches!(lies[*i], Lies::Ground | Lies::Kept))
                .filter(|i| self.g.free[*i] == 15)
                .filter(|i| {
                    let (x, y) = (*i as i32 % w, *i as i32 / w);
                    let side = |k: usize| self.tile(x + WAYS[k].0, y + WAYS[k].1);
                    (0..4).any(|k| {
                        side(k).is_some_and(lost) && side((k + 2) % 4).is_some_and(|j| now[j])
                    })
                });
            // Rather where there is to be a hole anyway, and one with wall going straight on at both sides than one at a
            // corner or a tower.
            let bent = |i: &usize| {
                let (x, y) = (*i as i32 % w, *i as i32 / w);
                let on = |k: usize| {
                    let i = self.tile(x + WAYS[k].0, y + WAYS[k].1);
                    i.is_some_and(|i| left[i])
                };
                (lies[*i] != Lies::Kept, !(0..2).any(|k| on(k) && on(k + 2)))
            };
            let Some(i) = doors.min_by_key(bent) else {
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
