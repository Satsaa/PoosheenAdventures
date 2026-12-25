//! Where walls begin and end, as lines of pixels: for looking at them against the tiles. Every pixel is asked for with
//! what the walls themselves are made from, so a line lies where the wall is drawn and not where it ought to be.

use crate::around::Around;
use crate::bake::triangle;
use crate::caps::Caps;
use crate::north::{North, steep};
use crate::scraps::Passes;
use core_::{Area, Building, Cell, Dir8, Form, Point, Tri};

/// What a line is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Edge {
    /// The top of a wall. Where another one stands right on it, both share the line.
    Rim,
    Foot,
    /// Where a wall turns.
    Turn,
    /// Around the tiles a house covers.
    House,
}

/// Pixels side by side, or one below the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub edge: Edge,
    /// Its first pixel on the map.
    pub at: Point,
    pub long: u8,
    pub down: bool,
}

/// What is drawn at a pixel.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Void,
    Ground(i8),
    Wall(i8, Dir8),
}

/// A tile with what of its cliffs has moved.
struct Known {
    cells: [(Cell, Option<North>); 4],
    house: u8,
}

impl Known {
    fn of(around: &Around, houses: &[&Building], p: Point) -> Self {
        Self {
            cells: Tri::ALL.map(|t| {
                let c = around.cell(p, t);
                (c, steep(c).and_then(|_| around.north(p, c.level)))
            }),
            house: houses
                .iter()
                .fold(0, |all, b| all | b.cell(p.x - b.at.x, p.y - b.at.y)),
        }
    }

    fn at(&self, x: i32, y: i32, px: i32) -> (Shown, bool) {
        let t = triangle(x, y, px) as usize;
        let (c, north) = &self.cells[t];
        let shown = match (steep(*c), c.form) {
            (Some(face), _) => match north.as_ref().and_then(|n| n.meet(x, y, px)) {
                Some(m) if m.open => Shown::Ground(c.level),
                Some(m) => Shown::Wall(c.level - i8::from(m.below), m.face),
                None => Shown::Wall(c.level, face),
            },
            (None, Form::Void) => Shown::Void,
            _ => Shown::Ground(c.level),
        };
        (shown, self.house & (1 << t) != 0)
    }
}

/// The line a pixel is on, because of the one that lies `to` of it. It is on the wall's own pixels, or on those of the
/// house.
fn between(own: (Shown, bool), other: (Shown, bool), to: (i32, i32)) -> Option<Edge> {
    if own.1 && !other.1 {
        return Some(Edge::House);
    }
    let Shown::Wall(level, face) = own.0 else {
        return None;
    };
    match other.0 {
        Shown::Wall(l, _) if l < level => Some(Edge::Rim),
        // The upper one has it.
        Shown::Wall(l, _) if l > level => None,
        // One of the two is enough.
        Shown::Wall(_, f) => (f != face && to.0 + to.1 > 0).then_some(Edge::Turn),
        Shown::Ground(l) if l > level => Some(Edge::Rim),
        Shown::Ground(_) => Some(Edge::Foot),
        Shown::Void => {
            let (x, y) = face.delta();
            let before = x * to.0 + y * to.1 > 0;
            Some(if before { Edge::Foot } else { Edge::Rim })
        }
    }
}

/// All lines on the tiles from one up to another, which is no longer among them.
pub fn outlines(area: &Area, px: i32, from: Point, to: Point) -> Vec<Line> {
    const SIDES: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
    let passes = Passes::of(&[]);
    let around = Around {
        area,
        materials: &[],
        traits: &[],
        strewn: &[],
        passes: &passes,
        px,
        caps: Caps::default(),
        trod: Vec::new(),
        stood: Vec::new(),
    };
    let houses: Vec<&Building> = area
        .buildings
        .iter()
        .filter(|b| {
            let end = (b.at.x + i32::from(b.w), b.at.y + i32::from(b.h));
            b.at.x <= to.x && b.at.y <= to.y && end.0 >= from.x && end.1 >= from.y
        })
        .collect();
    let mut out = Vec::new();
    let tiles = (from.y.max(0)..to.y.min(area.h))
        .flat_map(|y| (from.x.max(0)..to.x.min(area.w)).map(move |x| Point::new(x, y)));
    let mut marks = vec![None; (px * px) as usize];
    for p in tiles {
        let own = Known::of(&around, &houses, p);
        if own.house == 0 && own.cells.iter().all(|c| steep(c.0).is_none()) {
            continue;
        }
        let beside = SIDES.map(|(x, y)| Known::of(&around, &houses, Point::new(p.x + x, p.y + y)));
        for (k, mark) in marks.iter_mut().enumerate() {
            let (x, y) = (k as i32 % px, k as i32 / px);
            let shown = own.at(x, y, px);
            let edges = SIDES.iter().zip(&beside).filter_map(|(d, next)| {
                let (a, b) = (x + d.0, y + d.1);
                let inside = (0..px).contains(&a) && (0..px).contains(&b);
                let there = if inside { &own } else { next };
                between(shown, there.at(a.rem_euclid(px), b.rem_euclid(px), px), *d)
            });
            // Where several meet, a top or a foot says more than a turn.
            *mark = edges.min_by_key(|e| *e == Edge::Turn);
        }
        gather(&mut marks, px, p, &mut out);
    }
    out
}

/// Takes the marks of a tile together to lines, as long as they get.
fn gather(marks: &mut [Option<Edge>], px: i32, p: Point, out: &mut Vec<Line>) {
    for k in 0..marks.len() {
        let Some(edge) = marks[k] else {
            continue;
        };
        let (x, y) = (k as i32 % px, k as i32 / px);
        let run = |step: usize, room: i32| {
            (0..room as usize)
                .take_while(|i| marks[k + i * step] == Some(edge))
                .count()
        };
        let (wide, high) = (run(1, px - x), run(px as usize, px - y));
        let down = high > wide;
        let step = if down { px as usize } else { 1 };
        let long = wide.max(high);
        for i in 0..long {
            marks[k + i * step] = None;
        }
        out.push(Line {
            edge,
            at: Point::new(p.x * px + x, p.y * px + y),
            long: long as u8,
            down,
        });
    }
}
