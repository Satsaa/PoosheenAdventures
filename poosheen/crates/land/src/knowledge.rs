//! What later steps want to know about the finished land without looking at every tile again.

use crate::{relief::Run, water::toward};
use core_::{Area, Dir8, Form, Point, Tri};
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
    let floor = |i: usize, t: usize| area.tiles[i].cells[t].form == Form::Floor;
    let mut seen = vec![0u8; area.tiles.len()];
    let mut of = vec![NO_PATCH; area.tiles.len()];
    let mut all: Vec<Patch> = Vec::new();
    let mut open: Vec<(Point, Tri)> = Vec::new();
    for i in 0..area.tiles.len() {
        for t in Tri::ALL {
            if seen[i] >> t as u8 & 1 == 1 || !floor(i, t as usize) {
                continue;
            }
            let start = Point::new(i as i32 % area.w, i as i32 / area.w);
            let level = area.tiles[i].cells[t as usize].level;
            let me = all.len() as u32;
            let mut patch = Patch {
                level,
                size: 0,
                at: start,
            };
            let mut whole = false;
            seen[i] |= 1 << t as u8;
            open.push((start, t));
            while let Some((p, t)) = open.pop() {
                patch.size += 1;
                let k = area.index(p);
                let tile = &area.tiles[k];
                if of[k] == NO_PATCH
                    && tile
                        .cells
                        .iter()
                        .all(|c| c.form == Form::Floor && c.level == level)
                {
                    of[k] = me;
                    if !whole {
                        (patch.at, whole) = (p, true);
                    }
                }
                for (q, u) in t.neighbours(p) {
                    if let Some(c) = area.cell(q, u) {
                        let j = area.index(q);
                        if c.form == Form::Floor && c.level == level && seen[j] >> u as u8 & 1 == 0
                        {
                            seen[j] |= 1 << u as u8;
                            open.push((q, u));
                        }
                    }
                }
            }
            all.push(patch);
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
    let mut found: BTreeMap<(u32, u32, Between), Touch> = BTreeMap::new();
    for dir in [Dir8::E, Dir8::S] {
        let (lines, long) = if dir == Dir8::E {
            (area.h, area.w)
        } else {
            (area.w, area.h)
        };
        for line in 0..lines {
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
                        found
                            .entry((from, to, between))
                            .and_modify(|t| {
                                let long = t.long + 1;
                                if new.gap < t.gap {
                                    *t = new;
                                }
                                t.long = long;
                            })
                            .or_insert(new);
                    }
                }
                last = Some(i);
                (wet, wall) = (false, false);
            }
        }
    }
    Patches {
        of,
        all,
        touches: found.into_values().collect(),
    }
}
