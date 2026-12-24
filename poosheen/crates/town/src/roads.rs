//! Which places are joined by roads, and where these run. A road is drawn to the ways that are there
//! already, so journeys share their way for as long as it makes sense, and what many share becomes wide.

use crate::ground::{Ground, Leap, Over};
use crate::pen::toward;
use crate::route::{Line, Prices, Search};
use crate::{Goal, Settings, Site, par};
use core_::{Point, Rng};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Every road is laid out for carts to pass; how wide it is made is another matter.
pub const WIDE: i32 = 2;
/// Longest bridge a road asks for, in tiles.
const LONGEST: i32 = 9;

/// Roads that join no settlement are left out unless there is this much of them, in tiles.
const SCRAP: f32 = 24.0;

/// A stretch from one meeting of roads to the next.
pub struct Stretch {
    pub line: Line,
    /// Width there is room for all along it.
    pub laid: i32,
    pub travel: f32,
}

#[derive(Default)]
pub struct Net {
    pub stretches: Vec<Stretch>,
    pub cut_off: Vec<u32>,
}

struct Leg {
    ends: [usize; 2],
    line: Line,
    laid: i32,
    long: f32,
    travel: f64,
}

struct Node {
    at: Point,
    /// The corner over which a way of one tile covers the same tile.
    thin: Point,
    wide: i32,
    draws: f64,
}

/// Smooth noise from 0 to 1, for roads to wander by.
fn sway(rng: &Rng, x: f32, y: f32) -> f32 {
    let (i, j) = (libm::floorf(x), libm::floorf(y));
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(x - i), s(y - j));
    let at = |a: i32, b: i32| rng.at(i as i32 + a, j as i32 + b).unit() as f32;
    let (n, m) = (
        at(0, 0) + (at(1, 0) - at(0, 0)) * u,
        at(0, 1) + (at(1, 1) - at(0, 1)) * u,
    );
    n + (m - n) * v
}

pub fn join(rng: &Rng, g: &mut Ground, settings: &Settings, sites: &[Site], goals: &[Goal]) -> Net {
    let mut nodes: Vec<Node> = sites
        .iter()
        .map(|s| Node {
            at: s.at,
            thin: s.at,
            wide: WIDE,
            draws: f64::from(if s.ruin > 0 { 2.0 } else { s.homes.max(2.0) }),
        })
        .collect();
    let mut net = Net::default();
    // A goal is a tile; the line runs over one of its corners.
    let mut number = Vec::new();
    for (i, goal) in goals.iter().enumerate() {
        let corner = |wide: i32| {
            [(1, 1), (0, 1), (1, 0), (0, 0)]
                .into_iter()
                .take(if wide == 1 { 4 } else { 3 })
                .map(|(x, y)| Point::new(goal.at.x + x, goal.at.y + y))
                .find(|p| g.fits(*p, wide).is_some())
        };
        let found = corner(WIDE)
            .map(|p| (p, WIDE))
            .or_else(|| g.fits(goal.at, 1).map(|_| (goal.at, 1)));
        if let Some((at, wide)) = found {
            nodes.push(Node {
                at,
                thin: goal.at,
                wide,
                draws: f64::from(goal.draws.max(0.1)),
            });
            number.push(i as u32);
        } else {
            net.cut_off.push(i as u32);
        }
    }
    let n = nodes.len();
    let mut price = prices(rng, g);
    let base = price.clone();
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&nodes[i], &nodes[j]);
            let (dx, dy) = (f64::from(a.at.x - b.at.x), f64::from(a.at.y - b.at.y));
            let d = libm::sqrt(dx * dx + dy * dy);
            // Large places are joined first, so that the small ones find a road there.
            pairs.push((d / libm::pow(a.draws * b.draws, 0.12), i, j));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut group: Vec<usize> = (0..n).collect();
    let mut legs: Vec<Leg> = Vec::new();
    let mut search = Search::default();
    // Land that is known to be all one can reach from somewhere.
    let mut island = vec![0u32; price.len()];
    let mut islands = 0;
    let mut close = vec![0u8; n];
    for (_, i, j) in pairs {
        let joined = group[i] == group[j];
        let mut now = f32::MAX;
        // One is only surprised to have no straight road to a place that is close.
        let neighbours = close[i] < 4 && close[j] < 4;
        close[i] = close[i].saturating_add(1);
        close[j] = close[j].saturating_add(1);
        let (a, b) = (&nodes[i], &nodes[j]);
        if joined {
            let mut r = rng.fork("loop").at(a.at.x ^ b.at.x, a.at.y ^ b.at.y);
            if !neighbours || !r.chance(f64::from(0.55 * settings.loops)) {
                continue;
            }
            let (dx, dy) = ((a.at.x - b.at.x) as f32, (a.at.y - b.at.y) as f32);
            let straight = libm::sqrtf(dx * dx + dy * dy);
            now = around(n, &legs, i)[j].0;
            if now < 2.0 * straight {
                continue;
            }
        }
        let wide = a.wide.min(b.wide);
        let end = |n: &Node| if wide == 1 { n.thin } else { n.at };
        let (start, goal) = (end(a), end(b));
        let (Some(from), Some(to)) = (g.index(start), g.index(goal)) else {
            continue;
        };
        if island[from] != island[to] {
            continue;
        }
        let ask = Prices {
            wide,
            turn: 0.5,
            tier: 13.0,
            bridge: (12.0, 1.6, 4.0),
            longest: LONGEST,
            known: 0.3,
            most: f32::MAX,
        };
        let line = search.find(g, &ask, start, goal, 0.6, |c| price[c]);
        let Some(line) = line else {
            islands += 1;
            for (c, k) in island.iter_mut().enumerate() {
                if search.been(c) {
                    *k = islands;
                }
            }
            continue;
        };
        let long: f32 = line.at.windows(2).map(|w| far(w[0], w[1])).sum();
        // A second road has to be a short cut.
        if long > 0.65 * now {
            continue;
        }
        for (_, l) in &line.leaps {
            g.ask(&l.strip);
        }
        tread(g, &line, &base, &mut price);
        legs.push(Leg {
            ends: [i, j],
            line,
            laid: ask.wide,
            long,
            travel: 0.0,
        });
        let (old, new) = (group[j], group[i]);
        group
            .iter_mut()
            .filter(|k| **k == old)
            .for_each(|k| *k = new);
    }
    // A scrap of road between two caves that leads to nobody is none.
    let worth = |of: usize| {
        let own = || legs.iter().filter(|l| group[l.ends[0]] == of);
        group[..sites.len()].contains(&of) || own().map(|l| l.long).sum::<f32>() > SCRAP
    };
    let stays: Vec<bool> = legs.iter().map(|l| worth(group[l.ends[0]])).collect();
    let mut stays = stays.into_iter();
    legs.retain(|_| stays.next().unwrap_or(true));
    for (k, i) in number.iter().enumerate() {
        let me = sites.len() + k;
        if n > 1 && !legs.iter().any(|l| l.ends.contains(&me)) {
            net.cut_off.push(*i);
        }
    }
    net.cut_off.sort_unstable();
    travel(&nodes, &mut legs);
    net.stretches = stretches(g, &legs);
    net
}

fn far(a: Point, b: Point) -> f32 {
    let (x, y) = ((a.x - b.x).abs() as f32, (a.y - b.y).abs() as f32);
    x.max(y) + 0.414 * x.min(y)
}

/// What a step onto each corner costs: open ground is best, and roads wander a little.
fn prices(rng: &Rng, g: &Ground) -> Vec<f32> {
    let lie = rng.fork("lie");
    let w = g.w as usize;
    par::map(g.h as usize, |y| {
        (0..w)
            .map(|x| {
                let p = g.point(y * w + x);
                let tight = f32::from(g.fits(p, 5).is_none());
                0.8 + 0.7 * sway(&lie, p.x as f32 / 11.0, p.y as f32 / 11.0) + 0.5 * tight
            })
            .collect::<Vec<f32>>()
    })
    .concat()
}

/// A road that is there draws others onto it, and away from right beside it.
fn tread(g: &Ground, line: &Line, base: &[f32], price: &mut [f32]) {
    const ON: f32 = 0.36;
    for p in &line.at {
        for y in -3..=3 {
            for x in -3..=3 {
                if let Some(i) = g.index(Point::new(p.x + x, p.y + y))
                    && price[i] > ON
                {
                    price[i] = base[i] + 0.9;
                }
            }
        }
    }
    for i in line.at.iter().filter_map(|p| g.index(*p)) {
        price[i] = ON;
    }
}

/// How far everything is from a node along the legs, and the leg it is reached by.
fn around(n: usize, legs: &[Leg], from: usize) -> Vec<(f32, usize)> {
    let mut d = vec![(f32::MAX, usize::MAX); n];
    let mut heap = BinaryHeap::from([Reverse((0u64, from))]);
    d[from].0 = 0.0;
    let mut by: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, l) in legs.iter().enumerate() {
        by[l.ends[0]].push(k);
        by[l.ends[1]].push(k);
    }
    while let Some(Reverse((c, i))) = heap.pop() {
        if c as f32 / 16.0 > d[i].0 + 0.1 {
            continue;
        }
        for k in &by[i] {
            let [a, b] = legs[*k].ends;
            let j = if a == i { b } else { a };
            let to = d[i].0 + legs[*k].long;
            if to < d[j].0 {
                d[j] = (to, *k);
                heap.push(Reverse(((to * 16.0) as u64, j)));
            }
        }
    }
    d
}

/// Everyone goes everywhere, the more the larger both places are and the less the farther they lie apart.
fn travel(nodes: &[Node], legs: &mut [Leg]) {
    let n = nodes.len();
    let flows = par::map(n, |i| {
        let d = around(n, legs, i);
        let mut on = vec![0.0; legs.len()];
        for j in i + 1..n {
            if d[j].0 == f32::MAX {
                continue;
            }
            let trips =
                libm::sqrt(nodes[i].draws * nodes[j].draws) / (1.0 + f64::from(d[j].0) / 120.0);
            let mut at = j;
            while at != i {
                let k = d[at].1;
                on[k] += trips;
                let [a, b] = legs[k].ends;
                at = if a == at { b } else { a };
            }
        }
        on
    });
    for on in flows {
        for (l, t) in legs.iter_mut().zip(on) {
            l.travel += t;
        }
    }
}

/// Takes the legs apart where roads meet, so that every step of road is there once, with all who use it.
fn stretches(g: &Ground, legs: &[Leg]) -> Vec<Stretch> {
    type Edge = (u32, u32);
    let index = |p: Point| g.index(p).unwrap_or(0) as u32;
    let edge = |a: Point, b: Point| -> Edge {
        let (a, b) = (index(a), index(b));
        (a.min(b), a.max(b))
    };
    let mut on: BTreeMap<Edge, f64> = BTreeMap::new();
    for l in legs {
        for w in l.line.at.windows(2) {
            *on.entry(edge(w[0], w[1])).or_default() += l.travel;
        }
    }
    let mut degree: BTreeMap<u32, u8> = BTreeMap::new();
    for (a, b) in on.keys() {
        *degree.entry(*a).or_default() += 1;
        *degree.entry(*b).or_default() += 1;
    }
    let mut order: Vec<&Leg> = legs.iter().collect();
    // What a narrow and a wide one share is as wide as the wide one.
    order.sort_by(|a, b| (b.laid.cmp(&a.laid)).then(b.travel.total_cmp(&a.travel)));
    let mut out = Vec::new();
    for l in order {
        let mut now = Line::default();
        let mut carries = 0.0;
        let mut end = |line: &mut Line, travel: f64| {
            if line.at.len() > 1 {
                out.push(Stretch {
                    line: std::mem::take(line),
                    laid: l.laid,
                    travel: travel as f32,
                });
            }
            line.at.clear();
            line.leaps.clear();
        };
        for (i, w) in l.line.at.windows(2).enumerate() {
            let Some(t) = on.remove(&edge(w[0], w[1])) else {
                end(&mut now, carries);
                continue;
            };
            if now.at.is_empty() {
                now.at.push(w[0]);
                carries = t;
            }
            if let Some(leap) = l.line.leap(i) {
                now.leaps.push((now.at.len() as u32 - 1, *leap));
            }
            now.at.push(w[1]);
            if degree.get(&index(w[1])).is_some_and(|d| *d != 2) {
                end(&mut now, carries);
            }
        }
        end(&mut now, carries);
    }
    out
}

/// The corners of a line on which a wider way than it was laid out for finds room, in runs that are worth it.
pub fn widened(g: &Ground, line: &Line, wide: i32, laid: i32) -> Vec<i32> {
    let n = line.at.len();
    if wide <= laid {
        return vec![wide; n];
    }
    let mut out = vec![laid; n];
    widen(g, line, wide, &mut out);
    out
}

/// Makes a way wider wherever there is room for it on the ground, in runs that are worth it.
pub fn widen(g: &Ground, line: &Line, wide: i32, out: &mut [i32]) {
    let n = line.at.len();
    let fits: Vec<bool> = (0..n)
        .map(|i| {
            let p = line.at[i];
            let Some(level) = g.fits(p, wide) else {
                return false;
            };
            i + 1 == n
                || line.leap(i).is_some()
                || g.step(p, toward(p, line.at[i + 1]), wide, level)
        })
        .collect();
    let mut i = 0;
    while i < n {
        let to = (i..n).find(|k| !fits[*k]).unwrap_or(n);
        if to - i > 7 {
            out[i..to].iter_mut().for_each(|w| *w = wide.max(*w));
        }
        i = to.max(i) + 1;
    }
}

/// The leaps of a line as a way of these widths makes them. Where it cannot keep its width over one, the way comes
/// down to that of the leap a few steps before it, so that it meets it in the middle and with its whole width.
pub fn fitted(g: &Ground, line: &Line, wide: &mut [i32], longest: i32) -> Vec<(u32, Leap)> {
    let leaps: Vec<_> = line
        .leaps
        .iter()
        .map(|(i, l)| {
            let k = *i as usize;
            (*i, refit(g, l, wide[k].min(wide[k + 1]), longest))
        })
        .collect();
    taper(&leaps, wide);
    leaps
}

/// Brings a way down to the width of its leaps at both ends of them.
pub fn taper(leaps: &[(u32, Leap)], wide: &mut [i32]) {
    const NEAR: usize = 3;
    for (i, l) in leaps {
        let k = *i as usize;
        let to = (k + 2 + NEAR).min(wide.len());
        wide[k.saturating_sub(NEAR)..to]
            .iter_mut()
            .for_each(|w| *w = l.wide.min(*w));
    }
}

/// A leap as a way of another width makes it, from the same line.
fn refit(g: &Ground, leap: &Leap, wide: i32, longest: i32) -> Leap {
    let d = toward(leap.from, leap.to);
    let on = |by: i32| {
        let (dx, dy) = d.delta();
        Point::new(leap.from.x + dx * by, leap.from.y + dy * by)
    };
    if wide < leap.wide {
        for p in (0..3).map(on) {
            if g.fits(p, wide) != Some(leap.levels.0) {
                break;
            }
            if let Some(l) = g.over(p, d, wide, leap.levels.0, longest) {
                return l;
            }
        }
    } else if wide > leap.wide && leap.over == Over::Water && leap.known.is_none() {
        // A wide pen reaches further ahead, so it may have to begin before the line does.
        let same = |l: &Leap| l.known.is_none() && l.strip.long <= leap.strip.long + 1;
        for p in [0, -1, 1].map(on) {
            if let Some(l) = g.over(p, d, wide, leap.levels.0, longest).filter(same) {
                return l;
            }
        }
    }
    *leap
}
