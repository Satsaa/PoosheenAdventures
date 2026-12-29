//! Which way seats look: to the table they stand at, to the fire they stand round, or away from the wall behind them.

use crate::{Ref, Set, Thing};
use core_::{Area, Dir8, Form, Placed, Point, Tile};

/// The nearest tile of a thing, from another.
fn nearest(t: &Placed, p: Point) -> Point {
    let far = |n: u16| i32::from(n.max(1)) - 1;
    Point::new(
        p.x.clamp(t.at.x, t.at.x + far(t.span.0)),
        p.y.clamp(t.at.y, t.at.y + far(t.span.1)),
    )
}

/// The one of the eight ways that comes nearest to so many tiles east and south. Not of none.
fn way(dx: i32, dy: i32) -> Dir8 {
    let (ax, ay) = (dx.abs(), dy.abs());
    let x = if ax * 2 > ay { dx.signum() } else { 0 };
    let y = if ay * 2 > ax { dy.signum() } else { 0 };
    let is = |d: &Dir8| d.delta() == (x, y);
    Dir8::ALL.into_iter().find(is).unwrap_or(Dir8::S)
}

/// Turns every seat of an area to what it stands at. See [`Thing::turns`] and [`Thing::gathers`].
pub fn turn_seats(area: &mut Area, things: &Set<Thing>) {
    let known = |t: &Placed| {
        (usize::from(t.thing) < things.len()).then(|| &things[Ref::<Thing>::new(t.thing)])
    };
    // A longer one would no longer cover its own tiles.
    let seat = |t: &Placed| t.span == (1, 1) && known(t).is_some_and(|k| k.turns);
    if !area.things.iter().any(seat) {
        return;
    }
    let gather: Vec<(usize, i32)> = (area.things.iter().enumerate())
        .filter_map(|(i, t)| Some((i, i32::from(known(t)?.gathers))))
        .filter(|g| g.1 > 0)
        .collect();
    for i in 0..area.things.len() {
        let t = &area.things[i];
        if !seat(t) {
            continue;
        }
        let (at, level) = (t.at, t.level);
        let floor = |p: Point| {
            area.tile(p)
                .and_then(Tile::whole)
                .is_some_and(|c| c.form == Form::Floor && c.level == level)
        };
        // Nobody looks through a wall.
        let sees = |q: Point| {
            let (dx, dy) = (q.x - at.x, q.y - at.y);
            let n = dx.abs().max(dy.abs());
            (1..n).all(|k| {
                let part = |d: i32| (2 * d * k + n * d.signum()) / (2 * n);
                floor(Point::new(at.x + part(dx), at.y + part(dy)))
            })
        };
        let to = gather
            .iter()
            .filter(|g| g.0 != i && area.things[g.0].level == level)
            .map(|(k, far)| (nearest(&area.things[*k], at), *far))
            .filter(|(q, far)| *q != at && (q.x - at.x).abs().max((q.y - at.y).abs()) <= *far)
            // The nearest, and of two as near the one that draws from farther.
            .min_by_key(|(q, far)| {
                let (dx, dy) = (q.x - at.x, q.y - at.y);
                (dx * dx + dy * dy, -far)
            })
            .filter(|(q, _)| sees(*q));
        let facing = match to {
            Some((q, _)) => way(q.x - at.x, q.y - at.y),
            // With its back to the wall. To the north of it that is how it stands anyway.
            None => {
                let wall = |d: Dir8| {
                    let cells = area.tile(at.step(d)).map(|t| t.cells);
                    cells.is_some_and(|c| c.iter().any(|c| matches!(c.form, Form::Wall { .. })))
                };
                let backs = [Dir8::W, Dir8::E, Dir8::S];
                let back = |d: &Dir8| wall(*d) && floor(at.step(d.opposite()));
                match backs.into_iter().find(back) {
                    Some(d) if !wall(Dir8::N) => d.opposite(),
                    _ => continue,
                }
            }
        };
        area.things[i].facing = facing;
    }
}

#[cfg(test)]
mod tests {
    use super::way;
    use core_::Dir8;

    #[test]
    fn a_seat_looks_the_way_that_comes_nearest() {
        for d in Dir8::ALL {
            let (x, y) = d.delta();
            assert_eq!(way(x, y), d);
            assert_eq!(way(3 * x, 3 * y), d);
        }
        assert_eq!(way(3, 1), Dir8::E);
        assert_eq!(way(-1, -2), Dir8::N);
        assert_eq!(way(-2, 3), Dir8::SW);
    }
}
