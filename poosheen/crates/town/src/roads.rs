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
pub const LONGEST: i32 = 9;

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
    // Land that is known to be all one can reach from somewhere, by a way of one tile and by a wide one.
    let mut island = [vec![0u32; price.len()], vec![0u32; price.len()]];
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
        let of = usize::from(wide > 1);
        if island[of][from] != island[of][to] {
            continue;
        }
        let mut ask = Prices {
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
            for (c, k) in island[of].iter_mut().enumerate() {
                if search.been(c) {
                    *k = islands;
                }
            }
            continue;
        };
        let line = past(g, &mut search, &mut ask, [a.thin, b.thin], line, &price);
        let long: f32 = line.at.windows(2).map(|w| far(w[0], w[1])).sum();
        // A second road has to be a short cut.
        if long > 0.65 * now {
            continue;
        }
        for (_, l) in &line.leaps {
            g.take(l);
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

/// Where a road goes down a cliff and up again only to pass a lantern, a narrower one that fits beside it. Where none
/// does, these are two ledges, and it takes both stairs.
fn past(
    g: &Ground,
    search: &mut Search,
    ask: &mut Prices,
    [from, to]: [Point; 2],
    line: Line,
    price: &[f32],
) -> Line {
    if !line.returns() {
        return line;
    }
    let thin = Prices { wide: 1, ..*ask };
    let found = search.find(g, &thin, from, to, 0.6, |c| price[c]);
    let Some(found) = found.filter(|l| !l.returns()) else {
        return line;
    };
    *ask = thin;
    found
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

/// A line and its widths for a way of a make, whatever width it was laid out for.
pub fn made(g: &Ground, line: &Line, wide: i32, laid: i32, longest: i32) -> (Line, Vec<i32>) {
    let n = line.at.len();
    if wide > laid {
        return broaden(g, line, wide, &vec![laid; n], longest);
    }
    let leaps = line.leaps.iter();
    let line = Line {
        at: line.at.clone(),
        leaps: leaps
            .map(|(i, l)| (*i, narrowed(g, l, wide, longest)))
            .collect(),
    };
    (line, vec![wide; n])
}

/// A line and its widths for a wider way than it was laid out for: wider wherever there is room, in runs that are
/// worth it, and over bridges and stairs that are as wide as the way before and behind them, or as there is room for.
/// Where one of them stays narrower, the way comes down to its width step by step. `now` is how wide it is so far.
pub fn broaden(g: &Ground, line: &Line, wide: i32, now: &[i32], longest: i32) -> (Line, Vec<i32>) {
    // The most that each leap is tried at.
    let mut most: Vec<i32> = vec![wide; line.leaps.len()];
    loop {
        // Those of its leaps that can be wider: the corners they join then, and which of them they were.
        let mut wider: Vec<(usize, usize, Leap, usize)> = Vec::new();
        for (k, (i, old)) in line.leaps.iter().enumerate() {
            let i = *i as usize;
            let free = wider.last().map_or(0, |w| w.1);
            let mut widths = (old.wide + 1..=most[k]).rev();
            if now[i].min(now[i + 1]) < wide
                && let Some((a, b, l)) = widths.find_map(|w| stretch(g, line, i, w, longest, free))
            {
                wider.push((a, b, l, k));
            }
        }
        let mut out = Line::default();
        let mut widths = Vec::new();
        let mut made = Vec::new();
        for i in 0..line.at.len() {
            if wider.iter().any(|(a, b, ..)| *a < i && i < *b) {
                continue;
            }
            let at = out.at.len() as u32;
            if let Some((_, _, l, old)) = wider.iter().find(|w| w.0 == i) {
                out.leaps.push((at, *l));
                made.push((at as usize, *old));
            } else if let Some(l) = line.leap(i) {
                out.leaps.push((at, *l));
            }
            out.at.push(line.at[i]);
            widths.push(now[i]);
        }
        let least = now.iter().copied().min().unwrap_or(wide);
        for w in least + 1..=wide {
            widen(g, &out, w, &mut widths);
        }
        taper(&out.leaps, &mut widths);
        // No wider than the way itself is there.
        let mut done = true;
        for (at, k) in made {
            let way = widths[at].min(widths[at + 1]);
            if out.leap(at).is_some_and(|l| way < l.wide) {
                most[k] = way;
                done = false;
            }
        }
        if done {
            return (out, widths);
        }
    }
}

/// A leap of a line made wider, with the corners of the line it then begins and ends at: a wider way stops earlier
/// before a wall. None before corner `free`.
fn stretch(
    g: &Ground,
    line: &Line,
    i: usize,
    wide: i32,
    longest: i32,
    free: usize,
) -> Option<(usize, usize, Leap)> {
    let old = line.leap(i).filter(|l| l.known.is_none())?;
    let d = toward(line.at[i], line.at[i + 1]);
    let on = |k: usize| line.leap(k).is_none() && line.at[k].step(d) == line.at[k + 1];
    for a in (free..=i).rev().take(4) {
        if a < i && !on(a) {
            break;
        }
        let new = (g.fits(line.at[a], wide) == Some(old.levels.0))
            .then(|| g.over(line.at[a], d, wide, old.levels.0, longest))
            .flatten()
            .filter(|l| l.over == old.over && l.levels == old.levels && l.known.is_none())
            // No long way over a stream aslant for the sake of its width.
            .filter(|l| l.over == Over::Wall || l.strip.long <= old.strip.long + 1);
        let Some(new) = new else { continue };
        let mut b = i + 1;
        while line.at[b] != new.to && b + 1 < line.at.len() && b < i + 5 && on(b) {
            b += 1;
        }
        if line.at[b] == new.to {
            return Some((a, b, new));
        }
    }
    None
}

/// Makes a way wider wherever there is room for it on the ground, in runs that are worth it.
fn widen(g: &Ground, line: &Line, wide: i32, out: &mut [i32]) {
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

/// Brings a way down to the width of its leaps at both ends of them, a tile at a time.
fn taper(leaps: &[(u32, Leap)], wide: &mut [i32]) {
    const NEAR: usize = 3;
    const EACH: usize = 2;
    for (i, l) in leaps {
        let from = *i as usize;
        // One that is there already may be wider than what the way was laid out for.
        let own = l.known.map_or(l.wide, |_| l.wide.max(l.strip.wide));
        for (k, w) in wide.iter_mut().enumerate() {
            let far = if k > from { k - from - 1 } else { from - k };
            let more = (far + EACH - 1).saturating_sub(NEAR) / EACH;
            *w = (own + more as i32).min(*w);
        }
    }
}

/// A leap as a narrower way makes it, from the same line.
fn narrowed(g: &Ground, leap: &Leap, wide: i32, longest: i32) -> Leap {
    if wide >= leap.wide {
        return *leap;
    }
    let d = toward(leap.from, leap.to);
    let mut p = leap.from;
    for _ in 0..3 {
        if g.fits(p, wide) != Some(leap.levels.0) {
            break;
        }
        if let Some(l) = g.over(p, d, wide, leap.levels.0, longest) {
            return l;
        }
        p = p.step(d);
    }
    *leap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::put;
    use core_::{Area, AreaKind, Cell, Dir8, Form, Tile};

    /// A cliff from west to east that looks south, two tiles deep, with a meadow above and one below.
    fn cliff() -> Area {
        let mut a = Area::new("Cliff", AreaKind::Surface, 24, 24);
        for y in 0..24 {
            for x in 0..24 {
                let wall = |row| Form::Wall { face: Dir8::S, row };
                let (form, level) = match y {
                    0..10 => (Form::Floor, 1),
                    10 => (wall(1), 0),
                    11 => (wall(0), 0),
                    _ => (Form::Floor, 0),
                };
                let cell = Cell {
                    form,
                    level,
                    material: 0,
                };
                *a.tile_mut(Point::new(x, y)).expect("in it") = Tile { cells: [cell; 4] };
            }
        }
        a
    }

    /// A line of the usual width from the meadow below straight to the one above.
    fn upward(g: &Ground) -> Line {
        let (mut p, mut level) = (Point::new(12, 20), 0);
        let mut line = Line {
            at: vec![p],
            leaps: Vec::new(),
        };
        while p.y > 3 {
            if g.step(p, Dir8::N, WIDE, level) {
                p = p.step(Dir8::N);
            } else {
                let leap = g.leap(p, Dir8::N, WIDE, level, LONGEST).expect("stairs");
                line.leaps.push((line.at.len() as u32 - 1, leap));
                (p, level) = (leap.to, leap.levels.1);
            }
            line.at.push(p);
        }
        line
    }

    #[test]
    fn a_road_keeps_its_width_up_a_cliff() {
        let area = cliff();
        let g = Ground::new(&area, Point::default(), 24, 24);
        let line = upward(&g);
        assert_eq!(line.leaps.len(), 1);
        for broad in 2..=4 {
            let now = vec![WIDE; line.at.len()];
            let (line, wide) = broaden(&g, &line, broad, &now, LONGEST);
            assert!(wide.iter().all(|w| *w == broad), "{broad}: {wide:?}");
            let laid = put::lay(&line, &wide, 7);
            assert_eq!(laid.leaps.len(), 1);
            assert_eq!(laid.leaps[0].strip.wide, broad);
            // Right up to the stairs at both ends, and no wider or narrower there than anywhere.
            for y in [5, 8, 9, 12, 13, 18] {
                let across = (0..24).filter(|x| {
                    let on = laid.paint.iter().filter(|b| b.0 == Point::new(*x, y));
                    on.fold(0, |mask, b| mask | b.1) == 15
                });
                assert_eq!(across.count(), broad as usize, "{broad} wide at row {y}");
            }
        }
    }

    #[test]
    fn stairs_are_as_wide_as_there_is_room_for() {
        let area = cliff();
        let mut g = Ground::new(&area, Point::default(), 24, 24);
        // Something beside the way on both sides of the cliff leaves three tiles of the four it wants.
        for y in 8..15 {
            g.free[y * 24 + 10] = 0;
        }
        let line = upward(&g);
        let now = vec![WIDE; line.at.len()];
        let (line, wide) = broaden(&g, &line, 4, &now, LONGEST);
        assert_eq!(line.leaps[0].1.strip.wide, 3);
        assert!(wide.iter().all(|w| *w == 3), "{wide:?}");
    }

    #[test]
    fn a_road_narrows_step_by_step_before_narrow_stairs() {
        let area = cliff();
        let g = Ground::new(&area, Point::default(), 24, 24);
        let leap = g.leap(Point::new(12, 13), Dir8::N, 1, 0, LONGEST);
        let mut wide = vec![4; 24];
        taper(&[(11, leap.expect("stairs"))], &mut wide);
        assert_eq!((wide[0], wide[11], wide[12], wide[23]), (4, 1, 1, 4));
        let even = wide.windows(2).all(|w| (w[0] - w[1]).abs() <= 1);
        assert!(even, "{wide:?}");
    }

    #[test]
    fn a_road_stays_wide_up_to_wide_stairs_that_are_there() {
        let area = cliff();
        let mut g = Ground::new(&area, Point::default(), 24, 24);
        let first = g.leap(Point::new(12, 14), Dir8::N, 4, 0, LONGEST);
        g.know(first.expect("stairs").strip);
        let line = upward(&g);
        assert!(line.leaps[0].1.known.is_some());
        let mut wide = vec![3; line.at.len()];
        taper(&line.leaps, &mut wide);
        assert!(wide.iter().all(|w| *w == 3), "{wide:?}");
        let laid = put::lay(&line, &vec![WIDE; line.at.len()], 7);
        // Just before them it is as wide as they are.
        for y in [9, 12] {
            let across = (0..24).filter(|x| {
                let on = laid.paint.iter().filter(|b| b.0 == Point::new(*x, y));
                on.fold(0, |mask, b| mask | b.1) == 15
            });
            assert!(across.count() >= 4, "at row {y}");
        }
    }

    #[test]
    fn no_road_goes_down_a_cliff_and_up_again_to_pass_something() {
        let area = cliff();
        let mut g = Ground::new(&area, Point::default(), 24, 24);
        // Above the cliff only two rows are left to walk on.
        g.free[..8 * 24].fill(0);
        let (from, to) = (Point::new(10, 9), Point::new(15, 9));
        let price = vec![1.0; 24 * 24];
        let way = |g: &Ground| {
            let mut search = Search::default();
            let mut ask = Prices {
                wide: WIDE,
                turn: 0.5,
                tier: 13.0,
                bridge: (12.0, 1.6, 4.0),
                longest: LONGEST,
                known: 0.3,
                most: f32::MAX,
            };
            let line = search.find(g, &ask, from, to, 0.6, |c| price[c]);
            let line = line.expect("a way");
            let before = line.leaps.len();
            let line = past(g, &mut search, &mut ask, [from, to], line, &price);
            (before, line.leaps.len(), ask.wide)
        };
        assert_eq!(way(&g), (0, 0, WIDE));
        // Something stands in one of them, then in both.
        g.free[8 * 24 + 12] = 0;
        assert_eq!(way(&g), (2, 0, 1));
        g.free[9 * 24 + 12] = 0;
        assert_eq!(way(&g), (2, 2, WIDE), "two ledges");
    }

    #[test]
    fn a_road_along_a_cliff_turns_up_its_stairs_where_it_has_room() {
        let area = cliff();
        let price = vec![1.0; 24 * 24];
        let way = |rows: usize| {
            let mut g = Ground::new(&area, Point::default(), 24, 24);
            // So many rows below the cliff, and nothing to walk on above where it starts.
            g.free[(12 + rows) * 24..].fill(0);
            for y in 0..10 {
                g.free[y * 24..y * 24 + 9].fill(0);
            }
            let ask = Prices {
                wide: WIDE,
                turn: 0.5,
                tier: 13.0,
                bridge: (12.0, 1.6, 4.0),
                longest: LONGEST,
                known: 0.3,
                most: f32::MAX,
            };
            let (from, to) = (Point::new(3, 13), Point::new(20, 9));
            Search::default().find(&g, &ask, from, to, 0.6, |c| price[c])
        };
        assert_eq!(way(3).expect("a way").leaps.len(), 1);
        assert_eq!(way(2), None, "it would go onto the stairs from their side");
    }

    #[test]
    fn of_two_stairs_side_by_side_one_is_enough() {
        let area = cliff();
        let mut g = Ground::new(&area, Point::default(), 24, 24);
        let up = |g: &Ground, x: i32| g.leap(Point::new(x, 13), Dir8::N, WIDE, 0, LONGEST);
        let first = up(&g, 6).expect("nothing is there yet");
        g.take(&first);
        assert_eq!(up(&g, 6), Some(first), "the same may be used again");
        assert_eq!(up(&g, 11), None);
        assert!(up(&g, 16).is_some(), "far enough away");
    }

    #[test]
    fn a_path_goes_where_no_wide_road_does() {
        let mut area = Area::new("Meadow", AreaKind::Surface, 48, 40);
        area.tiles.fill(Tile::all(Cell {
            form: Form::Floor,
            level: 0,
            material: 0,
        }));
        let mut g = Ground::new(&area, Point::default(), 48, 40);
        // Two meadows, with a gap a tile wide between them and somebody in it.
        for (x, y) in (0..40)
            .filter(|y| *y != 20)
            .flat_map(|y| [22, 23, 24].map(|x| (x, y)))
        {
            g.free[y * 48 + x] = 0;
        }
        let goal = |x: i32, draws: f32| Goal {
            at: Point::new(x, 20),
            draws,
        };
        let goals = [goal(6, 1000.0), goal(40, 1000.0), goal(23, 0.1)];
        let net = join(&Rng::new(1), &mut g, &Settings::default(), &[], &goals);
        assert_eq!(net.cut_off, [0u32; 0]);
    }
}
