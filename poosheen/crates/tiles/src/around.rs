//! Reading the surroundings of a triangle: what grows over what, and where an edge ends.

use crate::caps::Caps;
use crate::key::{GROUND_PERIOD, Mix, PLAIN, ROCK_PERIOD, Rim, Style, Turn, Turns, WALL_PERIOD};
use crate::north;
use crate::paint::Trait;
use crate::scraps::Passes;
use content::{Layer, Material};
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tri};

pub struct Around<'a> {
    pub area: &'a Area,
    pub materials: &'a [Material],
    pub traits: &'a [Trait],
    /// What lies about on each material.
    pub strewn: &'a [Vec<Layer>],
    pub passes: &'a Passes,
    pub px: i32,
    pub caps: Caps,
    /// Tiles where stairs and doors stand on walls, and those beside them.
    pub trod: Vec<Point>,
    /// Of those only the ones they stand on.
    pub stood: Vec<Point>,
}

/// Set on an end when the band has the pixels right on the line where it ends. Of two that share a line,
/// one does.
pub const TIES: u8 = 16;
/// Set on an end where the band does not go on along another edge.
pub const STOPS: u8 = 32;
/// Set beside [`STOPS`] where both grounds go on around the corner, but another sort of band lies between them there.
pub const TURNS: u8 = 64;
/// The angle alone.
pub const ANGLE: u8 = 15;

/// The cells about a tile corner clockwise from north, as offsets of their tile and their triangle.
const CORNER: [((i32, i32), Tri); 8] = [
    ((0, -1), Tri::W),
    ((0, -1), Tri::S),
    ((0, 0), Tri::N),
    ((0, 0), Tri::W),
    ((-1, 0), Tri::E),
    ((-1, 0), Tri::N),
    ((-1, -1), Tri::S),
    ((-1, -1), Tri::E),
];

#[derive(Clone, Copy)]
pub enum Vertex {
    /// North-west corner of a tile.
    Corner(Point),
    Middle(Point),
}

impl Vertex {
    const fn cells(self) -> usize {
        match self {
            Self::Corner(_) => 8,
            Self::Middle(_) => 4,
        }
    }

    fn cell(self, i: usize) -> (Point, Tri) {
        match self {
            Self::Corner(p) => {
                let ((x, y), t) = CORNER[i];
                (Point::new(p.x + x, p.y + y), t)
            }
            Self::Middle(p) => (p, Tri::ALL[i]),
        }
    }

    /// Way one goes when stepping clockwise out of cell `i`.
    const fn onward(self, i: usize) -> Dir8 {
        match self {
            Self::Corner(_) => Dir8::N.turn(i as i32 + 3),
            Self::Middle(_) => Dir8::SE.turn(2 * i as i32),
        }
    }
}

/// Where a band goes on: the tile, as steps from its own, with the triangle and edge that [`crate::key::Band`] names.
/// `end` is what [`Around::end`] says of the one in this triangle, at its start if `clockwise`.
pub fn next(tri: Tri, edge: u8, end: u8, clockwise: bool) -> (Point, Tri, u8) {
    let here = Point::new(0, 0);
    let corners = [here, Point::new(1, 0), Point::new(1, 1), Point::new(0, 1)];
    let k = tri as usize;
    let v = match (edge, clockwise) {
        (0, true) | (2, false) => Vertex::Corner(corners[k]),
        (0, false) | (1, true) => Vertex::Corner(corners[(k + 1) % 4]),
        _ => Vertex::Middle(here),
    };
    // From the first lower cell to the last. Each end has half of what they take up.
    let n = v.cells();
    let more = (usize::from(end & ANGLE) * n / 8).max(1) - 1;
    let start = (0..n).find(|i| v.cell(*i) == (here, tri)).unwrap_or(0);
    let last = if clockwise {
        start + more
    } else {
        start + n - more % n
    };
    let (p, t) = v.cell(last % n);
    let edge = match v {
        Vertex::Middle(_) => 2 - u8::from(clockwise),
        Vertex::Corner(o) => {
            // The side of a triangle starts at the corner of its own number, and the cuts meet both ends of it.
            let starts = corners[t as usize] == Point::new(o.x - p.x, o.y - p.y);
            match (starts, clockwise) {
                (true, true) => 2,
                (false, false) => 1,
                _ => 0,
            }
        }
    };
    (p, t, edge)
}

/// Up a wall that looks this way, as steps between tiles.
pub const fn up(face: Dir8) -> (i32, i32) {
    match face {
        Dir8::E => (-1, 0),
        Dir8::W => (1, 0),
        Dir8::S | Dir8::SE | Dir8::SW => (0, -1),
        Dir8::N | Dir8::NE | Dir8::NW => (0, 1),
    }
}

/// The triangle of a tile that touches the line between it and what lies `d` of it. For a diagonal both do.
fn touching(face: Dir8, t: Tri) -> Tri {
    if face.diagonal() {
        t
    } else {
        Tri::toward(face)[0]
    }
}

impl<'a> Around<'a> {
    /// Beyond the map everything goes on as it was at the edge, so nothing ends there.
    pub fn cell(&self, p: Point, t: Tri) -> Cell {
        let q = Point::new(p.x.clamp(0, self.area.w - 1), p.y.clamp(0, self.area.h - 1));
        self.area.tiles[self.area.index(q)].cells[t as usize]
    }

    pub fn material(&self, i: u16) -> Option<&'a Material> {
        self.materials.get(i as usize)
    }

    pub fn is_rock(&self, i: u16) -> bool {
        self.material(i).is_some_and(rock)
    }

    /// Tiles after which walls of a material come back, eastward and southward; see [`WALL_PERIOD`].
    pub fn wall_period(&self, i: u16) -> [i32; 2] {
        if self.is_rock(i) {
            ROCK_PERIOD.map(i32::from)
        } else {
            [i32::from(WALL_PERIOD), i32::from(GROUND_PERIOD)]
        }
    }

    /// Quarters of a tile between the foot and the top of a wall as it is drawn.
    fn quarters(&self, face: Dir8) -> u8 {
        (north::deep(face, self.area.wall_depth(face), self.lowers()) * 4.0) as u8
    }

    fn rank(&self, i: u16) -> (i16, u16) {
        (self.material(i).map_or(0, |m| m.covers), i)
    }

    /// What `upper` draws onto `lower`, which lies `way` of it.
    pub fn style(&self, upper: Cell, lower: Cell, way: Dir8) -> Option<Style> {
        use Form::{Fall, Floor, Liquid, Void, Wall};
        let ragged = |c: Cell| self.material(c.material).is_some_and(|m| m.ragged > 0.0);
        let is_rock = |c: Cell| self.material(c.material).is_some_and(rock);
        let level = upper.level == lower.level;
        let above = upper.level == lower.level + 1;
        let below = upper.level + 1 == lower.level;
        match (upper.form, lower.form) {
            (Floor, Floor) if level && self.passes.between(upper.material, lower.material) => {
                Some(Style::Pass {
                    over: upper.material,
                    strong: self.rank(upper.material) > self.rank(lower.material),
                })
            }
            (Floor, Floor) if level && upper.material != lower.material => {
                (self.rank(upper.material) > self.rank(lower.material)).then_some(Style::Grow {
                    over: upper.material,
                    under: self
                        .material(lower.material)
                        .and_then(|m| m.verge)
                        .map_or(PLAIN, |_| lower.material),
                })
            }
            (Floor, Liquid { .. }) if level => Some(Style::Shore {
                land: upper.material,
                liquid: lower.material,
            }),
            // How deep a liquid is has no edge: the light fades it, see `view::shore`.
            (Liquid { .. }, Liquid { .. }) if level => (self.rank(upper.material)
                > self.rank(lower.material))
            .then_some(Style::Shoal(upper.material)),
            (Wall { .. }, Liquid { .. }) if level || below => Some(Style::Wash(lower.material)),
            (Wall { .. }, Floor) if level && is_rock(upper) => Some(Style::Foot {
                rock: upper.material,
                deep: self.quarters(way),
                on: lower.material,
            }),
            (Floor, Wall { .. }) if above => {
                let rock = if is_rock(lower) {
                    lower.material
                } else {
                    PLAIN
                };
                (rock != PLAIN || ragged(upper)).then_some(Style::Crest {
                    over: upper.material,
                    rock,
                    deep: self.quarters(way),
                })
            }
            (Floor, Wall { face, .. }) if level && is_rock(lower) => Some(Style::Climb {
                over: upper.material,
                rock: lower.material,
                deep: self.quarters(face),
            }),
            (Wall { face, .. }, Void) if self.area.kind != AreaKind::Surface && is_rock(upper) => {
                Some(Style::Rise {
                    rock: upper.material,
                    face,
                })
            }
            // The crest continues over an underground spring.
            (Fall { flow: Dir8::S, .. }, Void)
                if self.area.kind != AreaKind::Surface && self.is_rock(self.caps.material) =>
            {
                Some(Style::Rise {
                    rock: self.caps.material,
                    face: Dir8::S,
                })
            }
            (Fall { .. }, Liquid { .. }) if level => Some(Style::Froth(lower.material)),
            (Liquid { .. }, Fall { .. }) if level => Some(Style::Mist(lower.material)),
            (Wall { .. }, Fall { .. }) if level => Some(Style::Spill(lower.material)),
            (Liquid { .. }, Fall { .. }) if above => Some(Style::Brink(lower.material)),
            (Floor, Fall { .. }) => Some(Style::Spray(lower.material)),
            (Floor, Void) if !way.southward() => Some(Style::Border(upper.material)),
            (Floor, Void) if ragged(upper) || is_rock(upper) => Some(Style::Crest {
                over: upper.material,
                rock: if is_rock(upper) {
                    upper.material
                } else {
                    PLAIN
                },
                deep: 0,
            }),
            _ => None,
        }
    }

    /// Where the band `style` of `upper` ends at a vertex, going around it from `upper` over the lower
    /// cells, clockwise or not. In sixteenths of a turn from the edge.
    ///
    /// Where the band goes on along another edge the two share the angle between them, so they meet in
    /// a mitre. Where it does not, it stops square, or at whatever ends the lower ground.
    pub fn end(&self, v: Vertex, lower: (Point, Tri), style: Style, clockwise: bool) -> u8 {
        let n = v.cells();
        let turn = if clockwise { 1 } else { n - 1 };
        let Some(start) = (0..n).find(|i| v.cell(*i) == lower) else {
            return 4;
        };
        // Pixels on a tile diagonal are the north and south triangles', so those bands reach onto it.
        let open = |at: usize, angle: u8| {
            angle
                | STOPS
                | if matches!(v.cell(at).1, Tri::N | Tri::S) {
                    TIES
                } else {
                    0
                }
        };
        let first = v.cell((start + n - turn) % n);
        let upper = self.cell(first.0, first.1);
        let mut at = start;
        for run in 1..n {
            let next = (at + turn) % n;
            let (here, there) = (v.cell(at), v.cell(next));
            let (here, there) = (self.cell(here.0, here.1), self.cell(there.0, there.1));
            let onward = if clockwise {
                v.onward(at)
            } else {
                v.onward(next).opposite()
            };
            let run_angle = (run * 16 / n) as u8;
            let looks = self.style(there, here, onward.opposite());
            if looks.is_some_and(|s| s.goes_on_as(style)) {
                return (run_angle / 2) | if clockwise { TIES } else { 0 };
            }
            if self.kin(upper, here) != self.kin(upper, there) {
                // The same sort of ground goes on, but its next edge is not seen as this one is.
                let sort = |s: Style| core::mem::discriminant(&s);
                let same = self.kin(there, here) == self.kin(upper, here);
                let turns = same && looks.map(sort) != Some(sort(style));
                return open(at, run_angle.min(4)) | if turns { TURNS } else { 0 };
            }
            at = next;
        }
        4
    }

    /// Whether `upper` could draw on `lower` along some edge, and as what sort of ground.
    fn kin(&self, upper: Cell, lower: Cell) -> Option<core::mem::Discriminant<Style>> {
        self.style(upper, lower, Dir8::N)
            .map(|s| core::mem::discriminant(&s))
    }

    /// What another sort of rock goes on beside a wall in the tiles around it, and where.
    pub fn mix(&self, p: Point, c: Cell) -> Option<Mix> {
        if !self.is_rock(c.material) {
            return None;
        }
        let of = |x: i32, y: i32| {
            let q = Point::new(p.x + x, p.y + y);
            Tri::ALL
                .map(|t| self.cell(q, t))
                .into_iter()
                .find(|o| o.level == c.level && matches!(o.form, Form::Wall { .. }))
                .map(|o| o.material)
        };
        // Row by row, as the bits are.
        let around: [Option<u16>; 9] =
            core::array::from_fn(|k| of(k as i32 % 3 - 1, k as i32 / 3 - 1));
        // The nearest of another sort.
        let other = [4, 1, 3, 5, 7, 0, 2, 6, 8]
            .into_iter()
            .filter_map(|k: usize| around[k])
            .find(|m| *m != c.material && self.is_rock(*m))?;
        let bits = |has: &dyn Fn(u16) -> bool| {
            (0..9).fold(0, |b, k| b | u16::from(around[k].is_some_and(has)) << k)
        };
        Some(Mix {
            other,
            walls: bits(&|m| m == other || m == c.material),
            others: bits(&|m| m == other),
        })
    }

    /// The slope of a wall that lies on a tile `by` tiles from the one it is told for.
    fn slope(&self, (c, t): (Cell, Tri), [x, y]: [i32; 2]) -> Option<Turn> {
        let Form::Wall { face, row } = c.form else {
            return None;
        };
        let (dx, dy) = face.delta();
        // The half of a slanted one that lies toward its foot begins there, see `wall::up_wall`.
        let near = i32::from(face.diagonal() && !Tri::toward(face).contains(&t));
        Some(Turn {
            face,
            foot: (i32::from(row) - near + dx.max(0) + dy.max(0) + dx * x + dy * y) as i8,
            deep: self.area.wall_depth(face),
            inside: false,
        })
    }

    /// The walls that the one on a triangle turns into, as [`Turns`] has them. Cliffs that look straight north on the
    /// land have a slope of their own, see [`crate::north`], and are left out.
    pub fn turns(&self, p: Point, t: Tri) -> Turns {
        let mut found = Turns::default();
        let c = self.cell(p, t);
        let lowered = |face: Dir8| self.lowers() && north::lowered(face);
        let Some(own) = self.slope((c, t), [0, 0]).filter(|o| !lowered(o.face)) else {
            return found;
        };
        // The nearest first.
        let mut around: Vec<[i32; 2]> = (0..9).map(|k| [k % 3 - 1, k / 3 - 1]).collect();
        around.sort_by_key(|[x, y]| x.abs() + y.abs());
        let mut n = 0;
        for [x, y] in around {
            for u in Tri::ALL {
                let o = self.cell(Point::new(p.x + x, p.y + y), u);
                if o.level != c.level || !self.is_rock(o.material) {
                    continue;
                }
                let Some(o) = self.slope((o, u), [x, y]) else {
                    continue;
                };
                if o.face == own.face || own.face.apart(o.face) > 2 || lowered(o.face) {
                    continue;
                }
                // Rock lies under both of two that it stands out between, and under either where they enclose ground:
                // there the higher of the two is the one that is seen.
                let middle = match t {
                    Tri::N => [0.5, 0.2],
                    Tri::E => [0.8, 0.5],
                    Tri::S => [0.5, 0.8],
                    Tri::W => [0.2, 0.5],
                };
                let turn = Turn {
                    inside: own.up(middle) > o.up(middle),
                    ..o
                };
                if n < found.len() && !found[..n].contains(&Some(turn)) {
                    found[n] = Some(turn);
                    n += 1;
                }
            }
        }
        found.sort_unstable();
        found
    }

    /// Follows a wall up or down to where its tier ends, across mitres, and says what is there.
    pub fn beyond(&self, mut p: Point, mut t: Tri, upward: bool) -> Rim {
        let mut c = self.cell(p, t);
        let level = c.level;
        for _ in 0..4 {
            let Form::Wall { face, row } = c.form else {
                break;
            };
            if c.level != level {
                break;
            }
            let deep = self.area.wall_depth(face);
            let (dx, dy) = up(face);
            let n = if upward {
                i32::from(deep.saturating_sub(row).max(1))
            } else {
                -(i32::from(row) + 1)
            };
            let q = Point::new(p.x + dx * n, p.y + dy * n);
            if !self.area.has(q) {
                break;
            }
            t = touching(if upward { face } else { face.opposite() }, t);
            p = q;
            c = self.cell(p, t);
        }
        match c.form {
            Form::Wall { .. } if c.level == level + if upward { 1 } else { -1 } => {
                Rim::Goes(c.material)
            }
            _ => Rim::Ends,
        }
    }
}

/// Whether walls of it are grown rock, not laid in courses.
pub fn rock(m: &Material) -> bool {
    !m.laid()
}
