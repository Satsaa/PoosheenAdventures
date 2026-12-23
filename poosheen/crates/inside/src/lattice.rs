//! Where the rooms go. A floor is a sheet of cells whose columns and rows differ in width; a room takes one
//! cell or several in a shape of its own. Rooms that lead to each other touch, so between them is one wall.
//!
//! Every room is laid next to the one it is reached from, on any free cells there, drawn by how well it
//! sits. When a room is walled in, or the plan says so, the way goes by stairs to a new floor instead: that
//! always works, so nothing is ever thrown away.

use crate::cast::{Cast, Part};
use crate::lord::Lord;
use crate::scheme::Scheme;
use content::{Built, Content, Outline, Place, Purpose};
use core_::Rng;
use graph::grammar::{EdgeId, NodeId};
use graph::plan::Path;
use std::collections::BTreeMap;

pub type Cell = (i32, i32);

#[derive(Clone, Debug)]
pub struct Lot {
    pub floor: usize,
    pub cells: Vec<Cell>,
    pub outline: Outline,
}

/// What a cell without a room is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    Room(NodeId),
    /// Kept clear in front of a door to somewhere else.
    Clear,
}

#[derive(Clone, Debug)]
pub struct Floor {
    pub taken: BTreeMap<Cell, Taken>,
    /// Cells that may be used, when the ground plan is given.
    within: Option<Vec<Cell>>,
    widths: Rng,
    size: ((u8, u8), (u8, u8)),
    mirrored: bool,
    /// Widths given by a ground plan.
    fixed: Option<(Vec<i32>, Vec<i32>)>,
}

impl Floor {
    pub fn column(&self, i: i32) -> i32 {
        if let Some((c, _)) = &self.fixed {
            return c.get(i as usize).copied().unwrap_or(5);
        }
        let (lo, hi) = self.size.0;
        // The same to the left as to the right of the middle.
        let i = if self.mirrored { i.abs() } else { i };
        i32::from(lo) + self.widths.at(i, 0).below(usize::from(hi - lo) + 1) as i32
    }
    pub fn row(&self, j: i32) -> i32 {
        if let Some((_, r)) = &self.fixed {
            return r.get(j as usize).copied().unwrap_or(5);
        }
        let (lo, hi) = self.size.1;
        i32::from(lo) + self.widths.at(j, 1).below(usize::from(hi - lo) + 1) as i32
    }
    pub fn free(&self, c: Cell) -> bool {
        !self.taken.contains_key(&c) && self.within.as_ref().is_none_or(|w| w.contains(&c))
    }
}

/// How two rooms of the plan are joined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Join {
    /// They touch.
    Wall,
    Stairs,
}

pub struct Lattice {
    pub floors: Vec<Floor>,
    pub lots: BTreeMap<NodeId, Lot>,
    pub joins: BTreeMap<EdgeId, Join>,
}

/// Tiles from floor to floor of two rooms side by side, whatever the place: the wall of each, one tile across, and one
/// of its top between them. So a way through is a short tunnel with a door to each room.
pub const WALL: i32 = 3;

const AROUND: [Cell; 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn floor(place: &Place, plot: &[(i32, i32, i32, i32)], rng: Rng) -> Floor {
    let mut f = Floor {
        taken: BTreeMap::new(),
        within: None,
        widths: rng,
        size: place.cells,
        mirrored: rng.fork("mirror").chance(f64::from(place.symmetric)),
        fixed: None,
    };
    if place.build == Built::Home && !plot.is_empty() {
        let w = plot.iter().map(|r| r.0 + r.2).max().unwrap_or(0);
        let h = plot.iter().map(|r| r.1 + r.3).max().unwrap_or(0);
        // Cuts where the plan has corners, then again where a piece is too long. Of each piece its width,
        // where it begins and ends on the plan, and the walls between them are part of the plan too.
        let cuts = |ends: Vec<i32>, size: (u8, u8)| {
            let mut ends = ends;
            ends.sort_unstable();
            ends.dedup();
            let last = ends.last().copied().unwrap_or(0);
            let mut out = Vec::new();
            for e in ends.windows(2) {
                let long = e[1] - e[0] + if e[1] == last { WALL } else { 0 };
                let (lo, hi) = (i32::from(size.0) + WALL, i32::from(size.1) + WALL);
                let n = ((long + hi - 1) / hi).max(1);
                let n = n.min((long / lo).max(1));
                let cut = |k: i32| e[0] + long * k / n;
                out.extend(
                    (0..n).map(|k| (cut(k + 1) - cut(k) - WALL, cut(k), cut(k + 1).min(e[1]))),
                );
            }
            out
        };
        let cols = cuts(
            plot.iter()
                .flat_map(|r| [r.0, r.0 + r.2])
                .chain([0, w])
                .collect(),
            place.cells.0,
        );
        let rows = cuts(
            plot.iter()
                .flat_map(|r| [r.1, r.1 + r.3])
                .chain([0, h])
                .collect(),
            place.cells.1,
        );
        let mut within = Vec::new();
        for (j, (_, y, y1)) in rows.iter().enumerate() {
            for (i, (_, x, x1)) in cols.iter().enumerate() {
                let inside = |r: &(i32, i32, i32, i32)| {
                    r.0 <= *x && r.1 <= *y && *x1 <= r.0 + r.2 && *y1 <= r.1 + r.3
                };
                if plot.iter().any(inside) {
                    within.push((i as i32, j as i32));
                }
            }
        }
        f.within = Some(within);
        f.fixed = Some((
            cols.iter().map(|c| c.0.max(4)).collect(),
            rows.iter().map(|r| r.0.max(4)).collect(),
        ));
    }
    f
}

/// The shapes an outline can take with so many cells, all turns of it.
fn shapes(o: Outline, cells: (u8, u8)) -> Vec<Vec<Cell>> {
    let block = |w: i32, h: i32| -> Vec<Cell> {
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect()
    };
    let turned = |s: &[Cell]| -> Vec<Vec<Cell>> {
        let mut all = vec![s.to_vec()];
        for _ in 0..3 {
            let last = &all[all.len() - 1];
            let low = last.iter().map(|c| -c.1).min().unwrap_or(0);
            let mut next: Vec<Cell> = last.iter().map(|c| (-c.1 - low, c.0)).collect();
            next.sort_unstable_by_key(|c| (c.1, c.0));
            if !all.contains(&next) {
                all.push(next);
            }
        }
        all
    };
    let all: Vec<Vec<Cell>> = match o {
        Outline::Rect | Outline::Octagon => [
            (1, 1),
            (2, 1),
            (1, 2),
            (2, 2),
            (3, 2),
            (2, 3),
            (3, 3),
            (4, 2),
            (4, 3),
        ]
        .map(|(w, h)| block(w, h))
        .to_vec(),
        Outline::Long => [(2, 1), (1, 2), (3, 1), (1, 3), (4, 1)]
            .map(|(w, h)| block(w, h))
            .to_vec(),
        Outline::Ell => [
            turned(&[(0, 0), (0, 1), (1, 1)]),
            turned(&[(0, 0), (0, 1), (0, 2), (1, 2)]),
        ]
        .concat(),
        Outline::Tee => turned(&[(0, 0), (1, 0), (2, 0), (1, 1)]),
        Outline::Cross => vec![vec![(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)]],
        Outline::Ring => {
            let mut b = block(3, 3);
            b.retain(|c| *c != (1, 1));
            vec![b]
        }
    };
    let fits = |s: &Vec<Cell>| (usize::from(cells.0)..=usize::from(cells.1)).contains(&s.len());
    let some: Vec<_> = all.iter().filter(|s| fits(s)).cloned().collect();
    // An outline that needs more cells than were asked for keeps its smallest.
    if some.is_empty() {
        all.into_iter().take(4).collect()
    } else {
        some
    }
}

/// How well cells suit a room with these free tiles across and down, 1 for exactly. What is too small is worse than
/// what is too large: no lord fits into half of what it needs.
fn snug(f: &Floor, cells: &[Cell], (w, h): (i32, i32)) -> f64 {
    let long = |all: Vec<i32>, of: &dyn Fn(i32) -> i32| {
        let (lo, hi) = (all.iter().min(), all.iter().max());
        let (lo, hi) = (*lo.unwrap_or(&0), *hi.unwrap_or(&0));
        (lo..=hi).map(of).sum::<i32>() + (hi - lo) * (WALL + 1)
    };
    let off = |is: i32, asked: i32| {
        let by = f64::from(is - asked) / f64::from(asked.max(1));
        match by {
            by if by < -0.25 => 2.0 - by,
            by if by < 0.0 => -2.2 * by,
            by => by,
        }
    };
    let wide = long(cells.iter().map(|c| c.0).collect(), &|i| f.column(i));
    let deep = long(cells.iter().map(|c| c.1).collect(), &|j| f.row(j));
    libm::exp(-7.0 * (off(wide, w) + off(deep, h)))
}

/// What an outline can be for a room: any block for one with measures of its own, else as its purpose says.
fn outlines(l: &Layout, n: NodeId, p: &Purpose) -> (Vec<(Outline, f32)>, (u8, u8)) {
    if !l.lords.contains_key(&n) {
        return (p.outlines.clone(), p.cells);
    }
    let whole = |o: &&(Outline, f32)| matches!(o.0, Outline::Rect | Outline::Octagon);
    let mut all: Vec<_> = p.outlines.iter().filter(whole).copied().collect();
    if all.is_empty() {
        all.push((Outline::Rect, 1.0));
    }
    (all, (1, 12))
}

fn asked(l: &Layout, n: NodeId) -> Option<(i32, i32)> {
    let size = l.lords.get(&n)?.arena.size;
    Some((i32::from(size.0), i32::from(size.1)))
}

/// What a way asks of where its rooms lie.
pub struct Wish<'a> {
    /// The room beyond lies north of the one before it, with a wall long enough for a great door.
    pub north: &'a dyn Fn(&Path) -> bool,
}

pub struct Layout<'a> {
    pub content: &'a Content,
    pub place: &'a Place,
    pub plot: &'a [(i32, i32, i32, i32)],
    pub scheme: &'a Scheme,
    pub cast: &'a Cast,
    /// Rooms made for a fight, which have to have its measures.
    pub lords: &'a BTreeMap<NodeId, Lord>,
    pub wish: Wish<'a>,
    /// Places with a door to the outside in their south wall.
    pub south: &'a [NodeId],
}

pub fn lay(l: &Layout, rng: &Rng) -> Lattice {
    let plan = &l.scheme.plan;
    let mut out = Lattice {
        floors: vec![floor(l.place, l.plot, rng.fork("floor").nth(0))],
        lots: BTreeMap::new(),
        joins: BTreeMap::new(),
    };
    let story = |n: NodeId| {
        plan.get(n)
            .is_some_and(|s| s.words.iter().any(|w| w == "below" || w == "above"))
    };
    for (n, before) in &l.cast.order {
        let mut rng = rng.fork("lot").nth(u64::from(n.0));
        let part = &l.cast.part[n];
        let purpose = &l.content.rooms[part.purpose];
        let before = before.filter(|b| out.lots.contains_key(b));
        let edge = before.and_then(|b| {
            let e = plan
                .at(*n)
                .find(|(_, e)| !e.data.sight && (e.from == b || e.to == b));
            Some((b, e?.0))
        });
        // Those that share a storey, when a stair has led there already.
        let lot = match edge {
            Some((b, e)) if !(story(*n) && !story(b)) => {
                let at = beside(l, &out, *n, b, e, part, purpose, &mut rng);
                if at.is_some() {
                    out.joins.insert(e, Join::Wall);
                }
                at
            }
            _ => None,
        };
        let lot = lot.unwrap_or_else(|| {
            if let Some((_, e)) = edge {
                out.joins.insert(e, Join::Stairs);
            }
            let f = if out.lots.is_empty() {
                0
            } else {
                out.floors.len()
            };
            if f > 0 {
                let new = floor(l.place, l.plot, rng.fork("floor").nth(f as u64));
                out.floors.push(new);
            }
            alone(l, &out.floors[f], f, *n, purpose, &mut rng)
        });
        for c in &lot.cells {
            out.floors[lot.floor].taken.insert(*c, Taken::Room(*n));
        }
        let arrives = !matches!(edge, Some((_, e)) if out.joins[&e] == Join::Wall);
        if l.south.contains(n) || arrives {
            clear_south(&mut out.floors[lot.floor], &lot);
        }
        out.lots.insert(*n, lot);
    }
    // Ways besides the ones the rooms were laid along.
    for (e, x) in plan.edges() {
        if out.joins.contains_key(&e) {
            continue;
        }
        let (a, b) = (&out.lots[&x.from], &out.lots[&x.to]);
        if a.floor == b.floor && touch(a, b) {
            out.joins.insert(e, Join::Wall);
        }
    }
    if l.place.build == Built::Home {
        fill_up(l, &mut out);
    }
    out
}

/// A room on a floor of its own.
fn alone(l: &Layout, f: &Floor, floor: usize, n: NodeId, p: &Purpose, rng: &mut Rng) -> Lot {
    let mut all: Vec<(Lot, f64)> = Vec::new();
    let (kinds, many) = outlines(l, n, p);
    for (o, w) in &kinds {
        let shapes = shapes(*o, many);
        for s in &shapes {
            let places: Vec<Cell> = match &f.within {
                Some(w) => w.clone(),
                // In the middle, for what is mirrored around it.
                None => vec![(-(s.iter().map(|c| c.0).max().unwrap_or(0) + 1) / 2, 0)],
            };
            let low = f.within.iter().flatten().map(|c| c.1).max().unwrap_or(0);
            for at in places {
                let cells: Vec<Cell> = s.iter().map(|c| (c.0 + at.0, c.1 + at.1)).collect();
                if cells.iter().all(|c| f.free(*c)) {
                    // A house is entered from the front.
                    let front = if f.within.is_some() && !cells.iter().any(|c| c.1 == low) {
                        0.02
                    } else {
                        1.0
                    };
                    let fits = asked(l, n).map_or(1.0, |a| snug(f, &cells, a));
                    let lot = Lot {
                        floor,
                        cells,
                        outline: *o,
                    };
                    all.push((lot, f64::from(*w) * front * fits / shapes.len() as f64));
                }
            }
        }
    }
    match rng.weighted(all.iter().map(|a| a.1)) {
        Some(i) => all.swap_remove(i).0,
        None => Lot {
            floor,
            cells: vec![
                f.within
                    .as_ref()
                    .and_then(|w| w.last().copied())
                    .unwrap_or((0, 0)),
            ],
            outline: Outline::Rect,
        },
    }
}

fn clear_south(f: &mut Floor, lot: &Lot) {
    // The lowest cells nearest the middle.
    let low = lot.cells.iter().map(|c| c.1).max().unwrap_or(0);
    if f.within.is_some() {
        return;
    }
    for c in lot.cells.iter().filter(|c| c.1 == low) {
        f.taken.entry((c.0, c.1 + 1)).or_insert(Taken::Clear);
    }
}

fn touch(a: &Lot, b: &Lot) -> bool {
    a.cells.iter().any(|c| {
        AROUND
            .iter()
            .any(|d| b.cells.contains(&(c.0 + d.0, c.1 + d.1)))
    })
}

/// Ways of a place still to be laid out.
fn pending(l: &Layout, out: &Lattice, n: NodeId) -> usize {
    l.scheme
        .plan
        .at(n)
        .filter(|(_, e)| {
            let m = if e.from == n { e.to } else { e.from };
            !e.data.sight && !out.lots.contains_key(&m)
        })
        .count()
}

fn beside(
    l: &Layout,
    out: &Lattice,
    n: NodeId,
    before: NodeId,
    edge: EdgeId,
    _part: &Part,
    purpose: &Purpose,
    rng: &mut Rng,
) -> Option<Lot> {
    let plan = &l.scheme.plan;
    let from = &out.lots[&before];
    let f = &out.floors[from.floor];
    let path = &plan.edge(edge)?.data;
    let north = (l.wish.north)(path) && plan.edge(edge)?.to == n;
    let south = l.south.contains(&n);
    let partners: Vec<&Lot> = plan
        .at(n)
        .filter_map(|(_, e)| out.lots.get(if e.from == n { &e.to } else { &e.from }))
        .filter(|p| p.floor == from.floor)
        .collect();
    let crowd: Vec<(NodeId, usize)> = out
        .lots
        .iter()
        .filter(|(_, x)| x.floor == from.floor)
        .map(|(m, _)| (*m, pending(l, out, *m) - usize::from(*m == before)))
        .filter(|(_, k)| *k > 0)
        .collect();
    let own = pending(l, out, n);
    let sides: Vec<Cell> = {
        let mut s: Vec<Cell> = from
            .cells
            .iter()
            .flat_map(|c| AROUND.map(|d| (c.0 + d.0, c.1 + d.1)))
            .filter(|c| f.free(*c))
            .collect();
        s.sort_unstable();
        s.dedup();
        s
    };
    let consider = |all: &mut Vec<(Lot, f64)>, o: Outline, w: f64, shapes: &[Vec<Cell>]| {
        for s in shapes {
            let mut seen: Vec<Cell> = Vec::new();
            for side in &sides {
                for anchor in s {
                    let by = (side.0 - anchor.0, side.1 - anchor.1);
                    if seen.contains(&by) {
                        continue;
                    }
                    seen.push(by);
                    let cells: Vec<Cell> = s.iter().map(|c| (c.0 + by.0, c.1 + by.1)).collect();
                    if !cells.iter().all(|c| f.free(*c)) {
                        continue;
                    }
                    let has = |c: &Cell| cells.contains(c);
                    // What a great door needs: straight north of the room before.
                    let above = from.cells.iter().filter(|c| has(&(c.0, c.1 - 1))).count();
                    if north && above == 0 {
                        continue;
                    }
                    let low = cells.iter().map(|c| c.1).max().unwrap_or(0);
                    let below_free = cells
                        .iter()
                        .filter(|c| c.1 == low)
                        .any(|c| !matches!(f.taken.get(&(c.0, c.1 + 1)), Some(Taken::Room(_))));
                    if south && !below_free {
                        continue;
                    }
                    let mut score = 0.0;
                    let round: Vec<Cell> = {
                        let mut r: Vec<Cell> = cells
                            .iter()
                            .flat_map(|c| AROUND.map(|d| (c.0 + d.0, c.1 + d.1)))
                            .filter(|c| !has(c))
                            .collect();
                        r.sort_unstable();
                        r.dedup();
                        r
                    };
                    let near = round
                        .iter()
                        .filter(|c| matches!(f.taken.get(c), Some(Taken::Room(_))))
                        .count();
                    let open = round.iter().filter(|c| f.free(**c)).count();
                    // Close to the others, but with room for what is still to come.
                    score += 0.35 * near as f64;
                    if open < own {
                        score -= 5.0 * (own - open) as f64;
                    }
                    for (m, k) in &crowd {
                        let left = out.lots[m]
                            .cells
                            .iter()
                            .flat_map(|c| AROUND.map(|d| (c.0 + d.0, c.1 + d.1)))
                            .filter(|c| f.free(*c) && !has(c))
                            .count();
                        if left < *k {
                            score -= 4.0 * (*k - left) as f64;
                        }
                    }
                    // Next to everything it leads to.
                    let lot = Lot {
                        floor: from.floor,
                        cells: cells.clone(),
                        outline: o,
                    };
                    score += 3.0 * partners.iter().filter(|p| touch(&lot, p)).count() as f64;
                    // A side room left for one right.
                    if f.mirrored {
                        let wide = cells.iter().map(|c| c.0).max().unwrap_or(0)
                            + cells.iter().map(|c| c.0).min().unwrap_or(0);
                        let twin = cells
                            .iter()
                            .filter(|c| matches!(f.taken.get(&(-c.0, c.1)), Some(Taken::Room(_))))
                            .count();
                        score += if wide == 0 { 1.2 } else { twin as f64 * 0.9 };
                    }
                    // Not a string of rooms into the distance.
                    let far = cells
                        .iter()
                        .map(|c| f64::from(c.0.abs()) * 0.8 + f64::from(c.1.abs()))
                        .fold(0.0, f64::max);
                    score -= 0.18 * far;
                    let fits = asked(l, n).map_or(1.0, |a| snug(f, &cells, a));
                    all.push((lot, w / s.len() as f64 * libm::exp(score) * fits));
                }
            }
        }
    };
    let mut all: Vec<(Lot, f64)> = Vec::new();
    let (kinds, many) = outlines(l, n, purpose);
    for (o, w) in &kinds {
        let s = shapes(*o, many);
        consider(&mut all, *o, f64::from(*w) / s.len() as f64, &s);
    }
    if all.is_empty() {
        // Smaller than wished for is better than another floor.
        consider(
            &mut all,
            Outline::Rect,
            1.0,
            &[vec![(0, 0), (1, 0)], vec![(0, 0), (0, 1)], vec![(0, 0)]],
        );
    }
    let i = rng.weighted(all.iter().map(|a| a.1))?;
    Some(all.swap_remove(i).0)
}

/// Gives cells of a ground plan that no room took to a neighbour, the smallest first, so that the rooms
/// fill the house.
fn fill_up(l: &Layout, out: &mut Lattice) {
    for k in 0..out.floors.len() {
        loop {
            let f = &out.floors[k];
            let mut best: Option<(usize, NodeId, Cell)> = None;
            for c in f
                .within
                .iter()
                .flatten()
                .filter(|c| !f.taken.contains_key(c))
            {
                for d in AROUND {
                    if let Some(Taken::Room(n)) = f.taken.get(&(c.0 + d.0, c.1 + d.1)) {
                        let size = out.lots[n].cells.len();
                        if best.is_none_or(|b| (size, *n, *c) < b) {
                            best = Some((size, *n, *c));
                        }
                    }
                }
            }
            let Some((_, n, c)) = best else { break };
            out.floors[k].taken.insert(c, Taken::Room(n));
            if let Some(lot) = out.lots.get_mut(&n) {
                lot.cells.push(c);
            }
        }
    }
    let _ = l;
}
