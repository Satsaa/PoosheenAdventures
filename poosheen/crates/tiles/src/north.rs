//! Cliffs that look away from the viewer. One sees them at a flat angle, over their own edge, so on the land they are
//! drawn lower than the tile they lie on: their foot stays where the map has it, the ground above goes on over the
//! rest of the tile, and the rock between lies steeper. Where several stand on one another each is moved by what those
//! under it have lost, so they stay one rock.
//!
//! What a pixel of such a tile shows depends on what lies straight below it on the picture, as that is what moves up.
//! [`North`] holds just that, and [`North::meet`] answers for a pixel.

use crate::around::Around;
use crate::bake::triangle;
use core_::{AreaKind, Cell, Dir8, Form, Point, Tri};

/// How much of its tile a cliff that looks north keeps, and what the ground above it gains.
pub const TALL: f32 = 1.0 - LOST;
pub const LOST: f32 = 0.25;
/// Ground covers less of the lower rock, from above and from below, or little were left of it.
pub const COVERED: f32 = 0.6;
/// Moves are counted in quarters of a tile. No foot moves by more than so many, so that all that shows on a tile lies
/// on it or on the next one south.
const MOST: u8 = 3;

/// What lies on a triangle, as far as it matters here. Tiers count from the one the piece is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Slope {
    /// Nothing that shows.
    #[default]
    Other,
    /// Level ground or water.
    Open(i8),
    Steep {
        face: Dir8,
        row: u8,
        depth: u8,
        tier: i8,
        material: u16,
        /// Quarters of a tile that its foot has moved up, at the west and at the east side of the tile.
        moved: (u8, u8),
        falls: bool,
    },
}

/// The triangles of a tile and of the next one south.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct North {
    pub tiles: [[Slope; 4]; 2],
}

/// The rock at a pixel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Met {
    pub face: Dir8,
    pub material: u16,
    pub tier: i8,
    /// How high on its tier, 0 at the foot and 1 at the top.
    pub up: f32,
    /// Whether the ground above lies here instead. `up` then tells how the rock would go on.
    pub open: bool,
    /// Whether ground lies on top of this tier, not more rock.
    pub ends: bool,
    /// How much of a ledge has opened here between this tier and the next, from 0 to 1. No band lies along its edge.
    pub ledge: f32,
}

pub const fn looks_north(face: Dir8) -> bool {
    face.delta().1 < 0
}

/// Tiles across a face of a tier, as light and stones see it.
pub fn deep(face: Dir8, depth: u8, lowered: bool) -> f32 {
    if lowered && looks_north(face) {
        TALL
    } else {
        f32::from(depth)
    }
}

/// Tiles up a wall from its foot, at a place in tiles from the corner of the tile that has it. It goes on beyond.
fn up_at(face: Dir8, row: u8, t: Tri, [x, y]: [f32; 2]) -> f32 {
    let (dx, dy) = face.delta();
    let a = if dx > 0 { 1.0 - x } else { x };
    let b = if dy > 0 { 1.0 - y } else { y };
    f32::from(row)
        + match (dx, dy) {
            (0, _) => b,
            (_, 0) => a,
            _ if Tri::toward(face).contains(&t) => a + b,
            _ => a + b - 1.0,
        }
}

#[derive(Clone, Copy)]
struct Plane {
    slope: Slope,
    t: Tri,
    /// The tile it was found on, 0 or 1.
    k: i32,
}

impl Plane {
    /// Up from the foot in tiers, at a place in tiles, as the map has it.
    fn flat(&self, [x, y]: [f32; 2]) -> f32 {
        let Slope::Steep {
            face, row, depth, ..
        } = self.slope
        else {
            return 0.0;
        };
        up_at(face, row, self.t, [x, y - self.k as f32]) / f32::from(depth)
    }

    /// The same as it is drawn.
    fn up(&self, at: [f32; 2]) -> f32 {
        match self.slope {
            Slope::Steep { face, moved, .. } if looks_north(face) => {
                (self.flat(at) + LOST * between(moved, at[0])) / TALL
            }
            _ => self.flat(at),
        }
    }
}

/// Quarters of a tile at a place between the west and the east side of a tile.
fn between((west, east): (u8, u8), x: f32) -> f32 {
    f32::from(west) + (f32::from(east) - f32::from(west)) * x
}

/// Whole pixels by which something has moved up at a column of a tile.
pub fn pixels(moved: (u8, u8), x: i32, px: i32) -> i32 {
    let x = (x as f32 + 0.5) / px as f32;
    (between(moved, x) * LOST * px as f32).round() as i32
}

impl North {
    /// The rock at a pixel of the tile. `None` where there is none by the map.
    pub fn meet(&self, x: i32, y: i32, px: i32) -> Option<Met> {
        let p = px as f32;
        let at = [(x as f32 + 0.5) / p, (y as f32 + 0.5) / p];
        let find = |y: i32| {
            let (k, t) = (y / px, triangle(x, y % px, px));
            Plane {
                slope: self.tiles[k as usize][t as usize],
                t,
                k,
            }
        };
        let mut now = find(y);
        let (mut open, mut ends, mut ledge) = (false, false, 0.0);
        for row in y + 1..2 * px {
            let next = find(row);
            let Slope::Steep {
                face,
                tier,
                moved,
                falls,
                ..
            } = now.slope
            else {
                return None;
            };
            let north = looks_north(face);
            match next.slope {
                Slope::Open(t) if t == tier + 1 => {
                    ends = true;
                    let over = pixels((moved.0 + 1, moved.1 + 1), x, px);
                    open = north && row - y <= over;
                    break;
                }
                Slope::Steep {
                    face: other,
                    tier: t,
                    falls: f,
                    moved: above,
                    ..
                } => {
                    if f != falls && t == tier {
                        // A fall beside a wall has moved as that has.
                        break;
                    } else if t == tier && other == face {
                        now.slope = next.slope;
                        (now.t, now.k) = (next.t, next.k);
                    } else if t == tier && looks_north(other) != north {
                        // A corner. Which of the two is in front follows from the map, where is a matter of heights.
                        let there = [at[0], at[1] + (row - y) as f32 / p + 0.5];
                        let outside = next.flat(there) < now.flat(there);
                        if (next.up(at) < now.up(at)) != outside {
                            break;
                        }
                        now = next;
                    } else if t == tier + 1 && north {
                        if looks_north(other) {
                            let gap = 1.0 + between(moved, at[0]) - between(above, at[0]);
                            ledge = gap.clamp(0.0, 1.0);
                        }
                        if now.up(at) < 1.0 {
                            // A ledge of less than two pixels is no end yet.
                            ends = ledge * LOST * p > 2.0;
                            break;
                        }
                        // Where they touch the one begins right where the other ends, but for rounding.
                        if next.up(at) < -1e-3 {
                            // A ledge begins between the two.
                            (open, ends) = (true, true);
                            break;
                        }
                        now = next;
                        ledge = 0.0;
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        let Slope::Steep {
            face,
            material,
            tier,
            ..
        } = now.slope
        else {
            return None;
        };
        Some(Met {
            face,
            material,
            tier,
            up: now.up(at),
            open,
            ends,
            ledge,
        })
    }
}

/// The way something steep looks, wall or fall.
fn steep(c: Cell) -> Option<Dir8> {
    match c.form {
        Form::Wall { face, .. } | Form::Fall { flow: face, .. } => Some(face),
        _ => None,
    }
}

fn north(c: Cell) -> bool {
    steep(c).is_some_and(looks_north)
}

/// The two triangles down the middle of a tile.
const MIDDLE: [Tri; 2] = [Tri::N, Tri::S];

impl Around<'_> {
    /// Indoors walls are a tile high and stay so.
    pub fn lowers(&self) -> bool {
        self.area.kind == AreaKind::Surface
    }

    /// Quarters by which the foot of a cliff that looks north has moved up: as many as there are such cliffs right
    /// under it. `None` when there is no such cliff of this level about here.
    fn moves(&self, x: i32, y: i32, level: i8) -> Option<u8> {
        let (mut p, mut t) = [y, y - 1, y + 1]
            .into_iter()
            .flat_map(|y| MIDDLE.map(|t| (Point::new(x, y), t)))
            .find(|(p, t)| {
                let c = self.cell(*p, *t);
                c.level == level && north(c)
            })?;
        let mut level = level;
        for n in 0..MOST {
            // Down to its foot, which is up the picture.
            let below = loop {
                (p, t) = match t {
                    Tri::S => (p, Tri::N),
                    _ => (Point::new(p.x, p.y - 1), Tri::S),
                };
                let c = self.cell(p, t);
                if !north(c) || c.level != level || p.y < y - 12 {
                    break c;
                }
            };
            if !north(below) || below.level != level - 1 {
                return Some(n);
            }
            level -= 1;
        }
        Some(MOST)
    }

    /// The same at the west and the east side of a tile. Where a ledge opens between two cliffs, it does so from
    /// nothing within a tile.
    fn moved(&self, p: Point, level: i8) -> (u8, u8) {
        let own = self.moves(p.x, p.y, level).unwrap_or(0);
        let beside = |x| self.moves(x, p.y, level).map_or(own, |o| own.min(o));
        (beside(p.x - 1), beside(p.x + 1))
    }

    /// What a tile needs to know of cliffs that look north, if it has to do with any.
    pub fn north(&self, p: Point, level: i8) -> Option<North> {
        if !self.lowers() {
            return None;
        }
        let south = Point::new(p.x, p.y + 1);
        let tiles = [p, south];
        let near = |p: &Point| {
            Tri::ALL.iter().any(|t| {
                let c = self.cell(*p, *t);
                c.level == level && north(c)
            })
        };
        if !tiles.iter().any(near) {
            return None;
        }
        let tiles = tiles.map(|q| {
            Tri::ALL.map(|t| {
                let c = self.cell(q, t);
                let tier = c.level - level;
                if !(0..=MOST as i8).contains(&tier) {
                    return Slope::Other;
                }
                match c.form {
                    Form::Floor | Form::Liquid { .. } => Slope::Open(tier),
                    Form::Wall { face, row } | Form::Fall { flow: face, row } => Slope::Steep {
                        face,
                        row,
                        depth: self.area.wall_depth(face),
                        tier,
                        material: c.material,
                        moved: if looks_north(face) {
                            self.moved(q, c.level)
                        } else {
                            (0, 0)
                        },
                        falls: matches!(c.form, Form::Fall { .. }),
                    },
                    Form::Void => Slope::Other,
                }
            })
        });
        Some(North { tiles })
    }

    /// The ground that goes on over the upper part of a cliff that looks north, seen from a triangle of it.
    pub fn over(&self, p: Point, t: Tri) -> Option<Cell> {
        if !self.lowers() {
            return None;
        }
        steep(self.cell(p, t))?;
        // Straight down the picture from there.
        let own = [(p, t), (p, Tri::S)];
        let own = own.into_iter().skip(usize::from(t == Tri::S));
        let next = (1..4).flat_map(|k| MIDDLE.map(|t| (Point::new(p.x, p.y + k), t)));
        let mut column = own.chain(next);
        let first = column.find(|(q, t)| north(self.cell(*q, *t)))?;
        if first.0.y > p.y + 1 {
            return None;
        }
        let mut level = self.cell(first.0, first.1).level;
        for (q, t) in column {
            let c = self.cell(q, t);
            let open = matches!(c.form, Form::Floor | Form::Liquid { .. });
            if open && c.level == level + 1 {
                return Some(c);
            }
            if !north(c) {
                // Around a corner that stands out rock goes on below.
                if steep(c).is_some() && c.level == level {
                    continue;
                }
                return None;
            }
            if c.level == level + 1 {
                if let Some(ledge) = self.ledge(q, c.level) {
                    return Some(ledge);
                }
                level = c.level;
            }
        }
        None
    }

    /// The ground between two cliffs, where it begins beside a tile and runs out on it.
    fn ledge(&self, p: Point, level: i8) -> Option<Cell> {
        let full = self.moves(p.x, p.y, level)?;
        let (west, east) = self.moved(p, level);
        let side = if west < full {
            -1
        } else if east < full {
            1
        } else {
            return None;
        };
        [0, -1, 1, -2]
            .into_iter()
            .map(|y| Point::new(p.x + side, p.y + y))
            .flat_map(|q| MIDDLE.map(|t| self.cell(q, t)))
            .find(|c| c.level == level && matches!(c.form, Form::Floor | Form::Liquid { .. }))
    }

    /// Quarters by which an edge between two cells has moved up at its west and its east end: that at the top of a
    /// cliff which looks north.
    pub fn edge_moved(&self, (p, a): (Point, Cell), (q, b): (Point, Cell)) -> (u8, u8) {
        let top = |p: Point, wall: Cell, other: Cell| {
            (north(wall) && steep(other).is_none() && other.level == wall.level + 1).then(|| {
                let m = self.moved(p, wall.level);
                (m.0 + 1, m.1 + 1)
            })
        };
        if !self.lowers() {
            return (0, 0);
        }
        top(p, a, b).or_else(|| top(q, b, a)).unwrap_or((0, 0))
    }

    /// Quarters by which a tile corner has moved up, for an edge between two cells that runs north and south and ends
    /// there.
    pub fn corner_moved(&self, v: Point, a: Cell, b: Cell) -> u8 {
        if !self.lowers() {
            return 0;
        }
        let mut found = 0;
        for (x, y) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let q = Point::new(v.x + x, v.y + y);
            for t in Tri::ALL {
                let c = self.cell(q, t);
                let Some(face) = steep(c).filter(|f| looks_north(*f)) else {
                    continue;
                };
                let row = match c.form {
                    Form::Wall { row, .. } | Form::Fall { row, .. } => row,
                    _ => 0,
                };
                let at = [-x as f32, -y as f32];
                // Only a triangle that has this corner.
                let touches = match t {
                    Tri::N => y == 0,
                    Tri::S => y == -1,
                    Tri::W => x == 0,
                    Tri::E => x == -1,
                };
                let of = |o: Cell| {
                    if steep(o).is_some() {
                        o.level == c.level
                    } else {
                        o.level == c.level + 1
                    }
                };
                if !touches || !(of(a) || of(b)) {
                    continue;
                }
                let up = up_at(face, row, t, at);
                let m = self.moved(q, c.level);
                let m = if x == 0 { m.0 } else { m.1 };
                if (up - 1.0).abs() < 0.01 {
                    found = found.max(m + 1);
                } else if up.abs() < 0.01 && (steep(a).is_some() || steep(b).is_some()) {
                    found = found.max(m);
                }
            }
        }
        found
    }
}
