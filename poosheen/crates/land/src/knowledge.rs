//! What later steps want to know about the finished land without looking at every tile again.

use crate::{
    par,
    relief::Run,
    spans::{Span, Spans},
    water::toward,
};
use core_::{Area, Dir8, Form, Point};
use std::collections::BTreeMap;

/// Level dry ground one can walk all over.
#[derive(Clone, Debug)]
pub struct Patch {
    pub level: i8,
    /// Triangles, four to a tile.
    pub size: u32,
    /// A tile of it, whole if there is one.
    pub at: Point,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Between {
    /// A wall, or several standing on each other. `run` is the lowest one's number in the runs.
    Wall { run: u32 },
    /// Water between banks of one level.
    Water,
}

/// Two patches facing each other in a straight line north to south or west to east.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Touch {
    /// For walls the lower ground, for water the one further north or west.
    pub from: u32,
    pub to: u32,
    pub between: Between,
    /// Where it is shortest: the last tile of `from`, which way across, and how many tiles are not
    /// whole ground of either.
    pub at: Point,
    pub toward: Dir8,
    pub gap: u16,
    /// Tiles along which they face each other like this.
    pub long: u32,
}

pub const NO_PATCH: u32 = u32::MAX;
/// Water wider than this keeps its banks strangers.
const WIDEST: i32 = 14;

pub struct Patches {
    /// The patch of each tile that is whole dry ground, else [`NO_PATCH`].
    pub of: Vec<u32>,
    pub all: Vec<Patch>,
    pub touches: Vec<Touch>,
}

fn find(area: &Area) -> (Vec<u32>, Vec<Patch>) {
    let spans = Spans::by(area.tiles.len(), area.w as usize, |i| {
        area.tiles[i].cells.map(|c| {
            if c.form == Form::Floor {
                c.level as u8 as u16
            } else {
                u16::MAX
            }
        })
    });
    let (number, found) = spans.pieces(|s| u32::from(s.owner));
    let place = |s: &Span| Point::new(s.from as i32, s.y as i32);
    let mut all: Vec<Patch> = found
        .iter()
        .map(|(first, size)| {
            let s = &spans.all[*first as usize];
            Patch {
                level: s.owner as u8 as i8,
                size: *size,
                at: place(s),
            }
        })
        .collect();
    let mut of = vec![NO_PATCH; area.tiles.len()];
    let mut whole = vec![false; all.len()];
    for (s, n) in spans.all.iter().zip(&number) {
        if s.part == 4 {
            let k = area.index(place(s));
            of[k..k + (s.to - s.from) as usize].fill(*n);
            if !std::mem::replace(&mut whole[*n as usize], true) {
                all[*n as usize].at = place(s);
            }
        }
    }
    (of, all)
}

/// Finds patches and which of them face each other.
pub fn patches(area: &Area, runs: &[Run]) -> Patches {
    let (of, all) = find(area);
    // The run of a wall tile, by the toe corner that lies on it.
    let mut toes: BTreeMap<(i32, i32, i8), u32> = BTreeMap::new();
    for (i, r) in runs.iter().enumerate() {
        let d = toward(r.from, r.to);
        let mut p = r.from;
        for _ in 0..=r.len() {
            toes.entry((p.y, p.x, r.level)).or_insert(i as u32);
            p = p.step(d);
        }
    }
    let run_at = |p: Point, level: i8| {
        (0..4).find_map(|k| toes.get(&(p.y + k / 2, p.x + k % 2, level)).copied())
    };
    type Found = BTreeMap<(u32, u32, Between), Touch>;
    // The shorter way counts, the first of them where two are as short.
    let note = |found: &mut Found, new: Touch| {
        found
            .entry((new.from, new.to, new.between))
            .and_modify(|t| {
                let long = t.long + new.long;
                if new.gap < t.gap {
                    *t = new;
                }
                t.long = long;
            })
            .or_insert(new);
    };
    let mut found = Found::new();
    for dir in [Dir8::E, Dir8::S] {
        let (lines, long) = if dir == Dir8::E {
            (area.h, area.w)
        } else {
            (area.w, area.h)
        };
        const BAND: i32 = 64;
        let bands = par::map((lines as usize).div_ceil(BAND as usize), |b| {
            let mut found = Found::new();
            let from = b as i32 * BAND;
            for line in from..(from + BAND).min(lines) {
                let at = |i: i32| {
                    if dir == Dir8::E {
                        Point::new(i, line)
                    } else {
                        Point::new(line, i)
                    }
                };
                // The last whole ground, and what was seen since.
                let mut last: Option<i32> = None;
                let (mut wet, mut wall) = (false, false);
                for i in 0..long {
                    let p = at(i);
                    let k = area.index(p);
                    if of[k] == NO_PATCH {
                        for c in area.tiles[k].cells {
                            wet |= matches!(c.form, Form::Liquid { .. } | Form::Fall { .. });
                            wall |= matches!(c.form, Form::Wall { .. });
                        }
                        continue;
                    }
                    if let Some(j) = last.filter(|j| *j + 1 < i) {
                        let (a, b) = (of[area.index(at(j))], of[k]);
                        let (la, lb) = (all[a as usize].level, all[b as usize].level);
                        let gap = i - j - 1;
                        let (from, to, foot, toward) = if la <= lb {
                            (a, b, at(j), dir)
                        } else {
                            (b, a, p, dir.opposite())
                        };
                        let between = if wall && !wet && la != lb {
                            let first = foot.step(toward);
                            run_at(first, la.min(lb))
                                .or_else(|| run_at(first.step(toward), la.min(lb)))
                                .map(|run| Between::Wall { run })
                        } else if wet && !wall && la == lb && a != b && gap <= WIDEST {
                            Some(Between::Water)
                        } else {
                            None
                        };
                        if let Some(between) = between {
                            let new = Touch {
                                from,
                                to,
                                between,
                                at: foot,
                                toward,
                                gap: gap as u16,
                                long: 1,
                            };
                            note(&mut found, new);
                        }
                    }
                    last = Some(i);
                    (wet, wall) = (false, false);
                }
            }
            found
        });
        for t in bands.into_iter().flat_map(Found::into_values) {
            note(&mut found, t);
        }
    }
    Patches {
        of,
        all,
        touches: found.into_values().collect(),
    }
}
