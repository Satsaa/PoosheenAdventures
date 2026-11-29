//! Port of `demo/src/gen/spatial.ts`: rivers.

use indexmap::IndexSet;
use super::{finish, neighbours, Partition, N4};
use canon::{Canon, I16a};
use jsnum::math;
use pcore::rng::Rng;

// ---------------------------------------------------------------- rivers
// A river runs along the lines BETWEEN screens (a path on the lattice of screen corners).
// That makes it a border by construction: where it follows a region border it replaces the
// rim, and where it cuts through a region the region is split into two banks.

/// `{ a, b }`: the two screens a river line separates.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: usize,
    pub b: usize,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct River {
    /** lattice corners in flow order; corner index = cy * (gw + 1) + cx */
    pub corners: Vec<usize>,
    /** one line per step: the two screens it separates */
    pub lines: Vec<Line>,
    /** water level per line, never rising downstream */
    pub level: Vec<f64>,
    /** stretch index per line; a new stretch starts at every drop (waterfall) */
    pub seg: Vec<f64>,
}

/// `accept(rivers)`: whether the world still works with these courses
pub type Accept<'a> = &'a dyn Fn(&[River]) -> bool;

pub fn line_key(a: usize, b: usize) -> usize {
    if a < b {
        a * 65536 + b
    } else {
        b * 65536 + a
    }
}

/// `traceRivers(rng, part, elevOf, count, accept?, isSea?)`. `accept`: a course is kept only if
/// the world still works with it, e.g. it cuts off no bank too small to use. `is_sea`: screens
/// that are open sea, where a river may end (default: anything that is not land).
pub fn trace_rivers(
    rng: &mut Rng,
    part: &Partition,
    elev_of: &dyn Fn(usize) -> f64,
    count: usize,
    accept: Option<Accept>,
    is_sea: Option<&dyn Fn(usize) -> bool>,
) -> Vec<River> {
    let (gw, gh) = (part.gw as i64, part.gh as i64);
    let cw = gw + 1;
    let not_land = |s: usize| part.cell[s] < 0;
    let is_sea: &dyn Fn(usize) -> bool = is_sea.unwrap_or(&not_land);
    let mut taken: IndexSet<i64> = IndexSet::new(); // corners used by any river, plus their neighbours, so rivers never touch
    let mut rivers: Vec<River> = Vec::new();
    // the river ends where it meets the sea: the map edge, or a corner that touches a screen outside the land
    let edge = |cx: i64, cy: i64| {
        if cx == 0 || cy == 0 || cx == gw || cy == gh {
            return true;
        }
        for (ox, oy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            if is_sea(((cy + oy) * gw + cx + ox) as usize) {
                return true;
            }
        }
        false
    };
    // a river bed needs land on both sides
    let land = |l: Line| if part.cell[l.a] < 0 || part.cell[l.b] < 0 { None } else { Some(l) };
    // the two screens separated by the lattice step from (cx,cy) in direction d, or null if it is not an inner line
    let sides = |cx: i64, cy: i64, dx: i64, dy: i64| -> Option<Line> {
        if dx != 0 {
            let x = if dx > 0 { cx } else { cx - 1 };
            if cy < 1 || cy > gh - 1 || x < 0 || x >= gw {
                return None;
            }
            return land(Line { a: ((cy - 1) * gw + x) as usize, b: (cy * gw + x) as usize });
        }
        let y = if dy > 0 { cy } else { cy - 1 };
        if cx < 1 || cx > gw - 1 || y < 0 || y >= gh {
            return None;
        }
        land(Line { a: (y * gw + cx - 1) as usize, b: (y * gw + cx) as usize })
    };
    let level_of = |l: Line| math::min(elev_of(part.cell[l.a] as usize), elev_of(part.cell[l.b] as usize));

    // springs rise inland: corners with land all round (on a map that is mostly sea, or under a
    // world that is mostly rock, blind picks would hardly ever find one)
    let mut inland: Vec<i64> = Vec::new();
    for cy in 1..gh {
        for cx in 1..gw {
            if !edge(cx, cy) {
                inland.push(cy * cw + cx);
            }
        }
    }
    let mut tries = 0;
    while tries < count * 12 && rivers.len() < count {
        tries += 1;
        if gw < 3 || gh < 3 || inland.is_empty() {
            break;
        }
        // spring: a free inner corner, the highest of a few samples
        let mut start: i64 = -1;
        let mut start_level = -1.0;
        for _ in 0..8 {
            let c = inland[rng.int(inland.len())];
            let (cx, cy) = (c % cw, c / cw);
            if taken.contains(&c) {
                continue;
            }
            let mut best = -1.0;
            for (dx, dy) in N4 {
                if let Some(s) = sides(cx, cy, dx, dy) {
                    best = math::max(best, level_of(s));
                }
            }
            if best > start_level {
                start_level = best;
                start = c;
            }
        }
        if start < 0 {
            continue;
        }
        let mut r = River { corners: vec![start as usize], lines: vec![], level: vec![], seg: vec![] };
        let mut seen: IndexSet<i64> = IndexSet::new();
        seen.insert(start);
        let (mut cx, mut cy) = (start % cw, start / cw);
        let mut level = 99.0;
        let (mut pdx, mut pdy) = (0, 0);
        for _step in 0..(gw + gh + 8) {
            struct Opt {
                dx: i64,
                dy: i64,
                l: Line,
                lv: f64,
                w: f64,
            }
            let mut opts: Vec<Opt> = Vec::new();
            for (dx, dy) in N4 {
                let (nx, ny) = (cx + dx, cy + dy);
                let n = ny * cw + nx;
                let Some(l) = sides(cx, cy, dx, dy) else { continue };
                if seen.contains(&n) || taken.contains(&n) {
                    continue;
                }
                let lv = level_of(l);
                if lv > level {
                    continue; // water does not flow uphill
                }
                let to_edge = nx.min(ny).min(gw - nx).min(gh - ny);
                let now_edge = cx.min(cy).min(gw - cx).min(gh - cy);
                let mut w = 1.0;
                if dx == pdx && dy == pdy {
                    w *= 1.6; // keeps courses from zig-zagging
                }
                if to_edge < now_edge {
                    w *= 1.8; // rivers head for the sea
                }
                if part.cell[l.a] != part.cell[l.b] {
                    w *= 1.3; // existing borders are natural beds, but not the only ones
                }
                opts.push(Opt { dx, dy, l, lv, w });
            }
            if opts.is_empty() {
                break;
            }
            let o = rng.weighted(&opts, |x| x.w);
            cx += o.dx;
            cy += o.dy;
            pdx = o.dx;
            pdy = o.dy;
            let last = r.seg.last().copied();
            r.seg.push(if !r.level.is_empty() && o.lv < level { last.unwrap() + 1.0 } else { last.unwrap_or(0.0) });
            level = o.lv;
            r.lines.push(o.l);
            r.level.push(o.lv);
            r.corners.push((cy * cw + cx) as usize);
            seen.insert(cy * cw + cx);
            if edge(cx, cy) {
                break; // flows off the map
            }
        }
        if r.lines.len() < 3 {
            continue;
        }
        if let Some(accept) = accept {
            let mut with = rivers.clone();
            with.push(r.clone());
            if !accept(&with) {
                continue;
            }
        }
        for &c in &r.corners {
            let (x, y) = (c as i64 % cw, c as i64 / cw);
            for yy in y - 1..=y + 1 {
                for xx in x - 1..=x + 1 {
                    taken.insert(yy * cw + xx);
                }
            }
        }
        rivers.push(r);
    }
    rivers
}

/// `{ part, origin }`: a refined partition and, for each new region, the region it came from.
#[derive(Clone, Debug)]
pub struct Split {
    pub part: Partition,
    pub origin: Vec<usize>,
}

/// Regions that a river cuts in two become two regions (two banks). Returns the refined
/// partition and, for each new region, the region it came from.
pub fn split_by_rivers(part: &Partition, rivers: &[River]) -> Split {
    let (gw, gh) = (part.gw, part.gh);
    let mut wet: IndexSet<usize> = IndexSet::new();
    for r in rivers {
        for l in &r.lines {
            wet.insert(line_key(l.a, l.b));
        }
    }
    let mut cell = I16a(vec![-1; part.cell.len()]);
    let mut origin: Vec<usize> = Vec::new();
    for s in 0..cell.len() {
        if part.cell[s] < 0 || cell[s] >= 0 {
            continue;
        }
        let id = origin.len() as i16;
        origin.push(part.cell[s] as usize);
        let mut stack = vec![s];
        cell[s] = id;
        while let Some(u) = stack.pop() {
            for v in neighbours(gw, gh, u) {
                if cell[v] >= 0 || part.cell[v] != part.cell[s] || wet.contains(&line_key(u, v)) {
                    continue;
                }
                cell[v] = id;
                stack.push(v);
            }
        }
    }
    let n = origin.len();
    Split { part: finish(gw, gh, cell, n), origin }
}
