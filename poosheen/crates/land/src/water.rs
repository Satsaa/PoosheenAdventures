//! Lakes and rivers.
//!
//! A river is a line of corners with a width, and its bed is a pen drawn along that line: an octagon
//! that measures the width across sides and the nearest whole step across diagonals. So banks run
//! parallel by themselves. Lines keep so far from walls that the pen fits, except where a river falls:
//! there it runs straight over walls that are straight for its whole width.

use crate::{
    bits::{Bits, Oct},
    climate::Climate,
    country::Country,
    noise::{Field, Noise},
    par,
    path::{self, Corridor, Rules},
    relief::Relief,
    rough::Rough,
    settings::Settings,
};
use core_::{Area, Cell, Dir8, Form, Point, Rng, Tri};
use std::collections::HashMap;

const NOWHERE: i8 = i8::MAX;
/// Tiles kept between a bank and a wall beside a fall.
const BESIDE: i32 = 1;

/// Reach of the pen of a width: corners from `-low` to `high` around the line, cut by diagonals.
struct Pen {
    low: i32,
    high: i32,
    sum: (i32, i32),
    diff: (i32, i32),
}

/// Lattice steps across a diagonal channel of a width, the nearest there is but never without a
/// whole tile.
pub(crate) const fn across(width: i32) -> i32 {
    if width <= 1 {
        2
    } else {
        (width * 1414 + 500) / 1000
    }
}

const fn pen(width: i32) -> Pen {
    let k = across(width);
    let odd = width % 2;
    let more = (k + odd + 1) / 2;
    Pen {
        low: width / 2,
        high: (width + 1) / 2,
        sum: (more - k, more),
        diff: (-(k / 2), k - k / 2),
    }
}

impl Pen {
    /// Sample the channel between parallel banks at a triangle's centroid, in sixths.
    /// On a diagonal each bank cuts tiles in half, just as in Bits::tile.
    fn covers(&self, flow: Dir8, x: i32, y: i32, side: Tri) -> bool {
        let (sx, sy) = side.side().delta();
        let (x, y) = (6 * x + 3 + 2 * sx, 6 * y + 3 + 2 * sy);
        let (at, (lo, hi)) = match flow {
            Dir8::NE | Dir8::SW => (x + y, self.sum),
            Dir8::NW | Dir8::SE => (x - y, self.diff),
            Dir8::N | Dir8::S => (x, (-self.low, self.high)),
            Dir8::E | Dir8::W => (y, (-self.low, self.high)),
        };
        (6 * lo..6 * hi).contains(&at)
    }
}

fn pen_points(width: i32) -> Vec<(i32, i32)> {
    let p = pen(width);
    let mut out = Vec::new();
    for y in -p.low..=p.high {
        for x in -p.low..=p.high {
            if (p.sum.0..=p.sum.1).contains(&(x + y)) && (p.diff.0..=p.diff.1).contains(&(x - y)) {
                out.push((x, y));
            }
        }
    }
    out
}

/// Where a river ends, or a piece of water it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Spring,
    Sea,
    Lake(u32),
    /// Another river, at this corner of its line.
    River(u32, u32),
}

/// A river from its spring down. Its line runs over tile corners, one step per entry.
#[derive(Clone, Debug)]
pub struct River {
    pub line: Vec<Point>,
    /// Tiles across, for each corner of the line. Never less further down.
    pub width: Vec<u8>,
    /// Water carried.
    pub strength: Vec<f32>,
    /// A river from another one is an arm of it: of a delta, or around an island.
    pub from: End,
    pub to: End,
    pub falls: Vec<Drop>,
}

/// A stretch where a river falls, over one wall or several standing on each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drop {
    /// From this corner of the line to that one.
    pub from: u32,
    pub to: u32,
    pub flow: Dir8,
    pub top: i8,
    pub foot: i8,
}

impl River {
    pub fn heading(&self, i: usize) -> Dir8 {
        let i = i.min(self.line.len().saturating_sub(2));
        toward(self.line[i], self.line[i + 1])
    }
}

#[derive(Clone, Debug)]
pub struct Lake {
    pub level: i8,
    /// A corner well inside.
    pub middle: Point,
    pub tiles: u32,
}

pub(crate) struct Water {
    pub lakes: Vec<Lake>,
    pub rivers: Vec<River>,
    /// All water including the sea, as a set of corners.
    pub(crate) wet: Bits,
    pub(crate) ponds: Bits,
}

pub(crate) fn toward(a: Point, b: Point) -> Dir8 {
    let d = ((b.x - a.x).signum(), (b.y - a.y).signum());
    Dir8::ALL
        .into_iter()
        .find(|e| e.delta() == d)
        .unwrap_or(Dir8::S)
}

/// Where rivers can run: level ground with room around it.
struct Open {
    w: usize,
    /// Level of the ground per corner, or [`NOWHERE`].
    level: Vec<i8>,
    /// Corners to the nearest one that is not open.
    room: Vec<u8>,
    free: Bits,
}

impl Open {
    fn new(r: &Relief) -> Self {
        let (w, h) = (r.land.w, r.land.h);
        let mut levels: Vec<(i8, Bits)> = Vec::new();
        levels.push((-1, r.hollow.inner.shrink(1)));
        let mut low = Bits::from_fn(w, h, |x, y| x > 0 && y > 0 && x + 1 < w && y + 1 < h);
        low.minus(&r.hollow.outer);
        levels.push((0, low));
        for (t, tier) in r.tiers.iter().enumerate() {
            if let Some((_, under)) = levels.last_mut() {
                under.minus(&tier.outer);
            }
            levels.push((t as i8 + 1, tier.inner.shrink(1)));
        }
        let mut free = Bits::new(w, h);
        for (_, b) in &levels {
            free.or(b);
        }
        let mut level = vec![NOWHERE; w * h];
        par::chunks(&mut level, w, |y, row| {
            for (l, b) in &levels {
                b.each_in_row(y, |x| row[x as usize] = *l);
            }
        });
        let mut room = vec![0u8; w * h];
        for back in [false, true] {
            for k in 0..w * h {
                let k = if back { w * h - 1 - k } else { k };
                if level[k] == NOWHERE {
                    continue;
                }
                // The frame is never open, so the neighbours exist.
                let n = if back {
                    [k + 1, k + w - 1, k + w, k + w + 1]
                } else {
                    [k - 1, k - w - 1, k - w, k - w + 1]
                };
                let least = n.iter().map(|n| room[*n]).fold(u8::MAX - 1, u8::min) + 1;
                room[k] = if back { room[k].min(least) } else { least };
            }
        }
        Self {
            w,
            level,
            room,
            free,
        }
    }

    fn k(&self, p: Point) -> usize {
        p.y as usize * self.w + p.x as usize
    }

    /// The widest river whose pen fits here.
    fn widest(&self, p: Point) -> i32 {
        if !self.free.at(p) {
            return 0;
        }
        2 * (i32::from(self.room[self.k(p)]) - 1)
    }

    fn level(&self, p: Point) -> i8 {
        if self.free.at(p) {
            self.level[self.k(p)]
        } else {
            NOWHERE
        }
    }
}

/// A place where a river can go over one or more walls.
#[derive(Clone, Copy)]
struct Gate {
    /// From a corner above to one below, one straight step beyond the nearest with room for a river one wide.
    top: Point,
    foot: Point,
    flow: Dir8,
    widest: u8,
}

/// The corners before and after the walls for a river of `width` whose line passes `at` along `flow`,
/// if all walls on the way are straight for it.
fn passage(area: &Area, open: &Open, at: Point, flow: Dir8, width: i32) -> Option<(Point, Point)> {
    const FAR: usize = 40;
    let ready = |p: &Point| open.widest(*p) >= width;
    let walk = |p: Point, d: Dir8| std::iter::successors(Some(p), move |p| Some(p.step(d)));
    let top = walk(at, flow.opposite()).take(12).find(ready)?;
    let from = open.level(top);
    let foot = walk(top, flow)
        .take(FAR)
        .find(|p| ready(p) && open.level(*p) != from)?;
    let to = open.level(foot);
    // A river that turned right at a wall would wet the ground beside its fall, so it goes on
    // straight for one more step on both sides.
    let (top, foot) = (top.step(flow.opposite()), foot.step(flow));
    if to > from
        || !ready(&top)
        || !ready(&foot)
        || open.level(top) != from
        || open.level(foot) != to
    {
        return None;
    }
    let margin = pen(width + 2 * BESIDE);
    let pen = pen(width);
    let (low, high) = (-margin.low, margin.high);
    let (x0, x1, y0, y1) = if flow.diagonal() {
        (
            top.x.min(foot.x) + low,
            top.x.max(foot.x) + high,
            top.y.min(foot.y) + low,
            top.y.max(foot.y) + high,
        )
    } else if flow.delta().0 == 0 {
        (
            at.x + low,
            at.x + high,
            top.y.min(foot.y) - pen.low,
            top.y.max(foot.y) + pen.high,
        )
    } else {
        (
            top.x.min(foot.x) - pen.low,
            top.x.max(foot.x) + pen.high,
            at.y + low,
            at.y + high,
        )
    };
    // Every level must face the same way across the channel and both banks.
    let mut faces = [false; 128];
    for y in y0..y1 {
        for x in x0..x1 {
            if flow.diagonal()
                && !Tri::ALL
                    .into_iter()
                    .any(|t| margin.covers(flow, x - at.x, y - at.y, t))
            {
                continue;
            }
            for cell in area.tile(Point::new(x, y))?.cells {
                if let Form::Wall { face, .. } = cell.form {
                    let seen = &mut faces[(i32::from(cell.level) + 1) as usize];
                    if face != flow {
                        return None;
                    }
                    *seen = true;
                } else if !(to..=from).contains(&cell.level) {
                    return None;
                }
            }
        }
    }
    let all = (0..128).all(|k| {
        let falls = (i32::from(to)..i32::from(from)).contains(&(k as i32 - 1));
        faces[k] == falls
    });
    all.then_some((top, foot))
}

fn gates(area: &Area, open: &Open, r: &Relief) -> Vec<Gate> {
    par::gather(r.runs.len(), |i, out| {
        let run = &r.runs[i];
        let n = run.len();
        if n < 1 + 2 * BESIDE {
            return;
        }
        let (dx, dy) = (
            (run.to.x - run.from.x).signum(),
            (run.to.y - run.from.y).signum(),
        );
        // A drop follows the local outward normal, including on diagonal runs.
        let flow = run.face;
        for k in 0..=n {
            // On the crest, or as near to it as corners get.
            let deep = if flow == Dir8::S { 2 } else { 1 };
            let mut at = Point::new(run.from.x + dx * k, run.from.y + dy * k);
            for _ in 0..deep {
                at = at.step(flow.opposite());
            }
            let Some((top, foot)) = passage(area, open, at, flow, 1) else {
                continue;
            };
            // A wall further up has this passage already.
            let first = i32::from(open.level(top)) - 1 == i32::from(run.level);
            if !first {
                continue;
            }
            let mut widest = 1;
            while widest < 16 && passage(area, open, at, flow, widest + 1).is_some() {
                widest += 1;
            }
            out.push(Gate {
                top,
                foot,
                flow,
                widest: widest as u8,
            });
        }
    })
}

/// Corners between two places the way down is worked out for. Fine enough for every terrace, and the
/// line itself is drawn on all corners later.
const PITCH: i32 = 2;
/// More than any one step costs.
const LEAP: u32 = 1024;

/// The way down from everywhere: to the sea, or to a lake without a way out.
struct Drains {
    w: usize,
    h: usize,
    paid: Vec<u32>,
    /// Direction of the next place, 8 for a gate, 9 at the end.
    next: Vec<u8>,
    gate: HashMap<u32, u32>,
}

// One candidate of each parity for the coarse grid. Two diagonal steps alone
// cannot reach the grid from a corner with one odd and one even coordinate.
fn near_gate(p: Point, way: Dir8) -> [Point; 4] {
    if way.diagonal() {
        [p, p.step(way), p.step(way.turn(-1)), p.step(way.turn(1))]
    } else {
        let left = way.turn(6);
        [p, p.step(way), p.step(left), p.step(way).step(left)]
    }
}

impl Drains {
    fn k(&self, p: Point) -> usize {
        (p.y / PITCH) as usize * self.w + (p.x / PITCH) as usize
    }

    fn at(&self, k: usize) -> Point {
        Point::new((k % self.w) as i32 * PITCH, (k / self.w) as i32 * PITCH)
    }

    /// The place nearest to a corner on the same ground, looking along `way` first.
    fn beside(&self, open: &Open, p: Point, way: Dir8) -> Option<usize> {
        let level = open.level(p);
        near_gate(p, way)
            .into_iter()
            .find(|q| {
                q.x % PITCH == 0
                    && q.y % PITCH == 0
                    && open.widest(*q) > 0
                    && open.level(*q) == level
            })
            .map(|q| self.k(q))
    }

    /// Whether going on from `to` at this cost is better than what it had.
    fn offer(&mut self, to: usize, now: u32, cost: u32, next: u8) -> bool {
        let sum = now + cost.clamp(1, LEAP - 1);
        let better = sum < self.paid[to];
        if better {
            (self.paid[to], self.next[to]) = (sum, next);
        }
        better
    }
}

fn step_cost(field: &Field, p: Point, d: Dir8) -> u32 {
    let base = if d.diagonal() { 14.0 } else { 10.0 };
    (base * field.at(p.x as f32, p.y as f32)) as u32
}

fn drains(
    open: &Open,
    relief: &Relief,
    lakes: &Bits,
    height: &Field,
    inland: &Field,
    bends: &Field,
    gates: &[Gate],
) -> Drains {
    const RING: usize = LEAP as usize;
    let h = open.level.len() / open.w;
    let mut d = Drains {
        w: open.w.div_ceil(PITCH as usize),
        h: h.div_ceil(PITCH as usize),
        paid: Vec::new(),
        next: Vec::new(),
        gate: HashMap::new(),
    };
    let (n, wide) = (d.w * d.h, d.w);
    d.paid = vec![u32::MAX; n];
    d.next = vec![9; n];
    let sea = |p: Point| (0..4).all(|k| !relief.land.has(p.x + k % 2, p.y + k / 2));
    // What a place costs to cross, for ten tenths of a tile, and how high it lies. 0 is closed.
    let mut cost = vec![(0u16, 0u16); n];
    par::chunks(&mut cost, d.w, |j, row| {
        for (i, v) in row.iter_mut().enumerate() {
            let p = Point::new(i as i32 * PITCH, j as i32 * PITCH);
            if open.widest(p) <= 0 {
                continue;
            }
            let (x, y) = (p.x as f32, p.y as f32);
            let mut c = 10.0 * bends.at(x, y);
            // Where many waters meet a broad river needs ground to match.
            c += match open.room[open.k(p)] {
                0..4 => 6.0,
                4..6 => 3.5,
                6..9 => 1.5,
                _ => 0.0,
            };
            if open.level(p) == 0 && inland.at(x, y) < 5.0 {
                c += 7.0;
            }
            if lakes.at(p) {
                c = c.min(6.0);
            }
            // The sea can be reached and not crossed.
            let c = if sea(p) { 0 } else { c.max(1.0) as u16 };
            *v = (
                c,
                (100.0 * (height.at(x, y) + 2.0)).clamp(0.0, 60_000.0) as u16,
            );
        }
    });
    let mut by_foot: Vec<(u32, u32, u32)> = par::gather(gates.len(), |i, out| {
        let g = &gates[i];
        let foot = d.beside(open, g.foot, g.flow);
        let top = d.beside(open, g.top, g.flow.opposite());
        if let (Some(foot), Some(top)) = (foot, top) {
            out.push((foot as u32, i as u32, top as u32));
        }
    });
    by_foot.sort_unstable();
    let mut feet = Bits::new(d.w, d.h);
    for (k, _, _) in &by_foot {
        feet.set((*k as usize % d.w) as i32, (*k as usize / d.w) as i32);
    }
    // First all that reaches the sea, then what is left around lakes.
    let shores = par::gather(d.h, |j, out| {
        for i in 0..d.w {
            let p = Point::new(i as i32 * PITCH, j as i32 * PITCH);
            let land = |e: &Dir8| {
                let (x, y) = e.delta();
                relief.land.has(p.x + x * PITCH, p.y + y * PITCH)
            };
            if open.widest(p) > 0 && sea(p) && Dir8::ALL.iter().any(land) {
                out.push(d.k(p) as u32);
            }
        }
    });
    let ponds = par::gather(d.h, |j, out| {
        lakes.each_in_row(j * PITCH as usize, |x| {
            let p = Point::new(x, j as i32 * PITCH);
            if x % PITCH == 0 && open.widest(p) > 0 {
                out.push(d.k(p) as u32);
            }
        });
    });
    let mut ring: Vec<Vec<u32>> = vec![Vec::new(); RING];
    for seeds in [shores, ponds] {
        let mut waiting = 0;
        for k in seeds {
            if d.paid[k as usize] == u32::MAX {
                d.paid[k as usize] = 0;
                ring[0].push(k);
                waiting += 1;
            }
        }
        let mut now = 0u32;
        while waiting > 0 {
            let mut at = 0;
            while at < ring[now as usize % RING].len() {
                let k = ring[now as usize % RING][at] as usize;
                at += 1;
                waiting -= 1;
                if d.paid[k] != now {
                    continue;
                }
                let q = d.at(k);
                let (here, level) = (cost[k].1, open.level(q));
                for e in Dir8::ALL {
                    // From p the water goes in direction e to q.
                    let (dx, dy) = e.delta();
                    let (px, py) = (q.x - dx * PITCH, q.y - dy * PITCH);
                    if px < 0 || py < 0 || px as usize >= open.w || py as usize >= h {
                        continue;
                    }
                    let to = (py / PITCH) as usize * wide + (px / PITCH) as usize;
                    let (each, high) = cost[to];
                    if each == 0 || d.paid[to] <= now {
                        continue;
                    }
                    let p = Point::new(px, py);
                    if open.level(p) != level || open.level(p.step(e)) != level {
                        continue;
                    }
                    let long = if e.diagonal() { 14 } else { 10 } * PITCH as u32;
                    let up = 3 * u32::from(here.saturating_sub(high));
                    if d.offer(to, now, u32::from(each) * long / 10 + up, e as u8) {
                        ring[d.paid[to] as usize % RING].push(to as u32);
                        waiting += 1;
                    }
                }
                if feet.has((k % wide) as i32, (k / wide) as i32) {
                    let first = by_foot.partition_point(|g| (g.0 as usize) < k);
                    for (_, g, top) in by_foot[first..].iter().take_while(|g| g.0 as usize == k) {
                        let gate = &gates[*g as usize];
                        let long = (gate.top.x - q.x).abs() + (gate.top.y - q.y).abs();
                        let tight = [0, 60, 40, 20]
                            .get(gate.widest as usize)
                            .copied()
                            .unwrap_or(0);
                        let cost = 10 * long as u32 + tight + 5;
                        if d.offer(*top as usize, now, cost, 8) {
                            ring[d.paid[*top as usize] as usize % RING].push(*top);
                            waiting += 1;
                            d.gate.insert(*top, *g);
                        }
                    }
                }
            }
            ring[now as usize % RING].clear();
            now += 1;
        }
    }
    d
}

/// A way down as planned: level stretches with gates between.
struct Plan {
    reaches: Vec<Vec<Point>>,
    gates: Vec<u32>,
    from: End,
    /// Water at the start, and more with every tile.
    spring: f32,
    seep: f32,
    /// Water at the start of each reach, tributaries counted.
    strength: Vec<f32>,
    /// The place it ends at.
    end: u32,
}

/// The way down from a place, corner by corner, until `stop` or its end.
fn follow(
    d: &Drains,
    gates: &[Gate],
    from: usize,
    mut stop: impl FnMut(usize) -> bool,
) -> (Vec<Vec<Point>>, Vec<u32>) {
    let mut k = from;
    let (mut reaches, mut over) = (vec![vec![d.at(k)]], Vec::new());
    while !stop(k) {
        match d.next[k] {
            8 => {
                let g = d.gate[&(k as u32)];
                over.push(g);
                let gate = &gates[g as usize];
                reaches.push(vec![gate.foot]);
                // The place its foot counts for lies within a step.
                let near = near_gate(gate.foot, gate.flow);
                match near
                    .into_iter()
                    .find(|p| p.x % PITCH == 0 && p.y % PITCH == 0)
                {
                    Some(p) => k = d.k(p),
                    None => break,
                }
            }
            9 => break,
            e => {
                let e = Dir8::ALL[e as usize];
                let mut p = d.at(k);
                for _ in 0..PITCH {
                    p = p.step(e);
                    if let Some(r) = reaches.last_mut() {
                        r.push(p);
                    }
                }
                k = d.k(p);
            }
        }
    }
    (reaches, over)
}

pub(crate) struct Givens<'a> {
    pub settings: &'a Settings,
    pub rough: &'a Rough,
    pub height: &'a Field,
    pub air: &'a Climate,
    pub country: &'a Country,
    pub relief: &'a Relief,
}

/// Corners of a pond with less than which it is a puddle.
const PUDDLE: usize = 24;

fn lakes(rng: &Rng, g: &Givens, open: &Open) -> (Bits, Vec<Lake>) {
    let s = g.settings;
    let (w, h) = (g.relief.land.w, g.relief.land.h);
    let mut wanted = Bits::new(w, h);
    let mut room = g.relief.land.shrink(4);
    // Far enough from walls for a river to leave the lake before it falls.
    room.and(&open.free.shrink(4));
    let shape = Noise::new(rng.fork("shape"));
    let count = rng
        .nth(0)
        .poisson(f64::from(s.w) * f64::from(s.h) * f64::from(s.waters) / 1100.0);
    for n in 0..count {
        let mut r = rng.nth(n as u64 + 1);
        // Hollows and dips are likelier than knolls, wet country than dry.
        let mut best = None;
        for _ in 0..3 {
            let p = Point::new(r.below(w) as i32, r.below(h) as i32);
            let (x, y) = (p.x as f32, p.y as f32);
            if room.at(p) {
                let z = g.height.at(x, y);
                let dip = if z < 0.0 { 1.0 } else { 0.5 * (z.ceil() - z) }
                    + 0.5 * r.unit() as f32
                    + 0.03 * f32::from(open.room[open.k(p)].min(20));
                if best.is_none_or(|(b, _)| dip > b) {
                    best = Some((dip, p));
                }
            }
        }
        let spread = r.normal() * 0.62 * f64::from(s.water_variety);
        let long = r.range(1.0, 1.9) as f32;
        let turn = r.range(0.0, core::f64::consts::PI);
        let luck = r.unit() as f32;
        let Some((_, c)) = best else { continue };
        let (cx, cy) = (c.x as f32, c.y as f32);
        let wet = g.air.wet.at(cx, cy).clamp(0.0, 1.0);
        let hollow = if g.height.at(cx, cy) < 0.0 { 1.8 } else { 1.0 };
        // Ponds right behind the beach would only fray the coast.
        let back = (g.rough.inland.at(cx, cy) / 25.0).clamp(0.1, 1.0);
        if luck > 0.8 * back * g.country.water.at(cx, cy) * hollow * (0.25 + 1.5 * wet) {
            continue;
        }
        let size = 4.4 * libm::sqrtf(s.water_size) * libm::exp(spread) as f32;
        // No wider than the ground around it can hold, with a way past.
        let size = size.min(0.75 * f32::from(open.room[open.k(c)])).max(1.8);
        let (co, si) = (libm::cos(turn) as f32, libm::sin(turn) as f32);
        let level = open.level(c);
        // Few lakes are one plain bowl: others have run together with it, each smaller than the last.
        let mut bowls = vec![(0.0, 0.0, 1.0)];
        for k in 0..r.below(4) {
            let (a, much) = (
                r.range(0.0, core::f64::consts::TAU),
                r.range(0.4, 0.85) as f32,
            );
            let off = r.range(0.7, 1.15) as f32 * (1.0 + 0.25 * k as f32);
            bowls.push((libm::cos(a) as f32 * off, libm::sin(a) as f32 * off, much));
        }
        let reach = (size * 2.6 * long) as i32 + 1;
        for y in c.y - reach..=c.y + reach {
            for x in c.x - reach..=c.x + reach {
                let p = Point::new(x, y);
                if !room.at(p) || open.level(p) != level {
                    continue;
                }
                let (dx, dy) = ((x - c.x) as f32, (y - c.y) as f32);
                let (u, v) = (
                    (dx * co + dy * si) / (size * long),
                    (dy * co - dx * si) / size,
                );
                let grain = 1.1 * size.min(9.0);
                let edge = 1.0 + 2.4 * (shape.fbm(x as f32 / grain, y as f32 / grain, 2) - 0.5);
                let inside = |(a, b, much): &(f32, f32, f32)| {
                    let (u, v) = ((u - a) / much, (v - b) / much);
                    u * u + v * v < edge
                };
                if bowls.iter().any(inside) {
                    wanted.set(x, y);
                }
            }
        }
    }
    let least = Oct { h: 1, v: 1, d: 1 };
    let tolerance = 0.7 + 1.4 * s.straightness * s.straightness;
    let shape = crate::contour::redraw(&wanted.open(least), tolerance, 60);
    let mut filled = crate::relief::settle(&shape, &room, crate::relief::Wall::None, least).inner;
    crate::contour::mend(&mut filled, &room, 60);

    // One entry for each piece of water.
    let mut left = filled.clone();
    let mut found = Vec::new();
    for start in left.clone().points() {
        if !left.at(start) {
            continue;
        }
        left.unset(start.x, start.y);
        let mut all = vec![start];
        let mut i = 0;
        while i < all.len() {
            for d in Dir8::ALL {
                let q = all[i].step(d);
                if left.at(q) {
                    left.unset(q.x, q.y);
                    all.push(q);
                }
            }
            i += 1;
        }
        // Puddles are for once in a while.
        if all.len() < PUDDLE && !rng.at(start.x, start.y).chance(0.2) {
            all.iter().for_each(|p| filled.unset(p.x, p.y));
            continue;
        }
        let (sx, sy) = all.iter().fold((0i64, 0i64), |a, p| {
            (a.0 + i64::from(p.x), a.1 + i64::from(p.y))
        });
        let (mx, my) = (
            (sx / all.len() as i64) as i32,
            (sy / all.len() as i64) as i32,
        );
        let middle = all
            .iter()
            .copied()
            .min_by_key(|p| ((p.x - mx).pow(2) + (p.y - my).pow(2), *p));
        let middle = middle.unwrap_or(start);
        found.push(Lake {
            level: open.level(middle),
            middle,
            tiles: all.len() as u32,
        });
    }
    (filled, found)
}

/// No river is wider than this, however much it carries.
const WIDE: f32 = 16.0;

fn width_of(s: &Settings, strength: f32) -> i32 {
    libm::roundf(libm::sqrtf(strength * s.river_size)).clamp(1.0, WIDE) as i32
}

/// What a turn costs a river, against 10 for a tile of usual ground. The dearer, the straighter.
const TURN: u32 = 11;

/// What crossing each place costs, 1 on average, for the way down and for the lines drawn along it.
/// Valleys are far cheaper than what lies between them, and they wind. The way down keeps to broad
/// ones, so rivers that come near each other meet in one valley. The lines wind inside them.
fn valleys(rng: &Rng, g: &Givens) -> [Field; 2] {
    let (broad, small) = (Noise::new(rng.fork("broad")), Noise::new(rng.fork("small")));
    let wind = 1.35 - g.settings.straightness;
    // Knolls lie about in the valleys, one to each square of this many tiles, so that nothing runs on
    // straight for long.
    const KNOLL: i32 = 15;
    let knolls = rng.fork("knolls");
    let knoll = |x: f32, y: f32| {
        let (i, j) = (x as i32 / KNOLL, y as i32 / KNOLL);
        (0..9).any(|k| {
            let (i, j) = (i + k % 3 - 1, j + k / 3 - 1);
            let mut r = knolls.at(i, j);
            let mut at = |i: i32| (f64::from(i) + r.unit()) as f32 * KNOLL as f32;
            let (dx, dy) = (at(i) - x, at(j) - y);
            let wide = r.range(2.0, 5.0) as f32;
            dx * dx + dy * dy < wide * wide
        })
    };
    let field = |low: f32, a: f32, b: f32, c: f32| {
        Field::new(g.settings.w, g.settings.h, 2, |_, x, y| {
            // A valley's bottom is where a noise passes through its middle: a line that winds.
            let side =
                |n: &Noise, wave: f32| (6.0 * (n.fbm(x / wave, y / wave, 1) - 0.5).abs()).min(1.5);
            let hard = if c > 0.0 && knoll(x, y) { c } else { 0.0 };
            let raw = low + a * side(&broad, 52.0) + b * side(&small, 15.0) + hard;
            (1.0 + wind * g.country.winding.at(x, y) * (raw - 1.0)).clamp(0.15, 5.0)
        })
    };
    [field(0.25, 0.85, 0.75, 0.0), field(0.1, 0.5, 2.0, 3.0)]
}

/// Tiles over dry land that make a river of its own, and one that joins another. Small lands have no
/// room for long ones.
fn least(s: &Settings, joins: bool) -> usize {
    let land = (s.w.min(s.h) as f32 / 360.0).clamp(0.4, 1.0);
    (land * if joins { 22.0 } else { 46.0 }) as usize
}

/// Plans rivers along the drains: longest first, others join them.
fn plans(
    rng: &Rng,
    g: &Givens,
    open: &Open,
    d: &Drains,
    gates: &[Gate],
    lakes: &[Lake],
    [ponds, banks]: [&Bits; 2],
) -> Vec<Plan> {
    let s = g.settings;
    // Cost of the way down, the place, what is there, and the water it gives.
    let mut sources: Vec<(u32, usize, End, f32)> = Vec::new();
    let room = (s.w.min(s.h) as f32 / 360.0).clamp(0.4, 1.0);
    let count = rng
        .nth(0)
        // Small lands have short ways down, and fewer of their springs come to anything. And the more
        // there are, the more of them meet in a valley and are one river.
        .poisson(
            f64::from(s.w) * f64::from(s.h) * libm::pow(f64::from(s.rivers), 1.35)
                / (150.0 * f64::from(room * room)),
        );
    let give = |r: &mut Rng| 2.6 * libm::exp(0.55 * f64::from(s.river_variety) * r.normal()) as f32;
    for n in 0..count {
        let mut r = rng.nth(n as u64 + 1);
        let mut best = None;
        for _ in 0..4 {
            let k = r.below(d.w * d.h);
            let p = d.at(k);
            if open.widest(p) < 10 || banks.at(p) || d.paid[k] == u32::MAX || !g.relief.land.at(p) {
                continue;
            }
            let (x, y) = (p.x as f32, p.y as f32);
            // High, wet and far from the sea.
            let far = libm::sqrtf(d.paid[k] as f32 / 1000.0);
            let score =
                1.1 * g.height.at(x, y) + 1.6 * g.air.wet.at(x, y) + 1.5 * far + r.unit() as f32;
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, k));
            }
        }
        let (water, luck) = (give(&mut r), r.unit() as f32);
        let Some((_, k)) = best else { continue };
        let p = d.at(k);
        let (x, y) = (p.x as f32, p.y as f32);
        let wet = g.air.wet.at(x, y).clamp(0.0, 1.0);
        let short = 1.0 - libm::expf(-(d.paid[k] as f32) / (500.0 * room));
        // Springs belong to the heights. Lowland has some where it is wet and the sea far away.
        let high = match open.level(p) {
            i8::MIN..=0 => 0.5 * (g.rough.inland.at(x, y) / (45.0 * room)).min(1.0) * wet,
            1 => 0.8,
            _ => 1.0,
        };
        if luck < high * short * short * g.country.rivers.at(x, y) * (0.25 + 1.2 * wet) {
            sources.push((d.paid[k], k, End::Spring, water));
        }
    }
    let pours = rng.fork("lakes");
    for (i, lake) in lakes.iter().enumerate() {
        let mut r = pours.nth(i as u64);
        let k = [lake.middle, lake.middle.step(Dir8::E)]
            .into_iter()
            .find_map(|p| d.beside(open, p, Dir8::SE));
        let Some(k) = k else { continue };
        let paid = d.paid[k];
        // A lake that is itself the end of its valley keeps its water, and small ponds seep away.
        let much = (lake.tiles as f32 / 70.0).min(1.0);
        if paid == 0 || paid == u32::MAX || f64::from(s.rivers.min(1.0) * much) * 0.8 < r.unit() {
            continue;
        }
        let water = give(&mut r) * (1.0 + libm::sqrtf(lake.tiles as f32) / 12.0);
        sources.push((paid, k, End::Lake(i as u32), water));
    }
    sources.sort_by_key(|(paid, k, _, _)| (std::cmp::Reverse(*paid), *k));

    let mut plans: Vec<Plan> = Vec::new();
    // Which plan runs over a place and in which reach, and where any plan is near.
    let mut on: HashMap<u32, (u32, u32)> = HashMap::new();
    const COARSE: i32 = 6;
    let mut near = Bits::new(
        open.w / COARSE as usize + 2,
        g.relief.land.h / COARSE as usize + 2,
    );
    for (_, start, from, spring) in sources {
        if on.contains_key(&(start as u32)) {
            continue;
        }
        let mut join = None;
        let mut places = Vec::new();
        let (reaches, over) = follow(d, gates, start, |k| {
            join = on.get(&(k as u32)).copied();
            places.push(k as u32);
            join.is_some()
        });
        let dry = |p: &&Point| !ponds.at(**p);
        let long = reaches.iter().flatten().filter(dry).count();
        let close = reaches
            .iter()
            .flatten()
            .filter(dry)
            .filter(|p| near.has(p.x / COARSE, p.y / COARSE))
            .count();
        // A brook that only runs along another river is no river of its own.
        if long < least(s, join.is_some()) || close > 14 + long / 4 {
            continue;
        }
        let me = plans.len() as u32;
        // Every place lies on the reach its gates counted so far say.
        let mut reach = 0;
        for k in &places {
            on.entry(*k).or_insert((me, reach));
            reach += u32::from(d.next[*k as usize] == 8 && (reach as usize) < over.len());
        }
        for q in reaches.iter().flatten() {
            near.set(q.x / COARSE, q.y / COARSE);
        }
        let p = d.at(start);
        let wet = g.air.wet.at(p.x as f32, p.y as f32).clamp(0.1, 1.0);
        let seep = 0.19 * wet;
        let mut long = 0;
        let mut strength = Vec::new();
        for r in &reaches {
            strength.push(spring + seep * long as f32);
            long += r.len();
        }
        let carry = spring + seep * long as f32;
        let end = places.last().copied().unwrap_or(start as u32);
        plans.push(Plan {
            reaches,
            gates: over,
            from,
            spring,
            seep,
            strength,
            end,
        });
        // What it brings flows on through all rivers below.
        let mut at = join;
        while let Some((river, reach)) = at {
            let q = &mut plans[river as usize];
            for v in &mut q.strength[reach as usize..] {
                *v += carry;
            }
            at = on.get(&q.end).copied().filter(|(r, _)| *r != river);
        }
    }
    plans
}

/// Whether a line comes back to where it was. With gentle turns only, that is the one way to turn round
/// where there is little room, and no river does it.
fn curls(line: &[Point], width: i32) -> bool {
    let near = width + 8;
    let heading = |i: usize| toward(line[i.min(line.len() - 2)], line[i.min(line.len() - 2) + 1]);
    (0..line.len()).any(|i| {
        let mut k = i + 4;
        while let Some(q) = line.get(k) {
            let far = (line[i].x - q.x).abs().max((line[i].y - q.y).abs());
            // Running back beside itself, or crossing itself.
            if far < near && heading(i).apart(heading(k)) == 4
                || far < width + 4 && k > i + 2 * near as usize
            {
                return true;
            }
            // It takes as many steps to come near.
            k += (far - near + 1).max(1) as usize;
        }
        false
    })
}

struct Drawn<'a> {
    g: &'a Givens<'a>,
    area: &'a Area,
    open: &'a Open,
    gates: &'a [Gate],
    ponds: &'a Bits,
    /// Lakes and what lies close to them.
    banks: &'a Bits,
    bends: &'a Field,
    /// Corners of finished lines that can be joined, and corners near finished rivers.
    on: HashMap<Point, (u32, u32)>,
    near: Bits,
    /// Around falls, where no other water may be.
    aprons: Bits,
    rivers: Vec<River>,
}

impl Drawn<'_> {
    fn in_sea(&self, p: Point, width: i32) -> bool {
        let dry = |(x, y): &(i32, i32)| self.g.relief.land.has(p.x + x, p.y + y);
        !dry(&(0, 0)) && !pen_points(width).iter().any(dry)
    }

    /// One level stretch at a width.
    fn reach(
        &self,
        plan: &[Point],
        start: (Point, Option<Dir8>),
        end: Option<(Point, Dir8)>,
        closed: bool,
        width: i32,
    ) -> Option<Vec<Point>> {
        let level = self.open.level(start.0);
        let mut guide = plan.to_vec();
        guide.push(start.0);
        guide.extend(end.map(|e| e.0));
        let c = Corridor::around(&guide, 8 + width.min(8), |p| {
            self.open.widest(p) >= width && self.open.level(p) == level && !self.aprons.at(p)
        });
        let rules = Rules {
            turn: TURN,
            run: width.max(3),
            most: 1,
        };
        let step = |p: Point, d: Dir8| {
            let near = if self.near.at(p) { 45 } else { 0 };
            let bank = if self.banks.at(p) && !self.ponds.at(p) {
                5
            } else {
                0
            };
            // Not along the foot of a wall if there is another way.
            let tight = if self.open.widest(p) < width + 2 {
                20
            } else {
                0
            };
            Some(step_cost(self.bends, p, d) + near + tight + bank)
        };
        if let Some((a, f)) = end {
            if start.0 == a && start.1.is_none_or(|d| d == f) {
                return Some(vec![a]);
            }
            if !c.joins(start.0, a) {
                return None;
            }
            return path::route(&c, &[start], &rules, step, |p, d| p == a && d == f)
                .filter(|l| !curls(l, width) && !self.beside(l, l.len(), width));
        }
        let line = path::route(&c, &[start], &rules, step, |p, d| {
            if let Some((r, i)) = self.on.get(&p) {
                return self.rivers[*r as usize].heading(*i as usize).apart(d) <= 1;
            }
            if closed {
                self.ponds.at(p)
                    && pen_points(width)
                        .iter()
                        .all(|(x, y)| self.ponds.has(p.x + x, p.y + y))
            } else {
                level == 0 && self.in_sea(p, width)
            }
        });
        // Where it joins it comes near, of course.
        line.filter(|l| {
            !curls(l, width) && !self.beside(l, l.len().saturating_sub(12 + width as usize), width)
        })
    }

    /// Whether the first corners of a line run along another river instead of only passing its end.
    /// The strip between them would be washed away, and then one water flows two ways.
    fn beside(&self, line: &[Point], first: usize, width: i32) -> bool {
        let k = width / 2 + 2;
        let near = |p: &&Point| {
            [(0, 0), (k, 0), (-k, 0), (0, k), (0, -k)]
                .iter()
                .any(|(x, y)| self.near.has(p.x + x, p.y + y))
        };
        line[..first].iter().filter(near).count() > 8
    }

    /// The first stretch of a river that cannot come from where it was planned: from a place with room
    /// for a spring on the way to the fall `below`.
    fn head(
        &self,
        plan: &[Point],
        below: (Point, Dir8),
        closed: bool,
        limit: i32,
    ) -> Option<(Vec<Point>, i32)> {
        for w in (1..=limit).rev() {
            let Some((top, _)) = passage(self.area, self.open, below.0, below.1, w) else {
                continue;
            };
            for part in 0..4 {
                let rest = &plan[plan.len() * part / 4..];
                let start = rest.iter().find(|p| {
                    self.open.widest(**p) >= w + 6 && !self.near.at(**p) && !self.banks.at(**p)
                });
                if let Some(p) = start
                    && let Some(line) =
                        self.reach(rest, (*p, None), Some((top, below.1)), closed, w)
                    && line.len() > 14
                {
                    return Some((line, w));
                }
            }
        }
        None
    }

    /// Draws a planned river from its mouth up, each stretch as wide as wanted and possible and never
    /// wider than the one below. Where the way up is too narrow for any river, it begins there.
    fn river(&self, plan: &Plan, closed: bool) -> Option<River> {
        let s = self.g.settings;
        let n = plan.reaches.len();
        let mut parts: Vec<(Vec<Point>, i32)> = Vec::new();
        let mut falls: Vec<(Point, Point, Dir8)> = Vec::new();
        let mut width = i32::MAX;
        let mut below: Option<(Point, Dir8)> = None;
        let (mut whole, mut headed) = (true, false);
        for i in (0..n).rev() {
            let gate = i
                .checked_sub(1)
                .map(|j| &self.gates[plan.gates[j] as usize]);
            // Room for as much water as it has at the end of the reach.
            let most = plan.strength[i] + plan.seep * plan.reaches[i].len() as f32;
            let limit = width
                .min(width_of(s, most))
                .min(gate.map_or(99, |g| i32::from(g.widest)));
            // Two rivers do not fall side by side.
            let crowded = gate.is_some_and(|g| {
                let mut p = g.top;
                let (x, y) = g.flow.turn(2).delta();
                let taken = |p: Point| {
                    [-5, 0, 5]
                        .iter()
                        .any(|k| self.near.has(p.x + x * k, p.y + y * k))
                };
                while p != g.foot && !taken(p) {
                    p = p.step(g.flow);
                }
                taken(p)
            });
            let mut done = None;
            let at = |w: i32| {
                let over = match gate {
                    Some(g) => match passage(self.area, self.open, g.top, g.flow, w) {
                        Some(p) => Some((p, g.flow)),
                        None => return None,
                    },
                    None => None,
                };
                let start =
                    over.map_or((plan.reaches[i][0], None), |((_, foot), f)| (foot, Some(f)));
                // The fall below was measured for another width: go on straight from where it begins now.
                let end = match below {
                    Some((p, f)) => match passage(self.area, self.open, p, f, w) {
                        Some((top, _)) => Some((top, f)),
                        None => return None,
                    },
                    None => None,
                };
                self.reach(&plan.reaches[i], start, end, closed, w)
                    .map(|line| (line, w, over))
            };
            // The widest that fits. What fits a broad river fits a narrow one, all but always.
            if !crowded {
                let (mut low, mut high) = (0, limit + 1);
                while low + 1 < high {
                    let w = if high > limit {
                        limit
                    } else {
                        (low + high) / 2
                    };
                    match at(w) {
                        Some(found) => {
                            done = Some(found);
                            low = w;
                        }
                        None => high = w,
                    }
                }
                if done.is_none() && limit > 1 {
                    done = at(1);
                }
            }
            let Some((mut line, w, over)) = done else {
                // The way up is closed to it. It begins on this ground then, as high as it can.
                whole = false;
                if let Some((p, f)) = below
                    && let Some((line, w)) = self.head(&plan.reaches[i], (p, f), closed, limit)
                {
                    let mut line = line;
                    while line.last().is_some_and(|q| *q != p) && line.len() < 4000 {
                        line.push(line[line.len() - 1].step(f));
                    }
                    parts.push((line, w));
                    headed = true;
                }
                break;
            };
            if let Some((p, f)) = below {
                // Straight on to where the wider river below started its fall.
                while line.last().is_some_and(|q| *q != p) && line.len() < 4000 {
                    let q = line[line.len() - 1].step(f);
                    line.push(q);
                }
            }
            width = w;
            parts.push((line, w));
            if let Some(((top, foot), f)) = over {
                falls.push((top, foot, f));
                below = Some((top, f));
            }
        }
        if parts.is_empty() {
            return None;
        }
        let mut line: Vec<Point> = Vec::new();
        let mut widths: Vec<i32> = Vec::new();
        let mut drops = Vec::new();
        parts.reverse();
        falls.reverse();
        // Falls lie above the part of the same number, counted from the first part drawn.
        let above = usize::from(!whole && !headed);
        for (i, (part, w)) in parts.iter().enumerate() {
            if i + above > 0 {
                let (top, foot, flow) = falls.get(i + above - 1).copied()?;
                if line.is_empty() {
                    // The way up failed here: the spring stands right above the fall.
                    line.push(top);
                    widths.push(*w);
                }
                let from = line.len() as u32 - 1;
                let mut p = line[line.len() - 1];
                while p != foot {
                    p = p.step(flow);
                    line.push(p);
                    widths.push(widths[widths.len() - 1]);
                }
                let (top, foot) = (self.open.level(top), self.open.level(foot));
                drops.push(Drop {
                    from,
                    to: line.len() as u32 - 1,
                    flow,
                    top,
                    foot,
                });
                line.extend(&part[1..]);
            } else {
                line.extend(part);
            }
            widths.resize(line.len(), *w);
        }
        let from = if whole { plan.from } else { End::Spring };
        self.finish(plan, line, widths, drops, from, closed, !whole)
    }

    fn finish(
        &self,
        plan: &Plan,
        mut line: Vec<Point>,
        mut widths: Vec<i32>,
        mut falls: Vec<Drop>,
        from: End,
        closed: bool,
        cut: bool,
    ) -> Option<River> {
        if from == End::Spring {
            // The spring needs a pool, so it moves down until there is room for one. Not at the foot
            // of the wall the river could not climb, but out on the open ground.
            let skip = (0..line.len()).find(|i| {
                let falling = falls.iter().any(|f| {
                    (f.from as usize..=f.to as usize + if cut { 12 } else { 0 }).contains(i)
                });
                let p = line[*i];
                let beside = |k: i32| {
                    [(k, k), (-k, k), (k, -k), (-k, -k)]
                        .iter()
                        .any(|(x, y)| self.near.has(p.x + x, p.y + y))
                };
                !falling
                    && self.open.widest(p) >= widths[*i] + 6
                    && !self.banks.at(p)
                    && !beside(0)
                    && !beside(4)
            });
            let skip = skip?;
            line.drain(..skip);
            widths.drain(..skip);
            falls.retain(|f| f.from as usize >= skip);
            for f in &mut falls {
                f.from -= skip as u32;
                f.to -= skip as u32;
            }
        }
        let last = line[line.len() - 1];
        let dry = line
            .iter()
            .filter(|p| !self.ponds.at(**p) && self.g.relief.land.at(**p))
            .count();
        let least = least(self.g.settings, self.on.contains_key(&last));
        if line.len() < 2 || dry < least - 6 {
            return None;
        }
        let to = match self.on.get(&last) {
            Some((r, i)) => End::River(*r, *i),
            None if closed => End::Lake(u32::MAX),
            None => End::Sea,
        };
        let strength = (0..line.len())
            .map(|i| plan.spring + plan.seep * i as f32)
            .collect();
        let width = widths.iter().map(|w| *w as u8).collect();
        Some(River {
            line,
            width,
            strength,
            from,
            to,
            falls,
        })
    }

    /// Adds a finished river, and where others may join it or have to stay away.
    fn add(&mut self, river: River) {
        let me = self.rivers.len() as u32;
        for (i, p) in river.line.iter().enumerate() {
            let beside = u32::from(river.width[i]) + 3;
            let falling = river
                .falls
                .iter()
                .any(|f| (f.from.saturating_sub(beside)..=f.to + beside).contains(&(i as u32)));
            if !falling && i > 4 {
                self.on.entry(*p).or_insert((me, i as u32));
                // Two diagonals can cross between corners. The corners beside one lead onto it.
                if let Some(q) = river.line.get(i + 1).filter(|q| q.x != p.x && q.y != p.y) {
                    for side in [Point::new(p.x, q.y), Point::new(q.x, p.y)] {
                        self.on.entry(side).or_insert((me, i as u32 + 1));
                    }
                }
            }
            let r = i32::from(river.width[i]) / 2 + 3;
            for y in -r..=r {
                for x in -r..=r {
                    self.near.set(p.x + x, p.y + y);
                }
            }
        }
        for f in &river.falls {
            let r = i32::from(river.width[f.from as usize]) / 2 + 5;
            for p in &river.line[f.from as usize..=f.to as usize] {
                for y in -r..=r {
                    for x in -r..=r {
                        self.aprons.set(p.x + x, p.y + y);
                    }
                }
            }
        }
        self.rivers.push(river);
    }
}

impl Drawn<'_> {
    /// Rivers part now and then: before the sea into the arms of a delta, or around an island. An arm
    /// is a river of its own that begins in the one it leaves, narrower than that, and takes some of
    /// its water along. The bed it leaves stays as wide as it was.
    fn arms(&mut self, rng: &Rng) {
        for host in 0..self.rivers.len() {
            let mut r = rng.nth(host as u64);
            let river = &self.rivers[host];
            let n = river.line.len();
            let wide = i32::from(river.width[n - 1]);
            let last_fall = river.falls.last().map_or(0, |f| f.to as usize + 12);
            if matches!(river.to, End::Sea) && wide >= 2 && n > 60 && r.chance(0.35) {
                // The mouth itself lies in the sea, so the arm leaves some way before it.
                let back = r.range(20.0, 40.0) as usize + 2 * wide as usize;
                let from = n.saturating_sub(back);
                if from > last_fall.max(30) {
                    let first = if r.chance(0.5) { 1 } else { 7 };
                    let left = self.arm(host, from, first, None);
                    if left && r.chance(0.55) {
                        let on = from + r.range(0.0, 8.0) as usize;
                        self.arm(host, on, 8 - first, None);
                    }
                }
            }
            if n > 110 && r.chance(0.3) {
                let river = &self.rivers[host];
                let from = r.range(30.0, n as f64 - 60.0) as usize;
                let long = r.range(26.0, 44.0) as usize;
                let to = from + long;
                let still = !river
                    .falls
                    .iter()
                    .any(|f| (f.from as usize) < to + 14 && f.to as usize + 14 > from);
                let dry = river.line[from - 6..to + 6]
                    .iter()
                    .all(|p| !self.ponds.at(*p));
                if still && dry && to + 8 < n {
                    self.arm(host, from, if r.chance(0.5) { 1 } else { 7 }, Some(to));
                }
            }
        }
    }

    /// Draws one arm that leaves `host` at a corner of its line, turning by `side`: to the sea, or back
    /// near the corner `to`. Whether there was room.
    fn arm(&mut self, host: usize, at: usize, side: i32, to: Option<usize>) -> bool {
        let river = &self.rivers[host];
        let (start, flow) = (river.line[at], river.heading(at));
        let broad = i32::from(river.width[at]);
        let width = (broad * 6 / 10).max(1);
        let level = self.open.level(start);
        if level != 0 && to.is_none() || level == NOWHERE {
            return false;
        }
        // Out of its bed after so many steps, and nowhere near it again before the end.
        let clear = broad + width / 2 + 7;
        let square = |p: Point, q: Point| (p.x - q.x).abs().max((p.y - q.y).abs());
        let end = to.map(|t| river.line[t]);
        let own: std::collections::HashSet<Point> = match to {
            Some(t) => river.line[at..=t + 6].iter().copied().collect(),
            None => std::collections::HashSet::new(),
        };
        let beds = |p: Point, r: i32| {
            [(r, 0), (-r, 0), (0, r), (0, -r), (0, 0)]
                .iter()
                .any(|(x, y)| self.near.has(p.x + x, p.y + y))
        };
        let away = flow.turn(side);
        let guide: Vec<Point> = std::iter::successors(Some(start), |p| Some(p.step(away)))
            .take(14)
            .chain(end)
            .collect();
        let reach = if to.is_some() { 20 } else { 34 };
        let c = Corridor::around(&guide, reach, |p| {
            self.open.widest(p) >= width + 2
                && self.open.level(p) == level
                && !self.aprons.at(p)
                && !self.ponds.at(p)
                && (!beds(p, width / 2 + 2)
                    || square(p, start) <= clear
                    || end.is_some_and(|e| square(p, e) <= clear + 4))
        });
        let rules = Rules {
            turn: TURN,
            run: width.max(3),
            most: 1,
        };
        let line = path::route(
            &c,
            &[(start, Some(away))],
            &rules,
            |p, d| {
                let bed = if self.near.at(p) { 25 } else { 0 };
                Some(step_cost(self.bends, p, d) + bed)
            },
            |p, d| match end {
                Some(e) => {
                    own.contains(&p)
                        && square(p, e) <= 5
                        && self.on.get(&p).is_some_and(|(r, i)| {
                            *r as usize == host
                                && self.rivers[host].heading(*i as usize).apart(d) <= 1
                        })
                }
                None => self.in_sea(p, width) && square(p, start) > clear,
            },
        );
        let Some(line) = line.filter(|l| l.len() > 16 && !curls(l, width)) else {
            return false;
        };
        let last = line[line.len() - 1];
        let back = to.and_then(|_| self.on.get(&last)).map(|(_, i)| *i);
        // The arm takes its share of the water, and gives it back where it returns.
        let share = 0.35 * river.strength[at];
        let until = back.map_or(river.line.len(), |b| b as usize);
        let me = self.rivers.len() as u32;
        for (i, p) in line.iter().enumerate() {
            if to.is_none() || i > clear as usize {
                self.on.entry(*p).or_insert((me, i as u32));
            }
            let r = width / 2 + 3;
            for y in -r..=r {
                for x in -r..=r {
                    self.near.set(p.x + x, p.y + y);
                }
            }
        }
        for v in &mut self.rivers[host].strength[at..until] {
            *v -= share;
        }
        self.rivers.push(River {
            width: vec![width as u8; line.len()],
            strength: vec![share; line.len()],
            line,
            from: End::River(host as u32, at as u32),
            to: back.map_or(End::Sea, |b| End::River(host as u32, b)),
            falls: Vec::new(),
        });
        true
    }
}

/// Plans by the round they are drawn in: later than all before them that come near.
fn rounds(plans: &[Plan], gates: &[Gate], w: usize, h: usize) -> Vec<Vec<u32>> {
    // A line keeps within 16 tiles of its plan and looks and marks no more than 14 further, so two
    // need 60 between them: two cells of 16 on either side of each.
    const CELL: i32 = 16;
    let (w, h) = (w as i32 / CELL + 5, h as i32 / CELL + 5);
    let mut last = vec![0u32; (w * h) as usize];
    let mut rounds: Vec<Vec<u32>> = Vec::new();
    for (i, plan) in plans.iter().enumerate() {
        let mut cells = std::collections::BTreeSet::new();
        let mut pass = |p: Point| {
            for k in 0..25 {
                let (x, y) = (p.x / CELL + k % 5, p.y / CELL + k / 5);
                cells.insert((y * w + x) as usize);
            }
        };
        for p in plan.reaches.iter().flatten().step_by(4) {
            pass(*p);
        }
        for g in &plan.gates {
            let g = &gates[*g as usize];
            let mut p = g.top;
            while p != g.foot {
                pass(p);
                p = p.step(g.flow);
            }
        }
        let round = cells.iter().map(|c| last[*c]).max().unwrap_or(0);
        for c in cells {
            last[c] = round + 1;
        }
        if rounds.len() <= round as usize {
            rounds.push(Vec::new());
        }
        rounds[round as usize].push(i as u32);
    }
    rounds
}

/// Adds up the water and sets widths: a river grows along its way and where others join it, and never
/// shrinks. Over a fall and close to it the width stays the same.
fn swell(s: &Settings, rivers: &mut [River]) {
    // Later rivers join earlier ones, so going backwards every river is complete when it is added.
    for i in (0..rivers.len()).rev() {
        if let End::River(r, at) = rivers[i].to {
            let carried = rivers[i].strength.last().copied().unwrap_or(0.0);
            let host = &mut rivers[r as usize];
            for v in &mut host.strength[at as usize..] {
                *v += carried;
            }
        }
    }
    for river in rivers {
        let n = river.line.len();
        let settle = |width: &mut [u8]| {
            for i in (1..n).rev() {
                width[i - 1] = width[i - 1].min(width[i]);
            }
        };
        for (w, carried) in river.width.iter_mut().zip(&river.strength) {
            *w = (*w).min(width_of(s, *carried) as u8);
        }
        settle(&mut river.width);
        // Downstream, since falls close to each other are all as narrow as the first.
        for f in &river.falls {
            let near = usize::from(river.width[f.from as usize]) + 3;
            let (from, to) = ((f.from as usize).saturating_sub(near), f.to as usize + near);
            let narrow = river.width[from];
            river.width[from..=to.min(n - 1)].fill(narrow);
        }
        settle(&mut river.width);
    }
}

/// Where a river is more than its bed: pools on the outside of some bends, and at some springs.
fn pools(rng: &Rng, open: &Open, taken: [&Bits; 2], r: &River) -> Vec<(Point, i32)> {
    let mut out = Vec::new();
    let n = r.line.len();
    let quiet = |i: usize, far: usize| {
        let i = i as u32;
        !r.falls
            .iter()
            .any(|f| (f.from.saturating_sub(far as u32)..=f.to + far as u32).contains(&i))
    };
    // Pens at a place, where there is room for them and neither a fall nor a lake is close.
    let mut dig = |p: Point, wide: i32| {
        let free = |(x, y): &(i32, i32)| !taken.iter().any(|t| t.has(p.x + x, p.y + y));
        if open.widest(p) >= wide + 9 && pen_points(wide + 5).iter().all(free) {
            out.push((p, wide));
        }
    };
    let first = r.line[0];
    if r.from == End::Spring && quiet(0, 8) {
        let mut dice = rng.at(first.x, first.y);
        let wide = i32::from(r.width[0]);
        // Some wells are no wider than the brook that leaves them, others a pond of no plain shape.
        if dice.chance(0.6) {
            for _ in 0..1 + dice.below(4) {
                let (x, y) = (dice.below(5) as i32 - 2, dice.below(5) as i32 - 2);
                dig(
                    Point::new(first.x + x, first.y + y),
                    wide + 1 + dice.below(3) as i32,
                );
            }
        }
    }
    for i in 6..n.saturating_sub(8) {
        let (a, b) = (r.heading(i - 1), r.heading(i));
        let far = usize::from(r.width[i]) + 6;
        if a == b || !quiet(i, far) {
            continue;
        }
        let p = r.line[i];
        let mut dice = rng.at(p.x, p.y);
        if dice.chance(0.3) {
            // Water runs into the outer bank and takes it along.
            let left = b == a.turn(-1);
            let side = b.turn(if left { 2 } else { -2 });
            let q = if dice.chance(0.6) { p.step(side) } else { p };
            dig(q, i32::from(r.width[i]) + 1 + dice.below(2) as i32);
        }
    }
    out
}

pub(crate) fn make(
    rng: &Rng,
    g: &Givens,
    area: &mut Area,
    say: &mut dyn FnMut(f32) -> bool,
) -> Option<Water> {
    let open = Open::new(g.relief);
    let (ponds, mut lakes) = lakes(&rng.fork("lakes"), g, &open);
    if !say(0.2) {
        return None;
    }
    // A spring so close to a lake would run together with it, and so would a river along its bank.
    let banks = ponds.plus(&pen_points(13));
    let gates = gates(area, &open, g.relief);
    let [ground, bends] = valleys(&rng.fork("wind"), g);
    if !say(0.4) {
        return None;
    }
    let d = drains(
        &open,
        g.relief,
        &ponds,
        g.height,
        &g.rough.inland,
        &ground,
        &gates,
    );
    if !say(0.6) {
        return None;
    }
    let plans = plans(
        &rng.fork("rivers"),
        g,
        &open,
        &d,
        &gates,
        &lakes,
        [&ponds, &banks],
    );
    let mut drawn = Drawn {
        g,
        area,
        open: &open,
        gates: &gates,
        ponds: &ponds,
        banks: &banks,
        bends: &bends,
        on: HashMap::new(),
        near: Bits::new(open.w, g.relief.land.h),
        aprons: Bits::new(open.w, g.relief.land.h),
        rivers: Vec::new(),
    };
    // A river has to know those drawn before it where it comes near them, and no others. So they are
    // drawn in rounds: all at once that only need earlier rounds.
    let rounds = rounds(&plans, &gates, open.w, g.relief.land.h);
    let mut done = 0;
    for round in &rounds {
        for some in round.chunks(256) {
            let found = par::map(some.len(), |i| {
                let plan = &plans[some[i] as usize];
                let end = plan.end as usize;
                let closed = d.paid[end] == 0 && ponds.at(d.at(end));
                drawn.river(plan, closed)
            });
            for river in found.into_iter().flatten() {
                drawn.add(river);
            }
            done += some.len();
            if !say(0.6 + 0.3 * done as f32 / plans.len() as f32) {
                return None;
            }
        }
    }
    swell(g.settings, &mut drawn.rivers);
    drawn.arms(&rng.fork("arms"));
    let (rivers, aprons) = (drawn.rivers, drawn.aprons);

    // The sea includes its edge.
    let inner = g.relief.land.interior();
    let mut wet = Bits::from_rows(open.w, g.relief.land.h, |y, row| {
        for (a, b) in row.iter_mut().zip(inner.row(y)) {
            *a = !b;
        }
    });
    wet.and(&Bits::from_fn(open.w, g.relief.land.h, |_, _| true));
    let sea = wet.clone();
    let mut inland = ponds.clone();
    let pool = rng.fork("pools");
    for r in &rivers {
        for (p, w) in r.line.iter().zip(&r.width) {
            for (x, y) in pen_points(i32::from(*w)) {
                inland.set(p.x + x, p.y + y);
            }
        }
        for (p, wide) in pools(&pool, &open, [&aprons, &ponds], r) {
            for (x, y) in pen_points(wide) {
                inland.set(p.x + x, p.y + y);
            }
        }
    }
    // A scrap of ground that lakes and rivers have between them.
    crate::contour::mend(&mut inland, &open.free, 60);
    wet.or(&inland);
    // Where waters meet, sharp tips of land between them are washed away.
    let least = Oct { h: 1, v: 1, d: 1 };
    // What closing does to the sea alone is no business of the rivers.
    let coast = {
        let mut coast = sea.close(least);
        coast.minus(&sea);
        coast
    };
    let fine = sea.sharp();
    let roomy = open.free.shrink(1);
    let turns = [0, 1].map(|turn| {
        Bits::from_fn(open.w, g.relief.land.h, |x, y| {
            let p = Point::new(x as i32, y as i32);
            if open.free.at(p) {
                i32::from(open.level(p)).rem_euclid(2) == turn
            } else {
                inland.at(p)
            }
        })
    });
    // Corners of toes can be wet too: only ground takes water, so it reaches up to the wall.
    let mut may_foot = open.free.clone();
    let rims = [(&g.relief.hollow.inner, None)]
        .into_iter()
        .chain(g.relief.tiers.iter().map(|t| (&t.outer, Some(&t.inner))));
    for (toe, crest) in rims {
        let mut foot = toe.clone();
        foot.minus(&toe.interior());
        if let Some(crest) = crest {
            foot.minus(crest);
        }
        may_foot.or(&foot);
    }
    // At its lip a fall is as wide as its river: no rounding there.
    let mut lips = Bits::new(open.w, g.relief.land.h);
    for r in &rivers {
        for f in &r.falls {
            let far = i32::from(r.width[f.from as usize]) / 2 + 4;
            for p in &r.line[f.from as usize..=f.to as usize] {
                for y in p.y - far..=p.y + far {
                    for x in p.x - far..=p.x + far {
                        let q = Point::new(x, y);
                        if open.level(q) == f.top && open.room[open.k(q)] <= 1 {
                            lips.set(x, y);
                        }
                    }
                }
            }
        }
    }
    let mut best = (usize::MAX, wet.clone());
    for round in 0..8 {
        // Waters on two sides of a wall have nothing to do with each other. Levels one apart are told
        // apart by turns; further apart there is more than one wall between.
        let mut more = Bits::new(open.w, g.relief.land.h);
        for turn in &turns {
            let mut one = wet.clone();
            one.and(turn);
            one = one.close(least);
            one.and(turn);
            more.or(&one);
        }
        more.and(&open.free);
        more.minus(&coast);
        more.minus(&lips);
        wet.or(&more);
        let mut bad = wet.sharp();
        bad.and(&open.free);
        bad.minus(&fine);
        let left = bad.count();
        if left < best.0 {
            best = (left, wet.clone());
        }
        if left == 0 {
            break;
        }
        // In the open a pinch opens wider and wider until its banks are round. At the foot of a wall
        // only the tip of the land goes, step by step.
        let mut patch = bad.clone();
        patch.and(&roomy);
        patch = patch.plus(&pen_points(3 + 2 * round));
        patch.and(&open.free);
        patch.minus(&lips);
        wet.or(&patch);
        bad.minus(&roomy);
        let mut patch = bad.plus(&[(0, -1), (-1, 0), (1, 0), (0, 1)]);
        patch.and(&may_foot);
        patch.minus(&lips);
        wet.or(&patch);
    }
    let mut wet = best.1;
    // All fresh water, with what rounding added to it.
    let mut near = wet.clone();
    near.minus(&sea);
    let near = near.plus(&pen_points(4));
    for turn in 0..4 {
        let mut more = wet.teeth(turn);
        more.and(&near);
        more.and(&roomy);
        more.minus(&lips);
        wet.or(&more);
    }
    // The sea may touch the foot of a wall, but on top of it only rivers and lakes count.
    let above = {
        let mut only = sea.clone();
        only.minus(&inland);
        let mut above = wet.clone();
        above.minus(&only);
        above
    };

    let w = area.w as usize;
    par::chunks(&mut area.tiles, w, |y, row| {
        for (x, tile) in row.iter_mut().enumerate() {
            // Where land is narrow both its edges belong to the sea's corners. It stays land.
            let bits = wet.tile(x as i32, y as i32) & !sea.tile(x as i32, y as i32);
            let high = above.tile(x as i32, y as i32);
            for (k, c) in tile.cells.iter_mut().enumerate() {
                let bits = if c.level > 0 { high } else { bits };
                if bits >> k & 1 == 1 && c.form == Form::Floor {
                    c.form = Form::Liquid { depth: 1 };
                }
            }
        }
    });
    // Unless a river reaches it: half a neck would be a stump, so all of it goes.
    let neck = |area: &Area, p: Point| {
        let bits = sea.tile(p.x, p.y);
        bits != 0
            && area.tile(p).is_some_and(|t| {
                (0..4).any(|k| bits >> k & 1 == 1 && t.cells[k].form == Form::Floor)
            })
    };
    let around = |p: Point| Dir8::ALL.map(|d| p.step(d));
    let h = area.h as usize;
    let mut reached: Vec<Point> = par::map(h, |y| {
        (0..w)
            .map(|x| Point::new(x as i32, y as i32))
            .filter(|p| {
                neck(area, *p)
                    && around(*p)
                        .iter()
                        .any(|q| wet.tile(q.x, q.y) & !sea.tile(q.x, q.y) != 0)
            })
            .collect::<Vec<_>>()
    })
    .concat();
    // The pointed bays at its ends are rounded with it.
    while let Some(p) = reached.pop() {
        let bits = wet.tile(p.x, p.y);
        let Some(t) = area.tile_mut(p) else { continue };
        let mut washed = false;
        for (k, c) in t.cells.iter_mut().enumerate() {
            if bits >> k & 1 == 1 && c.form == Form::Floor {
                c.form = Form::Liquid { depth: 1 };
                washed = true;
            }
        }
        if !washed {
            continue;
        }
        let mut tips: Vec<Point> = (0..16)
            .map(|i| Point::new(p.x - 1 + i % 4, p.y - 1 + i / 4))
            .collect();
        while let Some(q) = tips.pop() {
            if coast.at(q) && open.free.at(q) && !wet.at(q) {
                wet.set(q.x, q.y);
                tips.extend(around(q));
                reached.extend((0..4).map(|i| Point::new(q.x - i % 2, q.y - i / 2)));
            }
        }
        reached.extend(around(p));
    }
    for r in &rivers {
        for f in &r.falls {
            let (a, b) = (r.line[f.from as usize], r.line[f.to as usize]);
            let p = pen(i32::from(r.width[f.from as usize]));
            let (dx, dy) = f.flow.delta();
            let (x0, x1) = (
                a.x.min(b.x) - p.low * i32::from(dy != 0),
                a.x.max(b.x) + p.high * i32::from(dy != 0),
            );
            let (y0, y1) = (
                a.y.min(b.y) - p.low * i32::from(dx != 0),
                a.y.max(b.y) + p.high * i32::from(dx != 0),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    for t in Tri::ALL {
                        if f.flow.diagonal() && !p.covers(f.flow, x - a.x, y - a.y, t) {
                            continue;
                        }
                        if let Some(Cell { form, .. }) = area
                            .tile_mut(Point::new(x, y))
                            .map(|c| &mut c.cells[t as usize])
                            && let Form::Wall { face, row } = *form
                        {
                            *form = Form::Fall { flow: face, row };
                        }
                    }
                }
            }
        }
    }
    // Rivers into closed lakes learn which.
    let find = |p: Point| {
        lakes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.level == open.level(p))
            .min_by_key(|(_, l)| (l.middle.x - p.x).pow(2) + (l.middle.y - p.y).pow(2))
            .map_or(End::Sea, |(i, _)| End::Lake(i as u32))
    };
    let mut rivers = rivers;
    for r in &mut rivers {
        if r.to == End::Lake(u32::MAX) {
            r.to = find(r.line[r.line.len() - 1]);
        }
    }
    lakes.shrink_to_fit();
    Some(Water {
        lakes,
        rivers,
        wet,
        ponds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_drops_match_the_river_on_both_banks() {
        for flow in Dir8::ALL.into_iter().filter(|d| d.diagonal()) {
            let (dx, dy) = flow.delta();
            for w in 1..=16 {
                let mut bed = Bits::new(64, 64);
                for (x, y) in pen_points(w) {
                    for i in -20..=20 {
                        bed.set(32 + x + dx * i, 32 + y + dy * i);
                    }
                }
                for y in -12..=12 {
                    for x in -12..=12 {
                        let bits = bed.tile(32 + x, 32 + y);
                        for t in Tri::ALL {
                            assert_eq!(
                                pen(w).covers(flow, x, y, t),
                                bits & (1 << t as u8) != 0,
                                "{flow:?} width {w} at {x},{y} {t:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pens_nest_and_measure_their_width() {
        for w in 1..14 {
            let here = pen_points(w);
            let next = pen_points(w + 1);
            assert!(here.iter().all(|p| next.contains(p)), "{w}");
            let span = |f: fn(&(i32, i32)) -> i32| {
                here.iter().map(f).max().unwrap() - here.iter().map(f).min().unwrap()
            };
            assert_eq!((span(|p| p.0), span(|p| p.1)), (w, w));
            assert_eq!(
                (span(|p| p.0 + p.1), span(|p| p.0 - p.1)),
                (across(w), across(w))
            );
        }
    }
}
