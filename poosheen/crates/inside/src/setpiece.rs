//! Puts drawings of things that belong together into rooms, each whole or not at all.

use crate::furnish::{all_passable, covered, fits, pick};
use crate::ground::paint;
use crate::make::Work;
use crate::scheme::lives;
use content::{Built, Lie, Ref, Setpiece, Stands, Thing, What};
use core_::{Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;

/// What leaves a room as its purpose has it, against the weights of all set pieces that suit it.
const NONE: f64 = 0.8;

/// Gives a room at most one of them. `used` are those the place has already: it hardly ever has the same twice.
pub fn stage(w: &mut Work, n: NodeId, used: &mut Vec<Ref<Setpiece>>, rng: &mut Rng) {
    let words = &w.cast.part[&n].words;
    let has = |t: &str| {
        w.brief.has_word(w.content, t)
            || w.theme.tags.iter().any(|x| x.0 == t)
            || w.idea.tags.iter().any(|x| x.0 == t)
    };
    let mut of: Vec<(Ref<Setpiece>, f64)> = w
        .content
        .setpieces
        .iter()
        .filter(|(_, _, s)| s.serves.iter().any(|x| words.contains(&x.0)))
        .filter(|(_, _, s)| s.only.is_empty() || s.only.iter().any(|t| has(&t.0)))
        .map(|(r, _, s)| {
            let again = if used.contains(&r) { 0.04 } else { 1.0 };
            (r, f64::from(s.weight) * lives(&s.at, has) * again)
        })
        .collect();
    // One that has no room makes way for another.
    while !of.is_empty() {
        let weights = of.iter().map(|o| o.1).chain([NONE]);
        let Some(i) = rng.weighted(weights).filter(|i| *i < of.len()) else {
            return;
        };
        let (r, _) = of.swap_remove(i);
        if lay(w, n, &w.content.setpieces[r], rng) {
            used.push(r);
            return;
        }
    }
}

enum Bit<'c> {
    /// Stays as it is, and free.
    Free,
    Accent,
    Of(&'c What),
}

fn lay(w: &mut Work, n: NodeId, s: &Setpiece, rng: &mut Rng) -> bool {
    let bits: Vec<(i32, i32, char, Bit)> = (0..)
        .zip(&s.lay)
        .flat_map(|(y, row)| (0..).zip(row.chars()).map(move |(x, c)| (x, y, c)))
        .filter(|b| b.2 != ' ')
        .map(|(x, y, c)| {
            let bit = match s.key.get(&c) {
                None => Bit::Free,
                Some(What::Accent) => Bit::Accent,
                Some(what) => Bit::Of(what),
            };
            (x, y, c, bit)
        })
        .collect();
    // Those of one letter are alike.
    let mut kinds: Vec<(char, Ref<Thing>)> = Vec::new();
    for (_, _, c, bit) in &bits {
        if let Bit::Of(what) = bit
            && !kinds.iter().any(|k| k.0 == *c)
        {
            let Some(t) = pick(w, what, rng) else {
                return false;
            };
            kinds.push((*c, t));
        }
    }
    let kind = |c: char| kinds.iter().find(|k| k.0 == c).map(|k| k.1);
    let room = &w.rooms[&n];
    let (wide, high) = (
        bits.iter().map(|b| b.0 + 1).max().unwrap_or(1),
        s.lay.len() as i32,
    );
    let middle = (room.axis(), 2 * room.at.y + room.size.1 - 1);
    let mut spots: Vec<(i64, Point)> = room
        .tiles
        .iter()
        .map(|p| Point::new(p.x - wide / 2, p.y))
        .filter(|o| match s.place {
            Lie::Head => bits
                .iter()
                .filter(|b| b.1 == 0)
                .all(|b| walled(w, n, Point::new(o.x + b.0, o.y))),
            _ => true,
        })
        .map(|o| {
            let dx = i64::from(2 * o.x + wide - 1 - middle.0);
            let dy = i64::from(2 * o.y + high - 1 - middle.1);
            let key = match s.place {
                Lie::Middle => dx * dx + dy * dy,
                Lie::Head => dx * dx,
                Lie::Anywhere => i64::from(rng.at(o.x, o.y).next_u64() as u32),
            };
            (key, o)
        })
        .collect();
    spots.sort_unstable();
    let good = spots.into_iter().map(|s| s.1).find(|o| {
        bits.iter().all(|(x, y, c, bit)| {
            let p = Point::new(o.x + x, o.y + y);
            match bit {
                Bit::Of(_) => kind(*c).is_some_and(|t| fits(w, n, t, p)),
                _ => free(w, n, p),
            }
        })
    });
    let Some(o) = good else { return false };
    let at = |b: &(i32, i32, char, Bit)| Point::new(o.x + b.0, o.y + b.1);
    // Nobody's way may be shut by it, and it may not stand in its own.
    let mut shut: Vec<Point> = Vec::new();
    let mut all: Vec<Point> = Vec::new();
    for b in &bits {
        match kind(b.2) {
            Some(t) => {
                let thing = &w.content.things[t];
                if thing.stands != Stands::Wall {
                    all.extend(covered(thing, at(b)));
                }
                if thing.solid && thing.stands == Stands::Floor {
                    shut.extend(covered(thing, at(b)));
                }
            }
            None => all.push(at(b)),
        }
    }
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    if all.len() < count || !all_passable(w, n, &shut) {
        return false;
    }
    let k = w.rooms[&n].plane;
    let seed = rng.next_u64();
    for b in &bits {
        let p = at(b);
        match (&b.3, kind(b.2)) {
            (Bit::Of(_), Some(t)) => {
                w.planes[k].put(
                    w.content,
                    t,
                    p,
                    Dir8::S,
                    seed ^ (b.0 + 64 * b.1) as u64,
                    None,
                );
            }
            (Bit::Accent, _) => {
                paint(w, n, p);
                w.planes[k].keep(p);
            }
            _ => w.planes[k].keep(p),
        }
    }
    true
}

fn free(w: &Work, n: NodeId, p: Point) -> bool {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    c.has(p) && !plane.is_kept(p) && plane.walk(p)
}

/// Whether a tile of the room lies at a wall to its north.
fn walled(w: &Work, n: NodeId, p: Point) -> bool {
    let c = &w.rooms[&n];
    let north = p.step(Dir8::N);
    let above = w.planes[c.plane].area.tile(north).and_then(Tile::whole);
    w.place.build != Built::Cavern
        && c.has(p)
        && !c.has(north)
        && matches!(
            above,
            Some(Cell {
                form: Form::Wall { .. },
                ..
            })
        )
}
