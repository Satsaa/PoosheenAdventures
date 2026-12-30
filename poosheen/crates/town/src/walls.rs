//! Town walls: the cheapest closed line around what is built. It goes straight up and down cliffs and through water,
//! where that runs through below arches with bars, and is closed but for the gates of streets. How high it stands on
//! the way is told by [`crate::rise`].

use crate::House;
use crate::rise::{PARTS, rises};
use crate::work::{
    ALIEN, BUILT, DOCK, DOOR, GOAL, KEPT, PATH, PLOT, SPAN, SQUARE, STREET, THING, VEIL, WALLED,
    WAY, Work,
};
use content::hidden;
use content::settle::Walls;
use content::{Ref, Shell, Stands, Thing};
use core_::{Building, Form, Gate, Opening, Placed, Stand};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

/// Tiles between what is built and the wall, at least.
const ROOM: i32 = 2;
/// How far beyond that it may go around something.
const FAR: i32 = 14;
/// By how much a tile of water is dearer for each tile it is farther from land.
const DEEPER: f32 = 0.6;
/// Tiers a cliff may lead over at a time.
const TIERS: i32 = 7;
const TURN: f32 = 2.5;
/// How dear the line around a town may be for each tile that it would have at least. Broad water is, though no wall is
/// built there as a rule.
const DEAR: f32 = 4.0;
/// How many lines are looked at for one without a hole at a corner.
const TRIES: usize = 6;
/// How much of a tower there is over the walk that leads to it, at least, in tiles.
const DOORWAY: f32 = 0.95;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lies {
    /// Nothing may run here.
    Shut,
    Ground,
    Street,
    Cliff,
    Water,
    /// Water over which the wall does not go on: it ends at the shore.
    Lake,
    /// The world keeps it free, or a wall there would hide what has to be seen: there would be a hole in it.
    Kept,
}

impl Lies {
    const fn price(self) -> Option<f32> {
        match self {
            Self::Shut => None,
            Self::Ground => Some(1.0),
            // Across, and not along it: that is all one gate.
            Self::Street => Some(6.0),
            // Straight over and on, rather than along it.
            Self::Cliff => Some(2.5),
            Self::Water | Self::Lake => Some(1.6),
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
        let Some(mut walls) = self.kind.walls.filter(|w| r.chance(f64::from(w.likely))) else {
            return;
        };
        // A settlement favours its own construction and what is common in
        // similar places. Its chances of a breach or a water crossing stay local.
        let mut design = r.fork("masons");
        let choices: Vec<_> = self
            .content
            .settlements
            .iter()
            .filter_map(|(_, _, kind)| {
                let other = kind.walls?;
                let shared = kind.tags.iter().filter(|t| self.words.contains(t)).count();
                let local = other.wall == walls.wall;
                let fit = self.content.shells[other.wall]
                    .tags
                    .iter()
                    .any(|t| self.words.contains(t));
                let weight = 1.0
                    + shared as f64
                    + if local { 8.0 } else { 0.0 }
                    + if fit { 3.0 } else { 0.0 };
                Some((other, weight))
            })
            .collect();
        if let Some(i) = design.weighted(choices.iter().map(|(_, weight)| *weight)) {
            let chosen = choices[i].0;
            (walls.wall, walls.tower) = (chosen.wall, chosen.tower);
        }
        let high = |s: Ref<Shell>, wide: u8, floors: u8| {
            i32::from(hidden(&self.content.shells[s], wide, wide, floors))
        };
        let (wall_high, tower_high) = (high(walls.wall, 1, 1), high(walls.tower, 2, 2));
        // Around everything if that can be, or what lies far out stays outside, as suburbs do.
        let found = [1.9, 1.5, 1.2, 0.9].into_iter().find_map(|far| {
            let core = self.core_of(far * self.core)?;
            let mut lies = self.lies(&core, walls.wall, wall_high);
            // Beside a slope a wall is higher than elsewhere and hides more. How high only a whole line tells, and
            // where that makes a hole at a corner another line is looked for.
            for left in (0..TRIES).rev() {
                let line = self.ring(&core, &lies)?;
                let stands = self.stands(&line, &walls);
                let n = line.len();
                let mut torn = false;
                for (k, (x, y)) in line.iter().enumerate() {
                    let i = (y * self.g.w + x) as usize;
                    let one = || self.building(walls.wall, [*x, *y, x + 1, y + 1], 1, &stands, 0);
                    if lies[i] == Lies::Ground && !self.shows(&one()) {
                        lies[i] = Lies::Kept;
                        let (a, b) = (line[(k + n - 1) % n], line[(k + 1) % n]);
                        torn |= a.0 != b.0 && a.1 != b.1;
                    }
                }
                if !torn || left == 0 {
                    return Some((line, stands, lies));
                }
            }
            None
        });
        let Some((line, mut stands, mut lies)) = found else {
            return;
        };
        let w = self.g.w;
        let of = |(x, y): &(i32, i32)| (y * w + x) as usize;
        let ground = line.iter().filter(|p| lies[of(p)] == Lies::Ground).count();
        // Where hardly any land is there is nothing to build on.
        if ground < 10 {
            return;
        }
        for over in self.waters(&line) {
            let long = over.iter().filter(|p| self.water(p.0, p.1)).count();
            if !r.chance(walls.water.likely(long)) {
                over.iter().for_each(|p| lies[of(p)] = Lies::Lake);
            }
        }
        let first = self.houses.len();
        let before = self.reach();
        let seed = r.next_u64() as u32;
        self.towers(&line, &lies, &stands, (walls.tower, tower_high), seed);
        // What is left between towers, as straight pieces.
        let mut left = vec![false; lies.len()];
        for p in &line {
            let i = of(p);
            left[i] = !matches!(lies[i], Lies::Street | Lies::Lake | Lies::Kept)
                && self.marks[i] & (BUILT | WALLED) == 0;
        }
        // In a column a single tile less would be hidden behind the wall that goes on before it, so it is three: one more
        // at each side, or two at one where the other is no ground.
        let n = line.len();
        for k in (0..n).filter(|k| lies[of(&line[*k])] == Lies::Kept) {
            let ground = |by: usize| {
                let q = &line[(k + by) % n];
                (q.0 == line[k].0 && lies[of(q)] == Lies::Ground).then(|| of(q))
            };
            let (before, after) = (ground(n - 1), ground(1));
            let more = match (before, after) {
                (Some(_), None) => ground(n - 2),
                (None, Some(_)) => ground(2),
                _ => None,
            };
            let column = [n - 1, 1]
                .iter()
                .all(|by| line[(k + by) % n].0 == line[k].0);
            if column {
                (before.into_iter().chain(after).chain(more)).for_each(|i| left[i] = false);
            }
        }
        for i in 0..left.len() {
            if left[i] {
                self.marks[i] |= BUILT;
            }
        }
        self.posterns(&before, &lies, &stands, &mut left);
        // The ground stays free through a gate, but the walk above it runs on. A broken opening belongs only
        // where one can cross on level ground with intact masonry to either side.
        let breach = if r.chance(f64::from(walls.breach)) {
            let sound = |x, y| {
                self.tile(x, y).is_some_and(|i| {
                    let s = stands[i];
                    left[i]
                        && lies[i] == Lies::Ground
                        && s.walk[0] == s.walk[1]
                        && s.ground == [0; 2]
                })
            };
            let fits = |&&(x, y): &&(i32, i32)| {
                let level = self.g.level[of(&(x, y))];
                (-2..=2).all(|dx| sound(x + dx, y))
                    && [-1, 1].iter().all(|dy| {
                        self.tile(x, y + dy).is_some_and(|i| {
                            self.g.free[i] == 15
                                && self.g.level[i] == level
                                && self.marks[i] & (BUILT | THING | SPAN | KEPT | ALIEN | WAY) == 0
                        })
                    })
            };
            let options: Vec<_> = line.iter().filter(fits).map(of).collect();
            (!options.is_empty()).then(|| options[r.below(options.len())])
        } else {
            None
        };
        for (k, p) in line.iter().enumerate() {
            let i = of(p);
            if self.marks[i] & WALLED != 0 {
                continue;
            }
            let kind = match lies[i] {
                Lies::Street => Opening::Doors,
                Lies::Ground if breach == Some(i) => Opening::Breach,
                Lies::Ground if !left[i] => Opening::Postern,
                Lies::Kept if self.g.free[i] == 15 && !stands[i].arch => Opening::Postern,
                _ => continue,
            };
            stands[i].gate = Some(Gate {
                kind,
                row: line[(k + n - 1) % n].1 == p.1 && line[(k + 1) % n].1 == p.1,
                ..Gate::default()
            });
            if kind == Opening::Breach {
                for dy in [-1, 1] {
                    if let Some(j) = self.tile(p.0, p.1 + dy) {
                        self.marks[j] |= KEPT;
                    }
                }
            }
            left[i] = true;
        }
        for p in self.pieces(&left, &stands) {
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

    /// The tier of a tile's ground or water. None on the side of a cliff.
    fn tier(&self, x: i32, y: i32) -> Option<i8> {
        let cells = self.g.area.tile(self.world(x, y)).map(|t| t.cells);
        let cells = cells.unwrap_or_default();
        let cliff = |f| matches!(f, Form::Wall { .. } | Form::Fall { .. });
        (!cells.iter().any(|c| cliff(c.form))).then_some(cells[0].level)
    }

    fn water(&self, x: i32, y: i32) -> bool {
        let tile = self.g.area.tile(self.world(x, y));
        tile.is_some_and(|t| (t.cells.iter()).all(|c| matches!(c.form, Form::Liquid { .. })))
    }

    /// The stretches of a line that go over water without a break.
    fn waters(&self, line: &Line) -> Vec<Line> {
        // With the banks, but only what is all water counts for how long it is.
        let wet = |p: &(i32, i32)| {
            let tile = self.g.area.tile(self.world(p.0, p.1));
            tile.is_some_and(|t| (t.cells.iter()).any(|c| matches!(c.form, Form::Liquid { .. })))
        };
        // From land on, so that none is cut in two where the line happens to begin.
        let from = line.iter().position(|p| !wet(p)).unwrap_or(0);
        let mut out: Vec<Line> = Vec::new();
        let mut on = false;
        for p in line.iter().cycle().skip(from).take(line.len()) {
            if wet(p) {
                if !on {
                    out.push(Vec::new());
                }
                out.last_mut().into_iter().for_each(|o| o.push(*p));
            }
            on = wet(p);
        }
        out
    }

    /// How each tile of the line stands, by tile of the window.
    fn stands(&self, line: &[(i32, i32)], walls: &Walls) -> Vec<Stand> {
        let shell = &self.content.shells[walls.wall];
        let tall = (shell.storey_of(1, 1, 1) * PARTS as f32).round() as i32;
        let tiles: Vec<_> = line.iter().map(|p| (*p, self.tier(p.0, p.1))).collect();
        let rises = rises(&tiles, tall, i32::from(walls.rise));
        let n = line.len();
        let mut out = vec![Stand::default(); self.marks.len()];
        for (k, (r, (x, y))) in rises.iter().zip(line).enumerate() {
            let i = (y * self.g.w + x) as usize;
            let (a, b) = (line[(k + n - 1) % n], line[(k + 1) % n]);
            let up = r.ground[0].min(r.ground[1]).div_euclid(PARTS);
            let over = |[a, b]: [i32; 2], turned: bool| {
                let of = |v: i32| (v - up * PARTS) as i16;
                if turned {
                    [of(b), of(a)]
                } else {
                    [of(a), of(b)]
                }
            };
            let north = a.1 > *y || b.1 < *y;
            // At a jog the row is what counts: whether the line runs west there, and on which side it goes on in the
            // other row.
            let (turned, jog) = if a.1 == *y {
                let far = line[(k + 2) % n].0;
                (
                    a.0 > *x || b.0 < *x,
                    if far < *x { 2 * r.jog } else { r.jog },
                )
            } else if r.jog != 0 {
                let far = line[(k + n - 2) % n].0;
                (b.0 < *x, if far < *x { 2 * r.jog } else { r.jog })
            } else {
                (north, 0)
            };
            out[i] = Stand {
                up: up as i8,
                ground: over(r.ground, north),
                walk: over(r.walk, turned),
                jog,
                arch: self.water(*x, *y),
                ..Stand::default()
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

    /// For each tile of water how many tiles it is from land, and 0 for land.
    fn shore(&self, lies: &[Lies]) -> Vec<u8> {
        const MOST: u8 = 12;
        let w = self.g.w;
        let wet = |i: usize| self.water(i as i32 % w, i as i32 / w);
        let mut out: Vec<u8> = (0..lies.len()).map(|i| u8::from(wet(i)) * MOST).collect();
        for far in 1..MOST {
            for i in 0..out.len() {
                let (x, y) = (i as i32 % w, i as i32 / w);
                let near = |(dx, dy): &(i32, i32)| {
                    self.tile(x + dx, y + dy).is_some_and(|j| out[j] == far - 1)
                };
                if out[i] == MOST && WAYS.iter().any(near) {
                    out[i] = far;
                }
            }
        }
        out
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
        let shore = self.shore(lies);
        // On a cliff at its side the line knows whether it goes east, 0, or west, and the row it must come out in: one
        // further up for each tier, and nowhere else. Over one it goes straight.
        let aside = |main: usize, q: i32| {
            let fits = (0..=TIERS).contains(&q);
            fits.then(|| 1 + main * (TIERS as usize + 1) + q as usize)
        };
        const KINDS: usize = 2 * (TIERS as usize + 1) + 1;
        const EACH: usize = 8 * KINDS;
        let state = |x: i32, y: i32, d: usize, odd: usize, kind: usize| {
            ((y - y0) * bw + x - x0) as usize * EACH + 8 * kind + 2 * d + odd
        };
        let tiers: Vec<Option<i32>> = (0..w * h)
            .map(|k| self.tier(k % w, k / w).map(i32::from))
            .collect();
        let mut best: Option<(f32, Line)> = None;
        let mut cost = vec![f32::MAX; (bw * bh) as usize * EACH];
        let mut from = vec![u32::MAX; cost.len()];
        for x in (edge..x1.min(edge + 12)).step_by(3) {
            let i = (cy * w + x) as usize;
            if lies[i] == Lies::Shut || tiers[i].is_none() {
                continue;
            }
            // Never longer than it is worth.
            let most = best.as_ref().map_or(DEAR * around, |b| b.0);
            cost.fill(f32::MAX);
            let mut heap = BinaryHeap::new();
            let (start, goal) = (state(x, cy, 0, 0, 0), state(x, cy, 0, 1, 0));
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
                let (k, d, odd) = ((s / EACH) as i32, s % 8 / 2, s % 2);
                let kind = s % EACH / 8;
                let (px, py) = (x0 + k % bw, y0 + k / bw);
                let here = lies[(py * w + px) as usize];
                let tier = tiers[(py * w + px) as usize];
                for turn in [0, 1, 3] {
                    let to = (d + turn) % 4;
                    let (nx, ny) = (px + WAYS[to].0, py + WAYS[to].1);
                    if nx < x0 || ny < y0 || nx >= x1 || ny >= y1 {
                        continue;
                    }
                    let i = (ny * w + nx) as usize;
                    let Some(price) = lies[i].price() else {
                        continue;
                    };
                    let price = price + DEEPER * f32::from(shore[i].saturating_sub(1));
                    let next = match (tier, tiers[i]) {
                        (Some(a), Some(b)) if a == b => Some(0),
                        (Some(_), Some(_)) => None,
                        (Some(_), None) if to % 2 == 0 => Some(0),
                        (Some(a), None) => aside(to / 2, a),
                        (None, _) if kind == 0 => (turn == 0).then_some(0),
                        (None, there) => {
                            let main = (kind - 1) / (TIERS as usize + 1);
                            let q = ((kind - 1) % (TIERS as usize + 1)) as i32;
                            match there {
                                Some(b) => (to == 2 * main + 1 && b == q).then_some(0),
                                None if to == 2 * main + 1 => Some(kind),
                                // One row at a time.
                                None if to % 2 == 0 && d == 2 * main + 1 => {
                                    aside(main, q + if to == 0 { 1 } else { -1 })
                                }
                                None => None,
                            }
                        }
                    };
                    let Some(next) = next else {
                        continue;
                    };
                    let bend = match here {
                        _ if turn == 0 => 0.0,
                        // Gates are straight, and a hole at a corner looks torn.
                        Lies::Street | Lies::Kept => continue,
                        // Only to go on in the next row.
                        _ if tier.is_none() => 0.5,
                        Lies::Water => 2.0 * TURN,
                        _ => TURN,
                    };
                    let crosses = nx > cx && py.min(ny) == cy - 1 && py != ny;
                    let n = state(nx, ny, to, odd ^ usize::from(crosses), next);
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
                    let k = (s / EACH) as i32;
                    line.push((x0 + k % bw, y0 + k / bw));
                    s = from[s] as usize;
                }
                best = Some((cost[goal], line));
            }
        }
        best.map(|b| b.1)
    }

    /// Towers at corners, at both sides of gates, where the wall ends at a shore, and now and then along the way. They
    /// stand on level ground, with their front in line with that of the wall.
    fn towers(
        &mut self,
        line: &[(i32, i32)],
        lies: &[Lies],
        stands: &[Stand],
        (shell, high): (Ref<Shell>, i32),
        seed: u32,
    ) {
        let n = line.len();
        // Towns differ in how closely they space the watchtowers.
        let spacing = 11 + self.rng.fork("watchtowers").below(10);
        let mut since = spacing / 2;
        for k in 0..n {
            let at = |k: usize| line[k % n];
            let of = |k: usize| (at(k).1 * self.g.w + at(k).0) as usize;
            let is = |k: usize| lies[of(k)];
            since += 1;
            let (a, (x, y), b) = (at(k + n - 1), at(k), at(k + 1));
            if is(k) != Lies::Ground {
                continue;
            }
            let straight = (x - a.0, y - a.1) == (b.0 - x, b.1 - y);
            let ends = |k: usize| matches!(is(k), Lies::Street | Lies::Lake);
            let end = ends(k + n - 1) || ends(k + 1);
            if !end && since < if straight { spacing } else { 5 } {
                continue;
            }
            // As high as the walk that leads to it asks for.
            let walk = |s: &Stand| s.walk[0].max(s.walk[1]) - s.ground[0].min(s.ground[1]);
            let most = f32::from(walk(&stands[of(k)])) / PARTS as f32;
            let storey = self.content.shells[shell].storey_of(2, 2, 2);
            let floors = ((most + DOORWAY) / storey).ceil().clamp(2.0, 4.0) as u8;
            let high = high + ((f32::from(floors) - 2.0) * storey).ceil() as i32;
            // Two by two, and never a row further down than the wall: it would look out of place beside it.
            let on = |x: i32, y: i32| {
                let there = self.tile(x, y).map(|i| stands[i] != Stand::default());
                there == Some(true)
            };
            let beside = |a: i32, y: i32| on(a - 1, y) || on(a + 2, y);
            let free = [(x, y - 1), (x - 1, y - 1)].into_iter().find(|(a, b)| {
                let all = [(0, 0), (1, 0), (0, 1), (1, 1)];
                let own = self.tile(x, y).map(|i| self.g.level[i]);
                let fits = !beside(*a, *b) || beside(*a, b + 1);
                fits && all.iter().all(|(dx, dy)| {
                    self.tile(a + dx, b + dy).is_some_and(|i| {
                        let taken = WAY | BUILT | PLOT | DOOR | VEIL | THING | WALLED | KEPT;
                        self.g.free[i] == 15
                            && Some(self.g.level[i]) == own
                            && self.marks[i] & taken == 0
                    })
                }) && self.unseen(*a, *b, 2, high)
                    && self.passes(*a, *b, stands)
                    && {
                        let b = self.building(shell, [*a, *b, a + 2, b + 2], floors, stands, seed);
                        self.spares(&b) && self.shows(&b)
                    }
            });
            if let Some((a, b)) = free {
                self.stand_up(shell, [a, b, a + 2, b + 2], floors, stands, seed);
                since = 0;
            }
        }
    }

    /// Whether one still gets by a tower two by two wherever one gets by the wall alone. Where a cliff is near it might
    /// fill all that is left, and the world would take it down again, with the wall in its place.
    fn passes(&self, x: i32, y: i32, stands: &[Stand]) -> bool {
        const NEAR: i32 = 12;
        let own = self.tile(x, y).map(|i| self.g.level[i]);
        let foot = |a: i32, b: i32| (x..x + 2).contains(&a) && (y..y + 2).contains(&b);
        let open = |a: i32, b: i32| {
            (a - x).abs() <= NEAR
                && (b - y).abs() <= NEAR
                && self.tile(a, b).is_some_and(|i| {
                    self.g.free[i] == 15
                        && Some(self.g.level[i]) == own
                        && self.marks[i] & BUILT == 0
                        && stands[i] == Stand::default()
                })
        };
        let flood = |from: (i32, i32), tower: bool| {
            let mut seen = BTreeSet::from([from]);
            let mut stack = vec![from];
            while let Some((a, b)) = stack.pop() {
                for (dx, dy) in WAYS {
                    let to = (a + dx, b + dy);
                    if open(to.0, to.1) && !(tower && foot(to.0, to.1)) && seen.insert(to) {
                        stack.push(to);
                    }
                }
            }
            seen
        };
        let spare = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
        spare.into_iter().filter(|p| open(p.0, p.1)).all(|p| {
            let beside = |q: &(i32, i32)| {
                !foot(q.0, q.1) && WAYS.iter().any(|(dx, dy)| foot(q.0 + dx, q.1 + dy))
            };
            let about: Vec<_> = flood(p, false).into_iter().filter(beside).collect();
            about.first().is_none_or(|a| {
                let still = flood(*a, true);
                about.iter().all(|q| still.contains(q))
            })
        })
    }

    /// Straight pieces that cover some tiles: the long ones along rows first.
    fn pieces(&self, left: &[bool], stands: &[Stand]) -> Vec<[i32; 4]> {
        // Pictures of buildings are made whole, so a long wall is several.
        const LONG: i32 = 24;
        let (w, h) = (self.g.w, self.g.h);
        let mut left = left.to_vec();
        let mut out = Vec::new();
        for (least, dx, dy) in [(3, 1, 0), (1, 0, 1)] {
            for y in 0..h {
                for x in 0..w {
                    // Two tiles of a column that are the same bit of a wall along rows are no piece.
                    let row = |i: usize| dy == 0 || stands[i].jog == 0;
                    let first = self.tile(x, y).is_some_and(row);
                    let at = |k: i32| {
                        self.tile(x + k * dx, y + k * dy)
                            .filter(|i| left[*i] && k < LONG && (k == 0 || first && row(*i)))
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
        for (k, stand) in building.stands.iter().enumerate() {
            if stand.gate.is_some() {
                let a = x + k as i32 % (x1 - x);
                let b = y + k as i32 / (x1 - x);
                let i = (b * self.g.w + a) as usize;
                self.marks[i] = (self.marks[i] & !BUILT) | KEPT;
            }
        }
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
            cells: stands
                .iter()
                .map(|s| if s.gate.is_some() { 0 } else { 15 })
                .collect(),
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
    fn posterns(&mut self, before: &[bool], lies: &[Lies], stands: &[Stand], left: &mut [bool]) {
        for _ in 0..12 {
            let now = self.reach();
            let w = self.g.w;
            let lost = |i: usize| before[i] && !now[i] && self.marks[i] & BUILT == 0;
            let doors = (0..left.len())
                .filter(|i| left[*i] && lies[*i] == Lies::Ground)
                .filter(|i| self.g.free[*i] == 15)
                .filter(|i| {
                    let (x, y) = (*i as i32 % w, *i as i32 / w);
                    let side = |k: usize| self.tile(x + WAYS[k].0, y + WAYS[k].1);
                    (0..4).any(|k| {
                        side(k).is_some_and(lost) && side((k + 2) % 4).is_some_and(|j| now[j])
                    })
                });
            // Rather in a level wall along a row, where one sees through a single tile. Along a column the wall hides that, so it is three. A single one with wall going straight on at both
            // sides is better than one at a corner or a tower.
            let at = |i: usize, k: usize, far: i32| {
                let (x, y) = (i as i32 % w, i as i32 / w);
                self.tile(x + far * WAYS[k].0, y + far * WAYS[k].1)
            };
            let on = |i: usize, k: usize, far: i32| at(i, k, far).filter(|i| left[*i]);
            let level = |i: usize, k: usize, far: i32| {
                on(i, k, far).is_some_and(|i| {
                    let s = &stands[i];
                    s.walk[0] == s.walk[1] && s.jog == 0 && !s.arch
                })
            };
            let wide = |i: usize| {
                if (-2..=2).all(|far| level(i, 1, far)) {
                    1
                } else if (-3..=3).all(|far| level(i, 2, far)) {
                    3
                } else if (0..2).any(|k| on(i, k, 1).is_some() && on(i, k, -1).is_some()) {
                    4
                } else {
                    5
                }
            };
            let Some(i) = doors.min_by_key(|i| wide(*i)) else {
                return;
            };
            let all = if wide(i) == 3 { -1..=1 } else { 0..=0 };
            let hole: Vec<usize> = all.filter_map(|far| at(i, 2, far)).collect();
            for i in hole {
                left[i] = false;
                self.marks[i] &= !BUILT;
            }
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
