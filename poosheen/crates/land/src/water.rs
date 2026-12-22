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
    slanted: bool,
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
    let pen = pen(width);
    let (low, high) = (-pen.low - BESIDE, pen.high + BESIDE);
    let (x0, x1, y0, y1) = if flow.delta().0 == 0 {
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
    // One facing for each level that falls.
    let mut faces = [None; 128];
    for y in y0..y1 {
        for x in x0..x1 {
            for cell in area.tile(Point::new(x, y))?.cells {
                if let Form::Wall { face, .. } = cell.form {
                    let seen = &mut faces[(i32::from(cell.level) + 1) as usize];
                    if face.apart(flow) > 1 || seen.is_some_and(|f| f != face) {
                        return None;
                    }
                    *seen = Some(face);
                } else if !(to..=from).contains(&cell.level) {
                    return None;
                }
            }
        }
    }
    let all = (0..128).all(|k| {
        let falls = (i32::from(to)..i32::from(from)).contains(&(k as i32 - 1));
        faces[k].is_some() == falls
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
        for flow in Dir8::CARDINAL {
            if flow.apart(run.face) > 1 {
                continue;
            }
            for k in 0..=n {
                // On the crest, or as near to it as corners get.
                let deep = if run.face.southward() && matches!(flow, Dir8::S) {
                    2
                } else {
                    1
                };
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
                    slanted: flow != run.face,
                });
            }
        }
    })
}

/// The way down from everywhere: to the sea, or to a lake without a way out.
struct Drains {
    paid: Vec<u32>,
    /// Direction of the next corner, 8 for a gate, 9 at the end.
    next: Vec<u8>,
    gate: HashMap<u32, u32>,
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
    rough: &Field,
    gates: &[Gate],
) -> Drains {
    const RING: usize = 1024;
    let n = open.level.len();
    let (w, h) = (open.w, n / open.w);
    let mut d = Drains {
        paid: vec![u32::MAX; n],
        next: vec![9; n],
        gate: HashMap::new(),
    };
    let mut by_foot: Vec<(u32, u32)> = gates
        .iter()
        .enumerate()
        .map(|(i, g)| (open.k(g.foot) as u32, i as u32))
        .collect();
    by_foot.sort_unstable();
    let mut feet = Bits::new(w, h);
    for g in gates {
        feet.set(g.foot.x, g.foot.y);
    }
    let mut ring: Vec<Vec<u32>> = vec![Vec::new(); RING];
    let sea = |p: Point| (0..4).all(|k| !relief.land.has(p.x + k % 2, p.y + k / 2));
    // First all that reaches the sea, then what is left around lakes.
    let shores = par::gather(h, |y, out| {
        let y = y as i32;
        for x in 1..w as i32 - 1 {
            let p = Point::new(x, y);
            if open.widest(p) > 0 && sea(p) && Dir8::ALL.iter().any(|e| relief.land.at(p.step(*e)))
            {
                out.push(open.k(p) as u32);
            }
        }
    });
    let ponds = par::gather(h, |y, out| {
        lakes.each_in_row(y, |x| {
            if open.widest(Point::new(x, y as i32)) > 0 {
                out.push((y * w) as u32 + x as u32);
            }
        });
    });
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
                let q = Point::new((k % w) as i32, (k / w) as i32);
                let here = height.at(q.x as f32, q.y as f32);
                let mut offer = |to: usize, cost: u32, next: u8| {
                    let sum = now + cost.clamp(1, RING as u32 - 1);
                    if sum < d.paid[to] {
                        d.paid[to] = sum;
                        d.next[to] = next;
                        ring[sum as usize % RING].push(to as u32);
                        waiting += 1;
                        true
                    } else {
                        false
                    }
                };
                for e in Dir8::ALL {
                    // From p the water goes in direction e to q.
                    let p = q.step(e.opposite());
                    if open.widest(p) <= 0 || open.level[open.k(p)] != open.level[k] || sea(p) {
                        continue;
                    }
                    let up = (here - height.at(p.x as f32, p.y as f32)).max(0.0);
                    let mut cost = step_cost(rough, p, e) + (300.0 * up) as u32;
                    if open.room[open.k(p)] < 4 {
                        cost += 5;
                    }
                    if open.level[k] == 0 && inland.at(p.x as f32, p.y as f32) < 5.0 {
                        cost += 7;
                    }
                    if lakes.at(p) {
                        cost = cost.min(6);
                    }
                    offer(open.k(p), cost, e as u8);
                }
                if feet.at(q) {
                    let first = by_foot.partition_point(|g| (g.0 as usize) < k);
                    for (_, g) in by_foot[first..].iter().take_while(|g| g.0 as usize == k) {
                        let gate = &gates[*g as usize];
                        let long = (gate.top.x - q.x).abs() + (gate.top.y - q.y).abs();
                        let tight = [0, 60, 40, 20]
                            .get(gate.widest as usize)
                            .copied()
                            .unwrap_or(0);
                        let cost = 10 * long as u32 + tight + if gate.slanted { 25 } else { 5 };
                        let top = open.k(gate.top);
                        if offer(top, cost, 8) {
                            d.gate.insert(top as u32, *g);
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
}

fn follow(
    open: &Open,
    d: &Drains,
    gates: &[Gate],
    from: Point,
    mut stop: impl FnMut(Point) -> bool,
) -> (Vec<Vec<Point>>, Vec<u32>) {
    let mut p = from;
    let (mut reaches, mut over) = (vec![vec![p]], Vec::new());
    while !stop(p) {
        let k = open.k(p);
        match d.next[k] {
            8 => {
                let g = d.gate[&(k as u32)];
                over.push(g);
                p = gates[g as usize].foot;
                reaches.push(vec![p]);
            }
            9 => break,
            e => {
                p = p.step(Dir8::ALL[e as usize]);
                if let Some(r) = reaches.last_mut() {
                    r.push(p);
                }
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
        let reach = (size * 1.8 * long) as i32 + 1;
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
                let grain = 1.6 * size.min(9.0);
                let edge = 0.45 + 1.1 * shape.fbm(x as f32 / grain, y as f32 / grain, 2);
                if u * u + v * v < edge {
                    wanted.set(x, y);
                }
            }
        }
    }
    let least = Oct { h: 1, v: 1, d: 1 };
    let tolerance = 1.0 + 1.6 * s.straightness;
    let shape = crate::contour::redraw(&wanted.open(least), tolerance, 60);
    let mut filled = crate::relief::settle(&shape, &room, crate::relief::Wall::None, least).inner;
    crate::contour::mend(&mut filled, &room, 60);

    // One entry for each piece of water.
    let mut left = filled.clone();
    let mut found = Vec::new();
    for start in filled.points() {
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

fn width_of(s: &Settings, strength: f32) -> i32 {
    libm::roundf(libm::sqrtf(strength * s.river_size)).max(1.0) as i32
}

/// Plans rivers along the drains: longest first, others join them.
fn plans(
    rng: &Rng,
    g: &Givens,
    open: &Open,
    d: &Drains,
    gates: &[Gate],
    lakes: &[Lake],
    ponds: &Bits,
) -> Vec<Plan> {
    let s = g.settings;
    let mut sources: Vec<(u32, Point, End, f32)> = Vec::new();
    let count = rng
        .nth(0)
        .poisson(f64::from(s.w) * f64::from(s.h) * f64::from(s.rivers) / 600.0);
    let give = |r: &mut Rng| 2.6 * libm::exp(0.55 * f64::from(s.river_variety) * r.normal()) as f32;
    for n in 0..count {
        let mut r = rng.nth(n as u64 + 1);
        let mut best = None;
        for _ in 0..4 {
            let p = Point::new(r.below(open.w) as i32, r.below(g.relief.land.h) as i32);
            if open.widest(p) < 4
                || ponds.at(p)
                || d.paid[open.k(p)] == u32::MAX
                || !g.relief.land.at(p)
            {
                continue;
            }
            let (x, y) = (p.x as f32, p.y as f32);
            // High, wet and far from the sea.
            let far = libm::sqrtf(d.paid[open.k(p)] as f32 / 1000.0);
            let score =
                0.6 * g.height.at(x, y) + 2.0 * g.air.wet.at(x, y) + 1.5 * far + r.unit() as f32;
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, p));
            }
        }
        let (water, luck) = (give(&mut r), r.unit() as f32);
        let Some((_, p)) = best else { continue };
        let (x, y) = (p.x as f32, p.y as f32);
        let wet = g.air.wet.at(x, y).clamp(0.0, 1.0);
        let short = 1.0 - libm::expf(-(d.paid[open.k(p)] as f32) / 500.0);
        if luck < short * short * g.country.rivers.at(x, y) * (0.2 + 1.2 * wet) {
            sources.push((d.paid[open.k(p)], p, End::Spring, water));
        }
    }
    let pours = rng.fork("lakes");
    for (i, lake) in lakes.iter().enumerate() {
        let mut r = pours.nth(i as u64);
        let paid = d.paid[open.k(lake.middle)];
        // A lake that is itself the end of its valley keeps its water.
        if paid == 0 || paid == u32::MAX || f64::from(s.rivers.min(1.0)) * 0.75 < r.unit() {
            continue;
        }
        let water = give(&mut r) * (1.0 + libm::sqrtf(lake.tiles as f32) / 12.0);
        sources.push((paid, lake.middle, End::Lake(i as u32), water));
    }
    sources.sort_by_key(|(paid, p, _, _)| (std::cmp::Reverse(*paid), *p));

    let mut plans: Vec<Plan> = Vec::new();
    // Which plan runs over a corner and in which reach, and where any plan is near.
    let mut on: HashMap<Point, (u32, u32)> = HashMap::new();
    const COARSE: i32 = 6;
    let mut near = Bits::new(
        open.w / COARSE as usize + 2,
        g.relief.land.h / COARSE as usize + 2,
    );
    for (_, p, from, spring) in sources {
        if on.contains_key(&p) {
            continue;
        }
        let mut join = None;
        let (reaches, over) = follow(open, d, gates, p, |q| {
            join = on.get(&q).copied();
            join.is_some()
        });
        let dry: Vec<Point> = reaches
            .iter()
            .flatten()
            .copied()
            .filter(|p| !ponds.at(*p))
            .collect();
        let close = dry
            .iter()
            .filter(|p| near.has(p.x / COARSE, p.y / COARSE))
            .count();
        // A brook that only runs along another river is no river of its own.
        if dry.len() < 12 || (join.is_some() && dry.len() < 18) || close > 14 + dry.len() / 4 {
            continue;
        }
        let me = plans.len() as u32;
        for (i, r) in reaches.iter().enumerate() {
            for q in r {
                on.entry(*q).or_insert((me, i as u32));
                near.set(q.x / COARSE, q.y / COARSE);
            }
        }
        let wet = g.air.wet.at(p.x as f32, p.y as f32).clamp(0.1, 1.0);
        let seep = 0.14 * wet;
        let mut long = 0;
        let mut strength = Vec::new();
        for r in &reaches {
            strength.push(spring + seep * long as f32);
            long += r.len();
        }
        let carry = spring + seep * long as f32;
        plans.push(Plan {
            reaches,
            gates: over,
            from,
            spring,
            seep,
            strength,
        });
        // What it brings flows on through all rivers below.
        let mut at = join;
        while let Some((river, reach)) = at {
            let q = &mut plans[river as usize];
            for v in &mut q.strength[reach as usize..] {
                *v += carry;
            }
            let last = q.reaches.last().and_then(|r| r.last()).copied();
            at = last
                .and_then(|l| on.get(&l).copied())
                .filter(|(r, _)| *r != river);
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
        let c = Corridor::around(&guide, 7 + width / 2, |p| {
            self.open.widest(p) >= width && self.open.level(p) == level && !self.aprons.at(p)
        });
        let rules = Rules {
            turn: 42,
            run: width.max(2),
            most: 1,
        };
        let step = |p: Point, d: Dir8| {
            let near = if self.near.at(p) { 45 } else { 0 };
            // Not along the foot of a wall if there is another way.
            let tight = if self.open.widest(p) < width + 2 {
                20
            } else {
                0
            };
            Some(step_cost(self.bends, p, d) + near + tight)
        };
        if let Some((a, f)) = end {
            if start.0 == a && start.1.is_none_or(|d| d == f) {
                return Some(vec![a]);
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

    /// Draws a planned river from its mouth up, each stretch as wide as wanted and possible and never
    /// wider than the one below. Where the way up is too narrow for any river, it begins there.
    fn river(&mut self, plan: &Plan, closed: bool) {
        let s = self.g.settings;
        let n = plan.reaches.len();
        let mut parts: Vec<(Vec<Point>, i32)> = Vec::new();
        let mut falls: Vec<(Point, Point, Dir8)> = Vec::new();
        let mut width = i32::MAX;
        let mut below: Option<(Point, Dir8)> = None;
        let mut whole = true;
        for i in (0..n).rev() {
            let gate = i
                .checked_sub(1)
                .map(|j| &self.gates[plan.gates[j] as usize]);
            let limit = width
                .min(width_of(s, plan.strength[i]))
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
            let limit = if crowded { 0 } else { limit };
            let mut done = None;
            for w in (1..=limit).rev() {
                let over = match gate {
                    Some(g) => match passage(self.area, self.open, g.top, g.flow, w) {
                        Some(p) => Some((p, g.flow)),
                        None => continue,
                    },
                    None => None,
                };
                let start =
                    over.map_or((plan.reaches[i][0], None), |((_, foot), f)| (foot, Some(f)));
                // The fall below was measured for another width: go on straight from where it begins now.
                let end = match below {
                    Some((p, f)) => match passage(self.area, self.open, p, f, w) {
                        Some((top, _)) => Some((top, f)),
                        None => continue,
                    },
                    None => None,
                };
                if let Some(line) = self.reach(&plan.reaches[i], start, end, closed, w) {
                    done = Some((line, w, over));
                    break;
                }
            }
            let Some((mut line, w, over)) = done else {
                whole = false;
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
            return;
        }
        let mut line: Vec<Point> = Vec::new();
        let mut widths: Vec<i32> = Vec::new();
        let mut drops = Vec::new();
        parts.reverse();
        falls.reverse();
        // Falls lie above the part of the same number, counted from the first part drawn.
        let above = usize::from(!whole);
        for (i, (part, w)) in parts.iter().enumerate() {
            if i + above > 0 {
                let Some((top, foot, flow)) = falls.get(i + above - 1).copied() else {
                    return;
                };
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
        self.finish(plan, line, widths, drops, from, closed);
    }

    fn finish(
        &mut self,
        plan: &Plan,
        mut line: Vec<Point>,
        mut widths: Vec<i32>,
        mut falls: Vec<Drop>,
        from: End,
        closed: bool,
    ) {
        if from == End::Spring {
            // The spring needs a pool, so it moves down until there is room for one.
            let first = falls.first().map_or(line.len(), |f| f.from as usize + 1);
            let Some(skip) = (0..first).find(|i| self.open.widest(line[*i]) >= widths[*i] + 4)
            else {
                // No room above the fall. Begin below it.
                if falls.is_empty() {
                    return;
                }
                let cut = falls.remove(0).to as usize;
                line.drain(..cut);
                widths.drain(..cut);
                for f in &mut falls {
                    f.from -= cut as u32;
                    f.to -= cut as u32;
                }
                return self.finish(plan, line, widths, falls, from, closed);
            };
            line.drain(..skip);
            widths.drain(..skip);
            for f in &mut falls {
                f.from -= skip as u32;
                f.to -= skip as u32;
            }
        }
        let dry = line
            .iter()
            .filter(|p| !self.ponds.at(**p) && self.g.relief.land.at(**p))
            .count();
        if dry < 10 || line.len() < 2 {
            return;
        }
        let me = self.rivers.len() as u32;
        let last = line[line.len() - 1];
        let to = match self.on.get(&last) {
            Some((r, i)) => End::River(*r, *i),
            None if closed => End::Lake(u32::MAX),
            None => End::Sea,
        };
        for (i, p) in line.iter().enumerate() {
            let beside = widths[i] as u32 + 3;
            let falling = falls
                .iter()
                .any(|f| (f.from.saturating_sub(beside)..=f.to + beside).contains(&(i as u32)));
            if !falling && i > 4 {
                self.on.entry(*p).or_insert((me, i as u32));
                // Two diagonals can cross between corners. The corners beside one lead onto it.
                if let Some(q) = line.get(i + 1).filter(|q| q.x != p.x && q.y != p.y) {
                    for side in [Point::new(p.x, q.y), Point::new(q.x, p.y)] {
                        self.on.entry(side).or_insert((me, i as u32 + 1));
                    }
                }
            }
            let r = widths[i] / 2 + 3;
            for y in -r..=r {
                for x in -r..=r {
                    self.near.set(p.x + x, p.y + y);
                }
            }
        }
        for f in &falls {
            let r = widths[f.from as usize] / 2 + 5;
            for p in &line[f.from as usize..=f.to as usize] {
                for y in -r..=r {
                    for x in -r..=r {
                        self.aprons.set(p.x + x, p.y + y);
                    }
                }
            }
        }
        let strength = (0..line.len())
            .map(|i| plan.spring + plan.seep * i as f32)
            .collect();
        let width = widths.iter().map(|w| *w as u8).collect();
        self.rivers.push(River {
            line,
            width,
            strength,
            from,
            to,
            falls,
        });
    }
}

/// Adds up the water and sets widths: one width between two places where rivers meet.
fn swell(s: &Settings, rivers: &mut [River]) {
    // Later rivers join earlier ones, so going backwards every river is complete when it is added.
    let mut joins: Vec<Vec<usize>> = vec![Vec::new(); rivers.len()];
    for i in (0..rivers.len()).rev() {
        if let End::River(r, at) = rivers[i].to {
            let carried = rivers[i].strength.last().copied().unwrap_or(0.0);
            let host = &mut rivers[r as usize];
            for v in &mut host.strength[at as usize..] {
                *v += carried;
            }
            joins[r as usize].push(at as usize);
        }
    }
    for (river, joins) in rivers.iter_mut().zip(&mut joins) {
        joins.push(0);
        joins.sort_unstable();
        joins.dedup();
        let mut end = river.line.len();
        let mut most = u8::MAX;
        for start in joins.iter().rev() {
            let room = river.width[*start..end].iter().copied().min().unwrap_or(1);
            let want = width_of(s, river.strength[*start]).min(250) as u8;
            most = most.min(room).min(want);
            river.width[*start..end].fill(most);
            end = *start;
        }
    }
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
    let gates = gates(area, &open, g.relief);
    let wind = Noise::new(rng.fork("wind"));
    let bends = Field::new(g.settings.w, g.settings.h, 2, |_, x, y| {
        0.55 + 1.5 * (wind.fbm(x / 19.0, y / 19.0, 2) - 0.25).max(0.0)
    });
    if !say(0.4) {
        return None;
    }
    let d = drains(
        &open,
        g.relief,
        &ponds,
        g.height,
        &g.rough.inland,
        &bends,
        &gates,
    );
    if !say(0.6) {
        return None;
    }
    let plans = plans(&rng.fork("rivers"), g, &open, &d, &gates, &lakes, &ponds);
    let mut drawn = Drawn {
        g,
        area,
        open: &open,
        gates: &gates,
        ponds: &ponds,
        bends: &bends,
        on: HashMap::new(),
        near: Bits::new(open.w, g.relief.land.h),
        aprons: Bits::new(open.w, g.relief.land.h),
        rivers: Vec::new(),
    };
    for (i, plan) in plans.iter().enumerate() {
        let last = plan.reaches.last().and_then(|r| r.last()).copied();
        let closed = last.is_some_and(|p| ponds.at(p) && d.paid[open.k(p)] == 0);
        drawn.river(plan, closed);
        if i % 64 == 0 && !say(0.6 + 0.3 * i as f32 / plans.len() as f32) {
            return None;
        }
    }
    let mut rivers = drawn.rivers;
    swell(g.settings, &mut rivers);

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
    for r in &rivers {
        for (p, w) in r.line.iter().zip(&r.width) {
            for (x, y) in pen_points(i32::from(*w)) {
                inland.set(p.x + x, p.y + y);
            }
        }
        // A pool needs a straight stretch behind it, or its round side and the bend make teeth.
        let straight = (0..r.line.len() - 1)
            .take_while(|i| r.heading(*i) == r.heading(0))
            .count();
        if r.from == End::Spring && straight > usize::from(r.width[0]) + 2 {
            for (x, y) in pen_points(i32::from(r.width[0]) + 2) {
                inland.set(r.line[0].x + x, r.line[0].y + y);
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
        wet.or(&patch);
        bad.minus(&roomy);
        let mut patch = bad.plus(&[(0, -1), (-1, 0), (1, 0), (0, 1)]);
        patch.and(&may_foot);
        wet.or(&patch);
    }
    let wet = best.1;

    let w = area.w as usize;
    par::chunks(&mut area.tiles, w, |y, row| {
        for (x, tile) in row.iter_mut().enumerate() {
            // Where land is narrow both its edges belong to the sea's corners. It stays land.
            let bits = wet.tile(x as i32, y as i32) & !sea.tile(x as i32, y as i32);
            for (k, c) in tile.cells.iter_mut().enumerate() {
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
    let mut wet = wet;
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
            let along = f.flow.delta().0 == 0;
            let (x0, x1) = (
                a.x.min(b.x) - p.low * i32::from(along),
                a.x.max(b.x) + p.high * i32::from(along),
            );
            let (y0, y1) = (
                a.y.min(b.y) - p.low * i32::from(!along),
                a.y.max(b.y) + p.high * i32::from(!along),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    for t in Tri::ALL {
                        if let Some(Cell { form, .. }) = area
                            .tile_mut(Point::new(x, y))
                            .map(|c| &mut c.cells[t as usize])
                            && let Form::Wall { row, .. } = *form
                        {
                            *form = Form::Fall { flow: f.flow, row };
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
