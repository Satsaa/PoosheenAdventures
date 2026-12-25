//! Puts drawings of things that belong together into rooms, each whole or not at all.

use crate::furnish::{all_passable, covered, fits, pick};
use crate::ground::paint;
use crate::make::Work;
use crate::scheme::lives;
use content::{Built, Household, Lie, Ref, Setpiece, Stands, Stood, Thing, What};
use core_::{Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;

/// What leaves a room as its purpose has it, against the weights of all set pieces that suit it.
const NONE: f64 = 0.8;
/// Tiles of floor for one more chance at one, where the purpose does not say.
const ROOM: usize = 60;

/// Gives a room as many of them as its purpose says for its size, or else maybe one, and maybe more in a large one.
/// `used` are those the place has already: it hardly ever has the same twice.
pub fn stage(
    w: &mut Work,
    n: NodeId,
    household: Option<&Household>,
    used: &mut Vec<Ref<Setpiece>>,
    rng: &mut Rng,
) {
    let words = &w.cast.part[&n].words;
    let has = |t: &str| {
        household.is_some_and(|h| h.tags.iter().any(|x| x.0 == t))
            || w.brief.has_word(w.content, t)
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
    let each = w.content.rooms[w.rooms[&n].purpose].pieces;
    let tiles = w.rooms[&n].tiles.len();
    let mut left = 1 + if each > 0.0 {
        (tiles as f32 / each) as usize
    } else {
        tiles / ROOM
    };
    // A room that is to be full of them does not go without.
    let none = if each > 0.0 { 0.0 } else { NONE };
    // One that has no room makes way for another.
    while left > 0 && !of.is_empty() {
        let weights = of.iter().map(|o| o.1).chain([none]);
        let Some(i) = rng.weighted(weights) else {
            return;
        };
        if i == of.len() {
            left -= 1;
            continue;
        }
        let (r, _) = of.swap_remove(i);
        if let Some(middle) = lay(w, n, &w.content.setpieces[r], rng) {
            let plane = w.rooms[&n].plane as u32;
            w.stood.push(Stood::of(r, (plane, middle)));
            used.push(r);
            left -= 1;
        }
    }
}

enum Bit<'c> {
    /// Stays as it is, and free.
    Free,
    Accent,
    Of(&'c What),
}

/// A tile of a drawing.
struct Tiled<'c> {
    at: (i32, i32),
    letter: char,
    bit: Bit<'c>,
    /// It is of what lies beneath the rest.
    under: bool,
}

/// Gives the middle of it.
fn lay(w: &mut Work, n: NodeId, s: &Setpiece, rng: &mut Rng) -> Option<Point> {
    let read = |rows: &[String], under: bool| {
        let mut out = Vec::new();
        for (y, row) in (0..).zip(rows) {
            for (x, letter) in (0..).zip(row.chars()).filter(|c| c.1 != ' ') {
                let bit = match s.key.get(&letter) {
                    // Beneath it nothing is left free: that is said above.
                    None if under => continue,
                    None => Bit::Free,
                    Some(What::Accent) => Bit::Accent,
                    Some(what) => Bit::Of(what),
                };
                out.push(Tiled {
                    at: (x, y),
                    letter,
                    bit,
                    under,
                });
            }
        }
        out
    };
    let mut bits = read(&s.under, true);
    bits.extend(read(&s.lay, false));
    // Those of one letter are alike.
    let mut kinds: Vec<(char, Ref<Thing>)> = Vec::new();
    for b in &bits {
        if let Bit::Of(what) = b.bit
            && !kinds.iter().any(|k| k.0 == b.letter)
        {
            let t = pick(w, what, rng)?;
            kinds.push((b.letter, t));
        }
    }
    let kind = |c: char| kinds.iter().find(|k| k.0 == c).map(|k| k.1);
    let on_wall =
        |b: &Tiled| kind(b.letter).is_some_and(|t| w.content.things[t].stands == Stands::Wall);
    // The row that lies by the wall: the second when the first is in it.
    let head = i32::from(bits.iter().any(|b| b.at.1 == 0 && on_wall(b)));
    let room = &w.rooms[&n];
    let (wide, high) = (
        bits.iter().map(|b| b.at.0 + 1).max().unwrap_or(1),
        s.lay.len() as i32,
    );
    let middle = (room.axis(), 2 * room.at.y + room.size.1 - 1);
    let mut spots: Vec<(i64, Point)> = room
        .tiles
        .iter()
        .map(|p| Point::new(p.x - wide / 2, p.y - head))
        .filter(|o| match s.place {
            Lie::Head => bits
                .iter()
                .filter(|b| b.at.1 == head)
                .all(|b| walled(w, n, Point::new(o.x + b.at.0, o.y + head))),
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
        bits.iter().all(|b| {
            let p = Point::new(o.x + b.at.0, o.y + b.at.1);
            match b.bit {
                Bit::Of(_) => kind(b.letter).is_some_and(|t| fits(w, n, t, p)),
                _ => free(w, n, p),
            }
        })
    });
    let o = good?;
    let at = |b: &Tiled| Point::new(o.x + b.at.0, o.y + b.at.1);
    // Nobody's way may be shut by it, and it may not stand in its own.
    let mut shut: Vec<Point> = Vec::new();
    let mut all: Vec<Point> = Vec::new();
    for b in &bits {
        match kind(b.letter) {
            Some(t) => {
                let thing = &w.content.things[t];
                if thing.stands != Stands::Wall && !b.under {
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
        return None;
    }
    let k = w.rooms[&n].plane;
    let seed = rng.next_u64();
    for b in &bits {
        let p = at(b);
        match (&b.bit, kind(b.letter)) {
            (Bit::Of(_), Some(t)) => {
                let own = seed ^ (b.at.0 + 64 * b.at.1) as u64;
                w.planes[k].put(w.content, t, p, Dir8::S, own, None);
            }
            (Bit::Accent, _) => {
                paint(w, n, p);
                w.planes[k].keep(p);
            }
            _ => w.planes[k].keep(p),
        }
    }
    Some(Point::new(o.x + wide / 2, o.y + high / 2))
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
