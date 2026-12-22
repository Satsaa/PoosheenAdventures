//! Floors as sets of triangles, and the walls around them.

use core_::{Area, Cell, Dir8, Form, Point, Tri};

pub const WHOLE: u8 = 15;

/// Which triangles of each tile are floor, as bits by [`Tri`].
#[derive(Clone, PartialEq, Eq)]
pub struct Shape {
    pub w: i32,
    pub h: i32,
    bits: Vec<u8>,
}

impl Shape {
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            bits: vec![0; (w * h) as usize],
        }
    }

    pub fn get(&self, p: Point) -> u8 {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            0
        } else {
            self.bits[(p.y * self.w + p.x) as usize]
        }
    }

    pub fn set(&mut self, p: Point, b: u8) {
        if p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h {
            self.bits[(p.y * self.w + p.x) as usize] = b;
        }
    }

    pub fn add(&mut self, p: Point, b: u8) {
        self.set(p, self.get(p) | b);
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for y in y..y + h {
            for x in x..x + w {
                self.set(Point::new(x, y), WHOLE);
            }
        }
    }

    pub fn whole(&self, p: Point) -> bool {
        self.get(p) == WHOLE
    }

    pub fn tiles(&self) -> impl Iterator<Item = (Point, u8)> {
        (0..self.h * self.w)
            .map(|i| Point::new(i % self.w, i / self.w))
            .map(|p| (p, self.get(p)))
            .filter(|(_, b)| *b != 0)
    }

    /// An octagon, or a rectangle with `cut` 0.
    pub fn octagon(&mut self, x: i32, y: i32, w: i32, h: i32, cut: i32) {
        for (dx, dy, b) in octagon(w, h, cut) {
            self.add(Point::new(x + dx, y + dy), b);
        }
    }

    /// The outline as closed lines of tile corners, floor on the left. They turn at every corner listed.
    fn outlines(&self) -> Vec<Vec<(i32, i32)>> {
        let mut next: std::collections::BTreeMap<(i32, i32), Vec<(i32, i32)>> =
            std::collections::BTreeMap::new();
        for (p, b) in self.tiles() {
            let (x, y) = (p.x, p.y);
            let has = |t: Tri| b & 1 << t as u8 != 0;
            let outside = |t: Tri| self.get(p.step(t.side())) & (1 << ((t as u8 + 2) % 4)) == 0;
            let mut edge = |a: (i32, i32), b: (i32, i32)| next.entry(a).or_default().push(b);
            let (nw, ne, se, sw) = ((x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1));
            if has(Tri::S) && outside(Tri::S) {
                edge(sw, se);
            }
            if has(Tri::E) && outside(Tri::E) {
                edge(se, ne);
            }
            if has(Tri::N) && outside(Tri::N) {
                edge(ne, nw);
            }
            if has(Tri::W) && outside(Tri::W) {
                edge(nw, sw);
            }
            let half = |a: Tri, c: Tri| b == 1 << a as u8 | 1 << c as u8;
            if half(Tri::W, Tri::N) {
                edge(sw, ne);
            } else if half(Tri::N, Tri::E) {
                edge(nw, se);
            } else if half(Tri::E, Tri::S) {
                edge(ne, sw);
            } else if half(Tri::S, Tri::W) {
                edge(se, nw);
            }
        }
        let mut out = Vec::new();
        while let Some(&first) = next.keys().next() {
            let mut line = vec![first];
            let mut at = first;
            let mut came: Option<Dir8> = None;
            while let Some(ways) = next.get_mut(&at) {
                // Where two corners touch, keep to the same floor: turn left as far as one can.
                let best = (0..ways.len())
                    .min_by_key(|i| {
                        let to = heading(at, ways[*i]);
                        came.map_or(0, |c| (to as i32 - c as i32 + 3).rem_euclid(8))
                    })
                    .unwrap_or(0);
                let to = ways.swap_remove(best);
                if ways.is_empty() {
                    next.remove(&at);
                }
                came = Some(heading(at, to));
                at = to;
                if at == first {
                    break;
                }
                line.push(at);
            }
            // Only the corners.
            let n = line.len();
            let turns = |i: usize| {
                heading(line[(i + n - 1) % n], line[i]) != heading(line[i], line[(i + 1) % n])
            };
            out.push((0..n).filter(|i| turns(*i)).map(|i| line[i]).collect());
        }
        out
    }
}

fn heading(a: (i32, i32), b: (i32, i32)) -> Dir8 {
    let d = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    Dir8::ALL
        .into_iter()
        .find(|k| k.delta() == d)
        .unwrap_or(Dir8::E)
}

/// The tiles of an octagon with the triangles of each.
pub fn octagon(w: i32, h: i32, cut: i32) -> Vec<(i32, i32, u8)> {
    const fn two(a: Tri, b: Tri) -> u8 {
        1 << a as u8 | 1 << b as u8
    }
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let (l, r, u, d) = (x, w - 1 - x, y, h - 1 - y);
            let near = |a: i32, b: i32| (a + b + 1).cmp(&cut);
            use std::cmp::Ordering::{Equal, Less};
            let corners = [
                (near(l, u), two(Tri::E, Tri::S)),
                (near(r, u), two(Tri::S, Tri::W)),
                (near(l, d), two(Tri::N, Tri::E)),
                (near(r, d), two(Tri::W, Tri::N)),
            ];
            if corners.iter().any(|c| c.0 == Less) {
                continue;
            }
            let b = corners
                .iter()
                .filter(|c| c.0 == Equal)
                .fold(WHOLE, |b, c| b & c.1);
            if b != 0 {
                out.push((x, y, b));
            }
        }
    }
    out
}

/// Up a wall that looks this way, as steps between tiles.
const fn up(face: Dir8) -> (i32, i32) {
    match face {
        Dir8::E => (-1, 0),
        Dir8::W => (1, 0),
        Dir8::S | Dir8::SE | Dir8::SW => (0, -1),
        Dir8::N | Dir8::NE | Dir8::NW => (0, 1),
    }
}

/// Lays `floor` out at level 0 and puts a wall around it, one tier high and as deep as the area has them.
/// Neighbouring walls join along a line from the corner of the floor to the corner of the crest.
pub fn enclose(
    area: &mut Area,
    shape: &Shape,
    floor: impl Fn(Point) -> u16,
    wall: impl Fn(Point) -> u16,
) {
    for (p, b) in shape.tiles() {
        let m = floor(p);
        if let Some(t) = area.tile_mut(p) {
            for k in Tri::ALL {
                if b & 1 << k as u8 != 0 {
                    t.cells[k as usize] = Cell {
                        form: Form::Floor,
                        level: 0,
                        material: m,
                    };
                }
            }
        }
    }
    for toe in shape.outlines() {
        raise(area, &toe, shape, &wall);
    }
}

fn raise(area: &mut Area, toe: &[(i32, i32)], shape: &Shape, wall: &impl Fn(Point) -> u16) {
    let n = toe.len();
    // The outline runs with what is outside on its right, so the wall looks to its left.
    let face = |i: usize| heading(toe[i % n], toe[(i + 1) % n]).turn(-2);
    let crest: Vec<(i32, i32)> = (0..n)
        .map(|i| {
            let (f, g, a) = (face(i + n - 1), face(i), toe[i]);
            // Points q with q . face = c.
            let line = |f: Dir8| {
                let ((dx, dy), (ux, uy)) = (f.delta(), up(f));
                let k = i32::from(area.wall_depth(f));
                (dx, dy, dx * (a.0 + ux * k) + dy * (a.1 + uy * k))
            };
            let ((ax, ay, ac), (bx, by, bc)) = (line(f), line(g));
            let det = ax * by - ay * bx;
            if det == 0 {
                let ((ux, uy), k) = (up(f), i32::from(area.wall_depth(f)));
                (a.0 + ux * k, a.1 + uy * k)
            } else {
                ((ac * by - ay * bc) / det, (ax * bc - ac * bx) / det)
            }
        })
        .collect();
    for i in 0..n {
        let (a, b, f) = (toe[i], toe[(i + 1) % n], face(i));
        let quad = [a, b, crest[(i + 1) % n], crest[i]];
        let span = |v: [i32; 4]| {
            (
                v.into_iter().min().unwrap_or(0),
                v.into_iter().max().unwrap_or(0),
            )
        };
        let ((x0, x1), (y0, y1)) = (span(quad.map(|q| q.0)), span(quad.map(|q| q.1)));
        let deep = i32::from(area.wall_depth(f));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = Point::new(x, y);
                let there = shape.get(p);
                let m = wall(p);
                let Some(t) = area.tile_mut(p) else { continue };
                for k in Tri::ALL {
                    // Middles in sixths of a tile.
                    let (dx, dy) = k.side().delta();
                    let mid = (6 * x + 3 + 2 * dx, 6 * y + 3 + 2 * dy);
                    if there & 1 << k as u8 != 0 || !within(&quad, mid) {
                        continue;
                    }
                    let (fx, fy) = f.delta();
                    let v = -((mid.0 - 6 * a.0) * fx + (mid.1 - 6 * a.1) * fy);
                    let row = v.div_euclid(6).clamp(0, deep - 1) as u8;
                    t.cells[k as usize] = Cell {
                        form: Form::Wall { face: f, row },
                        level: 0,
                        material: m,
                    };
                }
            }
        }
    }
}

/// Whether a point in sixths of a tile lies in a polygon of tile corners.
fn within(polygon: &[(i32, i32)], m: (i32, i32)) -> bool {
    let n = polygon.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let (a, b) = ((a.0 * 6, a.1 * 6), (b.0 * 6, b.1 * 6));
        if (a.1 > m.1) != (b.1 > m.1) {
            let side = (b.0 - a.0) * (m.1 - a.1) - (m.0 - a.0) * (b.1 - a.1);
            if (side < 0) != (b.1 < a.1) {
                odd = !odd;
            }
        }
    }
    odd
}
