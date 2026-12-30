//! What lies between rooms. The dark between two walls that stand close is filled with one mass of rock, so
//! rooms side by side share it instead of each sloping away into the other.
//!
//! The mass is the walls grown by [`GROW`] tiles and shrunk again: that closes gaps up to twice as wide and
//! leaves the outside of a lone room as it is. Corners of the mass are cut along tile diagonals.

use crate::key::Mask;
use core_::{Area, Form, Point, Tri};

const GROW: i32 = 2;
/// Tiles beyond a chunk that can matter to it.
const MARGIN: i32 = 2 * GROW + 6;

#[derive(Default)]
pub struct Caps {
    x0: i32,
    y0: i32,
    w: i32,
    masks: Vec<Mask>,
    /// Of the mass, and of all that slopes away from it.
    pub material: u16,
}

impl Caps {
    /// For the tiles from `(x0, y0)` up to `(x1, y1)`.
    pub fn of(area: &Area, (x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> Self {
        let (x0, y0) = (x0 - MARGIN, y0 - MARGIN);
        let (w, h) = (x1 + MARGIN - x0, y1 + MARGIN - y0);
        let at = |x: i32, y: i32| (y * w + x) as usize;
        let mut walls = vec![false; (w * h) as usize];
        let (mut any, mut dark) = (false, false);
        for y in y0.max(0)..(y0 + h).min(area.h) {
            for x in x0.max(0)..(x0 + w).min(area.w) {
                let cells = &area.tiles[area.index(Point::new(x, y))].cells;
                let wall = cells
                    .iter()
                    .any(|c| matches!(c.form, Form::Wall { .. } | Form::Fall { .. }));
                walls[at(x - x0, y - y0)] = wall;
                any |= wall;
                dark |= cells.iter().any(|c| c.form == Form::Void);
            }
        }
        if !any || !dark {
            return Self::default();
        }
        let grown = spread(&walls, w, true);
        let mut full = spread(&grown, w, false);
        // Only what lies behind walls. The dark a room looks into stays open.
        let void = |x: i32, y: i32, t: Tri| {
            area.cell(Point::new(x + x0, y + y0), t)
                .is_some_and(|c| c.form == Form::Void)
        };
        // Cut corners reach a tile beyond the mass.
        let wide = spread(&full, w, true);
        let mut back = vec![false; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = at(x, y);
                let whole = Tri::ALL.into_iter().all(|t| void(x, y, t));
                back[i] = wide[i] && behind(area, Point::new(x + x0, y + y0));
                full[i] = full[i] && !walls[i] && whole && back[i];
            }
        }
        let solid = |x: i32, y: i32| {
            (0..w).contains(&x) && (0..h).contains(&y) && (full[at(x, y)] || walls[at(x, y)])
        };
        let cap = |x: i32, y: i32| (0..w).contains(&x) && (0..h).contains(&y) && full[at(x, y)];
        let mut masks = vec![0; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let beside = |t: Tri| {
                    let (dx, dy) = t.side().delta();
                    (x + dx, y + dy)
                };
                let near = Tri::ALL.map(|t| {
                    let (x, y) = beside(t);
                    solid(x, y)
                });
                let mut mask = 0;
                if full[at(x, y)] {
                    // A corner that sticks out loses its two triangles.
                    let open = (0..4).find(|k| {
                        !near[*k] && !near[(k + 1) % 4] && near[(k + 2) % 4] && near[(k + 3) % 4]
                    });
                    mask = 15;
                    if let Some(k) = open {
                        mask &= !(1 << k | 1 << ((k + 1) % 4));
                    }
                } else {
                    // A nook beside the mass is filled up to its diagonal, and what a wall cuts off a tile.
                    let caps = Tri::ALL.map(|t| {
                        let (x, y) = beside(t);
                        cap(x, y)
                    });
                    for k in 0..4 {
                        let l = (k + 1) % 4;
                        let (a, b) = (Tri::ALL[k], Tri::ALL[l]);
                        if near[k]
                            && near[l]
                            && (caps[k] || caps[l] || walls[at(x, y)])
                            && void(x, y, a)
                            && void(x, y, b)
                            && back[at(x, y)]
                        {
                            mask |= 1 << k | 1 << l;
                        }
                    }
                }
                masks[at(x, y)] = mask;
            }
        }
        // Between a corner that was cut like that and a slanted wall beside it a notch would be left, too narrow
        // for any slope.
        let first = masks.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = at(x, y);
                if !walls[i] || first[i] != 0 || !back[i] {
                    continue;
                }
                let open = Tri::ALL.into_iter().filter(|t| void(x, y, *t));
                let open = open.fold(0, |m, t| m | 1 << t as u8);
                let touches = Tri::ALL.into_iter().any(|t| {
                    let (dx, dy) = t.side().delta();
                    let other = first[at(x + dx, y + dy)];
                    open & (1 << t as u8) != 0 && other & (1 << ((t as u8 + 2) % 4)) != 0
                });
                if touches {
                    masks[i] = open;
                }
            }
        }
        Self {
            x0,
            y0,
            w,
            masks,
            material: usual(area),
        }
    }

    /// The triangles of a tile it fills, and with what.
    pub fn at(&self, p: Point) -> (Mask, u16) {
        let (x, y) = (p.x - self.x0, p.y - self.y0);
        if !(0..self.w).contains(&x) || y < 0 {
            return (0, 0);
        }
        let i = (y * self.w + x) as usize;
        self.masks.get(i).map_or((0, 0), |m| (*m, self.material))
    }

    pub const fn none(&self) -> bool {
        self.masks.is_empty()
    }
}

/// Grows what is set, or shrinks it, by [`GROW`] tiles on all sides.
fn spread(from: &[bool], w: i32, to: bool) -> Vec<bool> {
    let line = |from: &[bool], step: usize| {
        let mut out = from.to_vec();
        for (i, v) in from.iter().enumerate() {
            if *v == to {
                for k in 1..=GROW as usize {
                    if let Some(o) = out.get_mut(i + k * step) {
                        *o = to;
                    }
                    if let Some(o) = i.checked_sub(k * step).and_then(|i| out.get_mut(i)) {
                        *o = to;
                    }
                }
            }
        }
        out
    };
    // The margin is wide enough that what runs over the end of a row does not matter.
    line(&line(from, 1), w as usize)
}

/// What most of an area's walls are made of. One mass is of one kind, whatever the rooms in it are lined with.
/// Looks at a sample, spread over the whole area, so that every chunk comes to the same answer.
fn usual(area: &Area) -> u16 {
    let step = (area.tiles.len() / 4096) | 1;
    let mut counts: Vec<(u16, u32)> = Vec::new();
    for t in area.tiles.iter().step_by(step) {
        for c in &t.cells {
            if matches!(c.form, Form::Wall { .. }) {
                match counts.iter_mut().find(|(m, _)| *m == c.material) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((c.material, 1)),
                }
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(m, n)| (*n, *m))
        .map_or(0, |(m, _)| m)
}

/// Whether the nearest wall about a tile turns its back on it. A door's floor beside it says nothing.
fn behind(area: &Area, p: Point) -> bool {
    let mut best = (i32::MAX, false);
    let reach = GROW + 1;
    for y in -reach..=reach {
        for x in -reach..=reach {
            let Some(tile) = area.tile(Point::new(p.x + x, p.y + y)) else {
                continue;
            };
            for t in Tri::ALL {
                let face = match tile.cells[t as usize].form {
                    Form::Wall { face, .. } | Form::Fall { flow: face, .. } => face,
                    _ => continue,
                };
                let ((dx, dy), (fx, fy)): ((i32, i32), (i32, i32)) =
                    (t.side().delta(), face.delta());
                // From here to the triangle's middle, in sixths.
                let to = (6 * x + 2 * dx, 6 * y + 2 * dy);
                let far = to.0.abs().max(to.1.abs()) * 64 + to.0.abs() + to.1.abs();
                let back = to.0 * fx + to.1 * fy > 0;
                // Of two as near as each other, one that looks this way decides.
                if far < best.0 || (far == best.0 && !back) {
                    best = (far, back);
                }
            }
        }
    }
    best.1
}
