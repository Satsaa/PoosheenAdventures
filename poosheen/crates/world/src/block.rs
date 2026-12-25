//! What blocks a river: a line of things from bank to bank, square to the way the water runs. Nobody is shut out by
//! one, for it only comes where one can walk round it on both sides, and never on the water of a boat between its docks.

use crate::build::apart;
use crate::dress::{parts, place};
use crate::field::{Field, NONE, bodies, flood, whole};
use crate::plan::Plan;
use content::{Blockage, Content, Ref, Thing, weigh};
use core_::{Dir8, Form, Point, Rng};
use pact::Use;
use std::collections::BTreeSet;

/// Two of them are at least so many tiles apart.
const APART: i32 = 40;
/// The river goes straight on for so many tiles above and below. Few do so for longer.
const STEADY: i32 = 1;
/// Nothing else that was put down is so close: bridges, docks, what stands on a bank.
const CLEAR: i32 = 2;

/// A row of water across a river.
struct Row {
    /// From one bank to the other.
    tiles: Vec<Point>,
    /// The first ground on both sides.
    banks: [Point; 2],
}

/// The row through a tile, if it is the middle one of it.
fn row(f: &Field, p: Point) -> Option<Row> {
    let flow = f.area.flow_at(p)?;
    let level = f.level(p);
    let wet = |q: Point| {
        let c = f.area.tile(q).and_then(whole);
        let liquid = c.is_some_and(|c| matches!(c.form, Form::Liquid { .. }) && c.level == level);
        liquid && f.area.flow_at(q) == Some(flow)
    };
    // A slanted bank goes through the middle of tiles.
    let cut = |q: Point| {
        f.area.tile(q).is_some_and(|t| {
            let fits = |c: &core_::Cell| {
                matches!(c.form, Form::Liquid { .. } | Form::Floor) && c.level == level
            };
            whole(t).is_none() && t.cells.iter().all(fits)
        })
    };
    if !wet(p) {
        return None;
    }
    let side = |d: Dir8| {
        let (mut out, mut q) = (Vec::new(), p.step(d));
        while wet(q) {
            out.push(q);
            q = q.step(d);
        }
        let long = out.len();
        if cut(q) {
            out.push(q);
            q = q.step(d);
        }
        (f.zone_at(q) != NONE && f.level(q) == level).then_some((out, long, q))
    };
    let (mut tiles, left, a) = side(flow.turn(-2))?;
    let (right, long, b) = side(flow.turn(2))?;
    if left != long && left != long + 1 {
        return None;
    }
    tiles.reverse();
    tiles.push(p);
    tiles.extend(right);
    Some(Row {
        tiles,
        banks: [a, b],
    })
}

/// Whether the river keeps its way above and below, between banks that one can walk along.
fn steady(f: &Field, p: Point, here: &Row) -> bool {
    let Some(flow) = f.area.flow_at(p) else {
        return false;
    };
    let (dx, dy) = flow.delta();
    (-STEADY..=STEADY).all(|n| {
        let along = |q: Point| Point::new(q.x + dx * n, q.y + dy * n);
        let same = |q: Point| {
            let c = f.area.tile(along(q)).and_then(whole);
            c.is_some_and(|c| matches!(c.form, Form::Liquid { .. }) && c.level == f.level(p))
        };
        let wet = |q: &Point| f.area.tile(*q).and_then(whole).is_none() || same(*q);
        let walked = |q: Point| {
            let use_ = f.use_at(along(q));
            use_ != Use::Taken && f.zone_at(along(q)) == f.zone_at(q)
        };
        f.area.flow_at(along(p)) == Some(flow)
            && here.tiles.iter().all(wet)
            && here.banks.iter().all(|q| walked(*q))
    })
}

/// Tiles too close to something for anything to lie across the water there.
fn near(f: &Field) -> Vec<bool> {
    let mut out = vec![false; f.area.tiles.len()];
    let mut mark = |at: Point, w: i32, h: i32, far: i32| {
        for y in at.y - far..at.y + h + far {
            for x in at.x - far..at.x + w + far {
                let p = Point::new(x, y);
                if f.area.has(p) {
                    out[f.area.index(p)] = true;
                }
            }
        }
    };
    for t in &f.area.things {
        let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
        // Slanted ones reach as far as they are long.
        let long = if t.facing.diagonal() { w.max(h) } else { 0 };
        mark(t.at, w, h, CLEAR + long);
    }
    for p in &f.over {
        mark(*p, 1, 1, CLEAR);
    }
    out
}

/// Whether one still gets from a tile of water to another when some are shut.
fn joined(f: &Field, from: Point, to: Point, shut: &BTreeSet<Point>) -> bool {
    let wet = |p: Point| {
        let c = f.area.tile(p).and_then(whole);
        let c = c.filter(|c| matches!(c.form, Form::Liquid { .. }));
        c.is_some_and(|c| c.level == f.level(from)) && !shut.contains(&p)
    };
    let mut met = false;
    let mut seen = vec![false; f.area.tiles.len()];
    flood(from, &mut seen, &f.area, wet, |p| met |= p == to);
    met
}

/// Lays what blocks rivers across them, each where the country suits it.
pub fn rivers(plan: &mut Plan) {
    let content = plan.content;
    let rng = plan.rng.fork("blockages");
    for k in 0..plan.fields.len() {
        let rng = rng.nth(k as u64);
        let f = &mut plan.fields[k];
        if f.area.flow.iter().all(Option::is_none) {
            continue;
        }
        let near = near(f);
        let waters = bodies(&f.area);
        // From dock to dock, with the water between.
        let boats: Vec<(Point, Point, u32)> = (plan.ends.iter())
            .filter(|e| e.0.0 == k && e.1.0 == k)
            .map(|e| (e.0.1, e.1.1, waters[f.area.index(e.0.1)]))
            .filter(|(_, to, water)| *water != 0 && waters[f.area.index(*to)] == *water)
            .collect();
        let mut laid: Vec<Point> = Vec::new();
        let mut shut: BTreeSet<Point> = BTreeSet::new();
        for i in 0..f.area.tiles.len() as i32 {
            let p = Point::new(i % f.area.w, i / f.area.w);
            let Some(row) = row(f, p) else { continue };
            let taken = |q: &Point| near[f.area.index(*q)];
            if laid.iter().any(|q| apart(*q, p) < APART)
                || row.tiles.iter().chain(&row.banks).any(taken)
                || !steady(f, p, &row)
            {
                continue;
            }
            let mut r = rng.at(p.x, p.y);
            let Some(b) = choose(f, content, &row, &mut r) else {
                continue;
            };
            let mut closed = shut.clone();
            closed.extend(&row.tiles);
            let water = waters[f.area.index(p)];
            let mut own = boats.iter().filter(|b| b.2 == water);
            if own.all(|(from, to, _)| joined(f, *from, *to, &closed)) {
                lay(f, content, b, &row, &mut r);
                laid.push(p);
                shut = closed;
            }
        }
    }
}

/// What blocks the river here, if anything does.
fn choose<'c>(f: &Field, content: &'c Content, row: &Row, r: &mut Rng) -> Option<&'c Blockage> {
    let words = f.words(content, row.banks[0]);
    let has = |w: &str| words.iter().any(|x| x == w);
    let often = |b: &Blockage| {
        let wide = usize::from(b.wide.0)..=usize::from(b.wide.1);
        let out = b.never.iter().any(|w| has(w))
            || !b.only.is_empty() && !b.only.iter().any(|w| has(w))
            || !wide.contains(&row.tiles.len());
        if out {
            0.0
        } else {
            f64::from(b.often) / 100.0 * weigh(&b.at, has)
        }
    };
    let all: Vec<f64> = content.blockages.iter().map(|b| often(b.2)).collect();
    if !r.chance(all.iter().sum()) {
        return None;
    }
    let i = r.weighted(all)?;
    content.blockages.iter().nth(i).map(|b| b.2)
}

fn lay(f: &mut Field, content: &Content, b: &Blockage, row: &Row, r: &mut Rng) {
    let Some(flow) = f.area.flow_at(row.tiles[row.tiles.len() / 2]) else {
        return;
    };
    let put = |f: &mut Field, t: Ref<Thing>, p: Point, r: &mut Rng| {
        let n = place(f, content, t, p, r.next_u64());
        f.area.things[n].facing = flow;
        // It is water still, and nothing else goes there.
        f.set(p, Use::Taken);
    };
    for p in &row.tiles {
        if let Some(i) = r.weighted(b.of.iter().map(|o| f64::from(o.1))) {
            put(f, b.of[i].0, *p, r);
        }
    }
    let mut free: Vec<Point> = row.tiles.iter().map(|p| p.step(flow.opposite())).collect();
    free.retain(|p| {
        let c = f.area.tile(*p).and_then(whole);
        c.is_some_and(|c| matches!(c.form, Form::Liquid { .. }))
    });
    for (t, many) in &b.above {
        for _ in 0..r.poisson(f64::from(*many)).min(free.len()) {
            let p = free.swap_remove(r.below(free.len()));
            put(f, *t, p, r);
        }
    }
    let (dx, dy) = flow.delta();
    for (t, many) in &b.banks {
        for _ in 0..r.poisson(f64::from(*many)) {
            // Up to two tiles along the river and as many away from it.
            let side = r.below(2);
            let away = flow.turn(if side == 0 { -2 } else { 2 }).delta();
            let (n, m) = (r.below(5) as i32 - 2, r.below(3) as i32);
            let end = row.banks[side];
            let p = Point::new(end.x + dx * n + away.0 * m, end.y + dy * n + away.1 * m);
            let same = f.use_at(p) == Use::Free && f.zone_at(p) == f.zone_at(end);
            if same && !(content.things[*t].solid && parts(f, p, 1, 1)) {
                place(f, content, *t, p, r.next_u64());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Area, AreaKind, Cell, Tile};

    /// Ground with a river of four tiles through it, east or slanting south-east, whose banks are cut there.
    fn river(slanted: bool) -> Field {
        let mut area = Area::new("", AreaKind::Surface, 24, 24);
        area.flow = vec![None; area.tiles.len()];
        let of = |wet| Cell {
            form: if wet {
                Form::Liquid { depth: 1 }
            } else {
                Form::Floor
            },
            level: 0,
            material: 0,
        };
        for i in 0..area.tiles.len() {
            let (x, y) = (i as i32 % 24, i as i32 / 24);
            let off = if slanted { x - y } else { y - 10 };
            let wet = if slanted {
                off.abs() < 4
            } else {
                (0..4).contains(&off)
            };
            area.tiles[i] = Tile::all(of(wet));
            if slanted && off.abs() == 4 {
                // North, east, south and west of the tile's middle.
                area.tiles[i].cells = [off < 0, off < 0, off > 0, off > 0].map(of);
            }
            let flow = if slanted { Dir8::SE } else { Dir8::E };
            area.flow[i] = (wet || slanted && off.abs() == 4).then_some(flow);
        }
        let mut f = Field::new(area, false);
        let zones: Vec<u32> = (f.uses.iter())
            .map(|u| if *u == Use::Free { 0 } else { NONE })
            .collect();
        f.zone = zones;
        f
    }

    #[test]
    fn a_row_goes_from_bank_to_bank_however_the_river_runs() {
        for slanted in [false, true] {
            let f = river(slanted);
            let of = |i: i32| Point::new(i % 24, i / 24);
            let mut met = 0;
            for p in (0..24 * 24).map(of) {
                let Some(r) = row(&f, p) else { continue };
                if !steady(&f, p, &r) {
                    continue;
                }
                met += 1;
                let mut all = vec![r.banks[0]];
                all.extend(&r.tiles);
                all.push(r.banks[1]);
                assert!(all.windows(2).all(|w| apart(w[0], w[1]) == 1), "{all:?}");
                // What lies there parts the water above from that below.
                let flow = f.area.flow_at(p).unwrap();
                let shut: BTreeSet<Point> = r.tiles.iter().copied().collect();
                let (up, down) = (p.step(flow.opposite()), p.step(flow));
                assert!(joined(&f, up, down, &BTreeSet::new()));
                assert!(!joined(&f, up, down, &shut), "{all:?}");
            }
            assert!(met > 5, "{met} rows, slanted: {slanted}");
        }
    }
}
