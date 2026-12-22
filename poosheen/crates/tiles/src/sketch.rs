//! Small hand-drawn areas, for tests and for looking at pieces.

use crate::around::up;
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tri};

/// An area from lines of text, a character per tile. `/` and `\` cut a tile between what is left and what is
/// right of it in its line.
pub fn text(name: &str, kind: AreaKind, lines: &[&str], legend: impl Fn(char) -> Cell) -> Area {
    let rows: Vec<Vec<char>> = lines.iter().map(|l| l.chars().collect()).collect();
    let w = rows.iter().map(Vec::len).max().unwrap_or(0) as i32;
    let mut area = Area::new(name, kind, w, rows.len() as i32);
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.iter().enumerate() {
            let near = |by: isize| {
                let mut at = x as isize;
                loop {
                    at += by;
                    match row.get(at as usize) {
                        Some('/' | '\\') => {}
                        Some(c) => return legend(*c),
                        None => return Cell::default(),
                    }
                }
            };
            let cells = match ch {
                '/' => [near(-1), near(1), near(1), near(-1)],
                '\\' => [near(1), near(1), near(-1), near(-1)],
                c => [legend(*c); 4],
            };
            if let Some(t) = area.tile_mut(Point::new(x as i32, y as i32)) {
                t.cells = cells;
            }
        }
    }
    area
}

pub const fn cell(form: Form, level: i8, material: u16) -> Cell {
    Cell {
        form,
        level,
        material,
    }
}

/// Sets all triangles whose middle lies in a polygon of tile corners.
pub fn fill(area: &mut Area, polygon: &[(i32, i32)], to: Cell) {
    each(area, |_, _, m, c| {
        if inside(polygon, m) {
            *c = to;
        }
    });
}

/// A wall one tier high along a closed line of tile corners, which is its toe, and level ground beyond its
/// crest. The higher ground is on the right of the line's way: clockwise makes a hill topped with `ground`,
/// counterclockwise a basin with a floor of it. The line runs along tile sides and diagonals.
pub fn raise(area: &mut Area, toe: &[(i32, i32)], level: i8, wall: u16, ground: u16) {
    // A crest whose slanted sides ran out has corners twice.
    let mut toe = toe.to_vec();
    toe.dedup();
    if toe.first() == toe.last() {
        toe.pop();
    }
    let toe = &toe[..];
    let crest = crest(area, toe);
    let n = toe.len();
    let basin = turning(toe) < 0;
    each(area, |_, _, m, c| {
        if basin && inside(toe, m) {
            *c = cell(Form::Floor, level, ground);
        } else if !basin && inside(&crest, m) {
            *c = cell(Form::Floor, level + 1, ground);
        }
    });
    let kind = area.kind;
    let depth = |f: Dir8| area_depth(kind, f);
    let mut quads = Vec::new();
    for i in 0..n {
        let (a, b) = (toe[i], toe[(i + 1) % n]);
        let face = looks(a, b);
        quads.push((face, a, [a, b, crest[(i + 1) % n], crest[i]]));
    }
    each(area, |_, _, m, c| {
        for (face, a, quad) in &quads {
            if inside(quad, m) {
                // Sixths of a tile up from the toe.
                let (x, y) = (m.0 - 6 * a.0, m.1 - 6 * a.1);
                let (dx, dy) = face.delta();
                let v = -(x * dx + y * dy);
                let row = v.div_euclid(6).clamp(0, i32::from(depth(*face)) - 1) as u8;
                *c = cell(Form::Wall { face: *face, row }, level, wall);
            }
        }
    });
}

fn area_depth(kind: AreaKind, face: Dir8) -> u8 {
    Area::new("", kind, 0, 0).wall_depth(face)
}

/// The way a wall looks whose toe runs from `a` to `b` with the higher ground on the right.
fn looks(a: (i32, i32), b: (i32, i32)) -> Dir8 {
    let d = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    Dir8::ALL
        .into_iter()
        .find(|k| k.delta() == d)
        .unwrap_or(Dir8::E)
        .turn(-2)
}

/// Where the crest turns, for every corner of the toe: where the two walls' tops meet.
pub fn crest(area: &Area, toe: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let n = toe.len();
    (0..n)
        .map(|i| {
            let (p, a, b) = (toe[(i + n - 1) % n], toe[i], toe[(i + 1) % n]);
            let (f, g) = (looks(p, a), looks(a, b));
            let line = |f: Dir8| {
                // Points q with q . face = c.
                let (dx, dy) = f.delta();
                let (ux, uy) = up(f);
                let k = i32::from(area.wall_depth(f));
                (dx, dy, dx * (a.0 + ux * k) + dy * (a.1 + uy * k))
            };
            let ((ax, ay, ac), (bx, by, bc)) = (line(f), line(g));
            let det = ax * by - ay * bx;
            if det == 0 {
                let (ux, uy) = up(f);
                let k = i32::from(area.wall_depth(f));
                (a.0 + ux * k, a.1 + uy * k)
            } else {
                ((ac * by - ay * bc) / det, (ax * bc - ac * bx) / det)
            }
        })
        .collect()
}

fn turning(p: &[(i32, i32)]) -> i32 {
    let n = p.len();
    (0..n)
        .map(|i| p[i].0 * p[(i + 1) % n].1 - p[(i + 1) % n].0 * p[i].1)
        .sum::<i32>()
        .signum()
}

/// Visits every triangle with its middle in sixths of a tile.
fn each(area: &mut Area, mut f: impl FnMut(Point, Tri, (i32, i32), &mut Cell)) {
    for y in 0..area.h {
        for x in 0..area.w {
            let p = Point::new(x, y);
            for (t, (mx, my)) in Tri::ALL.into_iter().zip([(3, 1), (5, 3), (3, 5), (1, 3)]) {
                if let Some(tile) = area.tile_mut(p) {
                    f(p, t, (6 * x + mx, 6 * y + my), &mut tile.cells[t as usize]);
                }
            }
        }
    }
}

/// Whether a point in sixths lies in a polygon of tile corners. The middles of triangles never lie on a side.
fn inside(polygon: &[(i32, i32)], (x, y): (i32, i32)) -> bool {
    let n = polygon.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let ((ax, ay), (bx, by)) = ((6 * a.0, 6 * a.1), (6 * b.0, 6 * b.1));
        if (ay > y) != (by > y) {
            let side =
                i64::from(bx - ax) * i64::from(y - ay) - i64::from(x - ax) * i64::from(by - ay);
            if (side < 0) != (by < ay) {
                odd = !odd;
            }
        }
    }
    odd
}

/// An octagon with its corners cut by `cut` tiles, clockwise. 0 makes a rectangle.
pub fn octagon(x: i32, y: i32, w: i32, h: i32, cut: i32) -> Vec<(i32, i32)> {
    let c = cut;
    let mut p = vec![
        (x + c, y),
        (x + w - c, y),
        (x + w, y + c),
        (x + w, y + h - c),
        (x + w - c, y + h),
        (x + c, y + h),
        (x, y + h - c),
        (x, y + c),
    ];
    p.dedup();
    if p.first() == p.last() {
        p.pop();
    }
    p
}
